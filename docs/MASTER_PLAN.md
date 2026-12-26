# Twarga AI Labs — `Linsang` Master Plan

**Status:** Active Execution (Phase 0 Complete · Phase 1 Launching)
**Repository:** `https://github.com/Twarga/linsang`
**License:** MIT OR Apache-2.0 (see [`MODEL_LICENSES.md`](../MODEL_LICENSES.md) for upstream weights & datasets)

---

## 1. Vision & Product Model

> **"One 1 GB brain. Interchangeable `.lnsg` lenses. Download a system, not a naked model."**

**Twarga AI Labs** is building **`Linsang`** — an open-source local AI system built around **`LiquidAI/LFM3-1.7B`** (13 gated short-conv + 5 sliding-window + 6 global attention layers, fixed 128K vocabulary).

Rather than handing users a raw chatbot wrapper, `Linsang` uses the **camera body + interchangeable lenses** model:
- **The Body:** `Linsang Studio` (~15 MB Tauri v2 desktop app, `< 45 MB` UI RAM) + `linsangd` (decoupled persistent Rust daemon keeping `LFM3-1.7B-Q4_K_M.gguf` hot in RAM; window close never unloads the model, reopen `< 50 ms`).
- **The Mount (`.lnsg`):** All 8 snap-on module types defined in [`docs/LNSG-SPEC.md`](LNSG-SPEC.md):
  1. `Skill` (`.lnsg-skill`) — specialized LoRA + portable grammar + Rust verifier + visual workspace (`SiteForge`, `HumanVoice`, `DocVault`)
  2. `Knowledge` (`.lnsg-kb`) — compressed offline passage library on SSD (`~0 MB` idle RAM; e.g., `Wiki-Mini.lnsg-kb`)
  3. `Sense` (`.lnsg-sense`) — optional vision, STT, or TTS packs
  4. `Turbo` (`.lnsg-turbo`) — optional speculative drafter (`LFM3-1.7B-DFlash2`)
  5. `Judge` (`.lnsg-judge`) — optional scorer/detector (`HumanPulse`, `d1-2B`, or `< 500 KB` Probe Heads)
  6. `Language` (`.lnsg-lang`) — native language & dialect LoRA lenses
  7. `Bridge` (`.lnsg-bridge`) — explicit permissioned Luau (`mlua`) bridges (air-gapped by default)
  8. `Tone` (`.lnsg-tone`) — lightweight style/voice micro-LoRAs
- **Target Platforms:** **Windows, Linux, and macOS (64-bit)** first (from no-GPU laptops like `tlab` to GPU workstations); **Android and ARM** later.

---

## 2. Locked Architecture & Astra-Hardened Contracts

Following the Phase 0 `GPT-6.3 Astra` architecture audit ([`.lab/reviews/phase0_astra_review.md`](../.lab/reviews/phase0_astra_review.md)), Phase 1 ships a **boring-correct baseline first**:

```text
Validated Immutable ZeroPack (.lnsg)
  → Ordinary LFM3-1.7B Decoding (--reasoning off)
  → Constrained Generation (llguidance tested JSON Schema subset)
  → Transactional Rust Verification & Rollback
  → BM25-First Passage Retrieval (MicroIndex)
```

Every optimization is gated independently behind capability checks and differential benchmarks:
1. **`ZeroPack` v1.0-rc2:** 64-bit only, explicit little-endian wire codecs (`to_le_bytes` / `from_le_bytes`), `header_dir_blake3` covering canonical header + directory, checked bounds, immutable versioned store (Windows-safe atomic active-generation swap), two-phase install-time full verify + lazy per-block KB verify, explicit bounded-Zstd caps (`256 MiB`, `64:1` ratio, window log `<= 27`), and verified read-only `lora.gguf` materialization for `llama_adapter_lora_init`.
2. **`TokenJump`:** Consumes `llguidance` `Constraint` fast-forward, token-healing, and backtracking tokens directly on one authoritative token history, batch-decoding every committed forced token and requesting fresh logits at the final token. Differential tests against ordinary constrained decoding required before enabling.
3. **Transactional Hybrid Rollback & `PrefixFreeze`:** Truncating KV positions does not undo overwritten conv or sliding-window history. Checkpoints include KV + recurrent state + token history + parser/sampler/drafter state, with reset+replay fallback. `PrefixFreeze` is strictly a disposable local cache with canonical compatibility key (never distributed inside `.lnsg`).
4. **`DFlash2`:** Disabled by default until pinned backend exposes intermediate hidden states from **layers `2, 6, 10, 18, 22`**, invalidates states cleanly on adapter swaps, and proves `> 1.25×` wall-clock speedup per LoRA stack.
5. **`MicroIndex` & `DeltaLock`:** Passage-level BM25-first retrieval with analyzer/vocab fingerprints (1-bit 256-bit binary branch strictly gated on Recall@20 / MRR / p95 latency). `DeltaLock` pins a tested `llguidance` JSON Schema subset, caches compiled grammars, rejects duplicate keys, validates patch ops **sequentially** against the evolving cloned doc, and checks `base_revision`.

