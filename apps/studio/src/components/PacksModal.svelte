<script lang="ts">
  import { ChevronDown, Terminal, X } from 'lucide-svelte';
  import { api } from '../lib/api';

  let {
    open,
    live,
    onClose,
    onInstalled,
  }: {
    open: boolean;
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
      installError = err instanceof Error ? err.message : 'Install failed';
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
      sandboxOutput = err instanceof Error ? err.message : 'Sandbox error';
    } finally {
      busy = false;
    }
  }
  let dialog: HTMLDialogElement;
  $effect(() => {
    if (open) dialog.showModal();
    else dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-label="Attach cartridge"
  oncancel={onClose}
  onclick={(e) => e.target === dialog && onClose()}
>
  <div class="modal">
    <div class="modal-head">
      <h2>Attach .lnsg cartridge</h2>
      <button
        type="button"
        class="btn btn-compact btn-ghost icon-btn"
        onclick={onClose}
        aria-label="Close"
      >
        <X size={16} strokeWidth={1.5} />
      </button>
    </div>

    <div class="modal-body">
      <label class="field-group">
        <span class="muted-label">Pack ID</span>
        <input class="field mono" type="text" bind:value={packId} placeholder="docvault" />
      </label>
      <label class="field-group">
        <span class="muted-label">Local path</span>
        <input
          class="field mono"
          type="text"
          bind:value={packPath}
          placeholder="path/to/cartridge.lnsg-skill"
        />
      </label>
      <button
        type="button"
        class="btn btn-primary"
        disabled={busy || !packId.trim() || !packPath.trim()}
        onclick={install}
      >
        Verify and mount
      </button>

      {#if installStatus}
        <div class="ok-line mono">{installStatus}</div>
      {/if}
      {#if installError}
        <div class="err-line">{installError}</div>
      {/if}

      <div class="sandbox-wrap">
        <button
          type="button"
          class="sandbox-toggle"
          onclick={() => (sandboxOpen = !sandboxOpen)}
          aria-expanded={sandboxOpen}
        >
          <span class="toggle-left">
            <Terminal size={16} strokeWidth={1.5} />
            <span>Luau sandbox</span>
          </span>
          <ChevronDown size={16} strokeWidth={1.5} />
        </button>

        {#if sandboxOpen}
          <div class="sandbox-body">
            <textarea class="field mono" rows="3" bind:value={script} aria-label="Luau script"
            ></textarea>
            <input
              class="field mono"
              type="text"
              bind:value={inputJson}
              aria-label="Sandbox JSON input"
            />
            <button type="button" class="btn btn-compact" disabled={busy} onclick={runSandbox}>
              Run script
            </button>
            {#if sandboxOutput}
              <pre class="out mono">{sandboxOutput}</pre>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
</dialog>

<style>
  .modal-head,
  .sandbox-toggle,
  .toggle-left {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .modal-head {
    padding: 16px 24px;
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: 16px;
  }
  .modal-body,
  .field-group,
  .sandbox-body {
    display: grid;
    gap: 16px;
    min-width: 0;
  }
  .modal-body {
    padding: 24px;
  }
  .field-group {
    gap: 8px;
  }
  .sandbox-wrap {
    border-top: 1px solid var(--border);
    padding-top: 16px;
    min-width: 0;
  }
  .sandbox-toggle {
    height: 32px;
    width: 100%;
  }
  .sandbox-toggle[aria-expanded='true'] > :global(svg) {
    transform: rotate(180deg);
  }
  .sandbox-body {
    margin-top: 12px;
    gap: 8px;
  }
  pre {
    max-height: 144px;
    overflow: auto;
  }
</style>
