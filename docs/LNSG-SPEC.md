# ZeroPack (`.lnsg`) Binary Format Specification v1.0-rc2

**Status:** Phase 0 Hardened (Incorporating GPT-6.3 Astra Audit Contracts)
**Maintainer:** Twarga AI Labs
**License:** MIT OR Apache-2.0
**Target Architecture:** Explicitly **64-bit only** in Phase 1 (`size_of::<usize>() == 8`)

`ZeroPack` (`.lnsg`) is a single-file, little-endian, 64-byte-aligned binary container for portable Linsang camera-lens modules. All wire fields are decoded explicitly in little-endian order; backend-specific native state blobs and compiled grammar tables are **never** distributed inside `.lnsg` packs.

---

## 1. File Layout

```text
Offset 0x0000:  ZeroPackHeader   (128 bytes, offset 0)
Offset 0x0080:  SectionEntry[N]  (N × 64 bytes, 0 <= N <= 1024)
Offset pad64 :  Payload Region   (each section starts on a 64-byte boundary >= dir_end)
```

Total file length `total_size` MUST satisfy:
- `128 <= actual_file_len == total_size <= isize::MAX as u64`
- `total_size % 64 == 0` (trailing padding bytes MUST be `0x00`).

---

## 2. Fixed Header (128 bytes, offset `0`)

| Offset | Size | Field | Type | Description |
| --- | --- | --- | --- | --- |
| `0` | `8` | `magic` | `[u8; 8]` | Literal `b"LNSG\0\0\0\x01"` |
| `8` | `2` | `version` | `u16` | Little-endian wire format version (`1`) |
| `10` | `1` | `kind` | `u8` | `ModuleKind` discriminant (`1..=8`) |
| `11` | `1` | `flags` | `u8` | Reserved bitflags (MUST be `0` in v1.0) |
| `12` | `4` | `section_count` | `u32` | Little-endian count of `SectionEntry` records (`<= 1024`) |
| `16` | `8` | `total_size` | `u64` | Little-endian total file length in bytes |
| `24` | `32` | `header_dir_blake3` | `[u8; 32]` | BLAKE3 over canonical header (`[0..24] \|\| [56..128]`) concatenated with full section directory `[128 .. 128 + section_count * 64]` |
| `56` | `32` | `base_model_blake3` | `[u8; 32]` | Target base model GGUF digest (`[0; 32]` if model-agnostic) |
| `88` | `40` | `reserved` | `[u8; 40]` | MUST be all `0x00` bytes |

**Why `header_dir_blake3` replaced `payload_blake3`:** Covering the canonical header fields (excluding only the 32-byte digest slot itself) plus the entire section directory guarantees header corruption (`kind`, `section_count`, `base_model_blake3`, `total_size`, `flags`, `reserved`) is caught immediately at mount time without scanning multi-gigabyte payload sections. Note: embedded BLAKE3 digests detect accidental corruption only; publisher authenticity requires external signatures (planned for registry CI / v1.1).

---

## 3. Section Directory Entry (64 bytes each)

| Offset | Size | Field | Type | Description |
| --- | --- | --- | --- | --- |
| `0` | `4` | `section_type` | `u32` | Little-endian well-known section ID (see §4) |
| `4` | `4` | `compression` | `u32` | `0 = Raw (mmap-direct)`, `1 = Zstd (bounded decode)` |
| `8` | `8` | `offset` | `u64` | Little-endian byte offset from file start (`offset >= dir_end`, `offset % 64 == 0`) |
| `16` | `8` | `stored_size` | `u64` | Stored byte length in file |
| `24` | `8` | `logical_size` | `u64` | Uncompressed byte length (`== stored_size` when `compression == 0`) |
| `32` | `32` | `section_blake3` | `[u8; 32]` | BLAKE3 digest of the stored section bytes |

---

## 4. Well-Known Section Types (Portable Only)

Opaque backend-specific blobs (`PREFIX_FREEZE` KV snapshots and pre-compiled `llguidance` bitmasks) are **excluded** from the portable `.lnsg` format and stored strictly in a disposable local machine cache.

