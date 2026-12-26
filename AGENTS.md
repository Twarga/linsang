# AGENTS.md — Universal Rules for Linsang (Twarga AI Labs)

Read by Antigravity (Gemini Neon/Helium), Codex (`gpt-6.3-astra`), and Command Code (`deepseek/deepseek-v4.1-flash`).

## Architecture & Engineering Invariants

1. **Specs are authoritative:** Follow `docs/LNSG-SPEC.md` (`v1.0-rc2`) and `docs/ARCHITECTURE.md` strictly.
2. **Explicit 64-bit little-endian wire formats:** All binary codecs MUST encode/decode explicitly with `to_le_bytes` / `from_le_bytes`. NEVER cast unvalidated `#[repr(C)]` pointers over raw bytes or `mmap` buffers.
3. **Zero-bloat dependencies:** Stick to `std` and crates already pinned in `[workspace.dependencies]` of root `Cargo.toml`. Do NOT add new external crates without explicit CTO approval (workers run `--offline`).
4. **Immutable safety:** Use checked arithmetic on every length/offset calculation. Validate bounds, alignments (`64` bytes for `.lnsg` sections), overlaps, and caps (Zstd `256 MiB` max section, `64:1` ratio cap, window log `<= 27`).
5. **Quality gates (must pass before finishing):**
   - `cargo test --workspace --offline` (or `-p <crate> --offline`)
   - `cargo clippy --workspace --all-targets --offline -- -D warnings` (or `-p <crate>`)
   - `python3 -m unittest discover -s tools -p 'test_*.py' -v` when touching `tools/`
6. **Public repository privacy:** NEVER commit tokens, keys, `.env`, local absolute home paths, private IPs, personal emails, or binary weights (`*.gguf`, `*.lnsg`, `*.bin`).

## Governance & TOS Firewall

- **Non-bypassable TOS Firewall (`tools/labctl.py`):** Tasks categorized `ml_data`, `ml_reward`, or `ml_train` are strictly restricted to `colab` and `tlab` using public open-license datasets, deterministic Rust verifiers, and open-weight models. ZERO Gemini, OpenAI, or Claude outputs may ever enter training data or RL rewards.
- **Command Code whitelist:** ONLY `deepseek/deepseek-v4.1-flash` is allowed (`$7.50` soft cap).
- **Codex (`gpt-6.3-astra`):** Scalpel only (`max 3 calls / 5h`), no auto-retries on rate limits.
- **Cross-family critic rule:** A builder may NEVER grade its own work. Work happens in isolated git worktrees (`.lab/worktrees/<task_id>`) and is audited by a different model family before merging to `main`.
