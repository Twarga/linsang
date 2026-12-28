/// <reference types="vite/client" />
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
    'LiquidAI/LFM3-1.7B Q4_K_M occupies 1,048.7 MiB on disk and stays resident while you switch .lnsg cartridges.',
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
    '93.0% clean pass. Hashtags, emojis and em-dashes each averaged 0.00. The v2-clean lens won 96.2% of strict53 automated comparisons against the base model.',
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
    'Intel i7-10610U · 0 GPU layers · 1,252 MiB idle RSS · 1,313 MiB peak HWM.',
  ],
];

// Inline the local faces so the sandboxed page and its HTML export are self-contained.
import display from '../assets/fonts/InstrumentSerif-Regular.woff2?inline';
import italic from '../assets/fonts/InstrumentSerif-Italic.woff2?inline';
import ui from '../assets/fonts/Geist-Medium.woff2?inline';
import mono from '../assets/fonts/GeistMono-Regular.woff2?inline';

const engravings = Array.from(
  { length: 180 },
  (_, i) =>
    `<path transform="rotate(${i * 2})" d="M0 -174v${i % 5 ? 4 : 10}" stroke="${i ? '#bbb7ab' : '#E84C22'}" stroke-width="${i ? 0.9 : 4}"/>`,
).join('');
const blades = Array.from(
  { length: 9 },
  (_, i) =>
    `<path transform="rotate(${i * 40})" d="M-107 -68Q-23 -102 22 -41L46 -17Q-21 -62 -107 27Z" fill="url(#steel)" stroke="#090909" stroke-width="1.5"/>`,
).join('');
const optic = `<div class="optic"><svg viewBox="-200 -200 400 400" role="img" aria-label="Black anodized 35mm Linsang optical assembly">
<g transform="rotate(-16)">
<defs>
  <linearGradient id="steel" x2="85%" y2="65%"><stop stop-color="#696865"/><stop offset=".48" stop-color="#363634"/><stop offset="1" stop-color="#121211"/></linearGradient>
  <radialGradient id="glass" cx=".32" cy=".25" r=".78"><stop stop-color="#fff9e2" stop-opacity=".24"/><stop offset=".45" stop-color="#111" stop-opacity=".1"/><stop offset=".83" stop-color="#090908" stop-opacity=".82"/><stop offset=".96" stop-color="#473b2b" stop-opacity=".64"/><stop offset="1" stop-color="#100e0b"/></radialGradient>
  <path id="arc" d="M-145 0a145 145 0 1 1 290 0a145 145 0 1 1-290 0"/>
  <clipPath id="rim"><circle r="111"/></clipPath>
</defs>
<circle r="183" fill="url(#steel)" stroke="#080807" stroke-width="5"/>
<circle r="178" fill="#191918" stroke="#73716c"/>
${engravings}
<circle r="161" fill="none" stroke="#080807" stroke-width="3"/>
<text fill="#efece3" font-family="Mono" font-size="12" letter-spacing="3"><textPath href="#arc" startOffset="25%" text-anchor="middle">LINSANG   •   SITEFORGE   1 : 1.7   /   35</textPath><textPath href="#arc" startOffset="75%" text-anchor="middle">TWARGA AI LABS   •   Nº 0001</textPath></text>
<circle cx="-149" r="5" fill="#E84C22"/><circle cx="149" r="3" fill="#dedcd3"/>
<circle r="134" fill="#080807" stroke="#484641"/>
${[131, 127, 123, 119, 115].map((r) => `<circle r="${r}" stroke="url(#steel)" fill="none" stroke-width="2"/>`).join('')}
<g clip-path="url(#rim)">${blades}</g>
<circle r="111" fill="url(#glass)"/><path fill="#fff8de" opacity=".16" d="M-95 -20Q-79 -93 6 -98L-20 -73Q-66 -61 -95 -20"/>
<path fill="#e84c22" opacity=".56" d="M42 95Q90 62 100 12Q94 73 42 95"/>
</g></svg></div>`;

