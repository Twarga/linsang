---
language:
  - en
license: other
license_name: mit-or-apache-2.0
license_link: https://github.com/Twarga/linsang/blob/main/LICENSE-APACHE
tags:
  - mit
  - apache-2.0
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

This pack suite contains the 5 verified v1.0-clean launch cartridges engineered for **`LiquidAI/LFM3-1.7B`** (`1,048.7 MiB` `Q4_K_M`, base GGUF BLAKE3 `f4240740be2392a21da1668fab289a441684b47db70bd96d8f863b576f44bfb4`) running inside `linsangd v1.0.0` and `Linsang Studio v1.0.0`.

---

## Launch Cartridges & Checksums

Verified live on CPU-only `tlab` (`Intel i7-10610U`, `ctx=4096`, `1,433 MiB` peak RSS).
- **`header_dir_blake3`**: ZeroPack header + directory digest (active generation directory name in `ImmutablePackStore`).
- **`file_blake3`**: whole-file BLAKE3 digest reported by `linsang-pack verify`.
- **`sha256`**: `sha256sum` of the shipped file.

| Pack | Kind / Base Lock | File | Bytes | `header_dir_blake3` | `file_blake3` (`linsang-pack verify`) | `sha256` |
|---|---|---|---:|---|---|---|
| **`siteforge`** | `Skill` (`f4240740…`) | `siteforge.lnsg-skill` | `32,235,200` | `a4e796b75673f389e7bd083d7a779fd0f5daa01e98a43affb873cc19400c25c3` | `7fd8afce4dc84deb7749d8e47b93ae04e050156e79aed7b9505677fb30bbc1a5` | `5981d869509512a3704af3003634b957d8cee9d4cbbcceb8eaf2781ac3190816` |
| | | `lora.gguf` | `32,231,616` | — | — | `4736ea4faea62049d9b895160a82c7877e4586525d62a7852af8f1c102aa1c86` |
| **`docvault`** | `Skill` (`f4240740…`) | `docvault.lnsg-skill` | `32,238,144` | `ab65d2212c429de8cdef13d5833e337c6187d560cfaaf702c58eee9497fb085e` | `a3128ef261d138bb445a0ade547b155abdfefab4c235669653de25cf4da70d17` | `b0c7260ce261e1444e85b6f22d2821d148840b8a2885265bfd095b98ae0ff38c` |
| | | `lora.gguf` | `32,231,616` | — | — | `b00cc70e95d2231c91fbb34b248d1f5ecd4c66776cf07e81b363763282c634a5` |
| **`humanvoice`** *(v2-clean)* | `Tone` (`f4240740…`) | `humanvoice.lnsg-tone` | `32,232,256` | `ac4a072d51ed3e93fb2f952c7a899de9e2cf0d69aa581031173e9e50340af7e4` | `379391ade62d2b029c4c2eb1445b16bd0d70db3afa5c760dd047c8334450cbbb` | `8728b63516347dbab62936178529eff376bdec9eeb6db8ded4d02ca09e398efa` |
| | | `lora.gguf` | `32,231,616` | — | — | `4f7b70f42a2caed2bcd827700c79ded51e7ee58c41a5a10429fbed74142f8791` |
| **`route-probe`** | `Judge` (`f4240740…`) | `route-probe.lnsg-judge` | `21,056` | `a1637b4416774392205aee77d31a4b032c7717f9a4533cd10d97424316a3cc34` | `7acc94944714b1b2946c76706351ae9b319c7c88dc18c75fc2373f130fdf39ea` | `48ac0a41ac090f5f25a0ff870a71882f5f6c60244e91a3a2b5671608ca189530` |
| **`linsang-docs`** | `Knowledge` (`0000…`) | `linsang-docs.lnsg-kb` | `92,352` | `5bfb9324faf85a6ccd5b3855cd41d93ef86f1d1fd6f0ec1eee1ad1316415370a` | `41b9a9fc6e60954bb02107504c8d86f8bf6e3a023aab7043fb2673ba631f9f3a` | `8650d4a15a226147b647933a8bc6081682efddf20343bfb2f49a5efd9352e0df` |

*(Full base lock digest: `f4240740be2392a21da1668fab289a441684b47db70bd96d8f863b576f44bfb4`. `linsang-docs.lnsg-kb` is model-agnostic (`0000…0000`) per `LNSG-SPEC.md` §5. `truth_probe.lprb` scored `0.5268` AUROC and is **not shipped** in v1.0.)*

---

## Licensing Split

