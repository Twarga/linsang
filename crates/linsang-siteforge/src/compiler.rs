//! Standalone responsive HTML5/CSS compiler obeying `unslop` tokens strictly.
//!
//! Zero external CDN calls, zero hue gradients, zero glows, zero emojis,
//! weights `400`/`500`/`600` only, 4px spacing grid, `tabular-nums`, and
//! strict HTML/URL escaping.

use std::fmt::Write as _;

use crate::blocks::{BlockSpec, NavLink, SiteDocument};
use crate::theme::pick_accent_ink;
use crate::SiteForgeError;

/// Compiled standalone HTML output and content digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledSite {
    pub html: String,
    pub content_blake3: [u8; 32],
    pub byte_len: usize,
    pub block_count: usize,
}

/// Escape user-supplied text and attribute values for safe HTML5 insertion.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Validate and return a safe `href` URL, rejecting `javascript:`, `data:`, and `vbscript:`.
pub fn sanitize_url(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.contains('\\')
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7F)
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return None;
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('#')
        || lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
    {
        Some(trimmed)
    } else {
        None
    }
}

fn brand_mark_svg() -> &'static str {
    // Geometric 3-stripe leaping Linsang mark (single stroke/fill, zero gradients).
    "<svg width=\"22\" height=\"22\" viewBox=\"0 0 24 24\" fill=\"none\" aria-hidden=\"true\"><rect x=\"2\" y=\"6\" width=\"14\" height=\"2.5\" rx=\"1.25\" fill=\"currentColor\"/><rect x=\"6\" y=\"10.75\" width=\"16\" height=\"2.5\" rx=\"1.25\" fill=\"var(--accent)\"/><rect x=\"2\" y=\"15.5\" width=\"12\" height=\"2.5\" rx=\"1.25\" fill=\"currentColor\"/></svg>"
}

fn line_icon_svg(name: &str) -> &'static str {
    // Static SVG wrapper matching 16px, stroke 1.5.
    match name {
        "cpu" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><rect x=\"6\" y=\"6\" width=\"12\" height=\"12\" rx=\"2\"/><path d=\"M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4\"/></svg>",
        "shield" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z\"/></svg>",
        "layers" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5\"/></svg>",
        "search" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><circle cx=\"11\" cy=\"11\" r=\"6.5\"/><path d=\"M16 16l4.5 4.5\"/></svg>",
        "bolt" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M13 2L4 14h7l-1 8 9-12h-7l1-8z\"/></svg>",
        "check" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M4.5 12.5l5 5 10-11\"/></svg>",
        "file" => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9l-6-6z\"/><path d=\"M14 3v6h6\"/></svg>",
        _ => "<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"3\"/><path d=\"M9 12h6M12 9v6\"/></svg>",
    }
}

fn render_link_button(out: &mut String, link: &NavLink, class_name: &str) {
    let href = escape_html(sanitize_url(&link.href).unwrap_or("#"));
    let _ = write!(
        out,
        "<a class=\"{class_name}\" href=\"{href}\">{}</a>",
        escape_html(&link.label)
    );
}