| ID | Name | Compression | Purpose |
| --- | --- | --- | --- |
| `0x0001` | `MANIFEST_JSON` | Raw | UTF-8 metadata (id, semver, permissions, target runtime, license, KB analyzer/vocab fingerprints) |
| `0x0002` | `LORA_GGUF` | Raw | Standard `llama.cpp` LoRA GGUF adapter (`A`, `B` matrices, 12–45 MB) |
| `0x0003` | `PROMPT_SYSTEM` | Raw | Portable UTF-8 system prompt bytes (tokenized locally; hashed for disposable `PrefixFreeze` cache) |
| `0x0004` | `GRAMMAR_SCHEMA` | Raw | Portable tested JSON Schema subset or Lark grammar text (compiled locally into disposable cache) |
| `0x0005` | `PROBE_HEAD` | Raw | Optional `< 500 KB` FP16/INT8 linear head (`Route`, `Truth`, or `Embed`) |
| `0x0006` | `ASSETS_TAR` | Raw or Zstd | Visual lens UI templates (HTML/CSS/SVG) |
| `0x0007` | `LUAU_SCRIPT` | Raw | Sandboxed Luau script (`mlua`) for bridges/transforms |
| `0x0008` | `MICROINDEX_DB` | Raw | Portable passage-level BM25 index (+ optional gated 1-bit binary signatures) |
| `0x0009` | `KB_ZSTD_BLOCKS` | Zstd | Independently addressable, framed compressed passage blocks verified on read |
| `0x000A` | `EVAL_SUITE` | Zstd | Locked `evals.jsonl` self-test suite for `linsang eval` |
| `0x000B` | `EXTRA_WEIGHTS` | Raw | Secondary model weights (e.g., `DFlash2` drafter, `HumanPulse`, `d1-2B`, OCR/TTS) |

---

## 5. The 8 Camera-Mount Module Kinds

| Value | `ModuleKind` | File Suffix | Required Sections | Optional Sections | Base-Model Locked? |
| --- | --- | --- | --- | --- | --- |
| `1` | `Skill` | `.lnsg-skill` | `MANIFEST_JSON`, `LORA_GGUF`, `GRAMMAR_SCHEMA` | `PROMPT_SYSTEM`, `ASSETS_TAR`, `LUAU_SCRIPT`, `EVAL_SUITE` | Yes |
| `2` | `Knowledge` | `.lnsg-kb` | `MANIFEST_JSON`, `MICROINDEX_DB`, `KB_ZSTD_BLOCKS` | `EVAL_SUITE` | No (`0`) — must carry own vocab/analyzer/projection fingerprint |
| `3` | `Sense` | `.lnsg-sense` | `MANIFEST_JSON`, `EXTRA_WEIGHTS` | `LUAU_SCRIPT` | No (`0`) |
| `4` | `Turbo` | `.lnsg-turbo` | `MANIFEST_JSON`, `EXTRA_WEIGHTS` | `EVAL_SUITE` | Yes |
| `5` | `Judge` | `.lnsg-judge` | `MANIFEST_JSON` + (`EXTRA_WEIGHTS` or `PROBE_HEAD`) | `EVAL_SUITE` | Yes for `PROBE_HEAD` |
| `6` | `Language` | `.lnsg-lang` | `MANIFEST_JSON`, `LORA_GGUF` | `PROMPT_SYSTEM`, `EVAL_SUITE` | Yes |
| `7` | `Bridge` | `.lnsg-bridge` | `MANIFEST_JSON`, `LUAU_SCRIPT` | `EVAL_SUITE` | No (`0`) |
| `8` | `Tone` | `.lnsg-tone` | `MANIFEST_JSON`, `LORA_GGUF` | `PROMPT_SYSTEM`, `EVAL_SUITE` | Yes |

---

## 6. Explicit Raw-Mapped vs. Bounded-Zstd Access Paths

