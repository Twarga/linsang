# Linsang Technical Report

**Twarga AI Labs — v1.0-clean**  
*One 1 GB brain (`LiquidAI/LFM3-1.7B`). Interchangeable `.lnsg` lenses. Pure-Rust deterministic verifiers.*

> **Provenance Guarantee (v1.0-clean):** Every metric in this report was produced from locked evaluation suites and open-weight models (`LiquidAI/LFM3-1.7B`, `google/gemma-4-12B-it`, `Qwen/Qwen3-14B`, `Qwen/Qwen3.5-2B`, `openbmb/MiniCPM5-2B`, `google/gemma-4-E2B-it`). Following the Codex Astra Scalpel #3 audit, all `669` `ai_opus_*` rows from `poseljacob/tweet-human-vs-ai-v5` were removed, pre-audit Opus-exposed checkpoints were quarantined, and `HumanPulse v2-clean` + `HumanVoice LoRA v2-clean` were retrained from scratch with zero closed-LLM rows in training, adapters, probes, or RL rewards. Total Colab compute spent across the entire project: **14.76 CU** (`270.32 CU` remaining, reserve floor `50.0 CU`).

---

## 1. Architecture Overview

Instead of shipping a monolithic chatbot wrapper, **Linsang** treats a compact `1.7B` base model (`1,048.7 MiB` `Q4_K_M`, BLAKE3 `f4240740…`) as a reusable **camera body** paired with snap-on **`.lnsg` cartridges**:

- **`ZeroPack (.lnsg)`** (`crates/linsang-zeropack`): 128-byte header + 64-byte SIMD-aligned single-file container with BLAKE3 integrity verification, kind-specific `base_model_blake3` locks (`LNSG-SPEC.md` §5), safe owned-memory `ZeroPackPack::open()`, `unsafe open_mmap_unchecked()` restricted to sealed store-owned files, and single-snapshot `install_validated()`.
- **`DeltaLock`** (`crates/linsang-deltalock`): Duplicate-key rejecting strict JSON validator, live-ID grammar synthesis, and transactional patch/undo engine (`rev 0 -> 1 -> 0`).
- **`TokenJump`** (`crates/linsang-daemon`): Grammar-constrained decoding via `llguidance` that identifies forced structural tokens (`21.2–31.1%` in DocVault, `5.4–6.5%` in SiteForge), skips per-token sampling decisions, and batches forced tokens through `decode_tokens` (it reduces sampling/loop overhead rather than skipping model computation, yielding measured `1.0486×` and `1.0004×` end-to-end CPU speedups).
- **`PrefixFreeze`** (`crates/linsang-daemon`): Content-addressed snapshots of `LFM3-1.7B`'s hybrid KV/recurrent state so warm cartridge prompts skip redundant prefill (`2.53×–3.21×` faster TTFT on CPU).
- **`MicroIndex`** (`crates/linsang-microindex`): Pure-Rust BM25 + 1-bit binary signature retrieval (`p95 = 4.64 ms`, `< 2 MB` RAM, zero ONNX runtime bloat) with hard token-budgeted evidence packets (`<= 450` tokens).
- **`PureScrape`** (`crates/linsang-purescrape`): Streaming 256 KB arena HTML-to-evidence cleaner for optional `WebBridge`.
- **`route_probe.lprb`** (`20,587 B`): Linear classification head reading mean-pooled `LFM3-1.7B` `Q4_K_M` hidden states (`0..48` tokens) to route requests across `siteforge_gen`, `siteforge_patch`, `docvault`, `humanvoice`, and `general` without burning generation tokens.
- **`AutoGear` + `linsangd v1.0.0`** (`crates/linsang-daemon`): Hardware-aware CPU/GPU profile detector (disabling `CPU_REPACK` heap duplication when `n_gpu_layers == 0`, capping `BATCH = 128`, lazy single-active LoRA swapping), loopback HTTP API with strict single `Host` authority validation, and resource-bounded Luau pack sandbox.
- **`Linsang Studio v1.0.0`** (`apps/studio/`): Thin Tauri v2 + Svelte 5 desktop client (`3.4 MB` stripped LTO binary, `40.78 kB` gzip JS, `4.75 kB` gzip CSS) with `0 ms` `Alt+Space`/`Ctrl+K` command palette and validated pure `TcpStream` loopback proxying.

---

## 2. Phase 2 Progression (Raw Base vs. Specialized LoRAs)

