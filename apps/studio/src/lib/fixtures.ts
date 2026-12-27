import type {
  CartridgeMeta,
  InvoiceDoc,
  KbQueryResponse,
  RouteResponse,
  SiteForgeResponse,
  TelemetryResponse,
} from './types';

export const CARTRIDGE_CATALOG: CartridgeMeta[] = [
  { id: 'siteforge', kind: 'skill', size: '31 MB', lens: 'siteforge' },
  { id: 'docvault', kind: 'skill', size: '31 MB', lens: 'docvault' },
  { id: 'humanvoice', kind: 'tone', size: '31 MB', lens: 'humanvoice' },
  { id: 'route-probe', kind: 'judge', size: '21 KB' },
  { id: 'linsang-docs', kind: 'kb', size: '91 KB', lens: 'knowledge' },
];

export const PREVIEW_TELEMETRY: TelemetryResponse = {
  rss_mib: 1433,
  hwm_mib: 1433,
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
    tokenjump_pct: 31.1,
    ttft_ms: 3934,
    total_ms: 20758,
    tok_per_sec: 13.9,
    prefix_freeze_hit: true,
  },
  switch_ms: 1956,
};

export const SITEFORGE_PRESETS = [
  {
    label: 'Offline CAD',
    prompt:
      'Build a quiet landing page for an offline CAD viewer aimed at architects. Dark graphite ramp, split hero, workflow steps, and minimal footer.',
  },
  {
    label: 'Bakery guide',
    prompt:
      'Build a warm editorial landing page for a sourdough bakery guide aimed at home bakers with pricing tiers and FAQ.',
  },
  {
    label: 'Weather log',
    prompt:
      'Build a clean product page for a local mountain weather station logger with metric strip and architecture overview.',
  },
];

