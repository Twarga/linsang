//! Evidence packet builder with `[SRC-n | article_id / section_title]` citations.
//!
//! Token budgeting uses the documented whitespace/word-budget proxy from
//! [`crate::chunk::whitespace_word_count`]: Unicode whitespace-separated words
//! over the entire rendered packet (including citation headers). The hard cap
//! is strictly `<= 450` proxy tokens. This is a deterministic, tokenizer-agnostic
//! approximation, not the LFM3 subword tokenizer.

use serde::{Deserialize, Serialize};

use crate::chunk::{whitespace_word_count, word_spans, Passage};
use crate::{MicroIndexError, SearchHit};

/// Hard upper bound on whitespace/word-proxy tokens in an evidence packet.
pub const EVIDENCE_TOKEN_CAP: usize = 450;

/// Upper bound on candidate hits considered when packing evidence.
pub(crate) const MAX_EVIDENCE_SOURCES: usize = 128;

/// One cited passage inside an [`EvidencePacket`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceSource {
    /// 1-based citation rank (`SRC-{rank}`).
    pub rank: usize,
    /// Passage provenance identifier.
    pub passage_id: String,
    /// Owning article identifier.
    pub article_id: String,
    /// Section title.
    pub section_title: String,
    /// Retrieval score carried from the search hit.
    pub score: f32,
    /// Whitespace/word-proxy token count of `text` (the excerpt actually packed).
    pub token_count: usize,
    /// Passage text (or word-boundary excerpt if the budget required truncation).
    pub text: String,
}

/// Evidence assembled from top-ranked passages within a hard token cap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidencePacket {
    /// Original query string.
    pub query: String,
    /// Rendered evidence text containing citations and excerpts.
    pub rendered: String,
    /// Cited sources in citation order.
    pub sources: Vec<EvidenceSource>,
    /// Total whitespace/word-proxy token count of `rendered`.
    pub token_count: usize,
    /// Effective budget applied (always `<= 450`).
    pub token_budget: usize,
}

impl EvidencePacket {
    /// Serialize this evidence packet to pretty JSON.
    pub fn to_json(&self) -> Result<String, MicroIndexError> {
        serde_json::to_string_pretty(self)
            .map_err(|error| MicroIndexError::Serialization(error.to_string()))
    }
}

fn truncate_to_word_budget(text: &str, max_words: usize) -> String {
    if max_words == 0 {
        return String::new();
    }
    let spans = word_spans(text);
    if spans.is_empty() {
        return String::new();
    }
    let take = max_words.min(spans.len());
    let start = spans[0].0;
    let end = spans[take - 1].1;
    text[start..end].to_string()
}

