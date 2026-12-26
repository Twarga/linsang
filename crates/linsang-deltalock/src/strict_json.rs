//! Strictly O(n) RFC 8259 JSON validator rejecting duplicate object keys,
//! oversized payloads, excessive nesting, and malformed escapes (including
//! `\uXXXX` UTF-16 surrogate pairs so `"\u006fp"` equals `"op"`).

use std::collections::HashSet;

use crate::DeltaLockError;

struct JsonScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    max_depth: usize,
}

impl<'a> JsonScanner<'a> {
    fn new(raw: &'a str, max_depth: usize) -> Self {
        Self {
            bytes: raw.as_bytes(),
            pos: 0,
            max_depth,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Result<u8, DeltaLockError> {
        let b = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| DeltaLockError::InvalidJson("unexpected end of JSON input".into()))?;
        self.pos += 1;
        Ok(b)
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), DeltaLockError> {
        let end = self
            .pos
            .checked_add(lit.len())
            .ok_or_else(|| DeltaLockError::InvalidJson("offset overflow".into()))?;
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Ok(())
        } else {
            Err(DeltaLockError::InvalidJson("invalid JSON literal".into()))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, DeltaLockError> {
        let end = self
            .pos
            .checked_add(4)
            .ok_or_else(|| DeltaLockError::InvalidJson("truncated unicode escape".into()))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| DeltaLockError::InvalidJson("truncated unicode escape".into()))?;
        let mut val: u16 = 0;
        for &b in slice {
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => {
                    return Err(DeltaLockError::InvalidJson(
                        "invalid hex digit in unicode escape".into(),
                    ))
                }
            };
            val = (val << 4) | digit;
        }
        self.pos = end;
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, DeltaLockError> {
        if self.next_byte()? != b'"' {
            return Err(DeltaLockError::InvalidJson("expected '\"'".into()));
        }
        let mut out = String::new();
        loop {
            let b = self.next_byte()?;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.next_byte()?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&first) {
                                // High surrogate must be followed by \uXXXX low surrogate.
                                if self.next_byte()? != b'\\' || self.next_byte()? != b'u' {
                                    return Err(DeltaLockError::InvalidJson(
                                        "unpaired high surrogate in JSON string".into(),
                                    ));
                                }
                                let second = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&second) {
                                    return Err(DeltaLockError::InvalidJson(
                                        "invalid low surrogate in JSON string".into(),
                                    ));
                                }
                                let code = 0x10000
                                    + ((u32::from(first - 0xD800)) << 10)
                                    + u32::from(second - 0xDC00);
                                let ch = char::from_u32(code).ok_or_else(|| {
                                    DeltaLockError::InvalidJson("invalid surrogate scalar".into())
                                })?;
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                return Err(DeltaLockError::InvalidJson(
                                    "unexpected low surrogate in JSON string".into(),
                                ));
                            } else {
                                let ch = char::from_u32(u32::from(first)).ok_or_else(|| {
                                    DeltaLockError::InvalidJson("invalid unicode escape".into())
                                })?;
                                out.push(ch);
                            }
                        }
                        _ => {
                            return Err(DeltaLockError::InvalidJson(
                                "invalid escape sequence in JSON string".into(),
                            ))
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(DeltaLockError::InvalidJson(
                        "unescaped control char in JSON string".into(),
                    ))
                }
                _ if b < 0x80 => out.push(b as char),
                _ => {
                    // Multi-byte UTF-8 sequence starting at `self.pos - 1`.
                    let start = self.pos - 1;
                    let width = if b & 0xE0 == 0xC0 {
                        2
                    } else if b & 0xF0 == 0xE0 {
                        3
                    } else if b & 0xF8 == 0xF0 {
                        4
                    } else {
                        return Err(DeltaLockError::InvalidJson(
                            "invalid UTF-8 byte in JSON string".into(),
                        ));
                    };
                    let end = start
                        .checked_add(width)
                        .ok_or_else(|| DeltaLockError::InvalidJson("UTF-8 overflow".into()))?;
                    let slice = self
                        .bytes
                        .get(start..end)
                        .ok_or_else(|| DeltaLockError::InvalidJson("truncated UTF-8".into()))?;
                    let s = std::str::from_utf8(slice).map_err(|_| {
                        DeltaLockError::InvalidJson("invalid UTF-8 sequence".into())
                    })?;
                    out.push_str(s);
                    self.pos = end;
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<(), DeltaLockError> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.next_byte()? {
            b'0' => {}
            b'1'..=b'9' => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(DeltaLockError::InvalidJson("invalid JSON number".into())),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(DeltaLockError::InvalidJson(
                    "expected digit after decimal point".into(),
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(DeltaLockError::InvalidJson(
                    "expected digit in exponent".into(),
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<(), DeltaLockError> {
        self.skip_ws();
        let next = self
            .peek()
            .ok_or_else(|| DeltaLockError::InvalidJson("unexpected end of JSON".into()))?;
        match next {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => {
                let _ = self.parse_string()?;
                Ok(())
            }
            b't' => self.expect_literal(b"true"),
            b'f' => self.expect_literal(b"false"),
            b'n' => self.expect_literal(b"null"),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(DeltaLockError::InvalidJson(
                "unexpected character in JSON value".into(),
            )),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<(), DeltaLockError> {
        if depth > self.max_depth {
            return Err(DeltaLockError::MaxDepthExceeded(self.max_depth));
        }
        let _ = self.next_byte()?; // '{'
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(());
        }
        let mut seen: HashSet<String> = HashSet::new();
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(DeltaLockError::InvalidJson("expected object key".into()));
            }
            let key = self.parse_string()?;
            if !seen.insert(key.clone()) {
                return Err(DeltaLockError::DuplicateKey(key));
            }
            self.skip_ws();
            if self.next_byte()? != b':' {
                return Err(DeltaLockError::InvalidJson("expected ':' after key".into()));
            }
            self.parse_value(depth)?;
            self.skip_ws();
            match self.next_byte()? {
                b',' => continue,
                b'}' => return Ok(()),
                _ => {
                    return Err(DeltaLockError::InvalidJson(
                        "expected ',' or '}' in object".into(),
                    ))
                }
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<(), DeltaLockError> {
        if depth > self.max_depth {
            return Err(DeltaLockError::MaxDepthExceeded(self.max_depth));
        }
        let _ = self.next_byte()?; // '['
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_ws();
            match self.next_byte()? {
                b',' => continue,
                b']' => return Ok(()),
                _ => {
                    return Err(DeltaLockError::InvalidJson(
                        "expected ',' or ']' in array".into(),
                    ))
                }
            }
        }
    }
}

/// Validate RFC 8259 JSON strictly, rejecting oversized payloads, deep nesting,
/// malformed escapes, trailing garbage, and duplicate keys at any depth.
pub fn validate_no_duplicate_keys(
    raw: &str,
    max_depth: usize,
    max_bytes: usize,
) -> Result<(), DeltaLockError> {
    if raw.len() > max_bytes {
        return Err(DeltaLockError::PayloadTooLarge {
            bytes: raw.len(),
            max: max_bytes,
        });
    }
    let mut scanner = JsonScanner::new(raw, max_depth);
    scanner.parse_value(0)?;
    scanner.skip_ws();
    if scanner.pos != scanner.bytes.len() {
        return Err(DeltaLockError::InvalidJson(
            "trailing tokens after JSON value".into(),
        ));
    }
    Ok(())
}
