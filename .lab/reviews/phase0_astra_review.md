# Linsang — Phase 0 architecture audit

**Verdict: NO-GO on freezing ZeroPack v1.0.** Proceed with Phase 1 implementation once the five contracts below are settled.

The architecture is viable. Its largest risk is treating several unproven backend capabilities as established guarantees. The Rust skeleton itself is reasonably clean, but it currently proves very little about runtime safety.

I inspected all three requested files and cross-checked relevant upstream APIs. No files were modified, created, or deleted.

## 1. ZeroPack — portability and memory safety

**Severity: CRITICAL**

| Finding | Required correction |
|---|---|
| `#[repr(C)]` confusion | `lib.rs:66–87` currently has the expected layout on mainstream targets. It does not guarantee little-endian serialization or 64-byte alignment. Mandate explicit byte decoding and encoding on **every** platform. |
| Invalid header passes validation | `lib.rs:144` constructs three sections in a 256-byte file. The directory alone requires `128 + 3 × 64 = 320` bytes. `validate_basic()` accepts it. Never expose this method as mount validation. |
| Truncation race | Checking `metadata().len()` before mapping cannot prevent subsequent truncation. Linux/macOS can fault with `SIGBUS`. Rust file-backed mappings also have explicit mutation-related UB risks. |
| Mapping alignment | A 64-byte section offset is insufficient for independent OS mappings. Unix requires page-aligned offsets and Windows requires allocation-granularity alignment. Mapping the entire file from offset zero is correct. |
| Windows upgrades | Dropping every active mapping before upgrading creates avoidable downtime and lifetime hazards. Use immutable, versioned files and switch an active-generation pointer. Retire old files after the last reader releases them. |
| Integrity hole | `payload_blake3` excludes the header, including `kind`, `section_count` and `base_model_blake3`. Accidental header corruption can escape digest verification. An embedded digest also provides no publisher authenticity. |
| Zstd contradiction | The specification promises zero heap decompression while explicitly supporting compressed sections. Define separate raw-mapped and bounded-decompression access paths. |