export const PREVIEW_SITEFORGE_HTML = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>DraftingBench — Offline CAD Viewer</title>
<style>
  * { box-sizing: border-box; }
  body {
    margin: 0;
    background: #141415;
    color: #EDEDED;
    font-family: "IBM Plex Sans", Inter, system-ui, sans-serif;
    line-height: 1.5;
  }
  .wrap { max-width: 960px; margin: 0 auto; padding: 0 28px; }
  nav {
    height: 60px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid rgba(237,237,237,0.08);
    font-size: 13px;
  }
  .brand { font-weight: 500; font-size: 15px; letter-spacing: -0.01em; }
  .links { display: flex; gap: 20px; color: #A1A1A6; }
  .nav-cta {
    padding: 7px 14px;
    border-radius: 8px;
    background: #232325;
    border: 1px solid rgba(237,237,237,0.12);
    color: #EDEDED;
    text-decoration: none;
  }
  .hero {
    display: grid;
    grid-template-columns: 1.05fr 0.95fr;
    gap: 36px;
    align-items: center;
    padding: 56px 0 48px;
  }
  .eyebrow { font-size: 12px; color: #85858B; margin-bottom: 12px; font-family: ui-monospace, monospace; }
  h1 {
    margin: 0 0 16px;
    font-size: 40px;
    line-height: 1.08;
    font-weight: 500;
    letter-spacing: -0.02em;
  }
  p.lead { margin: 0 0 24px; color: #A1A1A6; font-size: 16px; max-width: 420px; }
  .actions { display: flex; gap: 12px; }
  .btn-p {
    padding: 10px 18px;
    border-radius: 8px;
    background: #D9643A;
    color: #111110;
    font-weight: 500;
    font-size: 14px;
    text-decoration: none;
  }
  .btn-s {
    padding: 10px 18px;
    border-radius: 8px;
    border: 1px solid rgba(237,237,237,0.14);
    color: #EDEDED;
    font-size: 14px;
    text-decoration: none;
  }
  .terminal {
    background: #19191B;
    border: 1px solid rgba(237,237,237,0.08);
    border-radius: 12px;
    padding: 20px;
    font-family: ui-monospace, monospace;
    font-size: 12px;
    color: #A1A1A6;
  }
  .term-head { color: #EDEDED; font-weight: 500; margin-bottom: 12px; }
  .term-line { padding: 3px 0; }
  .ok { color: #4CC38A; }
  .metrics {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
    margin-top: 16px;
    padding-top: 16px;
    border-top: 1px solid rgba(237,237,237,0.08);
  }
  .m-val { font-size: 18px; font-weight: 500; color: #EDEDED; font-variant-numeric: tabular-nums; }
  .m-lbl { font-size: 11px; color: #85858B; margin-top: 2px; }
  .steps {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16px;
    padding: 28px 0 44px;
    border-top: 1px solid rgba(237,237,237,0.08);
  }
  .step {
    background: #19191B;
    border: 1px solid rgba(237,237,237,0.08);
    border-radius: 12px;
    padding: 20px;
  }
  .step-num { font-family: ui-monospace, monospace; font-size: 12px; color: #E87D55; margin-bottom: 8px; }
  .step h3 { margin: 0 0 6px; font-size: 15px; font-weight: 500; }
  .step p { margin: 0; font-size: 13px; color: #A1A1A6; }
  footer {
    border-top: 1px solid rgba(237,237,237,0.08);
    padding: 20px 0 32px;
    display: flex;
    justify-content: space-between;
    font-size: 12px;
    color: #85858B;
  }
  @media (max-width: 640px) {
    .hero { grid-template-columns: 1fr; padding: 32px 0; }
    .steps { grid-template-columns: 1fr; }
    h1 { font-size: 30px; }
    .links { display: none; }
  }
</style>
</head>
<body>
  <div class="wrap">
    <nav>
      <div class="brand">DraftingBench</div>
      <div class="links"><span>Overview</span><span>Workflow</span><span>License</span></div>
      <a class="nav-cta" href="#steps">Download</a>
    </nav>
    <section class="hero">
      <div>
        <div class="eyebrow">DraftingBench · Built for architects</div>
        <h1>Inspect CAD drawings without a cloud account</h1>
        <p class="lead">Open DWG and DXF sheets directly from disk on a standard laptop. Zero background sync, zero subscription gates.</p>
        <div class="actions">
          <a class="btn-p" href="#steps">Open sample sheet</a>
          <a class="btn-s" href="#steps">Read docs</a>
        </div>
      </div>
      <div class="terminal">
        <div class="term-head">DraftingBench status</div>
        <div class="term-line">$ draftingbench verify --strict</div>
        <div class="term-line ok">ok: 14 layers indexed cleanly</div>
        <div class="term-line">mode: air-gapped local read</div>
        <div class="metrics">
          <div><div class="m-val">38 ms</div><div class="m-lbl">Cold launch</div></div>
          <div><div class="m-val">62 MB</div><div class="m-lbl">Resident RAM</div></div>
          <div><div class="m-val">100%</div><div class="m-lbl">Offline</div></div>
        </div>
      </div>
    </section>
    <section class="steps" id="steps">
      <div class="step"><div class="step-num">01</div><h3>Open from disk</h3><p>Memory-mapped vector parsing opens large floorplans smoothly on integrated graphics.</p></div>
      <div class="step"><div class="step-num">02</div><h3>Measure accurately</h3><p>Snap directly to structural grid intersections with millimeter precision.</p></div>
      <div class="step"><div class="step-num">03</div><h3>Export clean sheets</h3><p>Render archival PDF callouts with embedded scale bars and revision tags.</p></div>
    </section>
    <footer><span>DraftingBench · Local-first CAD</span><span>MIT OR Apache-2.0</span></footer>
  </div>
</body>
</html>`;

export const PREVIEW_SITEFORGE: SiteForgeResponse = {
  score: 1.0,
  html: PREVIEW_SITEFORGE_HTML,
  document: {
    schema_version: 1,
    revision: 0,
    lang: 'en',
    page_title: 'DraftingBench — Offline CAD Viewer',
    meta_description: 'Open DWG and DXF drawings locally on a standard laptop.',
    theme: {
      ramp: 'graphite',
      mode: 'dark',
      accent_hex: '#D9643A',
      font_pairing: 'technical',
    },
    blocks: [
      { id: 'blk_nav_01', block: { kind: 'nav_quiet' } },
      { id: 'blk_hero_01', block: { kind: 'hero_split' } },
      { id: 'blk_steps_01', block: { kind: 'workflow_steps' } },
      { id: 'blk_footer_01', block: { kind: 'footer_minimal' } },
    ],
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
  'Running a 1.7B specialist locally on a laptop CPU still feels quieter and faster than waiting on a cloud queue for everyday work';

export const PREVIEW_HUMANVOICE_HISTORY = [
  'Focused tools with strict local checks beat bloated general wrappers every time',
  'Offline software opens in milliseconds and never asks for an API key',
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
