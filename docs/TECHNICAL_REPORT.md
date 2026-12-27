# Linsang Technical Report

**Twarga AI Labs — v1.0**  
*One 1 GB brain (`LiquidAI/LFM3-1.7B`). Interchangeable `.lnsg` lenses. Pure-Rust deterministic verifiers.*

> **Provenance Guarantee:** Every metric in this report was produced from locked, reproducible evaluation suites and open-weight models (`LiquidAI/LFM3-1.7B`, `google/gemma-4-12B-it`, `Qwen/Qwen3-14B`, `Qwen/Qwen3.5-2B`, `openbmb/MiniCPM5-2B`, `google/gemma-4-E2B-it`). Zero Google Gemini, OpenAI, or Anthropic outputs generated, filtered, labeled, ranked, or scored any training dataset, LoRA weight, probe head, or RL reward. Total Colab compute spent across the entire project: **14.07 CU** (`271.01 CU` remaining of our working balance, reserve floor `50.0 CU`).

---

## 1. Architecture Overview

Instead of shipping a monolithic chatbot wrapper, **Linsang** treats a compact `1.7B` base model (`1,048.7 MiB` `Q4_K_M`) as a reusable **camera body** paired with snap-on **`.lnsg` cartridges**:

- **`ZeroPack (.lnsg)`** (`crates/linsang-zeropack`): 128-byte header + 64-byte SIMD-aligned single-file container with BLAKE3 integrity verification supporting 8 module types (`Skill`, `Knowledge`, `Sense`, `Turbo`, `Judge`, `Language`, `Bridge`, `Tone`).
- **`DeltaLock`** (`crates/linsang-deltalock`): Duplicate-key rejecting strict JSON validator, live-ID grammar synthesis, and transactional patch/undo engine (`rev 0 -> 1 -> 0`).
- **`TokenJump`** (`crates/linsang-daemon`): Grammar-constrained decoding via `llguidance` that skips forced structural tokens (`21–31%` of DocVault tokens, `5.4–6.5%` of SiteForge tokens) without running full forward passes.
- **`PrefixFreeze`** (`crates/linsang-daemon`): Content-addressed snapshots of `LFM3-1.7B`'s hybrid KV/recurrent state so warm cartridge prompts skip redundant prefill (`2.53×–3.21×` faster TTFT on CPU).
- **`MicroIndex`** (`crates/linsang-microindex`): Pure-Rust BM25 + 1-bit binary signature retrieval (`p95 = 4.64 ms`, `< 2 MB` RAM, zero ONNX runtime bloat) with hard token-budgeted evidence packets (`<= 450` tokens).
- **`PureScrape`** (`crates/linsang-purescrape`): Streaming 256 KB arena HTML-to-evidence cleaner for optional `WebBridge`.
- **`route_probe.lprb`** (`20,587 B`): Linear classification head reading mean-pooled `LFM3-1.7B` `Q4_K_M` hidden states (`0..48` tokens) to route requests across `siteforge_gen`, `siteforge_patch`, `docvault`, `humanvoice`, and `general` without burning generation tokens.
- **`AutoGear` + `linsangd`** (`crates/linsang-daemon`): Hardware-aware CPU/GPU profile detector (disabling `CPU_REPACK` heap duplication when `n_gpu_layers == 0`, capping `BATCH = 128`, lazy single-active LoRA swapping), loopback HTTP API, and resource-bounded Luau pack sandbox.
- **`Linsang Studio`** (`apps/studio/`): Thin Tauri v2 + Svelte 5 desktop client (`3.4 MB` stripped LTO binary, `41.5 KB` gzip JS, `4.8 KB` gzip CSS) with `0 ms` `Alt+Space`/`Ctrl+K` command palette and pure `TcpStream` loopback proxying.

---

## 2. Phase 2 Progression (Raw Base vs. Specialized LoRAs)

