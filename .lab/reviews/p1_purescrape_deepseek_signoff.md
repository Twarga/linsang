# `P1-PURESCRAPE` Cross-Family Sign-Off (`deepseek/deepseek-v4.1-flash`)

- Usage: `{'inputTokens': 56400, 'outputTokens': 1557, 'cacheReadTokens': 35584, 'cacheWriteTokens': 0}` (`17667 ms`)

`copy_raw_attr_lossy` guards `start >= end` → sets `self.len = 0`, so whitespace-only attributes no longer call `copy_within` with an inverted range; the remaining branches are bounds-safe.
`InlineText`'s other methods (`copy_trimmed_utf8`, `push_char`, `to_option_string`) clamp/check against `N` and `self.len`, with no indexing panics.
`handles_whitespace_only_date_attributes_without_panicking` covers both fully-whitespace meta/`datetime` (yields `None`) and whitespace-padded fallback date (`Some("2026-12-26")`).
VERDICT_PURESCRAPE: PASS
