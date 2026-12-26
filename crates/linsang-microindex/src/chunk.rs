//! Deterministic passage chunking with bounded chunk size and stable provenance.
//!
//! Token counts in this module use a documented whitespace/word budget proxy:
//! [`whitespace_word_count`] counts Unicode whitespace-separated words. It is
//! deterministic and tokenizer-agnostic, not the LFM3 subword tokenizer.

use serde::{Deserialize, Serialize};

use crate::MicroIndexError;

/// Default maximum whitespace-word proxy tokens per passage chunk.
pub const DEFAULT_CHUNK_MAX_TOKENS: usize = 120;

/// A passage-level index unit with deterministic provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    /// Deterministic identifier: `{article_id}:{section_index}:{chunk_index}`.
    pub passage_id: String,
    /// Owning article identifier.
    pub article_id: String,
    /// Section title inherited from the source section.
    pub section_title: String,
    /// Passage text bounded to the chunker's max token budget.
    pub text: String,
    /// Whitespace/word-budget proxy token count for `text`.
    pub token_count: u32,
}

/// A section supplied to the passage chunker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionInput {
    /// Section title preserved in every chunk's provenance.
    pub section_title: String,
    /// Section body text.
    pub text: String,
}

impl SectionInput {
    /// Construct a section input.
    pub fn new(section_title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            section_title: section_title.into(),
            text: text.into(),
        }
    }
}

/// An article supplied to the passage chunker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleInput {
    /// Stable article identifier.
    pub article_id: String,
    /// Ordered article sections.
    pub sections: Vec<SectionInput>,
}

impl ArticleInput {
    /// Construct an article with no sections yet.
    pub fn new(article_id: impl Into<String>) -> Self {
        Self {
            article_id: article_id.into(),
            sections: Vec::new(),
        }
    }

    /// Append a section and return the updated article.
    pub fn with_section(
        mut self,
        section_title: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.sections.push(SectionInput::new(section_title, text));
        self
    }
}

/// Documented whitespace/word-budget proxy for token counts.
///
/// Splits on Unicode whitespace and counts non-empty words. This proxy is used
/// consistently by chunk sizing and the `<= 450` token evidence budget; it is
/// deterministic and independent of any model tokenizer.
pub fn whitespace_word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

pub(crate) fn word_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (index, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(span_start) = start.take() {
                spans.push((span_start, index));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(span_start) = start {
        spans.push((span_start, text.len()));
    }
    spans
}

/// Deterministic passage chunker with a hard per-passage token bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassageChunker {
    max_tokens: usize,
}

impl Default for PassageChunker {
    fn default() -> Self {
        Self {
            max_tokens: DEFAULT_CHUNK_MAX_TOKENS,
        }
    }
}

impl PassageChunker {
    /// Create a chunker with a maximum whitespace-word budget per passage.
    pub fn new(max_tokens: usize) -> Result<Self, MicroIndexError> {
        if max_tokens == 0 || u32::try_from(max_tokens).is_err() {
            return Err(MicroIndexError::InvalidConfig(
                "chunk max_tokens must be between 1 and u32::MAX".to_string(),
            ));
        }
        Ok(Self { max_tokens })
    }

    /// Return the configured maximum tokens per passage.
    pub fn max_tokens(&self) -> usize {
        self.max_tokens
    }

    /// Chunk multiple articles in input order.
    pub fn chunk_articles(&self, articles: &[ArticleInput]) -> Vec<Passage> {
        let mut out = Vec::new();
        for article in articles {
            self.chunk_article_into(article, &mut out);
        }
        out
    }

    /// Chunk a single article in section order.
    pub fn chunk_article(&self, article: &ArticleInput) -> Vec<Passage> {
        let mut out = Vec::new();
        self.chunk_article_into(article, &mut out);
        out
    }

    fn chunk_article_into(&self, article: &ArticleInput, out: &mut Vec<Passage>) {
        let article_id = &article.article_id;
        for (section_index, section) in article.sections.iter().enumerate() {
            let spans = word_spans(&section.text);
            if spans.is_empty() {
                continue;
            }
            for (chunk_index, window) in spans.chunks(self.max_tokens).enumerate() {
                let start = window[0].0;
                let end = window[window.len() - 1].1;
                out.push(Passage {
                    passage_id: format!("{article_id}:{section_index}:{chunk_index}"),
                    article_id: article.article_id.clone(),
                    section_title: section.section_title.clone(),
                    text: section.text[start..end].to_string(),
                    token_count: u32::try_from(window.len()).unwrap_or(u32::MAX),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunker_bounds_chunks_and_preserves_provenance() {
        let text = (1..=25)
            .map(|i| format!("word{i}"))
            .collect::<Vec<String>>()
            .join(" ");
        let article = ArticleInput::new("article-7").with_section("Methods", text);
        let chunker = PassageChunker::new(10).expect("valid chunker");
        let passages = chunker.chunk_article(&article);

        assert_eq!(passages.len(), 3);
        assert_eq!(passages[0].passage_id, "article-7:0:0");
        assert_eq!(passages[1].passage_id, "article-7:0:1");
        assert_eq!(passages[2].passage_id, "article-7:0:2");
        assert_eq!(passages[0].article_id, "article-7");
        assert_eq!(passages[0].section_title, "Methods");
        assert!(passages.iter().all(|passage| passage.token_count <= 10));
        assert_eq!(passages[0].token_count, 10);
        assert_eq!(passages[2].token_count, 5);

        let combined: Vec<String> = passages
            .iter()
            .flat_map(|passage| passage.text.split_whitespace().map(String::from))
            .collect();
        let expected: Vec<String> = (1..=25).map(|i| format!("word{i}")).collect();
        assert_eq!(combined, expected);
    }

    #[test]
    fn chunker_is_deterministic_and_handles_multiple_sections() {
        let article = ArticleInput::new("a1")
            .with_section("Intro", "one two three four")
            .with_section("Empty", "   ")
            .with_section("Body", "alpha beta gamma delta epsilon");
        let chunker = PassageChunker::new(3).expect("chunker");
        let first = chunker.chunk_article(&article);
        let second = chunker.chunk_article(&article);
        assert_eq!(first, second);
        assert_eq!(first.len(), 4);
        assert_eq!(first[0].passage_id, "a1:0:0");
        assert_eq!(first[1].passage_id, "a1:0:1");
        assert_eq!(first[2].passage_id, "a1:2:0");
        assert_eq!(first[3].passage_id, "a1:2:1");
        assert_eq!(first[2].section_title, "Body");
    }

    #[test]
    fn whitespace_word_proxy_counts_unicode_whitespace() {
        assert_eq!(whitespace_word_count("  one\t two\nthree "), 3);
        assert_eq!(whitespace_word_count("   "), 0);
    }

    #[test]
    fn invalid_chunk_budget_is_rejected() {
        assert!(PassageChunker::new(0).is_err());
        assert!(PassageChunker::new(DEFAULT_CHUNK_MAX_TOKENS).is_ok());
        assert_eq!(PassageChunker::default().max_tokens(), DEFAULT_CHUNK_MAX_TOKENS);
    }
}
