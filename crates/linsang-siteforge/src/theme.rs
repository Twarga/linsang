//! Authentic `unslop` neutral ramps, typography pairings, and WCAG contrast math.

use serde::{Deserialize, Serialize};

use crate::SiteForgeError;

/// Neutral palette ramp tinted toward the product's world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeRamp {
    #[default]
    Warm,
    Graphite,
    Ink,
}

/// Surface polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Character-aligned typography pairing (system stacks, zero external CDN dependency).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontPairing {
    #[default]
    Technical,
    WarmHuman,
    Editorial,
    BoldCraft,
}

/// Complete theme configuration for a [`crate::SiteDocument`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteTheme {
    pub ramp: ThemeRamp,
    pub mode: ThemeMode,
    pub accent_hex: String,
    pub font_pairing: FontPairing,
}

impl Default for SiteTheme {
    fn default() -> Self {
        Self {
            ramp: ThemeRamp::Warm,
            mode: ThemeMode::Dark,
            accent_hex: "#D9643A".to_string(),
            font_pairing: FontPairing::Technical,
        }
    }
}

/// Resolved concrete CSS tokens derived from a [`SiteTheme`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedPalette {
    pub bg_deep: &'static str,
    pub bg_page: &'static str,
    pub bg_card: &'static str,
    pub bg_raised: &'static str,
    pub hairline: &'static str,
    pub hairline_strong: &'static str,
    pub text_primary: &'static str,
    pub text_secondary: &'static str,
    pub text_muted: &'static str,
    pub positive: &'static str,
    pub negative: &'static str,
    pub shadow_sm: &'static str,
    pub primary_btn_bg: &'static str,
    pub primary_btn_ink: &'static str,
    pub font_sans: &'static str,
    pub font_display: &'static str,
    pub font_mono: &'static str,
}

impl SiteTheme {
    pub fn resolve(&self) -> ResolvedPalette {
        let (font_sans, font_display, font_mono) = match self.font_pairing {
            FontPairing::Technical => (
                "\"Geist\", \"IBM Plex Sans\", \"Inter\", system-ui, -apple-system, sans-serif",
                "\"Geist\", \"IBM Plex Sans\", \"Inter\", system-ui, -apple-system, sans-serif",
                "\"Geist Mono\", \"JetBrains Mono\", \"IBM Plex Mono\", ui-monospace, monospace",
            ),
            FontPairing::WarmHuman => (
                "\"Instrument Sans\", \"DM Sans\", \"Figtree\", system-ui, sans-serif",
                "\"Instrument Sans\", \"DM Sans\", \"Figtree\", system-ui, sans-serif",
                "\"JetBrains Mono\", \"IBM Plex Mono\", ui-monospace, monospace",
            ),
            FontPairing::Editorial => (
                "\"Inter\", \"Instrument Sans\", system-ui, sans-serif",
                "\"Newsreader\", \"Instrument Serif\", Georgia, \"Times New Roman\", serif",
                "\"IBM Plex Mono\", \"JetBrains Mono\", ui-monospace, monospace",
            ),
            FontPairing::BoldCraft => (
                "\"Space Grotesk\", \"Bricolage Grotesque\", system-ui, sans-serif",
                "\"Space Grotesk\", \"Bricolage Grotesque\", system-ui, sans-serif",
                "\"JetBrains Mono\", ui-monospace, monospace",
            ),
        };

        match (self.ramp, self.mode) {
            (ThemeRamp::Warm, ThemeMode::Dark) => ResolvedPalette {
                bg_deep: "#12110F",
                bg_page: "#161513",
                bg_card: "#1C1A18",
                bg_raised: "#262421",
                hairline: "rgba(239, 233, 222, 0.08)",
                hairline_strong: "rgba(239, 233, 222, 0.16)",
                text_primary: "#EFE9DE",
                text_secondary: "#B3ABA0",
                text_muted: "#958E84",
                positive: "#4CC38A",
                negative: "#E5484D",
                shadow_sm: "none",
                primary_btn_bg: "#EFE9DE",
                primary_btn_ink: "#141413",
                font_sans,
                font_display,
                font_mono,
            },
            (ThemeRamp::Warm, ThemeMode::Light) => ResolvedPalette {
                bg_deep: "#EFE9DF",
                bg_page: "#F7F4EE",
                bg_card: "#FDFBF7",
                bg_raised: "#EFE9DF",
                hairline: "rgba(31, 27, 22, 0.08)",
                hairline_strong: "rgba(31, 27, 22, 0.16)",
                text_primary: "#1F1B16",
                text_secondary: "#544C42",
                text_muted: "#6B6358",
                positive: "#16803C",
                negative: "#C5221F",
                shadow_sm: "0 1px 2px rgba(31, 27, 22, 0.05)",
                primary_btn_bg: "#1F1B16",
                primary_btn_ink: "#FAF8F4",
                font_sans,
                font_display,
                font_mono,
            },
            (ThemeRamp::Graphite, ThemeMode::Dark) => ResolvedPalette {
                bg_deep: "#0F0F10",
                bg_page: "#141415",
                bg_card: "#19191B",
                bg_raised: "#232325",
                hairline: "rgba(237, 237, 237, 0.08)",
                hairline_strong: "rgba(237, 237, 237, 0.16)",
                text_primary: "#EDEDED",
                text_secondary: "#A6A6AC",
                text_muted: "#8C8C93",
                positive: "#4CC38A",
                negative: "#E5484D",
                shadow_sm: "none",
                primary_btn_bg: "#EDEDED",
                primary_btn_ink: "#141415",
                font_sans,
                font_display,
                font_mono,
            },
            (ThemeRamp::Graphite, ThemeMode::Light) => ResolvedPalette {
                bg_deep: "#F4F4F5",
                bg_page: "#FAFAFA",
                bg_card: "#FFFFFF",
                bg_raised: "#F4F4F5",
                hairline: "rgba(23, 23, 23, 0.08)",
                hairline_strong: "rgba(23, 23, 23, 0.16)",
                text_primary: "#171717",
                text_secondary: "#4F4F52",
                text_muted: "#66666A",
                positive: "#16803C",
                negative: "#C5221F",
                shadow_sm: "0 1px 2px rgba(0, 0, 0, 0.05)",
                primary_btn_bg: "#171717",
                primary_btn_ink: "#FAFAFA",
                font_sans,
                font_display,
                font_mono,
            },
            (ThemeRamp::Ink, ThemeMode::Dark) => ResolvedPalette {
                bg_deep: "#07080D",
                bg_page: "#0B0D14",
                bg_card: "#11141C",
                bg_raised: "#1A1E28",
                hairline: "rgba(238, 240, 245, 0.08)",
                hairline_strong: "rgba(238, 240, 245, 0.16)",
                text_primary: "#EEF0F5",
                text_secondary: "#A8AFC0",
                text_muted: "#8790A5",
                positive: "#4CC38A",
                negative: "#E5484D",
                shadow_sm: "none",
                primary_btn_bg: "#EEF0F5",
                primary_btn_ink: "#0B0D14",
                font_sans,
                font_display,
                font_mono,
            },
            (ThemeRamp::Ink, ThemeMode::Light) => ResolvedPalette {
                bg_deep: "#ECEFF4",
                bg_page: "#F5F7FA",
                bg_card: "#FFFFFF",
                bg_raised: "#ECEFF4",
                hairline: "rgba(17, 24, 39, 0.08)",
                hairline_strong: "rgba(17, 24, 39, 0.16)",
                text_primary: "#111827",
                text_secondary: "#4B5565",
                text_muted: "#60697A",
                positive: "#16803C",
                negative: "#C5221F",
                shadow_sm: "0 1px 2px rgba(17, 24, 39, 0.05)",
                primary_btn_bg: "#111827",
                primary_btn_ink: "#F5F7FA",
                font_sans,
                font_display,
                font_mono,
            },
        }
    }
}

