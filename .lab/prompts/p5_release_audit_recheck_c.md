You are GPT-6.3 Astra performing Scalpel #3c — a strictly **READ-ONLY** final verification re-audit of your 6 remaining items from Scalpel #3b (`Linsang v1.0`). Do NOT edit, create, or delete any files.

Verify directly in the repository whether EVERY single item below is cleanly resolved:

1. CRITICAL #1 (residual Python provenance guards):
   - `ml/build_humanvoice_dataset.py`: explicit `PERMITTED_DPO_SOURCES`, unconditional `ValueError`, derived `zero_closed_llm_train_verified`.
   - `ml/train_humanpulse_v2.py`: `validate_permitted_train_rows()` validates BOTH cached/generated `lfm3_negs` (`PERMITTED_NEG_SOURCES`) AND `combined_train` (`PERMITTED_TRAIN_SOURCES`) via unconditional `ValueError`, deriving `zero_closed_llm_train_verified` from validation.
   - `ml/train_lora_lens.py`: `validate_hv_dpo_rows()` validates `dpo_raw`, `extra`, and final sampled `dpo_raw` checking `rejected_source` OR `source` (rejects missing/closed/unknown with `ValueError`); `verify_clean_hp_checkpoint()` enforces `temperature.json["version"] == "v2_clean_zero_closed_llm"` before loading RLVR rewards; records `dpo_source_counts` and `zero_closed_llm_dpo_verified`.
   - `tools/test_provenance.py`: unit tests covering all three scripts' unconditional guards (run under `python3 -m unittest`).
2. HIGH #2 (`ImmutablePackStore` safe API vs `unsafe new_mmap_unchecked`):
   - `crates/linsang-zeropack/src/store.rs`: `ImmutablePackStore::new()` uses safe bounded owned memory (`use_mmap: false`); `unsafe new_mmap_unchecked()` documents lifetime immutability; `crates/linsang-daemon/src/engine.rs` uses safe `ImmutablePackStore::new()` and drops owned `ZeroPackPack` buffers for non-KB packs after loading.
3. HIGH #4 (Section allowlist per `ModuleKind` matching `docs/LNSG-SPEC.md` §5):
   - `docs/LNSG-SPEC.md` §5 (`Tone` allows `PROMPT_SYSTEM, EVAL_SUITE`).
   - `crates/linsang-zeropack/src/wire.rs`: `optional_sections()` + `validate_sections()` rejects any non-required/non-optional section with `UnexpectedSection(ModuleKind, SectionType)`.
   - `crates/linsang-zeropack/tests/pack.rs`: `unexpected_section_rejected_per_kind`.
4. MEDIUM (Mixed strict-244 AUROC label):
   - `benchmarks/phase2/humanpulse_v2_metrics.json`: `strict_unseen_eval_244_mixed_incl_zero_shot_opus` + `eval_note`.
   - `docs/TECHNICAL_REPORT.md` & `ml/train_humanpulse_v2.py`: accurately describes `0.7302` as mixed strict-244 AUROC (not Opus-only).
5. MEDIUM (Bounded safe `ZeroPackPack::open()`):
   - `crates/linsang-zeropack/src/pack.rs`: `MAX_OWNED_PACK_BYTES` (256 MiB), 128-byte header pre-validation before body allocation, `try_reserve_exact`, bounded `take(remaining + 1)`, exact length verification, `Arc::from(buf.into_boxed_slice())`.
   - `crates/linsang-zeropack/tests/pack.rs`: `bounded_safe_open_rejects_bad_header_and_oversized_file`.
6. LOW (Wildcard & ephemeral bind `Host` validation):
   - `crates/linsang-daemon/src/server.rs`: passes `stream.local_addr().ok()` in `serve()`, plus unit test for ephemeral port `127.0.0.1:0`.

Required output format:
- Status line (`RESOLVED` or `OPEN`) for each item #1..#6 with exact `file:line`.
- Any newly introduced issue (severity, `file:line`, failure scenario, minimal fix).
- Exact summary line: `COUNTS: CRITICAL=<n>, HIGH=<n>, MEDIUM=<n>, LOW=<n>`
- Exact release-gate line: `VERDICT: PASS` (ONLY if `CRITICAL=0` and `HIGH=0`) or `VERDICT: FIX_REQUIRED`.
