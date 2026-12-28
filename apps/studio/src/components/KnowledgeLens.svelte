<script lang="ts">
  import { Search, X } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_KB_RESPONSE as sample } from '../lib/fixtures';
  import type { KbQueryResponse } from '../lib/types';
  let { live }: { live: boolean } = $props();
  let query = $state('PrefixFreeze'),
    result = $state<KbQueryResponse>(sample),
    message = $state('');
  let cards = $derived(result.cards ?? result.hits ?? []);
  let terms = $derived(query.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []);
  let pattern = $derived(terms.length ? new RegExp('(' + terms.join('|') + ')', 'giu') : null);
  $effect(() => {
    const value = query.trim(),
      connected = live;
    let stale = false;
    message = '';
    if (!connected || !value) {
      const filtered = (sample.cards ?? []).filter(
        (c) =>
          !terms.length ||
          value.toLowerCase() === 'prefixfreeze' ||
          terms.some((t) => (c.section_title + ' ' + c.text).toLowerCase().includes(t)),
      );
      result = {
        ...sample,
        cards: filtered,
        token_count: filtered.reduce((s, c) => s + (c.tokens ?? 0), 0),
        rendered: '',
      };
      return;
    }
    message = 'Searching…';
    const timer = setTimeout(async () => {
      try {
        const next = await api.kbQuery(value, 450);
        if (!stale) {
          result = next;
          message = '';
        }
      } catch {
        if (!stale) message = 'Search unavailable. Check linsangd.';
      }
    }, 120);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });
</script>
{#snippet highlight(value:string)}
  {#each pattern?value.split(pattern):[value] as part,i}{#if i%2}<mark>{part}</mark>{:else}{part}{/if}{/each}
{/snippet}
<article>
  <div class="row label">MicroIndex / linsang-docs <small>4.64 ms p95</small></div>
  <div class="row search"><Search size={24}/><input aria-label="Search offline references" placeholder="Search offline references" bind:value={query}/><button aria-label="Clear query" onclick={()=>query=''}><X size={18}/></button></div>
  <div class="row mono">{result.token_count} / {result.token_budget} tok <small>{result.token_budget-result.token_count} tok headroom</small></div>
  <div class="meter">
    {#each cards as card,i}<i style:width={(card.tokens??0)/result.token_budget*100+'%'} title={(card.tokens??0)+' tok'} style:opacity={1-i*.22}></i>{/each}
  </div>
  {#if message}<p role="status">{message}</p>
  {:else}
    {#each cards as card,i}
      <section>
        <h2>0{i+1}</h2>
        <div>
          <div class="row"><span class="label">{card.article_id??'Local reference'}</span><small>{card.tokens??'—'} tok</small></div>
          <h2>{@render highlight(card.section_title??card.section??'Excerpt')}</h2>
          <p>{@render highlight(card.text)}</p>
        </div>
      </section>
    {:else}<p>{@render highlight(result.rendered||'No matching passages.')}</p>{/each}
  {/if}
  <small>BM25 · &lt; 2 MB RAM · 0 ONNX</small>
</article>
<style>
  article {
    width: min(820px, 88%);
    margin: 6vh auto;
  }
  .search {
    margin: 14px 0 26px;
    padding: 8px 0 16px;
    border-bottom: 1px solid var(--muted);
    gap: 20px;
  }
  input {
    flex: 1;
    font: 400 clamp(28px, 4vw, 52px) var(--serif);
  }
  .meter {
    display: flex;
    margin: 10px 0 22px;
    height: 8px;
    background: repeating-linear-gradient(110deg, var(--line) 0 2px, transparent 2px 5px);
  }
  i {
    background: var(--accent);
    border-right: 2px solid var(--bg);
  }
  section {
    display: grid;
    grid-template-columns: 10% 1fr;
    padding: 24px 0;
    border-top: 1px solid var(--line);
  }
  section > h2 {
    color: var(--muted);
    font-style: italic;
  }
  div h2 {
    font-size: 30px;
    margin: 8px 0;
  }
  p {
    font-size: 14px;
    line-height: 1.7;
    color: var(--muted);
  }
  mark {
    background: #e84c2226;
    color: var(--ink);
    border-bottom: 1px solid var(--accent);
  }
  @media (max-width: 600px) {
    section {
      grid-template-columns: 14% 1fr;
    }
    h2 {
      font-size: 28px;
    }
  }
</style>
