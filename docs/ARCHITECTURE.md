# Linsang System Architecture — Twarga AI Labs

**Core Thesis:** *One 1 GB brain. Interchangeable `.lnsg` lenses. Download a system, not a naked model.*

**Target Platforms:** PC-first (**Windows, Linux, macOS**, explicitly **64-bit only** in Phase 1 — from no-GPU laptops like `tlab` to GPU workstations); **Android and ARM** later.

---

## 1. Phase 1 Strategy: Boring-Correct Baseline First

Per the Phase 0 `GPT-6.3 Astra` architecture audit (`.lab/reviews/phase0_astra_review.md`), Phase 1 ships a rock-solid baseline first and gates every optimization independently behind capability checks and differential benchmarks:

```text
Validated Immutable ZeroPack (.lnsg)
  → Ordinary LFM3-1.7B Decoding (--reasoning off)
  → Constrained Generation (llguidance tested JSON Schema subset)
  → Transactional Rust Verification & Rollback
  → BM25-First Passage Retrieval (MicroIndex)
```

Optional accelerators — **`TokenJump`**, **`PrefixFreeze`**, **1-bit binary retrieval**, and **`DFlash2`** — are enabled independently **only after** passing differential correctness tests and real throughput/recall benchmarks against this baseline.

---

## 2. High-Level Topology

```text
┌────────────────────────────────────────────────────────────────┐
│  Linsang Studio (Tauri v2 · Svelte 5 · < 15 MB · < 45 MB RAM) │
│  Warm Obsidian #111110 · Archival Paper #FAF8F4 · Ember #D9643A│
│  Visual Lenses: SiteForge · HumanVoice · DocVault · Wiki-Mini  │
└──────────────────────────────┬─────────────────────────────────┘
                               │ Unix Socket / Named Pipe / Local MCP
┌──────────────────────────────▼─────────────────────────────────┐
│  linsangd (Decoupled Persistent Rust Daemon)                   │
│  • Keeps LFM3-1.7B-Q4_K_M.gguf (~1.05 GB, mmap) hot in RAM     │
│  • Window close never unloads model; reopen < 50 ms            │
│  • Air-gapped by default (explicit .lnsg-bridge for web/files) │
├────────────────────────────────────────────────────────────────┤
│  1. ZeroPack Store (.lnsg)     immutable versioned mmap store  │
│  2. llama-cpp-2 + AutoGear     CPU SIMD / Vulkan / CUDA / Metal│
│     • --reasoning off default  avoids wasted <think> tokens    │
│     • DFlash2 OFF by default   gated on hidden-state API+bench │
│  3. llguidance + TokenJump     tokenizer-exact fast-forward    │
│  4. PrefixFreeze (local cache) disposable hybrid state cache   │
│  5. DeltaLock + Verifiers      sequential patch + rev check    │
│  6. MicroIndex + PureScrape    BM25-first passage; 256KB arena │
│  7. Probe Heads (< 500 KB)     Route · Truth · Embed           │
│  8. mlua (Luau) Sandbox        capped RAM + instruction budget │
└────────────────────────────────────────────────────────────────┘
```

---

## 3. Core Base Model (`LiquidAI/LFM3-1.7B`)

Verified from official `LFM3-1.7B` configuration:
- **13 layers** Gated Short Convolutions (fixed-size recurrent state)
- **5 layers** Sliding-Window Attention (bounded KV window)
- **6 layers** Global Attention (standard KV cache)
- **Vocabulary:** Fixed `128,000`-token tokenizer.
- **License:** LFM Open License v1.0 (free commercially up to $10M USD/yr revenue). Isolated behind a `ModelBackend` trait so Apache-2.0 models can swap in later.
- **Operational note from `tlab` measurement (2026-11-12):** `--reasoning off` is mandatory for structured lenses so `<think>` does not waste hundreds of CPU tokens.

---

## 4. Core Components & Astra-Hardened Contracts

