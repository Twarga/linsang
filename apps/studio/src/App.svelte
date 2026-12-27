<script lang="ts">
  import { Menu } from 'lucide-svelte';
  import CommandOmnibox from './components/CommandOmnibox.svelte';
  import DocVaultLens from './components/DocVaultLens.svelte';
  import HumanVoiceLens from './components/HumanVoiceLens.svelte';
  import KnowledgeLens from './components/KnowledgeLens.svelte';
  import PacksModal from './components/PacksModal.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import SiteForgeLens from './components/SiteForgeLens.svelte';
  import TelemetryBar from './components/TelemetryBar.svelte';
  import { api, isTauriRuntime } from './lib/api';
  import { PREVIEW_TELEMETRY } from './lib/fixtures';
  import type { LensId, TelemetryResponse, ThemeMode } from './lib/types';

  const initialParams =
    typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const initialView = initialParams.get('view');
  const initialTheme = initialParams.get('theme');

  let activeLens = $state<LensId>(
    initialView === 'docvault' ||
      initialView === 'humanvoice' ||
      initialView === 'knowledge' ||
      initialView === 'siteforge'
      ? initialView
      : 'siteforge',
  );
  let theme = $state<ThemeMode>(initialTheme === 'light' ? 'light' : 'dark');
  let omniboxOpen = $state(initialView === 'omnibox');
  let packsOpen = $state(false);
  let mobileMenuOpen = $state(false);
  let live = $state(false);
  let telemetry = $state<TelemetryResponse>(PREVIEW_TELEMETRY);
  let activePacks = $state<string[]>(PREVIEW_TELEMETRY.active_packs);

  $effect(() => {
    document.documentElement.dataset.theme = theme;
  });

  async function refreshDaemon(): Promise<void> {
    try {
      await api.health();
      const [t, p] = await Promise.all([api.telemetry(), api.packs()]);
      live = true;
      telemetry = t;
      activePacks = p.packs;
    } catch {
      live = false;
      telemetry = PREVIEW_TELEMETRY;
      activePacks = PREVIEW_TELEMETRY.active_packs;
    }
  }

  $effect(() => {
    refreshDaemon();
    const timer = setInterval(refreshDaemon, 5000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.altKey && e.code === 'Space') || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k')) {
        e.preventDefault();
        omniboxOpen = !omniboxOpen;
      } else if (e.key === 'Escape') {
        omniboxOpen = false;
        packsOpen = false;
        mobileMenuOpen = false;
      }
    };
    window.addEventListener('keydown', onKeyDown);

    let unlisten: (() => void) | undefined;
    if (isTauriRuntime()) {
      import('@tauri-apps/api/event').then(({ listen }) => {
        listen('linsang:summon', () => {
          omniboxOpen = true;
        }).then((fn) => {
          unlisten = fn;
        });
      });
    }

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      unlisten?.();
    };
  });

  function selectLens(lens: LensId): void {
    activeLens = lens;
    mobileMenuOpen = false;
  }

  function toggleTheme(): void {
    theme = theme === 'dark' ? 'light' : 'dark';
  }
</script>

<div class="app-shell">
  <div class="body-row">
    <Sidebar
      {activeLens}
      {theme}
      {activePacks}
      {telemetry}
      openMobile={mobileMenuOpen}
      onSelectLens={selectLens}
      onOpenOmnibox={() => {
        omniboxOpen = true;
        mobileMenuOpen = false;
      }}
      onOpenPacks={() => {
        packsOpen = true;
        mobileMenuOpen = false;
      }}
      onToggleTheme={toggleTheme}
    />

    <main class="main-pane">
      <div class="mobile-bar">
        <button
          type="button"
          class="btn btn-compact icon-btn"
          onclick={() => (mobileMenuOpen = !mobileMenuOpen)}
          aria-label="Toggle navigation"
        >
          <Menu size={16} strokeWidth={1.5} />
        </button>
        <span class="mobile-brand">Linsang Studio</span>
        <button
          type="button"
          class="btn btn-compact"
          onclick={() => (omniboxOpen = true)}
        >
          Route
        </button>
      </div>

      <div class="lens-slot">
        {#if activeLens === 'siteforge'}
          <SiteForgeLens {live} />
        {:else if activeLens === 'docvault'}
          <DocVaultLens {live} />
        {:else if activeLens === 'humanvoice'}
          <HumanVoiceLens {live} />
        {:else}
          <KnowledgeLens {live} />
        {/if}
      </div>
    </main>
  </div>

  <TelemetryBar {live} {telemetry} />

  <CommandOmnibox
    open={omniboxOpen}
    {live}
    onClose={() => (omniboxOpen = false)}
    onSelectLens={selectLens}
  />

  <PacksModal
    open={packsOpen}
    {live}
    onClose={() => (packsOpen = false)}
    onInstalled={refreshDaemon}
  />
</div>

<style>
  .app-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-page);
  }

  .body-row {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .main-pane {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .lens-slot {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .mobile-bar {
    display: none;
    height: 48px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-rail);
    align-items: center;
    justify-content: space-between;
  }

  .mobile-brand {
    font-size: 14px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .icon-btn {
    width: 32px;
    padding: 0;
  }

  @media (max-width: 760px) {
    .mobile-bar {
      display: flex;
    }
  }
</style>
