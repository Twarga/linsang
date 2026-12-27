You are GPT-6.3 Astra performing Twarga AI Labs' final v1.0 release audit (Scalpel #3) for `Linsang` — an open-source local AI system built around `LiquidAI/LFM3-1.7B` (Rust workspace + C llama.cpp shim + Tauri v2/Svelte 5 desktop studio + `.lnsg` pack format).

This is a strictly **READ-ONLY** audit. Do NOT edit, create, or delete any files.

Audit these three areas ruthlessly for REAL bugs, vulnerabilities, UB, and release-blocking inaccuracies:

1. **C FFI & Unsafe Rust (UB / Memory Safety / Bounds)**
   - `crates/linsang-daemon/csrc/linsang_llama_shim.c`
   - `crates/linsang-daemon/src/backend/ffi.rs`
   - `crates/linsang-daemon/src/engine.rs`
   - `crates/linsang-zeropack/src/` (`mmap`, alignment, truncated/corrupt files, integer overflow, concurrent replace)

2. **Daemon HTTP, Luau Sandbox, Verifiers & Tauri Studio Security**
   - `crates/linsang-daemon/src/server.rs` (loopback bind, `Host`/`Origin`/`Sec-Fetch-Site` DNS-rebinding/CSRF guards, body/header limits, path traversal on pack install/load)
   - `crates/linsang-daemon/src/sandbox.rs` (Luau global escapes, instruction/memory caps, panic safety)
   - `apps/studio/src-tauri/src/lib.rs`, `apps/studio/src-tauri/tauri.conf.json`, `apps/studio/src-tauri/capabilities/` (loopback enforcement, raw `TcpStream` HTTP request smuggling / CRLF injection in `method`/`path`, response size limits, Tauri IPC capabilities)
   - `crates/linsang-siteforge/src/` (HTML/CSS/JS injection & XSS escaping in compiled output)
   - `crates/linsang-docvault/src/` (CSV formula injection & strict JSON guards)
   - `crates/linsang-deltalock/src/` & `crates/linsang-purescrape/src/` (DoS / nesting / bounds / panics)

3. **Open-Source Release, Licensing & Benchmark Honesty**
   - `README.md`, `MODEL_LICENSES.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `docs/TECHNICAL_REPORT.md`, `docs/HF_MODEL_CARD.md`, `benchmarks/phase5/rivals_summary.json`
   - Verify license split (`MIT OR Apache-2.0` code/adapters vs `LFM Open License v1.0` base model — also check if `HF_MODEL_CARD.md` frontmatter `license: apache-2.0` or `MODEL_LICENSES.md` has any inaccurate claim about dataset conversion / provenance).
   - Spot-check claimed metrics against the JSON files in `benchmarks/phase2/`, `benchmarks/phase3/`, and `benchmarks/phase5/`.
   - Confirm zero private local home paths, secrets, or closed-LLM synthetic data claims.

Required output format:
- Ranked findings list ordered from highest to lowest severity (`CRITICAL`, `HIGH`, `MEDIUM`, `LOW`).
- Each finding MUST include: severity, exact `file:line`, concrete failure/exploit scenario, and minimal concrete fix.
- Explicit final counts line: `COUNTS: CRITICAL=<n>, HIGH=<n>, MEDIUM=<n>, LOW=<n>`
- Explicit release-gate line: `VERDICT: PASS` (ONLY if `CRITICAL=0` and `HIGH=0`) or `VERDICT: FIX_REQUIRED`.
- Keep the report crisp, factual, and free of speculation or filler.