### 4.1 `ZeroPack (.lnsg)` — Immutable, Portable Container
See [`docs/LNSG-SPEC.md`](LNSG-SPEC.md) (v1.0-rc2):
- Explicit 64-bit target, explicit little-endian wire encode/decode (no `#[repr(C)]` pointer casts).
- `header_dir_blake3` covers canonical header fields + directory; `section_blake3` verifies every section at install time; large `.lnsg-kb` blocks verify lazily on read.
- Versioned immutable files + active-generation pointer swap (safe on Windows & concurrent readers).
- Embedded `LORA_GGUF` materialized as a verified read-only file inside the immutable store dir for `llama_adapter_lora_init`.

### 4.2 `TokenJump` — Tokenizer-Exact Fast-Forward Protocol
- **Never conflate a unique byte prefix with a unique token:** independently re-tokenizing forced strings can change conditioning when merged tokens cross field boundaries.
- Required protocol:
  1. Consume `llguidance` `Constraint` fast-forward tokens, token healing, and backtracking directly.
  2. Maintain **one authoritative token history** shared by parser, backend, and output assembler.
  3. Batch-decode every committed forced token with exact positions and sequence IDs, respecting batch limits.
  4. Request fresh logits on the **final forced token** before sampling the next branch.
  5. Handle context exhaustion, partial UTF-8, EOS, and cancellation cleanly.
- **Performance honesty:** No assumed 35–60% compute-saving guarantee; batching forced tokens reduces sequential decode steps, not model token evaluation. Measure end-to-end latency, evaluated tokens, and decode calls separately, and pass differential tests against ordinary constrained decoding before enabling by default.

### 4.3 Transactional Hybrid Rollback & `PrefixFreeze` Local Cache
- **Hybrid rollback rule:** Truncating KV positions does **not** reconstruct overwritten convolution states (13 layers) or evicted sliding-window history (5 layers).
- Every speculative branch, verifier retry, grammar backtrack, or cancellation operates on a **transaction checkpoint** containing: global KV, sliding-window KV, recurrent conv state, token history, positions, parser state, sampler/RNG state, pending output, and drafter state (if active).
- Where the pinned `llama.cpp` backend does not support exact partial recurrent restore, fall back cleanly to **reset + accepted-prefix replay**.
- **`PrefixFreeze`:** Strictly a **disposable local machine cache** (never downloaded inside `.lnsg`), keyed by the canonical length-delimited key in `LNSG-SPEC.md §9`. Verify restored state supplies valid next-token logits before treating restore as a fast path.

### 4.4 `DFlash2` Speculative Decoding (Disabled by Default)
- Official `LiquidAI/LFM3-1.7B-DFlash2` requires target hidden states from **layers 2, 6, 10, 18, and 22** (not just next-token logits).
- **Default:** OFF. Only enabled after proving: (a) the pinned `llama.cpp` backend exposes those 5 intermediate layer activations cleanly, (b) adapter swaps drain in-flight work and invalidate both target and draft states, (c) speculative verification checks against the adapted + grammar-constrained distribution, and (d) measured wall-clock throughput beats baseline (`> 1.25×`) per adapter stack and workload.

### 4.5 `DeltaLock` — Sequential Transactional Patch Engine
- Structured workspaces (e.g., `SiteForge` `SiteDocument`) use stable IDs (`blk_nav_01`, `blk_hero_02`, ...) and a monotonic `revision` counter.
- **Pinned `llguidance` JSON Schema subset:** Avoid unsupported features (e.g., complex `oneOf` combinations); validate every generated schema against the pinned `llguidance` version in CI.
- **Grammar compilation cache:** Cache compiled grammar artifacts by `(schema_version, tokenizer_hash, canonical_live_ids)` and benchmark compile p95 separately from per-token masking.
- **Hard validation rules:**
  - Reject duplicate JSON keys, unknown fields, invalid operation combinations, and oversized values.
  - Validate every operation in a `PatchBatch` **sequentially against the evolving cloned document** (so remove-then-update on the same `target_id` is rejected cleanly!).
  - Optimistic concurrency check: commit only if document `revision == base_revision`.
  - Bound grammar compilation time, parser memory, and micro-repair retries (max 2).

