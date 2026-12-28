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
    raw = false;
    matched = -1;
    rawText = DOCVAULT_SAMPLES[kind];
    extractedSource = rawText;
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
      extractedSource = rawText;
      csvText = '';
      const csvRes = (await api.docExtract(rawText.trim(), 'csv')) as { csv?: string };
      csvText = csvRes.csv || '';
    } catch (err) {
      statusError = 'Extraction failed';
    } finally {
      busy = false;
    }
  }

  const samples = [
    ['invoice', 'Invoice'],
    ['receipt', 'POS Receipt'],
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
          (doc.doc_type === 'invoice' ? subtotal - doc.discount_cents : subtotal + doc.tip_cents),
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
  let extractedSource = $state(DOCVAULT_SAMPLES.invoice);
  let raw = $state(false),
    matched = $state(-1);
  const money = (cents: number) => (cents / 100).toFixed(2);
  let total = $derived(
    doc.doc_type === 'contract_summary' ? doc.contract_value_cents : doc.total_cents,
  );
  let heading = $derived(
    doc.doc_type === 'invoice'
      ? doc.vendor_name
      : doc.doc_type === 'receipt'
        ? doc.merchant_name
        : doc.title,
  );
  let source = $derived(extractedSource.split('\n'));
  let indices = $derived(
    lines.map((item) =>
      source.findIndex(
        (line) => line.includes(item.description) && line.includes(money(item.line_total_cents)),
      ),
    ),
  );
</script>
<div class="desk">
  <section>
    <div class="row">
      <div class="tabs">{#each samples as [id,name]}<button disabled={busy} aria-pressed={activeSample===id} onclick={()=>pickSample(id)}>{name}</button>{/each}</div>
      <button aria-pressed={raw} disabled={busy} onclick={()=>raw=!raw}>Raw</button>
    </div>
    {#if raw}
      <textarea aria-label="Raw document" class="field mono" disabled={busy} bind:value={rawText}></textarea>
      <button class="solid" disabled={busy||!rawText.trim()} onclick={async()=>{await extract();if(!statusError)raw=false}}>Extract fields</button>
      {#if statusError}<p role="alert">{statusError}</p>{/if}
    {:else}
      <div class={["paper",{receipt:activeSample==='receipt'}]}>
        <div class="row">DOC / {activeSample.toUpperCase()} <i></i></div>
        <h2>{source[0]?.split(' :: ')[0]}</h2>
        {#each source as line,i}
          {const item = $derived(indices.indexOf(i))}
          {#if item!==-1}
            <button class={{lit:matched===item}} onpointerenter={()=>matched=item} onpointerleave={()=>matched=-1}
              onfocus={()=>matched=item} onblur={()=>matched=-1} onclick={()=>matched=item}>{line}</button>
          {:else if i || line.includes(' :: ')}
            <div class={{sum:line.startsWith('Total')}}>{i?line:line.split(' :: ')[1]}</div>
          {/if}
        {/each}
      </div>
    {/if}
  </section>
  <article>
    <div class="row"><span class="label">DocVault / {doc.doc_type==='contract_summary'?'Contract value':'Total due'}</span><small>50mm</small></div>
    <h1>{total===null?'—':(doc.currency==='USD'?'$':'')+money(total)} <small>{doc.currency??''}</small></h1>
    <p>{heading}</p>
    {#if doc.doc_type!=='contract_summary'}
      <div class={["proof mono",{valid:balanced&&verified===lines.length}]}>
        {lines.map(l=>money(l.line_total_cents)).join(' + ')} + {money(doc.tax_cents)}
        {doc.doc_type==='invoice'?' − '+money(doc.discount_cents):' + '+money(doc.tip_cents)}
        {drift?'≠':'='} {money(doc.total_cents)} · {drift}¢ drift
        {#if !balanced||verified!==lines.length} · Check line items{/if}
      </div>
    {:else}
      <div class="proof mono">{doc.effective_date} → {doc.expiration_date??'Open'} · {doc.auto_renew?'Auto-renew':'No auto-renew'}</div>
    {/if}
    <div class="row formats">
      <div class="tabs">{#each ['table','json','csv'] as mode}<button aria-pressed={viewMode===mode} onclick={()=>viewMode=mode as typeof viewMode}>{mode==='table'?'Table':mode.toUpperCase()}</button>{/each}</div>
      <button onclick={exportCsv}><Download size={14}/> Export CSV</button>
    </div>
    {#if viewMode!=='table'}<pre>{viewMode==='json'?JSON.stringify(doc,null,2):displayCsv}</pre>
    {:else if doc.doc_type==='contract_summary'}
      {#each [['Parties',doc.parties.join(' · ')],['Law',doc.governing_law],['Obligations',doc.key_obligations.join(' · ')]] as pair}
        <div class="row entry"><small>{pair[0]}</small>{pair[1]}</div>
      {/each}
    {:else}
      <table>
        <thead><tr><th>Item</th><th>Qty</th><th>Unit</th><th>Amount</th></tr></thead>
        <tbody>
          {#each lines as line,i}
            <tr class={{lit:matched===i}} onpointerenter={()=>matched=i} onpointerleave={()=>matched=-1}>
              <td><button onfocus={()=>matched=i} onblur={()=>matched=-1} onclick={()=>matched=i}>{line.description}</button></td>
              <td>{fmtQty(line.quantity_milli)}</td><td>{money(line.unit_price_cents)}</td><td>{money(line.line_total_cents)}</td>
            </tr>
          {/each}
          <tr><td colspan="3">Subtotal</td><td>{money(doc.doc_type==='invoice'?doc.subtotal_cents:subtotal)}</td></tr>
          <tr><td colspan="3">Tax</td><td>{money(doc.tax_cents)}</td></tr>
          <tr><td colspan="3">{doc.doc_type==='invoice'?'Discount':'Tip'}</td><td>{money(doc.doc_type==='invoice'?doc.discount_cents:doc.tip_cents)}</td></tr>
          <tr><td colspan="3">Total</td><td>{money(doc.total_cents)}</td></tr>
        </tbody>
      </table>
      <p class="muted">{doc.doc_type==='invoice'?doc.invoice_number+' · '+doc.invoice_date+' · '+(doc.payment_terms??''):doc.receipt_date+' · '+(doc.payment_method??'')}</p>
    {/if}
  </article>
</div>
<style>
  .desk {
    display: grid;
    grid-template-columns: 44% 56%;
    min-height: 100%;
  }
  section {
    background: var(--stage);
    padding: 4vh 3vw;
  }
  .paper,
  textarea {
    margin: 4vh auto 20px;
    display: block;
    min-height: 56vh;
  }
  .paper {
    background: #f5f2eb;
    color: #25221d;
    padding: 8%;
    font: clamp(11px, 1vw, 14px)/2 var(--mono);
    box-shadow: 0 14px 35px #0003;
    overflow-wrap: anywhere;
  }
  .receipt {
    max-width: 340px;
  }
  .paper .row {
    border-bottom: 1px dashed #17141066;
    padding-bottom: 16px;
  }
  i {
    width: 76px;
    height: 24px;
    background: repeating-linear-gradient(
      90deg,
      #222 0 1px,
      transparent 1px 3px,
      #222 3px 6px,
      transparent 6px 7px
    );
  }
  h2 {
    margin: 32px 0 18px;
    font-size: 36px;
  }
  .sum {
    margin: 16px 0;
    border-top: 1px dashed #17141066;
    padding-top: 16px;
    font-weight: 500;
  }
  .paper button,
  td button {
    padding: 0;
    color: inherit;
    font: inherit;
    white-space: normal;
    text-align: left;
    justify-content: start;
    width: 100%;
    border-radius: 0;
  }
  .paper button:hover,
  .lit {
    background: #e84c222b;
    color: inherit;
    box-shadow: -3px 0 var(--accent);
  }
  article {
    padding: 7vh 5vw;
  }
  h1 {
    font-size: 56px;
    line-height: 1;
    margin: 28px 0 8px;
  }
  .proof {
    margin: 26px 0 36px;
    padding: 15px 0;
    border-block: 1px solid var(--line);
    font-size: 13px;
  }
  .valid {
    color: var(--proof);
  }
  .formats {
    margin-bottom: 16px;
    flex-wrap: wrap;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    text-align: right;
    font: 12px var(--mono);
    margin-bottom: 22px;
  }
  th,
  td,
  .entry {
    padding: 14px 6px;
    border-bottom: 1px solid var(--line);
  }
  th {
    color: var(--muted);
    font-weight: 400;
  }
  :is(th, td):first-child {
    font-family: Geist;
    text-align: left;
  }
  tbody tr:last-child {
    font-size: 16px;
  }
  @media (max-width: 800px) {
    .desk {
      display: block;
    }
    .paper {
      min-height: 0;
      margin: 18px auto 0;
    }
    article {
      padding: 32px 5%;
    }
  }
</style>