All three lenses were trained on **100% open data** (`KalnRangelov/landing-page-training-data` MIT, `poseljacob/tweet-human-vs-ai-v5` MIT, and deterministic fixed-point financial documents generated in pure Rust with seed `0x2026d0c1`, `0` overlap with locked gauntlets). Each LoRA adapter is rank-16 (`30.74 MiB` `f16` GGUF, `10` target linear projections).

| Suite | Raw `LFM3-1.7B` (`fp16`, T4) | `Linsang 1.7B` (`fp16`, T4) | Delta | Stage Kept |
|---|---:|---:|---:|---|
| **DocVault 200** (overall verifier pass) | `113/200 (56.5%)` | **`196/200 (98.0%)`** | `+41.5 pp` | SFT (`32/32` > DPO `31/32`) |
| — `contract_summary` (40) | `40/40 (100.0%)` | **`40/40 (100.0%)`** | `0.0 pp` | |
| — `invoice` (100) | `73/100 (73.0%)` | **`100/100 (100.0%)`** | `+27.0 pp` | |
| — `receipt` (60) | `0/60 (0.0%)` | **`56/60 (93.3%)`** | `+93.3 pp` | |
| **SiteForge 50** (overall verifier pass) | `2/50 (4.0%)` | **`47/50 (94.0%)`** | `+90.0 pp` | SFT (`32/32` > DPO `31/32`) |
| — `generate` (30) | `0/30 (0.0%)` | **`29/30 (96.7%)`** | `+96.7 pp` | 1 `low_accent_contrast` |
| — `patch` (20) | `2/20 (10.0%)` | **`18/20 (90.0%)`** | `+80.0 pp` | 2 `patch_apply_error` |
| **HumanVoice 71** (rubric `clean_pass`) | `2.82%` | **`98.59%`** | `+95.8 pp` | RLVR (`14/32 -> 15/32`) |
| — `spark_prefix_leak` | `36.62%` | **`0.00%`** | `-36.6 pp` | |
| — Mean hashtags / emojis / em-dashes | `3.37 / 0.87 / 1.00` | **`0.00 / 0.00 / 0.00`** | eliminated | |
| — `HumanPulse v2` blind win vs. raw (`all71` / `strict53`) | — | **`98.59% / 100.0%`** | — | `AUROC = 0.9257` (strict eval-244) |
| **Probe Heads** (`28,827 B` total) | — | `route` `100.0%` / `truth` `0.5268` AUROC | — | `truth_probe` **disabled** |

*Reference:* On `HumanPulse v2` (`ModernBERT-base`), real human tweets averaged `p_human = 0.5997` (`all71`) and `0.6465` (`strict53`); `HumanVoice` LoRA averaged `0.4317` / `0.4291`; raw `LFM3-1.7B` averaged `0.0195` / `0.0110` (`98.1%` caught as AI). On unseen strict-53 authors, `HumanVoice` had **`0.0` 5-gram overlap** with training tweets.

---

## 3. Phase 3 Live `tlab` Proof (No-GPU Laptop CPU)

Measured end-to-end on **`tlab`** (`Intel i7-10610U`, 4 physical / 8 logical cores, CPU-only, `ctx=4096`, `5` active verified `.lnsg` packs, `benchmarks/phase3/tlab_proof.json`):

- **Memory Footprint:** **`1,433 MiB` peak `VmHWM` / `1,345 MiB` idle HTTP** (reduced `-779 MiB` from `2,212 MiB` by disabling `use_extra_bufts` on CPU, setting `BATCH = 128`, and lazy single-active LoRA swapping).
- **`route_probe.lprb` (retrained on `Q4_K_M` mean-pooled states):** **`10/10 (100.0%)`** on unseen structured + natural prompts, mean `754.5 ms`, minimum confidence `0.9763` (`val_acc = 1.0`, `val_nll = 9e-06`).
- **`SiteForge` (6 sites, `llguidance`):** **`6/6 (100.0%)`** both modes, `DeltaLock` patch + undo verified (`rev 0 -> 1`, title restored), `PrefixFreeze` **`6,287.2 -> 1,956.5 ms` (`3.21×`)**, `TokenJump` `5.4–6.5%` forced (`1.0004×`), mean **`13.91 tok/s`**.
- **`DocVault` (15 docs, `llguidance`):** **`14/15 (93.3%)`** both modes, `PrefixFreeze` **`9,962.5 -> 3,933.7 ms` (`2.53×`)**, `TokenJump` **`21.2–31.1%` forced (`1.0486×`)**, mean **`8.91 tok/s`**.
- **`HumanVoice` smoke:** `3/3` clean.
- **`MicroIndex` KB (`linsang-docs`):** `p95 = 4.64 ms`, `max_token_count = 225 <= 450`.
- **Luau sandbox:** `3/3` passed (`transform_ok`, `infinite_loop_aborted`, `memory_bomb_aborted`).

