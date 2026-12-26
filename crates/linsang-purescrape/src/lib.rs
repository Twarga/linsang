//! `linsang-purescrape` — streaming 256 KB reusable-arena HTML-to-evidence cleaner.
//!
//! Token budgeting uses a documented whitespace/word-budget proxy
//! ([`whitespace_word_count`]), emitting up to [`MAX_EVIDENCE_CARDS`] (`3`)
//! cards totaling at most [`MAX_EVIDENCE_TOKENS`] (`450`) proxy tokens.

pub mod arena;
pub mod entity;
pub mod evidence;
pub mod extract;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use arena::{ArenaScratch, ARENA_CAPACITY};
pub use entity::{decode_entities, decode_entities_into};
pub use evidence::{
    build_evidence_bundle, whitespace_word_count, EvidenceBundle, EvidenceCard, MAX_EVIDENCE_CARDS,
    MAX_EVIDENCE_TOKENS,
};
pub use extract::{extract_html, ScrapedPage};

/// Errors produced by [`PureScrape`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScrapeError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(&'static str),
    #[error("serialization error: {0}")]
    Serialization(String),
}

/// Configuration for [`PureScrape`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrapeConfig {
    /// Maximum evidence cards per page (clamped to [`MAX_EVIDENCE_CARDS`]).
    pub max_cards: usize,
    /// Maximum total proxy tokens per bundle (clamped to [`MAX_EVIDENCE_TOKENS`]).
    pub max_tokens: usize,
}

impl Default for ScrapeConfig {
    fn default() -> Self {
        Self {
            max_cards: MAX_EVIDENCE_CARDS,
            max_tokens: MAX_EVIDENCE_TOKENS,
        }
    }
}

/// Streaming HTML cleaner holding one fixed 256 KB [`ArenaScratch`] reused across pages.
pub struct PureScrape {
    config: ScrapeConfig,
    arena: ArenaScratch,
}

impl Default for PureScrape {
    fn default() -> Self {
        Self::new(ScrapeConfig::default()).expect("default ScrapeConfig is valid")
    }
}

impl PureScrape {
    /// Construct a cleaner with a single fixed 256 KB scratch arena.
    pub fn new(config: ScrapeConfig) -> Result<Self, ScrapeError> {
        if config.max_cards == 0 || config.max_tokens == 0 {
            return Err(ScrapeError::InvalidConfig(
                "max_cards and max_tokens must be >= 1",
            ));
        }
        Ok(Self {
            config: ScrapeConfig {
                max_cards: config.max_cards.min(MAX_EVIDENCE_CARDS),
                max_tokens: config.max_tokens.min(MAX_EVIDENCE_TOKENS),
            },
            arena: ArenaScratch::new(),
        })
    }

    /// Borrow the reusable 256 KB scratch arena for inspection or zero-reallocation checks.
    pub fn arena(&self) -> &ArenaScratch {
        &self.arena
    }

    /// Extract structured text blocks using the internal fixed scratch arena.
    pub fn scrape_bytes(&mut self, html: &[u8]) -> ScrapedPage {
        extract_html(html, &mut self.arena)
    }

