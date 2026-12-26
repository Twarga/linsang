# `P1-PURESCRAPE` Cross-Family Re-Audit (`deepseek/deepseek-v4.1-flash`)

- Usage: `{'inputTokens': 286379, 'outputTokens': 30105, 'cacheReadTokens': 195328, 'cacheWriteTokens': 0}` (`247152 ms`)

- Blocker #1: **fixed** — `entity.rs:70-76` caps scanning at `MAX_ENTITY_BODY + 1`; all decoding paths use it (`entity.rs:87,108`, `extract.rs:194,466,667`), with no unbounded `find(';')`; 512 KB flood test present at `lib.rs:262-279`.
- Blocker #2: **fixed** — zero-alloc cookie checks (`extract.rs:389-392`, `238-249`), inline `SkipStack` (`extract.rs:89-142`), pre-allocated block slots (`arena.rs:9,21,44,113-126`), and inline title/date buffers (`extract.rs:512,515`); heap materialization only after the loop (`extract.rs:688`).
- Blocker #3: **REJECT** — new panic in `InlineText::copy_raw_attr_lossy` at `extract.rs:209-215`. For an all-whitespace date attribute (e.g. `<meta property="date" content=" ">` via `extract.rs:603-612`, or `<time datetime=" ">` via `extract.rs:618-620`), `start` equals 1 while `end` is 0; the condition at line 212 passes and `self.buf.copy_within(start..end, 0)` at line 214 panics on an inverted range (`saturating_sub` on line 213 occurs too late).

VERDICT_PURESCRAPE: REJECT
