<script lang="ts">
  import { Copy, PenLine } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_HUMANVOICE_DRAFT, PREVIEW_HUMANVOICE_HISTORY } from '../lib/fixtures';
  let { live }: { live: boolean } = $props();
  const raw =
    "<think>Sure! Here's a viral tweet!</think> 🚀 Supercharge your local AI workflow with #LocalAI #EdgeAI — pure magic!!";
  const modes = ['Raw AI', 'Diff', 'v2-clean'];
  let mode = $state('v2-clean'),
    draft = $state(PREVIEW_HUMANVOICE_DRAFT),
    composer = $state(false);
  let prompt = $state('Write about using a local model on the train.'),
    status = $state(''),
    busy = $state(false);
  let text = $derived(mode === 'Raw AI' ? raw : draft);
  let counts = $derived([
    ['Hashtags', text.match(/#[\p{L}\p{N}_]+/gu)?.length ?? 0],
    [
      'Emojis',
      text.match(/\p{Extended_Pictographic}|\p{Regional_Indicator}{2}|[0-9#*]\uFE0F?\u20E3/gu)
        ?.length ?? 0,
    ],
    ['Em-dashes', text.match(/—/g)?.length ?? 0],
    ['Think leaks', text.match(/<think\b/gi)?.length ?? 0],
  ]);
  async function write() {
    busy = true;
    status = '';
    try {
      draft = (await api.humanWrite(prompt.trim())).text;
      mode = 'v2-clean';
      composer = false;
    } catch {
      status = 'Draft unavailable. Check linsangd.';
    } finally {
      busy = false;
    }
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      status = 'Copied';
    } catch {
      status = 'Clipboard unavailable. Select the text to copy.';
    }
  }
</script>
<div class="room">
  <div class="row top"><span class="label">HumanVoice / 85mm</span>
    <div class="tabs">{#each modes as name}<button aria-pressed={mode===name} onclick={()=>{mode=name;status=''}}>{name}</button>{/each}</div>
    <button aria-pressed={composer} onclick={()=>composer=!composer}><PenLine size={14}/>Composer</button>
  </div>
  <article>
    <div class="row">
      <small>POST / {mode==='Diff'?'RAW SAMPLE → EDIT':mode==='Raw AI'?'RAW SAMPLE':'V2-CLEAN'}</small>
      <button onclick={copy}><Copy size={14}/>{mode==='Diff'?'Copy edit':'Copy text'}</button>
    </div>
    {#if mode==='Raw AI'}<p>{raw}</p>
    {:else}
      {#if mode==='Diff'}<del>{raw}</del>{/if}
      <textarea aria-label="Clean post" rows={Math.max(5,Math.ceil(draft.length/42))} bind:value={draft} oninput={()=>status=''}></textarea>
    {/if}
    {#if composer}
      <div class="compose">
        <label for="prompt" class="label">Writing brief</label>
        <textarea id="prompt" class="field" rows="3" bind:value={prompt}></textarea>
        <div class="row">
          {#if !live}
            <small>Start linsangd for custom drafts</small>
            {#each PREVIEW_HUMANVOICE_HISTORY as sample,i}<button onclick={()=>{draft=sample;mode='v2-clean';status=''}}>Sample {i+1}</button>{/each}
          {:else}
            <button class="solid" disabled={busy||!prompt.trim()} onclick={write}>{busy?'Writing…':'Write post'}</button>
          {/if}
        </div>
      </div>
    {/if}
    <small role="status">{status}</small>
  </article>
  <footer class="row">
    {#each counts as [label,count]}<div><small>{label}</small><b class={{warn:count!==0}}>{count}</b></div>{/each}
    <div><small>Characters</small><b class={{warn:Array.from(text).length>280}}>{Array.from(text).length} / 280</b></div>
    <div class="row pulse">
      <svg width="86" viewBox="0 0 100 63" fill="none" aria-label="HumanPulse calibration">
        <path d="M6 52a44 44 0 0 1 88 0" stroke="var(--muted)" stroke-dasharray="1 3" style="stroke-width:8"/>
        <path d="M6 52a44 44 0 0 1 88 0" stroke="var(--accent)" pathLength="100" stroke-dasharray="65.6 100" style="stroke-width:8"/>
        <path d="M6 52a44 44 0 0 1 88 0" stroke="var(--ink)" pathLength="100" stroke-dasharray="4.2 100" style="stroke-width:8"/>
        <text x="50" y="50" text-anchor="middle" fill="var(--ink)" class="mono">0.656</text>
      </svg>
      <small>HumanPulse · mean p_human<br/>v2-clean 0.656 / raw 0.042<br/>96.2% strict53 win · 0 closed-LLM rows</small>
    </div>
  </footer>
</div>
<style>
  .room {
    min-height: 100%;
    display: flex;
    flex-direction: column;
    padding: 0 5vw;
  }
  .top,
  footer {
    padding: 24px 0;
    flex-wrap: wrap;
  }
  .top {
    border-bottom: 1px solid var(--line);
  }
  article {
    width: min(100%, 660px);
    margin: auto;
    padding: 6vh 0;
  }
  article > .row {
    margin-bottom: 22px;
  }
  p,
  article > textarea,
  del {
    font: 400 clamp(28px, 2.7vw, 38px)/1.4 var(--serif);
    letter-spacing: -0.012em;
    overflow-wrap: anywhere;
  }
  article > textarea {
    resize: vertical;
    field-sizing: content;
    min-height: 5.6em;
  }
  del {
    display: block;
    font: 22px/1.5 Geist;
    color: var(--muted);
    text-decoration: line-through var(--accent) 2px;
    margin-bottom: 20px;
  }
  footer,
  .compose {
    border-top: 1px solid var(--line);
    padding-block: 24px;
  }
  b {
    display: block;
    font: 500 17px var(--mono);
    margin-top: 6px;
  }
  .warn {
    color: var(--accent);
  }
  .pulse {
    padding-left: 2vw;
    border-left: 1px solid var(--line);
  }
  .field {
    margin: 10px 0;
  }
  @media (max-width: 700px) {
    .tabs {
      order: 3;
      width: 100%;
      justify-content: center;
    }
    .pulse {
      border: 0;
      padding: 12px 0;
    }
    .pulse small {
      font-size: 10px;
    }
  }
</style>