/// Pack ranked passages into an evidence packet with a hard `<= 450` token cap.
///
/// `max_tokens` is clamped to [`EVIDENCE_TOKEN_CAP`]. Passages are considered
/// in hit order; a passage is packed whole when it fits, otherwise it is
/// truncated at a word boundary to fill the remaining budget.
pub fn build_evidence_packet(
    query: &str,
    hits: &[SearchHit],
    passages: &[Passage],
    max_tokens: usize,
) -> Result<EvidencePacket, MicroIndexError> {
    let token_budget = max_tokens.min(EVIDENCE_TOKEN_CAP);
    let mut rendered = String::new();
    let mut sources: Vec<EvidenceSource> = Vec::new();
    let mut used_words = 0usize;

    for hit in hits {
        let passage_index = usize::try_from(hit.passage_index)
            .map_err(|_| MicroIndexError::InvalidData("passage index overflow"))?;
        let Some(passage) = passages.get(passage_index) else {
            return Err(MicroIndexError::InvalidData(
                "search hit references a missing passage",
            ));
        };
        let passage_words = whitespace_word_count(&passage.text);
        if passage_words == 0 {
            continue;
        }
        let next_rank = sources.len() + 1;
        let article_id = &passage.article_id;
        let section_title = &passage.section_title;
        let header = format!("[SRC-{next_rank} | {article_id} / {section_title}]");
        let header_words = whitespace_word_count(&header);
        let remaining = token_budget.saturating_sub(used_words);
        if remaining <= header_words {
            break;
        }
        let available_text_words = remaining - header_words;
        let include_words = passage_words.min(available_text_words);
        let excerpt = if include_words == passage_words {
            passage.text.clone()
        } else {
            truncate_to_word_budget(&passage.text, include_words)
        };
        let excerpt_words = whitespace_word_count(&excerpt);
        let block_words = header_words + excerpt_words;
        if used_words + block_words > token_budget {
            break;
        }
        if !rendered.is_empty() {
            rendered.push_str("\n\n");
        }
        rendered.push_str(&header);
        rendered.push('\n');
        rendered.push_str(&excerpt);
        used_words += block_words;
        sources.push(EvidenceSource {
            rank: next_rank,
            passage_id: passage.passage_id.clone(),
            article_id: passage.article_id.clone(),
            section_title: passage.section_title.clone(),
            score: hit.score,
            token_count: excerpt_words,
            text: excerpt,
        });
        if used_words >= token_budget {
            break;
        }
    }

    let token_count = whitespace_word_count(&rendered);
    if token_count > token_budget || token_count > EVIDENCE_TOKEN_CAP {
        return Err(MicroIndexError::InvalidData(
            "evidence packet exceeded the token budget",
        ));
    }
    Ok(EvidencePacket {
        query: query.to_string(),
        rendered,
        sources,
        token_count,
        token_budget,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::Passage;

    fn passage(index: usize, article: &str, section: &str, words: usize) -> Passage {
        let text = (0..words)
            .map(|word| format!("word{index}x{word}"))
            .collect::<Vec<String>>()
            .join(" ");
        Passage {
            passage_id: format!("{article}:0:{index}"),
            article_id: article.to_string(),
            section_title: section.to_string(),
            token_count: u32::try_from(words).unwrap_or(u32::MAX),
            text,
        }
    }

    fn hit(index: u32) -> SearchHit {
        SearchHit {
            passage_id: format!("a{index}:0:0"),
            article_id: format!("a{index}"),
            section_title: "Section".to_string(),
            passage_index: index,
            score: 1.0 / (index as f32 + 1.0),
        }
    }

    #[test]
    fn evidence_packet_caps_strictly_at_450_tokens() {
        let passages: Vec<Passage> = (0..10)
            .map(|index| passage(index, &format!("article-{index}"), "Overview", 120))
            .collect();
        let hits: Vec<SearchHit> = (0..10).map(|index| hit(index as u32)).collect();
        let packet = build_evidence_packet("query", &hits, &passages, 10_000).expect("packet");
        assert_eq!(packet.token_budget, EVIDENCE_TOKEN_CAP);
        assert_eq!(packet.token_count, EVIDENCE_TOKEN_CAP);
        assert_eq!(packet.token_count, whitespace_word_count(&packet.rendered));
        assert_eq!(packet.sources.len(), 4);
        assert!(packet.rendered.contains("[SRC-1 | article-0 / Overview]"));
        assert_eq!(packet.sources[0].rank, 1);
        assert_eq!(packet.sources[0].article_id, "article-0");
        assert_eq!(packet.sources[0].section_title, "Overview");
        assert_eq!(packet.sources[3].rank, 4);
        assert_eq!(packet.sources[3].token_count, 70);
    }

    #[test]
    fn evidence_builder_truncates_on_word_boundary_within_budget() {
        let passages = vec![passage(0, "art", "Sec", 50)];
        let hits = vec![hit(0)];
        let packet = build_evidence_packet("q", &hits, &passages, 20).expect("packet");
        assert_eq!(packet.token_budget, 20);
        assert_eq!(packet.token_count, 20);
        assert_eq!(packet.sources.len(), 1);
        assert_eq!(packet.sources[0].token_count, 15);
        let words: Vec<&str> = packet.sources[0].text.split_whitespace().collect();
        assert_eq!(words.len(), 15);
        assert_eq!(words[0], "word0x0");
        assert_eq!(words[14], "word0x14");
    }

    #[test]
    fn evidence_builder_handles_empty_hits_and_tiny_budgets() {
        let passages = vec![passage(0, "art", "Sec", 10)];
        let hits = vec![hit(0)];
        let empty = build_evidence_packet("q", &[], &passages, 100).expect("empty");
        assert!(empty.sources.is_empty());
        assert!(empty.rendered.is_empty());
        assert_eq!(empty.token_count, 0);
        let tiny = build_evidence_packet("q", &hits, &passages, 1).expect("tiny");
        assert!(tiny.sources.is_empty());
        assert_eq!(tiny.token_count, 0);
        assert_eq!(tiny.token_budget, 1);
        let missing = build_evidence_packet("q", &[hit(5)], &passages, 100);
        assert!(matches!(missing, Err(MicroIndexError::InvalidData(_))));
    }

    #[test]
    fn evidence_packet_json_round_trips() {
        let passages = vec![passage(0, "art", "Sec", 10)];
        let packet = build_evidence_packet("query", &[hit(0)], &passages, 450).expect("packet");
        let json = packet.to_json().expect("json");
        let decoded: EvidencePacket = serde_json::from_str(&json).expect("decode json");
        assert_eq!(decoded, packet);
    }
}
