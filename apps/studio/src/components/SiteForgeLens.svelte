<script lang="ts">
  import {
    Monitor,
    Smartphone,
    Layers,
    ArrowUpRight,
    Undo2,
    Download,
    ScanLine,
    PanelTop,
    Type,
    ChartNoAxesColumn,
    SquareDashed,
    ChevronDown,
    PanelLeft,
  } from 'lucide-svelte';
  import { api } from '../lib/api';
  import { PREVIEW_SITEFORGE as sample, SITEFORGE_PRESETS as presets } from '../lib/fixtures';
  import type { SiteForgeResponse } from '../lib/types';
  let { live }: { live: boolean } = $props();
  let brief = $state(presets[0].prompt),
    patch = $state(''),
    mobile = $state(false),
    drawer = $state(false);
  let busy = $state(false),
    message = $state(''),
    selected = $state('blk_hero_01');
  let frame: HTMLIFrameElement;
  const escapeText = (text: string) =>
    text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  function headline(html: string, text: string) {
    return html.replace(/<h1>.*?<\/h1>/s, () => '<h1>' + escapeText(text) + '</h1>');
  }
  const steps = [
    'Local AI',
    'One local model.',
    'A lens for every task.',
    'One model. Three lenses.',
    '',
  ];
  let history = $state<SiteForgeResponse[]>(
    steps.map((title, revision) => ({
      ...sample,
      document: { ...sample.document, revision },
      html: title ? headline(sample.html, title) : sample.html,
    })),
  );
  let index = $state(4),
    daemonPage = $state(false);
  let page = $derived(history[index]);
  let atHead = $derived(index === history.length - 1);
  function select(id: string) {
    selected = id;
    const node = frame.contentDocument?.getElementById(id);
    if (node) {
      frame.contentWindow?.scrollTo(0, node.offsetTop);
      frame.contentDocument?.querySelectorAll<HTMLElement>('[data-selected]').forEach((el) => {
        el.style.outline = '';
        delete el.dataset.selected;
      });
      node.dataset.selected = 'true';
      node.style.outline = '2px solid #E84C22';
      node.style.outlineOffset = '-2px';
    }
    drawer = false;
  }
  async function run(action: 'generate' | 'patch' | 'undo') {
    if (busy) return;
    message = '';
    busy = true;
    try {
      if (action === 'undo' && !daemonPage) {
        history = history.slice(0, -1);
        index = history.length - 1;
      } else if (live) {
        const result =
          action === 'generate'
            ? await api.siteGenerate(brief.trim())
            : action === 'undo'
              ? await api.siteUndo()
              : await api.sitePatch(patch.trim());
        if (action === 'generate' || !daemonPage) history = [result];
        else if (action === 'undo') history = [...history.slice(0, -2), result];
        else history.push(result);
        daemonPage = true;
        index = history.length - 1;
      } else if (daemonPage) {
        message = 'Reconnect linsangd to edit this page.';
        return;
      } else {
        const text = action === 'generate' ? brief.trim() : patch.trim();
        const preset = presets.findIndex((p) => p.prompt === text);
        const title =
          ['', 'Three interchangeable lenses.', '18.35 tok/s on CPU.'][preset] ??
          text
            .replace(/^(change |set |replace )?(the )?(hero |headline |title )+(to |with )?/i, '')
            .replace(/^["“]|["”]$/g, '');
        const source = action === 'generate' ? sample : page;
        const revision = action === 'generate' ? 0 : page.document.revision + 1;
        const next = {
          ...source,
          document: { ...source.document, revision },
          html: title ? headline(source.html, title) : source.html,
        };
        history = action === 'generate' ? [next] : [...history, next];
        index = history.length - 1;
        message = 'Preview · sample template with headline edits';
      }
      selected = '';
      if (action === 'patch') patch = '';
      drawer = false;
    } catch {
      message = 'Request failed. Check the local daemon and active document.';
    } finally {
      busy = false;
    }
  }
  function download() {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([page.html], { type: 'text/html' }));
    a.download = 'linsang-rev-' + page.document.revision + '.html';
    a.click();
    URL.revokeObjectURL(a.href);
  }
