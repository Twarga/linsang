# Phase 1 Batch A Cross-Family Audit (`deepseek/deepseek-v4.1-flash`)

- Session cost estimate: `$0.08285` (`801,282` input / `622,592` cached / `90,298` output tokens, `742.99s`)

**linsang-microindex — PASS**
- Explicit little-endian codecs, no `unsafe`/`#[repr(C)]` casts: `bm25.rs:67-78,219-239`; `lib.rs:128-139,327-340`; `binsig.rs:79,230,252-260`.
- Decode bounds/checksum checks are in place before allocation: `bm25.rs:250-341`; `lib.rs:352-407`; `binsig.rs:238-247`. Counts are checked with `checked_mul`/`saturating_sub` before `Vec::with_capacity` (`bm25.rs:299-318,336-341`; `lib.rs:399-407`).
- Evidence cap is enforced and rechecked at `evidence.rs:87,147`; benchmark covers 10k passages, Recall@20/MRR/p95: `bench_recall.rs:142-143,209-220`.
- Non-blocking nits only: encode-length casts silently cap at `u32::MAX` for >4 GiB fields (`bm25.rs:232-237`, `lib.rs:161-164`), and `save_to_path` temp path can alias the target if it already ends in `.tmp` (`lib.rs:462`).

**linsang-purescrape — REJECT**
- **Blocking (untrusted-HTML CPU DoS):** all entity paths call unbounded `after_amp.find(';')` on every `&` (`entity.rs:64-71`, `entity.rs:91-97`, `extract.rs:316-322`). A text/title node containing many `&` characters without `;` causes O(n²) scanning (`MAX_ENTITY_BODY` is only 16 at `entity.rs:5,61`, so the search need never scan the full remainder). A ~1 MiB `&`-only body can burn seconds-to-minutes of CPU.
- **Blocking invariant concern (zero per-node heap growth):** the extraction loop still heap-allocates case-folded strings per block (`extract.rs:247-248`) and heap-grows `block_ranges`/`skip_stack` Vecs in-loop (`extract.rs:360,376-378,464,504`); deep nested skip tags can grow `skip_stack` independently of the 256 KB arena. The arena itself is fixed and reused correctly (`arena.rs:6,33-35`; `extract.rs:367-368`).
- Verified elsewhere: numeric entity validation avoids overflow/panics (`entity.rs:30-48`); card/token caps are strictly clamped/enforced (`evidence.rs:13,16,182-183,198).

VERDICT_MICROINDEX: PASS
VERDICT_PURESCRAPE: REJECT