Dataset builders used in v1.0-clean:
- **`siteforge`**: Seeded Python builder `ml/build_siteforge_dataset.py` consuming `KalnRangelov/landing-page-training-data` (`MIT`, `train_only`, `500` parsed rows -> `2,300` rows + `450` DPO pairs), verified by pure-Rust `linsang-siteforge` (`0` overlap with `SiteForge 50`).
- **`docvault`**: Seeded Python fixed-point generator `ml/build_docvault_dataset.py` (`seed=0x2026d0c1`, `2,600` rows + `450` DPO pairs), verified by pure-Rust `linsang-docvault` (`0` overlap with `DocVault 200`). (`LiquidAI/structured-extraction` was unavailable in the builder environment and not consumed.)
- **`humanvoice` (v2-clean)**: `ml/build_humanvoice_dataset.py` consuming `poseljacob/tweet-human-vs-ai-v5` (`MIT`) filtered to drop all `669` `ai_opus_*` rows, retaining `619` human SFT rows + `1,238` open-weight DPO pairs (`ai_writer_v3` + `ai_writer_v4`), paired with `HumanPulse v2-clean` (`ModernBERT-base` trained on those open rows + `619` self-generated raw `LFM3-1.7B` negatives only).

Each LoRA adapter is rank-16 (`30.74 MiB` `f16` GGUF, `10` target linear projections).

| Suite | Raw `LFM3-1.7B` (`fp16`, T4) | `Linsang 1.7B` (`fp16`, T4) | Delta | Stage Kept |
|---|---:|---:|---:|---|
| **DocVault 200** (overall verifier pass) | `113/200 (56.5%)` | **`196/200 (98.0%)`** | `+41.5 pp` | SFT (`32/32` > DPO `31/32`) |
| — `contract_summary` (40) | `40/40 (100.0%)` | **`40/40 (100.0%)`** | `0.0 pp` | |
| — `invoice` (100) | `73/100 (73.0%)` | **`100/100 (100.0%)`** | `+27.0 pp` | |
| — `receipt` (60) | `0/60 (0.0%)` | **`56/60 (93.3%)`** | `+93.3 pp` | |
| **SiteForge 50** (overall verifier pass) | `2/50 (4.0%)` | **`47/50 (94.0%)`** | `+90.0 pp` | SFT (`32/32` > DPO `31/32`) |
| — `generate` (30) | `0/30 (0.0%)` | **`29/30 (96.7%)`** | `+96.7 pp` | 1 `low_accent_contrast` |
| — `patch` (20) | `2/20 (10.0%)` | **`18/20 (90.0%)`** | `+80.0 pp` | 2 `patch_apply_error` |
| **HumanVoice 71 v2-clean** (rubric `clean_pass`) | `2.82%` | **`92.96%`** | `+90.1 pp` | RLVR (`7->19/32`, `val 2.2942`) |
| — `spark_prefix_leak` | `36.62%` | **`0.00%`** | `-36.6 pp` | |
| — Mean hashtags / emojis / em-dashes | `3.37 / 0.87 / 1.00` | **`0.00 / 0.00 / 0.00`** | eliminated | |
| — Automated `HumanPulse v2-clean` win vs raw (`all71` / `strict53`*) | — | **`95.77% / 96.23%`** | — | Open+LFM3 `AUROC = 0.9542` |
| **Probe Heads** (`28,827 B` total) | — | `route` `100.0%` / `truth` `0.5268` AUROC | — | `truth_probe` **disabled** |

*\*`strict53` denotes **`53` held-out tweets from `9` strictly unseen authors** (zero author overlap with training). Win rate is an automated `HumanPulse v2-clean` detector score comparison, not a human preference study. Real human tweets averaged `p_human = 0.7733` (`all71`) / `0.8502` (`strict53`); `HumanVoice v2-clean` averaged `0.6557` / `0.6245`; raw `LFM3-1.7B` averaged `0.0416` / `0.0340` (`96.2%` caught as AI). On the mixed 244-row strict evaluation (human vs `ai_writer_v3`, `ai_writer_v4`, plus zero-shot `ai_opus_std` and `ai_opus_casual`), `HumanPulse v2-clean` scored `0.7302` AUROC (`ai_opus_std = 0.7334`, `ai_opus_casual = 0.2482`, `ai_writer_v3 = 0.9413`, `ai_writer_v4 = 0.9352`).*

---

## 3. Phase 3 Live `tlab` Proof (No-GPU Laptop CPU)

Measured end-to-end on **`tlab`** (`Intel i7-10610U`, 4 physical / 8 logical cores, CPU-only, `ctx=4096`, `5` active verified `.lnsg` packs, `benchmarks/phase3/tlab_proof.json`):

