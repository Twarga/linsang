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
        : !result.rendered
          ? []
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
      const terms = query.trim().toLowerCase().split(/\s+/);
      const matches = (PREVIEW_KB_RESPONSE.cards ?? []).filter((card) => {
        const content = [card.article_id, card.section_title, card.text].join(' ').toLowerCase();
        return terms.some((term) => content.includes(term));
      });
      result =
        query.trim() === PREVIEW_KB_RESPONSE.query
          ? PREVIEW_KB_RESPONSE
          : {
              ...PREVIEW_KB_RESPONSE,
              query,
              cards: matches,
              rendered: '',
              token_count: matches.reduce((sum, card) => sum + (card.tokens ?? 0), 0),
            };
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

<div class="desk">
  <header class="toolbar">
    <h1>Knowledge</h1>
    <span class="meta">MicroIndex · offline</span>
  </header>
  <div class="split">
    <main>
      <form
        class="row"
        onsubmit={(e) => {
          e.preventDefault();
          runQuery();
        }}
      >
        <Search size={20} />
        <input
          class="spacer"
          aria-label="Search knowledge"
          placeholder="Search mounted references"
          bind:value={query}
        />
        <span class="meta">{latencyMs.toFixed(1)} ms</span>
        <button class="btn btn-primary" disabled={!query.trim() || busy}>
          {busy ? 'Searching…' : 'Search'}
        </button>
      </form>
      {#if statusError}<p role="alert" class="err-line">{statusError}</p>{/if}
      {#each cards as card, i}
        <article>
          <span class="mono">{String(i + 1).padStart(2, '0')}</span>
          <div>
            <div class="between meta">
              <span>{card.article_id}</span>
              <span>
                {card.score != null ? 'Score ' + card.score.toFixed(2) + ' · ' : ''}{card.tokens ??
                  '—'} tok
              </span>
            </div>
            <h2>{card.section_title ?? card.section}</h2>
            <p>{card.text}</p>
          </div>
        </article>
      {:else}
        <p>No matching citations{live ? '' : ' in the preview index'}</p>
      {/each}
    </main>
    <aside class="aux">
      <section>
        <h2>Evidence token budget</h2>
        <strong>{result.token_count} <span>/ {result.token_budget} tok</span></strong>
        <div class="track"><span style:width={budgetPct + '%'}></span></div>
      </section>
      <section>
        <h2>Mounted index</h2>
        <div class="mono">linsang-docs.lnsg-kb</div>
        <div class="between">Ranking <span>BM25</span></div>
        <div class="between">Memory <span>&lt; 2 MB RAM</span></div>
        <div class="between">Runtime <span>Zero ONNX</span></div>
        <div class="between">Lookup p95 <span>4.64 ms</span></div>
      </section>
    </aside>
  </div>
</div>

<style>
  main {
    padding: 24px clamp(20px, 3vw, 48px);
    overflow: auto;
  }
  form {
    gap: 16px;
    padding: 12px 0 24px;
    color: var(--secondary);
  }
  input {
    min-width: 0;
    font-size: 18px;
    background: none;
    border: none;
    color: var(--text-primary);
  }
  article {
    border-top: 1px solid var(--border);
    padding: 28px 0;
    display: grid;
    grid-template-columns: 24px 1fr;
    gap: 16px;
  }
  article .mono,
  strong span {
    color: var(--muted);
  }
  .meta {
    flex-wrap: wrap;
  }
  .meta span:first-child {
    color: color-mix(in srgb, var(--accent) 78%, var(--secondary));
  }
  article h2 {
    font-size: 18px;
    margin: 8px 0;
  }
  p {
    font-size: 14px;
    line-height: 1.7;
    color: var(--secondary);
    max-width: 66ch;
    overflow-wrap: anywhere;
  }
  strong {
    font-size: 24px;
  }
  strong span {
    font: 14px var(--mono);
  }
  .track {
    margin: 16px 0 4px;
  }
  section .between {
    margin-top: 16px;
    color: var(--muted);
  }
  section .between span {
    color: var(--secondary);
    font: 12px var(--mono);
  }
  @media (max-width: 560px) {
    form {
      gap: 8px;
    }
    input {
      font-size: 14px;
    }
    article {
      gap: 4px;
    }
  }
</style>