---

## 3. Multi-AI Orchestration, Budget & Hard-Coded TOS Firewall

| Worker / Machine | Pool & Budget | Exact Assigned Tasks | Hard Guardrail |
| --- | --- | --- | --- |
| **Gemini Neon** (Antigravity Planner) | Conserved CTO quota | Architecture, cross-family code reviews, geometric SVG Linsang mark, `unslop` visual screenshot audits, final merge gate | TOS-blocked from `ml_data`/`ml_reward`/`ml_train` |
| **Gemini Helium** (Antigravity Executor) | Fast execution quota | File scaffolding, SSH `tlab` verification, `cargo test`/`clippy`, `colab` CLI orchestration, `.lab/` board updates | TOS-blocked from `ml_data`/`ml_reward`/`ml_train` |
| **`deepseek/deepseek-v4.1-flash`** (`commandcode`) | `$1/mo` Go → `$10` credit (**`$7.50` soft cap**) | Bulk Rust crates (`MicroIndex`, `PureScrape`, `DeltaLock`, `SiteForge`, `DocVault`), tests, Tauri/Svelte UI, docs | **ONLY** whitelisted Command Code model; TOS-blocked from ML tasks |
| **`gpt-6.3-astra`** (`codex`) | `$20` Plus (**max `3` calls / rolling 5h**) | **Scalpel ONLY:** (1) `ZeroPack` + `linsangd` unsafe/FFI/mmap Rust, (2) final security/release review, (3) 75s Launch Film script/pacing | Cooldown auto-set on rate limits (no retries); TOS-blocked from ML tasks |
| **Colab `L4` (24 GB) & short `A100` bursts** | **`285.08 CU`** (`50 CU` reserve floor) | 100% of open-dataset prep, `HumanPulse`, `SFT (LoRA+) → DPO → DAPO RLVR → SDPO`, Probe Heads, and rival accuracy benchmarks | Only public HF datasets + Apache/MIT open models + deterministic Rust verifiers; auto-stop via `colab run` |
| **`tlab` Homeserver** (`i7-10610U`, 30 GB RAM, no GPU) | Unlimited (`$0`) | Rust CI mirror, live `linsangd`, real no-GPU PC benchmarks (cached `LFM3-1.7B-Q4_K_M.gguf`), rival CPU tests, 60-FPS Launch Film render (`~/explainer-studio`) | Transparent idle vs loaded reporting |

**Quality & Safety Automation:**
- **`tools/labctl.py`** enforces the TOS Firewall, model whitelist, 5-hour Codex cap, `$7.50` Command Code soft cap, `50 CU` Colab reserve floor, parallel git worktrees (`.lab/worktrees/<task>`), and mandatory cross-family critic verdicts (`builder != critic`).
- **`tools/autosync.py`** (5-min cron) scans changed files for secrets/PII/binary weights, runs `cargo test --workspace` + Python unit tests, commits & pushes **only verified green state** to `origin main`, and mirrors to `tlab:~/linsang/`.

---

## 4. Phase-by-Phase Roadmap & Hard Gates

### Phase 0 — Foundation & `labctl` Governor ✅ DONE
- Monorepo, `MIT OR Apache-2.0` licenses, `MODEL_LICENSES.md`, `SECURITY.md`, `AGENTS.md`, multi-OS CI (`.github/workflows/ci.yml` on Ubuntu, macOS, Windows), `labctl.py` + `autosync.py` (10/10 tests), Astra 6.3 read-only audit applied to `LNSG-SPEC.md` (`v1.0-rc2`) and `ARCHITECTURE.md`.
- Public repo live at `https://github.com/Twarga/linsang`.

### Phase 1 — Pure-Rust Core Primitives & Engines (ACTIVE)
- **Batch A (Parallel Zero-Conflict Worktrees):**
  - `P1-ZEROPACK` (`codex`): Full `ZeroPack` LE wire codec, `ZeroPackWriter`, `Arc<Mmap>` reader enforcing all 9 mount invariants, `ImmutablePackStore` + verified `lora.gguf` extraction, `linsang-pack` CLI (`pack`/`inspect`/`verify`).
  - `P1-MICROINDEX` (`commandcode`): Passage chunker, pure-Rust BM25 inverted index, compact LE binary codec, gated 256-bit 1-bit binary signature + RRF, `<= 450`-token evidence builder, Recall@20 / MRR / p95 benchmark on 10K passages.
  - `P1-PURESCRAPE` (`commandcode`): Streaming 256 KB reusable-arena HTML-to-evidence cleaner stripping scripts/styles/nav/cookie boilerplate, emitting `<= 3` cited Evidence Cards (`<= 450` tokens).
