# Linsang v1.0 — Security, Memory-Safety & Release Audit Summary

**Reviewer:** Codex `gpt-6.3-astra` (strictly read-only, Scalpel #3 + #3b re-audit)  
**Date:** 2026-12-27  
**Initial Scalpel #3 Verdict:** `FIX_REQUIRED` (`CRITICAL=1, HIGH=3, MEDIUM=6, LOW=4`)

---

## Remediations Applied

| # | Severity | Finding | Resolution & Verification |
|---:|---|---|---|
| 1 | `CRITICAL` | `poseljacob/tweet-human-vs-ai-v5` included `669` `ai_opus_*` rows (`362` `ai_opus_casual` + `307` `ai_opus_std`) in pre-audit `HumanVoice` DPO & `HumanPulse v2`. | Added hard closed-LLM source filters/assertions (`opus`/`claude`/`gpt`/`gemini`/`openai`/`anthropic`) in `ml/build_humanvoice_dataset.py`, `ml/train_humanpulse_v2.py`, and `ml/train_lora_lens.py`. Quarantined all pre-audit Opus-exposed artifacts on `tlab`. Retrained `HumanPulse v2-clean` (`open+LFM3 AUROC=0.9542`, `0` Opus rows, `669` excluded) and `HumanVoice LoRA v2-clean` (`clean_pass=92.96%`, automated `HumanPulse v2-clean` `mean p_human=0.656` / `0.624`, win rate vs raw `95.77%` / `96.23%`). Re-packed & installed `humanvoice.lnsg-tone` locked to `f4240740…`. |
| 2 | `HIGH` | Safe `ZeroPackPack::open()` mapped arbitrary external files via `unsafe Mmap::map` without enforcing immutability. | Added `PackBacking::{Owned, Mapped}`. Safe `ZeroPackPack::open()` reads external files into owned memory (`zero unsafe`). Restricted `unsafe open_mmap_unchecked()` strictly to sealed read-only (`0444`) files inside `ImmutablePackStore`. Regression test: `safe_open_survives_external_mutation_and_install_validated_is_atomic`. |
| 3 | `HIGH` | `Engine::install()` validated one file open and `ImmutablePackStore::install()` reopened separately, swapping `active` before semantic mount. | Added `ImmutablePackStore::install_validated()` copying once to private staging, sealing, verifying sections, invoking `Lens::read()` on that exact snapshot, and only then renaming & atomically swapping `active`. Regression test: `install_rejects_mismatched_base_without_publishing_active`. |
| 4 | `HIGH` | Zero `base_model_blake3` accepted universally, contradicting `LNSG-SPEC.md` §5. | Added `ModuleKind::requires_base_model_lock()` and `validate_base_model_lock()` enforced in writer, pack parser, and `Lens::read()`. Regression test: `base_model_lock_enforced_per_kind`. Confirmed all 4 locked v1.0 packs carry `f4240740…` and `linsang-docs.lnsg-kb` carries `0000…`. |
| 5 | `MEDIUM` | Missing HTTP `Host` header validation in `linsangd`. | Enforced exactly one valid `Host` matching listener authority (plus `localhost:<port>` for loopback TCP and loopback authorities only for Unix sockets). Expanded `server::tests::limits`. Verified live on `tlab`: `Host: evil.example:11449` returned HTTP `400`. |
| 6 | `MEDIUM` | Dataset provenance docs misattributed seeded Python builders to Colab open-weight LLMs / pure Rust and listed unused datasets. | Updated `MODEL_LICENSES.md`, `docs/HF_MODEL_CARD.md`, `docs/TECHNICAL_REPORT.md`, and `README.md` with actual Python builders + Rust verifiers and separated optional/unused datasets. |
| 7 | `MEDIUM` | `HF_MODEL_CARD.md` mislabeled `header_dir_blake3` as `file_blake3`. | Published both `header_dir_blake3` and whole-file `file_blake3` (from `linsang-pack verify`), plus `sha256` and `base_model_blake3` lock digest, for all 5 launch cartridges. |
| 8 | `MEDIUM` | `LICENSE-APACHE` contained only the 17-line appendix notice. | Replaced with the complete verbatim Apache License Version 2.0 text (`11,345` bytes, `Copyright 2026 Twarga AI Labs`). |
| 9 | `MEDIUM` | Docs overstated `53` held-out tweets as `53 unseen authors`. | Updated all docs and JSON metadata to `"53 held-out tweets from 9 strictly unseen authors"` and labeled `HumanPulse v2-clean` win rates explicitly as automated detector score comparisons. |
| 10 | `MEDIUM` | `TokenJump` prose overstated skipped model computation. | Clarified that forced tokens pass batched through `decode_tokens`, skipping per-token sampling decisions rather than model computation; retained measured `1.0486×` and `1.0004×` end-to-end speedups. |
| 11 | `LOW` | `HF_MODEL_CARD.md` frontmatter omitted the MIT dual-license option. | Updated frontmatter to `license: other`, `license_name: mit-or-apache-2.0`, `license_link`, plus `mit` and `apache-2.0` tags and separate `LFM Open License v1.0` disclosure. |
| 12 | `LOW` | Studio `take(limit)` made response overflow check unreachable; `Content-Length` unchecked. | Changed to `take((limit + 1) as u64)` with `raw.len() > limit` guard and added duplicate/body-length `Content-Length` verification in `parse_http_response()`. Regression test: `rejects_oversized_daemon_response`. |
| 13 | `LOW` | Release manifests advertised `0.1.0` instead of `1.0.0`. | Bumped `Cargo.toml`, `apps/studio/src-tauri/Cargo.toml`, `apps/studio/src-tauri/tauri.conf.json`, and `apps/studio/package.json` to `1.0.0`. Rebuilt `linsang-studio v1.0.0` (`3.4 MB`), `linsangd`, `linsang-pack`, and `linsang-kb-pack`. |
| 14 | `LOW` | RFC1918 literal IP in Studio loopback unit test. | Replaced with RFC5737 TEST-NET addresses (`192.0.2.50:11439`, `198.51.100.10:80`). |

---

## Scalpel #3b Re-Audit Findings & Final Remediations

Scalpel #3b (`gpt-6.3-astra`, `HEAD 8f14850`) verified **11/14 original findings RESOLVED** and all headline benchmark numbers matching 100%, flagging 6 residual items (`CRITICAL=1, HIGH=2, MEDIUM=2, LOW=1`) — all fixed before Scalpel #3c:

| Item | Severity | Fix & Regression Coverage |
|---|---|---|
| #1 (Python guards) | `CRITICAL` | Added explicit source allowlists (`PERMITTED_DPO_SOURCES`, `PERMITTED_TRAIN_SOURCES`, `PERMITTED_NEG_SOURCES`, `PERMITTED_HV_DPO_SOURCES`) with unconditional `ValueError` checks (never `assert`) across cached/generated `lfm3_negs`, `dpo_raw`, and `extra`, enforcing `rejected_source` OR `source`, checking `temperature.json["version"] == "v2_clean_zero_closed_llm"` before loading `HumanPulse` RL rewards, deriving `zero_closed_llm_*_verified` flags from runtime checks, and recording `dpo_source_counts` in future runs. Added `tools/test_provenance.py`. *(The 300 sampled DPO pairs in v2-clean training came from the verified 1,238-row `humanvoice_dpo_pairs.jsonl` containing only `ai_writer_v3` and `ai_writer_v4`.)* |
| #2 (Store mmap boundary) | `HIGH` | Safe `ImmutablePackStore::new()` defaults to bounded owned memory (`use_mmap: false`). Zero-copy mmap requires explicit `unsafe ImmutablePackStore::new_mmap_unchecked()` with lifetime immutability contract. `Engine` uses safe `ImmutablePackStore::new()` and drops non-KB owned `ZeroPackPack` buffers immediately after extracting metadata/adapters. |
| #4 (Section allowlist) | `HIGH` | Added `optional_sections()` per `ModuleKind` matching `docs/LNSG-SPEC.md` §5 (updated `Tone` optional list to `PROMPT_SYSTEM, EVAL_SUITE`). `validate_sections()` rejects unexpected sections with `UnexpectedSection(ModuleKind, SectionType)`. Test: `unexpected_section_rejected_per_kind`. |
| Mixed strict-244 AUROC | `MEDIUM` | Relabeled `0.730218` as `strict_unseen_eval_244_mixed_incl_zero_shot_opus` (human vs `ai_writer_v3` `0.9413`, `ai_writer_v4` `0.9352`, zero-shot `ai_opus_std` `0.7334`, `ai_opus_casual` `0.2482`) in JSON, script, and `docs/TECHNICAL_REPORT.md`. |
| Bounded safe `open()` | `MEDIUM` | `ZeroPackPack::open()` enforces `MAX_OWNED_PACK_BYTES` (`256 MiB`), validates the 128-byte header before reserving memory, uses `try_reserve_exact()`, performs bounded `take(remaining + 1)` reads, checks exact length, and converts `Vec<u8>::into_boxed_slice()` to `Arc<[u8]>`. Test: `bounded_safe_open_rejects_bad_header_and_oversized_file`. |
| Wildcard/ephemeral `Host` | `LOW` | `server::serve()` passes `stream.local_addr().ok()` instead of listener `addr`, fixing wildcard and port-`0` binds while keeping strict authority validation. |

---

## Scalpel #3c Final Sign-Off

**Audited Revision:** `a6f8a18` (`gpt-6.3-astra`, strictly read-only)  
**Final Counts:** `CRITICAL=0, HIGH=0, MEDIUM=0, LOW=3`  
**Verdict:** **`PASS`**

All 14 original Scalpel #3 findings and all 6 Scalpel #3b residual items are **RESOLVED** (source-verified by Astra; `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, Studio `src-tauri` tests/clippy, `svelte-check`, `vite build`, Python `14/14` tests incl. `3/3` under `python3 -O`, gauntlet verification, and live `tlab` `v1.0.0` smoke test passed at `1,252 MiB` idle / `1,313 MiB` peak RSS with `Host: evil.example:11449` returning HTTP `400`).

### Non-Blocking `LOW` Notes Deferred Post-v1.0

1. `ml/train_lora_lens.py:462-470,728-730`: `dpo_source_counts` is tallied before overlength filtering (should recount encoded pairs or label as sampled-source counts on next training pass).
2. `ml/train_humanpulse_v2.py:493,524,531`: `eval_note` was added to committed `benchmarks/phase2/humanpulse_v2_metrics.json`; persist it inside the script before any future regeneration.
3. `crates/linsang-daemon/src/server.rs:23,73-88`: if TCP `stream.local_addr()` fails, fail closed instead of passing `None` into the Unix-socket `Host` check branch.