fn build_css(doc: &SiteDocument, accent_ink: &str) -> String {
    let p = doc.theme.resolve();
    let accent = &doc.theme.accent_hex;
    format!(
        r#":root {{
  --bg-deep: {bg_deep};
  --bg-page: {bg_page};
  --bg-card: {bg_card};
  --bg-raised: {bg_raised};
  --hairline: {hairline};
  --hairline-strong: {hairline_strong};
  --ink: {text_primary};
  --ink-2: {text_secondary};
  --ink-3: {text_muted};
  --accent: {accent};
  --accent-ink: {accent_ink};
  --btn-bg: {btn_bg};
  --btn-ink: {btn_ink};
  --positive: {positive};
  --negative: {negative};
  --shadow-sm: {shadow_sm};
  --font-sans: {font_sans};
  --font-display: {font_display};
  --font-mono: {font_mono};
  --ease: cubic-bezier(0.22, 1, 0.36, 1);
}}
*, *::before, *::after {{ box-sizing: border-box; }}
html {{ background: var(--bg-page); color: var(--ink); scroll-behavior: smooth; }}
body {{
  margin: 0;
  font-family: var(--font-sans);
  font-size: 15px;
  line-height: 1.55;
  background: var(--bg-page);
  color: var(--ink);
  -webkit-font-smoothing: antialiased;
}}
a {{ color: inherit; text-decoration: none; }}
a:focus-visible, summary:focus-visible, button:focus-visible {{
  outline: 2px solid var(--accent);
  outline-offset: 2px;
  border-radius: 6px;
}}
.skip-link {{
  position: absolute;
  left: -9999px;
  top: 8px;
  background: var(--btn-bg);
  color: var(--btn-ink);
  padding: 8px 12px;
  border-radius: 8px;
  z-index: 40;
}}
.skip-link:focus {{ left: 16px; }}
.shell {{ max-width: 1200px; margin: 0 auto; padding: 0 32px; }}
.section {{ padding: 80px 0; }}
.section + .section {{ border-top: 1px solid var(--hairline); }}
.section-compact {{ padding: 36px 0; border-top: 1px solid var(--hairline); }}
.section-head {{ max-width: 640px; margin-bottom: 40px; }}
.eyebrow {{
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 16px;
  color: var(--ink-3);
  margin-bottom: 16px;
}}
.dot {{ width: 6px; height: 6px; border-radius: 3px; background: var(--accent); display: inline-block; }}
h1 {{
  font-family: var(--font-display);
  font-size: 56px;
  line-height: 1.05;
  font-weight: 500;
  letter-spacing: -0.025em;
  margin: 0 0 20px;
  color: var(--ink);
}}
h2 {{
  font-family: var(--font-display);
  font-size: 32px;
  line-height: 1.15;
  font-weight: 500;
  letter-spacing: -0.02em;
  margin: 0 0 12px;
}}
h3 {{
  font-size: 17px;
  line-height: 1.3;
  font-weight: 500;
  margin: 0 0 8px;
}}
p {{ margin: 0; color: var(--ink-2); }}
.subhead {{ font-size: 18px; line-height: 28px; color: var(--ink-2); max-width: 560px; }}
.actions {{ display: flex; flex-wrap: wrap; gap: 12px; margin-top: 28px; }}
.btn {{
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 44px;
  padding: 0 20px;
  border-radius: 8px;
  font-size: 14px;
  font-weight: 500;
  border: 1px solid transparent;
  transition: background-color 140ms var(--ease), border-color 140ms var(--ease), transform 140ms var(--ease);
}}
.btn:active {{ transform: scale(0.97); }}
.btn-primary {{ background: var(--btn-bg); color: var(--btn-ink); }}
.btn-primary:hover {{ opacity: 0.92; }}
.btn-accent {{ background: var(--accent); color: var(--accent-ink); }}
.btn-secondary {{ background: var(--bg-raised); color: var(--ink); border-color: var(--hairline-strong); }}
.btn-secondary:hover {{ border-color: var(--ink-3); }}
.btn-nav {{ height: 34px; padding: 0 14px; font-size: 13px; }}
.tabular {{ font-variant-numeric: tabular-nums; font-family: var(--font-mono); }}
.nav-wrap {{
  position: sticky;
  top: 0;
  z-index: 20;
  background: var(--bg-deep);
  border-bottom: 1px solid var(--hairline);
}}
.nav-bar {{
  height: 60px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
}}
.brand {{ display: inline-flex; align-items: center; gap: 10px; font-size: 16px; font-weight: 600; color: var(--ink); }}
.nav-links {{ display: flex; align-items: center; gap: 24px; font-size: 14px; color: var(--ink-2); }}
.nav-links a:hover {{ color: var(--ink); }}
.hero-split {{
  padding-top: 88px;
  padding-bottom: 80px;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.08fr);
  gap: 48px;
  align-items: center;
}}
.hero-editorial {{ padding-top: 96px; padding-bottom: 56px; }}
.hero-editorial-inner {{ max-width: 780px; }}
.hero-editorial .caption {{ margin-top: 24px; font-size: 13px; color: var(--ink-3); font-family: var(--font-mono); }}
.panel {{
  background: var(--bg-card);
  border: 1px solid var(--hairline);
  border-radius: 16px;
  padding: 20px;
  box-shadow: var(--shadow-sm);
}}
.panel-head {{
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-bottom: 16px;
  margin-bottom: 16px;
  border-bottom: 1px solid var(--hairline);
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--ink-3);
}}
.console-lines {{
  background: var(--bg-deep);
  border: 1px solid var(--hairline);
  border-radius: 10px;
  padding: 16px;
  font-family: var(--font-mono);
  font-size: 13px;
  line-height: 22px;
  color: var(--ink-2);
  margin-bottom: 16px;
  overflow-x: auto;
}}
.console-lines div:last-child {{ color: var(--ink); }}
.mini-metrics {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }}
.mini-metric {{
  background: var(--bg-raised);
  border: 1px solid var(--hairline);
  border-radius: 10px;
  padding: 12px;
}}
.mini-metric .m-val {{ font-family: var(--font-mono); font-size: 20px; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--ink); }}
.mini-metric .m-lbl {{ font-size: 12px; color: var(--ink-3); margin-top: 4px; }}
.metrics-grid {{ display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 16px; }}
.stat-card {{
  background: var(--bg-card);
  border: 1px solid var(--hairline);
  border-radius: 14px;
  padding: 20px;
  box-shadow: var(--shadow-sm);
}}
.stat-label {{ font-size: 13px; color: var(--ink-3); margin-bottom: 12px; }}
.stat-value {{ font-size: 30px; line-height: 1.05; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--ink); }}
.stat-cmp {{ font-family: var(--font-mono); font-size: 12px; color: var(--ink-3); margin-top: 8px; }}
.logo-bar {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 24px; }}
.logo-caption {{ font-size: 13px; color: var(--ink-3); }}
.logo-list {{ display: flex; flex-wrap: wrap; gap: 28px; font-size: 14px; font-weight: 500; color: var(--ink-2); }}
.asym-grid {{ display: grid; grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr); gap: 16px; }}
.stack {{ display: flex; flex-direction: column; gap: 16px; }}
.card {{
  background: var(--bg-card);
  border: 1px solid var(--hairline);
  border-radius: 14px;
  padding: 24px;
  box-shadow: var(--shadow-sm);
}}
.card-primary {{ background: var(--bg-raised); }}
.icon-box {{
  width: 32px;
  height: 32px;
  border-radius: 8px;
  border: 1px solid var(--hairline);
  background: var(--bg-deep);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--ink-2);
  margin-bottom: 16px;
}}
.feature-grid {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }}
.diagram-row {{ display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }}
.diagram-node {{
  background: var(--bg-card);
  border: 1px solid var(--hairline);
  border-radius: 12px;
  padding: 16px;
}}
.diagram-node.is-hl {{ border-color: var(--accent); background: var(--bg-raised); }}
.diagram-meta {{ font-family: var(--font-mono); font-size: 12px; color: var(--ink-3); margin-bottom: 8px; }}
.diagram-caption {{ margin-top: 16px; font-size: 13px; color: var(--ink-3); }}
.table-wrap {{
  overflow-x: auto;
  border: 1px solid var(--hairline);
  border-radius: 14px;
  background: var(--bg-card);
}}
table {{ width: 100%; border-collapse: collapse; min-width: 560px; }}
th, td {{ padding: 14px 20px; text-align: left; border-bottom: 1px solid var(--hairline); font-size: 14px; }}
th {{ font-size: 12px; font-weight: 500; color: var(--ink-3); background: var(--bg-deep); }}
tr:last-child td {{ border-bottom: 0; }}
tr.is-hl td {{ background: var(--bg-raised); color: var(--ink); font-weight: 500; }}
.num-col {{ text-align: right; font-family: var(--font-mono); font-variant-numeric: tabular-nums; }}
.table-foot {{ margin-top: 12px; font-size: 12px; color: var(--ink-3); font-family: var(--font-mono); }}
.split-2 {{ display: grid; grid-template-columns: minmax(0, 0.9fr) minmax(0, 1.1fr); gap: 32px; align-items: start; }}
.code-card {{
  background: var(--bg-deep);
  border: 1px solid var(--hairline);
  border-radius: 14px;
  overflow: hidden;
}}
.code-head {{
  display: flex;
  justify-content: space-between;
  padding: 12px 16px;
  border-bottom: 1px solid var(--hairline);
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--ink-3);
}}
pre {{ margin: 0; padding: 20px; overflow-x: auto; font-family: var(--font-mono); font-size: 13px; line-height: 22px; color: var(--ink); }}
.steps-grid {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }}
.step-num {{ font-family: var(--font-mono); font-size: 12px; color: var(--accent); font-variant-numeric: tabular-nums; margin-bottom: 12px; }}
.cmp-grid {{ display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }}
.cmp-list {{ margin: 16px 0 0; padding-left: 18px; color: var(--ink-2); display: flex; flex-direction: column; gap: 8px; }}
.quote-inner {{ max-width: 720px; }}
.quote-text {{ font-family: var(--font-display); font-size: 28px; line-height: 1.3; font-weight: 400; color: var(--ink); margin: 0 0 20px; }}
.quote-meta {{ font-size: 14px; color: var(--ink-3); }}
.pricing-grid {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }}
.pricing-grid .card {{ display: flex; flex-direction: column; }}
.pricing-grid .btn {{ margin-top: auto; align-self: flex-start; }}
.plan-price {{ font-size: 32px; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--ink); margin: 12px 0 4px; }}
.plan-period {{ font-size: 13px; color: var(--ink-3); margin-bottom: 16px; }}
.plan-list {{ margin: 16px 0 24px; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 8px; font-size: 14px; color: var(--ink-2); }}
.plan-list li {{ display: flex; align-items: center; gap: 8px; }}
.faq-list {{ border-top: 1px solid var(--hairline); max-width: 760px; }}
details {{ border-bottom: 1px solid var(--hairline); padding: 16px 0; }}
summary {{ cursor: pointer; font-size: 16px; font-weight: 500; color: var(--ink); list-style: none; display: flex; justify-content: space-between; align-items: center; }}
summary::-webkit-details-marker {{ display: none; }}
details p {{ margin-top: 12px; max-width: 680px; }}
.cta-band {{
  background: var(--bg-card);
  border: 1px solid var(--hairline);
  border-radius: 16px;
  padding: 40px;
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 24px;
}}
.changelog-list {{ border-top: 1px solid var(--hairline); }}
.changelog-row {{
  display: grid;
  grid-template-columns: 120px 100px minmax(0, 1fr);
  gap: 20px;
  padding: 16px 0;
  border-bottom: 1px solid var(--hairline);
  align-items: baseline;
}}
.footer-wrap {{ border-top: 1px solid var(--hairline); padding: 40px 0; background: var(--bg-deep); }}
.footer-row {{ display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 20px; }}
.footer-links {{ display: flex; flex-wrap: wrap; gap: 20px; font-size: 13px; color: var(--ink-3); }}
.footer-links a:hover {{ color: var(--ink); }}
@media (max-width: 768px) {{
  .shell {{ padding: 0 20px; }}
  .section {{ padding: 56px 0; }}
  .section-compact {{ padding: 28px 0; }}
  h1 {{ font-size: 36px; line-height: 1.08; }}
  h2 {{ font-size: 26px; }}
  .nav-links {{ display: none; }}
  .hero-split, .asym-grid, .feature-grid, .diagram-row, .split-2, .steps-grid, .cmp-grid, .pricing-grid {{
    grid-template-columns: minmax(0, 1fr);
  }}
  .hero-split {{ padding-top: 48px; padding-bottom: 56px; gap: 32px; }}
  .hero-editorial {{ padding-top: 56px; padding-bottom: 44px; }}
  .console-lines {{ font-size: 12px; white-space: nowrap; }}
  .metrics-grid {{ grid-template-columns: repeat(2, minmax(0, 1fr)); }}
  .mini-metrics {{ grid-template-columns: minmax(0, 1fr); }}
  .changelog-row {{ grid-template-columns: minmax(0, 1fr); gap: 4px; }}
  .cta-band {{ padding: 28px; }}
}}
"#,
        bg_deep = p.bg_deep,
        bg_page = p.bg_page,
        bg_card = p.bg_card,
        bg_raised = p.bg_raised,
        hairline = p.hairline,
        hairline_strong = p.hairline_strong,
        text_primary = p.text_primary,
        text_secondary = p.text_secondary,
        text_muted = p.text_muted,
        accent = accent,
        accent_ink = accent_ink,
        btn_bg = p.primary_btn_bg,
        btn_ink = p.primary_btn_ink,
        positive = p.positive,
        negative = p.negative,
        shadow_sm = p.shadow_sm,
        font_sans = p.font_sans,
        font_display = p.font_display,
        font_mono = p.font_mono,
    )
}