- **Batch B (Next):**
  - `P1-DELTALOCK-SITEFORGE` (`commandcode`): `DeltaLock` dynamic patch engine (sequential validation, revision check, schema cache, duplicate-key rejection) + `SiteForge` 18 `unslop`-crafted responsive blocks + `SiteVerifier` + HTML/CSS export.
  - `P1-DOCVAULT-EVALS` (`commandcode`): `DocVault` strict schema/table verifier + locked Eval Gauntlets (`SiteForge` 50, `HumanVoice` 327 unseen authors, `DocVault` 200) + `Wiki-Mini.lnsg-kb` builder.
- **Hard Gate:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, cross-family review PASS, and visual screenshot audit on `SiteForge` blocks.

### Phase 2 — Colab `L4` Open-Source Training Factory
- `P2-BASELINES`: Raw `LFM3-1.7B` scores across all 3 locked gauntlets (exact CU burn logged).
- `P2-HUMANPULSE`: Train ModernBERT human-vs-AI detector on `poseljacob/tweet-human-vs-ai-v5` (strictly held-out 327 unseen-author eval).
- `P2-DATA-IR`: Convert public HF landing-page datasets (`KalnRangelov/landing-page-training-data`, `HuggingFaceM4/WebSight`) into `SiteVerifier`-passing `SiteForge` IR + `DeltaLock` edit traces using Apache/MIT open-weight models on Colab `L4`.
- `P2-LORAS-PROBES`: Layer-selective ablation + iterative **`SFT (LoRA+) → DPO → DAPO RLVR → SDPO`** loops for `SiteForge`, `HumanVoice`, `DocVault` (using `LiquidAI/structured-extraction` + `shubh303/Invoice-to-Json` + `HumanPulse` + deterministic Rust verifiers + open `d1-2B`) + `< 500 KB` `LFM3` Probe Heads (`Route`, `Truth`, `Embed`).
- **Hard Gate:** `>= 90%` on `SiteForge` & `DocVault`, `HumanVoice` beats raw AI baselines blind on unseen authors, GGUF LoRAs exported cleanly.

### Phase 3 — `linsangd` Runtime & Real `tlab` Proof
- `P3-LINSANGD` (`codex`): Decoupled daemon (`llama-cpp-2` + `llguidance` + LoRA hot-swap + `AutoGear` + `mlua` Luau sandbox + transactional hybrid rollback + gated `TokenJump`, `PrefixFreeze`, and `DFlash2`).
- `P3-TLAB-PROOF` (`tlab`): Measure all 3 `.lnsg` cartridges live on `tlab`'s no-GPU i7-10610U (`tok/s`, TTFT ms, switch ms, `TokenJump` %, peak RSS MB, 4-bit drift vs Colab).
- **Hard Gate:** `100.0%` valid schemas, `< 1.5 GB` RSS, `< 2%` 4-bit drift vs Colab.

### Phase 4 — `Linsang Studio` Desktop App (Windows, Linux, macOS)
- `P4-STUDIO-UI`: Thin Tauri v2 + Svelte 5 studio (`Warm Obsidian #111110` / `Archival Paper #FAF8F4` / `Raw Ember #D9643A`), 3-stripe leaping Linsang SVG mark, `Alt+Space` 0 ms summon, Visual Lenses (`SiteForge`, `HumanVoice`, `DocVault`, `Wiki-Mini`), Cartridge Mount shelf, live `tabular-nums` telemetry footer.
- **Hard Gate:** `< 15 MB` binary, `< 45 MB` UI RAM, passes `unslop` + `emil-design-eng` screenshot redline audit.

### Phase 5 — Giant-Killer Benchmarks, Open-Source Release & 75s Launch Film
- `P5-BENCHMARKS`: Reproducible head-to-head table comparing **`Linsang 1.7B` System** vs Raw `LFM3-1.7B`, naked `12B`, `Qwen4-35B-A3B`, and `Inkling 2 Mini` (Colab `A100` accuracy burst + `tlab` real no-GPU PC speed & RAM).
- `P5-RELEASE-AUDIT` (`codex`): Final memory-safety, security, and release review. Publish Hugging Face weights/datasets, `.lnsg` SDK, standalone Rust crates, and honest `TECHNICAL_REPORT.md`.
- `P5-LAUNCH-FILM`: Script/pacing by `GPT-6.3 Astra`, geometric SVGs & frame QA by `Gemini Neon`, rendered at 60 FPS inside `tlab:~/explainer-studio` — plus official launch website built with `SiteForge.lnsg` itself.
