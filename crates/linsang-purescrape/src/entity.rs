//! Pure-Rust HTML entity decoder for named and numeric references.

use crate::arena::ArenaScratch;

pub(crate) const MAX_ENTITY_BODY: usize = 16;
const MAX_NUMERIC_DIGITS: usize = 7;

fn lookup_named(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        "mdash" => Some('\u{2014}'),
        "ndash" => Some('\u{2013}'),
        "hellip" => Some('\u{2026}'),
        "copy" => Some('\u{00A9}'),
        "reg" => Some('\u{00AE}'),
        "trade" => Some('\u{2122}'),
        "lsquo" => Some('\u{2018}'),
        "rsquo" => Some('\u{2019}'),
        "ldquo" => Some('\u{201C}'),
        "rdquo" => Some('\u{201D}'),
        _ => None,
    }
}

fn decode_numeric(body: &str) -> Option<char> {
    let (digits, radix) =
        if let Some(rest) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
            (rest, 16)
        } else if let Some(rest) = body.strip_prefix('#') {
            (rest, 10)
        } else {
            return None;
        };

    if digits.is_empty() || digits.len() > MAX_NUMERIC_DIGITS {
        return None;
    }
    let code = u32::from_str_radix(digits, radix).ok()?;
    // Reject NUL, surrogates (handled by char::from_u32), > U+10FFFF, and C0/C1 controls
    // except tab/LF/CR.
    if code == 0
        || (code < 0x20 && !matches!(code, 0x09 | 0x0A | 0x0D))
        || (0x7F..=0x9F).contains(&code)
    {
        return None;
    }
    char::from_u32(code)
}

/// Attempt to decode a single entity body (between `&` and `;`).
pub fn resolve_entity(body: &str) -> Option<char> {
    if body.is_empty() || body.len() > MAX_ENTITY_BODY {
        return None;
    }
    if body.starts_with('#') {
        decode_numeric(body)
    } else {
        lookup_named(body)
    }
}

/// Bounded O(1) entity lookup scanning at most `MAX_ENTITY_BODY + 1` bytes.
///
/// Never scans the full remainder on `&`-flood inputs.
pub(crate) fn find_bounded_entity(after_amp: &str) -> Option<(char, usize)> {
    let scan_len = after_amp.len().min(MAX_ENTITY_BODY + 1);
    let window = &after_amp.as_bytes()[..scan_len];
    let semi = window.iter().position(|&b| b == b';')?;
    // `b';'` is ASCII, so `semi` and `semi + 1` are always valid UTF-8 char boundaries.
    let ch = resolve_entity(&after_amp[..semi])?;
    Some((ch, semi + 1))
}

/// Decode entities in `input` directly into `arena` without heap allocation.
pub fn decode_entities_into(input: &str, arena: &mut ArenaScratch) {
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        if amp > 0 {
            arena.push_str(&rest[..amp]);
        }
        let after_amp = &rest[amp + 1..];
        if let Some((ch, consumed)) = find_bounded_entity(after_amp) {
            arena.push_char(ch);
            rest = &after_amp[consumed..];
            continue;
        }
        // Keep the literal '&' when not a valid/supported entity reference.
        arena.push_char('&');
        rest = after_amp;
    }
    if !rest.is_empty() {
        arena.push_str(rest);
    }
}

/// Decode entities in `input` and return a newly allocated `String`.
pub fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        if let Some((ch, consumed)) = find_bounded_entity(after_amp) {
            out.push(ch);
            rest = &after_amp[consumed..];
            continue;
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}
