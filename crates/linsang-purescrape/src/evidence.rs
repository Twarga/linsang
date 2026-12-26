//! Passage selection and strict token-budgeted evidence card builder.
//!
//! Token counts use a documented whitespace/word-budget proxy
//! ([`whitespace_word_count`]): Unicode whitespace-separated words.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::extract::ScrapedPage;

/// Hard maximum number of evidence cards emitted per page.
pub const MAX_EVIDENCE_CARDS: usize = 3;

/// Hard maximum total proxy tokens across all emitted evidence cards.
pub const MAX_EVIDENCE_TOKENS: usize = 450;

const MAX_PASSAGE_WORDS: usize = 150;

/// Single compact cited evidence card ready for a small model prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceCard {
    pub title: Option<String>,
    pub url: String,
    pub date: Option<String>,
    pub snippet: String,
    pub token_count: usize,
}

/// Complete evidence bundle bounded to `<= 3` cards and `<= 450` proxy tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceBundle {
    pub url: String,
    pub title: Option<String>,
    pub date: Option<String>,
    pub cards: Vec<EvidenceCard>,
    pub total_tokens: usize,
    pub token_budget: usize,
    pub truncated_arena: bool,
}

impl EvidenceBundle {
    /// Serialize this evidence bundle to pretty JSON.
    pub fn to_json(&self) -> Result<String, crate::ScrapeError> {
        serde_json::to_string_pretty(self)
            .map_err(|e| crate::ScrapeError::Serialization(e.to_string()))
    }
}

/// Documented whitespace/word-budget proxy for token counts.
pub fn whitespace_word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn word_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(s) = start.take() {
                spans.push((s, idx));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        spans.push((s, text.len()));
    }
    spans
}

fn truncate_words(text: &str, max_words: usize) -> String {
    if max_words == 0 {
        return String::new();
    }
    let spans = word_spans(text);
    if spans.is_empty() {
        return String::new();
    }
    let take = max_words.min(spans.len());
    text[spans[0].0..spans[take - 1].1].to_string()
}

fn tokenize_lower(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                cur.push(lower);
            }
        } else if !cur.is_empty() {
            if cur.chars().count() >= 2 {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if !cur.is_empty() && cur.chars().count() >= 2 {
        out.push(cur);
    }
    out
}

fn split_candidates(blocks: &[String]) -> Vec<String> {
    let mut candidates = Vec::new();
    for block in blocks {
        let spans = word_spans(block);
        if spans.is_empty() {
            continue;
        }
        if spans.len() <= MAX_PASSAGE_WORDS {
            candidates.push(block.clone());
        } else {
            for chunk in spans.chunks(MAX_PASSAGE_WORDS) {
                let s = chunk[0].0;
                let e = chunk[chunk.len() - 1].1;
                candidates.push(block[s..e].to_string());
            }
        }
    }
    candidates
}

fn score_candidates(candidates: &[String], query: &str) -> Vec<(usize, f32)> {
    let mut q_terms = tokenize_lower(query);
    q_terms.sort_unstable();
    q_terms.dedup();
    if q_terms.is_empty() {
        return (0..candidates.len()).map(|i| (i, 0.0)).collect();
    }

    let n = candidates.len() as f32;
    let doc_tokens: Vec<Vec<String>> = candidates.iter().map(|c| tokenize_lower(c)).collect();
    let avg_dl = (doc_tokens.iter().map(Vec::len).sum::<usize>() as f32 / n.max(1.0)).max(1.0);

    let mut df: HashMap<&str, usize> = HashMap::new();
    for tokens in &doc_tokens {
        for term in &q_terms {
            if tokens.iter().any(|t| t == term) {
                *df.entry(term.as_str()).or_insert(0) += 1;
            }
        }
    }

    let k1 = 1.2f32;
    let b = 0.75f32;
    let mut scored: Vec<(usize, f32)> = doc_tokens
        .iter()
        .enumerate()
        .map(|(idx, tokens)| {
            let dl = tokens.len() as f32;
            let mut score = 0.0f32;
            for term in &q_terms {
                let tf = tokens.iter().filter(|t| *t == term).count() as f32;
                if tf == 0.0 {
                    continue;
                }
                let doc_freq = *df.get(term.as_str()).unwrap_or(&0) as f32;
                let idf = ((n - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                let norm = k1 * (1.0 - b + b * (dl / avg_dl));
                score += idf * ((tf * (k1 + 1.0)) / (tf + norm));
            }
            (idx, score)
        })
        .collect();

    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    scored
}

/// Build an [`EvidenceBundle`] bounded strictly to `<= 3` cards and `<= 450` proxy tokens.
pub fn build_evidence_bundle(
    url: &str,
    page: &ScrapedPage,
    query: Option<&str>,
    max_cards: usize,
    max_tokens: usize,
) -> EvidenceBundle {
    let card_cap = max_cards.min(MAX_EVIDENCE_CARDS);
    let token_budget = max_tokens.min(MAX_EVIDENCE_TOKENS);
    let candidates = split_candidates(&page.blocks);

    let ordered: Vec<usize> = match query {
        Some(q) if !q.trim().is_empty() => score_candidates(&candidates, q)
            .into_iter()
            .map(|(idx, _)| idx)
            .collect(),
        _ => (0..candidates.len()).collect(),
    };

    let mut cards = Vec::with_capacity(card_cap);
    let mut total_tokens = 0usize;

    for idx in ordered {
        if cards.len() >= card_cap || total_tokens >= token_budget {
            break;
        }
        let remaining = token_budget - total_tokens;
        let cand = &candidates[idx];
        let cand_words = whitespace_word_count(cand);
        if cand_words == 0 {
            continue;
        }
        let snippet = if cand_words <= remaining {
            cand.clone()
        } else {
            truncate_words(cand, remaining)
        };
        let snippet_tokens = whitespace_word_count(&snippet);
        if snippet_tokens == 0 {
            continue;
        }
        total_tokens += snippet_tokens;
        cards.push(EvidenceCard {
            title: page.title.clone(),
            url: url.to_string(),
            date: page.date.clone(),
            snippet,
            token_count: snippet_tokens,
        });
    }

    EvidenceBundle {
        url: url.to_string(),
        title: page.title.clone(),
        date: page.date.clone(),
        cards,
        total_tokens,
        token_budget,
        truncated_arena: page.truncated,
    }
}
