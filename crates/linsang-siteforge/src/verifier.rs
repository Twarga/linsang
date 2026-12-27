//! Deterministic Rust `SiteVerifier` checking structure, WCAG contrast,
//! `unslop` craft rules, and link security. Also serves as Phase 2 RLVR reward.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::blocks::{BlockKind, BlockSpec, NavLink, SiteDocument};
use crate::compiler::{compile_site, sanitize_url};
use crate::theme::{contrast_ratio, pick_accent_ink};

/// A single structured verification error or warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyIssue {
    pub code: String,
    pub block_id: Option<String>,
    pub message: String,
}

/// Deterministic output of [`verify_site`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerificationReport {
    pub passed: bool,
    pub score: f32,
    pub errors: Vec<VerifyIssue>,
    pub warnings: Vec<VerifyIssue>,
}

const BANNED_HYPE_PHRASES: &[&str] = &[
    "supercharge",
    "revolutionize",
    "game-changing",
    "unlock the power",
    "seamless magic",
];

const PLACEHOLDER_PHRASES: &[&str] = &["lorem ipsum", "[insert", "123,456", "tbd"];

const FORBIDDEN_CSS_TOKENS: &[&str] = &[
    "linear-gradient(",
    "animate-pulse",
    "font-weight: 800",
    "font-weight: 900",
];

fn contains_emoji(s: &str) -> bool {
    s.chars().any(|ch| {
        let code = ch as u32;
        (0x1F300..=0x1FAFF).contains(&code) || (0x2600..=0x27BF).contains(&code)
    })
}

fn push_err(errors: &mut Vec<VerifyIssue>, code: &str, block_id: Option<&str>, msg: impl Into<String>) {
    errors.push(VerifyIssue {
        code: code.to_string(),
        block_id: block_id.map(String::from),
        message: msg.into(),
    });
}

fn check_chrome_text(errors: &mut Vec<VerifyIssue>, id: &str, field: &str, text: &str, forbid_bang: bool) {
    if contains_emoji(text) {
        push_err(errors, "emoji_in_chrome", Some(id), format!("{field} contains an emoji"));
    }
    if forbid_bang && text.contains('!') {
        push_err(errors, "exclamation_in_chrome", Some(id), format!("{field} contains '!'"));
    }
    let lower = text.to_ascii_lowercase();
    for phrase in BANNED_HYPE_PHRASES {
        if lower.contains(phrase) {
            push_err(
                errors,
                "hype_copy",
                Some(id),
                format!("{field} contains banned hype phrase '{phrase}'"),
            );
        }
    }
    for placeholder in PLACEHOLDER_PHRASES {
        if lower.contains(placeholder) {
            push_err(
                errors,
                "placeholder_copy",
                Some(id),
                format!("{field} contains placeholder text '{placeholder}'"),
            );
        }
    }
}

fn check_link(errors: &mut Vec<VerifyIssue>, id: &str, field: &str, link: &NavLink) {
    check_chrome_text(errors, id, field, &link.label, true);
    if link.label.chars().count() > 28 {
        push_err(
            errors,
            "cta_too_long",
            Some(id),
            format!("{field} label exceeds 28 chars"),
        );
    }
    if sanitize_url(&link.href).is_none() {
        push_err(
            errors,
            "unsafe_url",
            Some(id),
            format!("{field} href '{}' is unsafe or invalid", link.href),
        );
    }
}

