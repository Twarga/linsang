Implemented `linsang-zeropack` entirely within `crates/linsang-zeropack/`.

| File | Changes |
|---|---|
| `src/lib.rs` | Header validation, errors, public exports |
| `src/wire.rs` | LE section codec, module requirements, compression limits |
| `src/pack.rs` | Aligned writer, `Arc<Mmap>` reader, BLAKE3 verification, bounded Zstd decoding |
| `src/store.rs` | Atomic generation installation, active pointer, read-only LoRA extraction |
| `src/bin/linsang-pack.rs` | `pack`, `inspect`, and `verify` CLI |
| `tests/pack.rs` | Round-trip, corruption, compression, CLI, and upgrade tests |

**Verification passed**

- `cargo test -p linsang-zeropack --offline` — **13 passed, 0 failed** (4 unit, 9 integration).
- `cargo clippy -p linsang-zeropack --all-targets --offline -- -D warnings` — **0 warnings, 0 errors**.

No dependencies, workspace manifests, lockfiles, or other crates were modified.

Windows-specific generation swapping was implemented but tested only on Linux. Cross-family review remains pending before merge.
