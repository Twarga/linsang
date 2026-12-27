You are GPT-6.3 Astra performing Scalpel #3b — a strictly **READ-ONLY** re-audit of your 14 findings from `Linsang v1.0` Scalpel #3. Do NOT edit, create, or delete any files.

Verify directly in the repository whether EVERY single one of the 14 findings below is properly resolved (report any residual bug or regression honestly!):

1. CRITICAL #1 (Closed-LLM rows in HumanVoice/HumanPulse):
   - Check `ml/build_humanvoice_dataset.py`, `ml/train_humanpulse_v2.py`, `ml/train_lora_lens.py`, `benchmarks/phase2/dataset_ir_summary.json`, `benchmarks/phase2/humanpulse_v2_metrics.json`, `benchmarks/phase2/humanvoice_train_metrics.json`, `benchmarks/phase2/lora_humanvoice_eval.json`, `benchmarks/phase5/rivals_summary.json`.
   - Confirm `669` `ai_opus_*` rows excluded, zero closed-LLM rows in training, honest zero-shot Opus eval disclosure (`0.7302` AUROC).
2. HIGH #2 (`ZeroPackPack::open()` sound memory vs `unsafe open_mmap_unchecked()`): check `crates/linsang-zeropack/src/pack.rs`, `crates/linsang-zeropack/src/store.rs`, `crates/linsang-zeropack/tests/pack.rs`.
3. HIGH #3 (Single-snapshot `install_validated()` before rename and `active` swap): check `crates/linsang-zeropack/src/store.rs`, `crates/linsang-daemon/src/engine.rs`.
4. HIGH #4 (Kind-specific `base_model_blake3` locks): check `crates/linsang-zeropack/src/wire.rs`, `pack.rs`, `lib.rs`, `crates/linsang-daemon/src/engine.rs`, `crates/linsang-zeropack/tests/pack.rs`.
5. MEDIUM #5 (HTTP `Host` header validation): check `crates/linsang-daemon/src/server.rs`.
6. MEDIUM #6 (Accurate Python builder + Rust verifier provenance & unused datasets separated): check `MODEL_LICENSES.md`, `docs/HF_MODEL_CARD.md`, `docs/TECHNICAL_REPORT.md`, `README.md`.
7. MEDIUM #7 (`header_dir_blake3` vs whole-file `file_blake3` + `sha256` labels): check `docs/HF_MODEL_CARD.md`.
8. MEDIUM #8 (Complete Apache License 2.0 text): check `LICENSE-APACHE`.
9. MEDIUM #9 (`53 held-out tweets from 9 strictly unseen authors` + automated detector label): check `README.md`, `docs/TECHNICAL_REPORT.md`, `docs/HF_MODEL_CARD.md`, `benchmarks/phase2/dataset_ir_summary.json`, `benchmarks/phase2/lora_humanvoice_eval.json`.
10. MEDIUM #10 (Accurate `TokenJump` forced-token batching prose): check `README.md`, `docs/TECHNICAL_REPORT.md`.
11. LOW #11 (`HF_MODEL_CARD.md` dual-license frontmatter): check `docs/HF_MODEL_CARD.md`.
12. LOW #12 (Studio `take(limit + 1)` overflow check & `Content-Length` verification): check `apps/studio/src-tauri/src/lib.rs`.
13. LOW #13 (Version `1.0.0` synchronized): check `Cargo.toml`, `apps/studio/src-tauri/Cargo.toml`, `apps/studio/src-tauri/tauri.conf.json`, `apps/studio/package.json`.
14. LOW #14 (RFC5737 TEST-NET test IPs): check `apps/studio/src-tauri/src/lib.rs`.

Also spot-check the updated `HumanVoice v2-clean` and Stage B numbers across `README.md`, `docs/TECHNICAL_REPORT.md`, `docs/HF_MODEL_CARD.md`, and `benchmarks/phase5/rivals_summary.json` against the Phase 2/5 JSON files.

Required output format:
- Brief status line (`RESOLVED` or `OPEN`) for each item #1..#14 with exact `file:line`.
- Any newly introduced issue (severity, `file:line`, failure scenario, minimal fix).
- Exact summary line: `COUNTS: CRITICAL=<n>, HIGH=<n>, MEDIUM=<n>, LOW=<n>`
- Exact release-gate line: `VERDICT: PASS` (ONLY if `CRITICAL=0` and `HIGH=0`) or `VERDICT: FIX_REQUIRED`.
