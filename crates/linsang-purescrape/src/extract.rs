//! Streaming byte-level HTML-to-text cleaner backed by a fixed [`ArenaScratch`].
//!
//! Zero heap allocations occur inside the HTML scanning loop; strings are
//! materialized once at the end when building [`ScrapedPage`].

use serde::{Deserialize, Serialize};

use crate::arena::ArenaScratch;
use crate::entity::find_bounded_entity;

/// Clean structured text extracted from a single HTML document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrapedPage {
    pub title: Option<String>,
    pub date: Option<String>,
    pub blocks: Vec<String>,
    pub content_blake3: [u8; 32],
    pub arena_bytes_used: usize,
    pub truncated: bool,
}

const SKIP_SUBTREE_TAGS: &[&[u8]] = &[
    b"script",
    b"style",
    b"noscript",
    b"svg",
    b"nav",
    b"footer",
    b"aside",
    b"header",
    b"template",
    b"iframe",
    b"form",
];

const BLOCK_TAGS: &[&[u8]] = &[
    b"p",
    b"div",
    b"section",
    b"article",
    b"main",
    b"h1",
    b"h2",
    b"h3",
    b"h4",
    b"h5",
    b"h6",
    b"li",
    b"blockquote",
    b"pre",
    b"tr",
    b"td",
    b"th",
    b"dd",
    b"dt",
    b"figcaption",
    b"br",
    b"hr",
];

const VOID_TAGS: &[&[u8]] = &[
    b"area", b"base", b"br", b"col", b"embed", b"hr", b"img", b"input", b"link", b"meta", b"param",
    b"source", b"track", b"wbr",
];

const BOILERPLATE_ATTR_HINTS: &[&[u8]] = &[
    b"cookie",
    b"consent",
    b"gdpr",
    b"onetrust",
    b"cybot",
    b"cookie-banner",
    b"privacy-banner",
    b"cc-banner",
];

const COOKIE_TEXT_PHRASES: &[&[u8]] = &[
    b"we use cookies",
    b"accept all cookies",
    b"cookie preferences",
    b"manage cookie settings",
];

const MAX_SKIP_DEPTH: usize = 64;
const MAX_TITLE_BYTES: usize = 512;
const MAX_DATE_BYTES: usize = 128;

/// Fixed inline skip-tag stack with saturation counter (zero heap allocation).
struct SkipStack {
    entries: [([u8; 32], usize); MAX_SKIP_DEPTH],
    len: usize,
    overflow_depth: usize,
}

