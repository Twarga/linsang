<script lang="ts">
  import { Sun, Moon, Layers, Command } from 'lucide-svelte';
  import LinsangLogo from '../lib/LinsangLogo.svelte';
  import type { LensId, ThemeMode, TelemetryResponse } from '../lib/types';
  let {
    activeLens,
    theme,
    activePacks,
    telemetry,
    onSelectLens,
    onOpenOmnibox,
    onOpenPacks,
    onToggleTheme,
  }: {
    activeLens: LensId;
    theme: ThemeMode;
    activePacks: string[];
    telemetry: TelemetryResponse;
    onSelectLens: (id: LensId) => void;
    onOpenOmnibox: () => void;
    onOpenPacks: () => void;
    onToggleTheme: () => void;
  } = $props();
  const mounts = [
    ['siteforge', 'SiteForge', '35'],
    ['docvault', 'DocVault', '50'],
    ['humanvoice', 'HumanVoice', '85'],
    ['knowledge', 'MicroIndex', 'KB'],
  ] as const;
</script>
<header>
  <div class="row"><LinsangLogo/>Linsang <small>1.0</small></div>
  <nav aria-label="Lenses">
    {#each mounts as [id,name,tag],i}
      <button aria-pressed={activeLens===id} onclick={()=>onSelectLens(id)} title={name+' · '+tag+(i<3?'mm':'')+' ('+(i+1)+')'}>
        <small>0{i+1}</small>{name}<sup>{tag}</sup>
      </button>
    {/each}
  </nav>
  <div class="tools">
    <div class="ram mono">{telemetry.rss_mib.toLocaleString('en-US')} MiB
      <i></i><aside>Idle reference · 1,252 MiB<br/>Base 1,049 MiB<br/>KV &amp; Runtime 172 MiB<br/>Active LoRA 31 MiB</aside>
    </div>
    <button onclick={onOpenOmnibox} title="Command · Ctrl K / ⌘K" aria-label="Command"><Command size={14}/>K</button>
    <button onclick={onOpenPacks} aria-label="Open .lnsg vault"><Layers size={15}/><span>.lnsg</span>{activePacks.length}</button>
    <button aria-label="Toggle theme" onclick={onToggleTheme}>{#if theme==='dark'}<Sun size={16}/>{:else}<Moon size={16}/>{/if}</button>
  </div>
</header>
<style>
  header,
  nav,
  .tools {
    display: flex;
    align-items: center;
  }
  header {
    height: 52px;
    padding: 0 16px;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    background: var(--deck);
  }
  .row {
    font-size: 16px;
    font-weight: 500;
    letter-spacing: -0.04em;
  }
  nav {
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  nav button {
    position: relative;
    border-radius: 0;
    padding: 9px clamp(10px, 1.25vw, 24px);
    font-size: 12px;
    border-right: 1px solid var(--line);
  }
  nav button:focus-visible {
    outline-offset: -2px;
  }
  nav button:last-child {
    border: 0;
  }
  nav button[aria-pressed='true'] {
    box-shadow: inset 0 1px #ffffff1a;
    background: var(--face);
  }
  nav button[aria-pressed='true']:after {
    content: '';
    position: absolute;
    bottom: 1px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--accent);
  }
  [aria-pressed='true'] small {
    color: var(--accent);
  }
  sup {
    font: 9px var(--mono);
    align-self: flex-start;
    opacity: 0.74;
  }
  .tools button {
    gap: 5px;
    font: 12px var(--mono);
    color: var(--ink);
  }
  .ram {
    position: relative;
    margin-right: 12px;
    cursor: help;
  }
  i {
    display: block;
    margin-top: 4px;
    height: 5px;
    background: linear-gradient(
      to right,
      var(--muted) 83.79%,
      var(--deck) 83.79% 85%,
      #847969 85% 96.3%,
      var(--deck) 96.3% 97.52%,
      var(--accent) 97.52%
    );
  }
  aside {
    display: none;
    position: absolute;
    right: 0;
    top: 100%;
    white-space: nowrap;
    padding: 14px;
    background: var(--face);
    z-index: 5;
    border: 1px solid var(--line);
    line-height: 2;
  }
  .ram:hover aside {
    display: block;
  }
  @media (max-width: 1050px) {
    sup,
    .ram {
      display: none;
    }
    nav button {
      padding: 9px;
    }
  }
  @media (max-width: 880px) {
    header {
      flex-wrap: wrap;
      height: 92px;
      padding: 0 10px;
    }
    nav {
      order: 3;
      width: 100%;
    }
    nav button {
      flex: 1;
    }
  }
  @media (max-width: 510px) {
    nav small,
    .tools span {
      display: none;
    }
    nav button {
      font-size: 11px;
      padding: 9px 2px;
    }
  }
</style>
