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
</script>

{#if open}
  <div
    class="backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Attach cartridge"
    tabindex="-1"
    onclick={(e) => e.target === e.currentTarget && onClose()}
    onkeydown={(e) => e.key === 'Escape' && onClose()}
  >
    <div class="modal">
      <div class="modal-head">
        <h2>Attach .lnsg cartridge</h2>
        <button type="button" class="btn btn-compact btn-ghost icon-btn" onclick={onClose} aria-label="Close">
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
              <textarea class="field mono" rows="3" bind:value={script} aria-label="Luau script"></textarea>
              <input class="field mono" type="text" bind:value={inputJson} aria-label="Sandbox JSON input" />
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
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(14, 14, 13, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--space-4);
  }

  .modal {
    width: 100%;
    max-width: 520px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border-strong);
    background: var(--bg-surface);
    box-shadow: var(--shadow-float);
    overflow: hidden;
  }

  .modal-head {
    height: 56px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 500;
  }

  .icon-btn {
    width: 32px;
    padding: 0;
  }

  .modal-body {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .ok-line {
    font-size: 12px;
    color: var(--positive);
  }

  .err-line {
    font-size: 12px;
    color: var(--negative);
  }

  .sandbox-wrap {
    margin-top: var(--space-2);
    border-top: 1px solid var(--border);
    padding-top: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .sandbox-toggle {
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 500;
  }

  .toggle-left {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  .sandbox-body {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .out {
    margin: 0;
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-page);
    font-size: 12px;
    overflow-x: auto;
  }
</style>