---

## 4. Phase 4 `Linsang Studio`

Built with **Tauri v2 + Svelte 5 runes + Vite 6** (`apps/studio/`):

- Stripped LTO release binary (`linsang-studio`): **`3.4 MB` (`3,553,784 B`)**.
- Frontend bundle: **`41.5 KB` gzip JS**, **`4.8 KB` gzip CSS**.
- `svelte-check`: `0` errors, `0` warnings; `src-tauri`: `3/3` tests passing, `0` clippy warnings.
- Security: pure `TcpStream` loopback daemon proxy omitting browser `Origin`/`Sec-Fetch-Site` headers; global `Alt+Space` / `Ctrl+K` `0 ms` command palette; audited across 7 views in headless Firefox.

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

`LFM3-1.7B` is the **smallest (`1.05 GB`), lowest-RAM (`1.19 GB`), and fastest token generator (`18.35 tok/s`)** on a plain laptop CPU — `27%` faster generation than `Qwen3.5-2B`, `32%` faster than `MiniCPM5-2B`, and `56%` faster than `gemma-4-E2B-it` (while `gemma-4-E2B-it` beats it clearly on prompt prefill: `89.20` vs `38.50 tok/s`).

### 5B. Giant Open-Weight Rivals on Colab `Tesla T4` (`14.6 GB` VRAM)

Parameter counts below are verified Hugging Face `safetensors.total` counts (not packed 4-bit `uint8` tensor counts). Full JSONs live in `benchmarks/phase5/`.

| System | True Params | Quantization / Runtime | DocVault 200 | DV Lat | SiteForge 50 (`gen` / `patch`) | HV 71 `clean_pass` (`distinct_2`) |
|---|---:|---|---:|---:|---:|---:|
| Raw `LiquidAI/LFM3-1.7B` | `1.70B` | `fp16` (T4) | `113/200 (56.5%)` (rec `0/60`) | `0.96 s` | `2/50 (4.0%)` (`0/30` / `2/20`) | `2.8%` (`0.900`) |
| `Qwen/Qwen3-14B` (zero-shot) | **`14.77B`** | `4-bit NF4` (T4) | `120/200 (60.0%)` (inv `59/100`, rec `21/60`) | `7.91 s` | `6/50 (12.0%)` (`0/30` / `6/20`) | `77.5%` (`0.947`) |
| `google/gemma-4-12B-it` (zero-shot) | **`11.96B`** | `4-bit NF4` (T4) | `153/200 (76.5%)` (inv `99/100`, rec `14/60`) | `9.14 s` | `8/50 (16.0%)` (`0/30` / `8/20`) | **`100.0%`** (`0.870`) |
| **`Linsang 1.7B`** (LoRA + verifier) | **`1.70B`** | `fp16` (T4) | **`196/200 (98.0%)`** (inv `100/100`, rec `56/60`) | **`1.22 s`** | **`47/50 (94.0%)`** (`29/30` / `18/20`) | `98.6%` (`0.870`) |
| **`Linsang 1.7B` (`tlab` daemon)** | **`1.70B`** | `Q4_K_M` CPU (`1,433 MiB` RSS) | `14/15 (93.3%)` subset | CPU | `6/6 (100.0%)` gen subset | `3/3` smoke clean |

