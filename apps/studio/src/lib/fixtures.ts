import type {
  CartridgeMeta,
  InvoiceDoc,
  KbQueryResponse,
  RouteResponse,
  SiteForgeResponse,
  TelemetryResponse,
} from './types';

export const CARTRIDGE_CATALOG: CartridgeMeta[] = [
  { id: 'siteforge', kind: 'skill', size: '30.7 MiB', lens: 'siteforge' },
  { id: 'docvault', kind: 'skill', size: '30.7 MiB', lens: 'docvault' },
  { id: 'humanvoice', kind: 'tone', size: '30.7 MiB', lens: 'humanvoice' },
  { id: 'route-probe', kind: 'judge', size: '20.6 KB' },
  { id: 'linsang-docs', kind: 'kb', size: '91 KB', lens: 'knowledge' },
];

export const PREVIEW_TELEMETRY: TelemetryResponse = {
  rss_mib: 1252,
  hwm_mib: 1313,
  autogear: {
    logical_cores: 8,
    threads: 4,
    total_mib: 31427,
    available_mib: 26468,
    avx2: true,
    avx512: false,
    neon: false,
    gpu: null,
    n_gpu_layers: 0,
    reasoning: false,
    dflash2_enabled: false,
  },
  active_packs: ['docvault', 'humanvoice', 'linsang-docs', 'route-probe', 'siteforge'],
  last_decode: {
    prompt_tokens: 453,
    generated_tokens: 225,
    forced_tokens: 70,
    decode_calls: 183,
    tokenjump_pct: 19.7,
    ttft_ms: 3934,
    total_ms: 20758,
    tok_per_sec: 18.35,
    prefix_freeze_hit: true,
  },
  switch_ms: 1956,
};

export const SITEFORGE_PRESETS = [
  {
    label: 'Launch',
    prompt:
      'Introduce Linsang v1.0 with a split hero, CPU benchmarks and a guide to interchangeable lenses.',
  },
  {
    label: 'Lenses',
    prompt: 'Show how Linsang switches between three specialist lenses on one local model.',
  },
  {
    label: 'Speed',
    prompt: 'Lead with CPU performance and explain how PrefixFreeze reduces prefill time.',
  },
];

const sections = [
  [
    'body',
    'feature_asymmetric',
    'One base model',
    'LiquidAI/LFM3-1.7B Q4_K_M stays resident while you switch .lnsg cartridges.',
  ],
  [
    'site',
    'benchmark_table',
    'SiteForge 50',
    '94.0% overall. 29/30 pages generated and 18/20 patches applied at 14.18 tok/s generation speed.',
  ],
  [
    'patch',
    'comparison_split',
    'DeltaLock patches',
    '90.0% on the patch set, compared with 40.0% for Gemma-4-12B and 30.0% for Qwen3-14B.',
  ],
  [
    'docs',
    'benchmark_table',
    'DocVault 200',
    '98.0% overall. 40/40 contracts, 100/100 invoices and 56/60 receipts. Gemma-4-12B passed 14/60 receipts.',
  ],
  [
    'voice',
    'benchmark_table',
    'HumanVoice 71',
    '93.0% clean pass. The v2-clean lens won 96.2% of strict53 automated comparisons against the base model.',
  ],
  [
    'kb',
    'feature_asymmetric',
    'MicroIndex',
    '4.64 ms p95 lookup with less than 2 MB of RAM. The sample evidence uses 225 of 450 tokens.',
  ],
  [
    'speed',
    'comparison_split',
    'PrefixFreeze',
    'SiteForge prefill fell from 6.29 s to 1.96 s, a 3.21x speedup. TokenJump skipped 5.3–31.1% of tokens.',
  ],
  [
    'bench',
    'feature_grid',
    'Test conditions',
    'tlab · Intel i7-10610U · 0 GPU layers · 1,252 MiB idle RSS · 1,313 MiB peak HWM.',
  ],
];

const ticks = Array.from(
  { length: 120 },
  (_, i) =>
    `<path transform="rotate(${i * 3})" d="M0 -137v${i % 5 ? 6 : 13}" stroke="${i ? '#99958b' : '#D9643A'}" stroke-width="${i ? 1 : 3}"/>`,
).join('');
const blades = Array.from(
  { length: 9 },
  (_, i) =>
    `<path transform="rotate(${i * 40})" d="M-89 0 Q-54 -64 15 -41 L41 -16 Q-29 -50 -89 0" fill="#35332e" stroke="#99958b" stroke-width=".8"/>`,
).join('');

