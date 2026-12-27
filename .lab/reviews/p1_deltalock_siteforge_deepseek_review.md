# `P1-DELTALOCK-SITEFORGE` Cross-Family Audit (`deepseek/deepseek-v4.1-flash`)

- Usage: `{'inputTokens': 3673729, 'outputTokens': 106084, 'cacheReadTokens': 3432704, 'cacheWriteTokens': 0}` (`896962 ms`)

**`linsang-deltalock` — PASS**
- RFC 8259 scanning is strict and linear: escapes/surrogates bounded with no overflow (`strict_json.rs:107-136`), spec-exact string/number/whitespace rules (`strict_json.rs:86-221`), trailing-token rejection (`strict_json.rs:326-330`), size cap (`strict_json.rs:317-322`).
- Duplicate keys decoded before dedup within each object (`strict_json.rs:263`), depth checked per container (`strict_json.rs:247-248,285-286`).
- Patch flow checks revision (`patch.rs:253-257`), mutates only an evolving clone (`patch.rs:272-275`), uses `checked_add` for revision (`patch.rs:390-391`), validates raw JSON first (`patch.rs:401`); history truncate/drain is bounded (`patch.rs:451-459`).
- Schema subset keyword list matches generated schema (`schema.rs:12-23,26-43`); cache eviction bounds entries (`schema.rs:245-277`).

Non-blocking nits:
- Every JSON string value is decoded into a heap `String` just to be dropped (`strict_json.rs:90,232-234`) — still O(n), extra allocation only.
- `RetryPolicy::max_retries` is `pub` (`patch.rs:36-37`), bypassing the `<=2` check in `new` (`patch.rs:50-57`); no retry consumer exists in-crate.
- `max_json_bytes` is enforced only on the raw-JSON path (`patch.rs:401`), not on the direct in-memory `apply_batch` path; per-string/depth limits still apply (`patch.rs:289`).
- `validate_llguidance_subset` recurses without a depth cap and matches any map key, including property names, so arbitrary hand-written schemas can be over-rejected (`schema.rs:26-43`); generated schemas are shallow and unaffected.
- Schema requires `after_id` as a key (`schema.rs:89,119`) while serde `Option` allows omission; cache hashes raw `max_ops` (`schema.rs:189`) while schema clamps `.max(1)` (`schema.rs:147`) — harmless mismatch/extra miss.

**`linsang-siteforge` — PASS**
- All user content in `compile_site`/`render_block` is passed through `escape_html` (quoted attributes included): `compiler.rs:23-36,437-860,869-875`.
- `sanitize_url` is effectively allowlist-only (`/`, `#`, `http://`, `https://`, `mailto:`), rejecting control bytes and dangerous schemes (`compiler.rs:39-64`); unsafe URLs fall back to `#` (`compiler.rs:85-92`).
- WCAG math matches 2.1 (channel linearization, luminance weights, contrast ratio, ink selection): `theme.rs:243-275`; hex parsing bounds-checks before slicing (`theme.rs:225-241`).
- No panics on untrusted inputs in compiler/theme/verifier; `compile_site` failure is only invalid accent (`compiler.rs:864-866,881-899`), and `verify_site` already reports it (`verifier.rs:394-407`).
- Static clippy check: no `question_mark` or fixed-size `chunks_exact` patterns; every dependency in both `Cargo.toml` files is referenced.

Non-blocking nits:
- `verifier.rs:451-452` scans the whole compiled HTML (including escaped user text) for `FORBIDDEN_CSS_TOKENS`, so a `CodeShowcase` CSS sample containing e.g. `linear-gradient(` or `font-weight: 800` yields a false `forbidden_css` error; generated CSS itself can never contain them.
- Verifier coverage gaps: `warnings` is never populated (`verifier.rs:114`), and several rendered fields skip `check_chrome_text`/link-like checks — `HeroSplit` preview `comparison` (`verifier.rs:173-176`), `ArchitectureDiagram.node.meta` (`247-250`), `CodeShowcase` language/code (`272-281`), `WorkflowSteps.step.number` (`289-292`), `PricingTiers` price/period (`324-331`), `ChangelogFeed` date/version (`355-357`).
- `build_css` interpolates `accent_hex` raw (`compiler.rs:96`); safe only because `compile_site:865` validates it via `pick_accent_ink` before `build_css:866` — fragile coupling, not an injection path.
- `sanitize_url` rejects literal `//` (`compiler.rs:42`) but allows `/\host` (`compiler.rs:54`), which WHATWG parsers normalize to scheme-relative `//host`; non-escalation since `https://` links are already allowed.
- `from_tracked_document` deserializes `SiteTheme` without validating `accent_hex` (`blocks.rs:395-396`), so `apply_patch_json` can return a doc with an invalid accent that only fails later at compile/verify; compiler still errors before CSS emission.

Blocking defects: none.

VERDICT_DELTALOCK: PASS
VERDICT_SITEFORGE: PASS