/// Verify a [`SiteDocument`] deterministically and produce a continuous `0.0..=1.0` reward score.
pub fn verify_site(doc: &SiteDocument) -> VerificationReport {
    let mut errors = Vec::new();
    let warnings = Vec::new();

    if doc.blocks.len() < 3 {
        push_err(&mut errors, "too_few_blocks", None, "document must contain at least 3 blocks");
    }

    let mut seen_ids = HashSet::new();
    let mut hero_count = 0usize;
    let mut footer_count = 0usize;

    for site_block in &doc.blocks {
        let id = site_block.id.as_str();
        if !seen_ids.insert(id) {
            push_err(&mut errors, "duplicate_block_id", Some(id), "duplicate block ID");
        }
        match site_block.block.kind() {
            BlockKind::HeroSplit | BlockKind::HeroEditorial => hero_count += 1,
            BlockKind::FooterMinimal => footer_count += 1,
            _ => {}
        }

        match &site_block.block {
            BlockSpec::NavQuiet {
                brand,
                links,
                action,
            } => {
                check_chrome_text(&mut errors, id, "brand", brand, true);
                for link in links {
                    check_link(&mut errors, id, "nav_link", link);
                }
                if let Some(btn) = action {
                    check_link(&mut errors, id, "nav_action", btn);
                }
            }
            BlockSpec::HeroSplit {
                eyebrow,
                headline,
                subhead,
                primary_cta,
                secondary_cta,
                preview_title,
                preview_lines,
                preview_metrics,
            } => {
                check_chrome_text(&mut errors, id, "eyebrow", eyebrow, true);
                check_chrome_text(&mut errors, id, "headline", headline, true);
                if headline.chars().count() > 85 {
                    push_err(&mut errors, "headline_too_long", Some(id), "hero headline exceeds 85 chars");
                }
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                check_link(&mut errors, id, "primary_cta", primary_cta);
                if let Some(sec) = secondary_cta {
                    check_link(&mut errors, id, "secondary_cta", sec);
                }
                check_chrome_text(&mut errors, id, "preview_title", preview_title, true);
                for line in preview_lines {
                    check_chrome_text(&mut errors, id, "preview_line", line, false);
                }
                for m in preview_metrics {
                    check_chrome_text(&mut errors, id, "metric_label", &m.label, true);
                    check_chrome_text(&mut errors, id, "metric_value", &m.value, true);
                }
            }
            BlockSpec::HeroEditorial {
                eyebrow,
                headline,
                subhead,
                primary_cta,
                secondary_cta,
                caption,
            } => {
                check_chrome_text(&mut errors, id, "eyebrow", eyebrow, true);
                check_chrome_text(&mut errors, id, "headline", headline, true);
                if headline.chars().count() > 85 {
                    push_err(&mut errors, "headline_too_long", Some(id), "hero headline exceeds 85 chars");
                }
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                check_link(&mut errors, id, "primary_cta", primary_cta);
                if let Some(sec) = secondary_cta {
                    check_link(&mut errors, id, "secondary_cta", sec);
                }
                check_chrome_text(&mut errors, id, "caption", caption, false);
            }
            BlockSpec::MetricStrip { items } => {
                for m in items {
                    check_chrome_text(&mut errors, id, "metric_label", &m.label, true);
                    check_chrome_text(&mut errors, id, "metric_value", &m.value, true);
                    check_chrome_text(&mut errors, id, "metric_cmp", &m.comparison, false);
                }
            }
            BlockSpec::LogoBar { caption, names } => {
                check_chrome_text(&mut errors, id, "caption", caption, true);
                for name in names {
                    check_chrome_text(&mut errors, id, "logo_name", name, true);
                }
            }
            BlockSpec::FeatureAsymmetric {
                title,
                lead,
                primary,
                supporting,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "lead", lead, false);
                check_chrome_text(&mut errors, id, "primary_title", &primary.title, true);
                check_chrome_text(&mut errors, id, "primary_body", &primary.body, false);
                for item in supporting {
                    check_chrome_text(&mut errors, id, "item_title", &item.title, true);
                    check_chrome_text(&mut errors, id, "item_body", &item.body, false);
                }
            }
            BlockSpec::FeatureGrid {
                title,
                subhead,
                items,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                for item in items {
                    check_chrome_text(&mut errors, id, "item_title", &item.title, true);
                    check_chrome_text(&mut errors, id, "item_body", &item.body, false);
                }
            }
            BlockSpec::ArchitectureDiagram {
                title,
                subhead,
                nodes,
                caption,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                check_chrome_text(&mut errors, id, "caption", caption, false);
                for node in nodes {
                    check_chrome_text(&mut errors, id, "node_title", &node.title, true);
                    check_chrome_text(&mut errors, id, "node_detail", &node.detail, false);
                }
            }
            BlockSpec::BenchmarkTable {
                title,
                subhead,
                columns,
                rows,
                footnote,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                check_chrome_text(&mut errors, id, "footnote", footnote, false);
                for col in columns {
                    check_chrome_text(&mut errors, id, "column", col, true);
                }
                for row in rows {
                    check_chrome_text(&mut errors, id, "row_model", &row.model, true);
                    for val in &row.values {
                        check_chrome_text(&mut errors, id, "row_val", val, true);
                    }
                }
            }
            BlockSpec::CodeShowcase {
                title,
                body,
                filename,
                ..
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "body", body, false);
                check_chrome_text(&mut errors, id, "filename", filename, true);
            }
            BlockSpec::WorkflowSteps {
                title,
                subhead,
                steps,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                for step in steps {
                    check_chrome_text(&mut errors, id, "step_title", &step.title, true);
                    check_chrome_text(&mut errors, id, "step_body", &step.body, false);
                }
            }
            BlockSpec::ComparisonSplit {
                title,
                left_label,
                left_points,
                right_label,
                right_points,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "left_label", left_label, true);
                check_chrome_text(&mut errors, id, "right_label", right_label, true);
                for pt in left_points.iter().chain(right_points.iter()) {
                    check_chrome_text(&mut errors, id, "point", pt, false);
                }
            }
            BlockSpec::TestimonialQuote {
                quote,
                author,
                role,
            } => {
                check_chrome_text(&mut errors, id, "quote", quote, false);
                check_chrome_text(&mut errors, id, "author", author, true);
                check_chrome_text(&mut errors, id, "role", role, true);
            }
            BlockSpec::PricingTiers {
                title,
                subhead,
                plans,
            } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                check_chrome_text(&mut errors, id, "subhead", subhead, false);
                for plan in plans {
                    check_chrome_text(&mut errors, id, "plan_name", &plan.name, true);
                    check_chrome_text(&mut errors, id, "plan_desc", &plan.description, false);
                    check_link(&mut errors, id, "plan_cta", &plan.cta);
                    for feat in &plan.features {
                        check_chrome_text(&mut errors, id, "plan_feature", feat, false);
                    }
                }
            }
            BlockSpec::FaqAccordion { title, items } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                for item in items {
                    check_chrome_text(&mut errors, id, "faq_q", &item.question, true);
                    check_chrome_text(&mut errors, id, "faq_a", &item.answer, false);
                }
            }
            BlockSpec::CtaBand {
                headline,
                body,
                primary_cta,
                secondary_cta,
            } => {
                check_chrome_text(&mut errors, id, "headline", headline, true);
                check_chrome_text(&mut errors, id, "body", body, false);
                check_link(&mut errors, id, "primary_cta", primary_cta);
                if let Some(sec) = secondary_cta {
                    check_link(&mut errors, id, "secondary_cta", sec);
                }
            }
            BlockSpec::ChangelogFeed { title, entries } => {
                check_chrome_text(&mut errors, id, "title", title, true);
                for entry in entries {
                    check_chrome_text(&mut errors, id, "entry_summary", &entry.summary, false);
                }
            }
            BlockSpec::FooterMinimal {
                brand,
                note,
                links,
                copyright,
            } => {
                check_chrome_text(&mut errors, id, "brand", brand, true);
                check_chrome_text(&mut errors, id, "note", note, false);
                check_chrome_text(&mut errors, id, "copyright", copyright, true);
                for link in links {
                    check_link(&mut errors, id, "footer_link", link);
                }
            }
        }
    }

    if hero_count != 1 {
        push_err(
            &mut errors,
            "invalid_hero_count",
            None,
            format!("expected exactly 1 hero block, found {hero_count}"),
        );
    }
    if footer_count != 1 {
        push_err(
            &mut errors,
            "invalid_footer_count",
            None,
            format!("expected exactly 1 footer_minimal block, found {footer_count}"),
        );
    }

    // WCAG contrast checks.
    let palette = doc.theme.resolve();
    match pick_accent_ink(&doc.theme.accent_hex) {
        Ok((_, ratio)) if ratio >= 4.5 => {}
        Ok((_, ratio)) => {
            push_err(
                &mut errors,
                "low_accent_contrast",
                None,
                format!("accent {} contrast ratio {ratio:.2}:1 is below 4.5:1", doc.theme.accent_hex),
            );
        }
        Err(e) => {
            push_err(&mut errors, "invalid_accent_hex", None, e.to_string());
        }
    }
    if let Ok(page_ratio) = contrast_ratio(palette.text_primary, palette.bg_page) {
        if page_ratio < 4.5 {
            push_err(
                &mut errors,
                "low_text_contrast",
                None,
                format!("primary text on page background contrast {page_ratio:.2}:1 < 4.5:1"),
            );
        }
    }
    if let Ok(card_ratio) = contrast_ratio(palette.text_primary, palette.bg_card) {
        if card_ratio < 4.5 {
            push_err(
                &mut errors,
                "low_card_contrast",
                None,
                format!("primary text on card surface contrast {card_ratio:.2}:1 < 4.5:1"),
            );
        }
    }

    // Compile and audit final HTML output.
    if let Ok(compiled) = compile_site(doc) {
        let html = &compiled.html;
        let h1_count = html.matches("<h1").count();
        if h1_count != 1 {
            push_err(
                &mut errors,
                "invalid_h1_count",
                None,
                format!("expected exactly 1 <h1>, found {h1_count}"),
            );
        }
        for needle in ["<main id=\"main\">", "name=\"viewport\"", ":focus-visible"] {
            if !html.contains(needle) {
                push_err(
                    &mut errors,
                    "missing_html_invariant",
                    None,
                    format!("compiled HTML missing required token '{needle}'"),
                );
            }
        }
        let css_slice = html
            .split_once("<style>")
            .and_then(|(_, rest)| rest.split_once("</style>"))
            .map(|(css, _)| css)
            .unwrap_or("");
        for bad_css in FORBIDDEN_CSS_TOKENS {
            if css_slice.contains(bad_css) {
                push_err(
                    &mut errors,
                    "forbidden_css",
                    None,
                    format!("compiled CSS contains forbidden token '{bad_css}'"),
                );
            }
        }
    }

    let passed = errors.is_empty();
    let penalty = (errors.len() as f32) * 0.15 + (warnings.len() as f32) * 0.03;
    let score = (1.0 - penalty).clamp(0.0, 1.0);

    VerificationReport {
        passed,
        score,
        errors,
        warnings,
    }
}
