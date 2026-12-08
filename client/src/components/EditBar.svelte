<!--
  Edit-mode header: where you are (page, folder, orientation), who sees this page (All devices /
  Only this tablet), grid size, Undo / Redo, Done. Replaces the top bar while editing. In the PC
  editor the orientation is a switch (`onorientation`), "this tablet" is the device being edited
  (none: the shared view, where a page can't be made device-only) and there is no Done.
-->
<script lang="ts">
  import { ui } from '../lib/icons';
  import type { Grid, Orientation, Scope } from '../lib/protocol';
  import Icon from './Icon.svelte';

  const MAX_CELLS = 12;

  let {
    pageName, path, orientation, scope, canShare = true, deviceLabel = 'this tablet', grid, canUndo, canRedo, busy,
    onscope, ongrid, onundo, onredo, oncustomise, ondone, onorientation, oncrumb,
  }: {
    pageName: string;
    /** Folder ids below the page. */
    path: string[];
    orientation: Orientation;
    scope: Scope;
    /** A device-only page that was never shared has no shared version to go back to. */
    canShare?: boolean;
    /** Who "Only …" means; `null` = no device (shared view): the page can't be made device-only. */
    deviceLabel?: string | null;
    /** Grid of the layout being edited (this orientation). */
    grid: Grid;
    canUndo: boolean;
    canRedo: boolean;
    /** An edit is on its way: steppers wait. */
    busy: boolean;
    /** Ask to switch who sees this page (the caller confirms). */
    onscope: (to: Scope) => void;
    ongrid: (cols: number, rows: number) => void;
    onundo: () => void;
    onredo: () => void;
    /** Open the Customise sheet (theme, wallpaper, performance). */
    oncustomise: () => void;
    /** Leave edit mode; no Done button without it. */
    ondone?: () => void;
    /** Switch the orientation being edited; without it the orientation is a badge. */
    onorientation?: (o: Orientation) => void;
    oncrumb: (depth: number) => void;
  } = $props();

  const only = $derived(deviceLabel ? `Only ${deviceLabel}` : 'Only this device');
</script>

<header class="bar">
  <div class="where">
    <span class="mode"><Icon node={ui.Pencil} size={14} stroke={2.4} />Editing</span>
    <nav class="crumbs" aria-label="Location">
      <button class="crumb" class:current={path.length === 0} onclick={() => oncrumb(0)}>{pageName || 'Page'}</button>
      {#each path as id, i (i)}
        <span class="sep"><Icon node={ui.ChevronRight} size={14} /></span>
        <button class="crumb" class:current={i === path.length - 1} onclick={() => oncrumb(i + 1)}>{id}</button>
      {/each}
    </nav>
    {#if !onorientation}
      <span class="badge" title="You are editing the {orientation} layout">
        <Icon node={orientation === 'landscape' ? ui.RectangleHorizontal : ui.RectangleVertical} size={15} />
        {orientation === 'landscape' ? 'Landscape' : 'Portrait'}
      </span>
    {/if}
  </div>

  <div class="tools">
    {#if onorientation}
      <div class="seg" role="radiogroup" aria-label="Layout to edit">
        <button role="radio" aria-checked={orientation === 'landscape'} title="Edit the landscape layout" onclick={() => orientation !== 'landscape' && onorientation('landscape')}>
          <Icon node={ui.RectangleHorizontal} size={17} />Landscape
        </button>
        <button role="radio" aria-checked={orientation === 'portrait'} title="Edit the portrait layout" onclick={() => orientation !== 'portrait' && onorientation('portrait')}>
          <Icon node={ui.RectangleVertical} size={17} />Portrait
        </button>
      </div>
    {/if}

    <div class="seg" role="radiogroup" aria-label="Who sees this page">
      <button
        role="radio"
        aria-checked={scope === 'shared'}
        disabled={!canShare}
        title={canShare ? undefined : `This page only exists on ${deviceLabel ?? 'one device'}`}
        onclick={() => scope !== 'shared' && onscope('shared')}
      >
        <Icon node={ui.Globe} size={17} />All devices
      </button>
      <button
        role="radio"
        aria-checked={scope === 'device'}
        disabled={!deviceLabel}
        title={deviceLabel ? undefined : 'Pick a device to give it pages of its own'}
        onclick={() => scope !== 'device' && onscope('device')}
      >
        <Icon node={ui.Tablet} size={17} /><span class="only">{only}</span>
      </button>
    </div>

    <div class="steppers">
      <div class="stepper" role="group" aria-label="Columns">
        <button aria-label="Fewer columns" disabled={busy || grid.cols <= 1} onclick={() => ongrid(grid.cols - 1, grid.rows)}><Icon node={ui.Minus} size={16} /></button>
        <span class="num"><b>{grid.cols}</b><small>cols</small></span>
        <button aria-label="More columns" disabled={busy || grid.cols >= MAX_CELLS} onclick={() => ongrid(grid.cols + 1, grid.rows)}><Icon node={ui.Plus} size={16} /></button>
      </div>
      <div class="stepper" role="group" aria-label="Rows">
        <button aria-label="Fewer rows" disabled={busy || grid.rows <= 1} onclick={() => ongrid(grid.cols, grid.rows - 1)}><Icon node={ui.Minus} size={16} /></button>
        <span class="num"><b>{grid.rows}</b><small>rows</small></span>
        <button aria-label="More rows" disabled={busy || grid.rows >= MAX_CELLS} onclick={() => ongrid(grid.cols, grid.rows + 1)}><Icon node={ui.Plus} size={16} /></button>
      </div>
    </div>

    <div class="history">
      <button class="icon" aria-label="Undo" disabled={!canUndo} onclick={onundo}><Icon node={ui.Undo2} size={20} /></button>
      <button class="icon" aria-label="Redo" disabled={!canRedo} onclick={onredo}><Icon node={ui.Redo2} size={20} /></button>
    </div>

    <button class="icon" aria-label="Customise" onclick={oncustomise}><Icon node={ui.Palette} size={20} /></button>

    {#if ondone}
      <button class="done" onclick={ondone}><Icon node={ui.Check} size={19} stroke={2.6} />Done</button>
    {/if}
  </div>
</header>

<style>
  .bar {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 16px;
    min-height: 52px;
    animation: bar-in 320ms var(--ease-out) backwards;
  }
  .where, .tools { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .where { flex: 1 1 220px; }
  .tools { flex-wrap: wrap; justify-content: flex-end; }

  .mode {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: 99px;
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 0 22px -4px var(--accent-glow);
  }
  .crumbs { display: flex; align-items: center; gap: 2px; min-width: 0; overflow: hidden; white-space: nowrap; }
  .crumb { padding: 6px; border-radius: 8px; font-size: 16px; font-weight: 600; color: var(--faint); overflow: hidden; text-overflow: ellipsis; }
  .crumb.current { color: var(--text); font-weight: 800; letter-spacing: -0.01em; }
  .sep { color: var(--faint); opacity: 0.6; }
  .badge {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 700;
    color: var(--muted);
    background: var(--chrome-bg);
    border: 1px solid var(--line);
  }

  /* Chrome chips: glass over the wallpaper, like the top bar's buttons. */
  .seg, .stepper, .icon {
    background: var(--chrome-bg);
    -webkit-backdrop-filter: blur(12px) saturate(1.3);
    backdrop-filter: blur(12px) saturate(1.3);
    border: 1px solid var(--line);
    box-shadow: inset 0 1px 0 var(--sheen);
  }
  .seg { display: flex; padding: 3px; border-radius: 15px; gap: 2px; }
  .seg button {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 40px;
    padding: 0 14px;
    border-radius: 12px;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
    transition: background-color 220ms var(--ease-out), color 220ms var(--ease-out);
  }
  .seg button:disabled { opacity: 0.4; }
  .only { max-width: 16ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .seg button[aria-checked='true'] { color: var(--text); background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line-2); }
  .seg button[aria-checked='true'] :global(svg) { color: var(--accent-ink); }

  .steppers { display: flex; gap: 8px; }
  .stepper { display: flex; align-items: center; height: 46px; padding: 0 3px; border-radius: 15px; }
  .stepper button {
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border-radius: 12px;
    color: var(--muted);
    transition: transform 140ms var(--ease-out);
  }
  .stepper button:active:not(:disabled) { transform: scale(0.9); color: var(--text); }
  .stepper button:disabled, .icon:disabled { opacity: 0.35; }
  .num { min-width: 38px; display: flex; flex-direction: column; align-items: center; line-height: 1; gap: 2px; }
  .num b { font-size: 16px; font-weight: 800; font-variant-numeric: tabular-nums; }
  .num small { font-size: 9.5px; font-weight: 700; letter-spacing: 0.1em; text-transform: uppercase; color: var(--faint); }

  .history { display: flex; gap: 8px; }
  .icon {
    width: 46px;
    height: 46px;
    display: grid;
    place-items: center;
    border-radius: 15px;
    color: var(--text);
    transition: transform 140ms var(--ease-out), opacity 200ms var(--ease-out);
  }
  .icon:active:not(:disabled) { transform: scale(0.92); }

  .done {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 46px;
    padding: 0 20px;
    border-radius: 15px;
    font-size: 15px;
    font-weight: 800;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 8px 24px -10px var(--accent-glow);
    transition: transform 140ms var(--ease-out);
  }
  .done:active { transform: scale(0.95); }

  /* Tablet held upright: the tools share one row under the title. */
  @media (max-width: 900px) {
    .where { flex-basis: 100%; }
    .tools { flex: 1; justify-content: space-between; gap: 8px; }
    .seg button { padding: 0 10px; }
    .stepper button { width: 36px; }
    .done { padding: 0 16px; }
  }
  @keyframes bar-in { from { opacity: 0; transform: translateY(-6px); } }
</style>