impl SkipStack {
    const fn new() -> Self {
        Self {
            entries: [([0u8; 32], 0); MAX_SKIP_DEPTH],
            len: 0,
            overflow_depth: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, name: [u8; 32], name_len: usize) {
        if self.len < MAX_SKIP_DEPTH {
            self.entries[self.len] = (name, name_len);
            self.len += 1;
        } else {
            self.overflow_depth = self.overflow_depth.saturating_add(1);
        }
    }

    fn matches_top(&self, tag: &[u8]) -> bool {
        if self.len == 0 {
            return false;
        }
        let (ref buf, len) = self.entries[self.len - 1];
        &buf[..len] == tag
    }

    fn close_tag(&mut self, tag: &[u8]) -> bool {
        if self.len == 0 {
            return false;
        }
        if self.overflow_depth > 0 && self.matches_top(tag) {
            self.overflow_depth -= 1;
            return true;
        }
        let mut pos = self.len;
        while pos > 0 {
            pos -= 1;
            let (ref buf, len) = self.entries[pos];
            if &buf[..len] == tag {
                self.len = pos;
                self.overflow_depth = 0;
                return true;
            }
        }
        false
    }
}

/// Fixed inline UTF-8 buffer for zero-alloc title/date capture during scanning.
struct InlineText<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> InlineText<N> {
    const fn new() -> Self {
        Self {
            buf: [0u8; N],
            len: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn copy_trimmed_utf8(&mut self, src: &str) {
        let trimmed = src.trim();
        let bytes = trimmed.as_bytes();
        let mut end = bytes.len().min(N);
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[..end].copy_from_slice(&bytes[..end]);
        self.len = end;
    }

    fn push_char(&mut self, ch: char) {
        let mut tmp = [0u8; 4];
        let enc = ch.encode_utf8(&mut tmp).as_bytes();
        if self.len + enc.len() <= N {
            self.buf[self.len..self.len + enc.len()].copy_from_slice(enc);
            self.len += enc.len();
        }
    }

    fn copy_raw_attr_lossy(&mut self, raw: &[u8]) {
        self.len = 0;
        for chunk in raw.utf8_chunks() {
            let mut rest = chunk.valid();
            while let Some(amp) = rest.find('&') {
                for ch in rest[..amp].chars() {
                    self.push_char(ch);
                }
                let after_amp = &rest[amp + 1..];
                if let Some((ch, consumed)) = find_bounded_entity(after_amp) {
                    self.push_char(ch);
                    rest = &after_amp[consumed..];
                } else {
                    self.push_char('&');
                    rest = after_amp;
                }
            }
            for ch in rest.chars() {
                self.push_char(ch);
            }
            if !chunk.invalid().is_empty() {
                self.push_char('\u{FFFD}');
            }
        }
        if let Ok(s) = std::str::from_utf8(&self.buf[..self.len]) {
            let start = s.len() - s.trim_start().len();
            let end = s.trim_end().len();
            if start >= end {
                self.len = 0;
            } else if start > 0 || end < self.len {
                self.buf.copy_within(start..end, 0);
                self.len = end - start;
            }
        }
    }

    fn to_option_string(&self) -> Option<String> {
        if self.len == 0 {
            return None;
        }
        let s = std::str::from_utf8(&self.buf[..self.len]).ok()?;
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn is_ascii_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C')
}

fn contains_ci(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.len() < needle_lower.len() {
        return false;
    }
    haystack.windows(needle_lower.len()).any(|window| {
        window
            .iter()
            .zip(needle_lower)
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
    })
}

fn tag_matches(tag_lower: &[u8], list: &[&[u8]]) -> bool {
    list.contains(&tag_lower)
}

fn parse_tag_name(raw: &[u8]) -> ([u8; 32], usize) {
    let mut name = [0u8; 32];
    let mut len = 0usize;
    for &b in raw {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' {
            if len < name.len() {
                name[len] = b.to_ascii_lowercase();
                len += 1;
            }
        } else {
            break;
        }
    }
    (name, len)
}

/// Find the closing `>` of a tag, respecting quoted attribute values.
fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    let mut quote: u8 = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Advance past a raw-text element (`<script>` or `<style>`) so expressions like
/// `if (a < b)` never swallow the real closing tag.
fn find_raw_text_end(bytes: &[u8], start: usize, tag_lower: &[u8]) -> usize {
    let mut i = start;
    while i + 2 + tag_lower.len() <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' {
            let name_start = i + 2;
            let name_end = name_start + tag_lower.len();
            if bytes[name_start..name_end].eq_ignore_ascii_case(tag_lower) {
                if let Some(&after) = bytes.get(name_end) {
                    if after == b'>' || is_ascii_ws(after) || after == b'/' {
                        if let Some(gt) = find_tag_end(bytes, name_end) {
                            return gt + 1;
                        }
                        return bytes.len();
                    }
                }
            }
        }
        i += 1;
    }
    bytes.len()
}

/// Extract an attribute value slice (case-insensitive name) from tag body bytes.
fn extract_attr<'a>(attrs: &'a [u8], wanted_lower: &[u8]) -> Option<&'a [u8]> {
    let mut i = 0usize;
    while i < attrs.len() {
        while i < attrs.len() && is_ascii_ws(attrs[i]) {
            i += 1;
        }
        let name_start = i;
        while i < attrs.len()
            && (attrs[i].is_ascii_alphanumeric() || matches!(attrs[i], b'-' | b'_' | b':'))
        {
            i += 1;
        }
        let name = &attrs[name_start..i];
        while i < attrs.len() && is_ascii_ws(attrs[i]) {
            i += 1;
        }
        if i >= attrs.len() || attrs[i] != b'=' {
            if name.is_empty() && i < attrs.len() {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < attrs.len() && is_ascii_ws(attrs[i]) {
            i += 1;
        }
        if i >= attrs.len() {
            return None;
        }
        let val = if attrs[i] == b'"' || attrs[i] == b'\'' {
            let quote = attrs[i];
            i += 1;
            let val_start = i;
            while i < attrs.len() && attrs[i] != quote {
                i += 1;
            }
            let slice = &attrs[val_start..i];
            if i < attrs.len() {
                i += 1;
            }
            slice
        } else {
            let val_start = i;
            while i < attrs.len() && !is_ascii_ws(attrs[i]) {
                i += 1;
            }
            &attrs[val_start..i]
        };
        if name.len() == wanted_lower.len()
            && name
                .iter()
                .zip(wanted_lower)
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return Some(val);
        }
    }
    None
}

fn is_cookie_banner_attrs(attrs: &[u8]) -> bool {
    for attr in [b"id".as_slice(), b"class".as_slice()] {
        if let Some(val) = extract_attr(attrs, attr) {
            if BOILERPLATE_ATTR_HINTS.iter().any(|hint| contains_ci(val, hint)) {
                return true;
            }
        }
    }
    false
}

fn is_cookie_text(block: &str) -> bool {
    let bytes = block.as_bytes();
    COOKIE_TEXT_PHRASES
        .iter()
        .any(|phrase| contains_ci(bytes, phrase))
}

