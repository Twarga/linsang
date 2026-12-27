//! `linsang-kb-pack` — bundles JSONL knowledge articles into verified offline
//! `.lnsg-kb` ZeroPack cartridges combining `MicroIndex` (BM25-first) and
//! independently checksummed Zstd passage blocks.

use std::path::Path;

use linsang_microindex::{
    analyzer_fingerprint, ArticleInput, EvidencePacket, MicroIndex, MicroIndexConfig,
    MicroIndexError, SearchMode, SectionInput,
};
use linsang_zeropack::{
    Compression, ModuleKind, SectionType, ZeroPackError, ZeroPackPack, ZeroPackWriter,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Model-agnostic manifest recorded inside `MANIFEST_JSON` of a `.lnsg-kb` pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KbManifest {
    pub format_version: u32,
    pub pack_name: String,
    pub description: String,
    pub article_count: usize,
    pub passage_count: usize,
    pub analyzer_fingerprint_hex: String,
    pub corpus_blake3_hex: String,
}

#[derive(Debug, Deserialize)]
struct RawSection {
    #[serde(default = "default_section_title")]
    section_title: String,
    text: String,
}

fn default_section_title() -> String {
    "Overview".to_string()
}

#[derive(Debug, Deserialize)]
struct RawArticle {
    article_id: String,
    #[serde(default)]
    sections: Vec<RawSection>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

/// Errors produced by `linsang-kb-pack`.
#[derive(Debug, Error)]
pub enum KbPackError {
    #[error("empty input corpus")]
    EmptyCorpus,
    #[error("invalid JSONL input: {0}")]
    InvalidInput(String),
    #[error("serialization error: {0}")]
    Serialization(String),
    #[error("microindex error: {0}")]
    MicroIndex(#[from] MicroIndexError),
    #[error("zeropack error: {0}")]
    ZeroPack(#[from] ZeroPackError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

fn parse_articles_jsonl(jsonl_bytes: &[u8]) -> Result<Vec<ArticleInput>, KbPackError> {
    let text = std::str::from_utf8(jsonl_bytes)
        .map_err(|e| KbPackError::InvalidInput(format!("input is not valid UTF-8: {e}")))?;
    let mut articles = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let raw: RawArticle = serde_json::from_str(trimmed)
            .map_err(|e| KbPackError::InvalidInput(format!("line {}: {e}", idx + 1)))?;
        let sections = if !raw.sections.is_empty() {
            raw.sections
                .into_iter()
                .map(|s| SectionInput::new(s.section_title, s.text))
                .collect()
        } else if let Some(body) = raw.text {
            let sec_title = raw.title.unwrap_or_else(default_section_title);
            vec![SectionInput::new(sec_title, body)]
        } else {
            return Err(KbPackError::InvalidInput(format!(
                "line {}: article '{}' missing both sections and text",
                idx + 1,
                raw.article_id
            )));
        };
        articles.push(ArticleInput {
            article_id: raw.article_id,
            sections,
        });
    }
    if articles.is_empty() {
        return Err(KbPackError::EmptyCorpus);
    }
    Ok(articles)
}

/// Pack JSONL articles into a verified BM25-first `.lnsg-kb` ZeroPack file.
pub fn pack_jsonl_to_lnsg_kb(
    jsonl_bytes: &[u8],
    pack_name: &str,
    description: &str,
    out_path: impl AsRef<Path>,
) -> Result<KbManifest, KbPackError> {
    let articles = parse_articles_jsonl(jsonl_bytes)?;
    let config = MicroIndexConfig {
        enable_binary_branch: false,
        ..MicroIndexConfig::default()
    };
    let index = MicroIndex::from_articles(&articles, config)?;
    let index_bytes = index.to_bytes();

    let mut passages_jsonl = Vec::new();
    for passage in index.passages() {
        let line = serde_json::to_vec(passage)
            .map_err(|e| KbPackError::Serialization(e.to_string()))?;
        passages_jsonl.extend_from_slice(&line);
        passages_jsonl.push(b'\n');
    }

    let corpus_blake3_hex = blake3::hash(&passages_jsonl).to_hex().to_string();
    let analyzer_fingerprint_hex = blake3::Hash::from(analyzer_fingerprint()).to_hex().to_string();
    let manifest = KbManifest {
        format_version: 1,
        pack_name: pack_name.to_string(),
        description: description.to_string(),
        article_count: articles.len(),
        passage_count: index.passage_count(),
        analyzer_fingerprint_hex,
        corpus_blake3_hex,
    };
    let manifest_bytes =
        serde_json::to_vec(&manifest).map_err(|e| KbPackError::Serialization(e.to_string()))?;

    let mut writer = ZeroPackWriter::new(ModuleKind::Knowledge);
    writer.add_section(SectionType::ManifestJson, Compression::Raw, manifest_bytes)?;
    writer.add_section(SectionType::MicroIndexDb, Compression::Raw, index_bytes)?;
    writer.add_section(
        SectionType::KbZstdBlocks,
        Compression::Zstd,
        passages_jsonl,
    )?;
    writer.write(out_path)?;
    Ok(manifest)
}

/// Open, verify, and query a `.lnsg-kb` ZeroPack file returning a `<= 450`-token evidence packet.
pub fn query_kb_pack(
    pack_path: impl AsRef<Path>,
    query: &str,
    top_k: usize,
    max_tokens: usize,
) -> Result<EvidencePacket, KbPackError> {
    let pack = ZeroPackPack::open(pack_path)?;
    pack.verify_all_sections()?;
    let index_bytes = pack.raw_section(SectionType::MicroIndexDb)?;
    let index = MicroIndex::from_bytes(index_bytes)?;
    let packet = index.build_evidence(query, top_k, SearchMode::Bm25Only, max_tokens)?;
    Ok(packet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn packs_verifies_and_queries_20_articles_round_trip() {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let topics = [
            ("zeropack", "ZeroPack stores immutable LoRA weights with BLAKE3 digests and Zstd frames."),
            ("microindex", "MicroIndex uses BM25-first passage retrieval with explicit little-endian files."),
            ("purescrape", "PureScrape cleans messy HTML scripts and cookie banners in a fixed 256 KB arena."),
            ("deltalock", "DeltaLock validates document patches sequentially against optimistic revisions."),
            ("siteforge", "SiteForge compiles eighteen responsive editorial blocks verified for WCAG contrast."),
            ("docvault", "DocVault checks invoice arithmetic using exact integer cents and ISO calendar rules."),
            ("autogear", "AutoGear probes Metal, CUDA, Vulkan, or CPU SIMD backends and disables reasoning."),
            ("tokenjump", "TokenJump fast-forwards deterministic grammar tokens using one shared token history."),
            ("prefixfreeze", "PrefixFreeze caches local hybrid states keyed by model, adapters, and tokenizer."),
            ("humanvoice", "HumanVoice reduces repetitive template phrasing across unseen social media authors."),
            ("dflash2", "DFlash2 speculative drafting stays off until intermediate hidden states are exposed."),
            ("luau_bridge", "Permissioned Luau scripts run inside capped memory and instruction budgets."),
            ("tlab_proof", "Real laptop benchmarks measure CPU throughput without relying on server GPUs."),
            ("warm_obsidian", "Warm Obsidian dark mode pairs calm neutral grays with a restrained ember accent."),
            ("archival_paper", "Archival Paper light mode pairs serif display headlines with crisp hairlines."),
            ("wikimini", "Wiki-Mini keeps everyday encyclopedia passages compressed on SSD at zero idle RAM."),
            ("probe_heads", "Optional sub-500 KB probe heads classify routes directly from final hidden states."),
            ("tos_firewall", "The lab governor blocks training tasks from closed chat subscriptions automatically."),
            ("release_audit", "Final release checks confirm zero memory-safety defects before publishing weights."),
            ("launch_film", "The seventy-five second film presents local efficiency with kinetic typography."),
        ];
        let mut jsonl = String::new();
        for (id, body) in topics {
            let line = serde_json::json!({
                "article_id": id,
                "sections": [{ "section_title": "Summary", "text": body }]
            });
            jsonl.push_str(&line.to_string());
            jsonl.push('\n');
        }

        let out_path = std::env::temp_dir().join(format!(
            "linsang-kb-pack-test-{}-{}.lnsg-kb",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let manifest = pack_jsonl_to_lnsg_kb(
            jsonl.as_bytes(),
            "wiki-test",
            "20-article round-trip smoke pack",
            &out_path,
        )
        .expect("pack kb");
        assert_eq!(manifest.article_count, 20);
        assert_eq!(manifest.passage_count, 20);

        let pack = ZeroPackPack::open(&out_path).expect("open kb");
        assert_eq!(pack.kind(), ModuleKind::Knowledge);
        let (block0, next) = pack.kb_block(0).expect("decompress block 0");
        assert!(!block0.is_empty());
        assert!(next > 0);

        let packet = query_kb_pack(&out_path, "invoice integer cents ISO calendar", 3, 450)
            .expect("query kb");
        assert!(packet.token_count <= 450);
        assert!(!packet.sources.is_empty());
        assert_eq!(packet.sources[0].article_id, "docvault");
        assert!(packet.rendered.contains("[SRC-1 | docvault / Summary]"));

        let _ = fs::remove_file(&out_path);
    }
}
