---
language:
  - en
license: apache-2.0
license_link: https://www.apache.org/licenses/LICENSE-2.0
tags:
  - lfm3
  - lora
  - local-ai
  - gguf
  - lnsg
  - structured-extraction
  - landing-pages
  - anti-slop
  - twarga-ai-labs
base_model: LiquidAI/LFM3-1.7B
datasets:
  - KalnRangelov/landing-page-training-data
  - poseljacob/tweet-human-vs-ai-v5
pipeline_tag: text-generation
---

# Linsang v1.0 — Interchangeable `.lnsg` Pack Suite (for `LiquidAI/LFM3-1.7B`)

**Twarga AI Labs** — *One 1 GB brain. Interchangeable `.lnsg` lenses. Owned by you.*

This pack suite contains the 5 verified v1.0 launch cartridges engineered for **`LiquidAI/LFM3-1.7B`** (`1,048.7 MiB` `Q4_K_M`) running inside `linsangd` and `Linsang Studio`.

---

## Launch Cartridges & Checksums

Verified live on CPU-only `tlab` (`Intel i7-10610U`, `ctx=4096`, `1,433 MiB` peak RSS). `file_blake3` is the ZeroPack active directory hash recorded by `linsangd`; `sha256` is the exact `sha256sum` of the shipped file.

| Pack | Type | File | Bytes | `file_blake3` (active pack ID) | `sha256` |
|---|---|---|---:|---|---|
| **`siteforge`** | `Skill` (LoRA `r=16`) | `pack.lnsg` | `32,235,200` | `a4e796b75673f389e7bd083d7a779fd0f5daa01e98a43affb873cc19400c25c3` | `5981d869509512a3704af3003634b957d8cee9d4cbbcceb8eaf2781ac3190816` |
| | | `lora.gguf` | `32,231,616` | — | `4736ea4faea62049d9b895160a82c7877e4586525d62a7852af8f1c102aa1c86` |
| **`docvault`** | `Skill` (LoRA `r=16`) | `pack.lnsg` | `32,238,144` | `ab65d2212c429de8cdef13d5833e337c6187d560cfaaf702c58eee9497fb085e` | `b0c7260ce261e1444e85b6f22d2821d148840b8a2885265bfd095b98ae0ff38c` |
| | | `lora.gguf` | `32,231,616` | — | `b00cc70e95d2231c91fbb34b248d1f5ecd4c66776cf07e81b363763282c634a5` |
| **`humanvoice`** | `Skill` (LoRA `r=16`) | `pack.lnsg` | `32,232,256` | `83cc96ff9588d659ff87950afa309346dfed21f61ff4c9988caddaba497c747d` | `8d9848ca9605a682d41efce9eb23af12fd65c77ff1e55c488d0d3d1bcb6f61e6` |
| | | `lora.gguf` | `32,231,616` | — | `3d69f42d29dd460a0412457104c605371bb52adc2874b227f0d4c2ab42d496d1` |
| **`route-probe`** | `Judge` (Linear head) | `pack.lnsg` | `21,056` | `a1637b4416774392205aee77d31a4b032c7717f9a4533cd10d97424316a3cc34` | `48ac0a41ac090f5f25a0ff870a71882f5f6c60244e91a3a2b5671608ca189530` |
| **`linsang-docs`** | `Knowledge` (`MicroIndex`) | `pack.lnsg` | `92,352` | `5bfb9324faf85a6ccd5b3855cd41d93ef86f1d1fd6f0ec1eee1ad1316415370a` | `8650d4a15a226147b647933a8bc6081682efddf20343bfb2f49a5efd9352e0df` |

*(Note: `truth_probe.lprb` scored `0.5268` AUROC and is **not shipped** in v1.0. Deterministic Rust verifiers and `DeltaLock` handle structural/arithmetic gating instead.)*

---

## Licensing Split

