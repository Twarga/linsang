You are building the Svelte 5 (runes mode: `$state`, `$derived`, `$effect`, `$props`) UI components for **Linsang Studio**, Twarga AI Labs' open-source local AI workbench ("One 1 GB brain. Interchangeable `.lnsg` lenses.").

Already created for you in `apps/studio/`:
- `package.json` (`svelte ^5`, `lucide-svelte ^0.511.0`, `@tauri-apps/api ^2`, `@tauri-apps/plugin-global-shortcut ^2`, `vite ^6`, `typescript ^5`)
- `src/lib/tokens.css` (all CSS variables, `.btn`, `.btn-primary`, `.btn-compact`, `.btn-ghost`, `.field`, `.keycap`, `.card`, `.muted-label`, `.tabular`, `.mono`)
- `src/lib/LinsangLogo.svelte` (`<LinsangLogo size={22} />`)
- `src/lib/types.ts` (all TypeScript types)
- `src/lib/fixtures.ts` (`CARTRIDGE_CATALOG`, `PREVIEW_TELEMETRY`, `SITEFORGE_PRESETS`, `PREVIEW_SITEFORGE`, `DOCVAULT_SAMPLES`, `PREVIEW_INVOICE`, `PREVIEW_HUMANVOICE_DRAFT`, `PREVIEW_HUMANVOICE_HISTORY`, `PREVIEW_KB_RESPONSE`, `PREVIEW_ROUTE_SAMPLES`)
- `src/lib/api.ts` (`api.{health,telemetry,packs,installPack,route,siteGenerate,sitePatch,siteUndo,docExtract,humanWrite,kbQuery,sandboxEval}`, `isTauriRuntime()`)

Hard design rules (strict `unslop` + `emil-design-eng`):
- Use ONLY CSS variables and classes from `src/lib/tokens.css` plus component-scoped `<style>`.
- Strict 4px spacing grid (`4, 8, 12, 16, 20, 24, 32, 40, 48px`). No arbitrary values like `13px`, `7px`, `11px` padding/margins.
- Sentence case everywhere. Zero uppercase tracked labels (`NAVIGATION`, `METRICS`, etc.). Zero emojis. Zero exclamation marks. Zero hype words (`supercharge`, `seamless`, `magic`, `unlock`, `AI-powered`). Zero trailing periods on short labels, headings, or buttons.
- Zero hue gradients, zero glows, zero colored shadows, zero `animate-pulse` / `animate-ping`, zero `transition: all`, zero `font-weight: 700/800/900` (stick to `400`, `500`, `600`).
- Use `lucide-svelte` line icons ONLY, `size={16}`, `strokeWidth={1.5}`, matching text role colors.
- Numbers/metrics/tables ALWAYS use `tabular-nums` (`.tabular` or `.mono`).
- `CommandOmnibox.svelte` MUST have `0 ms` open/close (ZERO CSS animation or transition!).
- Responsive: at narrow widths (`<= 760px`), stack panes cleanly and keep every button usable without horizontal overflow.
- Never include absolute local filesystem paths (`/home/...`).

Write these 10 files directly in `apps/studio/src/`:
1. `src/components/Sidebar.svelte` (248px rail: brand row with `<LinsangLogo size={22} />` + `Linsang` + mono `v0.1`; `Jump or route` button with `Alt` + `Space` keycaps; `Lenses` group: SiteForge/DocVault/HumanVoice/Knowledge with 36px rows, 4px gap, active `--bg-raised` + 2px left `--accent` bayonet bar; `Cartridges` list from `CARTRIDGE_CATALOG` with quiet mono size & 6px solid status dot; footer with `Attach .lnsg` and Dark/Light toggle)
2. `src/components/SiteForgeLens.svelte` (header with title `SiteForge`, mono `rev N`, verifier score `1.00`, `Export HTML` download button; left `340px` column with prompt textarea, preset buttons from `SITEFORGE_PRESETS`, primary `Generate page`, and DeltaLock Patch card with instruction input, `Apply patch`, `Undo`, and revision history list; right fluid preview stage with `Desktop`/`Mobile` toggle and clean bordered `<iframe sandbox="" srcdoc={html}>` sized `100%` or `390px`)
3. `src/components/DocVaultLens.svelte` (header with `DocVault`, `Table`/`JSON`/`CSV` segmented toggle, `Export CSV` button; left `360px` column with raw document textarea, `Invoice`/`POS Receipt`/`Contract` sample buttons, primary `Extract document`; right fluid pane showing metadata header with `Math verified` indicator + right-aligned `tabular-nums` ledger table for invoice/receipt or clean contract summary rows, plus raw JSON / CSV modes)
4. `src/components/HumanVoiceLens.svelte` (header with `HumanVoice` + live `tabular-nums` `N / 280` counter; compose card with spark textarea and `Draft post`; crisp typographic result card with quiet 4-cell slop audit row: `Hashtags: N`, `Hype phrases: N`, `Think leak: N`, `Length: N chars`, plus `Copy text`; recent drafts list)
5. `src/components/KnowledgeLens.svelte` (header with `Knowledge`, pack label `linsang-docs.lnsg-kb`, latency mono; search bar submitting on Enter/button; single-track token budget bar `token_count / token_budget tokens` with `--accent` fill; up to 3 clean cited evidence cards with article ID, section title, BM25 score, passage text)
6. `src/components/CommandOmnibox.svelte` (`0 ms` instant modal overlay — ZERO animation/transition! — input calling `api.route` with offline preview fallback using `PREVIEW_ROUTE_SAMPLES`, showing predicted lens label + confidence `tabular-nums` + quick lens jump list, Enter routes & switches lens, Escape closes)
7. `src/components/PacksModal.svelte` (clean modal to attach local `.lnsg` pack via `api.installPack(id, path)` + collapsible `Luau sandbox` panel calling `api.sandboxEval(script, parsedInput)` with JSON output)
8. `src/components/TelemetryBar.svelte` (`28px` bottom instrument strip: 6px dot + `Live` or `Preview mode`, `LFM3-1.7B Q4_K_M`, `RSS N MiB`, `X.X tok/s`, `TokenJump X.X%`, `PrefixFreeze HIT`, `AutoGear CPU AVX2` or GPU, `Air-gapped · 127.0.0.1` — single-line `12px` mono `tabular-nums`, graceful overflow clipping on mobile)
9. `src/App.svelte` (reads `?view=siteforge|docvault|humanvoice|knowledge|omnibox&theme=dark|light` URL params on mount; polls `api.health()` + `api.telemetry()` + `api.packs()` cleanly with fallback to `PREVIEW_TELEMETRY` tagged `live = false`; binds `Alt+Space`, `Ctrl+K`, `Escape`, and Tauri `"linsang:summon"` event when `isTauriRuntime()` is true; responsive sidebar toggle button on narrow screens)
10. Double-check Svelte 5 syntax (`$state`, `$derived`, `$effect`, `$props`, `onclick={...}` not `on:click`) and TypeScript strictness across every file!

Return a concise list of all files written and confirm zero Svelte 4 syntax or `transition: all` usage.
