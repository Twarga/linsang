<script lang="ts">
  import { onMount } from 'svelte';
  import { Search, CornerDownLeft } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_ROUTE_SAMPLES as samples } from '../lib/fixtures';
  import type { LensId } from '../lib/types';
  let {
    live,
    onClose,
    onSelectLens,
  }: { live: boolean; onClose: () => void; onSelectLens: (id: LensId) => void } = $props();
  const labels = Object.keys(samples);
  const lenses: LensId[] = ['siteforge', 'siteforge', 'docvault', 'humanvoice', 'knowledge'];
  const names = ['SiteForge · Generate', 'SiteForge · Patch', 'DocVault', 'HumanVoice', 'MicroIndex'];
  let dialog: HTMLDialogElement;
  let query = $state(''),
    route = $state(samples.general),
    selected = $state(4),
    source = $state('Sample');
  let submitPending = false;
  onMount(() => dialog.showModal());
  $effect(() => {
    const value = query.trim();
    let stale = false;
    submitPending = false;
    if (!live || !value) {
      const index = [
        /site|page|html|landing/i,
        /patch|change|edit|remove|replace|update/i,
        /docvault|receipt|invoice|contract|extract/i,
        /voice|tweet|write|post|draft/i,
      ];
      const match = [2, 3, 1, 0].find((i) => index[i].test(value)) ?? 4;
      route = samples[labels[match]];
      selected = match;
      source = 'Sample';
      return;
    }
    source = 'Routing…';
    api
      .route(value)
      .then((r) => {
        if (stale) return;
        route = r;
        selected = r.index;
        source = 'Live';
        if (submitPending) onSelectLens(lenses[r.index]);
      })
      .catch(() => {
        if (!stale) source = 'Unavailable';
      });
    return () => {
      stale = true;
    };
  });
  function navigate(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.isComposing) {
      if (source === 'Routing…') submitPending = true;
      else onSelectLens(lenses[selected]);
    }
    if (['ArrowUp', 'ArrowDown'].includes(e.key)) {
      e.preventDefault();
      selected = (selected + (e.key === 'ArrowUp' ? 4 : 1)) % 5;
    }
  }
</script>
<dialog bind:this={dialog} oncancel={onClose} aria-label="Route command">
  <div class="row"><Search size={20}/><input aria-label="Command" bind:value={query} onkeydown={navigate} placeholder="What do you want to do?"/><button onclick={onClose}>Esc</button></div>
  <header class="row label">route_probe · {source}<span>Probability</span></header>
  {#each labels as name,i}
    {const pct = $derived(route.probabilities[i]*100)}
    <button class="result mono" aria-pressed={selected===i} onclick={()=>onSelectLens(lenses[i])}>
      {name}<span><i style:width={pct+'%'}></i></span>{pct.toFixed(2)}%
    </button>
  {/each}
  <footer class="row"><small>↑ ↓ Select</small><button onclick={()=>onSelectLens(lenses[selected])}>Open {names[selected]} <CornerDownLeft size={14}/></button></footer>
</dialog>
<style>
  dialog,
  dialog * {
    transition: none !important;
    animation: none !important;
    transform: none !important;
  }
  input {
    flex: 1;
    font-size: 18px;
    padding: 8px;
  }
  header,
  footer {
    border-top: 1px solid var(--line);
    padding-top: 16px;
    margin: 18px 0 8px;
  }
  .result {
    width: 100%;
    display: grid;
    grid-template-columns: 110px 1fr 60px;
    text-align: right;
    padding: 12px 8px;
  }
  .result span {
    background: var(--line);
    height: 5px;
  }
  i {
    background: var(--accent);
    display: block;
    height: 100%;
  }
  footer {
    margin-bottom: 0;
  }
</style>
