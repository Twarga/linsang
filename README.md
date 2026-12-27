# Linsang — by Twarga AI Labs

**One 1 GB brain. Interchangeable `.lnsg` lenses. Owned by you.**

Linsang is an open-source local AI system built around **`LiquidAI/LFM3-1.7B`** (`1,048.7 MiB` `Q4_K_M`) for **Windows, Linux, and macOS** (Android and ARM planned). Instead of shipping a naked chatbot wrapper, Linsang pairs a persistent pure-Rust daemon (`linsangd`) and a `3.4 MB` Tauri v2 + Svelte 5 studio (`Linsang Studio`) with zero-copy, BLAKE3-verified `.lnsg` cartridges — a **camera body + interchangeable lenses** architecture that runs offline on a regular laptop CPU in **`1,433 MiB` peak RAM**.

---

## Verified Benchmark Highlights

Full methodology, latency breakdowns, and honest limitations are documented in [docs/TECHNICAL_REPORT.md](docs/TECHNICAL_REPORT.md) and [benchmarks/phase5/rivals_summary.json](benchmarks/phase5/rivals_summary.json).

| System | Params | Hardware / Quant | DocVault 200 | SiteForge 50 (`gen` / `patch`) | HumanVoice 71 `clean_pass` |
|---|---:|---|---:|---:|---:|
| Raw `LiquidAI/LFM3-1.7B` | `1.70B` | T4 (`fp16`) | `113/200 (56.5%)` | `2/50 (4.0%)` (`0/30` / `2/20`) | `2.8%` |
| `Qwen/Qwen3-14B` (zero-shot) | `14.77B` | T4 (`4-bit NF4`) | `120/200 (60.0%)` | `6/50 (12.0%)` (`0/30` / `6/20`) | `77.5%` |
| `google/gemma-4-12B-it` (zero-shot) | `11.96B` | T4 (`4-bit NF4`) | `153/200 (76.5%)` | `8/50 (16.0%)` (`0/30` / `8/20`) | **`100.0%`** |
| **`Linsang 1.7B`** (LoRA + verifier) | **`1.70B`** | T4 (`fp16`) | **`196/200 (98.0%)`** | **`47/50 (94.0%)`** (`29/30` / `18/20`) | `98.6%` (`100%` blind win*) |
| **`Linsang 1.7B` (`tlab` CPU)** | **`1.70B`** | `i7-10610U` (`Q4_K_M`, `1,433 MiB`) | `14/15 (93.3%)` subset | `6/6 (100.0%)` gen subset | `3/3` smoke clean |

*\*`HumanPulse v2` blind win rate vs. raw `LFM3-1.7B`: `100.0%` strict unseen-53 authors (`98.59%` all-71). Zero-shot giant rivals were evaluated without few-shot arithmetic examples or grammar constraints; `SiteForge generate` did not supply full per-block Rust struct definitions to zero-shot rivals (whereas `patch` supplied the full op schema).*

### Laptop CPU Speed (`tlab`, Intel `i7-10610U`, `Q4_K_M`)

| Model | Disk | Peak RSS | Prompt tok/s | Gen tok/s |
|---|---:|---:|---:|---:|
| **`LFM3-1.7B` (Linsang)** | **`1,048.7 MiB`** | **`1,185.6 MiB`** | `38.5` | **`18.35`** |
| `Qwen3.5-2B` | `1,221.5 MiB` | `1,416.1 MiB` | `42.0` | `14.40` |
| `MiniCPM5-2B` | `1,489.0 MiB` | `1,723.0 MiB` | `35.6` | `13.85` |
| `gemma-4-E2B-it` | `2,962.8 MiB` | `3,123.1 MiB` | **`89.2`** | `11.80` |

---

## Live `tlab` Daemon Proof (`linsangd`)

Measured on CPU-only `tlab` with 5 verified `.lnsg` cartridges mounted:

- **Memory:** **`1,433 MiB` peak RSS** (`1,345 MiB` idle HTTP) via `use_extra_bufts=false`, `BATCH=128`, and single-active LoRA swapping.
- **Instant Routing (`route_probe.lprb`, `20.6 KB`):** **`10/10 (100.0%)`** on unseen prompts, mean `754.5 ms`, min confidence `0.9763`.
- **`PrefixFreeze` TTFT Speedup:** **`3.21×`** on SiteForge (`6,287 -> 1,956 ms`), **`2.53×`** on DocVault (`9,962 -> 3,934 ms`).
- **`TokenJump` Grammar Skipping:** `21.2–31.1%` forced tokens skipped on DocVault (`1.0486×` speedup), `5.4–6.5%` on SiteForge.
- **`MicroIndex` Offline KB:** `p95 = 4.64 ms`, `<= 225` tokens returned (strict `<= 450` budget).
- **Luau Pack Sandbox:** `3/3` safety tests passed (transform OK, infinite loop aborted, memory bomb aborted).

---

## v1.0 Launch Cartridges (`.lnsg`)

