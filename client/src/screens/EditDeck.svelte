<!--
  Edit mode: the deck as a board of cells. Drag a card to move it (snaps with a ghost; onto a
  same-size card = swap; elsewhere taken = red, refused), drag its corner to resize, tap it or an
  empty "+" for the card editor, drag cards in from / out to the "Not placed" tray. Header: page,
  orientation, scope, grid size, Undo / Redo, Done. Footer: pages and the tray.

  Cards are absolutely placed with transforms so every change (drop, swap, a snapshot from another
  device) glides with the ease-out transition. A drop shows its result at once and keeps it until
  the host's answer: refused → it glides back; accepted → until the new snapshot is in.
-->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';
  import EditBar from '../components/EditBar.svelte';
  import Icon from '../components/Icon.svelte';
  import PageStrip from '../components/PageStrip.svelte';
  import Sheet from '../components/Sheet.svelte';
  import Tile from '../components/Tile.svelte';
  import Tray from '../components/Tray.svelte';
  import CardEditor from '../sheets/CardEditor.svelte';
  import { ops, targetOf, type CardRequest, type Editor, type EditResult } from '../lib/edit';
  import { canPlace, clampResize, dropPos, emptyCells, swapPartner, type Box, type Cell, type Fit } from '../lib/editgrid';
  import { buzz } from '../lib/haptics';
  import { ui } from '../lib/icons';
  import { cellSize, layoutFor, type Viewport } from '../lib/layout';
  import type { ClientMsg, EditOp, PageInfo, Scope, Snapshot, TileView } from '../lib/protocol';

  let { snap, viewport, editor, edit, send, oncustomise, ondone }: {
    snap: Snapshot;
    viewport: Viewport;
    editor: Editor;
    /** Reactive mirror of the editor's state. */
    edit: { canUndo: boolean; canRedo: boolean; ready: boolean };
    send: (m: ClientMsg) => void;
    oncustomise: () => void;
    ondone: () => void;
  } = $props();

  /** Finger travel before a press on a card becomes a drag (less = a tap, which opens the card). */
  const DRAG_SLOP = 8;
  /** How long a dropped card stays above the others while it glides into place. */
  const SETTLE_MS = 420;
  const noop = () => {};

  const layout = $derived(layoutFor(snap, viewport));
  const grid = $derived({ cols: Math.max(1, layout.grid.cols), rows: Math.max(1, layout.grid.rows) });
  const gap = $derived(snap.theme.gap);
  const target = $derived(targetOf(snap, layout.orientation));
  const levelKey = $derived(`${snap.profile}/${snap.path.join('/')}/${layout.orientation}`);

  let stageW = $state(0);
  let stageH = $state(0);
  const cell = $derived(cellSize(stageW, stageH, grid, gap));
  const boardW = $derived(grid.cols * cell.w + (grid.cols - 1) * gap);
  const boardH = $derived(grid.rows * cell.h + (grid.rows - 1) * gap);
  const xy = (pos: Cell) => ({ x: pos[0] * (cell.w + gap), y: pos[1] * (cell.h + gap) });
  const size = (span: Cell) => ({ w: span[0] * cell.w + (span[0] - 1) * gap, h: span[1] * cell.h + (span[1] - 1) * gap });

  let boardEl: HTMLElement | undefined = $state();
  let trayEl: HTMLElement | undefined = $state();

  // ── What is on screen: the snapshot, plus the last drop until the host has answered. ──

  /** A card's spot in this layout; `null` = taken off it (to the tray). */
  type Spot = { pos: Cell; span: Cell } | null;
  let pending = $state<{ spots: Record<string, Spot>; placed: TileView[]; until: number | null } | null>(null);

  const placed = $derived.by(() => {
    if (!pending) return layout.tiles;
    const p = pending;
    const tiles = layout.tiles
      .filter((t) => p.spots[t.id] !== null)
      .map((t) => { const s = p.spots[t.id]; return s ? { ...t, pos: s.pos, span: s.span } : t; });
    for (const t of p.placed) if (!tiles.some((x) => x.id === t.id)) tiles.push(t);
    return tiles;
  });
  const trayTiles = $derived.by(() => {
    const all = snap.unplaced[layout.orientation];
    if (!pending) return all;
    const p = pending;
    const list = all.filter((t) => !p.placed.some((x) => x.id === t.id));
    for (const t of layout.tiles) if (p.spots[t.id] === null && !list.some((x) => x.id === t.id)) list.push(t);
    return list;
  });

  async function commit(op: EditOp, over: { spots?: Record<string, Spot>; placed?: TileView[] }) {
    pending = { spots: over.spots ?? {}, placed: over.placed ?? [], until: null };
    const r = await editor.sendEdit(op);
    if (!r.ok || editor.hasSnapshot(r.rev)) pending = null;
    else if (pending) pending.until = r.rev!;
  }
  $effect(() => {
    if (pending?.until != null && snap.rev >= pending.until) pending = null;
  });

  // ── Dragging ──

  type Drag =
    | { kind: 'move'; id: string; span: Cell; origin: Cell; start: Pt; d: Pt; pos: Cell; fit: Fit | 'tray'; live: boolean }
    | { kind: 'resize'; id: string; pos: Cell; from: Cell; start: Pt; span: Cell }
    | { kind: 'tray'; tile: TileView; span: Cell; start: Pt; grab: Pt; at: Pt; pos: Cell | null; fit: Fit; live: boolean };
  type Pt = { x: number; y: number };

  let drag = $state<Drag | null>(null);
  let pointer: number | null = null;
  /** The card just dropped: stays on top while it glides home. */
  let settling = $state<string | null>(null);
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  /** Cards dropped in from the tray: where they start their glide, relative to their cell. */
  const arrivals: Record<string, Pt> = {};

  const partner = $derived(
    drag?.kind === 'move' && drag.live && drag.fit === 'swap' ? swapPartner(placed, drag.id, drag.pos, drag.span) : null,
  );
  /** Placed cards as drawn: a resize in progress, a swap partner previewing its new spot. */
  const shown = $derived(
    placed.map((t) => {
      if (drag?.kind === 'resize' && drag.id === t.id) return { ...t, span: drag.span };
      if (partner && drag?.kind === 'move' && t.id === partner.id) return { ...t, pos: drag.origin };
      return t;
    }),
  );
  const empty = $derived(emptyCells(placed, grid));
  const cells = $derived(Array.from({ length: grid.cols * grid.rows }, (_, i): Cell => [i % grid.cols, Math.floor(i / grid.cols)]));

  const same = (a: Cell, b: Cell) => a[0] === b[0] && a[1] === b[1];
  const lifted = (id: string) =>
    drag != null && drag.kind !== 'tray' && drag.id === id && (drag.kind === 'resize' || drag.live);

  function slotAt(t: TileView): Pt {
    if (drag?.kind === 'move' && drag.live && drag.id === t.id) {
      const o = xy(drag.origin);
      return { x: o.x + drag.d.x, y: o.y + drag.d.y };
    }
    return xy(t.pos);
  }

  /** Ghost: where the card would land. */
  const ghost = $derived.by(() => {
    if (drag?.kind === 'move' && drag.live && drag.fit !== 'tray') return { pos: drag.pos, span: drag.span, fit: drag.fit };
    if (drag?.kind === 'tray' && drag.live && drag.pos) return { pos: drag.pos, span: drag.span, fit: drag.fit };
    return null;
  });

  function box(): Box {
    const r = boardEl!.getBoundingClientRect();
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  }
  function overTray(p: Pt): boolean {
    const r = trayEl?.getBoundingClientRect();
    return !!r && p.x >= r.left && p.x <= r.right && p.y >= r.top && p.y <= r.bottom;
  }

  function listen(e: PointerEvent) {
    pointer = e.pointerId;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onCancel);
  }
  function unlisten() {
    pointer = null;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', onCancel);
  }
  onDestroy(() => { unlisten(); clearTimeout(settleTimer); });

  const canStart = (e: PointerEvent) => pointer == null && e.button === 0 && edit.ready && boardEl != null;

  function cardDown(e: PointerEvent, t: TileView) {
    if (!canStart(e)) return;
    const start = { x: e.clientX, y: e.clientY };
    drag = { kind: 'move', id: t.id, span: t.span, origin: t.pos, start, d: { x: 0, y: 0 }, pos: t.pos, fit: 'ok', live: false };
    listen(e);
  }
  function handleDown(e: PointerEvent, t: TileView) {
    e.stopPropagation();
    if (!canStart(e)) return;
    drag = { kind: 'resize', id: t.id, pos: t.pos, from: t.span, start: { x: e.clientX, y: e.clientY }, span: t.span };
    buzz('tick');
    listen(e);
  }
  function trayDown(tile: TileView, e: PointerEvent, el: HTMLElement) {
    if (!canStart(e)) return;
    const r = el.getBoundingClientRect();
    const span: Cell = [Math.min(Math.max(1, tile.span[0]), grid.cols), Math.min(Math.max(1, tile.span[1]), grid.rows)];
    const start = { x: e.clientX, y: e.clientY };
    const grab = { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
    drag = { kind: 'tray', tile, span, start, grab, at: start, pos: null, fit: 'blocked', live: false };
    listen(e);
  }

  function onMove(e: PointerEvent) {
    const d = drag;
    if (e.pointerId !== pointer || !d) return;
    const p = { x: e.clientX, y: e.clientY };
    const dx = p.x - d.start.x;
    const dy = p.y - d.start.y;
    if (d.kind === 'move') {
      if (!d.live) {
        if (Math.hypot(dx, dy) < DRAG_SLOP) return;
        d.live = true;
        buzz('tick');
      }
      d.d = { x: dx, y: dy };
      if (overTray(p)) {
        if (d.fit !== 'tray') buzz('tick');
        d.fit = 'tray';
        return;
      }
      const b = box();
      const o = xy(d.origin);
      const pos = dropPos({ x: b.left + o.x + dx, y: b.top + o.y + dy }, b, grid, d.span, gap);
      if (!same(pos, d.pos) || d.fit === 'tray') buzz('tick');
      d.pos = pos;
      d.fit = canPlace(placed, d.id, pos, d.span, grid);
    } else if (d.kind === 'resize') {
      const want: Cell = [d.from[0] + Math.round(dx / (cell.w + gap)), d.from[1] + Math.round(dy / (cell.h + gap))];
      const span = clampResize(placed, d.id, d.pos, want, grid);
      if (!same(span, d.span)) buzz('tick');
      d.span = span;
    } else {
      if (!d.live) {
        if (Math.hypot(dx, dy) < DRAG_SLOP) return;
        d.live = true;
        buzz('tick');
      }
      d.at = p;
      const b = box();
      const sz = size(d.span);
      const corner = { x: p.x - d.grab.x * sz.w, y: p.y - d.grab.y * sz.h };
      const inside = p.x >= b.left - gap && p.x <= b.left + b.width + gap && p.y >= b.top - gap && p.y <= b.top + b.height + gap;
      const pos = inside ? dropPos(corner, b, grid, d.span, gap) : null;
      if (pos && (!d.pos || !same(pos, d.pos))) buzz('tick');
      d.pos = pos;
      d.fit = pos ? canPlace(placed, d.tile.id, pos, d.span, grid) : 'blocked';
    }
  }

  function settle(id: string) {
    settling = id;
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => (settling = null), SETTLE_MS);
  }

  function onUp(e: PointerEvent) {
    const d = drag;
    if (e.pointerId !== pointer || !d) return;
    unlisten();
    if (d.kind === 'move') {
      if (!d.live) {
        drag = null;
        openCardEditor({ mode: 'edit', id: d.id });
        return;
      }
      settle(d.id);
      const swapWith = partner;
      if (d.fit === 'tray') {
        void commit(ops.unplace(target, d.id), { spots: { [d.id]: null } });
      } else if (d.fit === 'ok' && !same(d.pos, d.origin)) {
        void commit(ops.move(target, d.id, d.pos), { spots: { [d.id]: { pos: d.pos, span: d.span } } });
      } else if (d.fit === 'swap' && swapWith) {
        void commit(ops.swap(target, d.id, swapWith.id), {
          spots: { [d.id]: { pos: d.pos, span: d.span }, [swapWith.id]: { pos: d.origin, span: swapWith.span } },
        });
      }
    } else if (d.kind === 'resize') {
      settle(d.id);
      if (!same(d.span, d.from)) void commit(ops.resize(target, d.id, d.span), { spots: { [d.id]: { pos: d.pos, span: d.span } } });
    } else if (d.live && d.pos && d.fit === 'ok') {
      // The card glides from under the finger into its cell.
      const b = box();
      const sz = size(d.span);
      const cellAt = xy(d.pos);
      arrivals[d.tile.id] = { x: d.at.x - d.grab.x * sz.w - (b.left + cellAt.x), y: d.at.y - d.grab.y * sz.h - (b.top + cellAt.y) };
      settle(d.tile.id);
      void commit(ops.place(target, d.tile.id, d.pos, d.span), { placed: [{ ...d.tile, pos: d.pos, span: d.span }] });
    }
    drag = null;
  }
  function onCancel(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    unlisten();
    drag = null;
  }

  function arrive(_node: Element, from: Pt | undefined): TransitionConfig {
    // Svelte passes `{}` when there are no params: only a real offset glides.
    if (typeof from?.x !== 'number') return { duration: 0 };
    return { duration: 380, easing: cubicOut, css: (_t, u) => `translate: ${from.x * u}px ${from.y * u}px;` };
  }

  // A new level, orientation or page drops whatever was half done.
  let calm = $state(false);
  $effect(() => {
    void levelKey;
    // Redo re-sends an op for a page and layout: only offer it where it was made.
    editor.clearRedo();
    unlisten();
    drag = null;
    pending = null;
    for (const k of Object.keys(arrivals)) delete arrivals[k];
    // Cards play their entrance once; after that, cards that appear (a renamed id, a card from the
    // tray) are simply there.
    calm = false;
    const t = setTimeout(() => (calm = true), 700);
    return () => clearTimeout(t);
  });

  // ── Card editor: a tapped card or an empty "+" cell. ──

  let cardReq = $state<CardRequest | null>(null);
  function openCardEditor(req: CardRequest) {
    if (!edit.ready) return;
    cardReq = req;
  }
  // Another page or folder: the request no longer points at this level. (Not on orientation: an
  // on-screen keyboard can make a portrait screen briefly "landscape" while typing in the sheet.)
  const pageKey = $derived(`${snap.profile}/${snap.path.join('/')}`);
  $effect(() => { void pageKey; cardReq = null; });

  // ── Header and pages ──

  function nav(cmd: Extract<ClientMsg, { t: 'nav' }>['cmd']) {
    send({ t: 'nav', cmd });
  }
  function toCrumb(depth: number) {
    for (let i = depth; i < snap.path.length; i++) nav('back');
  }

  /** A confirm sheet: a question and one or more ways to answer it (plus Cancel). */
  type Choice = { label: string; danger: boolean; run: () => Promise<EditResult> };
  let confirmBox = $state<{ title: string; body: string; choices: Choice[] } | null>(null);
  let confirmBusy = $state<string | null>(null);
  let confirmError = $state<string | null>(null);

  function ask(c: NonNullable<typeof confirmBox>) {
    confirmBox = c;
    confirmBusy = null;
    confirmError = null;
  }
  /** Always closable: an answer that arrives after the sheet is gone is simply dropped here. */
  function closeConfirm() {
    confirmBox = null;
    confirmBusy = null;
  }
  async function choose(c: Choice) {
    const box = confirmBox;
    if (!box || confirmBusy) return;
    confirmBusy = c.label;
    confirmError = null;
    const r = await c.run();
    if (confirmBox !== box) return;
    confirmBusy = null;
    if (r.ok) confirmBox = null;
    else confirmError = r.msg ?? 'That didn’t work';
  }

  const pageName = $derived(snap.profile_name || snap.profile);
  /** This page's entry: whether a shared page by its key exists. */
  const page = $derived(snap.pages.find((p) => p.key === snap.profile));

  function askScope(to: Scope) {
    const key = snap.profile;
    if (to === 'device')
      ask({
        title: 'Only this tablet',
        body: `Make “${pageName}” this tablet’s own copy? From now on, changes you make here stay on this tablet, and changes made on other devices won’t show up here.`,
        choices: [{ label: 'Make a copy for this tablet', danger: false, run: () => editor.sendEdit(ops.forkPage(key), { quiet: true }) }],
      });
    else
      ask({
        title: 'Back to all devices',
        body: `Use the shared “${pageName}” again? This tablet’s own copy, and every change made in it, will be deleted.`,
        choices: [{ label: 'Use the shared page', danger: true, run: () => editor.sendEdit(ops.unforkPage(key), { quiet: true }) }],
      });
  }

  function askDelete(p: PageInfo) {
    const name = p.name || p.key;
    const deleteAll: Choice = {
      label: 'Delete for all devices',
      danger: true,
      run: () => editor.sendEdit(ops.deletePage(p.key), { quiet: true }),
    };
    if (p.scope === 'shared')
      ask({
        title: 'Delete for all devices?',
        body: `“${name}” and all its cards will be deleted on every device that shows it.`,
        choices: [deleteAll],
      });
    else if (p.shared)
      // This tablet's copy of a shared page: drop just the copy, or the page everywhere.
      ask({
        title: `Delete “${name}”?`,
        body: `This tablet has its own copy of “${name}”, and the page is also shared with your other devices. Go back to the shared version to drop only this tablet’s copy, or delete the page everywhere.`,
        choices: [
          { label: 'Back to shared version', danger: false, run: () => editor.sendEdit(ops.unforkPage(p.key), { quiet: true }) },
          deleteAll,
        ],
      });
    else
      ask({
        title: 'Delete this page?',
        body: `“${name}” is only on this tablet. It and all its cards will be deleted.`,
        choices: [{ label: 'Delete page', danger: true, run: () => editor.sendEdit(ops.deletePage(p.key), { quiet: true }) }],
      });
  }

  /** After adding a page: the page keys before it, so the new one can be opened when it shows up. */
  let goToNew = $state<Set<string> | null>(null);
  async function addPage(name: string, deviceOnly: boolean): Promise<string | null> {
    const before = new Set(snap.pages.map((p) => p.key));
    const r = await editor.sendEdit(ops.addPage(name, deviceOnly), { quiet: true });
    if (!r.ok) return r.msg ?? 'Couldn’t add the page';
    goToNew = before;
    return null;
  }
  $effect(() => {
    const before = goToNew;
    if (!before) return;
    const fresh = snap.pages.find((p) => !before.has(p.key));
    if (fresh) {
      goToNew = null;
      nav({ profile: fresh.key });
    }
  });
  async function renamePage(key: string, name: string): Promise<string | null> {
    const r = await editor.sendEdit(ops.renamePage(key, name), { quiet: true });
    return r.ok ? null : (r.msg ?? 'Couldn’t rename the page');
  }

  function setGrid(cols: number, rows: number) {
    if (edit.ready) void editor.sendEdit(ops.setGrid(target, cols, rows));
  }