export const PREVIEW_SITEFORGE_HTML = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Linsang 1.0 · Twarga AI Labs</title>
<style>
@font-face{font-family:'Instrument Serif';src:url(${display})}
@font-face{font-family:'Instrument Serif';font-style:italic;src:url(${italic})}
@font-face{font-family:Geist;src:url(${ui})}
@font-face{font-family:Mono;src:url(${mono})}
*{box-sizing:border-box}
html,body{background:#f5f2eb;color:#131311;scrollbar-width:none;font:14px Geist,sans-serif;font-variant-numeric:tabular-nums}
body{margin:0;padding:0 5.5vw;min-height:100vh}
nav,footer,section,.stats,strong,.cta{display:flex;align-items:center;gap:3vw}
nav,section,footer,.stats{border-bottom:1px solid #17161135;padding:2.3vw 0}
a{color:inherit;text-decoration:none}
nav,footer{font-size:clamp(11px,1.35vw,16px)}
strong{font-size:clamp(18px,2.3vw,28px);font-weight:400;gap:.7vw;letter-spacing:-.055em;margin-right:auto}
strong svg{width:1.16em}
.hero{display:grid;grid-template-columns:52% 48%;align-items:center;padding:5.5vw 0 6vw}
h1,h2,b{font:400 8.8vw/.94 'Instrument Serif';letter-spacing:-.04em;margin:2vw 0}
em{color:#c83b14}
small{font:clamp(9px,1.12vw,14px) Mono;letter-spacing:.08em;text-transform:uppercase}
.hero small:before{content:"";display:inline-block;background:#e84c22;width:.68em;height:.68em;margin-right:1em}
p{font-size:clamp(12px,1.65vw,20px);line-height:1.55;color:#544f47;max-width:37ch;margin:0}
.cta{width:fit-content;background:#161614;color:#fff;padding:1.25vw 1.9vw;margin-top:2.7vw;font-size:clamp(12px,1.4vw,17px);border-radius:4px}
.cta:hover{background:#c83b14}
.optic{width:94%;justify-self:center;aspect-ratio:1;border-radius:50%;background:repeating-conic-gradient(#111 0 .42deg,#666 .55deg,#222 .8deg,#111 1.2deg);box-shadow:inset 0 0 1vw .3vw #000,0 .4vw .4vw #0007,1.8vw 3vw 3vw -1vw #2e211778,0 0 0 .2vw #252421}
.optic svg{display:block;width:100%}
.stats{border-top:1px solid #17161135;gap:0;padding:3.2vw 0}
.stats div{flex:1;padding-left:4vw;border-left:1px solid #17161135}
.stats div:first-child{padding:0;border:none}
b{font-size:4.4vw;display:block;margin:0 0 1vw}
section,footer{justify-content:space-between}
section p{width:55%}h2{font-size:3.6vw}
@media(min-width:541px) and (min-aspect-ratio: 17/10){
nav{padding:1.6vw 0}.hero{padding:3.4vw 0}.optic{width:86%}h1{font-size:7.8vw}.cta{margin-top:2vw}
}
@media(max-width:540px){nav{padding:17px 0}.hero{grid-template-columns:1fr;gap:32px;padding:32px 0}h1{font-size:15vw;margin:15px 0}p{font-size:14px}.cta{padding:12px 16px;margin-top:18px}.optic{width:74%}b{font-size:6vw}section{display:block;padding:18px 0}h2{font-size:28px}section p{width:100%}.stats{padding:24px 0}nav a:first-of-type{display:none}}
</style></head><body>
<nav id="blk_nav_01"><strong><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="#131311">
  <g fill="none" stroke="#131311" stroke-width="7">
    <path transform="rotate(0 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
    <path transform="rotate(120 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
    <path transform="rotate(240 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
  </g>
  <path fill-rule="evenodd" d="M32 11a21 21 0 1 1 0 42 21 21 0 1 1 0-42Zm0 2Q17 32 32 51q15-19 0-38Z"/>
  <circle cx="32" cy="4" r="4" fill="#E84C22"/>
</svg>Linsang</strong><a href="#blk_body_01">Overview</a><a href="#blk_site_01">Lenses</a><a href="#blk_bench_01">Benchmarks ↗</a></nav>
<div class="hero" id="blk_hero_01"><div>
<small>Twarga AI Labs &nbsp; / &nbsp; V1.0</small>
<h1>One body.<br><em>Three lenses.</em></h1>
<p>Build a site, reconcile an invoice, or write a post. One local model runs all three offline.</p>
<a class="cta" href="#blk_body_01">Explore lenses <span>↘</span></a></div>
${optic}</div>
<div class="stats" id="blk_metrics_01"><div><b>1.05 GB</b><small>Base model</small></div><div><b>18.35 tok/s</b><small>CPU decode</small></div><div><b>30.7 MiB</b><small>Per lens</small></div></div>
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
    theme: { ramp: 'obsidian', mode: 'light', accent_hex: '#C83B14', font_pairing: 'editorial' },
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
      text: 'On a no-GPU i7-10610U laptop, PrefixFreeze reduced SiteForge system-prompt prefill from 6.29 s to 1.96 s (3.21x faster).',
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
