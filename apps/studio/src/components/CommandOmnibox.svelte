<script lang="ts">
  import { BookOpen, Feather, FileSpreadsheet, LayoutTemplate, Search } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_ROUTE_SAMPLES } from '../lib/fixtures';
  import type { LensId, RouteResponse } from '../lib/types';

  let {
    open,
    live,
    onClose,
    onSelectLens,
  }: {
    open: boolean;
    live: boolean;
    onClose: () => void;
    onSelectLens: (lens: LensId) => void;
  } = $props();

  let inputEl = $state<HTMLInputElement | null>(null);
  let query = $state('Write a short tweet about fast offline software');
  let routeResult = $state<RouteResponse | null>(PREVIEW_ROUTE_SAMPLES.humanvoice);
  let checking = $state(false);

  const quickLenses: Array<{ id: LensId; label: string; hint: string; icon: typeof BookOpen }> = [
    { icon: LayoutTemplate, id: 'siteforge', label: 'SiteForge', hint: 'Generate and patch pages' },
    {
      icon: FileSpreadsheet,
      id: 'docvault',
      label: 'DocVault',
      hint: 'Extract invoices, receipts, contracts',
    },
    { icon: Feather, id: 'humanvoice', label: 'HumanVoice', hint: 'Draft a short post' },
    { icon: BookOpen, id: 'knowledge', label: 'Knowledge', hint: 'Search mounted .lnsg-kb packs' },
  ];

  function mapRouteToLens(label: string): LensId {
    if (label.startsWith('siteforge')) return 'siteforge';
    if (label === 'docvault') return 'docvault';
    if (label === 'humanvoice') return 'humanvoice';
    return 'knowledge';
  }

  function guessPreview(text: string): RouteResponse {
    const low = text.toLowerCase();
    if (
      low.includes('docvault') ||
      low.includes('invoice') ||
      low.includes('receipt') ||
      low.includes('contract')
    ) {
      return PREVIEW_ROUTE_SAMPLES.docvault;
    }
    if (low.includes('patch') || low.includes('update ') || low.includes('remove ')) {
      return PREVIEW_ROUTE_SAMPLES.siteforge_patch;
    }
    if (
      low.includes('siteforge') ||
      low.includes('landing') ||
      low.includes('page') ||
      low.includes('website')
    ) {
      return PREVIEW_ROUTE_SAMPLES.siteforge_gen;
    }
    if (low.includes('humanvoice') || low.includes('tweet') || low.includes('post')) {
      return PREVIEW_ROUTE_SAMPLES.humanvoice;
    }
    return PREVIEW_ROUTE_SAMPLES.general;
  }

  let dialog: HTMLDialogElement;
  let submitWhenReady = false;
  let cursor = $state(-1);
  $effect(() => {
    if (open) {
      dialog.showModal();
      inputEl?.select();
      cursor = -1;
    } else dialog.close();
  });
  $effect(() => {
    if (!open) return;
    const text = query.trim();
    submitWhenReady = false;
    let cancelled = false;
    routeResult = text && !live ? guessPreview(text) : null;
    checking = !!text && live;
    if (text && live) {
      api
        .route(text)
        .then((res) => {
          if (!cancelled) routeResult = res;
        })
        .catch(() => {
          if (!cancelled) routeResult = guessPreview(text);
        })
        .finally(() => {
          if (cancelled) return;
          checking = false;
          if (submitWhenReady && open) choose(selected);
        });
    }
    return () => {
      cancelled = true;
    };
  });
  let selected = $derived(
    cursor >= 0
      ? cursor
      : routeResult
        ? quickLenses.findIndex((item) => item.id === mapRouteToLens(routeResult!.label))
        : -1,
  );
  function choose(index: number) {
    if (index < 0) return;
    onSelectLens(quickLenses[index].id);
    onClose();
  }
  function navigate(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = e.key === 'ArrowDown';
      cursor = selected < 0 ? (next ? 0 : 3) : (selected + (next ? 1 : 3)) % 4;
    } else if (e.key === 'Enter') {
      if (checking && selected < 0) submitWhenReady = true;
      else choose(selected);
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-label="Jump or route"
  oncancel={onClose}
  onclick={(e) => e.target === dialog && onClose()}
>
  <div>
    <header class="row">
      <Search size={18} />
      <input
        aria-label="Jump or route"
        placeholder="Jump or route"
        bind:this={inputEl}
        bind:value={query}
        oninput={() => (cursor = -1)}
        onkeydown={navigate}
      />
    </header>
    <section>
      <div class="between meta">
        route_probe · {checking ? 'Checking' : (routeResult?.label ?? 'Ready')}
        <span>{routeResult ? (routeResult.confidence * 100).toFixed(2) + '%' : ''}</span>
      </div>
      <div class="track">
        <span style:width={(routeResult?.confidence ?? 0) * 100 + '%'}></span>
      </div>
    </section>
    <nav>
      {#each quickLenses as lens, i}
        <button class="row" aria-pressed={selected === i} onclick={() => choose(i)}>
          <lens.icon size={16} />{lens.label}<span>{lens.hint}</span>
        </button>
      {/each}
    </nav>
    <footer class="row">
      <kbd class="keycap">↑↓</kbd> Move <kbd class="keycap">↵</kbd> Open
      <kbd class="keycap">Esc</kbd> Close
    </footer>
  </div>
</dialog>

<style>
  dialog,
  dialog * {
    transition: none;
    animation: none;
  }
  header,
  footer {
    padding: 16px 20px;
    color: var(--secondary);
  }
  header {
    border-bottom: 1px solid var(--border);
  }
  input {
    width: 100%;
    background: none;
    border: none;
    font-size: 16px;
    outline: none;
  }
  section {
    padding: 16px 20px 8px;
  }
  .track {
    margin-top: 8px;
  }
  nav {
    padding: 8px;
  }
  button {
    width: 100%;
    height: 44px;
    gap: 12px;
    padding: 0 12px;
  }
  button span {
    margin-left: auto;
    color: var(--muted);
    font-size: 12px;
  }
  button[aria-pressed='true'] {
    background: var(--raised);
    box-shadow: var(--hairline);
  }
  footer {
    border-top: 1px solid var(--border);
    font-size: 12px;
    padding-block: 12px;
  }
  kbd:not(:first-child) {
    margin-left: 12px;
  }
  @media (max-width: 480px) {
    button span {
      display: none;
    }
  }
</style>
