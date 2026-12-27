# `P1-DOCVAULT-EVALS` Cross-Family Audit (`deepseek/deepseek-v4.1-flash`)

- Usage: `{'inputTokens': 2741011, 'outputTokens': 65574, 'cacheReadTokens': 2490880, 'cacheWriteTokens': 0}` (`529734 ms`)

No blocking defects found in either area. Read-only static audit results:

**DocVault**
- Duplicate keys rejected before deserialization at `crates/linsang-docvault/src/schema.rs:96-97` (DeltaLock scanner rejects escaped/surrogate aliases and enforces 32-depth / 256 KiB caps).
- ISO dates validated strictly by byte shape, ASCII digits, `1900..=2100`, Gregorian leap rules, and post-validation ordering (`crates/linsang-docvault/src/verifier.rs:50-86`, `:143-146`, `:231-234`). Currency uses an exact uppercase allowlist (`verifier.rs:10-13`, `:89-91`).
- Fixed-point math promotes `i64*i64` into `i128` (`verifier.rs:105-108`), which cannot overflow (`max ≈ 8.51e37 < i128::MAX ≈ 1.70e38`), and sign-adjusted half-away rounding matches the generator (`tools/generate_eval_gauntlets.py:203-205`). Negative credit notes pass with consistent negative subtotal/total and zero tax/discount; the five locked credit-note rows (lines 20, 40, 60, 80, 100) satisfy `verifier.rs:155-183`. Negative tax/discount/tip/contract value are rejected (`verifier.rs:155-161`, `:199-205`, `:242-246`).
- CSV neutralization prefixes `'` for `= + - @ \t \r` before RFC-4180 quoting/escaping (`crates/linsang-docvault/src/export.rs:10-20`); numeric columns are typed `i64`/counts rendered to decimal only (`export.rs:41-45`, `:56-60`, `:73`). Locked gauntlet test requires exactly 200 rows and verifier/self-score pass (`crates/linsang-docvault/tests/gauntlet_check.rs:15-36`).

**KB pack + gauntlets**
- JSONL parsing rejects invalid UTF-8/JSON, missing sections/text, and empty corpora (`crates/linsang-kb-pack/src/lib.rs:68-104`). Packing is BM25-only, deterministic, hashes the exact passage JSONL (`lib.rs:128`), and writes required `ManifestJson`/`MicroIndexDb`/`KbZstdBlocks` sections (`lib.rs:139-148`). Query opens, verifies all section digests, and deserializes the checksummed MicroIndex (`lib.rs:155-166`); CLI handles missing/unknown flags and invalid `--top-k` without indexing panics (`crates/linsang-kb-pack/src/bin/linsang-kb-pack.rs:13-85`).
- Clippy-relevant checks: no `chunks_exact` in the target crates (`as_chunks` used elsewhere), `is_multiple_of` used at `verifier.rs:51`, and all manifest dependencies are used (`crates/linsang-docvault/Cargo.toml:10-15`, `crates/linsang-kb-pack/Cargo.toml:10-16`).
- Gauntlet generation is deterministic (`SEED` at `tools/generate_eval_gauntlets.py:18`, fixed RNG order `:373-377`, sorted JSON keys `:365`, `:381`, `:405`) and manifest SHA-256 checks recompute over file bytes (`:379-400`, `:421-423`).

**Non-blocking nits**
- Line-item verification allows a ±1 cent rounding tolerance (`crates/linsang-docvault/src/verifier.rs:109`), consistent with the `~expected` message (`:116`) but looser than zero-tolerance exact math.
- KB input JSONL uses plain `serde_json::from_str` (`crates/linsang-kb-pack/src/lib.rs:77`), so duplicate keys are last-wins; docvault is strict, KB pack has no such invariant stated.
- `--verify` does not recheck manifest `bytes` (`tools/generate_eval_gauntlets.py:416-429`); SHA-256 and count checks still cover drift.
- `env::args()` at `crates/linsang-kb-pack/src/bin/linsang-kb-pack.rs:13` can panic on non-UTF-8 OS argv (same convention as existing `linsang-pack`); normal CLI errors are clean.
- HumanVoice artifact is a locked protocol/split spec (`tools/generate_eval_gauntlets.py:337-360`, `:381-382`), not a 327-row JSONL; matches checked-in `evals/humanvoice_protocol.json`.

VERDICT_DOCVAULT: PASS
VERDICT_KBPACK: PASS
