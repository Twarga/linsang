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
  let charCount = $derived(Array.from(draft).length);
  let emojis = $derived((draft.match(/\p{Extended_Pictographic}/gu) ?? []).length);
  let dashes = $derived(draft.split('—').length - 1);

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

<div class="desk">
  <header class="toolbar">
    <h1>HumanVoice</h1>
    <span class="meta">85mm · short post</span>
  </header>
  <div class="split">
    <main>
      <article>
        <div class="between">
          <h2>Current draft</h2>
          <button class="btn" onclick={copyDraft}>
            {#if copied}<Check size={14} />Copied{:else}<Copy size={14} />Copy text{/if}
          </button>
        </div>
        <p>{draft}</p>
        <div class="checks meta">
          {#each [['Hashtags', hashtagCount], ['Emojis', emojis], ['Em-dashes', dashes], ['Hype', hypeCount], ['Think leak', thinkLeak]] as [label, count]}
            <span class={{ 'err-line': !!count }}>{label}: {count}</span>
          {/each}
          <span class={{ 'err-line': charCount > 280 }}>{charCount} / 280 chars</span>
        </div>
        <details open>
          <summary>Spark</summary>
          <textarea class="field" rows="2" aria-label="Spark" bind:value={spark}></textarea>
          <button class="btn btn-primary" disabled={busy || !spark.trim()} onclick={draftPost}>
            {busy ? 'Drafting…' : 'Draft post'}
          </button>
          {#if statusError}<div class="err-line" role="alert">{statusError}</div>{/if}
        </details>
      </article>
    </main>
    <aside class="aux">
      <section>
        <h2>Lens profile</h2>
        <div class="meta">v2-clean · zero Opus</div>
        <div class="between">Clean pass <strong>93.0%</strong></div>
        <div class="between">strict53 win vs raw <strong>96.2%</strong></div>
        <div class="between">Slop mean <strong>0.00</strong></div>
      </section>
      <section>
        <h2>Recent drafts</h2>
        {#each recent as text, i}
          <button
            disabled={busy}
            onclick={() => {
              recent[i] = draft;
              draft = text;
              copied = false;
            }}
          >
            {text}
          </button>
        {/each}
      </section>
    </aside>
  </div>
</div>

<style>
  main {
    overflow: auto;
    padding: clamp(24px, 5vw, 80px) clamp(24px, 4vw, 64px);
  }
  article {
    max-width: 720px;
    margin: auto;
  }
  p {
    font-size: 22px;
    line-height: 1.55;
    letter-spacing: -0.012em;
    margin: 32px 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .checks {
    display: flex;
    gap: 8px 16px;
    flex-wrap: wrap;
    padding: 16px 0;
    border-block: 1px solid var(--border);
  }
  .checks span:last-child {
    margin-left: auto;
    color: var(--secondary);
  }
  details {
    margin-top: 40px;
  }
  summary {
    cursor: pointer;
    font-weight: 500;
  }
  textarea {
    margin: 12px 0;
    background: var(--bg-surface);
  }
  details button {
    margin-left: auto;
  }
  section .between {
    margin-top: 16px;
    color: var(--secondary);
  }
  strong {
    font-family: var(--mono);
    color: var(--text-primary);
  }
  section button {
    border-radius: 0;
    border-top: 1px solid var(--border);
    padding: 16px 0;
    text-align: left;
    color: var(--secondary);
    line-height: 1.65;
    width: 100%;
    overflow-wrap: anywhere;
  }
</style>