- **Memory Footprint:** **`1,433 MiB` peak `VmHWM` / `1,345 MiB` idle HTTP** (reduced `-779 MiB` from `2,212 MiB` by disabling `use_extra_bufts` on CPU, setting `BATCH = 128`, and lazy single-active LoRA swapping).
- **`route_probe.lprb` (retrained on `Q4_K_M` mean-pooled states):** **`10/10 (100.0%)`** on unseen structured + natural prompts, mean `754.5 ms`, minimum confidence `0.9763` (`val_acc = 1.0`, `val_nll = 9e-06`).
- **`SiteForge` (6 sites, `llguidance`):** **`6/6 (100.0%)`** both modes, `DeltaLock` patch + undo verified (`rev 0 -> 1`, title restored), `PrefixFreeze` **`6,287.2 -> 1,956.5 ms` (`3.21×`)**, `TokenJump` `5.4–6.5%` forced tokens batched (`1.0004×`), mean **`13.91 tok/s`**.
- **`DocVault` (15 docs, `llguidance`):** **`14/15 (93.3%)`** both modes, `PrefixFreeze` **`9,962.5 -> 3,933.7 ms` (`2.53×`)**, `TokenJump` **`21.2–31.1%` forced tokens batched (`1.0486×`)**, mean **`8.91 tok/s`**.
- **`MicroIndex` KB (`linsang-docs`):** `p95 = 4.64 ms`, `max_token_count = 225 <= 450`.
- **Luau sandbox:** `3/3` passed (`transform_ok`, `infinite_loop_aborted`, `memory_bomb_aborted`).
- **Post-audit `v1.0.0` live smoke test (`humanvoice v2-clean` + `Host` guard):** `HEALTH 200`, `PACKS 200` (all 5 locked packs), `ROUTE 200` (`humanvoice`, `conf=0.9998`), `HUMANVOICE 200`, `KB 200` (`150` tok), `Host: evil.example:11449` -> **`400 Bad Request`**.

---

## 4. Phase 4 `Linsang Studio v1.0.0`

Built with **Tauri v2 + Svelte 5 runes + Vite 6** (`apps/studio/`):

- Stripped LTO release binary (`linsang-studio v1.0.0`): **`3.4 MB`**.
- Frontend bundle: **`40.78 kB` gzip JS**, **`4.75 kB` gzip CSS**.
- `svelte-check`: `0` errors, `0` warnings; `src-tauri`: `4/4` tests passing, `0` clippy warnings.
- Security: pure `TcpStream` loopback daemon proxy omitting `Origin`/`Sec-Fetch-Site` headers, strict `take(limit + 1)` response overflow bound, `Content-Length` integrity check, global `Alt+Space` / `Ctrl+K` `0 ms` command palette.

---

## 5. Phase 5 Benchmarks

### 5A. `tlab` CPU-Only Speed, Memory, and Disk Head-to-Head (`0.00 CU`)

Identical `llama-cli` flags (`-c 4096 -b 128 -ub 128 -t 4 -n 128 --single-turn --simple-io --reasoning off --no-repack`), idle host (`load_avg = 0.00`), median of 2 runs (`benchmarks/phase5/tlab_cpu_rivals.json`):

| Model (`Q4_K_M`) | Disk (MiB) | Peak RSS (MiB) | Prompt (tok/s) | Gen (tok/s) |
|---|---:|---:|---:|---:|
| **`LiquidAI/LFM3-1.7B` (Linsang body)** | **`1,048.7`** | **`1,185.6`** | `38.50` | **`18.35`** |
| `Qwen/Qwen3.5-2B` | `1,221.5` | `1,416.1` | `41.95` | `14.40` |
| `openbmb/MiniCPM5-2B` | `1,489.0` | `1,723.0` | `35.60` | `13.85` |
| `google/gemma-4-E2B-it` | `2,962.8` | `3,123.1` | **`89.20`** | `11.80` |

### 5B. Giant Open-Weight Rivals on Colab `Tesla T4` (`14.6 GB` VRAM)

Parameter counts below are verified Hugging Face `safetensors.total` counts (not packed 4-bit `uint8` tensor counts). Full JSONs live in `benchmarks/phase5/`.