    /// Extract and pack up to 3 query-ranked evidence cards capped at `<= 450` proxy tokens.
    pub fn extract_evidence(
        &mut self,
        url: &str,
        html: &[u8],
        query: Option<&str>,
    ) -> EvidenceBundle {
        let page = self.scrape_bytes(html);
        build_evidence_bundle(url, &page, query, self.config.max_cards, self.config.max_tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_boilerplate_scripts_styles_svg_nav_footer_aside_comments_and_cookie_banner() {
        let html = br#"<!doctype html>
        <html>
          <head>
            <title>Linsang Architecture &amp; Benchmarks</title>
            <meta property="article:published_time" content="2026-12-26" />
            <style>.hidden { display: none; }</style>
            <script>var secret = "ignore me"; if (a < b) { console.log(1); }</script>
          </head>
          <body>
            <!-- Hidden tracking comment with <p>fake prose</p> -->
            <header><a href="/">Brand Home</a></header>
            <nav><a href="/docs">Docs</a> <a href="/pricing">Pricing</a></nav>
            <div class="cookie-banner">We use cookies to track everything. Accept all cookies.</div>
            <svg><text>SVG NOISE</text></svg>
            <aside>Sidebar promo text</aside>
            <noscript>Please enable JavaScript</noscript>
            <main>
              <article>
                <p>Linsang runs locally in about one gigabyte of memory with zero cloud dependency.</p>
                <p>PureScrape keeps boilerplate out of small model prompts using a fixed arena.</p>
              </article>
            </main>
            <footer>Copyright 2026 Noise Footer</footer>
          </body>
        </html>"#;

        let mut scraper = PureScrape::default();
        let page = scraper.scrape_bytes(html);
        assert_eq!(page.title.as_deref(), Some("Linsang Architecture & Benchmarks"));
        assert_eq!(page.date.as_deref(), Some("2026-12-26"));

        let joined = page.blocks.join(" ");
        assert_ne!(page.content_blake3, [0u8; 32]);
        assert!(joined.contains("one gigabyte of memory"));
        assert!(joined.contains("fixed arena"));
        for banned in [
            "secret",
            "display: none",
            "fake prose",
            "Pricing",
            "We use cookies",
            "SVG NOISE",
            "Sidebar promo",
            "enable JavaScript",
            "Noise Footer",
        ] {
            assert!(!joined.contains(banned), "boilerplate leaked: {banned}");
        }
    }

    #[test]
    fn decodes_named_decimal_hex_entities_and_guards_invalid_codes() {
        let decoded = decode_entities(
            "A &amp; B &lt; C &gt; &quot;D&quot; &apos;E&apos; &#39;F&#39; &#x27;G&#x27; &mdash; &ndash; &hellip; &nbsp;end",
        );
        assert_eq!(
            decoded,
            "A & B < C > \"D\" 'E' 'F' 'G' \u{2014} \u{2013} \u{2026} \u{00A0}end"
        );
        // Invalid, surrogate, NUL, and huge numeric references pass through safely without panic.
        let unsafe_entities = decode_entities("&#0; &#xD800; &#999999999999; &#x110000; &unknown;");
        assert!(unsafe_entities.contains("&#0;"));
        assert!(unsafe_entities.contains("&#xD800;"));
        assert!(unsafe_entities.contains("&#999999999999;"));
        assert!(unsafe_entities.contains("&#x110000;"));
        assert!(unsafe_entities.contains("&unknown;"));
    }

    #[test]
    fn drops_low_text_to_link_density_link_farm_and_keeps_article_prose() {
        let html = br#"<html><body>
            <div>
              <a href="/1">One</a> <a href="/2">Two</a> <a href="/3">Three</a>
              <a href="/4">Four</a> <a href="/5">Five</a> <a href="/6">Six</a>
            </div>
            <p>Substantive engineering prose explains how bounded retrieval improves factual accuracy for compact local models without flooding context windows.</p>
        </body></html>"#;

        let mut scraper = PureScrape::default();
        let page = scraper.scrape_bytes(html);
        assert_eq!(page.blocks.len(), 1);
        assert!(page.blocks[0].contains("Substantive engineering prose"));
    }

    #[test]
    fn handles_malformed_unclosed_tags_and_invalid_utf8_without_panicking() {
        let mut raw = b"<html><title>Broken".to_vec();
        raw.extend_from_slice(&[0xFF, 0xFE, 0x80]);
        raw.extend_from_slice(b"</title><body><p>Good text with bad bytes: ");
        raw.extend_from_slice(&[0xF0, 0x28, 0x8C, 0x28]);
        raw.extend_from_slice(b" and <div unclosed=\"quote");

        let mut scraper = PureScrape::default();
        let page = scraper.scrape_bytes(&raw);
        assert!(!page.blocks.is_empty());
        assert!(page.blocks[0].contains("Good text with bad bytes:"));
        assert!(page.blocks[0].contains('\u{FFFD}'));
        assert!(page.title.as_deref().is_some_and(|t| t.contains("Broken")));
    }

    #[test]
    fn caps_evidence_strictly_at_3_cards_and_450_tokens() {
        let mut html = String::from("<html><title>Long Doc</title><body>");
        for idx in 0..8 {
            html.push_str("<p>");
            for w in 0..120 {
                html.push_str(&format!("topic{idx}word{w} "));
            }
            html.push_str("</p>");
        }
        html.push_str("</body></html>");

        let mut scraper = PureScrape::default();
        let bundle = scraper.extract_evidence(
            "https://example.org/doc",
            html.as_bytes(),
            Some("topic5word12"),
        );
        assert!(bundle.cards.len() <= MAX_EVIDENCE_CARDS);
        assert_eq!(bundle.cards.len(), 3);
        assert!(bundle.total_tokens <= MAX_EVIDENCE_TOKENS);
        assert_eq!(bundle.token_budget, MAX_EVIDENCE_TOKENS);
        assert_eq!(
            bundle.total_tokens,
            bundle.cards.iter().map(|c| c.token_count).sum::<usize>()
        );
        assert!(bundle.cards[0].snippet.contains("topic5word12"));
        let json = bundle.to_json().expect("serialize bundle");
        let decoded: EvidenceBundle = serde_json::from_str(&json).expect("deserialize bundle");
        assert_eq!(decoded, bundle);
    }

    #[test]
    fn reuses_single_256kb_arena_across_100_pages_with_zero_reallocation() {
        let html = br#"<html><title>Perf</title><time datetime="2026-12-01">Dec</time><body>
            <p>Deterministic extraction reuses one fixed 256 KB scratch buffer across every page.</p>
            <p>Zero heap growth keeps latency predictable even on modest laptops.</p>
        </body></html>"#;

        let mut scraper = PureScrape::default();
        assert_eq!(scraper.arena().capacity(), ARENA_CAPACITY);
        let initial_ptr = scraper.arena().as_ptr();
        let baseline = scraper.scrape_bytes(html);

        for run in 0..100 {
            let current = scraper.scrape_bytes(html);
            assert_eq!(scraper.arena().capacity(), ARENA_CAPACITY, "run {run}");
            assert_eq!(scraper.arena().as_ptr(), initial_ptr, "reallocated on run {run}");
            assert_eq!(current, baseline, "non-deterministic output on run {run}");
        }
        assert!(scraper.arena().high_water_bytes() > 0);
        assert!(scraper.arena().high_water_bytes() <= ARENA_CAPACITY);
    }

    #[test]
    fn handles_ampersand_flood_in_linear_time() {
        let mut html = Vec::with_capacity(512 * 1024 + 16);
        html.extend_from_slice(b"<html><body><p>");
        html.resize(html.len() + 512 * 1024, b'&');
        html.extend_from_slice(b"</p></body></html>");

        let start = std::time::Instant::now();
        let mut scraper = PureScrape::default();
        let page = scraper.scrape_bytes(&html);
        let elapsed = start.elapsed();

        assert!(
            elapsed < std::time::Duration::from_millis(500),
            "ampersand flood took {elapsed:?} (expected linear < 500ms)"
        );
        assert!(page.truncated);
        assert!(page.arena_bytes_used <= ARENA_CAPACITY);
    }

    #[test]
    fn handles_deeply_nested_skip_tags_without_unbounded_growth() {
        let mut html = String::from("<html><body>");
        for _ in 0..1000 {
            html.push_str("<div class=\"cookie-banner\">noise ");
        }
        for _ in 0..1000 {
            html.push_str("</div>");
        }
        html.push_str("<p>Surviving article paragraph after deep boilerplate.</p></body></html>");

        let mut scraper = PureScrape::default();
        let page = scraper.scrape_bytes(html.as_bytes());
        assert_eq!(
            page.blocks,
            vec!["Surviving article paragraph after deep boilerplate."]
        );
    }

    #[test]
    fn handles_whitespace_only_date_attributes_without_panicking() {
        let mut scraper = PureScrape::default();

        let empty_dates = br#"<html><head><meta property="date" content="   "></head>
            <body><time datetime="  	 ">x</time><p>Clean body prose.</p></body></html>"#;
        let page1 = scraper.scrape_bytes(empty_dates);
        assert_eq!(page1.date, None);
        assert_eq!(page1.blocks, vec!["x", "Clean body prose."]);

        let fallback_date = br#"<html><head><meta property="date" content="   "></head>
            <body><time datetime=" 2026-12-26 ">Dec</time><p>Body.</p></body></html>"#;
        let page2 = scraper.scrape_bytes(fallback_date);
        assert_eq!(page2.date.as_deref(), Some("2026-12-26"));
        assert_eq!(page2.blocks, vec!["Dec", "Body."]);
    }
}