export const PREVIEW_SITEFORGE_HTML = `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Linsang v1.0 · Twarga AI Labs</title>
<style>
*{box-sizing:border-box}
html{background:#141412;color:#f4f1e9;font:14px/1.55 "IBM Plex Sans","Inter",system-ui,sans-serif;font-variant-numeric:tabular-nums;scrollbar-width:thin;scrollbar-color:#393833 transparent}
body{margin:auto;max-width:1120px;padding:0 6vw}
nav,footer,section,.stats{display:flex;align-items:center;justify-content:space-between;gap:16px;border-bottom:1px solid #ffffff20;padding:20px 0}
a{color:inherit;text-decoration:none}
nav,footer,small{font-size:12px;color:#bdb9af}
strong,h1,h2{font-weight:500;margin:0}
strong{margin-right:auto;color:#f4f1e9;font-size:16px}
.hero{display:grid;grid-template-columns:1.1fr 1fr;align-items:center;padding:clamp(32px,6vw,68px) 0;gap:12px}
h1{font-size:clamp(32px,6vw,76px);line-height:1.04;letter-spacing:-.055em;text-wrap:balance;margin-top:16px}
p{color:#bdb9af;max-width:46ch;margin:16px 0 24px;font-size:clamp(13px,1.9vw,18px)}
small{font-family:"JetBrains Mono","IBM Plex Mono",ui-monospace,monospace}
.cta{display:inline-block;padding:8px 16px;background:#D9643A;color:#100e0b;border-radius:6px;font-weight:600;font-size:13px}
.stats{border-top:1px solid #ffffff20;padding:24px 0}
.stats div{flex:1}
.stats strong{display:block;font-size:clamp(20px,3.8vw,36px);letter-spacing:-.04em}
section{padding:32px 0;align-items:start}
section p{margin:0;width:58%;font-size:14px}
h2{font-size:20px}
@media(max-width:520px){.hero{grid-template-columns:1fr}svg{width:74%;margin:auto}nav a:first-of-type{display:none}.stats{gap:8px}.stats strong{font-size:16px}small{font-size:11px}section{display:block}section p{width:auto;margin-top:12px}}
</style></head><body>
<nav id="blk_nav_01"><strong>Linsang</strong><a href="#blk_body_01">Lenses</a><a href="#blk_bench_01">Benchmarks ↘</a></nav>
<div class="hero" id="blk_hero_01"><div>
<small>Twarga AI Labs / v1.0</small>
<h1>One model.<br>Three lenses.</h1>
<p>Build a page, check an invoice or draft a post. All on your laptop, entirely offline.</p>
<a class="cta" href="#blk_body_01">Explore lenses ↘</a></div>
<svg viewBox="-160 -160 320 320" width="100%" role="img" aria-label="Linsang optical mount with nine aperture blades">
<circle r="149" fill="#0b0b0a" stroke="#55534e"/>
<circle r="144" fill="#201f1c" stroke="#373531"/>${ticks}
<circle r="117" fill="#111110" stroke="#66645d"/>
<circle r="111" fill="none" stroke="#383631" stroke-width="6"/>
<circle r="99" stroke="#77736b" fill="#191917"/>
<circle r="94" fill="#0b0b0a" stroke="#45433c"/>${blades}
<circle r="34" fill="#10100f" stroke="#514e46"/>
<circle r="27" fill="#080807" stroke="#292824"/>
<circle cy="-112" r="4" fill="#D9643A"/>
</svg></div>
<div class="stats" id="blk_metrics_01"><div><strong>1.05 GB</strong><small>Base model</small></div><div><strong>18.35 tok/s</strong><small>CPU decode</small></div><div><strong>30.7 MiB</strong><small>Per lens</small></div></div>
${sections.map(([id, , title, body]) => `<section id="blk_${id}_01"><h2>${title}</h2><p>${body}</p></section>`).join('')}
<footer id="blk_footer_01">Twarga AI Labs <a href="#blk_nav_01">Back to top ↑</a></footer>
</body></html>`;

export const PREVIEW_SITEFORGE: SiteForgeResponse = {
  score: 1,
  html: PREVIEW_SITEFORGE_HTML,
  document: {
    schema_version: 1,
    revision: 4,
    lang: 'en',
    page_title: 'Linsang v1.0 · Twarga AI Labs',
    meta_description: 'Three interchangeable lenses on one local model.',
    theme: { ramp: 'obsidian', mode: 'dark', accent_hex: '#D9643A', font_pairing: 'technical' },
    blocks: [
      ['nav', 'nav_quiet'],
      ['hero', 'hero_split'],
      ['metrics', 'metric_strip'],
      ...sections,
      ['footer', 'footer_minimal'],
    ].map(([id, kind]) => ({ id: `blk_${id}_01`, block: { kind } })),
  },
};

