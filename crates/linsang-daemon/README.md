# linsangd

Build the shim separately with the headers and shared library from the same llama.cpp checkout. On Linux, from the workspace root with LLAMA set to that checkout, run

```sh
mkdir -p target
cc -std=c99 -Wall -Wextra -Werror -O2 -fPIC -shared \
  -I"$LLAMA/include" -I"$LLAMA/ggml/include" \
  crates/linsang-daemon/csrc/linsang_llama_shim.c \
  -L"$LLAMA/build/bin" -Wl,-rpath,"$LLAMA/build/bin" -lllama \
  -o target/liblinsang_llama_shim.so
cargo build --release -p linsang-daemon --offline
target/release/linsangd serve --shim target/liblinsang_llama_shim.so \
  --model "$MODEL" --store "$STORE" --cache "$CACHE"
```

Use trusted local library and model paths. Keep the store and cache private to the daemon user. The cache assumes llama.cpp commit `827466b` and model defaults. Set `LINSANG_LLAMA_COMMIT` and `LINSANG_BACKEND_FLAGS` to identify a different build before reusing the cache. Section 9 lengths are encoded as LE u64 byte counts. The state ABI and token IDs are LE u32, and each adapter record contains a 32-byte digest followed by a LE f32 scale.

Serving uses ordinary decoding by default until the target passes differential and performance checks. Enable accelerators individually with `--enable-tokenjump` and `--enable-prefix-freeze`. The corresponding disable flags take precedence. DFlash2 stays disabled.

## Local API

The daemon serializes requests against a single model and active site. Use HTTP/1.1 at `127.0.0.1:11439` or pass `--socket PATH` for a Unix listener instead. Send JSON with Content-Length, up to 4 MiB. Browser-originated requests and chunked transfer are rejected. The service has no authentication or TLS. Only expose it to trusted clients, which can install local files and run Luau.

| Method and path | Request |
| --- | --- |
| GET /health, /telemetry, /packs | No body |
| POST /packs/install | `{"id":"docvault","path":"docvault.lnsg-skill"}` |
| POST /v1/route | `{"text":"Extract an invoice"}` |
| POST /v1/siteforge/generate | `{"prompt":"Build a landing page"}` |
| POST /v1/siteforge/patch | DeltaLock batch with base_revision and ops, or a prompt |
| POST /v1/siteforge/undo | No body |
| POST /v1/docvault/extract | `{"text":"...","format":"csv"}` or JSON format |
| POST /v1/humanvoice/write | `{"prompt":"Write a welcome note"}` |
| POST /v1/kb/query | `{"id":"wiki","query":"...","max_tokens":450}` |
| POST /v1/sandbox/eval | `{"script":"return {x = input.x + 1}","input":{"x":2}}` |

Install lenses under the IDs `siteforge`, `docvault`, `humanvoice` and `route`. Knowledge pack IDs are arbitrary. Supply standalone route weights with `--route-probe PATH`. Validate weights without loading a model with `linsangd probe-check --probe PATH`.

## Measurements

```sh
target/release/linsangd bench --shim target/liblinsang_llama_shim.so \
  --model "$MODEL" --docvault-lora "$DOCVAULT" --siteforge-lora "$SITEFORGE" \
  --humanvoice-lora "$HUMANVOICE" --route-probe "$PROBE" \
  --n-docvault 10 --n-siteforge 5 --cache "$CACHE" --out report.json
```

The CPU benchmark defaults to one generation per lens per mode from the repository gauntlets. Override the JSONL paths with `--docvault-gauntlet` and `--siteforge-gauntlet`. Edit-only SiteForge rows lack a starting document and are skipped. Paired values are in baseline, TokenJump order. The speed ratio uses elapsed request time including retries. Decode telemetry covers the final generation attempt. Prefix measurements include adapter selection, prompt tokenization and suffix prefill. Check the hit flag before interpreting warm timings.
