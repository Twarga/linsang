<script lang="ts">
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
    typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search)
      : new URLSearchParams();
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
  const lenses = ['siteforge', 'docvault', 'humanvoice', 'knowledge'] as const;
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
      if (
        (e.altKey && e.code === 'Space') ||
        ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k')
      ) {
        e.preventDefault();
        packsOpen = false;
        omniboxOpen = !omniboxOpen;
      } else if (e.key === 'Escape') {
        omniboxOpen = false;
        packsOpen = false;
      } else if (
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        !omniboxOpen &&
        !packsOpen &&
        e.target instanceof HTMLElement &&
        !e.target.isContentEditable &&
        !e.target.closest('input,textarea,select') &&
        /^[1-4]$/.test(e.key)
      ) {
        selectLens(lenses[Number(e.key) - 1]);
      }
    };
    window.addEventListener('keydown', onKeyDown);

    let unlisten: (() => void) | undefined;
    if (isTauriRuntime()) {
      import('@tauri-apps/api/event').then(({ listen }) => {
        listen('linsang:summon', () => {
          packsOpen = false;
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
    omniboxOpen = false;
  }

  function toggleTheme(): void {
    theme = theme === 'dark' ? 'light' : 'dark';
  }
</script>

<div class="studio">
  <Sidebar {activeLens} {theme} {activePacks} {telemetry} onSelectLens={selectLens}
    onOpenOmnibox={() => omniboxOpen=true} onOpenPacks={() => packsOpen=true} onToggleTheme={toggleTheme}/>
  <main>
    {#each lenses as lens}
      <div hidden={lens!==activeLens}>
        {#if lens==='siteforge'}<SiteForgeLens {live}/>
        {:else if lens==='docvault'}<DocVaultLens {live}/>
        {:else if lens==='humanvoice'}<HumanVoiceLens {live}/>
        {:else}<KnowledgeLens {live}/>{/if}
      </div>
    {/each}
  </main>
  <TelemetryBar {live} {telemetry}/>
</div>
{#if omniboxOpen}
  <CommandOmnibox {live} onClose={()=>omniboxOpen=false} onSelectLens={selectLens}/>
{/if}
{#if packsOpen}
  <PacksModal {activePacks} {live} onClose={()=>packsOpen=false} onInstalled={refreshDaemon}/>
{/if}
<style>
  .studio {
    display: grid;
    height: 100dvh;
    grid-template-rows: auto minmax(0, 1fr) 26px;
    grid-template-columns: minmax(0, 1fr);
  }
  main > div {
    height: 100%;
    overflow: auto;
  }
</style>
