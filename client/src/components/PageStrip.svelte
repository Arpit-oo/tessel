<!--
  Edit-mode page switcher: tap a page to go there; the current page has Rename and Delete; "+"
  adds a page (name, and whether only this tablet gets it). `vertical`: a list (PC editor sidebar).
-->
<script lang="ts">
  import { ui } from '../lib/icons';
  import type { PageInfo } from '../lib/protocol';
  import Icon from './Icon.svelte';
  import Sheet from './Sheet.svelte';

  let { pages, current, deviceLabel = 'this tablet', vertical = false, onswitch, onadd, onrename, ondelete }: {
    pages: PageInfo[];
    /** Who "Only …" means; `null` (PC editor, shared view): new pages are for all devices. */
    deviceLabel?: string | null;
    vertical?: boolean;
    /** Key of the page on screen. */
    current: string;
    onswitch: (key: string) => void;
    /** Resolves to an error message, or null when the page was added. */
    onadd: (name: string, deviceOnly: boolean) => Promise<string | null>;
    onrename: (key: string, name: string) => Promise<string | null>;
    ondelete: (page: PageInfo) => void;
  } = $props();

  /** The open sheet: add a page, or rename one. */
  let sheet = $state<{ mode: 'add' } | { mode: 'rename'; page: PageInfo } | null>(null);
  let name = $state('');
  let deviceOnly = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement | undefined = $state();

  function openAdd() {
    sheet = { mode: 'add' };
    name = '';
    deviceOnly = false;
    error = null;
  }
  function openRename(page: PageInfo) {
    sheet = { mode: 'rename', page };
    name = page.name;
    error = null;
  }
  $effect(() => { if (sheet) queueMicrotask(() => input?.focus()); });

  /** Always closable: an answer for a sheet that's gone is dropped. */
  function close() {
    sheet = null;
    busy = false;
  }

  async function submit(e: Event) {
    e.preventDefault();
    const mine = sheet;
    if (!mine || busy) return;
    const n = name.trim();
    if (!n) { error = 'A page needs a name'; return; }
    busy = true;
    error = null;
    const err = mine.mode === 'add' ? await onadd(n, deviceOnly && !!deviceLabel) : await onrename(mine.page.key, n);
    if (sheet !== mine) return;
    busy = false;
    error = err;
    if (!err) sheet = null;
  }
</script>