</script>

<div class="edit">
  <EditBar
    {pageName}
    path={snap.path}
    orientation={layout.orientation}
    scope={snap.scope}
    canShare={snap.scope === 'shared' || (page?.shared ?? true)}
    grid={layout.grid}
    canUndo={edit.canUndo && drag == null}
    canRedo={edit.canRedo && drag == null}
    busy={!edit.ready}
    onscope={askScope}
    ongrid={setGrid}
    onundo={() => void editor.undo()}
    onredo={() => void editor.redo()}
    {oncustomise}
    {ondone}
    oncrumb={toCrumb}
  />

  <div class="stage" bind:clientWidth={stageW} bind:clientHeight={stageH}>
    {#key levelKey}
      <div
        class="board"
        class:calm
        class:holding={drag != null && (drag.kind === 'resize' || drag.live)}
        bind:this={boardEl}
        style:width="{boardW}px"
        style:height="{boardH}px"
        oncontextmenu={(e) => e.preventDefault()}
        role="application"
        aria-label="Edit {pageName}"
      >
        {#each cells as c (`${c[0]},${c[1]}`)}
          {@const at = xy(c)}
          <div class="cell" style:transform="translate({at.x}px, {at.y}px)" style:width="{cell.w}px" style:height="{cell.h}px"></div>
        {/each}
        {#each empty as c (`${c[0]},${c[1]}`)}
          {@const at = xy(c)}
          <button
            class="plus"
            aria-label="Add a card here"
            style:transform="translate({at.x}px, {at.y}px)"
            style:width="{cell.w}px"
            style:height="{cell.h}px"
            onclick={() => openCardEditor({ mode: 'new', pos: c })}
          >
            <span><Icon node={ui.Plus} size={20} stroke={2.2} /></span>
          </button>
        {/each}

        {#if ghost}
          {@const at = xy(ghost.pos)}
          {@const sz = size(ghost.span)}
          <div class="ghost {ghost.fit}" style:transform="translate({at.x}px, {at.y}px)" style:width="{sz.w}px" style:height="{sz.h}px"></div>
        {/if}

        {#each shown as tile, i (tile.id)}
          {@const at = slotAt(tile)}
          {@const sz = size(tile.span)}
          {@const up = lifted(tile.id)}
          <div
            class="slot"
            role="button"
            tabindex="-1"
            aria-label="{tile.label ?? tile.widget?.kind ?? 'Card'}: drag to move, tap to edit"
            class:lifted={up}
            class:moving={up && drag?.kind === 'move'}
            class:refused={up && drag?.kind === 'move' && drag.fit === 'blocked'}
            class:settling={settling === tile.id}
            style:transform="translate3d({at.x}px, {at.y}px, 0)"
            style:width="{sz.w}px"
            style:height="{sz.h}px"
            onpointerdown={(e) => cardDown(e, tile)}
            in:arrive={arrivals[tile.id]}
          >
            <div class="lift"><Tile {tile} index={i} send={noop} /></div>
            <button class="handle" aria-label="Resize {tile.label ?? 'card'}" onpointerdown={(e) => handleDown(e, tile)}>
              <span><Icon node={ui.MoveDiagonal2} size={14} stroke={2.4} /></span>
            </button>
          </div>
        {/each}
      </div>
    {/key}
  </div>

  <div class="dock">
    <PageStrip
      pages={snap.pages}
      current={snap.profile}
      onswitch={(key) => nav({ profile: key })}
      onadd={addPage}
      onrename={renamePage}
      ondelete={askDelete}
    />
    <div class="tray-wrap" bind:this={trayEl}>
      <Tray
        tiles={trayTiles}
        dropping={drag?.kind === 'move' && drag.fit === 'tray'}
        picked={drag?.kind === 'tray' && drag.live ? drag.tile.id : null}
        onpickup={trayDown}
      />
    </div>
  </div>
</div>

{#if drag?.kind === 'tray' && drag.live}
  {@const sz = size(drag.span)}
  <div
    class="float"
    class:refused={drag.pos != null && drag.fit !== 'ok'}
    style:width="{sz.w}px"
    style:height="{sz.h}px"
    style:transform="translate3d({drag.at.x - drag.grab.x * sz.w}px, {drag.at.y - drag.grab.y * sz.h}px, 0)"
  >
    <div class="lift"><Tile tile={{ ...drag.tile, pos: [0, 0], span: drag.span }} send={noop} /></div>
  </div>
{/if}

<CardEditor req={cardReq} {snap} tiles={layout.tiles} {grid} {target} {editor} onclose={() => (cardReq = null)} />

<Sheet open={confirmBox != null} title={confirmBox?.title ?? ''} onclose={closeConfirm}>
  <p class="msg">{confirmBox?.body}</p>
  {#if confirmError}<p class="err" role="alert">{confirmError}</p>{/if}
  <div class="actions">
    <button class="btn" onclick={closeConfirm}>Cancel</button>
    {#each confirmBox?.choices ?? [] as c (c.label)}
      <button class="btn" class:danger={c.danger} class:primary={!c.danger} onclick={() => choose(c)} disabled={confirmBusy != null}>
        {confirmBusy === c.label ? 'Working…' : c.label}
      </button>
    {/each}
  </div>
</Sheet>

<style>
  .edit {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    touch-action: none;
  }
  .board {
    position: relative;
    animation: board-in 360ms var(--ease-out) backwards;
  }
  /* Entrances play once per level; cards that appear later (new id, from the tray) just are. */
  .board.calm :global(.tile),
  .board.calm :global(.face) { animation: none; }

  .cell, .plus, .ghost, .slot {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: var(--radius);
  }
  .cell {
    border: 1.5px dotted color-mix(in oklab, var(--text) 22%, transparent);
    background: color-mix(in oklab, var(--surface) 40%, transparent);
  }
  .plus {
    display: grid;
    place-items: center;
    color: var(--muted);
    transition: opacity 200ms var(--ease-out);
  }
  .plus span {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    background: var(--chrome-bg);
    border: 1px solid var(--line);
    transition: transform 160ms var(--ease-out), color 160ms var(--ease-out);
  }
  .plus:active span { transform: scale(0.9); color: var(--accent-ink); }
  .holding .plus { opacity: 0; pointer-events: none; }

  .ghost {
    pointer-events: none;
    border: 2px dashed var(--accent);
    background: var(--accent-soft);
    transition: transform 160ms var(--ease-out), width 160ms var(--ease-out), height 160ms var(--ease-out),
      border-color 160ms var(--ease-out), background-color 160ms var(--ease-out);
    animation: ghost-in 180ms var(--ease-out) backwards;
  }
  .ghost.swap { border-style: solid; box-shadow: 0 0 26px -6px var(--accent-glow); }
  /* Refused: a red outline, no shake. */
  .ghost.blocked {
    border: 2px solid var(--danger);
    background: color-mix(in oklab, var(--danger) 12%, transparent);
  }

  .slot {
    touch-action: none;
    cursor: grab;
    will-change: transform;
    transition:
      transform 380ms var(--ease-out),
      width 260ms var(--ease-out),
      height 260ms var(--ease-out);
  }
  /* Following the finger: no lag on position; size changes (resize snaps) still ease. */
  .slot.moving { transition: width 200ms var(--ease-out), height 200ms var(--ease-out); cursor: grabbing; }
  .slot.lifted, .slot.settling { z-index: 20; }
  .lift {
    width: 100%;
    height: 100%;
    border-radius: var(--radius);
    transition: transform 240ms var(--ease-out), box-shadow 240ms var(--ease-out);
  }
  .lift > :global(.tile) { width: 100%; height: 100%; pointer-events: none; }
  .lifted .lift {
    transform: scale(1.04);
    box-shadow:
      0 34px 60px -24px rgb(0 0 0 / 0.75),
      0 0 0 2px var(--accent),
      0 0 40px -8px var(--accent-glow);
  }
  .slot:not(.moving) .lift { transform: none; }
  .slot.lifted:not(.moving) .lift { box-shadow: 0 0 0 2px var(--accent), 0 0 32px -8px var(--accent-glow); }
  .refused .lift { box-shadow: 0 34px 60px -24px rgb(0 0 0 / 0.75), 0 0 0 2px var(--danger); }

  .handle {
    position: absolute;
    right: -10px;
    bottom: -10px;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    touch-action: none;
    cursor: nwse-resize;
    transition: opacity 200ms var(--ease-out);
  }
  .handle span {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--bg) 70%, transparent), 0 4px 12px -2px rgb(0 0 0 / 0.5);
    transition: transform 160ms var(--ease-out);
  }
  .handle:active span { transform: scale(1.15); }
  .holding .slot:not(.lifted) .handle { opacity: 0; }
  .moving .handle { opacity: 0; }

  .dock {
    flex: none;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    gap: 10px;
    animation: dock-in 360ms var(--ease-out) backwards;
  }
  @media (orientation: portrait) {
    .dock { grid-template-columns: minmax(0, 1fr); }
  }
  .tray-wrap { min-width: 0; }

  .float {
    position: fixed;
    left: 0;
    top: 0;
    z-index: 30;
    pointer-events: none;
  }
  .float .lift {
    transform: scale(1.04);
    box-shadow: 0 34px 60px -24px rgb(0 0 0 / 0.75), 0 0 0 2px var(--accent), 0 0 40px -8px var(--accent-glow);
    animation: float-in 200ms var(--ease-out) backwards;
  }
  .float.refused .lift { box-shadow: 0 34px 60px -24px rgb(0 0 0 / 0.75), 0 0 0 2px var(--danger); }
  .float .lift > :global(.tile) { width: 100%; height: 100%; }

  .msg { margin: 0; font-size: 17px; line-height: 1.55; }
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
  .btn.danger { color: #fff; background: var(--danger); border-color: transparent; }

  @keyframes board-in { from { transform: scale(0.985); } }
  @keyframes dock-in { from { transform: translateY(12px); } }
  @keyframes ghost-in { from { opacity: 0; } }
  @keyframes float-in { from { transform: scale(0.9); } }
</style>
