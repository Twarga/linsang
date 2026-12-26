# Linsang — by Twarga AI Labs

**One 1 GB brain. Interchangeable `.lnsg` lenses. Owned by you.**

Linsang is a high-performance, open-source local AI system engineered around **`LiquidAI/LFM3-1.7B`** (Windows, Linux, and macOS first; Android and ARM planned). Instead of shipping a naked chatbot wrapper, Linsang pairs a persistent Rust daemon (`linsangd`) and thin Tauri v2 studio (`Linsang Studio`) with zero-copy snap-on `.lnsg` cartridges.

## Architecture Highlights

- **`ZeroPack (.lnsg)`** — 128-byte header + 64-byte SIMD-aligned single-file container supporting 8 module types (`Skill`, `Knowledge`, `Sense`, `Turbo`, `Judge`, `Language`, `Bridge`, `Tone`).
- **`TokenJump`** — Pre-compiled `LFM3`-128K grammar bitmasks that skip forced structured tokens instead of invoking the full 1.7B forward pass.
- **`PrefixFreeze`** — Content-addressed snapshots of `LFM3`'s hybrid state (13 short-conv + 5 sliding + 6 global layers) for near-instant cartridge switching.
- **`DeltaLock`** — Dynamic live-ID grammar synthesis + transactional Rust patch engine for sub-second surgical edits.
- **`MicroIndex`** — Pure-Rust BM25 + 1-bit binary signature retrieval (`< 2 MB` RAM, zero ONNX runtime bloat).
- **`PureScrape`** — Streaming 256 KB arena HTML-to-evidence cleaner for optional `WebBridge`.
- **Probe Heads (`< 500 KB`)** — Built-in `Route`, `Truth`, and `Embed` linear heads reading `LFM3`'s hidden states directly.

## v1.0 Launch Kit

- **Skill Lenses:** `SiteForge` (offline landing pages), `HumanVoice` (anti-slop human writing), `DocVault` (private invoice/document extraction).
- **Knowledge Pack:** `Wiki-Mini.lnsg-kb` (compressed offline encyclopedia on SSD, `~0 MB` idle RAM).
- **Judge & Bridge:** `HumanPulse` (anti-slop detector) + `WebBridge` (`PureScrape`).

## Repository Layout

```text
linsang/
├── Cargo.toml                  # Rust workspace root
├── crates/
│   └── linsang-zeropack/       # ZeroPack (.lnsg) binary header & mount types
├── docs/
│   ├── LNSG-SPEC.md            # Open binary format specification v1.0
│   └── ARCHITECTURE.md         # Core systems & ML architecture
├── tools/
│   ├── labctl.py               # Budget, TOS-firewall & task-board governor
│   └── test_labctl.py          # Policy & parser unit tests
└── .lab/                       # BOARD.json, BUDGET.json, RUNLOG.jsonl, HANDOFF.md
```

## Quick Verification

```bash
cargo test --workspace
python3 -m unittest discover -s tools -p 'test_*.py' -v
./tools/labctl.py status
```

## License

Dual-licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE). See [MODEL_LICENSES.md](MODEL_LICENSES.md) for upstream model and dataset terms.