Sources: [memmap2 safety contract](https://docs.rs/memmap2/latest/memmap2/struct.MmapOptions.html), [Linux mmap](https://man7.org/linux/man-pages/man2/mmap.2.html), [Windows MapViewOfFile](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-mapviewoffile), [Windows deletion semantics](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-deletefilew).

### Mandatory mount invariants

Before exposing any section:

- Require `128 ≤ actual_len == total_size ≤ isize::MAX` for whole-file mapping.
- Use checked arithmetic for `128 + count × 64` and `offset + stored_size`.
- Require every section to start after the directory and end within the file.
- Reject overlapping sections, duplicate singleton sections, unknown compression, illegal kind combinations, nonzero reserved fields and invalid raw sizes.
- Cap section count, decompressed size, compression ratio and Zstd window size.
- Keep the mapping alive through an owning handle for every borrowed slice and native consumer.

**Make Phase 1 explicitly 64-bit-only.** A 3 GB contiguous mapping is a poor contract for 32-bit targets.

### The 3 GB verification problem

`LNSG-SPEC.md:37` requires reading the entire pack before use.

| Effective sequential throughput | Approximate minimum verification time |
|---|---:|
| 500 MB/s | 6 seconds |
| 1 GB/s | 3 seconds |
| 3 GB/s | 1 second |

These are illustrative I/O floors, excluding additional overhead. Full verification also faults pages into the OS cache, undermining the cold-start and idle-memory claims.

**Recommendation:** Verify the complete pack during installation into a protected immutable store. Authenticate the header and directory, then verify independently addressable KB blocks on first access. Preserve full verification for untrusted imports and explicit integrity checks.

One additional FFI trap: embedding a LoRA GGUF inside `.lnsg` does not automatically make it loadable through the native adapter API. Establish a supported bounded-subfile loading mechanism or a verified extraction cache before promising single-map LoRA loading. [Upstream llama.cpp API](https://github.com/ggml-org/llama.cpp/blob/master/include/llama.h).

## 2. TokenJump, PrefixFreeze, DFlash2 and LoRA

**Severity: CRITICAL — highest architectural risk**

The documented 13 convolution + 5 sliding-window + 6 global layers and 128,000-token vocabulary agree with the [official LFM3 configuration](https://huggingface.co/LiquidAI/LFM3-1.7B/blob/main/config.json).

The inference contracts remain underspecified.

### TokenJump

`ARCHITECTURE.md:59` conflates a unique byte prefix with a unique token.

A forced string such as `{"target_id":"` can have several valid tokenizations, including tokens that extend into the next unconstrained value. Independently tokenizing and appending it can silently change the model's conditioning.

Require the following:

1. Consume `llguidance`'s actual fast-forward tokens, healing and backtracking instructions.
2. Maintain one authoritative token history shared by the parser, backend and output assembler.
3. Decode every committed forced token with correct positions and sequence IDs, respecting batch limits.
4. Request fresh logits for the final forced token before sampling the next branch.
5. Handle context exhaustion, partial UTF-8, EOS and cancellation during forced runs.

[llguidance's Constraint API](https://docs.rs/llguidance/latest/llguidance/struct.Constraint.html) explicitly supports token healing and fast-forward.

**Delete the implied 35–60% compute-saving guarantee.** Batching forced tokens reduces sequential decoding calls. The model still processes those tokens. Measure end-to-end latency, evaluated tokens and decode calls separately.

### Hybrid rollback

Removing rejected KV positions does not reconstruct overwritten convolution state or evicted sliding-window history.

This breaks speculative rejection, verifier retries, grammar backtracking and Best-of-N branching unless explicitly handled.

Define a transaction checkpoint containing:

- Global KV, sliding-window KV and recurrent state.
- Token history, positions and parser state.
- Sampler/RNG state and pending output.
- Drafter state whenever speculation is enabled.

Restore and replay the accepted prefix on rejection. Where native restoration is unsupported, reset and re-prefill.

The current Rust binding explicitly documents limitations around partial recurrent rollback. Native decode aborts can also leave processed microbatches committed. [llama-cpp-2 context documentation](https://docs.rs/llama-cpp-2/latest/llama_cpp_2/context/struct.LlamaContext.html) · [llama.cpp decode contract](https://github.com/ggml-org/llama.cpp/blob/master/include/llama.h).

### PrefixFreeze

**Remove distributed opaque native snapshots from the mandatory fast path.**

`LNSG-SPEC.md:92` has an insufficient compatibility key. Include:

- Exact backend commit and serialization format.
- Base GGUF and tokenizer fingerprints.
- Ordered adapter hashes and scales.
- Actual rendered prompt token IDs.
- Context configuration, K/V types, RoPE and sliding-window settings.
- Relevant backend/build compatibility settings.

Use canonical, length-delimited encoding.

Treat native state as a disposable, locally generated cache. Never feed arbitrary downloaded state into unsafe restoration APIs merely because its checksum matches. Establish whether restoring a sequence also supplies usable next-token logits.

The advertised **5–15 ms restoration** and shared-prefix Best-of-N memory behavior require measurements.

### DFlash2 and hot-swapping

The [official DFlash2 model card](https://huggingface.co/LiquidAI/LFM3-1.7B-DFlash2) specifies conditioning on target hidden states from layers **2, 6, 10, 18 and 22**.

That is a major integration dependency. Ordinary next-token logits are insufficient. Prove that your pinned backend exposes the required intermediate activations efficiently.

On adapter changes:

- Drain in-flight work and invalidate incompatible target and draft states.
- Re-prefill under the new adapter stack.
- Verify speculative tokens against the actual adapted, grammar-constrained target distribution.
- Track wall-clock speedup per adapter stack, backend and workload.

Acceptance rate alone cannot establish a 1.25× speedup. LoRA drift, activation transfers, grammar masking and rollback costs can eliminate it.

**Keep DFlash2 disabled by default until correctness and throughput are demonstrated.**

## 3. MicroIndex and DeltaLock

### MicroIndex — recall is the bigger risk

`ARCHITECTURE.md:75–77` describes an unvalidated retrieval algorithm.

| Problem | Recommendation |
|---|---|
| 1.4M × 32-byte signatures | 44.8 MB scanned per full query, before postings and document access. Benchmark cold and warm scans. |
| Article-level fingerprints | Long articles dilute individual facts. Index passages with article and section provenance. |
| Static token projections | Polysemy, negation, rare entities and paraphrases can defeat simple aggregation. Require IDF weighting and normalization. |
| RRF | Fusion cannot recover a relevant passage missing from both candidate lists. Tune candidate depth before fusion. |
| 450-token evidence | Ranking whole articles followed by truncation can discard the answer. Select answer-bearing passages before budgeting. |
| Model-agnostic KB | A tokenizer-dependent projection table needs its own vocabulary, analyzer and projection fingerprints, even when `base_model_blake3 == 0`. |

An 8 MB table across 128,000 tokens provides roughly 64 bytes per token. Specify the projection representation, accumulation precision and quantization procedure.

**Release gate:** Compare BM25 alone against BM25 + binary retrieval using Recall@20, MRR, answer-containing evidence rate, cold/warm p95 latency and resident memory. Drop the binary branch if it fails to deliver measurable incremental recall.

### DeltaLock — grammar validity is insufficient

`ARCHITECTURE.md:69–71` recompiles a schema every turn and assumes live IDs remain valid throughout a patch.

A batch can remove `blk_hero_02` and subsequently update it. Both operations can satisfy the original grammar.

Require:

- Cache compiled grammar components by schema version, tokenizer and canonical live-ID set.
- Benchmark compilation separately from per-token masking.
- Use compact ID aliases or dynamic tries for large documents.
- Pin a tested JSON Schema subset. `llguidance` has documented limitations around `oneOf` and other schema features. [Schema coverage](https://github.com/guidance-ai/llguidance/blob/main/docs/json_schema.md).
- Reject duplicate JSON keys, unknown fields, invalid operation combinations and oversized values.
- Validate every operation sequentially against the evolving document.
- Commit only if the original document revision still matches.
- Bound grammar compilation, parser memory and repair attempts.

## 4. Top five spec changes to lock before Phase 1

| Rank | Mandatory decision | Acceptance criterion |
|---:|---|---|
| **1** | **Transactional hybrid inference state** | Forced decoding, speculative rejection, cancellation and repair restore equivalent continuation behavior to clean replay, including across sliding-window boundaries. |
| **2** | **Immutable ZeroPack mount and explicit wire decoding** | Malformed, truncated, oversized and concurrently upgraded packs cannot expose invalid slices or dangling FFI references on any target OS. |
| **3** | **Tokenizer-exact TokenJump protocol** | Differential tests against ordinary constrained decoding cover healing, multi-byte Unicode, merged tokens, EOS and batch boundaries. |
| **4** | **Backend capability and cache compatibility contract** | Pin `llama.cpp` and bindings. Prove LFM3 state round-trips, LoRA loading and hidden-state access. Unsupported optimizations fall back to ordinary decoding. |
| **5** | **Measured large-pack and structured-output budgets** | Define installation versus mount verification, retrieval recall floors, cold-start latency, grammar compilation p95 and memory ceilings before freezing KB and grammar section formats. |

## Final recommendation

Build Phase 1 around a boring, correct baseline:

**Validated immutable ZeroPack → ordinary LFM3 decoding → constrained generation → transactional verification → BM25 retrieval.**

Enable TokenJump, PrefixFreeze, binary retrieval and DFlash2 independently behind capability checks and differential benchmarks.

The biggest mistake would be freezing a public binary format around native state blobs, compiled grammar artifacts and speculative execution assumptions before proving their compatibility.

**Freeze the portable container first. Keep backend-specific accelerators replaceable.**

*Audit scope was static inspection and upstream documentation verification. No runtime benchmarks, compilation or cross-platform tests were performed. The performance figures in the architecture remain unverified targets.*