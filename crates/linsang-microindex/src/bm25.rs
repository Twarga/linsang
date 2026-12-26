//! Pure-Rust BM25 inverted index with an explicit little-endian binary codec.

use std::collections::{BTreeMap, HashMap};

use crate::analyze::{analyze, analyze_term_counts, analyzer_fingerprint};
use crate::chunk::Passage;
use crate::MicroIndexError;

/// Default BM25 term-frequency saturation parameter (`k1 = 1.2`).
pub const BM25_K1: f32 = 1.2;

/// Default BM25 document-length normalization parameter (`b = 0.75`).
pub const BM25_B: f32 = 0.75;

const BM25_MAGIC: &[u8; 8] = b"LSBM25\0\0";
const BM25_VERSION: u32 = 1;
const BM25_HEADER_BYTES: usize = 8 + 4 + 4 + 32 + 8 + 8 + 4 + 4;
const CHECKSUM_BYTES: usize = 32;

/// A single BM25 search result ordered by descending score.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bm25Hit {
    /// Internal passage/document index.
    pub doc_id: u32,
    /// BM25 relevance score.
    pub score: f32,
}

/// An inverted-index posting entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posting {
    /// Internal passage/document index.
    pub doc_id: u32,
    /// Term frequency within `doc_id` (always `>= 1`).
    pub tf: u32,
}

/// Pure-Rust BM25 inverted index aligned with passage indices `0..doc_count`.
#[derive(Debug, Clone, PartialEq)]
pub struct Bm25Index {
    doc_lengths: Vec<u32>,
    avg_doc_len: f32,
    terms: Vec<String>,
    postings: Vec<Vec<Posting>>,
    idfs: Vec<f32>,
}

fn compute_idf(doc_count: usize, df: usize) -> f32 {
    if doc_count == 0 || df == 0 {
        return 0.0;
    }
    let n = doc_count as f32;
    let df_f32 = df as f32;
    // Lucene-smoothed strictly positive IDF so small corpora (e.g. n=2, df=1)
    // retain nonzero weights for both BM25 scoring and binary signatures.
    ((n - df_f32 + 0.5) / (df_f32 + 0.5) + 1.0).ln()
}