| Cartridge | Type | Size | Role |
|---|---|---:|---|
| **`siteforge.lnsg`** | `Skill` (LoRA) | `30.7 MiB` | Offline typed `SiteDocument` generator + `DeltaLock` patch/undo editor |
| **`docvault.lnsg`** | `Skill` (LoRA) | `30.7 MiB` | Fixed-point invoice, receipt, and contract extraction with Rust math verifier |
| **`humanvoice.lnsg`** | `Skill` (LoRA) | `30.7 MiB` | Anti-slop short-form writer (`0.0` hashtags, emojis, and em-dashes) |
| **`route-probe.lnsg`** | `Judge` (Probe) | `20.6 KB` | Mean-pooled hidden-state router across 5 lenses |
| **`linsang-docs.lnsg`** | `Knowledge` | `90.2 KB` | Local `MicroIndex` documentation pack (`0` extra LLM weights) |

See [docs/HF_MODEL_CARD.md](docs/HF_MODEL_CARD.md) for active `file_blake3` IDs, `sha256` checksums, and dataset provenance.

---

## Core Systems & Apps

- **`Linsang Studio`** (`apps/studio/`): Tauri v2 + Svelte 5 desktop UI (`3.4 MB` stripped binary, `41.5 KB` gzip JS) with `Alt+Space` / `Ctrl+K` `0 ms` command palette, 4 dedicated lens workspaces (`SiteForge`, `DocVault`, `HumanVoice`, `Knowledge`), pack manager, and live telemetry bar.
- **`ZeroPack`** (`crates/linsang-zeropack`): 128-byte header, 64-byte SIMD-aligned container spec ([docs/LNSG-SPEC.md](docs/LNSG-SPEC.md)).
- **`DeltaLock`** (`crates/linsang-deltalock`): Strict JSON duplicate-key guard, live-ID grammar builder, transactional patch/undo engine.
- **`MicroIndex`** (`crates/linsang-microindex`): Pure-Rust BM25 + 1-bit binary signature index.
- **`PureScrape`** (`crates/linsang-purescrape`): Streaming 256 KB arena HTML-to-evidence cleaner for `WebBridge`.

---

## Repository Layout

```text
linsang/
├── apps/
│   └── studio/                 # Linsang Studio (Tauri v2 + Svelte 5, 3.4 MB binary)
├── crates/
│   ├── linsang-daemon/         # Persistent inference engine (linsangd, C shim, HTTP API, Luau sandbox)
│   ├── linsang-deltalock/      # Strict JSON validator & transactional patch engine
│   ├── linsang-docvault/       # Invoice/receipt/contract schema & arithmetic verifier
│   ├── linsang-kb-pack/        # Offline MicroIndex KB pack builder
│   ├── linsang-microindex/     # Pure-Rust BM25 + 1-bit binary retrieval
│   ├── linsang-purescrape/     # Streaming 256 KB arena HTML cleaner
│   ├── linsang-siteforge/      # Typed landing-page IR, compiler & verifier
│   └── linsang-zeropack/       # ZeroPack (.lnsg) container format
├── benchmarks/                 # Locked Phase 2, 3, and 5 JSON reports
├── docs/
│   ├── TECHNICAL_REPORT.md     # Full benchmark tables, methodology & limitations
│   ├── HF_MODEL_CARD.md        # Pack card, checksums, provenance & licenses
│   ├── LNSG-SPEC.md            # Open binary format specification v1.0
│   ├── ARCHITECTURE.md         # Systems & ML architecture
│   └── MASTER_PLAN.md          # Engineering roadmap
├── evals/                      # Locked SiteForge 50 & DocVault 200 gauntlets
├── ml/                         # Training, probe, and open-weight eval scripts
└── tools/                      # labctl.py governor, autosync.py, gauntlet generator
```

---

## Quickstart & Verification

```bash
# Run all pure-Rust workspace tests & clippy (offline)
cargo test --workspace --offline
cargo clippy --workspace --all-targets --offline -- -D warnings

# Run Linsang Studio Rust tests & lints
(cd apps/studio/src-tauri && cargo test --offline && cargo clippy --all-targets --offline -- -D warnings)

# Verify Python lab tooling & locked eval gauntlet checksums
python3 -m unittest discover -s tools -p 'test_*.py' -v
./tools/generate_eval_gauntlets.py --verify
```

---

## Documentation & Licenses

- [Technical Report](docs/TECHNICAL_REPORT.md) · [Model & Pack Card](docs/HF_MODEL_CARD.md) · [`.lnsg` Format Spec](docs/LNSG-SPEC.md) · [Architecture](docs/ARCHITECTURE.md)
- Twarga AI Labs source code, tooling, `.lnsg` specifications, and Twarga-trained LoRA adapters are dual-licensed under **[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)**.
- Base model `LiquidAI/LFM3-1.7B` is governed by the **LFM Open License v1.0**; upstream datasets remain under their respective licenses. See [MODEL_LICENSES.md](MODEL_LICENSES.md).
- **Zero closed-LLM synthetic data:** No Google Gemini, OpenAI, or Anthropic outputs were used to train, filter, label, rank, or score any dataset, adapter, probe, or RL reward in Linsang.