<nav class="strip" class:vertical aria-label="Pages">
  {#each pages as p (p.key)}
    {@const on = p.key === current}
    <div class="page" class:on>
      <button class="name" aria-current={on ? 'page' : undefined} onclick={() => !on && onswitch(p.key)}>
        {#if p.scope === 'device'}<span class="dev" title="Only {deviceLabel ?? 'this device'}"><Icon node={ui.Tablet} size={13} /></span>{/if}
        <span class="label">{p.name || p.key}</span>
      </button>
      {#if on}
        <button class="mini" aria-label="Rename page" onclick={() => openRename(p)}><Icon node={ui.PenLine} size={16} /></button>
        <button class="mini danger" aria-label="Delete page" onclick={() => ondelete(p)}><Icon node={ui.Trash} size={16} /></button>
      {/if}
    </div>
  {/each}
  <button class="add" aria-label="Add page" onclick={openAdd}><Icon node={ui.Plus} size={18} stroke={2.4} />Page</button>
</nav>

<Sheet open={sheet != null} title={sheet?.mode === 'rename' ? 'Rename page' : 'New page'} onclose={close}>
  <form class="form" onsubmit={submit}>
    <label class="field">
      <span class="k">Name</span>
      <input bind:this={input} bind:value={name} maxlength="40" placeholder="Games, Stream, Work…" autocomplete="off" />
    </label>
    {#if sheet?.mode === 'add' && deviceLabel}
      <div class="row">
        <div>
          <span class="t">Only {deviceLabel}</span>
          <span class="s">{deviceOnly ? `Only ${deviceLabel} gets the page. Your other devices won’t see it.` : 'Every paired device gets the page.'}</span>
        </div>
        <button type="button" class="switch" role="switch" aria-checked={deviceOnly} aria-label="Only {deviceLabel}" onclick={() => (deviceOnly = !deviceOnly)}>
          <span class="knob"></span>
        </button>
      </div>
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" class="btn" onclick={close}>Cancel</button>
      <button type="submit" class="btn primary" disabled={busy}>
        {sheet?.mode === 'rename' ? (busy ? 'Renaming…' : 'Rename') : busy ? 'Adding…' : 'Add page'}
      </button>
    </div>
  </form>
</Sheet>

<style>
  .strip {
    min-width: 0;
    height: 84px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border-radius: 20px;
    overflow-x: auto;
    scrollbar-width: none;
    background: var(--chrome-bg);
    -webkit-backdrop-filter: blur(14px) saturate(1.3);
    backdrop-filter: blur(14px) saturate(1.3);
    border: 1px solid var(--line);
    box-shadow: inset 0 1px 0 var(--sheen);
  }
  .strip::-webkit-scrollbar { display: none; }
  .label { overflow: hidden; text-overflow: ellipsis; }

  /* PC editor sidebar: one page per row, the current one with its tools on the right. */
  .strip.vertical {
    height: auto;
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
    padding: 0;
    overflow: visible;
    background: none;
    border: 0;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .vertical .page { height: 44px; padding: 0 4px 0 0; border-radius: 12px; }
  .vertical .name { flex: 1; min-width: 0; height: 40px; font-size: 14px; border-radius: 10px; }
  .vertical .page:not(.on):hover { background: var(--surface); }
  .vertical .mini { width: 34px; height: 34px; border-radius: 9px; }
  .vertical .mini:hover { color: var(--text); background: var(--surface-2); }
  .vertical .mini.danger:hover { color: var(--danger); }
  .vertical .add { height: 42px; margin-top: 6px; justify-content: center; font-size: 13.5px; }
  .vertical .add:hover { background: var(--accent-soft); }
  .page {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    height: 56px;
    padding: 0 4px;
    border-radius: 16px;
    border: 1px solid transparent;
    transition: background-color 220ms var(--ease-out), border-color 220ms var(--ease-out);
  }
  .page.on { background: var(--surface-2); border-color: var(--line-2); }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 48px;
    padding: 0 12px;
    border-radius: 12px;
    font-size: 15px;
    font-weight: 700;
    color: var(--muted);
    white-space: nowrap;
  }
  .on .name { color: var(--text); }
  .dev { color: var(--accent-ink); display: grid; }
  .mini {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 12px;
    color: var(--muted);
    transition: transform 140ms var(--ease-out);
    animation: mini-in 260ms var(--ease-out) backwards;
  }
  .mini:active { transform: scale(0.9); color: var(--text); }
  .mini.danger:active { color: var(--danger); }
  .add {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 48px;
    padding: 0 16px;
    border-radius: 14px;
    font-size: 14px;
    font-weight: 700;
    color: var(--accent-ink);
    border: 1px dashed color-mix(in oklab, var(--accent) 50%, transparent);
    transition: transform 140ms var(--ease-out);
  }
  .add:active { transform: scale(0.95); }

  .form { display: flex; flex-direction: column; gap: 24px; }
  .field { display: flex; flex-direction: column; gap: 10px; }
  .k { font-size: 11px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  input {
    height: 60px;
    padding: 0 20px;
    border-radius: 16px;
    font: inherit;
    font-size: 19px;
    font-weight: 600;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line-2);
    outline: none;
    transition: border-color 200ms var(--ease-out), box-shadow 200ms var(--ease-out);
  }
  input:focus { border-color: var(--accent); box-shadow: 0 0 0 4px var(--accent-soft); }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 20px 24px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .row > div { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .t { font-size: 17px; font-weight: 700; }
  .s { font-size: 14px; color: var(--muted); }
  .switch {
    flex: none;
    width: 64px;
    height: 36px;
    padding: 4px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: background-color 200ms var(--ease-out);
  }
  .knob { display: block; width: 26px; height: 26px; border-radius: 50%; background: var(--text); transition: transform 200ms var(--ease-out); }
  .switch[aria-checked='true'] { background: var(--accent); border-color: transparent; }
  .switch[aria-checked='true'] .knob { transform: translateX(28px); background: var(--on-accent); }
  .err { margin: 0; color: var(--danger); font-weight: 600; font-size: 15px; }
  .actions { display: flex; justify-content: flex-end; flex-wrap: wrap; gap: 16px; }
  .btn {
    min-height: 56px;
    padding: 0 28px;
    border-radius: 16px;
    font-size: 16px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--line-2);
    transition: transform 160ms var(--ease-out);
  }
  .btn:active:not(:disabled) { transform: scale(0.97); }
  .btn:disabled { opacity: 0.6; }
  .btn.primary { color: var(--on-accent); background: var(--accent); border-color: transparent; }
  @keyframes mini-in { from { opacity: 0; transform: scale(0.8); } }
</style>