- **Twarga AI Labs code, `.lnsg` specs, LoRA adapters, `route-probe`, and `linsang-docs`:** dual-licensed under **`MIT OR Apache-2.0`**.
- **Base model (`LiquidAI/LFM3-1.7B`):** governed separately by the **LFM Open License v1.0** (free for research and commercial use up to $10M USD annual revenue; commercial license required above that threshold). Base weights are **not redistributed** inside `.lnsg` packs.

---

## Dataset Provenance & Zero Closed-LLM Attestation

| Cartridge | Training Data | License | Split / Overlap Guarantee |
|---|---|---|---|
| `siteforge` | `KalnRangelov/landing-page-training-data` (`500` parsed rows -> `2,300` verifier-passed IR rows: `1,500` gen + `800` patch) | `MIT` | `train_only`; `0` domain overlap with `SiteForge 50` |
| `docvault` | Deterministic pure-Rust fixed-point generator (seed `0x2026d0c1`, `2,600` verifier-passed rows: `1,050` invoices, `950` receipts, `600` contracts) | `MIT OR Apache-2.0` | `0` raw/invoice-number overlap with `DocVault 200` |
| `humanvoice` | `poseljacob/tweet-human-vs-ai-v5` (`619` SFT rows + `1,907` DPO pairs) | `MIT` | `0` author overlap with strict-53 unseen eval (`0.0` 5-gram overlap) |
| `route-probe` | Disjoint structured + natural lens prompts embedded via `LFM3-1.7B-Q4_K_M.gguf` (`320` train / `80` val) | `MIT OR Apache-2.0` | `0` overlap with `bench_route` / `evals/` |
| `linsang-docs` | Linsang's own open technical docs indexed with `linsang-kb-pack` | `MIT OR Apache-2.0` | Self-authored documentation |

**Attestation:** **Zero** outputs from Google Gemini, OpenAI, or Anthropic were used to generate, filter, label, rank, or score any training dataset, adapter weight, probe head, or RL reward in this release.

---

## Evaluation Summary

| Suite | Raw `LFM3-1.7B` | `Qwen3-14B` (`4-bit NF4`) | `gemma-4-12B-it` (`4-bit NF4`) | **`Linsang 1.7B` (`fp16`)** | **`Linsang 1.7B` (`tlab` CPU)** |
|---|---:|---:|---:|---:|---:|
| **DocVault 200** | `56.5%` | `60.0%` | `76.5%` | **`98.0%`** (`196/200`) | `93.3%` (`14/15` subset) |
| **SiteForge 50** (`gen` / `patch`) | `4.0%` (`0/30` / `2/20`) | `12.0%` (`0/30` / `6/20`) | `16.0%` (`0/30` / `8/20`) | **`94.0%`** (`29/30` / `18/20`) | `100.0%` (`6/6` gen subset) |
| **HumanVoice 71** (`clean_pass`) | `2.8%` | `77.5%` | **`100.0%`** | `98.6%` (`100%` blind win strict53) | `3/3` smoke clean |
| **`route_probe`** (unseen 10) | — | — | — | `100.0%` val | **`100.0%`** (`10/10`) |

See [docs/TECHNICAL_REPORT.md](docs/TECHNICAL_REPORT.md) for latency numbers, quantization notes, and zero-shot schema disclosures.

---

## Honest Limitations

- Designed for **narrow, schema-backed, verifier-checked tasks** — not open-ended world trivia without an attached KB pack or complex multi-file software architecture.
- On `tlab` `Q4_K_M`, `1/15` DocVault receipts (`dv_rec_002`) showed a 20-cent arithmetic drift (`7966` vs `7986` cents); the Rust verifier caught and rejected it. Always keep deterministic verification enabled in production.
- `route-probe` is calibrated specifically to `LFM3-1.7B-Q4_K_M.gguf` mean-pooled hidden states (`0..48` tokens); swapping base weights requires retraining the `20.6 KB` head.
- `gemma-4-12B-it` slightly edged `humanvoice` on the deterministic hygiene rubric (`100.0%` vs `98.6%`). `HumanPulse v2` blind win evaluation was not run on Stage B giant rivals locally (no local `torch`).