### 4.6 `MicroIndex` — BM25-First Passage Retrieval
- **Passage-level indexing** (never article-level truncation) storing article & section provenance so answer-bearing paragraphs survive budgeting (`≤ 450` tokens).
- **Model-agnostic KB fingerprint:** `.lnsg-kb` manifests record vocabulary, analyzer, and projection fingerprints independently of `base_model_blake3`.
- **BM25-first release gate:** Compare BM25 alone vs. BM25 + 1-bit binary signatures (with IDF weighting and normalization) on Recall@20, MRR, answer-containing evidence rate, cold/warm p95 latency, and resident memory. Note: scanning 1.4M × 32-byte signatures equals ~44.8 MB per full query — drop the binary branch if it does not deliver measurable incremental recall within latency budgets.

### 4.7 `PureScrape`, Probe Heads & `AutoGear`
- **`PureScrape`:** Optional `WebBridge`-gated streaming HTML cleaner reusing a single 256 KB arena buffer; strips scripts/styles/nav/cookie boilerplate by text-to-link density and emits ≤ 3 cited Evidence Cards.
- **Probe Heads (`< 500 KB`):** Optional linear/MLP heads (`Route`, `Truth`, `Embed`) reading `LFM3-1.7B` final-layer hidden states directly when the backend exposes them.
- **`AutoGear`:** 1-second boot probe selecting `Metal` (macOS), `CUDA` (Nvidia), `Vulkan` (AMD/Intel), or CPU SIMD (`AVX2`/`AVX-512`/`NEON`), enforcing `--reasoning off` on structured lenses and explicit backend capability flags.

---

## 5. Three-Machine Pipeline & Strict TOS Firewall

| Machine / Provider | Role | Strict Policy |
| --- | --- | --- |
| **Colab `L4` (24 GB) & short `A100` bursts** | Open-source ML training (`SFT LoRA+ → DPO → DAPO RLVR → SDPO` + `HumanPulse` + Probe Heads) & rival accuracy benchmarks (`Inkling 2 Mini`, `Qwen4-35B`, `12B`) | Only public HF datasets + open-weight models + deterministic Rust verifiers; `colab run` auto-teardown; 50 CU reserve floor |
| **`tlab` (i7-10610U, 30 GB RAM, no GPU)** | Rust CI/build factory, real no-GPU PC speed & RAM proof (`~/llm/models/LFM3-1.7B-Q4_K_M.gguf` cached), rival CPU tests, 75s launch film render | Unlimited (`$0`); always report idle vs loaded contention transparently |
| **Dev PC (Ryzen AI 9 365 / Radeon 880M)** | Local development, Vulkan verification, Tauri Studio visual audits | Runs `tools/labctl.py` governor |
| **`codex` (`gpt-6.3-astra`)** | Surgical scalpel ONLY: unsafe/FFI/mmap Rust, final release security review, 75s launch film script/pacing | Max `3` calls / rolling 5h; HARD-BLOCKED from `ml_data`/`ml_reward`/`ml_train` |
| **`commandcode` (`deepseek/deepseek-v4.1-flash`)** | Bulk code, tests, UI components, docs | Model whitelist locked; `$7.50` soft cap; HARD-BLOCKED from `ml_data`/`ml_reward`/`ml_train` |
| **Antigravity (`Gemini Neon` + `Gemini Helium`)** | CTO, architecture, SVG logo, `unslop` visual audits, cross-family critic, `tlab`/`colab` driver | HARD-BLOCKED from `ml_data`/`ml_reward`/`ml_train` |

---

## 6. Design Tokens (`Linsang Studio`)

- **Dark Studio (default):** Background `#111110`, Surface `#181816`, Hairline `rgba(244, 242, 237, 0.08)`.
- **Light Editorial:** Background `#FAF8F4`, Surface `#FFFFFF`, Ink `#141413`.
- **Single Accent:** Raw Ember `#D9643A` (no hue gradients, no glow effects, no emoji chrome).
- **Typography:** Clean sans UI + `tabular-nums` monospace for telemetry (`tok/s`, `TokenJump %`, `RAM MB`).
- **Motion:** `0 ms` instant open for `Alt+Space` / `Ctrl+K`, `140 ms` `scale(0.97)` press feedback, custom `ease-out` under `200 ms`.