/// Parse a strict `#RRGGBB` hex string into `(r, g, b)`.
pub fn parse_hex_rgb(hex: &str) -> Result<(u8, u8, u8), SiteForgeError> {
    let raw = hex
        .strip_prefix('#')
        .ok_or_else(|| SiteForgeError::InvalidTheme(format!("invalid hex color: {hex}")))?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SiteForgeError::InvalidTheme(format!(
            "expected #RRGGBB hex color, got: {hex}"
        )));
    }
    let r = u8::from_str_radix(&raw[0..2], 16)
        .map_err(|_| SiteForgeError::InvalidTheme(format!("invalid red channel: {hex}")))?;
    let g = u8::from_str_radix(&raw[2..4], 16)
        .map_err(|_| SiteForgeError::InvalidTheme(format!("invalid green channel: {hex}")))?;
    let b = u8::from_str_radix(&raw[4..6], 16)
        .map_err(|_| SiteForgeError::InvalidTheme(format!("invalid blue channel: {hex}")))?;
    Ok((r, g, b))
}

fn linearize_channel(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance in `0.0..=1.0`.
pub fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    0.2126 * linearize_channel(rgb.0)
        + 0.7152 * linearize_channel(rgb.1)
        + 0.0722 * linearize_channel(rgb.2)
}

/// WCAG 2.1 contrast ratio between two `#RRGGBB` colors (`1.0..=21.0`).
pub fn contrast_ratio(fg_hex: &str, bg_hex: &str) -> Result<f64, SiteForgeError> {
    let l1 = relative_luminance(parse_hex_rgb(fg_hex)?);
    let l2 = relative_luminance(parse_hex_rgb(bg_hex)?);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Ok((hi + 0.05) / (lo + 0.05))
}

/// Pick dark (`#141413`) or light (`#FAF8F4`) ink for maximum contrast on `accent_hex`.
pub fn pick_accent_ink(accent_hex: &str) -> Result<(&'static str, f64), SiteForgeError> {
    let dark = contrast_ratio("#141413", accent_hex)?;
    let light = contrast_ratio("#FAF8F4", accent_hex)?;
    if dark >= light {
        Ok(("#141413", dark))
    } else {
        Ok(("#FAF8F4", light))
    }
}