#[derive(Default)]
struct BlockState {
    start: usize,
    pending_space: bool,
    total_chars: usize,
    link_chars: usize,
    link_count: usize,
    non_link_words: usize,
    in_word_outside_link: bool,
}

impl BlockState {
    fn begin(&mut self, arena_mark: usize) {
        self.start = arena_mark;
        self.pending_space = false;
        self.total_chars = 0;
        self.link_chars = 0;
        self.link_count = 0;
        self.non_link_words = 0;
        self.in_word_outside_link = false;
    }

    fn push_char(&mut self, ch: char, in_link: bool, arena: &mut ArenaScratch) {
        if ch.is_whitespace() || ch == '\u{00A0}' {
            if self.total_chars > 0 {
                self.pending_space = true;
            }
            if !in_link {
                self.in_word_outside_link = false;
            }
            return;
        }
        if ch.is_control() {
            return;
        }
        if self.pending_space {
            if arena.push_char(' ') {
                self.total_chars += 1;
                if in_link {
                    self.link_chars += 1;
                }
            }
            self.pending_space = false;
        }
        if arena.push_char(ch) {
            self.total_chars += 1;
            if in_link {
                self.link_chars += 1;
            } else if !self.in_word_outside_link {
                self.non_link_words += 1;
                self.in_word_outside_link = true;
            }
        }
    }

    fn push_decoded_slice(&mut self, raw: &[u8], in_link: bool, arena: &mut ArenaScratch) {
        for chunk in raw.utf8_chunks() {
            self.push_str_with_entities(chunk.valid(), in_link, arena);
            if !chunk.invalid().is_empty() {
                self.push_char('\u{FFFD}', in_link, arena);
            }
        }
    }

    fn push_str_with_entities(&mut self, mut rest: &str, in_link: bool, arena: &mut ArenaScratch) {
        while let Some(amp) = rest.find('&') {
            for ch in rest[..amp].chars() {
                self.push_char(ch, in_link, arena);
            }
            let after_amp = &rest[amp + 1..];
            if let Some((decoded, consumed)) = find_bounded_entity(after_amp) {
                self.push_char(decoded, in_link, arena);
                rest = &after_amp[consumed..];
                continue;
            }
            self.push_char('&', in_link, arena);
            rest = after_amp;
        }
        for ch in rest.chars() {
            self.push_char(ch, in_link, arena);
        }
    }

    fn flush(&mut self, arena: &mut ArenaScratch) {
        if self.total_chars == 0 {
            arena.truncate(self.start);
            self.begin(arena.mark());
            return;
        }
        let end = arena.mark();
        let text = arena.slice(self.start..end);
        let trimmed_len = text.trim_end().len();
        let link_heavy = self.link_chars.saturating_mul(100) > self.total_chars.saturating_mul(55);
        let link_farm = self.link_count >= 4 && self.non_link_words < 12;
        let short_pure_link =
            self.link_count >= 1 && self.non_link_words <= 2 && self.total_chars < 48;

        if trimmed_len == 0 || link_heavy || link_farm || short_pure_link || is_cookie_text(text) {
            arena.truncate(self.start);
        } else {
            let final_end = self.start + trimmed_len;
            if final_end < end {
                arena.truncate(final_end);
            }
            if !arena.push_block_range(self.start, final_end) {
                arena.truncate(self.start);
            }
        }
        self.begin(arena.mark());
    }
}

