//! `linsang-microindex` — BM25-first passage retrieval with a gated binary branch.
//!
//! Token counts across chunking and evidence budgeting use a documented
//! whitespace/word-budget proxy ([`whitespace_word_count`]), keeping retrieval
//! deterministic and independent of any model tokenizer.

pub mod analyze;
pub mod binsig;
pub mod bm25;
pub mod chunk;
pub mod evidence;

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use analyze::analyzer_fingerprint;
pub use binsig::{BinaryHit, BinarySigIndex, RrfHit};
pub use bm25::{Bm25Hit, Bm25Index};
pub use chunk::{
    whitespace_word_count, ArticleInput, Passage, PassageChunker, SectionInput,
    DEFAULT_CHUNK_MAX_TOKENS,
};
pub use evidence::{build_evidence_packet, EvidencePacket, EvidenceSource, EVIDENCE_TOKEN_CAP};

const INDEX_MAGIC: &[u8; 8] = b"LSMIDX01";
const INDEX_VERSION: u32 = 1;
const FLAG_BINARY_BRANCH: u32 = 1;
const INDEX_HEADER_BYTES: usize = 8 + 4 + 4 + 8 + 32 + 8 + 8 + 8;
const CHECKSUM_BYTES: usize = 32;

/// Errors returned by [`MicroIndex`] operations.
#[derive(Debug, Error)]
pub enum MicroIndexError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    #[error("invalid data: {0}")]
    InvalidData(&'static str),
    #[error("serialization error: {0}")]
    Serialization(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid binary format: {0}")]
    InvalidFormat(&'static str),
    #[error("unsupported index version: {0}")]
    UnsupportedVersion(u32),
    #[error("analyzer fingerprint mismatch")]
    AnalyzerMismatch,
    #[error("index checksum mismatch")]
    ChecksumMismatch,
    #[error("binary signature branch is disabled for this index")]
    BinaryBranchDisabled,
}

impl PartialEq for MicroIndexError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::InvalidConfig(a), Self::InvalidConfig(b)) => a == b,
            (Self::InvalidData(a), Self::InvalidData(b)) => a == b,
            (Self::Serialization(a), Self::Serialization(b)) => a == b,
            (Self::Io(a), Self::Io(b)) => a.kind() == b.kind(),
            (Self::InvalidFormat(a), Self::InvalidFormat(b)) => a == b,
            (Self::UnsupportedVersion(a), Self::UnsupportedVersion(b)) => a == b,
            (Self::AnalyzerMismatch, Self::AnalyzerMismatch) => true,
            (Self::ChecksumMismatch, Self::ChecksumMismatch) => true,
            (Self::BinaryBranchDisabled, Self::BinaryBranchDisabled) => true,
            _ => false,
        }
    }
}

/// Retrieval mode selector. BM25-only is the default baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SearchMode {
    #[default]
    Bm25Only,
    Bm25PlusBinaryRrf,
}

/// Configuration for building a [`MicroIndex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MicroIndexConfig {
    /// Maximum whitespace-word proxy tokens per chunked passage.
    pub max_chunk_tokens: usize,
    /// Optional 256-bit binary signature branch (default `false`, BM25-first).
    pub enable_binary_branch: bool,
}

impl Default for MicroIndexConfig {
    fn default() -> Self {
        Self {
            max_chunk_tokens: DEFAULT_CHUNK_MAX_TOKENS,
            enable_binary_branch: false,
        }
    }
}

/// A passage-level retrieval hit with provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub passage_id: String,
    pub article_id: String,
    pub section_title: String,
    pub passage_index: u32,
    pub score: f32,
}

/// BM25-first passage retrieval index with an optional gated 1-bit binary branch.
#[derive(Debug, Clone, PartialEq)]
pub struct MicroIndex {
    config: MicroIndexConfig,
    passages: Vec<Passage>,
    bm25: Bm25Index,
    binsig: Option<BinarySigIndex>,
    analyzer_fp: [u8; 32],
}

