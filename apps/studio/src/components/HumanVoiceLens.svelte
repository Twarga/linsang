<script lang="ts">
  import { Check, Copy } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_HUMANVOICE_DRAFT, PREVIEW_HUMANVOICE_HISTORY } from '../lib/fixtures';

  let { live }: { live: boolean } = $props();

  const BANNED_HYPE = [
    'supercharge',
    'revolutionize',
    'game-changing',
    'unlock the power',
    'seamless magic',
    'ai-powered',
  ];

  let spark = $state(
    'Running a 1.7B specialist locally on a laptop CPU vs waiting on cloud API queues',
  );
  let draft = $state(PREVIEW_HUMANVOICE_DRAFT);
  let recent = $state<string[]>([...PREVIEW_HUMANVOICE_HISTORY]);
  let busy = $state(false);
  let copied = $state(false);
  let statusError = $state('');

  let hashtagCount = $derived((draft.match(/#[A-Za-z0-9_]+/g) || []).length);
  let hypeCount = $derived(
    BANNED_HYPE.reduce((sum, phrase) => sum + (draft.toLowerCase().includes(phrase) ? 1 : 0), 0),
  );
  let thinkLeak = $derived(draft.includes('<think>') || draft.includes('</think>') ? 1 : 0);
  let charCount = $derived(draft.length);

  async function draftPost(): Promise<void> {
    if (!spark.trim() || busy) return;
    statusError = '';
    if (!live) {
      recent = [draft, ...recent].slice(0, 5);
      draft = spark.trim().slice(0, 260);
      return;
    }
    busy = true;
    try {
      const res = await api.humanWrite(spark.trim());
      recent = [draft, ...recent].slice(0, 5);
      draft = res.text;
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'Draft failed';
    } finally {
      busy = false;
    }
  }

  async function copyDraft(): Promise<void> {
    try {
      await navigator.clipboard.writeText(draft);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      copied = false;
    }
  }
</script>

<section class="lens">
  <header class="lens-header">
    <div class="title-group">
      <h1>HumanVoice</h1>
      <span class="meta mono">tone lens</span>
    </div>
    <span class={['counter mono', charCount > 280 && 'over']}>{charCount} / 280</span>
  </header>

  <div class="workspace">
    <div class="main-col">
      <div class="card panel">
        <div class="panel-head">
          <h2>Spark</h2>
          <span class="muted-label">Plain idea, one draft</span>
        </div>
        <textarea
          class="field spark-area"
          rows="4"
          bind:value={spark}
          placeholder="Write a rough idea or note to turn into a post"
          aria-label="HumanVoice spark input"
        ></textarea>
        <div class="actions">
          <button
            type="button"
            class="btn btn-primary"
            disabled={busy || !spark.trim()}
            onclick={draftPost}
          >
            {busy ? 'Drafting' : 'Draft post'}
          </button>
        </div>
        {#if statusError}
          <div class="error-line">{statusError}</div>
        {/if}
      </div>

      <div class="card result-card">
        <div class="result-head">
          <span class="muted-label">Output</span>
          <button type="button" class="btn btn-compact btn-ghost" onclick={copyDraft}>
            {#if copied}
              <Check size={16} strokeWidth={1.5} />
              <span>Copied</span>
            {:else}
              <Copy size={16} strokeWidth={1.5} />
              <span>Copy text</span>
            {/if}
          </button>
        </div>
        <p class="draft-text">{draft}</p>

        <div class="audit-row">
          <div class="audit-cell">
            <span class="muted-label">Hashtags</span>
            <span class={['mono audit-val', hashtagCount > 0 && 'bad']}>{hashtagCount}</span>
          </div>
          <div class="audit-cell">
            <span class="muted-label">Hype phrases</span>
            <span class={['mono audit-val', hypeCount > 0 && 'bad']}>{hypeCount}</span>
          </div>
          <div class="audit-cell">
            <span class="muted-label">Think leak</span>
            <span class={['mono audit-val', thinkLeak > 0 && 'bad']}>{thinkLeak}</span>
          </div>
          <div class="audit-cell">
            <span class="muted-label">Length</span>
            <span class={['mono audit-val', charCount > 280 && 'bad']}>{charCount} chars</span>
          </div>
        </div>
      </div>
    </div>

    <div class="side-col">
      <div class="card panel">
        <h2>Recent drafts</h2>
        <div class="recent-list">
          {#each recent as item, i (i)}
            <button type="button" class="recent-row" onclick={() => (draft = item)}>
              {item}
            </button>
          {/each}
        </div>
      </div>

      <div class="card panel profile-card">
        <h2>Lens profile</h2>
        <div class="kv-list">
          <div class="kv-row">
            <span class="muted-label">Lens</span>
            <span class="mono kv-val">HumanVoice · tone</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Model</span>
            <span class="mono kv-val">LFM3-1.7B</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Target</span>
            <span class="mono kv-val">&lt;= 280 chars</span>
          </div>
          <div class="kv-row">
            <span class="muted-label">Guard</span>
            <span class="mono kv-val">0 hashtags · 0 hype</span>
          </div>
        </div>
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

  .counter {
    font-size: 13px;
    color: var(--text-secondary);
  }

  .counter.over {
    color: var(--negative);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: var(--space-6);
    padding: var(--space-6);
    overflow-y: auto;
    align-content: start;
  }

  .main-col,
  .side-col {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .spark-area {
    resize: none;
  }

  .kv-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) 0;
    border-bottom: 1px solid var(--border);
  }

  .kv-row:last-child {
    border-bottom: none;
    padding-bottom: 0;
  }

  .kv-val {
    font-size: 12px;
    color: var(--text-primary);
    text-align: right;
  }

  .panel,
  .result-card {
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .panel-head,
  .result-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }

  .draft-text {
    margin: 0;
    font-size: 20px;
    line-height: 30px;
    color: var(--text-primary);
    font-weight: 400;
    max-width: 62ch;
  }

  .audit-row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-3);
    padding-top: var(--space-4);
    border-top: 1px solid var(--border);
  }

  .audit-cell {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .audit-val {
    font-size: 14px;
    color: var(--positive);
  }

  .audit-val.bad {
    color: var(--negative);
  }

  .recent-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .recent-row {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--bg-page);
    color: var(--text-secondary);
    font-size: 13px;
    text-align: left;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .error-line {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--negative);
    color: var(--negative);
    font-size: 12px;
  }

  @media (hover: hover) and (pointer: fine) {
    .recent-row:hover {
      background: var(--bg-raised);
      color: var(--text-primary);
    }
  }

  @media (max-width: 980px) {
    .workspace {
      grid-template-columns: 1fr;
      padding: var(--space-4);
    }
  }

  @media (max-width: 760px) {
    .audit-row {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .draft-text {
      font-size: 18px;
      line-height: 26px;
    }
  }
</style>