**Key Takeaways:**
- On **DocVault 200**, a specialized **`1.7B` model (`196/200 = 98.0%`) beats both `12B` (`76.5%`, `+21.5 pp`) and `14.8B` (`60.0%`, `+38.0 pp`)** zero-shot dense rivals while running **`6.5×–7.5×` faster** on the same T4 GPU. Both giant rivals scored `40/40` on `contract_summary`, yet dropped sharply on receipts (`14/60` Gemma, `21/60` Qwen — frequently treating printed line totals as unit prices and multiplying by quantity) and `Qwen3-14B` also had `102` `line_math_mismatch` errors on invoices (`59/100`).
- On **SiteForge `patch`** (where the full `DeltaLock` op schema was given to all models), **`Linsang 1.7B` (`18/20 = 90.0%`)** beat `gemma-4-12B-it` (`8/20 = 40.0%`) and `Qwen3-14B` (`6/20 = 30.0%`) by `+50–60 pp` in `1.11 s` vs `3.22–4.51 s`.
- On **HumanVoice 71** (deterministic hygiene rubric), **`gemma-4-12B-it` (`100.0%`, `71/71`) slightly edged `Linsang 1.7B` (`98.6%`, `70/71`)**, while `Linsang 1.7B` beat `Qwen3-14B` (`77.5%`, which emitted `0.63` em-dashes/tweet and `11.3%` spark prefix leaks; `Qwen3-14B` had the highest `distinct_2` lexical diversity at `0.947`). `Linsang 1.7B`'s `HumanVoice` LoRA eliminated `95.8 pp` of the raw `LFM3-1.7B` slop gap (`2.8% -> 98.6%`) with `0.0` emojis, `0.0` hashtags, and `0.0` em-dashes.

---

## 6. Honest Limitations

1. **`truth_probe.lprb` is near-random (`0.5268` AUROC):** A linear probe on `LFM3-1.7B` hidden states did not reliably separate valid from invalid outputs. It is kept **disabled** and is not used as a production gate; deterministic Rust verifiers and `DeltaLock` perform structural and arithmetic validation instead.
2. **Quantization drift on receipt arithmetic (`tlab` `Q4_K_M`):** On the live CPU proof, `1/15` DocVault documents (`dv_rec_002`) drifted by 20 cents (`7966` expected vs `7986` emitted) under `Q4_K_M`. The Rust verifier caught and rejected the error immediately rather than silently saving bad numbers.
3. **`gemma-4-E2B-it` has faster CPU prompt prefill:** On `tlab`, `gemma-4-E2B-it` processed prompts at `89.20 tok/s` vs `LFM3-1.7B`'s `38.50 tok/s` (`2.3×` faster prefill), though at the cost of `2.63×` more RAM (`3,123 MiB` vs `1,186 MiB`) and `36%` slower token generation. `PrefixFreeze` mitigates prefill cost for repeated cartridge prefixes.
4. **Zero-shot evaluation methodology:** Giant rivals were evaluated in `4-bit NF4` (required by `T4` `14.6 GB` VRAM) under the exact same strict JSON prompt without extra few-shot arithmetic examples or grammar-constrained decoding. On `SiteForge generate`, zero-shot rivals were not given full per-block Rust struct definitions (explaining their `0/30` parse rate), whereas `SiteForge patch` did include the complete op schema. `HumanPulse v2` (`ModernBERT-base`) was not run on Stage B rivals because `torch` is not installed locally; only the deterministic rubric and 5-gram overlap ran on those outputs.
5. **Skipped larger MoE rivals:** `thinkingmachines/Inkling-2-Mini` (`26.39B` params) and `Qwen/Qwen4-35B-A3B` (`56.82B` total params) were skipped because Colab `A100`/`G4`/`L4` capacity returned HTTP `503`/timeout and neither fits in `T4`'s `14.6 GB` VRAM even in 4-bit.
6. **General 1.7B ceiling:** A `1.7B` body excels inside narrow lenses backed by verifiers, grammars, and `MicroIndex` local retrieval. Without an attached knowledge pack or search bridge, it still lacks the broad memorized world trivia and complex multi-file software-architecture capability of frontier models.