fn render_block(out: &mut String, id: &str, spec: &BlockSpec) {
    let safe_id = escape_html(id);
    match spec {
        BlockSpec::NavQuiet {
            brand,
            links,
            action,
        } => {
            let _ = write!(
                out,
                "<header id=\"{safe_id}\" class=\"nav-wrap\"><div class=\"shell nav-bar\"><a class=\"brand\" href=\"#\">{mark}<span>{brand}</span></a><nav class=\"nav-links\" aria-label=\"Primary\">",
                mark = brand_mark_svg(),
                brand = escape_html(brand),
            );
            for link in links {
                let href = escape_html(sanitize_url(&link.href).unwrap_or("#"));
                let _ = write!(out, "<a href=\"{href}\">{}</a>", escape_html(&link.label));
            }
            out.push_str("</nav>");
            if let Some(btn) = action {
                render_link_button(out, btn, "btn btn-primary btn-nav");
            }
            out.push_str("</div></header>");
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
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"shell hero-split\"><div><div class=\"eyebrow\"><span class=\"dot\"></span><span>{}</span></div><h1>{}</h1><p class=\"subhead\">{}</p><div class=\"actions\">",
                escape_html(eyebrow),
                escape_html(headline),
                escape_html(subhead),
            );
            render_link_button(out, primary_cta, "btn btn-accent");
            if let Some(sec) = secondary_cta {
                render_link_button(out, sec, "btn btn-secondary");
            }
            let _ = write!(
                out,
                "</div></div><div class=\"panel\" aria-label=\"Product preview\"><div class=\"panel-head\"><span>{}</span><span class=\"tabular\">local runtime</span></div><div class=\"console-lines\">",
                escape_html(preview_title),
            );
            for line in preview_lines {
                let _ = write!(out, "<div>{}</div>", escape_html(line));
            }
            out.push_str("</div><div class=\"mini-metrics\">");
            for m in preview_metrics {
                let _ = write!(
                    out,
                    "<div class=\"mini-metric\"><div class=\"m-val\">{}</div><div class=\"m-lbl\">{}</div></div>",
                    escape_html(&m.value),
                    escape_html(&m.label),
                );
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::HeroEditorial {
            eyebrow,
            headline,
            subhead,
            primary_cta,
            secondary_cta,
            caption,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"shell hero-editorial\"><div class=\"hero-editorial-inner\"><div class=\"eyebrow\"><span class=\"dot\"></span><span>{}</span></div><h1>{}</h1><p class=\"subhead\">{}</p><div class=\"actions\">",
                escape_html(eyebrow),
                escape_html(headline),
                escape_html(subhead),
            );
            render_link_button(out, primary_cta, "btn btn-accent");
            if let Some(sec) = secondary_cta {
                render_link_button(out, sec, "btn btn-secondary");
            }
            let _ = write!(
                out,
                "</div><div class=\"caption\">{}</div></div></section>",
                escape_html(caption)
            );
        }
        BlockSpec::MetricStrip { items } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell metrics-grid\">"
            );
            for item in items {
                let _ = write!(
                    out,
                    "<div class=\"stat-card\"><div class=\"stat-label\">{}</div><div class=\"stat-value\">{}</div><div class=\"stat-cmp\">{}</div></div>",
                    escape_html(&item.label),
                    escape_html(&item.value),
                    escape_html(&item.comparison),
                );
            }
            out.push_str("</div></section>");
        }
        BlockSpec::LogoBar { caption, names } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section-compact\"><div class=\"shell logo-bar\"><span class=\"logo-caption\">{}</span><div class=\"logo-list\">",
                escape_html(caption),
            );
            for name in names {
                let _ = write!(out, "<span>{}</span>", escape_html(name));
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::FeatureAsymmetric {
            title,
            lead,
            primary,
            supporting,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"asym-grid\"><div class=\"card card-primary\"><div class=\"icon-box\">{}</div><h3>{}</h3><p>{}</p></div><div class=\"stack\">",
                escape_html(title),
                escape_html(lead),
                line_icon_svg(&primary.icon),
                escape_html(&primary.title),
                escape_html(&primary.body),
            );
            for item in supporting {
                let _ = write!(
                    out,
                    "<div class=\"card\"><div class=\"icon-box\">{}</div><h3>{}</h3><p>{}</p></div>",
                    line_icon_svg(&item.icon),
                    escape_html(&item.title),
                    escape_html(&item.body),
                );
            }
            out.push_str("</div></div></div></section>");
        }
        BlockSpec::FeatureGrid {
            title,
            subhead,
            items,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"feature-grid\">",
                escape_html(title),
                escape_html(subhead),
            );
            for item in items {
                let _ = write!(
                    out,
                    "<div class=\"card\"><div class=\"icon-box\">{}</div><h3>{}</h3><p>{}</p></div>",
                    line_icon_svg(&item.icon),
                    escape_html(&item.title),
                    escape_html(&item.body),
                );
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::ArchitectureDiagram {
            title,
            subhead,
            nodes,
            caption,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"diagram-row\">",
                escape_html(title),
                escape_html(subhead),
            );
            for node in nodes {
                let cls = if node.highlight {
                    "diagram-node is-hl"
                } else {
                    "diagram-node"
                };
                let _ = write!(
                    out,
                    "<div class=\"{cls}\"><div class=\"diagram-meta\">{}</div><h3>{}</h3><p>{}</p></div>",
                    escape_html(&node.meta),
                    escape_html(&node.title),
                    escape_html(&node.detail),
                );
            }
            let _ = write!(
                out,
                "</div><div class=\"diagram-caption\">{}</div></div></section>",
                escape_html(caption),
            );
        }
        BlockSpec::BenchmarkTable {
            title,
            subhead,
            columns,
            rows,
            footnote,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"table-wrap\"><table><thead><tr><th>Model</th>",
                escape_html(title),
                escape_html(subhead),
            );
            for col in columns {
                let _ = write!(out, "<th class=\"num-col\">{}</th>", escape_html(col));
            }
            out.push_str("</tr></thead><tbody>");
            for row in rows {
                let cls = if row.highlight { " class=\"is-hl\"" } else { "" };
                let _ = write!(out, "<tr{cls}><td>{}</td>", escape_html(&row.model));
                for val in &row.values {
                    let _ = write!(out, "<td class=\"num-col\">{}</td>", escape_html(val));
                }
                out.push_str("</tr>");
            }
            let _ = write!(
                out,
                "</tbody></table></div><div class=\"table-foot\">{}</div></div></section>",
                escape_html(footnote),
            );
        }
        BlockSpec::CodeShowcase {
            title,
            body,
            filename,
            language,
            code,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell split-2\"><div><h2>{}</h2><p>{}</p></div><div class=\"code-card\"><div class=\"code-head\"><span>{}</span><span>{}</span></div><pre><code>{}</code></pre></div></div></section>",
                escape_html(title),
                escape_html(body),
                escape_html(filename),
                escape_html(language),
                escape_html(code),
            );
        }
        BlockSpec::WorkflowSteps {
            title,
            subhead,
            steps,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"steps-grid\">",
                escape_html(title),
                escape_html(subhead),
            );
            for step in steps {
                let _ = write!(
                    out,
                    "<div class=\"card\"><div class=\"step-num\">{}</div><h3>{}</h3><p>{}</p></div>",
                    escape_html(&step.number),
                    escape_html(&step.title),
                    escape_html(&step.body),
                );
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::ComparisonSplit {
            title,
            left_label,
            left_points,
            right_label,
            right_points,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2></div><div class=\"cmp-grid\"><div class=\"card\"><h3>{}</h3><ul class=\"cmp-list\">",
                escape_html(title),
                escape_html(left_label),
            );
            for pt in left_points {
                let _ = write!(out, "<li>{}</li>", escape_html(pt));
            }
            let _ = write!(
                out,
                "</ul></div><div class=\"card card-primary\"><h3>{}</h3><ul class=\"cmp-list\">",
                escape_html(right_label),
            );
            for pt in right_points {
                let _ = write!(out, "<li>{}</li>", escape_html(pt));
            }
            out.push_str("</ul></div></div></div></section>");
        }
        BlockSpec::TestimonialQuote {
            quote,
            author,
            role,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"quote-inner\"><blockquote class=\"quote-text\">{}</blockquote><div class=\"quote-meta\">{} · {}</div></div></div></section>",
                escape_html(quote),
                escape_html(author),
                escape_html(role),
            );
        }
        BlockSpec::PricingTiers {
            title,
            subhead,
            plans,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2><p>{}</p></div><div class=\"pricing-grid\">",
                escape_html(title),
                escape_html(subhead),
            );
            for plan in plans {
                let cls = if plan.featured {
                    "card card-primary"
                } else {
                    "card"
                };
                let btn_cls = if plan.featured {
                    "btn btn-accent"
                } else {
                    "btn btn-secondary"
                };
                let _ = write!(
                    out,
                    "<div class=\"{cls}\"><h3>{}</h3><div class=\"plan-price\">{}</div><div class=\"plan-period\">{}</div><p>{}</p><ul class=\"plan-list\">",
                    escape_html(&plan.name),
                    escape_html(&plan.price),
                    escape_html(&plan.period),
                    escape_html(&plan.description),
                );
                for feat in &plan.features {
                    let _ = write!(
                        out,
                        "<li>{}<span>{}</span></li>",
                        line_icon_svg("check"),
                        escape_html(feat),
                    );
                }
                out.push_str("</ul>");
                render_link_button(out, &plan.cta, btn_cls);
                out.push_str("</div>");
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::FaqAccordion { title, items } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2></div><div class=\"faq-list\">",
                escape_html(title),
            );
            for item in items {
                let _ = write!(
                    out,
                    "<details><summary><span>{}</span><span class=\"tabular\">+</span></summary><p>{}</p></details>",
                    escape_html(&item.question),
                    escape_html(&item.answer),
                );
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::CtaBand {
            headline,
            body,
            primary_cta,
            secondary_cta,
        } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"cta-band\"><div><h2>{}</h2><p>{}</p></div><div class=\"actions\" style=\"margin-top:0\">",
                escape_html(headline),
                escape_html(body),
            );
            render_link_button(out, primary_cta, "btn btn-accent");
            if let Some(sec) = secondary_cta {
                render_link_button(out, sec, "btn btn-secondary");
            }
            out.push_str("</div></div></div></section>");
        }
        BlockSpec::ChangelogFeed { title, entries } => {
            let _ = write!(
                out,
                "<section id=\"{safe_id}\" class=\"section\"><div class=\"shell\"><div class=\"section-head\"><h2>{}</h2></div><div class=\"changelog-list\">",
                escape_html(title),
            );
            for entry in entries {
                let _ = write!(
                    out,
                    "<div class=\"changelog-row\"><span class=\"tabular\" style=\"color:var(--ink-3);font-size:13px\">{}</span><span class=\"tabular\" style=\"color:var(--ink);font-size:13px\">{}</span><span>{}</span></div>",
                    escape_html(&entry.date),
                    escape_html(&entry.version),
                    escape_html(&entry.summary),
                );
            }
            out.push_str("</div></div></section>");
        }
        BlockSpec::FooterMinimal {
            brand,
            note,
            links,
            copyright,
        } => {
            let _ = write!(
                out,
                "<footer id=\"{safe_id}\" class=\"footer-wrap\"><div class=\"shell footer-row\"><div><div class=\"brand\">{}<span>{}</span></div><p style=\"font-size:13px;margin-top:8px\">{}</p></div><div class=\"footer-links\">",
                brand_mark_svg(),
                escape_html(brand),
                escape_html(note),
            );
            for link in links {
                let href = escape_html(sanitize_url(&link.href).unwrap_or("#"));
                let _ = write!(out, "<a href=\"{href}\">{}</a>", escape_html(&link.label));
            }
            let _ = write!(
                out,
                "<span>{}</span></div></div></footer>",
                escape_html(copyright),
            );
        }
    }
}

