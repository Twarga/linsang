# Model & Dataset Licenses

All Twarga AI Labs source code, tooling, `.lnsg` format specifications, and Twarga-trained LoRA adapters are dual-licensed under **MIT OR Apache-2.0** (`LICENSE-MIT`, `LICENSE-APACHE`).

Upstream base models and public datasets remain governed by their respective licenses:

## Base Model

- **`LiquidAI/LFM3-1.7B`** (and optional `LiquidAI/d1-2B`, `LiquidAI/LFM3-1.7B-DFlash2`, `LiquidAI/LFM3-VL-2B`)
  - **License:** LFM Open License v1.0 (free for research and commercial use up to $10M USD annual revenue; separate commercial license required above that threshold).
  - **Note:** Linsang's `ModelBackend` trait keeps base weights decoupled so alternative Apache-2.0 base models can be swapped in without rewriting cartridge engines.

## Public Open Datasets (Training & Evaluation)

- **`poseljacob/tweet-human-vs-ai-v5`** — Human vs. AI social writing pairs (train + unseen-author eval split) for `HumanVoice` and `HumanPulse`.
- **`LiquidAI/structured-extraction`** — Structured extraction examples for `DocVault`.
- **`shubh303/Invoice-to-Json`** — Invoice-to-JSON extraction pairs for `DocVault`.
- **`KalnRangelov/landing-page-training-data`** — Curated SaaS landing page examples converted to `SiteForge` IR by open-weight models on Colab.
- **`HuggingFaceM4/WebSight`** — Open HTML/Tailwind layout examples converted to `SiteForge` IR by open-weight models on Colab.
- **Wikimedia / Kiwix (`wikipedia_en_top_nopic`)** — CC BY-SA 4.0 attribution preserved for optional `Wiki-Mini.lnsg-kb` packs.

## Provenance Guarantee

No closed-provider outputs (Google Gemini, OpenAI, or Anthropic) are used to generate, filter, label, rank, or score any training dataset, LoRA weight, Probe Head, or RL reward in this repository.