export const DOCVAULT_SAMPLES = {
  invoice: `Northwind Timber Co. :: INVOICE #INV-8841
Issued: 2026-09-14 | Due: 2026-10-14 | Currency: USD
Tax ID: UST-440192
2x Cedar Plank (2.4m) @ 18.00 = 36.00
4x Brass Bracket @ 6.25 = 25.00
Subtotal: 61.00
Tax: 6.10
Discount: 0.00
Total Due: 67.10 USD
Terms: Net 30`,
  receipt: `Corner Cafe :: POS RECEIPT #901
Date: 2026-11-12 (USD)
2x Espresso  7.50
1x Almond Croissant  4.25
Tax: 1.06
Tip: 2.00
Total: 14.81
Payment: Card`,
  contract: `Master Maintenance Agreement — Harborline Instruments
Parties: Harborline Instruments Inc.; Alpine Sensor Works GmbH
Effective: 2026-07-01 | Expiration: 2027-06-30
Value: 48000.00 USD | Auto-renew: No
Governing Law: Delaware
Obligations: Quarterly calibration; 48-hour replacement SLA; Annual firmware audit`,
};

export const PREVIEW_INVOICE: InvoiceDoc = {
  doc_type: 'invoice',
  vendor_name: 'Northwind Timber Co.',
  vendor_tax_id: 'UST-440192',
  invoice_number: 'INV-8841',
  invoice_date: '2026-09-14',
  due_date: '2026-10-14',
  currency: 'USD',
  line_items: [
    {
      description: 'Cedar Plank (2.4m)',
      quantity_milli: 2000,
      unit_price_cents: 1800,
      line_total_cents: 3600,
    },
    {
      description: 'Brass Bracket',
      quantity_milli: 4000,
      unit_price_cents: 625,
      line_total_cents: 2500,
    },
  ],
  subtotal_cents: 6100,
  tax_cents: 610,
  discount_cents: 0,
  total_cents: 6710,
  payment_terms: 'Net 30',
};

export const PREVIEW_HUMANVOICE_DRAFT =
  'I started a draft on the train and finished it standing on the platform. The model ran on the CPU the whole way. I never had to check whether the station had Wi-Fi.';

export const PREVIEW_HUMANVOICE_HISTORY = [
  'I changed the headline twice. Both times the rest of the page stayed exactly where I left it.',
  'The café lost its connection halfway through the invoice run. I only noticed when I tried to send the results.',
];

export const PREVIEW_KB_RESPONSE: KbQueryResponse = {
  query: 'PrefixFreeze disposable cache key',
  token_count: 225,
  token_budget: 450,
  rendered:
    'PrefixFreeze stores hybrid model checkpoint state as a disposable local machine cache keyed by llama.cpp commit, base GGUF BLAKE3, tokenizer hash, adapter stack digest, and prefix token IDs.',
  cards: [
    {
      article_id: 'linsang-spec-09',
      section_title: 'PrefixFreeze disposable cache key',
      text: 'PrefixFreeze is strictly a disposable local machine cache and is never shipped inside a .lnsg cartridge. Restored sequence states are verified by decoding the uncached user suffix before reusing logits.',
      score: 14.82,
      tokens: 84,
    },
    {
      article_id: 'linsang-spec-04',
      section_title: 'Hybrid state checkpointing',
      text: 'Because LFM3-1.7B mixes 13 short-convolution layers, 5 sliding-window attention layers, and 6 global attention layers, rolling back KV positions alone cannot restore overwritten recurrent history.',
      score: 11.46,
      tokens: 76,
    },
    {
      article_id: 'linsang-arch-03',
      section_title: 'Measured switch speedup on CPU',
      text: 'On a no-GPU i7-10610U laptop, PrefixFreeze reduced SiteForge system-prompt prefill from 6,287 ms to 1,956 ms (3.21x faster) and DocVault from 9,962 ms to 3,934 ms (2.53x faster).',
      score: 9.74,
      tokens: 65,
    },
  ],
};

export const PREVIEW_ROUTE_SAMPLES: Record<string, RouteResponse> = {
  siteforge_gen: {
    label: 'siteforge_gen',
    index: 0,
    confidence: 0.9963,
    probabilities: [0.9963, 0.0021, 0.0007, 0.0004, 0.0005],
  },
  siteforge_patch: {
    label: 'siteforge_patch',
    index: 1,
    confidence: 0.9994,
    probabilities: [0.0004, 0.9994, 0.0001, 0.0, 0.0001],
  },
  docvault: {
    label: 'docvault',
    index: 2,
    confidence: 0.9998,
    probabilities: [0.0001, 0.0, 0.9998, 0.0, 0.0001],
  },
  humanvoice: {
    label: 'humanvoice',
    index: 3,
    confidence: 0.9999,
    probabilities: [0.0, 0.0, 0.0, 0.9999, 0.0001],
  },
  general: {
    label: 'general',
    index: 4,
    confidence: 0.9995,
    probabilities: [0.0001, 0.0, 0.0001, 0.0003, 0.9995],
  },
};
