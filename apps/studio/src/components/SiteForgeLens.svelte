<script lang="ts">
  import { Download, Monitor, Smartphone, Undo2 } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_SITEFORGE, SITEFORGE_PRESETS } from '../lib/fixtures';
  import type { RevisionEntry, SiteForgeResponse } from '../lib/types';

  let { live }: { live: boolean } = $props();

  let prompt = $state(SITEFORGE_PRESETS[0].prompt);
  let patchInstruction = $state('');
  let viewport = $state<'desktop' | 'mobile'>('desktop');
  let busy = $state(false);
  let statusError = $state('');
  let site = $state<SiteForgeResponse>(PREVIEW_SITEFORGE);
  let history = $state<RevisionEntry[]>([
    { revision: 0, label: 'Initial page', score: PREVIEW_SITEFORGE.score },
  ]);

  function downloadHtml(): void {
    const blob = new Blob([site.html], { type: 'text/html;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `siteforge-rev-${site.document.revision}.html`;
    a.click();
    URL.revokeObjectURL(url);
  }

  async function generatePage(): Promise<void> {
    if (!prompt.trim() || busy) return;
    statusError = '';
    if (!live) {
      const nextRev = site.document.revision + 1;
      site = {
        ...site,
        document: { ...site.document, revision: nextRev },
      };
      history = [{ revision: nextRev, label: 'Generated preview', score: 1.0 }, ...history];
      return;
    }
    busy = true;
    try {
      const res = await api.siteGenerate(prompt.trim());
      site = res;
      history = [{ revision: res.document.revision, label: 'Generated page', score: res.score }];
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Generation failed';
    } finally {
      busy = false;
    }
  }

  async function applyPatch(): Promise<void> {
    const text = patchInstruction.trim();
    if (!text || busy) return;
    statusError = '';
    if (!live) {
      const nextRev = site.document.revision + 1;
      const escaped = text.replace(/[&<>"]/g, '');
      site = {
        ...site,
        document: { ...site.document, revision: nextRev },
        html: site.html.replace(
          'Inspect CAD drawings without a cloud account',
          escaped.slice(0, 64),
        ),
      };
      history = [{ revision: nextRev, label: text.slice(0, 36), score: 1.0 }, ...history];
      patchInstruction = '';
      return;
    }
    busy = true;
    try {
      const res = await api.sitePatch(text);
      site = res;
      history = [{ revision: res.document.revision, label: text.slice(0, 36), score: res.score }, ...history];
      patchInstruction = '';
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Patch failed';
    } finally {
      busy = false;
    }
  }

  async function undoPatch(): Promise<void> {
    if (busy || history.length <= 1) return;
    statusError = '';
    if (!live) {
      history = history.slice(1);
      site = {
        ...PREVIEW_SITEFORGE,
        document: { ...PREVIEW_SITEFORGE.document, revision: history[0].revision },
      };
      return;
    }
    busy = true;
    try {
      const res = await api.siteUndo();
      site = res;
      history = [{ revision: res.document.revision, label: 'Reverted revision', score: res.score }, ...history];
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Undo failed';
    } finally {
      busy = false;
    }
  }
</script>

<section class="lens">
  <header class="lens-header">
    <div class="title-group">
      <h1>SiteForge</h1>
      <span class="meta mono">rev {site.document.revision}</span>
      <span class="meta mono score">verifier {site.score.toFixed(2)}</span>
    </div>
    <div class="header-actions">
      <div class="seg" role="group" aria-label="Preview viewport">
        <button
          type="button"
          class={['seg-btn', viewport === 'desktop' && 'active']}
          onclick={() => (viewport = 'desktop')}
          aria-label="Desktop preview"
        >
          <Monitor size={16} strokeWidth={1.5} />
          <span>Desktop</span>
        </button>
        <button
          type="button"
          class={['seg-btn', viewport === 'mobile' && 'active']}
          onclick={() => (viewport = 'mobile')}
          aria-label="Mobile preview"
        >
          <Smartphone size={16} strokeWidth={1.5} />
          <span>Mobile</span>
        </button>
      </div>
      <button type="button" class="btn btn-compact" onclick={downloadHtml}>
        <Download size={16} strokeWidth={1.5} />
        <span>Export HTML</span>
      </button>
    </div>
  </header>

  <div class="workspace">
    <div class="controls">
      <div class="card panel">
        <div class="panel-head-stack">
          <h2>Brief</h2>
          <div class="presets">
            {#each SITEFORGE_PRESETS as preset (preset.label)}
              <button
                type="button"
                class="preset-btn"
                onclick={() => (prompt = preset.prompt)}
              >
                {preset.label}
              </button>
            {/each}
          </div>
        </div>
        <textarea
          class="field prompt-area"
          rows="5"
          bind:value={prompt}
          placeholder="Describe the page, audience, and sections"
          aria-label="SiteForge prompt"
        ></textarea>
        <button
          type="button"
          class="btn btn-primary full-btn"
          disabled={busy || !prompt.trim()}
          onclick={generatePage}
        >
          {busy ? 'Generating' : 'Generate page'}
        </button>
      </div>

      <div class="card panel">
        <div class="panel-head">
          <h2>DeltaLock patch</h2>
          <span class="muted-label mono">atomic</span>
        </div>
        <input
          class="field"
          type="text"
          bind:value={patchInstruction}
          placeholder="Shorten headline or swap accent"
          aria-label="DeltaLock patch instruction"
          onkeydown={(e) => e.key === 'Enter' && applyPatch()}
        />
        <div class="patch-actions">
          <button
            type="button"
            class="btn patch-apply"
            disabled={busy || !patchInstruction.trim()}
            onclick={applyPatch}
          >
            Apply patch
          </button>
          <button
            type="button"
            class="btn btn-ghost"
            disabled={busy || history.length <= 1}
            onclick={undoPatch}
          >
            <Undo2 size={16} strokeWidth={1.5} />
            <span>Undo</span>
          </button>
        </div>

        <div class="history">
          <div class="muted-label">Revisions</div>
          {#each history.slice(0, 4) as entry (entry.revision + entry.label)}
            <div class="hist-row">
              <span class="mono hist-rev">rev {entry.revision}</span>
              <span class="hist-label">{entry.label}</span>
              <span class="mono hist-score">{entry.score.toFixed(2)}</span>
            </div>
          {/each}
        </div>
      </div>

      {#if statusError}
        <div class="error-line">{statusError}</div>
      {/if}
    </div>

    <div class="stage">
      <div class={['frame-shell', viewport === 'mobile' && 'mobile']}>
        <div class="frame-bar">
          <span class="frame-title">{site.document.page_title}</span>
          <span class="mono frame-meta">{site.document.blocks.length} blocks</span>
        </div>
        <iframe
          class="preview-frame"
          title="Compiled SiteForge preview"
          sandbox=""
          srcdoc={site.html}
        ></iframe>
      </div>
    </div>
  </div>
</section>

<style>
  .lens {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .lens-header {
    min-height: var(--header-height);
    padding: var(--space-3) var(--space-6);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .title-group {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }

  h1 {
    margin: 0;
    font-size: 20px;
    line-height: 24px;
    font-weight: 500;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    line-height: 20px;
    font-weight: 500;
  }

  .meta {
    font-size: 12px;
    color: var(--text-muted);
  }

  .score {
    color: var(--positive);
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    gap: 2px;
  }

  .seg-btn {
    height: 28px;
    padding: 0 var(--space-2);
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    font-size: 12px;
    color: var(--text-secondary);
    transition: background-color var(--dur-fast) var(--ease-out);
  }

  .seg-btn.active {
    background: var(--bg-raised);
    color: var(--text-primary);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
    gap: var(--space-6);
    padding: var(--space-6);
    overflow-y: auto;
  }

  .controls {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .panel {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .panel-head-stack {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .preset-btn {
    height: 24px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-xs);
    border: 1px solid var(--border);
    background: var(--bg-raised);
    color: var(--text-secondary);
    font-size: 12px;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .prompt-area {
    resize: none;
    min-height: 112px;
  }

  .full-btn {
    width: 100%;
  }

  .patch-actions {
    display: flex;
    gap: var(--space-2);
  }

  .patch-apply {
    flex: 1;
  }

  .history {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border);
  }

  .hist-row {
    height: 28px;
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr) 36px;
    align-items: center;
    gap: var(--space-2);
    font-size: 12px;
  }

  .hist-rev {
    color: var(--accent-text);
  }

  .hist-label {
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hist-score {
    color: var(--text-muted);
    text-align: right;
  }

  .error-line {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--negative);
    color: var(--negative);
    font-size: 12px;
  }

  .stage {
    min-width: 0;
    min-height: 520px;
    display: flex;
    justify-content: center;
    align-items: stretch;
  }

  .frame-shell {
    width: 100%;
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    overflow: hidden;
  }

  .frame-shell.mobile {
    width: 390px;
    max-width: 100%;
  }

  .frame-bar {
    height: 36px;
    padding: 0 var(--space-3);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .frame-title {
    font-size: 12px;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .frame-meta {
    font-size: 12px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .preview-frame {
    flex: 1;
    width: 100%;
    min-height: 480px;
    border: none;
    background: #141415;
  }

  @media (hover: hover) and (pointer: fine) {
    .preset-btn:hover {
      background: var(--bg-active);
      color: var(--text-primary);
    }

    .seg-btn:hover:not(.active) {
      color: var(--text-primary);
    }
  }

  @media (max-width: 980px) {
    .workspace {
      grid-template-columns: 1fr;
      padding: var(--space-4);
    }

    .stage {
      min-height: 420px;
    }
  }
</style>
