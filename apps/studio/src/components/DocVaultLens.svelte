<script lang="ts">
  import { Download } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { DOCVAULT_SAMPLES, PREVIEW_INVOICE } from '../lib/fixtures';
  import type { ExtractedDocument } from '../lib/types';

  let { live }: { live: boolean } = $props();

  let rawText = $state(DOCVAULT_SAMPLES.invoice);
  let activeSample = $state<'invoice' | 'receipt' | 'contract'>('invoice');
  let viewMode = $state<'table' | 'json' | 'csv'>('table');
  let busy = $state(false);
  let statusError = $state('');
  let doc = $state<ExtractedDocument>(PREVIEW_INVOICE);
  let csvText = $state('');

  function fmtMoney(cents: number | null, currency: string | null): string {
    if (cents === null) return '—';
    const cur = currency || 'USD';
    return `${(cents / 100).toFixed(2)} ${cur}`;
  }

  function fmtQty(milli: number): string {
    const val = milli / 1000;
    return Number.isInteger(val) ? String(val) : val.toFixed(3);
  }

  function buildLocalCsv(d: ExtractedDocument): string {
    if (d.doc_type === 'invoice') {
      const rows = ['description,qty,unit_price,line_total,currency'];
      for (const item of d.line_items) {
        rows.push(
          `"${item.description.replace(/"/g, '""')}",${fmtQty(item.quantity_milli)},${(item.unit_price_cents / 100).toFixed(2)},${(item.line_total_cents / 100).toFixed(2)},${d.currency}`,
        );
      }
      return rows.join('\n');
    }
    if (d.doc_type === 'receipt') {
      const rows = ['description,qty,unit_price,line_total,currency'];
      for (const item of d.items) {
        rows.push(
          `"${item.description.replace(/"/g, '""')}",${fmtQty(item.quantity_milli)},${(item.unit_price_cents / 100).toFixed(2)},${(item.line_total_cents / 100).toFixed(2)},${d.currency}`,
        );
      }
      return rows.join('\n');
    }
    return `title,effective_date,expiration_date,value_cents,governing_law\n"${d.title.replace(/"/g, '""')}",${d.effective_date},${d.expiration_date ?? ''},${d.contract_value_cents ?? ''},"${d.governing_law ?? ''}"`;
  }

  let displayCsv = $derived(csvText || buildLocalCsv(doc));

  function pickSample(kind: 'invoice' | 'receipt' | 'contract'): void {
    activeSample = kind;
    rawText = DOCVAULT_SAMPLES[kind];
    showSample();
  }

  function exportCsv(): void {
    const blob = new Blob([displayCsv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `docvault-${doc.doc_type}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  }

  function showSample() {
    statusError = '';
    if (activeSample === 'receipt') {
      doc = {
        doc_type: 'receipt',
        merchant_name: 'Corner Cafe',
        receipt_date: '2026-11-12',
        currency: 'USD',
        items: [
          {
            description: 'Espresso',
            quantity_milli: 2000,
            unit_price_cents: 375,
            line_total_cents: 750,
          },
          {
            description: 'Almond Croissant',
            quantity_milli: 1000,
            unit_price_cents: 425,
            line_total_cents: 425,
          },
        ],
        tax_cents: 106,
        tip_cents: 200,
        total_cents: 1481,
        payment_method: 'Card',
      };
    } else if (activeSample === 'contract') {
      doc = {
        doc_type: 'contract_summary',
        title: 'Master Maintenance Agreement',
        parties: ['Harborline Instruments Inc.', 'Alpine Sensor Works GmbH'],
        effective_date: '2026-07-01',
        expiration_date: '2027-06-30',
        currency: 'USD',
        contract_value_cents: 4800000,
        auto_renew: false,
        governing_law: 'Delaware',
        key_obligations: [
          'Quarterly calibration',
          '48-hour replacement SLA',
          'Annual firmware audit',
        ],
      };
    } else {
      doc = PREVIEW_INVOICE;
    }
    csvText = '';
  }

  async function extract() {
    if (busy || !rawText.trim()) return;
    statusError = '';
    if (!live) {
      if (rawText !== DOCVAULT_SAMPLES[activeSample])
        statusError = 'Start linsangd to extract custom documents';
      else showSample();
      return;
    }
    busy = true;
    try {
      const jsonRes = (await api.docExtract(rawText.trim(), 'json')) as ExtractedDocument;
      doc = jsonRes;
      csvText = '';
      const csvRes = (await api.docExtract(rawText.trim(), 'csv')) as { csv?: string };
      csvText = csvRes.csv || '';
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Extraction failed';
    } finally {
      busy = false;
    }
  }

  const samples = [
    ['invoice', 'Invoice'],
    ['receipt', 'POS receipt'],
    ['contract', 'Contract'],
  ] as const;
  let lines = $derived(
    doc.doc_type === 'invoice' ? doc.line_items : doc.doc_type === 'receipt' ? doc.items : [],
  );
  let subtotal = $derived(lines.reduce((sum, item) => sum + item.line_total_cents, 0));
  let drift = $derived(
    doc.doc_type === 'contract_summary'
      ? 0
      : doc.total_cents -
          doc.tax_cents -
          (doc.doc_type === 'invoice'
            ? doc.subtotal_cents - doc.discount_cents
            : subtotal + doc.tip_cents),
  );
  let verified = $derived(
    lines.filter(
      (item) =>
        Math.round((item.quantity_milli * item.unit_price_cents) / 1000) === item.line_total_cents,
    ).length,
  );
  let balanced = $derived(
    drift === 0 && (doc.doc_type !== 'invoice' || subtotal === doc.subtotal_cents),
  );
</script>

<div class="desk">
  <header class="toolbar">
    <h1>DocVault</h1>
    <span class="meta">
      50mm · {doc.doc_type === 'contract_summary' ? 'contract' : doc.doc_type}
    </span>
    <div class="spacer"></div>
    <div class="segmented">
      {#each ['table', 'json', 'csv'] as mode}
        <button
          aria-pressed={viewMode === mode}
          onclick={() => (viewMode = mode as typeof viewMode)}
        >
          {mode === 'table' ? 'Table' : mode.toUpperCase()}
        </button>
      {/each}
    </div>
    <button class="btn" onclick={exportCsv}><Download size={14} /> Export CSV</button>
  </header>
  <div class="stats">
    {#if doc.doc_type === 'contract_summary'}
      <div>
        Contract value<strong>{fmtMoney(doc.contract_value_cents, doc.currency)}</strong><span>
          Exact fixed-point cents
        </span>
      </div>
      <div>
        Auto-renewal<strong>{doc.auto_renew ? 'Yes' : 'No'}</strong><span>
          Effective {doc.effective_date}
        </span>
      </div>
      <div>
        Obligations<strong>{doc.key_obligations.length} listed</strong><span>40/40 contracts</span>
      </div>
    {:else}
      <div>
        {doc.doc_type === 'invoice' ? 'Total due' : 'Total paid'}<strong>
          {fmtMoney(doc.total_cents, doc.currency)}
        </strong><span>Exact fixed-point cents</span>
      </div>
      <div>
        Math check<strong class={balanced ? 'ok-line' : 'err-line'}>
          {drift === 0 && !balanced ? 'Check subtotal' : drift + '¢ drift'}
        </strong><span>
          {doc.doc_type === 'invoice' ? 'subtotal + tax - discount' : 'subtotal + tax + tip'}
        </span>
      </div>
      <div>
        Line items<strong>
          {verified === lines.length ? verified : verified + '/' + lines.length} verified
        </strong><span>100/100 invoices · 56/60 receipts</span>
      </div>
    {/if}
  </div>
  <div class="audit">
    <aside>
      <h2>Source document</h2>
      <div class="segmented">
        {#each samples as [id, name]}
          <button disabled={busy} aria-pressed={activeSample === id} onclick={() => pickSample(id)}>
            {name}
          </button>
        {/each}
      </div>
      <textarea class="mono" aria-label="Source document" bind:value={rawText} disabled={busy}
      ></textarea>
      <button class="btn btn-primary" disabled={busy || !rawText.trim()} onclick={extract}>
        {busy ? 'Extracting…' : 'Extract document'}
      </button>
      {#if statusError}<p class="err-line" role="alert">{statusError}</p>{/if}
    </aside>
    <article>
      {#if viewMode !== 'table'}
        <pre>{viewMode === 'json' ? JSON.stringify(doc, null, 2) : displayCsv}</pre>
      {:else if doc.doc_type === 'contract_summary'}
        <h3>{doc.title}</h3>
        <p>{doc.parties.join(' · ')}</p>
        <div class="between">Effective date <span>{doc.effective_date}</span></div>
        <div class="between">Expiration <span>{doc.expiration_date ?? '—'}</span></div>
        <div class="between">Governing law <span>{doc.governing_law ?? '—'}</span></div>
        <h2>Key obligations</h2>
        {#each doc.key_obligations as item}<div class="between">{item}</div>{/each}
      {:else}
        {#if doc.doc_type === 'invoice'}
          <h3>{doc.vendor_name}</h3>
          <p class="mono">
            {doc.invoice_number} · {doc.invoice_date}{doc.due_date ? ' · Due ' + doc.due_date : ''}
          </p>
        {:else}
          <h3>{doc.merchant_name}</h3>
          <p class="mono">{doc.receipt_date} · {doc.payment_method ?? '—'}</p>
        {/if}
        <table>
          <thead><tr><th>Description</th><th>Qty</th><th>Unit price</th><th>Amount</th></tr></thead>
          <tbody>
            {#each lines as item}
              <tr>
                <td>{item.description}</td><td>{fmtQty(item.quantity_milli)}</td><td>
                  {(item.unit_price_cents / 100).toFixed(2)}
                </td><td>{(item.line_total_cents / 100).toFixed(2)}</td>
              </tr>
            {/each}
          </tbody>
          <tfoot>
            <tr>
              <th colspan="3">Subtotal</th><td>
                {((doc.doc_type === 'invoice' ? doc.subtotal_cents : subtotal) / 100).toFixed(2)}
              </td>
            </tr>
            <tr><th colspan="3">Tax</th><td>{(doc.tax_cents / 100).toFixed(2)}</td></tr>
            {#if doc.doc_type === 'invoice'}
              <tr>
                <th colspan="3">Discount</th><td>{(-doc.discount_cents / 100).toFixed(2)}</td>
              </tr>
            {:else}
              <tr><th colspan="3">Tip</th><td>{(doc.tip_cents / 100).toFixed(2)}</td></tr>
            {/if}
            <tr>
              <th colspan="3">Total ({doc.currency})</th><td>
                {(doc.total_cents / 100).toFixed(2)}
              </td>
            </tr>
          </tfoot>
        </table>
      {/if}
    </article>
  </div>
</div>

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    padding: 24px 0;
    border-bottom: 1px solid var(--border);
    color: var(--secondary);
  }
  .stats div {
    padding: 0 28px;
  }
  .stats div + div {
    border-left: 1px solid var(--border);
  }
  strong {
    display: block;
    font-size: 28px;
    letter-spacing: -0.03em;
    margin: 4px 0;
  }
  strong:not(.ok-line, .err-line) {
    color: var(--text-primary);
  }
  .stats span,
  th,
  p {
    font-size: 12px;
    color: var(--muted);
  }
  .audit {
    display: grid;
    grid-template-columns: clamp(320px, 28vw, 420px) minmax(0, 1fr);
    flex: 1;
  }
  aside {
    background: var(--bg-surface);
    border-right: 1px solid var(--border);
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .segmented button {
    flex: 1;
    padding: 0 8px;
  }
  textarea {
    flex: 1;
    min-height: 300px;
    background: none;
    border: 0;
    resize: none;
    color: var(--secondary);
    line-height: 1.85;
    padding: 0;
  }
  article {
    padding: 32px;
    overflow: auto;
  }
  h3 {
    font-size: 20px;
  }
  p {
    margin: 8px 0 32px;
  }
  article h2 {
    margin: 32px 0 8px;
  }
  .between {
    padding: 12px 0;
    border-bottom: 1px solid var(--border);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    text-align: right;
  }
  td,
  th {
    padding: 16px 0 16px 12px;
  }
  thead th:first-child,
  tbody td:first-child {
    text-align: left;
    padding-left: 0;
  }
  tbody tr,
  thead tr {
    border-bottom: 1px solid var(--border);
  }
  tfoot :is(th, td) {
    padding-block: 8px;
  }
  tfoot tr:first-child > * {
    padding-top: 24px;
  }
  tfoot tr:last-child > * {
    border-top: 1px solid var(--edge);
    font-size: 16px;
    color: var(--text-primary);
    padding-top: 16px;
    font-weight: 500;
  }
  @media (max-width: 1060px) {
    article,
    .stats div {
      padding: 16px;
    }
    strong {
      font-size: 22px;
    }
  }
  @media (max-width: 940px) {
    .audit {
      display: block;
    }
  }
  @media (max-width: 600px) {
    .stats {
      grid-template-columns: 1fr;
      padding: 0;
    }
    .stats div {
      border-bottom: 1px solid var(--border);
    }
  }
</style>
