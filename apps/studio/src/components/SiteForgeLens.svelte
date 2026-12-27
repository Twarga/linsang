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
    {
      revision: PREVIEW_SITEFORGE.document.revision,
      label: 'Initial page',
      score: PREVIEW_SITEFORGE.score,
    },
  ]);

  let selected = $state('blk_hero_01');
  let focusedBlock = $state('');
  // Scope the visual index to the sandbox. Never change exported markup.
  let preview = $derived(
    focusedBlock && /^[a-zA-Z0-9_-]+$/.test(focusedBlock)
      ? site.html.replace(
          '</head>',
          `<style>#${focusedBlock}{outline:1px solid currentColor;outline-offset:-1px}</style></head>`,
        )
      : site.html,
  );

  let snapshots: SiteForgeResponse[] = [];
  function previewRevision(headline: string, label: string) {
    const revision = site.document.revision + 1;
    snapshots.unshift(site);
    const safe = headline.replace(/[&<>"]/g, '').slice(0, 96);
    site = {
      ...site,
      document: { ...site.document, revision },
      html: site.html.replace(/<h1>.*?<\/h1>/s, () => '<h1>' + safe + '</h1>'),
    };
    history = [{ revision, label, score: site.score }, ...history];
  }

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
      const index = SITEFORGE_PRESETS.findIndex((p) => p.prompt === prompt);
      previewRevision(
        ['One model. Three lenses.', 'Switch lenses offline.', '18.35 tok/s on CPU.'][index] ??
          prompt,
        'Generated preview',
      );
      return;
    }
    busy = true;
    try {
      const res = await api.siteGenerate(prompt.trim());
      site = res;
      focusedBlock = '';
      selected = site.document.blocks[0]?.id ?? '';
      snapshots = [];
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
      previewRevision(text, text.slice(0, 36));
      patchInstruction = '';
      return;
    }
    busy = true;
    try {
      const res = await api.sitePatch(text);
      site = res;
      history = [
        { revision: res.document.revision, label: text.slice(0, 36), score: res.score },
        ...history,
      ];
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
      const previous = snapshots.shift();
      if (previous) {
        site = previous;
        history = history.slice(1);
      }
      return;
    }
    busy = true;
    try {
      const res = await api.siteUndo();
      site = res;
      history = history.slice(1);
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Undo failed';
    } finally {
      busy = false;
    }
  }
</script>

<div class="desk">
  <header class="toolbar">
    <h1>SiteForge</h1>
    <span class="meta">35mm · rev {site.document.revision} · verifier {site.score.toFixed(2)}</span>
    <div class="spacer"></div>
    <div class="segmented">
      <button aria-pressed={viewport === 'desktop'} onclick={() => (viewport = 'desktop')}>
        <Monitor size={14} />Desktop
      </button>
      <button aria-pressed={viewport === 'mobile'} onclick={() => (viewport = 'mobile')}>
        <Smartphone size={14} />Mobile
      </button>
    </div>
    <button class="btn" onclick={downloadHtml}><Download size={14} />Export HTML</button>
  </header>
  <div class="work">
    <aside>
      <section>
        <div class="between">
          <h2>Brief</h2>
          <div class="segmented">
            {#each SITEFORGE_PRESETS as preset}
              <button
                aria-pressed={prompt === preset.prompt}
                onclick={() => (prompt = preset.prompt)}
              >
                {preset.label}
              </button>
            {/each}
          </div>
        </div>
        <textarea class="field" rows="3" aria-label="Page brief" bind:value={prompt}></textarea>
        <button class="btn btn-primary" disabled={busy || !prompt.trim()} onclick={generatePage}>
          Generate page
        </button>
      </section>
      <section class="tree">
        <div class="between">
          <h2>Document blocks</h2>
          <span class="meta">{site.document.blocks.length}</span>
        </div>
        <div class="nodes">
          {#each site.document.blocks as node}
            <button
              class="between mono"
              aria-pressed={selected === node.id}
              onclick={() => {
                selected = node.id;
                focusedBlock = node.id;
              }}
            >
              <span>{node.id}</span><span>{String(node.block.kind ?? 'block')}</span>
            </button>
          {/each}
        </div>
      </section>
      <section>
        <h2>DeltaLock patch</h2>
        <form
          onsubmit={(e) => {
            e.preventDefault();
            applyPatch();
          }}
        >
          <input
            class="field"
            aria-label="Patch instruction"
            placeholder={live ? 'Describe the change' : 'Preview headline replacement'}
            bind:value={patchInstruction}
          />
          <div class="row">
            <button class="btn spacer" disabled={busy || !patchInstruction.trim()}>
              Apply patch
            </button>
            <button
              type="button"
              class="btn"
              disabled={busy || history.length < 2}
              onclick={undoPatch}
            >
              <Undo2 size={14} />Undo
            </button>
          </div>
        </form>
        {#if statusError}<p role="alert" class="err-line">{statusError}</p>{/if}
        {#each history.slice(0, 4) as entry}
          <div class="between meta">
            <span>{entry.label}</span>rev {entry.revision} · {entry.score.toFixed(2)}
          </div>
        {/each}
      </section>
    </aside>
    <div class="stage">
      <div class={['window', { mobile: viewport === 'mobile' }]}>
        <iframe title="SiteForge preview" sandbox="" srcdoc={preview}></iframe>
      </div>
    </div>
  </div>
</div>

<style>
  .work {
    display: grid;
    grid-template-columns: 320px minmax(0, 1fr);
    min-height: 0;
    flex: 1;
  }
  aside {
    background: var(--bg-surface);
    border-right: 1px solid var(--border);
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  section,
  form {
    display: grid;
    gap: 12px;
  }
  section {
    padding: 16px 20px;
    flex: none;
  }
  section + section {
    border-top: 1px solid var(--border);
  }
  .segmented button {
    padding: 0 8px;
  }
  .tree {
    display: flex;
    flex-direction: column;
    flex: 1 0 160px;
    min-height: 160px;
  }
  .nodes {
    overflow: auto;
    margin: 0 -8px;
  }
  .nodes button {
    height: 24px;
    width: 100%;
    padding: 0 8px;
    font-size: 11px;
    color: var(--secondary);
  }
  .nodes span:last-child {
    color: var(--muted);
  }
  .nodes [aria-pressed='true'] {
    background: var(--raised);
    color: var(--text-primary);
    box-shadow: inset 2px 0 var(--accent);
  }
  .meta span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    max-width: 148px;
  }
  .stage {
    display: flex;
    justify-content: center;
    padding: 24px;
    background: var(--stage);
  }
  .window {
    width: 100%;
    border-radius: 12px;
    overflow: hidden;
    box-shadow: 0 12px 32px #0003;
    position: relative;
  }
  .window::after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    border: 1px solid #ffffff17;
    box-shadow: var(--hairline);
    border-radius: inherit;
  }
  .mobile {
    max-width: 390px;
  }
  iframe {
    border: none;
    width: 100%;
    height: 100%;
    display: block;
  }
  @media (max-width: 900px) {
    .work {
      display: block;
    }
    .tree {
      flex-basis: 340px;
    }
    .stage {
      height: 80vh;
      padding: 12px;
    }
  }
</style>
