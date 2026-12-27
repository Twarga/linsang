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
  import type { LensId, ThemeMode, TelemetryResponse } from '../lib/types';

  let {
    activeLens,
    telemetry,
    theme,
    activePacks,
    openMobile = false,
    onSelectLens,
    onOpenOmnibox,
    onOpenPacks,
    onToggleTheme,
  }: {
    activeLens: LensId;
    telemetry: TelemetryResponse;
    theme: ThemeMode;
    activePacks: string[];
    openMobile?: boolean;
    onSelectLens: (lens: LensId) => void;
    onOpenOmnibox: () => void;
    onOpenPacks: () => void;
    onToggleTheme: () => void;
  } = $props();

  const lenses = [
    ['siteforge', 'SiteForge', '35mm', LayoutTemplate],
    ['docvault', 'DocVault', '50mm', FileSpreadsheet],
    ['humanvoice', 'HumanVoice', '85mm', Feather],
    ['knowledge', 'Knowledge', 'KB', BookOpen],
  ] as const;
  let packs = $derived([
    ...CARTRIDGE_CATALOG.filter((pack) => activePacks.includes(pack.id)),
    ...activePacks
      .filter((id) => !CARTRIDGE_CATALOG.some((pack) => pack.id === id))
      .map((id) => ({ id, size: '—' })),
  ]);
</script>

{#if openMobile}<button
    class="veil"
    aria-label="Close navigation"
    onclick={() => onSelectLens(activeLens)}
  ></button>{/if}
<aside class={{ open: openMobile }}>
  <div class="brand row"><LinsangLogo size={22} /> Linsang <span class="meta">v1.0</span></div>
  <button class="route row" onclick={onOpenOmnibox}>
    <Search size={16} /> Jump or route <span class="spacer"></span><kbd class="keycap">Alt</kbd><kbd
      class="keycap"
    >
      Space
    </kbd>
  </button>
  <nav>
    <h2>Lenses</h2>
    {#each lenses as [id, name, mount, Icon]}
      <button
        class="row"
        aria-current={activeLens === id ? 'page' : undefined}
        onclick={() => onSelectLens(id)}
      >
        <Icon size={16} />{name}<span class="meta">{mount}</span>
      </button>
    {/each}
  </nav>
  <section>
    <h2>Mounted cartridges</h2>
    {#each packs as pack}
      <div class="pack row mono"><i></i>{pack.id}<span class="meta">{pack.size}</span></div>
    {:else}<span class="meta">No cartridges mounted</span>{/each}
  </section>
  <section class="ram">
    <h2>Resident RAM</h2>
    <div class="mono">
      {Math.round(telemetry.rss_mib).toLocaleString('en-US')} <span>/ 1,536 MiB</span>
    </div>
    <div class="track">
      <span style:width={Math.min(100, (telemetry.rss_mib / 1536) * 100) + '%'}></span>
    </div>
    <div class="row meta"><i></i>BLAKE3 sealed</div>
  </section>
  <footer class="row">
    <button class="btn spacer" onclick={onOpenPacks}><Plus size={16} />Attach .lnsg</button>
    <button class="btn" aria-label="Toggle theme" onclick={onToggleTheme}>
      {#if theme === 'dark'}<Sun size={16} />{:else}<Moon size={16} />{/if}
    </button>
  </footer>
</aside>

<style>
  aside {
    flex: 0 0 248px;
    display: flex;
    flex-direction: column;
    background: var(--bg-rail);
    border-right: 1px solid var(--border);
    overflow: auto;
  }
  .brand {
    padding: 20px;
    font-weight: 600;
    font-size: 18px;
  }
  .brand span {
    font-weight: 400;
  }
  .route {
    margin: 0 12px 20px;
    padding: 0 8px;
    height: 36px;
    flex: none;
    font-size: 12px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    color: var(--secondary);
    gap: 4px;
    border-radius: 8px;
  }
  .route :global(svg) {
    margin-right: 4px;
  }
  nav,
  section,
  footer {
    border-top: 1px solid var(--border);
    padding: 20px;
  }
  nav {
    padding: 20px 12px;
  }
  h2 {
    font-size: 12px;
    color: var(--muted);
    margin-bottom: 8px;
  }
  nav h2 {
    padding-left: 8px;
  }
  nav button {
    position: relative;
    height: 36px;
    width: 100%;
    padding: 0 12px;
    gap: 12px;
    margin-top: 4px;
    color: var(--secondary);
    border-radius: 8px;
  }
  nav button[aria-current] {
    background-color: var(--raised);
    background-image: var(--selection);
    box-shadow:
      var(--hairline),
      inset 0 0 0 1px var(--border);
    color: var(--text-primary);
  }
  nav button[aria-current]::before {
    content: '';
    position: absolute;
    left: 0;
    width: 2px;
    height: 16px;
    background: var(--accent);
  }
  nav span,
  .pack span {
    margin-left: auto;
  }
  .pack {
    height: 28px;
    color: var(--secondary);
  }
  i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
  }
  .ram {
    margin-top: auto;
    border: none;
  }
  .ram .mono {
    font-size: 14px;
  }
  .mono span {
    color: var(--muted);
  }
  .track {
    margin: 12px 0;
  }
  footer {
    padding: 16px;
  }
  .veil {
    display: none;
  }
  @media (max-height: 780px) {
    .brand,
    nav,
    section,
    footer {
      padding-block: 12px;
    }
    .route {
      margin-bottom: 12px;
    }
  }
  @media (max-height: 708px) {
    .brand,
    nav,
    section,
    footer {
      padding-block: 8px;
    }
    .route {
      margin-bottom: 8px;
    }
    nav button {
      height: 32px;
      margin-top: 0;
    }
    .track {
      margin: 8px 0;
    }
  }
  @media (max-width: 760px) {
    aside {
      display: none;
    }
    aside.open,
    .veil {
      display: flex;
      position: fixed;
      inset: 0;
      z-index: 3;
      width: 248px;
    }
    .veil {
      width: 100%;
      background: #0008;
      z-index: 2;
    }
  }
</style>