- **Twarga AI Labs code, `.lnsg` specs, LoRA adapters, `route-probe`, and `linsang-docs`:** dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](../LICENSE-MIT), [LICENSE-APACHE](../LICENSE-APACHE)).
- **Base model (`LiquidAI/LFM3-1.7B`):** governed separately by the [LFM Open License v1.0](https://huggingface.co/LiquidAI/LFM3-1.7B/blob/main/LICENSE) (free for research and commercial use up to $10M USD annual revenue; commercial license required above that threshold). Base weights are **not redistributed** inside `.lnsg` packs.

---

## Dataset Provenance & Zero Closed-LLM Attestation (v1.0-clean)

| Cartridge | Actual Training Data & Builder | License | Split / Overlap Guarantee |
|---|---|---|---|
| `siteforge` | `KalnRangelov/landing-page-training-data` (`train_only`, `500` parsed rows) consumed by seeded Python builder `ml/build_siteforge_dataset.py` -> `2,300` rows (`1,500` gen + `800` patch) + `450` DPO pairs, verified by pure-Rust `linsang-siteforge` | `MIT` | `0` domain overlap with `SiteForge 50` |
| `docvault` | Seeded Python fixed-point generator `ml/build_docvault_dataset.py` (`seed=0x2026d0c1`, `2,600` rows: `1,050` invoices, `950` receipts, `600` contracts) + `450` DPO pairs, verified by pure-Rust `linsang-docvault` | `MIT OR Apache-2.0` | `0` raw/invoice-number overlap with `DocVault 200` |
| `humanvoice` *(v2-clean)* | `poseljacob/tweet-human-vs-ai-v5` (`619` human SFT rows; **`1,238` open-weight DPO pairs** after filtering out all `669` `ai_opus_*` rows, keeping only `ai_writer_v3` & `ai_writer_v4`) via `ml/build_humanvoice_dataset.py` + `HumanPulse v2-clean` (trained on open + `619` raw `LFM3-1.7B` negatives only) | `MIT` | `0` author overlap with `53` held-out tweets from `9` strictly unseen authors |
| `route-probe` | Disjoint structured + natural lens prompts embedded via `LFM3-1.7B-Q4_K_M.gguf` (`320` train / `80` val) | `MIT OR Apache-2.0` | `0` overlap with `bench_route` / `evals/` |
| `linsang-docs` | Linsang's own open technical docs indexed with `linsang-kb-pack` | `MIT OR Apache-2.0` | Self-authored documentation |

**Attestation (post Scalpel #3 audit):** All `669` `ai_opus_*` rows from `poseljacob/tweet-human-vs-ai-v5` were removed before retraining `HumanPulse v2-clean` and `HumanVoice LoRA v2-clean`, pre-audit Opus-exposed checkpoints were quarantined, and hard assertions block any `opus`/`claude`/`gpt`/`gemini`/`openai`/`anthropic` source tag from entering training. No closed-provider outputs are used in v1.0-clean training data, adapters, probe heads, or RL rewards.

---

## Evaluation Summary

| Suite | Raw `LFM3-1.7B` | `Qwen3-14B` (`4-bit NF4`) | `gemma-4-12B-it` (`4-bit NF4`) | **`Linsang 1.7B` (`fp16`)** | **`Linsang 1.7B` (`tlab` CPU)** |
|---|---:|---:|---:|---:|---:|
| **DocVault 200** | `56.5%` | `60.0%` | `76.5%` | **`98.0%`** (`196/200`) | `93.3%` (`14/15` subset) |
| **SiteForge 50** (`gen` / `patch`) | `4.0%` (`0/30` / `2/20`) | `12.0%` (`0/30` / `6/20`) | `16.0%` (`0/30` / `8/20`) | **`94.0%`** (`29/30` / `18/20`) | `100.0%` (`6/6` gen subset) |
| **HumanVoice 71** (`clean_pass`) | `2.8%` | `77.5%` | **`100.0%`** | `93.0%` (v2-clean) | live smoke clean |
| **HumanVoice 71** (`HumanPulse v2-clean` `mean p_human`, `all71` / `strict53`*) | `0.042 / 0.034` | `0.581 / 0.538` | **`0.687 / 0.688`** | `0.656 / 0.624` (`96.2%` auto win vs raw) | — |
| **`route_probe`** (unseen 10) | — | — | — | `100.0%` val | **`100.0%`** (`10/10`) |

*\*`strict53` denotes `53` held-out tweets from `9` strictly unseen authors; win rate is an automated `HumanPulse v2-clean` score comparison. See [docs/TECHNICAL_REPORT.md](docs/TECHNICAL_REPORT.md) for latency numbers, quantization notes, and zero-shot schema disclosures.*

---

## Honest Limitations

- Designed for **narrow, schema-backed, verifier-checked tasks** — not open-ended world trivia without an attached KB pack or complex multi-file software architecture.
- On `tlab` `Q4_K_M`, `1/15` DocVault receipts (`dv_rec_002`) drifted by 20 cents (`7966` vs `7986` cents); the Rust verifier caught and rejected it. Always keep deterministic verification enabled.
- `route-probe` and the LoRA packs are locked specifically to `LFM3-1.7B-Q4_K_M.gguf` (`f4240740…`); swapping base weights requires retraining and re-locking.
- `gemma-4-12B-it` (`11.96B`) outperformed `HumanVoice LoRA v2-clean` (`1.7B`) on both deterministic hygiene (`100.0%` vs `93.0%`) and `HumanPulse v2-clean` (`0.687` vs `0.656`).
