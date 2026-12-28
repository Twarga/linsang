<script lang="ts">
  import { ChevronDown, Terminal, X } from 'lucide-svelte';
  import { api } from '../lib/api';

  let {
    activePacks,
    live,
    onClose,
    onInstalled,
  }: {
    activePacks: string[];
    live: boolean;
    onClose: () => void;
    onInstalled: () => void;
  } = $props();

  let packId = $state('wiki-mini');
  let packPath = $state('');
  let installStatus = $state('');
  let installError = $state('');
  let sandboxOpen = $state(false);
  let script = $state('return { sum = input.a + input.b }');
  let inputJson = $state('{"a": 19, "b": 23}');
  let sandboxOutput = $state('');
  let busy = $state(false);

  async function install(): Promise<void> {
    if (!packId.trim() || !packPath.trim() || busy) return;
    installStatus = '';
    installError = '';
    if (!live) {
      installError = 'Start linsangd locally to mount a .lnsg cartridge';
      return;
    }
    busy = true;
    try {
      const res = await api.installPack(packId.trim(), packPath.trim());
      installStatus = `Mounted ${res.id} (${res.generation.slice(0, 12)})`;
      onInstalled();
    } catch (err) {
      installError = 'Install failed';
    } finally {
      busy = false;
    }
  }

  async function runSandbox(): Promise<void> {
    sandboxOutput = '';
    let parsed: unknown;
    try {
      parsed = JSON.parse(inputJson);
    } catch {
      sandboxOutput = 'Invalid JSON input';
      return;
    }
    if (!live) {
      sandboxOutput = 'Preview mode: start linsangd to run Luau scripts';
      return;
    }
    busy = true;
    try {
      const res = await api.sandboxEval(script, parsed);
      sandboxOutput = JSON.stringify(res, null, 2);
    } catch (err) {
      sandboxOutput = 'Sandbox error';
    } finally {
      busy = false;
    }
  }
  import { onMount } from 'svelte';
  import { CARTRIDGE_CATALOG } from '../lib/fixtures';
  let dialog: HTMLDialogElement;
  onMount(() => dialog.showModal());
</script>
<dialog bind:this={dialog} oncancel={onClose} aria-label="Cartridge vault">
  <div class="row"><h2>Cartridge vault</h2><button aria-label="Close vault" onclick={onClose}><X size={18}/></button></div>
  <header class="label">{activePacks.length} mounted · .lnsg</header>
  {#each activePacks as id}
    {const pack = $derived(CARTRIDGE_CATALOG.find(p=>p.id===id))}
    <div class="pack"><span>{id}</span><small>{pack?.kind??'local'}</small><small>{pack?.size??'—'}</small></div>
  {/each}
  <header class="label">Mount local cartridge</header>
  <div class="row">
    <input class="field" aria-label="Pack ID" bind:value={packId}/>
    <input class="field" aria-label="Cartridge path" placeholder="Path to .lnsg" bind:value={packPath}/>
    <button class="solid" disabled={busy||!packId.trim()||!packPath.trim()} onclick={install}>Mount</button>
  </div>
  <small role="status">{installError||installStatus}</small>
  <button class="sandbox" aria-expanded={sandboxOpen} onclick={()=>sandboxOpen=!sandboxOpen}><Terminal size={16}/> Luau sandbox <ChevronDown size={14}/></button>
  {#if sandboxOpen}
    <textarea class="mono field" aria-label="Luau script" rows="4" bind:value={script}></textarea>
    <textarea class="mono field" aria-label="JSON input" rows="2" bind:value={inputJson}></textarea>
    <button disabled={busy} onclick={runSandbox}>Run script</button>
    <pre>{sandboxOutput}</pre>
  {/if}
</dialog>
<style>
  h2 {
    font-size: 34px;
  }
  header {
    margin: 24px 0 10px;
  }
  .pack {
    display: grid;
    grid-template-columns: 1fr 20% 26%;
    border-top: 1px solid var(--line);
    padding: 12px 0;
    overflow-wrap: anywhere;
  }
  .pack small:last-child {
    text-align: right;
  }
  input {
    width: 30%;
  }
  input + input {
    flex: 1;
  }
  .sandbox {
    margin: 24px 0 12px;
    border-top: 1px solid var(--line);
    padding: 16px 0 4px;
    width: 100%;
    justify-content: start;
  }
</style>