- **Raw (`compression == 0`):** Exposed directly as borrowed slices tied to an owning immutable mapping handle (`Arc<Mmap>`). Zero heap decompression; `logical_size == stored_size`.
- **Zstd (`compression == 1`):** Explicitly decoded into bounded heap buffers (NOT claimed as zero-heap). Enforced hard limits:
  - `ZEROPACK_MAX_SECTIONS = 1024`
  - Max single decompressed section size: `256 MiB` (except framed `KB_ZSTD_BLOCKS`, decoded block-by-block)
  - Max compression ratio cap: `64:1` (guards against zip-bomb payloads)
  - Max Zstd window log: `27` (`128 MiB`)

---

## 7. Two-Phase Verification & Immutable Versioned Store

1. **Install Time (Untrusted → Protected Store):**
   - Full sequential verification of `header_dir_blake3` AND every `section_blake3` (plus full file checksum for explicit `linsang verify`).
   - Written atomically into a **versioned, immutable content-addressed path** (e.g., `<store>/packs/<id>/<header_dir_blake3>/pack.lnsg`).
   - **Windows & concurrent-reader safety:** Upgrades write a brand-new immutable file and atomically swap the active-generation pointer; old files are retired only after the final `Arc<Mmap>` reader drops. Never replace or truncate a mapped file in place.
   - **Embedded `LORA_GGUF` loading contract:** Because upstream `llama_adapter_lora_init` accepts a filesystem path, install time materializes a verified, read-only LoRA file inside the same immutable generation directory (unless a future pinned backend supports bounded subfile/memory loading).
2. **Mount Time (Protected Store Fast Path):**
   - Verify `magic`, `version`, `kind`, `flags == 0`, `reserved == 0`, size/alignment invariants, directory bounds, and `header_dir_blake3` (~microseconds, avoids faulting a 3 GB `.lnsg-kb` into OS page cache).
   - For `KB_ZSTD_BLOCKS`, verify each independently addressable block checksum lazily on first read.

---

## 8. Mandatory Mount Invariants Checklist

Before exposing ANY section slice or spawning native FFI consumers:

1. `size_of::<usize>() == 8` (64-bit host enforced at compile time).
2. Explicit little-endian decoding (`from_le_bytes` / `to_le_bytes`) — NO `#[repr(C)]` pointer casts of unvalidated bytes.
3. `128 <= actual_file_len == total_size <= isize::MAX as u64` and `total_size % 64 == 0`.
4. `flags == 0`, `reserved == [0; 40]`, `section_count <= 1024`.
5. Checked arithmetic for `dir_end = 128 + section_count * 64` and `end = offset + stored_size`; `dir_end <= total_size`.
6. Every section satisfies `offset >= dir_end`, `offset % 64 == 0`, `end <= total_size`.
7. No overlapping sections, no duplicate singleton sections, valid `compression` value (`0` or `1`), valid `ModuleKind` required-section combination, and `logical_size == stored_size` for raw sections.
8. Whole-file `mmap` starts at offset `0` (satisfies Unix page alignment and Windows allocation granularity).
9. Mapping lifetime is owned by a refcounted handle (`Arc`) outliving every borrowed slice and FFI consumer.

---

## 9. Disposable Local Cache Key (`PrefixFreeze` & Compiled Grammars)

Native KV/conv state snapshots and compiled grammar artifacts live **strictly in a disposable local cache** and are NEVER accepted from downloaded packs. The cache key uses canonical length-delimited encoding:

```text
cache_key = BLAKE3(
    len_prefix(llama_cpp_commit),
    len_prefix(state_abi_version),
    len_prefix(base_gguf_blake3),
    len_prefix(tokenizer_blake3),
    len_prefix(ordered_lora_blake3s_and_scales),
    len_prefix(rendered_prompt_token_ids),
    len_prefix(ctx_config),
    len_prefix(kv_quant_types),
    len_prefix(rope_and_sliding_window_config),
    len_prefix(backend_build_flags),
)
```