fn read_u32_le(bytes: &[u8], cursor: &mut usize) -> Result<u32, MicroIndexError> {
    let end = cursor
        .checked_add(4)
        .ok_or(MicroIndexError::InvalidFormat("index offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("index buffer truncated"))?;
    *cursor = end;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], cursor: &mut usize) -> Result<u64, MicroIndexError> {
    let end = cursor
        .checked_add(8)
        .ok_or(MicroIndexError::InvalidFormat("index offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("index buffer truncated"))?;
    *cursor = end;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_bytes<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    len: usize,
) -> Result<&'a [u8], MicroIndexError> {
    let end = cursor
        .checked_add(len)
        .ok_or(MicroIndexError::InvalidFormat("index offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("index buffer truncated"))?;
    *cursor = end;
    Ok(slice)
}

fn write_string(out: &mut Vec<u8>, value: &str) {
    let raw = value.as_bytes();
    let len = u32::try_from(raw.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&raw[..len as usize]);
}

fn read_string(bytes: &[u8], cursor: &mut usize) -> Result<String, MicroIndexError> {
    let len = usize::try_from(read_u32_le(bytes, cursor)?)
        .map_err(|_| MicroIndexError::InvalidFormat("string length overflow"))?;
    let slice = read_bytes(bytes, cursor, len)?;
    std::str::from_utf8(slice)
        .map(String::from)
        .map_err(|_| MicroIndexError::InvalidFormat("string field is not valid utf-8"))
}

impl MicroIndex {
    /// Chunk articles and build a [`MicroIndex`].
    pub fn from_articles(
        articles: &[ArticleInput],
        config: MicroIndexConfig,
    ) -> Result<Self, MicroIndexError> {
        let chunker = PassageChunker::new(config.max_chunk_tokens)?;
        let passages = chunker.chunk_articles(articles);
        Self::from_passages(passages, config)
    }

    /// Build a [`MicroIndex`] directly from pre-chunked passages.
    pub fn from_passages(
        passages: Vec<Passage>,
        config: MicroIndexConfig,
    ) -> Result<Self, MicroIndexError> {
        if config.max_chunk_tokens == 0 || u32::try_from(config.max_chunk_tokens).is_err() {
            return Err(MicroIndexError::InvalidConfig(
                "max_chunk_tokens must be between 1 and u32::MAX".to_string(),
            ));
        }
        let bm25 = Bm25Index::build(&passages)?;
        let binsig = if config.enable_binary_branch {
            Some(BinarySigIndex::build(&passages, &bm25)?)
        } else {
            None
        };
        Ok(Self {
            config,
            passages,
            bm25,
            binsig,
            analyzer_fp: analyzer_fingerprint(),
        })
    }

    /// Active index configuration.
    pub fn config(&self) -> MicroIndexConfig {
        self.config
    }

    /// All indexed passages in internal document-ID order.
    pub fn passages(&self) -> &[Passage] {
        &self.passages
    }

    /// Total number of indexed passages.
    pub fn passage_count(&self) -> usize {
        self.passages.len()
    }

    /// Whether the optional 256-bit binary signature branch is built and enabled.
    pub fn has_binary_branch(&self) -> bool {
        self.config.enable_binary_branch && self.binsig.is_some()
    }

    /// Analyzer BLAKE3 fingerprint recorded in this index.
    pub fn analyzer_fingerprint(&self) -> [u8; 32] {
        self.analyzer_fp
    }

    /// Reference to the underlying BM25 inverted index.
    pub fn bm25(&self) -> &Bm25Index {
        &self.bm25
    }

    fn hit_for_doc(&self, doc_id: u32, score: f32) -> SearchHit {
        let passage = &self.passages[doc_id as usize];
        SearchHit {
            passage_id: passage.passage_id.clone(),
            article_id: passage.article_id.clone(),
            section_title: passage.section_title.clone(),
            passage_index: doc_id,
            score,
        }
    }

    /// Run BM25-only search and attach passage provenance.
    pub fn search_bm25(&self, query: &str, top_k: usize) -> Vec<SearchHit> {
        self.bm25
            .search_bm25(query, top_k)
            .into_iter()
            .map(|hit| self.hit_for_doc(hit.doc_id, hit.score))
            .collect()
    }

    /// Run retrieval using the requested [`SearchMode`].
    pub fn search(
        &self,
        query: &str,
        top_k: usize,
        mode: SearchMode,
    ) -> Result<Vec<SearchHit>, MicroIndexError> {
        match mode {
            SearchMode::Bm25Only => Ok(self.search_bm25(query, top_k)),
            SearchMode::Bm25PlusBinaryRrf => {
                if !self.config.enable_binary_branch {
                    return Err(MicroIndexError::BinaryBranchDisabled);
                }
                let binsig = self
                    .binsig
                    .as_ref()
                    .ok_or(MicroIndexError::BinaryBranchDisabled)?;
                let Some(query_sig) = BinarySigIndex::query_signature(query, &self.bm25) else {
                    return Ok(self.search_bm25(query, top_k));
                };
                let candidate_k = top_k.saturating_mul(4).max(64);
                let bm25_hits = self.bm25.search_bm25(query, candidate_k);
                let binary_hits = binsig.search_binary(&query_sig, candidate_k);
                Ok(binsig::rrf_fuse(&bm25_hits, &binary_hits, top_k)
                    .into_iter()
                    .map(|hit| self.hit_for_doc(hit.doc_id, hit.score))
                    .collect())
            }
        }
    }

    /// Search and pack cited evidence capped strictly to `<= 450` proxy tokens.
    pub fn build_evidence(
        &self,
        query: &str,
        top_k: usize,
        mode: SearchMode,
        max_tokens: usize,
    ) -> Result<EvidencePacket, MicroIndexError> {
        let bounded_k = top_k.min(evidence::MAX_EVIDENCE_SOURCES);
        let hits = self.search(query, bounded_k, mode)?;
        build_evidence_packet(query, &hits, &self.passages, max_tokens)
    }

    /// Serialize the full index in explicit 64-bit little-endian format with BLAKE3 integrity.
    pub fn to_bytes(&self) -> Vec<u8> {
        let bm25_bytes = self.bm25.to_bytes();
        let binsig_bytes = self
            .binsig
            .as_ref()
            .map(BinarySigIndex::to_raw_bytes)
            .unwrap_or_default();
        let flags = if self.has_binary_branch() {
            FLAG_BINARY_BRANCH
        } else {
            0
        };

        let mut out = Vec::with_capacity(
            INDEX_HEADER_BYTES
                + self.passages.len() * 64
                + bm25_bytes.len()
                + binsig_bytes.len()
                + CHECKSUM_BYTES,
        );
        out.extend_from_slice(INDEX_MAGIC);
        out.extend_from_slice(&INDEX_VERSION.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(self.config.max_chunk_tokens as u64).to_le_bytes());
        out.extend_from_slice(&self.analyzer_fp);
        out.extend_from_slice(&(self.passages.len() as u64).to_le_bytes());
        out.extend_from_slice(&(bm25_bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(&(binsig_bytes.len() as u64).to_le_bytes());

        for passage in &self.passages {
            write_string(&mut out, &passage.passage_id);
            write_string(&mut out, &passage.article_id);
            write_string(&mut out, &passage.section_title);
            write_string(&mut out, &passage.text);
            out.extend_from_slice(&passage.token_count.to_le_bytes());
        }
        out.extend_from_slice(&bm25_bytes);
        out.extend_from_slice(&binsig_bytes);

        let checksum = blake3::hash(&out);
        out.extend_from_slice(checksum.as_bytes());
        out
    }

    /// Deserialize and strictly validate a little-endian binary [`MicroIndex`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MicroIndexError> {
        if bytes.len() < INDEX_HEADER_BYTES + CHECKSUM_BYTES {
            return Err(MicroIndexError::InvalidFormat("index buffer too short"));
        }
        let payload_end = bytes.len() - CHECKSUM_BYTES;
        let payload = &bytes[..payload_end];
        let expected_hash = &bytes[payload_end..];
        if blake3::hash(payload).as_bytes() != expected_hash {
            return Err(MicroIndexError::ChecksumMismatch);
        }

        let mut cursor = 0usize;
        if read_bytes(payload, &mut cursor, 8)? != INDEX_MAGIC {
            return Err(MicroIndexError::InvalidFormat("invalid index magic"));
        }
        let version = read_u32_le(payload, &mut cursor)?;
        if version != INDEX_VERSION {
            return Err(MicroIndexError::UnsupportedVersion(version));
        }
        let flags = read_u32_le(payload, &mut cursor)?;
        if flags & !FLAG_BINARY_BRANCH != 0 {
            return Err(MicroIndexError::InvalidFormat("unsupported index flags"));
        }
        let enable_binary_branch = (flags & FLAG_BINARY_BRANCH) != 0;

        let max_chunk_tokens_u64 = read_u64_le(payload, &mut cursor)?;
        let max_chunk_tokens = usize::try_from(max_chunk_tokens_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("max_chunk_tokens overflow"))?;
        if max_chunk_tokens == 0 || u32::try_from(max_chunk_tokens).is_err() {
            return Err(MicroIndexError::InvalidFormat("invalid max_chunk_tokens"));
        }

        let fp_slice = read_bytes(payload, &mut cursor, 32)?;
        let mut analyzer_fp = [0u8; 32];
        analyzer_fp.copy_from_slice(fp_slice);
        if analyzer_fp != analyzer_fingerprint() {
            return Err(MicroIndexError::AnalyzerMismatch);
        }

        let passage_count_u64 = read_u64_le(payload, &mut cursor)?;
        let bm25_len_u64 = read_u64_le(payload, &mut cursor)?;
        let binsig_len_u64 = read_u64_le(payload, &mut cursor)?;
        let passage_count = usize::try_from(passage_count_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("passage_count overflow"))?;
        let bm25_len = usize::try_from(bm25_len_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("bm25_len overflow"))?;
        let binsig_len = usize::try_from(binsig_len_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("binsig_len overflow"))?;

        // Bound pre-allocation by minimum per-passage size (4 u32 lengths + token_count).
        let min_passages_bytes = passage_count
            .checked_mul(20)
            .ok_or(MicroIndexError::InvalidFormat("passage_count overflow"))?;
        if payload.len().saturating_sub(cursor) < min_passages_bytes {
            return Err(MicroIndexError::InvalidFormat("passages truncated"));
        }
        let mut passages = Vec::with_capacity(passage_count);
        for _ in 0..passage_count {
            let passage_id = read_string(payload, &mut cursor)?;
            let article_id = read_string(payload, &mut cursor)?;
            let section_title = read_string(payload, &mut cursor)?;
            let text = read_string(payload, &mut cursor)?;
            let token_count = read_u32_le(payload, &mut cursor)?;
            passages.push(Passage {
                passage_id,
                article_id,
                section_title,
                text,
                token_count,
            });
        }

        let bm25_bytes = read_bytes(payload, &mut cursor, bm25_len)?;
        let bm25 = Bm25Index::from_bytes(bm25_bytes)?;
        if bm25.doc_count() != passages.len() {
            return Err(MicroIndexError::InvalidFormat(
                "bm25 doc count does not match passages",
            ));
        }

        let binsig_bytes = read_bytes(payload, &mut cursor, binsig_len)?;
        let binsig = if enable_binary_branch {
            Some(BinarySigIndex::from_raw_bytes(binsig_bytes, passages.len())?)
        } else {
            if !binsig_bytes.is_empty() {
                return Err(MicroIndexError::InvalidFormat(
                    "unexpected binary signature bytes when branch is disabled",
                ));
            }
            None
        };

        if cursor != payload.len() {
            return Err(MicroIndexError::InvalidFormat("trailing bytes in index"));
        }

        Ok(Self {
            config: MicroIndexConfig {
                max_chunk_tokens,
                enable_binary_branch,
            },
            passages,
            bm25,
            binsig,
            analyzer_fp,
        })
    }

    /// Persist this index to disk atomically (write sibling temp file, then rename).
    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<(), MicroIndexError> {
        let target = path.as_ref();
        let mut tmp_os = target.as_os_str().to_os_string();
        tmp_os.push(format!(".linsang-tmp-{}", std::process::id()));
        let tmp = std::path::PathBuf::from(tmp_os);
        let bytes = self.to_bytes();
        fs::write(&tmp, &bytes)?;
        if let Err(err) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(MicroIndexError::Io(err));
        }
        Ok(())
    }

    /// Load and validate a binary index from disk.
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, MicroIndexError> {
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample_articles() -> Vec<ArticleInput> {
        vec![
            ArticleInput::new("zeropack").with_section(
                "Container",
                "ZeroPack packs immutable LoRA adapters and BLAKE3 checksums inside one aligned binary file.",
            ),
            ArticleInput::new("purescrape").with_section(
                "Arena",
                "PureScrape cleans messy HTML scripts and cookie banners using one fixed 256 KB scratch arena.",
            ),
            ArticleInput::new("deltalock").with_section(
                "Patching",
                "DeltaLock validates sequential document patches against optimistic revision numbers.",
            ),
        ]
    }

    #[test]
    fn default_config_disables_binary_branch_and_enforces_gate() {
        let index = MicroIndex::from_articles(&sample_articles(), MicroIndexConfig::default())
            .expect("build index");
        assert!(!index.has_binary_branch());
        assert_eq!(index.passage_count(), 3);

        let hits = index
            .search("blake3 checksums", 2, SearchMode::Bm25Only)
            .expect("bm25 search");
        assert_eq!(hits[0].article_id, "zeropack");

        let gated = index.search("blake3 checksums", 2, SearchMode::Bm25PlusBinaryRrf);
        assert_eq!(gated, Err(MicroIndexError::BinaryBranchDisabled));
    }

    #[test]
    fn round_trip_both_modes_and_disk_save_load() {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        for enable_binary in [false, true] {
            let config = MicroIndexConfig {
                max_chunk_tokens: 64,
                enable_binary_branch: enable_binary,
            };
            let index = MicroIndex::from_articles(&sample_articles(), config).expect("build");
            assert_eq!(index.has_binary_branch(), enable_binary);

            let bytes = index.to_bytes();
            let decoded = MicroIndex::from_bytes(&bytes).expect("decode");
            assert_eq!(decoded, index);

            let path = std::env::temp_dir().join(format!(
                "linsang-microindex-test-{}-{}.bin",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            index.save_to_path(&path).expect("save");
            let loaded = MicroIndex::load_from_path(&path).expect("load");
            let _ = fs::remove_file(&path);
            assert_eq!(loaded, index);

            if enable_binary {
                let hits = loaded
                    .search("html cookie banners", 3, SearchMode::Bm25PlusBinaryRrf)
                    .expect("rrf search");
                assert_eq!(hits[0].article_id, "purescrape");
            }
        }
    }

    #[test]
    fn rejects_corrupt_truncated_trailing_and_mismatched_analyzer() {
        let index = MicroIndex::from_articles(
            &sample_articles(),
            MicroIndexConfig {
                max_chunk_tokens: 120,
                enable_binary_branch: true,
            },
        )
        .expect("build");
        let bytes = index.to_bytes();

        // Corrupt payload bit.
        let mut corrupt = bytes.clone();
        corrupt[30] ^= 1;
        assert_eq!(
            MicroIndex::from_bytes(&corrupt),
            Err(MicroIndexError::ChecksumMismatch)
        );

        // Truncated.
        assert!(MicroIndex::from_bytes(&bytes[..20]).is_err());
        assert!(MicroIndex::from_bytes(&bytes[..bytes.len() - 4]).is_err());

        // Trailing garbage (re-signed).
        let mut trailing = bytes[..bytes.len() - CHECKSUM_BYTES].to_vec();
        trailing.push(0xAA);
        let hash = blake3::hash(&trailing);
        trailing.extend_from_slice(hash.as_bytes());
        assert!(matches!(
            MicroIndex::from_bytes(&trailing),
            Err(MicroIndexError::InvalidFormat(_))
        ));

        // Analyzer fingerprint mismatch (re-signed).
        let mut bad_fp = bytes.clone();
        bad_fp[24] ^= 0x55;
        let payload_len = bad_fp.len() - CHECKSUM_BYTES;
        let fp_hash = blake3::hash(&bad_fp[..payload_len]);
        bad_fp[payload_len..].copy_from_slice(fp_hash.as_bytes());
        assert_eq!(
            MicroIndex::from_bytes(&bad_fp),
            Err(MicroIndexError::AnalyzerMismatch)
        );
    }

    #[test]
    fn evidence_packet_obeys_strict_450_token_cap() {
        let long_body = (0..600)
            .map(|i| format!("token{i} retrieval evidence passage"))
            .collect::<Vec<_>>()
            .join(" ");
        let articles = vec![ArticleInput::new("wiki-long").with_section("Details", long_body)];
        let index =
            MicroIndex::from_articles(&articles, MicroIndexConfig::default()).expect("build");
        let packet = index
            .build_evidence("retrieval evidence", 20, SearchMode::Bm25Only, 9999)
            .expect("evidence");
        assert!(packet.token_count <= EVIDENCE_TOKEN_CAP);
        assert_eq!(packet.token_budget, EVIDENCE_TOKEN_CAP);
        assert!(!packet.sources.is_empty());
        assert!(packet.rendered.contains("[SRC-1 | wiki-long / Details]"));
    }
}
