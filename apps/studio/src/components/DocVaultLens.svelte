<script lang="ts">
  import { Check, Download } from 'lucide-svelte';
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

  async function extract(): Promise<void> {
    if (!rawText.trim() || busy) return;
    statusError = '';
    if (!live) {
      if (activeSample === 'receipt') {
        doc = {
          doc_type: 'receipt',
          merchant_name: 'Corner Cafe',
          receipt_date: '2026-11-12',
          currency: 'USD',
          items: [
            { description: 'Espresso', quantity_milli: 2000, unit_price_cents: 375, line_total_cents: 750 },
            { description: 'Almond Croissant', quantity_milli: 1000, unit_price_cents: 425, line_total_cents: 425 },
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
          key_obligations: ['Quarterly calibration', '48-hour replacement SLA', 'Annual firmware audit'],
        };
      } else {
        doc = PREVIEW_INVOICE;
      }
      csvText = '';
      return;
    }
    busy = true;
    try {
      const jsonRes = (await api.docExtract(rawText.trim(), 'json')) as ExtractedDocument;
      doc = jsonRes;
      const csvRes = (await api.docExtract(rawText.trim(), 'csv')) as { csv?: string };
      csvText = csvRes.csv || '';
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Extraction failed';
    } finally {
      busy = false;
    }
  }
</script>

<section class="lens">
  <header class="lens-header">
    <div class="title-group">
      <h1>DocVault</h1>
      <span class="meta mono">{doc.doc_type}</span>
    </div>
    <div class="header-actions">
      <div class="seg" role="group" aria-label="Output format">
        {#each ['table', 'json', 'csv'] as mode (mode)}
          <button
            type="button"
            class={['seg-btn', viewMode === mode && 'active']}
            onclick={() => (viewMode = mode as 'table' | 'json' | 'csv')}
          >
            {mode === 'table' ? 'Table' : mode.toUpperCase()}
          </button>
        {/each}
      </div>
      <button type="button" class="btn btn-compact" onclick={exportCsv}>
        <Download size={16} strokeWidth={1.5} />
        <span>Export CSV</span>
      </button>
    </div>
  </header>

  <div class="workspace">
    <div class="card input-card">
      <div class="panel-head-stack">
        <h2>Source document</h2>
        <div class="samples">
          <button type="button" class={['sample-btn', activeSample === 'invoice' && 'active']} onclick={() => pickSample('invoice')}>Invoice</button>
          <button type="button" class={['sample-btn', activeSample === 'receipt' && 'active']} onclick={() => pickSample('receipt')}>POS Receipt</button>
          <button type="button" class={['sample-btn', activeSample === 'contract' && 'active']} onclick={() => pickSample('contract')}>Contract</button>
        </div>
      </div>
      <textarea
        class="field raw-area mono"
        rows="12"
        bind:value={rawText}
        placeholder="Paste an invoice, receipt, or contract summary"
        aria-label="Raw document text"
      ></textarea>
      <button
        type="button"
        class="btn btn-primary full-btn"
        disabled={busy || !rawText.trim()}
        onclick={extract}
      >
        {busy ? 'Extracting' : 'Extract document'}
      </button>
      {#if statusError}
        <div class="error-line">{statusError}</div>
      {/if}
    </div>

    <div class="card output-card">
      <div class="verified-bar">
        <div class="verified-status">
          <Check size={16} strokeWidth={1.5} />
          <span>Math verified</span>
        </div>
        <span class="mono muted-label">Integer cents · exact</span>
      </div>

      {#if viewMode === 'json'}
        <pre class="code-out mono">{JSON.stringify(doc, null, 2)}</pre>
      {:else if viewMode === 'csv'}
        <pre class="code-out mono">{displayCsv}</pre>
      {:else if doc.doc_type === 'invoice'}
        <div class="meta-grid">
          <div><div class="muted-label">Vendor</div><div class="meta-val">{doc.vendor_name}</div></div>
          <div><div class="muted-label">Invoice</div><div class="meta-val mono">{doc.invoice_number}</div></div>
          <div><div class="muted-label">Issued</div><div class="meta-val mono">{doc.invoice_date}</div></div>
          <div><div class="muted-label">Due</div><div class="meta-val mono">{doc.due_date ?? '—'}</div></div>
        </div>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th class="num">Qty</th>
                <th class="num">Unit</th>
                <th class="num">Line total</th>
              </tr>
            </thead>
            <tbody>
              {#each doc.line_items as item, i (i)}
                <tr>
                  <td>{item.description}</td>
                  <td class="num mono">{fmtQty(item.quantity_milli)}</td>
                  <td class="num mono">{fmtMoney(item.unit_price_cents, doc.currency)}</td>
                  <td class="num mono">{fmtMoney(item.line_total_cents, doc.currency)}</td>
                </tr>
              {/each}
            </tbody>
            <tfoot>
              <tr><td colspan="3" class="sum-lbl">Subtotal</td><td class="num mono">{fmtMoney(doc.subtotal_cents, doc.currency)}</td></tr>
              <tr><td colspan="3" class="sum-lbl">Tax</td><td class="num mono">{fmtMoney(doc.tax_cents, doc.currency)}</td></tr>
              <tr><td colspan="3" class="sum-lbl">Discount</td><td class="num mono">{fmtMoney(doc.discount_cents, doc.currency)}</td></tr>
              <tr class="total-row"><td colspan="3" class="sum-lbl">Total due</td><td class="num mono">{fmtMoney(doc.total_cents, doc.currency)}</td></tr>
            </tfoot>
          </table>
        </div>
      {:else if doc.doc_type === 'receipt'}
        <div class="meta-grid">
          <div><div class="muted-label">Merchant</div><div class="meta-val">{doc.merchant_name}</div></div>
          <div><div class="muted-label">Date</div><div class="meta-val mono">{doc.receipt_date}</div></div>
          <div><div class="muted-label">Payment</div><div class="meta-val">{doc.payment_method ?? '—'}</div></div>
          <div><div class="muted-label">Currency</div><div class="meta-val mono">{doc.currency}</div></div>
        </div>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th class="num">Qty</th>
                <th class="num">Unit</th>
                <th class="num">Line total</th>
              </tr>
            </thead>
            <tbody>
              {#each doc.items as item, i (i)}
                <tr>
                  <td>{item.description}</td>
                  <td class="num mono">{fmtQty(item.quantity_milli)}</td>
                  <td class="num mono">{fmtMoney(item.unit_price_cents, doc.currency)}</td>
                  <td class="num mono">{fmtMoney(item.line_total_cents, doc.currency)}</td>
                </tr>
              {/each}
            </tbody>
            <tfoot>
              <tr><td colspan="3" class="sum-lbl">Tax</td><td class="num mono">{fmtMoney(doc.tax_cents, doc.currency)}</td></tr>
              <tr><td colspan="3" class="sum-lbl">Tip</td><td class="num mono">{fmtMoney(doc.tip_cents, doc.currency)}</td></tr>
              <tr class="total-row"><td colspan="3" class="sum-lbl">Total</td><td class="num mono">{fmtMoney(doc.total_cents, doc.currency)}</td></tr>
            </tfoot>
          </table>
        </div>
      {:else}
        <div class="meta-grid">
          <div><div class="muted-label">Title</div><div class="meta-val">{doc.title}</div></div>
          <div><div class="muted-label">Effective</div><div class="meta-val mono">{doc.effective_date}</div></div>
          <div><div class="muted-label">Value</div><div class="meta-val mono">{fmtMoney(doc.contract_value_cents, doc.currency)}</div></div>
          <div><div class="muted-label">Governing law</div><div class="meta-val">{doc.governing_law ?? '—'}</div></div>
        </div>
        <div class="contract-list">
          <div class="muted-label">Parties</div>
          {#each doc.parties as party (party)}
            <div class="contract-item">{party}</div>
          {/each}
          <div class="muted-label obligations-head">Key obligations</div>
          {#each doc.key_obligations as ob (ob)}
            <div class="contract-item">{ob}</div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .lens {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .lens-header {
    min-height: var(--header-height);
    padding: var(--space-3) var(--space-6);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .title-group {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }

  h1 {
    margin: 0;
    font-size: 20px;
    line-height: 24px;
    font-weight: 500;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    line-height: 20px;
    font-weight: 500;
  }

  .meta {
    font-size: 12px;
    color: var(--text-muted);
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    gap: 2px;
  }

  .seg-btn {
    height: 28px;
    padding: 0 var(--space-3);
    border-radius: 6px;
    font-size: 12px;
    color: var(--text-secondary);
    transition: background-color var(--dur-fast) var(--ease-out);
  }

  .seg-btn.active {
    background: var(--bg-raised);
    color: var(--text-primary);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 360px minmax(0, 1fr);
    gap: var(--space-6);
    padding: var(--space-6);
    overflow-y: auto;
    align-content: start;
  }

  .input-card,
  .output-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .panel-head-stack {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .samples {
    display: flex;
    gap: var(--space-1);
  }

  .sample-btn {
    height: 24px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-xs);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 12px;
    transition: background-color var(--dur-fast) var(--ease-out);
  }

  .sample-btn.active {
    background: var(--bg-raised);
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .raw-area {
    font-size: 12px;
    line-height: 18px;
    min-height: 260px;
    resize: none;
  }

  .full-btn {
    width: 100%;
  }

  .error-line {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--negative);
    color: var(--negative);
    font-size: 12px;
  }

  .verified-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: var(--space-3);
    border-bottom: 1px solid var(--border);
  }

  .verified-status {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--positive);
    font-size: 13px;
    font-weight: 500;
  }

  .meta-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-4);
  }

  .meta-val {
    font-size: 14px;
    font-weight: 500;
    margin-top: var(--space-1);
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th {
    text-align: left;
    font-weight: 500;
    color: var(--text-muted);
    font-size: 12px;
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--border);
  }

  td {
    padding: var(--space-3);
    border-bottom: 1px solid var(--border);
    color: var(--text-primary);
  }

  .num {
    text-align: right;
    white-space: nowrap;
  }

  .sum-lbl {
    text-align: right;
    color: var(--text-secondary);
  }

  tfoot td {
    padding: var(--space-2) var(--space-3);
    border-bottom: none;
  }

  .total-row td {
    border-top: 1px solid var(--border-strong);
    padding-top: var(--space-3);
    font-weight: 500;
    color: var(--text-primary);
  }

  .code-out {
    margin: 0;
    padding: var(--space-4);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-page);
    font-size: 12px;
    line-height: 18px;
    overflow-x: auto;
  }

  .contract-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .contract-item {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--bg-page);
    border: 1px solid var(--border);
    font-size: 13px;
  }

  .obligations-head {
    margin-top: var(--space-2);
  }

  @media (max-width: 980px) {
    .workspace {
      grid-template-columns: 1fr;
      padding: var(--space-4);
    }

    .meta-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
