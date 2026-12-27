<script lang="ts">
  import {
    BookOpen,
    CornerDownLeft,
    Feather,
    FileSpreadsheet,
    LayoutTemplate,
    Search,
  } from 'lucide-svelte';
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

  const quickLenses: Array<{ id: LensId; label: string; hint: string }> = [
    { id: 'siteforge', label: 'SiteForge', hint: 'Generate and patch pages' },
    { id: 'docvault', label: 'DocVault', hint: 'Extract invoices, receipts, contracts' },
    { id: 'humanvoice', label: 'HumanVoice', hint: 'Draft short posts without slop' },
    { id: 'knowledge', label: 'Knowledge', hint: 'Search mounted .lnsg-kb packs' },
  ];

  $effect(() => {
    if (open) {
      queueMicrotask(() => inputEl?.focus());
    }
  });

  function mapRouteToLens(label: string): LensId {
    if (label.startsWith('siteforge')) return 'siteforge';
    if (label === 'docvault') return 'docvault';
    if (label === 'humanvoice') return 'humanvoice';
    return 'knowledge';
  }

  function guessPreview(text: string): RouteResponse {
    const low = text.toLowerCase();
    if (low.includes('invoice') || low.includes('receipt') || low.includes('contract')) {
      return PREVIEW_ROUTE_SAMPLES.docvault;
    }
    if (low.includes('patch') || low.includes('update ') || low.includes('remove ')) {
      return PREVIEW_ROUTE_SAMPLES.siteforge_patch;
    }
    if (low.includes('landing') || low.includes('page') || low.includes('website')) {
      return PREVIEW_ROUTE_SAMPLES.siteforge_gen;
    }
    if (low.includes('tweet') || low.includes('post')) {
      return PREVIEW_ROUTE_SAMPLES.humanvoice;
    }
    return PREVIEW_ROUTE_SAMPLES.general;
  }

  async function classify(): Promise<void> {
    const text = query.trim();
    if (!text) {
      routeResult = null;
      return;
    }
    if (!live) {
      routeResult = guessPreview(text);
      return;
    }
    checking = true;
    try {
      routeResult = await api.route(text);
    } catch {
      routeResult = guessPreview(text);
    } finally {
      checking = false;
    }
  }

  async function submit(): Promise<void> {
    if (!query.trim()) return;
    await classify();
    if (routeResult) {
      onSelectLens(mapRouteToLens(routeResult.label));
    }
    onClose();
  }
</script>

{#if open}
  <!-- Strictly 0 ms open/close: keyboard-initiated actions never animate. -->
  <div
    class="backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Command and lens router"
    tabindex="-1"
    onclick={(e) => e.target === e.currentTarget && onClose()}
    onkeydown={(e) => e.key === 'Escape' && onClose()}
  >
    <div class="omnibox">
      <div class="input-row">
        <span class="search-icon"><Search size={16} strokeWidth={1.5} /></span>
        <input
          bind:this={inputEl}
          class="omni-input"
          type="text"
          bind:value={query}
          placeholder="Type a task or jump to a lens"
          oninput={classify}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              submit();
            } else if (e.key === 'Escape') {
              onClose();
            }
          }}
        />
        <kbd class="keycap">Esc</kbd>
      </div>

      {#if routeResult}
        <button type="button" class="route-bar" onclick={submit}>
          <span class="route-left">
            <span class="dot"></span>
            <span class="route-name">Route to <span class="mono">{routeResult.label}</span></span>
          </span>
          <span class="route-right">
            <span class="mono conf">{checking ? '…' : `${(routeResult.confidence * 100).toFixed(1)}%`}</span>
            <CornerDownLeft size={16} strokeWidth={1.5} />
          </span>
        </button>
      {/if}

      <div class="jump-list">
        <div class="jump-label">Lenses</div>
        {#each quickLenses as item (item.id)}
          <button
            type="button"
            class="jump-row"
            onclick={() => {
              onSelectLens(item.id);
              onClose();
            }}
          >
            <span class="jump-icon">
              {#if item.id === 'siteforge'}
                <LayoutTemplate size={16} strokeWidth={1.5} />
              {:else if item.id === 'docvault'}
                <FileSpreadsheet size={16} strokeWidth={1.5} />
              {:else if item.id === 'humanvoice'}
                <Feather size={16} strokeWidth={1.5} />
              {:else}
                <BookOpen size={16} strokeWidth={1.5} />
              {/if}
            </span>
            <span class="jump-title">{item.label}</span>
            <span class="jump-hint">{item.hint}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(14, 14, 13, 0.72);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 96px var(--space-4) var(--space-4);
  }

  .omnibox {
    width: 100%;
    max-width: 600px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    box-shadow: var(--shadow-float);
    overflow: hidden;
  }

  .input-row {
    height: 56px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .search-icon {
    color: var(--text-muted);
    display: inline-flex;
  }

  .omni-input {
    flex: 1;
    height: 100%;
    border: none;
    background: transparent;
    color: var(--text-primary);
    font-size: 15px;
    outline: none;
  }

  .omni-input::placeholder {
    color: var(--text-muted);
  }

  .route-bar {
    width: 100%;
    height: 44px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--border);
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--text-primary);
    font-size: 13px;
  }

  .route-left,
  .route-right {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 9999px;
    background: var(--accent);
  }

  .route-name {
    color: var(--text-primary);
  }

  .conf {
    font-size: 12px;
    color: var(--positive);
  }

  .jump-list {
    padding: var(--space-2);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .jump-label {
    font-size: 12px;
    color: var(--text-muted);
    padding: var(--space-1) var(--space-2);
  }

  .jump-row {
    height: 40px;
    width: 100%;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    display: grid;
    grid-template-columns: 20px 120px minmax(0, 1fr);
    align-items: center;
    gap: var(--space-2);
    text-align: left;
    color: var(--text-secondary);
  }

  .jump-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .jump-title {
    font-size: 14px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .jump-hint {
    font-size: 12px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (hover: hover) and (pointer: fine) {
    .jump-row:hover {
      background: var(--bg-raised);
    }
  }
</style>