</script>
<div class="forge">
  <aside class={{drawer}}>
    <section>
      <div class="row"><h2>SiteForge</h2><small>35mm</small></div>
      <label class="label" for="brief">Page brief</label>
      <textarea id="brief" class="field" rows="4" bind:value={brief}></textarea>
      <div class="presets">{#each presets as p}<button aria-pressed={brief===p.prompt} onclick={()=>brief=p.prompt}>{p.label}</button>{/each}</div>
      <button class="generate" disabled={busy||!brief.trim()} onclick={()=>run('generate')}>Generate page <ArrowUpRight size={15}/></button>
    </section>
    <section>
      <div class="row label"><span><Layers size={14}/> Layers</span>{page.document.blocks.length}</div>
      <details open><summary><ChevronDown size={13}/> {page.document.page_title}</summary>
      {#each page.document.blocks as block,i}
        {const Icon = $derived([PanelTop,Type,ChartNoAxesColumn][i]??SquareDashed)}
        <button class="layer mono" aria-pressed={selected===block.id} onclick={()=>select(block.id)}><Icon size={14}/>{block.id}</button>
      {/each}
      </details>
    </section>
  </aside>
  <article>
    <div class="row bar">
      <button class="menu" aria-label="Inspector" onclick={()=>drawer=!drawer}><PanelLeft size={16}/></button>
      <small>index.html</small>
      <div class="tabs">
        <button aria-pressed={!mobile} onclick={()=>mobile=false}><Monitor size={15}/>Desktop</button>
        <button aria-pressed={mobile} onclick={()=>mobile=true}><Smartphone size={14}/>Mobile</button>
      </div>
      <small>rev {page.document.revision}</small>
    </div>
    <div class="ruler">{#each [390,768,1024,1440] as n}<small style:left={n/14.4+'%'}>{n}</small>{/each}</div>
    <div class="stage">
      <iframe bind:this={frame} class={{mobile}} title="Page preview" sandbox="allow-same-origin" srcdoc={page.html}></iframe>
    </div>
    <div class="dock">
      {#if message}<small role="status">{message}</small>{/if}
      <form onsubmit={e=>{e.preventDefault();run('patch')}}>
        <ScanLine size={17} color="var(--accent)"/><strong>DeltaLock</strong>
        <input aria-label="Patch prompt" placeholder={live?'Describe a change…':'Set the headline to…'} bind:value={patch}/>
        <button class="solid" disabled={busy||!patch.trim()||!atHead}>Apply</button>
      </form>
      <div class="row controls">
        <small>rev {page.document.revision}</small>
        <input aria-label="Revision scrubber" type="range" min="0" max={history.length-1} disabled={busy||history.length===1} bind:value={index}/>
        <small>rev {history[history.length-1].document.revision}</small>
        <button disabled={busy||!atHead||!index} onclick={()=>run('undo')}><Undo2 size={14}/>Undo</button>
        <button onclick={download}><Download size={14}/>Export HTML</button>
      </div>
    </div>
  </article>
</div>
<style>
  .forge {
    height: 100%;
    display: grid;
    grid-template-columns: 288px minmax(0, 1fr);
    position: relative;
  }
  aside {
    background: var(--deck);
    overflow: auto;
    border-right: 1px solid var(--line);
  }
  section {
    padding: 20px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    font-size: 34px;
  }
  label {
    display: block;
    margin: 24px 0 9px;
  }
  textarea {
    display: block;
    line-height: 1.6;
  }
  .presets,
  span,
  summary,
  form {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .presets {
    margin: 10px 0 16px;
  }
  .presets button {
    font-size: 11px;
    padding: 4px 9px;
    border: 1px solid var(--line);
  }
  .generate {
    background: var(--ink);
    color: var(--bg);
    width: 100%;
    height: 35px;
  }
  .generate:hover:not(:disabled) {
    background: var(--ink);
    color: var(--bg);
    opacity: 0.85;
  }
  summary {
    margin: 17px 0 7px;
    cursor: pointer;
    font-size: 12px;
  }
  .layer {
    justify-content: flex-start;
    width: calc(100% - 8px);
    margin-left: 8px;
    border-left: 1px solid var(--line);
    padding-left: 14px;
    border-radius: 0;
  }
  .layer[aria-pressed='true'] {
    border-color: var(--accent);
    background: #e84c2215;
  }
  article {
    display: grid;
    grid-template-rows: 46px 23px minmax(180px, 1fr) auto;
    min-height: 0;
    background: var(--stage);
    overflow: auto;
    grid-template-columns: minmax(0, 1fr);
  }
  .bar {
    padding: 0 22px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
  }
  .ruler {
    position: relative;
    margin: 0 4%;
    background: repeating-linear-gradient(90deg, var(--line) 0 1px, transparent 1px 8px) top/100% 6px
      no-repeat;
  }
  .ruler small {
    position: absolute;
    top: 7px;
    font-size: 9px;
    transform: translateX(-50%);
  }
  .stage {
    padding: 10px 4% 0;
    display: flex;
    justify-content: center;
    background: radial-gradient(var(--line) 0.8px, transparent 1px) center/16px 16px;
  }
  iframe {
    width: min(100%, 1440px);
    height: 100%;
    border: 0;
    box-shadow: 0 8px 36px #0002;
  }
  iframe.mobile {
    width: min(390px, 100%);
  }
  .dock {
    width: min(720px, 94%);
    margin: 14px auto;
    background: var(--face);
    border: 1px solid var(--line);
    box-shadow: 0 8px 30px #0003;
    border-radius: 10px;
    padding: 4px 10px;
  }
  form {
    padding: 6px;
    gap: 11px;
    border-bottom: 1px solid var(--line);
  }
  strong {
    font-weight: 500;
  }
  input {
    flex: 1;
    accent-color: var(--accent);
  }
  form input {
    padding: 6px 10px;
    border-left: 1px solid var(--line);
  }
  .controls {
    padding: 3px 5px 0;
  }
  .controls button {
    font-size: 12px;
  }
  .menu {
    display: none;
  }
  @media (max-width: 900px) {
    .forge {
      grid-template-columns: 100%;
    }
    aside {
      display: none;
    }
    aside.drawer {
      display: block;
      position: absolute;
      inset: 46px auto 0 0;
      width: 288px;
      z-index: 2;
    }
    .menu {
      display: flex;
    }
    .bar > small:first-of-type {
      display: none;
    }
  }
  @media (max-width: 540px) {
    .bar {
      padding: 0 4px;
    }
    strong,
    .controls small:nth-of-type(2) {
      display: none;
    }
    .controls button {
      padding: 7px 3px;
      font-size: 11px;
    }
    .controls {
      gap: 4px;
    }
    .dock {
      padding: 4px;
    }
  }
</style>