fn read_u32_le(bytes: &[u8], cursor: &mut usize) -> Result<u32, MicroIndexError> {
    let end = cursor
        .checked_add(4)
        .ok_or(MicroIndexError::InvalidFormat("bm25 offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("bm25 buffer truncated"))?;
    *cursor = end;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], cursor: &mut usize) -> Result<u64, MicroIndexError> {
    let end = cursor
        .checked_add(8)
        .ok_or(MicroIndexError::InvalidFormat("bm25 offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("bm25 buffer truncated"))?;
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
        .ok_or(MicroIndexError::InvalidFormat("bm25 offset overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(MicroIndexError::InvalidFormat("bm25 buffer truncated"))?;
    *cursor = end;
    Ok(slice)
}

impl Bm25Index {
    /// Build a BM25 inverted index from ordered passages.
    pub fn build(passages: &[Passage]) -> Result<Self, MicroIndexError> {
        if u32::try_from(passages.len()).is_err() {
            return Err(MicroIndexError::InvalidData(
                "passage count exceeds u32::MAX",
            ));
        }

        let mut doc_lengths = Vec::with_capacity(passages.len());
        let mut total_len: u64 = 0;
        let mut inverted: BTreeMap<String, Vec<Posting>> = BTreeMap::new();

        for (doc_index, passage) in passages.iter().enumerate() {
            let doc_id = u32::try_from(doc_index)
                .map_err(|_| MicroIndexError::InvalidData("document id overflow"))?;
            let counts = analyze_term_counts(&passage.text);
            let mut doc_len: u32 = 0;
            for (term, tf) in counts {
                doc_len = doc_len.saturating_add(tf);
                inverted.entry(term).or_default().push(Posting { doc_id, tf });
            }
            doc_lengths.push(doc_len);
            total_len = total_len.saturating_add(u64::from(doc_len));
        }

        let doc_count = doc_lengths.len();
        let avg_doc_len = if doc_count == 0 {
            0.0
        } else {
            (total_len as f64 / doc_count as f64) as f32
        };

        let mut terms = Vec::with_capacity(inverted.len());
        let mut postings = Vec::with_capacity(inverted.len());
        let mut idfs = Vec::with_capacity(inverted.len());
        for (term, list) in inverted {
            idfs.push(compute_idf(doc_count, list.len()));
            terms.push(term);
            postings.push(list);
        }

        Ok(Self {
            doc_lengths,
            avg_doc_len,
            terms,
            postings,
            idfs,
        })
    }

    /// Number of indexed passages/documents.
    pub fn doc_count(&self) -> usize {
        self.doc_lengths.len()
    }

    /// Sorted vocabulary list aligned with posting lists and IDFs.
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// Look up a pre-analyzed term index in `O(log |V|)`.
    pub fn find_term(&self, term: &str) -> Option<usize> {
        self.terms.binary_search_by(|entry| entry.as_str().cmp(term)).ok()
    }

    /// Return the IDF weight for a term index returned by [`Self::find_term`].
    pub fn idf_for_term_index(&self, term_index: usize) -> f32 {
        self.idfs.get(term_index).copied().unwrap_or(0.0)
    }

    /// Average analyzed term count per document.
    pub fn avg_doc_len(&self) -> f32 {
        self.avg_doc_len
    }

    /// Search using BM25 (`k1 = 1.2`, `b = 0.75`) over posting lists of unique query terms.
    pub fn search_bm25(&self, query: &str, top_k: usize) -> Vec<Bm25Hit> {
        if top_k == 0 || self.doc_lengths.is_empty() || self.avg_doc_len <= 0.0 {
            return Vec::new();
        }
        let mut query_terms = analyze(query);
        if query_terms.is_empty() {
            return Vec::new();
        }
        query_terms.sort_unstable();
        query_terms.dedup();

        let mut scores: HashMap<u32, f32> = HashMap::new();
        for term in query_terms {
            let Some(term_index) = self.find_term(&term) else {
                continue;
            };
            let idf = self.idfs[term_index];
            if idf <= 0.0 {
                continue;
            }
            for posting in &self.postings[term_index] {
                let dl = self.doc_lengths[posting.doc_id as usize] as f32;
                let norm = BM25_K1 * (1.0 - BM25_B + BM25_B * (dl / self.avg_doc_len));
                let tf = posting.tf as f32;
                let contribution = idf * ((tf * (BM25_K1 + 1.0)) / (tf + norm));
                *scores.entry(posting.doc_id).or_insert(0.0) += contribution;
            }
        }

        let mut hits: Vec<Bm25Hit> = scores
            .into_iter()
            .map(|(doc_id, score)| Bm25Hit { doc_id, score })
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.doc_id.cmp(&b.doc_id)));
        hits.truncate(top_k);
        hits
    }

    /// Encode this index into an explicit little-endian byte stream with trailing BLAKE3.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            BM25_HEADER_BYTES + self.doc_lengths.len() * 4 + self.terms.len() * 16 + CHECKSUM_BYTES,
        );
        out.extend_from_slice(BM25_MAGIC);
        out.extend_from_slice(&BM25_VERSION.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&analyzer_fingerprint());
        out.extend_from_slice(&(self.doc_lengths.len() as u64).to_le_bytes());
        out.extend_from_slice(&(self.terms.len() as u64).to_le_bytes());
        out.extend_from_slice(&self.avg_doc_len.to_bits().to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        for &len in &self.doc_lengths {
            out.extend_from_slice(&len.to_le_bytes());
        }
        for (term, list) in self.terms.iter().zip(self.postings.iter()) {
            let term_bytes = term.as_bytes();
            let term_len = u32::try_from(term_bytes.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&term_len.to_le_bytes());
            out.extend_from_slice(&term_bytes[..term_len as usize]);
            let posting_count = u32::try_from(list.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&posting_count.to_le_bytes());
            for posting in list.iter().take(posting_count as usize) {
                out.extend_from_slice(&posting.doc_id.to_le_bytes());
                out.extend_from_slice(&posting.tf.to_le_bytes());
            }
        }

        let checksum = blake3::hash(&out);
        out.extend_from_slice(checksum.as_bytes());
        out
    }

    /// Decode and strictly validate a little-endian BM25 binary index.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MicroIndexError> {
        if bytes.len() < BM25_HEADER_BYTES + CHECKSUM_BYTES {
            return Err(MicroIndexError::InvalidFormat("bm25 buffer too short"));
        }
        let payload_end = bytes.len() - CHECKSUM_BYTES;
        let payload = &bytes[..payload_end];
        let expected_hash = &bytes[payload_end..];
        let actual_hash = blake3::hash(payload);
        if actual_hash.as_bytes() != expected_hash {
            return Err(MicroIndexError::ChecksumMismatch);
        }

        let mut cursor = 0usize;
        let magic = read_bytes(payload, &mut cursor, 8)?;
        if magic != BM25_MAGIC {
            return Err(MicroIndexError::InvalidFormat("invalid bm25 magic"));
        }
        let version = read_u32_le(payload, &mut cursor)?;
        if version != BM25_VERSION {
            return Err(MicroIndexError::UnsupportedVersion(version));
        }
        let reserved = read_u32_le(payload, &mut cursor)?;
        if reserved != 0 {
            return Err(MicroIndexError::InvalidFormat("non-zero bm25 reserved field"));
        }
        let stored_fp = read_bytes(payload, &mut cursor, 32)?;
        if stored_fp != analyzer_fingerprint() {
            return Err(MicroIndexError::AnalyzerMismatch);
        }

        let doc_count_u64 = read_u64_le(payload, &mut cursor)?;
        let term_count_u64 = read_u64_le(payload, &mut cursor)?;
        let avg_doc_len = f32::from_bits(read_u32_le(payload, &mut cursor)?);
        let flags = read_u32_le(payload, &mut cursor)?;
        if flags != 0 {
            return Err(MicroIndexError::InvalidFormat("unsupported bm25 flags"));
        }
        if !avg_doc_len.is_finite() || avg_doc_len < 0.0 {
            return Err(MicroIndexError::InvalidFormat("invalid bm25 avg_doc_len"));
        }
        if u32::try_from(doc_count_u64).is_err() {
            return Err(MicroIndexError::InvalidFormat("bm25 doc_count overflow"));
        }
        let doc_count = usize::try_from(doc_count_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("bm25 doc_count overflow"))?;
        let term_count = usize::try_from(term_count_u64)
            .map_err(|_| MicroIndexError::InvalidFormat("bm25 term_count overflow"))?;

        // Check remaining payload bytes can hold doc_lengths before allocating.
        let doc_len_bytes = doc_count
            .checked_mul(4)
            .ok_or(MicroIndexError::InvalidFormat("bm25 doc_lengths overflow"))?;
        if payload.len().saturating_sub(cursor) < doc_len_bytes {
            return Err(MicroIndexError::InvalidFormat("bm25 doc_lengths truncated"));
        }
        let mut doc_lengths = Vec::with_capacity(doc_count);
        for _ in 0..doc_count {
            doc_lengths.push(read_u32_le(payload, &mut cursor)?);
        }

        // Bound pre-allocation by the minimum bytes per term record (term_len + posting_count).
        let min_term_bytes = term_count
            .checked_mul(8)
            .ok_or(MicroIndexError::InvalidFormat("bm25 term_count overflow"))?;
        if payload.len().saturating_sub(cursor) < min_term_bytes {
            return Err(MicroIndexError::InvalidFormat("bm25 terms truncated"));
        }
        let mut terms = Vec::with_capacity(term_count);
        let mut postings = Vec::with_capacity(term_count);
        let mut idfs = Vec::with_capacity(term_count);

        for _ in 0..term_count {
            let term_len = usize::try_from(read_u32_le(payload, &mut cursor)?)
                .map_err(|_| MicroIndexError::InvalidFormat("bm25 term_len overflow"))?;
            let term_slice = read_bytes(payload, &mut cursor, term_len)?;
            let term = std::str::from_utf8(term_slice)
                .map_err(|_| MicroIndexError::InvalidFormat("bm25 term is not valid utf-8"))?
                .to_string();
            if let Some(prev) = terms.last() {
                if *prev >= term {
                    return Err(MicroIndexError::InvalidFormat("bm25 terms not strictly sorted"));
                }
            }

            let posting_count = usize::try_from(read_u32_le(payload, &mut cursor)?)
                .map_err(|_| MicroIndexError::InvalidFormat("bm25 posting_count overflow"))?;
            let posting_bytes = posting_count
                .checked_mul(8)
                .ok_or(MicroIndexError::InvalidFormat("bm25 postings overflow"))?;
            if payload.len().saturating_sub(cursor) < posting_bytes {
                return Err(MicroIndexError::InvalidFormat("bm25 postings truncated"));
            }
            let mut list: Vec<Posting> = Vec::with_capacity(posting_count);
            for _ in 0..posting_count {
                let doc_id = read_u32_le(payload, &mut cursor)?;
                let tf = read_u32_le(payload, &mut cursor)?;
                if (doc_id as usize) >= doc_count {
                    return Err(MicroIndexError::InvalidFormat("bm25 doc_id out of bounds"));
                }
                if tf == 0 {
                    return Err(MicroIndexError::InvalidFormat("bm25 posting tf must be > 0"));
                }
                if let Some(prev) = list.last() {
                    if prev.doc_id >= doc_id {
                        return Err(MicroIndexError::InvalidFormat(
                            "bm25 postings not strictly sorted",
                        ));
                    }
                }
                list.push(Posting { doc_id, tf });
            }

            idfs.push(compute_idf(doc_count, list.len()));
            terms.push(term);
            postings.push(list);
        }

        if cursor != payload.len() {
            return Err(MicroIndexError::InvalidFormat("bm25 trailing bytes"));
        }

        Ok(Self {
            doc_lengths,
            avg_doc_len,
            terms,
            postings,
            idfs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::whitespace_word_count;

    fn make_passage(id: &str, text: &str) -> Passage {
        Passage {
            passage_id: id.to_string(),
            article_id: "art".to_string(),
            section_title: "Sec".to_string(),
            text: text.to_string(),
            token_count: u32::try_from(whitespace_word_count(text)).unwrap_or(u32::MAX),
        }
    }

    #[test]
    fn bm25_ranks_relevant_passage_first_and_handles_empty_query() {
        let passages = vec![
            make_passage("p0", "rust ownership borrow checker lifetimes"),
            make_passage("p1", "rust rust memory safety zero cost abstractions"),
            make_passage("p2", "sourdough bread starter fermentation oven"),
        ];
        let index = Bm25Index::build(&passages).expect("build bm25");
        assert_eq!(index.doc_count(), 3);
        let hits = index.search_bm25("borrow checker lifetimes", 3);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].doc_id, 0);
        assert!(hits[0].score > 0.0);

        let multi = index.search_bm25("rust safety", 3);
        assert_eq!(multi[0].doc_id, 1);
        assert!(index.search_bm25("the and of", 3).is_empty());
        assert!(index.search_bm25("rust", 0).is_empty());
    }

    #[test]
    fn bm25_binary_round_trip_and_corruption_checks() {
        let passages = vec![
            make_passage("p0", "zero pack mmap checksum"),
            make_passage("p1", "bm25 inverted index postings"),
        ];
        let index = Bm25Index::build(&passages).expect("build bm25");
        let encoded = index.to_bytes();
        let decoded = Bm25Index::from_bytes(&encoded).expect("decode bm25");
        assert_eq!(decoded, index);

        // Truncated buffer rejected.
        assert!(matches!(
            Bm25Index::from_bytes(&encoded[..encoded.len() - 5]),
            Err(MicroIndexError::InvalidFormat(_)) | Err(MicroIndexError::ChecksumMismatch)
        ));
        assert!(matches!(
            Bm25Index::from_bytes(&encoded[..10]),
            Err(MicroIndexError::InvalidFormat(_))
        ));

        // Single flipped bit caught by BLAKE3 checksum.
        let mut corrupt = encoded.clone();
        corrupt[20] ^= 0x01;
        assert_eq!(
            Bm25Index::from_bytes(&corrupt),
            Err(MicroIndexError::ChecksumMismatch)
        );

        // Re-signed analyzer fingerprint mismatch rejected.
        let mut bad_fp = encoded.clone();
        bad_fp[16] ^= 0xFF;
        let payload_len = bad_fp.len() - CHECKSUM_BYTES;
        let new_hash = blake3::hash(&bad_fp[..payload_len]);
        bad_fp[payload_len..].copy_from_slice(new_hash.as_bytes());
        assert_eq!(
            Bm25Index::from_bytes(&bad_fp),
            Err(MicroIndexError::AnalyzerMismatch)
        );
    }
}
