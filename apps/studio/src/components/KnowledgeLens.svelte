<script lang="ts">
  import { Search } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_KB_RESPONSE } from '../lib/fixtures';
  import type { EvidenceCard, KbQueryResponse } from '../lib/types';

  let { live }: { live: boolean } = $props();

  let query = $state('PrefixFreeze disposable cache key');
  let busy = $state(false);
  let latencyMs = $state(4.6);
  let statusError = $state('');
  let result = $state<KbQueryResponse>(PREVIEW_KB_RESPONSE);

  let cards = $derived<EvidenceCard[]>(
    result.cards && result.cards.length > 0
      ? result.cards.slice(0, 3)
      : result.hits && result.hits.length > 0
        ? result.hits.slice(0, 3)
        : [
            {
              article_id: 'linsang-docs',
              section_title: 'Evidence packet',
              text: result.rendered,
              tokens: result.token_count,
            },
          ],
  );

  let budgetPct = $derived(
    Math.min(100, Math.round((result.token_count / Math.max(1, result.token_budget)) * 100)),
  );

  async function runQuery(): Promise<void> {
    if (!query.trim() || busy) return;
    statusError = '';
    if (!live) {
      result = PREVIEW_KB_RESPONSE;
      latencyMs = 4.6;
      return;
    }
    busy = true;
    const t0 = performance.now();
    try {
      const res = await api.kbQuery(query.trim(), 450);
      latencyMs = Math.max(0.1, performance.now() - t0);
      result = res;
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Query failed';
    } finally {
      busy = false;
    }
  }
</script>

<section class="lens">
  <header class="lens-header">
    <div class="title-group">
      <h1>Knowledge</h1>
      <span class="meta mono">linsang-docs.lnsg-kb</span>
    </div>
    <span class="meta mono">{latencyMs.toFixed(1)} ms</span>
  </header>

  <div class="workspace">
    <div class="main-col">
      <form
        class="search-row"
        onsubmit={(e) => {
          e.preventDefault();
          runQuery();
        }}
      >
        <div class="search-box">
          <span class="search-icon"><Search size={16} strokeWidth={1.5} /></span>
          <input
            class="field search-input"
            type="text"
            bind:value={query}
            placeholder="Search offline passages"
            aria-label="Search offline knowledge pack"
          />
        </div>
        <button type="submit" class="btn btn-primary" disabled={busy || !query.trim()}>
          {busy ? 'Searching' : 'Search'}
        </button>
      </form>

      {#if statusError}
        <div class="error-line">{statusError}</div>
      {/if}

      <div class="cards">
        {#each cards as card, i (i)}
          <article class="card evidence-card">
            <div class="card-head">
              <div class="card-title-group">
                <span class="mono article-id">{card.article_id ?? `passage-${i + 1}`}</span>
                <h2>{card.section_title ?? card.section ?? 'Excerpt'}</h2>
              </div>
              {#if card.score !== undefined}
                <span class="mono score">{card.score.toFixed(2)}</span>
              {:else if card.tokens !== undefined}
                <span class="mono score">{card.tokens} tok</span>
              {/if}
            </div>
            <p class="card-text">{card.text}</p>
          </article>
        {/each}
      </div>
    </div>

    <div class="side-col">
      <div class="card budget-card">
        <div class="budget-head">
          <span class="muted-label">Evidence token budget</span>
          <span class="mono budget-val">{result.token_count} / {result.token_budget} tokens</span>
        </div>
        <div class="track" aria-hidden="true">
          <div class="fill" style="width: {budgetPct}%"></div>
        </div>
      </div>

      <div class="card details-card">
        <h2>Pack details</h2>
        <div class="kv-list">
          <div class="kv-row">
            <span class="muted-label">Pack</span>
            <span class="mono kv-val">linsang-docs.lnsg-kb</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Retrieval</span>
            <span class="kv-val">BM25 passage search</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Budget cap</span>
            <span class="mono kv-val">{result.token_budget} tokens</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Lookup</span>
            <span class="mono kv-val">{latencyMs.toFixed(1)} ms</span>
          </div>
        </div>
      </div>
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
    color: var(--text-primary);
  }

  .meta {
    font-size: 12px;
    color: var(--text-muted);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: var(--space-6);
    padding: var(--space-6);
    overflow-y: auto;
    align-content: start;
  }

  .main-col,
  .side-col {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .details-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .kv-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) 0;
    border-bottom: 1px solid var(--border);
    font-size: 13px;
  }

  .kv-row:last-child {
    border-bottom: none;
    padding-bottom: 0;
  }

  .kv-val {
    font-size: 12px;
    color: var(--text-primary);
    text-align: right;
  }

  .search-row {
    display: flex;
    gap: var(--space-2);
  }

  .search-box {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .search-icon {
    position: absolute;
    left: var(--space-3);
    top: 50%;
    transform: translateY(-50%);
    color: var(--text-muted);
    display: inline-flex;
    pointer-events: none;
  }

  .search-input {
    height: 36px;
    padding: 0 var(--space-3) 0 36px;
  }

  .budget-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .budget-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .budget-val {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .track {
    height: 6px;
    width: 100%;
    border-radius: 9999px;
    background: var(--bg-raised);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    background: var(--accent);
    border-radius: 9999px;
  }

  .cards {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .evidence-card {
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .card-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .card-title-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .article-id {
    font-size: 12px;
    color: var(--accent-text);
  }

  .score {
    font-size: 12px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .card-text {
    margin: 0;
    font-size: 14px;
    line-height: 22px;
    color: var(--text-secondary);
    max-width: 68ch;
  }

  .error-line {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--negative);
    color: var(--negative);
    font-size: 12px;
  }

  @media (max-width: 980px) {
    .workspace {
      grid-template-columns: 1fr;
      padding: var(--space-4);
    }
  }

  @media (max-width: 760px) {
    .search-row {
      flex-direction: column;
    }
  }
</style>