| System | True Params | Quant / Runtime | DocVault 200 | DV Lat | SiteForge 50 (`gen` / `patch`) | HV 71 `clean_pass` (`distinct_2`) | HV 71 `p_human` (`all71` / `strict53`) |
|---|---:|---|---:|---:|---:|---:|---:|
| Raw `LiquidAI/LFM3-1.7B` | `1.70B` | `fp16` (T4) | `113/200 (56.5%)` | `0.96 s` | `2/50 (4.0%)` (`0/30` / `2/20`) | `2.8%` (`0.900`) | `0.042 / 0.034` |
| `Qwen/Qwen3-14B` (zero-shot) | **`14.77B`** | `4-bit NF4` (T4) | `120/200 (60.0%)` | `7.91 s` | `6/50 (12.0%)` (`0/30` / `6/20`) | `77.5%` (`0.947`) | `0.581 / 0.538` |
| `google/gemma-4-12B-it` (zero-shot) | **`11.96B`** | `4-bit NF4` (T4) | `153/200 (76.5%)` | `9.14 s` | `8/50 (16.0%)` (`0/30` / `8/20`) | **`100.0%`** (`0.870`) | **`0.687 / 0.688`** |
| **`Linsang 1.7B`** (v1.0-clean) | **`1.70B`** | `fp16` (T4) | **`196/200 (98.0%)`** | **`1.22 s`** | **`47/50 (94.0%)`** (`29/30` / `18/20`) | `93.0%` (`0.873`) | `0.656 / 0.624` |
| **`Linsang 1.7B` (`tlab` daemon)** | **`1.70B`** | `Q4_K_M` CPU | `14/15 (93.3%)` subset | CPU | `6/6 (100.0%)` gen subset | live smoke OK | — |

**Key Takeaways:**
- On **DocVault 200**, **`Linsang 1.7B` (`98.0%`)** beat both `12B` (`76.5%`, `+21.5 pp`) and `14.8B` (`60.0%`, `+38.0 pp`) zero-shot dense rivals while running **`6.5×–7.5×` faster** on the same T4 GPU. Both giant rivals scored `40/40` on contracts, yet dropped sharply on receipts (`14/60` Gemma, `21/60` Qwen) and `Qwen3-14B` also missed `41/100` invoices.
- On **SiteForge `patch`** (full `DeltaLock` op schema supplied to all models), **`Linsang 1.7B` (`18/20 = 90.0%`)** beat `gemma-4-12B-it` (`8/20 = 40.0%`) and `Qwen3-14B` (`6/20 = 30.0%`).
- On **HumanVoice 71** (zero closed-LLM training rows), **`Linsang 1.7B v2-clean`** (`93.0%` clean pass, `0.656`/`0.624` `HumanPulse v2-clean` `mean p_human`) **beat `Qwen/Qwen3-14B` (`14.77B`) on both metrics** (`77.5%`, `0.581`/`0.538`) and closed most of the gap to `google/gemma-4-12B-it` (`11.96B`: `100.0%`, `0.687`/`0.688`).

---

## 6. Honest Limitations

1. **`truth_probe.lprb` is near-random (`0.5268` AUROC):** Kept **disabled** and not shipped; deterministic Rust verifiers and `DeltaLock` handle structural/arithmetic gating instead.
2. **Quantization drift on receipt arithmetic (`tlab` `Q4_K_M`):** `1/15` DocVault documents (`dv_rec_002`) drifted by 20 cents (`7966` vs `7986` cents) under `Q4_K_M`; caught immediately by the Rust verifier.
3. **`gemma-4-E2B-it` has faster CPU prompt prefill:** `89.20` vs `38.50 tok/s` (`2.3×` faster), at the cost of `2.63×` more RAM (`3,123 MiB` vs `1,186 MiB`) and `36%` slower token generation.
4. **Zero-shot evaluation methodology:** Giant rivals ran in `4-bit NF4` (`T4` `14.6 GB` VRAM limit) without few-shot arithmetic examples or grammar constraints; `SiteForge generate` did not supply full per-block Rust struct definitions to zero-shot rivals (`0/30` parse rate), whereas `patch` supplied the complete op schema. `HumanPulse v2-clean` was trained without Opus examples, so its mixed strict-244 AUROC of `0.7302` (combining human vs `ai_writer_v3` `0.9413`, `ai_writer_v4` `0.9352`, zero-shot `ai_opus_std` `0.7334`, and `ai_opus_casual` `0.2482`) is reported honestly alongside its `0.9542` open+LFM3 AUROC.
5. **Skipped larger MoE rivals:** `thinkingmachines/Inkling-2-Mini` (`26.39B`) and `Qwen/Qwen4-35B-A3B` (`56.82B` total params) were skipped because Colab `A100`/`G4`/`L4` returned `503`/timeout and neither fits in `T4`'s `14.6 GB` VRAM even in 4-bit.
6. **General 1.7B ceiling:** A `1.7B` body excels inside narrow lenses backed by verifiers, grammars, and `MicroIndex` local retrieval — not open-ended world trivia without an attached KB pack or complex multi-file software architecture.