/// Compile a [`SiteDocument`] into a self-contained responsive HTML5 file.
pub fn compile_site(doc: &SiteDocument) -> Result<CompiledSite, SiteForgeError> {
    let (accent_ink, _) = pick_accent_ink(&doc.theme.accent_hex)?;
    let css = build_css(doc, accent_ink);

    let mut html = String::with_capacity(8192);
    let _ = write!(
        html,
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><meta name=\"description\" content=\"{}\"><style>{css}</style></head><body><a class=\"skip-link\" href=\"#main\">Skip to content</a>",
        escape_html(&doc.lang),
        escape_html(&doc.page_title),
        escape_html(&doc.meta_description),
    );

    let mut nav_blocks = Vec::new();
    let mut main_blocks = Vec::new();
    let mut footer_blocks = Vec::new();
    for b in &doc.blocks {
        match &b.block {
            BlockSpec::NavQuiet { .. } => nav_blocks.push(b),
            BlockSpec::FooterMinimal { .. } => footer_blocks.push(b),
            _ => main_blocks.push(b),
        }
    }

    for b in nav_blocks {
        render_block(&mut html, &b.id, &b.block);
    }
    html.push_str("<main id=\"main\">");
    for b in main_blocks {
        render_block(&mut html, &b.id, &b.block);
    }
    html.push_str("</main>");
    for b in footer_blocks {
        render_block(&mut html, &b.id, &b.block);
    }
    html.push_str("</body></html>");

    let byte_len = html.len();
    let content_blake3 = *blake3::hash(html.as_bytes()).as_bytes();
    Ok(CompiledSite {
        html,
        content_blake3,
        byte_len,
        block_count: doc.blocks.len(),
    })
}
