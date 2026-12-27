<script lang="ts">
  import {
    BookOpen,
    Feather,
    FileSpreadsheet,
    LayoutTemplate,
    Moon,
    Plus,
    Search,
    Sun,
  } from 'lucide-svelte';
  import LinsangLogo from '../lib/LinsangLogo.svelte';
  import { CARTRIDGE_CATALOG } from '../lib/fixtures';
  import type { LensId, ThemeMode } from '../lib/types';

  let {
    activeLens,
    theme,
    activePacks,
    openMobile = false,
    onSelectLens,
    onOpenOmnibox,
    onOpenPacks,
    onToggleTheme,
  }: {
    activeLens: LensId;
    theme: ThemeMode;
    activePacks: string[];
    openMobile?: boolean;
    onSelectLens: (lens: LensId) => void;
    onOpenOmnibox: () => void;
    onOpenPacks: () => void;
    onToggleTheme: () => void;
  } = $props();

  const lensItems: Array<{ id: LensId; label: string }> = [
    { id: 'siteforge', label: 'SiteForge' },
    { id: 'docvault', label: 'DocVault' },
    { id: 'humanvoice', label: 'HumanVoice' },
    { id: 'knowledge', label: 'Knowledge' },
  ];

  function isMounted(id: string): boolean {
    return activePacks.length === 0 || activePacks.includes(id);
  }
</script>

<aside class={['rail', openMobile && 'open']} aria-label="Primary navigation">
  <div class="brand-row">
    <span class="brand-mark">
      <LinsangLogo size={22} />
      <span class="brand-name">Linsang</span>
    </span>
    <span class="version mono">v0.1</span>
  </div>

  <button class="summon-btn" type="button" onclick={onOpenOmnibox}>
    <span class="summon-left">
      <Search size={16} strokeWidth={1.5} />
      <span>Jump or route</span>
    </span>
    <span class="keys" aria-hidden="true">
      <kbd class="keycap">Alt</kbd>
      <kbd class="keycap">Space</kbd>
    </span>
  </button>

  <nav class="nav-group" aria-label="Lenses">
    <div class="section-label">Lenses</div>
    <div class="nav-list">
      {#each lensItems as item (item.id)}
        <button
          type="button"
          class={['nav-row', activeLens === item.id && 'active']}
          onclick={() => onSelectLens(item.id)}
          aria-current={activeLens === item.id ? 'page' : undefined}
        >
          {#if activeLens === item.id}
            <span class="bayonet" aria-hidden="true"></span>
          {/if}
          <span class="icon-slot">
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
          <span class="nav-label">{item.label}</span>
        </button>
      {/each}
    </div>
  </nav>

  <div class="nav-group">
    <div class="section-label">Cartridges</div>
    <div class="pack-list">
      {#each CARTRIDGE_CATALOG as pack (pack.id)}
        <button
          type="button"
          class="pack-row"
          disabled={!pack.lens}
          onclick={() => pack.lens && onSelectLens(pack.lens)}
        >
          <span class="pack-left">
            <span
              class={[
                'dot',
                pack.lens === activeLens && 'dot-active',
                pack.lens !== activeLens && isMounted(pack.id) && 'dot-muted',
              ]}
            ></span>
            <span class="pack-name">{pack.id}</span>
          </span>
          <span class="pack-meta mono">{pack.size}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="rail-footer">
    <button type="button" class="btn btn-compact footer-btn" onclick={onOpenPacks}>
      <Plus size={16} strokeWidth={1.5} />
      <span>Attach .lnsg</span>
    </button>
    <button
      type="button"
      class="btn btn-compact icon-btn"
      onclick={onToggleTheme}
      aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
      title={theme === 'dark' ? 'Light theme' : 'Dark theme'}
    >
      {#if theme === 'dark'}
        <Sun size={16} strokeWidth={1.5} />
      {:else}
        <Moon size={16} strokeWidth={1.5} />
      {/if}
    </button>
  </div>
</aside>

<style>
  .rail {
    width: var(--sidebar-width);
    min-width: var(--sidebar-width);
    height: 100%;
    background: var(--bg-rail);
    border-right: 1px solid var(--border);
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    overflow-y: auto;
  }

  .brand-row {
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 var(--space-1);
  }

  .brand-mark {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--text-primary);
  }

  .brand-name {
    font-size: 16px;
    line-height: 1;
    font-weight: 500;
  }

  .version {
    font-size: 12px;
    color: var(--text-muted);
  }

  .summon-btn {
    height: 36px;
    width: 100%;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    font-size: 13px;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      transform var(--dur-fast) var(--ease-out);
  }

  .summon-btn:active {
    transform: scale(0.98);
  }

  .summon-left {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .keys {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    flex-shrink: 0;
  }

  .nav-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .section-label {
    font-size: 12px;
    line-height: 16px;
    color: var(--text-muted);
    padding: 0 var(--space-2);
    margin-top: var(--space-2);
  }

  .nav-list,
  .pack-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .nav-row {
    position: relative;
    height: 36px;
    width: 100%;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--text-secondary);
    font-size: 14px;
    font-weight: 400;
    text-align: left;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      transform var(--dur-fast) var(--ease-out);
  }

  .nav-row:active {
    transform: scale(0.98);
  }

  .nav-row.active {
    background: var(--bg-raised);
    color: var(--text-primary);
    font-weight: 500;
  }

  .bayonet {
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 2px;
    border-radius: 2px;
    background: var(--accent);
  }

  .icon-slot {
    width: 20px;
    height: 20px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .nav-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pack-row {
    height: 32px;
    width: 100%;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    color: var(--text-secondary);
    font-size: 13px;
    transition: background-color var(--dur-fast) var(--ease-out);
  }

  .pack-row:disabled {
    cursor: default;
  }

  .pack-left {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .pack-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pack-meta {
    font-size: 12px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 9999px;
    background: var(--border-strong);
    flex-shrink: 0;
  }

  .dot-active {
    background: var(--accent);
  }

  .dot-muted {
    background: var(--text-muted);
  }

  .rail-footer {
    margin-top: auto;
    padding-top: var(--space-4);
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .footer-btn {
    flex: 1;
    justify-content: flex-start;
  }

  .icon-btn {
    width: 32px;
    padding: 0;
    flex-shrink: 0;
  }

  @media (hover: hover) and (pointer: fine) {
    .summon-btn:hover {
      background: var(--bg-raised);
      border-color: var(--border-strong);
    }

    .nav-row:hover:not(.active),
    .pack-row:hover:not(:disabled) {
      background: var(--bg-raised);
      color: var(--text-primary);
    }
  }

  @media (max-width: 760px) {
    .rail {
      display: none;
      position: fixed;
      left: 0;
      top: 0;
      bottom: var(--telemetry-height);
      z-index: 40;
      height: auto;
      box-shadow: var(--shadow-float);
    }

    .rail.open {
      display: flex;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .summon-btn,
    .nav-row,
    .pack-row {
      transition-duration: 0ms;
    }
  }
</style>