/// Extract clean text blocks, title, and published date using one reusable [`ArenaScratch`].
pub fn extract_html(html: &[u8], arena: &mut ArenaScratch) -> ScrapedPage {
    arena.reset();

    let mut title_buf = InlineText::<MAX_TITLE_BYTES>::new();
    let mut in_title = false;
    let mut title_start = 0usize;
    let mut date_buf = InlineText::<MAX_DATE_BYTES>::new();

    // Fixed inline stack for skipped subtrees + pre-allocated ArenaScratch block slots.
    let mut skip_stack = SkipStack::new();
    let mut link_depth = 0usize;
    let mut block = BlockState::default();
    block.begin(arena.mark());

    let mut i = 0usize;
    while i < html.len() {
        if html[i] == b'<' {
            // HTML comment: <!-- ... --> (unclosed consumes to EOF).
            if html[i..].starts_with(b"<!--") {
                if let Some(rel) = html[i + 4..].windows(3).position(|w| w == b"-->") {
                    i += 4 + rel + 3;
                } else {
                    break;
                }
                continue;
            }
            // Doctype or processing instruction.
            if html[i..].starts_with(b"<!") || html[i..].starts_with(b"<?") {
                if let Some(end) = find_tag_end(html, i + 2) {
                    i = end + 1;
                } else {
                    break;
                }
                continue;
            }

            let Some(end) = find_tag_end(html, i + 1) else {
                break;
            };
            let inside = &html[i + 1..end];
            i = end + 1;

            let mut s = 0usize;
            while s < inside.len() && is_ascii_ws(inside[s]) {
                s += 1;
            }
            let trimmed = &inside[s..];
            if trimmed.is_empty() {
                continue;
            }

            let is_closing = trimmed[0] == b'/';
            let body = if is_closing { &trimmed[1..] } else { trimmed };
            let (name_buf, name_len) = parse_tag_name(body);
            let tag = &name_buf[..name_len];
            if tag.is_empty() {
                continue;
            }
            let attrs = &body[name_len..];
            let self_closing = !is_closing
                && (attrs.iter().rev().find(|b| !is_ascii_ws(**b)) == Some(&b'/')
                    || tag_matches(tag, VOID_TAGS));

            if is_closing {
                if skip_stack.close_tag(tag) {
                    continue;
                }
                if tag == b"title" && in_title {
                    let t_end = arena.mark();
                    if title_buf.is_empty() {
                        title_buf.copy_trimmed_utf8(arena.slice(title_start..t_end));
                    }
                    arena.truncate(title_start);
                    in_title = false;
                    block.begin(arena.mark());
                    continue;
                }
                if tag == b"a" && link_depth > 0 {
                    link_depth -= 1;
                    continue;
                }
                if tag_matches(tag, BLOCK_TAGS) {
                    block.flush(arena);
                }
                continue;
            }

            if !skip_stack.is_empty() {
                if !self_closing && skip_stack.matches_top(tag) {
                    skip_stack.push(name_buf, name_len);
                }
                continue;
            }

            if tag == b"meta" && date_buf.is_empty() {
                let prop = extract_attr(attrs, b"property").or_else(|| extract_attr(attrs, b"name"));
                if let Some(p) = prop {
                    if contains_ci(p, b"article:published_time")
                        || contains_ci(p, b"pubdate")
                        || contains_ci(p, b"publish_date")
                        || p.eq_ignore_ascii_case(b"date")
                    {
                        if let Some(content) = extract_attr(attrs, b"content") {
                            date_buf.copy_raw_attr_lossy(content);
                        }
                    }
                }
                continue;
            }
            if tag == b"time" && date_buf.is_empty() {
                if let Some(dt) = extract_attr(attrs, b"datetime") {
                    date_buf.copy_raw_attr_lossy(dt);
                }
            }

            if tag_matches(tag, SKIP_SUBTREE_TAGS) || is_cookie_banner_attrs(attrs) {
                block.flush(arena);
                if !self_closing {
                    if tag == b"script" || tag == b"style" {
                        i = find_raw_text_end(html, i, tag);
                    } else {
                        skip_stack.push(name_buf, name_len);
                    }
                }
                continue;
            }

            if tag == b"title" {
                block.flush(arena);
                in_title = true;
                title_start = arena.mark();
                continue;
            }

            if tag == b"a" {
                link_depth += 1;
                block.link_count += 1;
                continue;
            }

            if tag_matches(tag, BLOCK_TAGS) {
                block.flush(arena);
            }
            continue;
        }

        let next_lt = html[i..]
            .iter()
            .position(|&b| b == b'<')
            .map_or(html.len(), |p| i + p);
        let text = &html[i..next_lt];
        i = next_lt;

        if !skip_stack.is_empty() {
            continue;
        }
        if in_title {
            for chunk in text.utf8_chunks() {
                crate::entity::decode_entities_into(chunk.valid(), arena);
                if !chunk.invalid().is_empty() {
                    arena.push_char('\u{FFFD}');
                }
            }
            continue;
        }
        block.push_decoded_slice(text, link_depth > 0, arena);
    }

    if in_title {
        let t_end = arena.mark();
        if title_buf.is_empty() {
            title_buf.copy_trimmed_utf8(arena.slice(title_start..t_end));
        }
        arena.truncate(title_start);
    }

    block.flush(arena);
    let arena_bytes_used = arena.len();
    let truncated = arena.was_truncated();
    let blocks: Vec<String> = arena
        .block_ranges()
        .iter()
        .map(|&(s, e)| arena.slice(s..e).to_string())
        .collect();
    let mut hasher = blake3::Hasher::new();
    for (idx, b) in blocks.iter().enumerate() {
        if idx > 0 {
            hasher.update(b"\n");
        }
        hasher.update(b.as_bytes());
    }
    let content_blake3 = *hasher.finalize().as_bytes();

    ScrapedPage {
        title: title_buf.to_option_string(),
        date: date_buf.to_option_string(),
        blocks,
        content_blake3,
        arena_bytes_used,
        truncated,
    }
}
