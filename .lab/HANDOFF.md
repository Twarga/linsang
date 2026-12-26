# Twarga AI Labs — Linsang Handoff

## Current Phase
**Phase 0 — Complete & Astra-Hardened (Ready for Phase 1)**

## Key Decisions Locked (Post-Astra 6.3 Audit)
- **Lab:** Twarga AI Labs · **System:** `Linsang` (MIT OR Apache-2.0)
- **Base Brain:** `LiquidAI/LFM3-1.7B` (Q4_K_M cached on `tlab:~/llm/models/LFM3-1.7B-Q4_K_M.gguf`)
- **Platform:** Windows / Linux / macOS first, **explicitly 64-bit only in Phase 1** (Android & ARM later; no Raspberry Pi)
- **5 Hardened Contracts Locked (`.lab/reviews/phase0_astra_review.md`):**
  1. `ZeroPack` v1.0-rc2: explicit LE wire codec, `header_dir_blake3` covering header+dir, checked bounds, immutable versioned store, two-phase install vs lazy KB block verify, no distributed opaque backend blobs.
  2. `TokenJump`: `llguidance` fast-forward/healing tokens decoded on one authoritative token history; benchmarked differentially before enabling.
  3. Transactional hybrid rollback: full state checkpoint (13 conv + 5 sliding + 6 global) or reset+replay fallback; `PrefixFreeze` is strictly a disposable local cache with canonical compatibility key.
  4. `DFlash2`: disabled by default until backend exposes layers `2, 6, 10, 18, 22` and proves `> 1.25x` net speedup per LoRA stack.
  5. `MicroIndex` (BM25-first passage retrieval; 1-bit branch Recall@20/MRR-gated) & `DeltaLock` (pinned `llguidance` schema subset, sequential patch validation, revision check, duplicate-key rejection).
- **TOS Firewall:** `ml_data`, `ml_reward`, `ml_train` strictly restricted to `colab` and `tlab`.
- **Command Code Whitelist:** `deepseek/deepseek-v4.1-flash` ONLY (`$7.50` soft cap out of `$10.00`).
- **Codex (`gpt-6.3-astra`):** Scalpel only (`max 3 calls / 5h`; currently `1/3` used in window).

## Next Phase
**Phase 1 — Pure-Rust Core Primitives & Engines**
Start with `P1-ZEROPACK` (full writer, immutable versioned mmap store, BLAKE3 verifier, CLI packer), followed by BM25-first `MicroIndex`, `PureScrape`, `DeltaLock` + `SiteForge` (18 `unslop` blocks + Verifier), `DocVault` verifier, and locked Eval Gauntlets.
