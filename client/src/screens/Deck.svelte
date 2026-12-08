<!-- The tile grid. One press tracker covers the whole grid so swipes work from any tile or gap. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import Tile from '../components/Tile.svelte';
  import { createPressTracker, type GestureEvent } from '../lib/gesture';
  import { buzz } from '../lib/haptics';
  import { layoutFor, type Viewport } from '../lib/layout';
  import type { ClientMsg, Snapshot } from '../lib/protocol';
  import { splitSub, widgetHas } from '../lib/widgets';

  const HOLD_MS = 800;

  let { snap, send, viewport }: {
    snap: Snapshot;
    send: (m: ClientMsg) => void;
    /** The window: decides the orientation (and so which layout), same as App's wallpaper. */
    viewport: Viewport;
  } = $props();

  let stageW = $state(0);
  let stageH = $state(0);
  let activeTile = $state<string | null>(null);
  let flashes = $state<Record<string, number>>({});

  /** Display layout: the host's portrait layout, or a wide grid transposed (ids unchanged). */
  const layout = $derived(layoutFor(snap, viewport));
  const cols = $derived(Math.max(1, layout.grid.cols));
  const rows = $derived(Math.max(1, layout.grid.rows));
  const gap = $derived(snap.theme.gap);

  /*
   * Cells fill the stage. Landscape keeps them near square (h ≤ 1.15w, w ≤ 1.6h); portrait lets
   * rows stretch to use the height, up to h = 1.6w, and centres what is left.
   */
  const MAX_TALL_LANDSCAPE = 1.15;
  const MAX_TALL_PORTRAIT = 1.6;
  const MAX_WIDE = 1.6;
  const cell = $derived.by(() => {
    let w = (stageW - gap * (cols - 1)) / cols;
    let h = (stageH - gap * (rows - 1)) / rows;
    const maxTall = stageH > stageW ? MAX_TALL_PORTRAIT : MAX_TALL_LANDSCAPE;
    if (h > w * maxTall) h = w * maxTall;
    if (w > h * MAX_WIDE) w = h * MAX_WIDE;
    return { w: Math.max(0, Math.floor(w)), h: Math.max(0, Math.floor(h)) };
  });

  /** Grid cells not covered by any tile: drawn as faint sockets. */
  const emptyCells = $derived.by(() => {
    const taken = new Set<string>();
    for (const t of layout.tiles)
      for (let dx = 0; dx < t.span[0]; dx++)
        for (let dy = 0; dy < t.span[1]; dy++) taken.add(`${t.pos[0] + dx},${t.pos[1] + dy}`);
    const out: [number, number][] = [];
    for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) if (!taken.has(`${x},${y}`)) out.push([x, y]);
    return out;
  });

  const levelKey = $derived(`${snap.profile}/${snap.path.join('/')}`);

  const byId = $derived(new Map(layout.tiles.map((t) => [t.id, t])));

  function onGesture(e: GestureEvent) {
    if ('swipe' in e) {
      // No sibling folders yet: swipe right goes back a level, swipe left does nothing.
      if (e.swipe === 'right' && snap.path.length > 0) send({ t: 'nav', cmd: 'back' });
      return;
    }
    send({ t: 'press', tile: e.tile, kind: e.kind });
    buzz('press');
    flashes[e.tile] = (flashes[e.tile] ?? 0) + 1;
  }

  /** Triggers for a press id: a tile, or a widget sub-target `"<tile>#next"` (tap only). */
  function hasFor(id: string) {
    const [tileId, sub] = splitSub(id);
    const t = byId.get(tileId);
    return t ? widgetHas(t, sub) : undefined;
  }

  const tracker = createPressTracker({
    holdMs: HOLD_MS,
    has: hasFor,
    emit: onGesture,
    onActive: (id) => (activeTile = id),
  });
  onDestroy(() => tracker.cancel());

  let pointer: number | null = null;

  // Moves and lifts are followed on window so the press keeps tracking wherever the finger goes.
  function down(e: PointerEvent) {
    if (pointer != null || e.button !== 0) return; // one finger (or primary button) drives the deck
    pointer = e.pointerId;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
    const el = (e.target as Element).closest<HTMLElement>('[data-tile]');
    tracker.down(el?.dataset.tile ?? null, e.clientX, e.clientY, e.timeStamp);
  }
  function move(e: PointerEvent) {
    if (e.pointerId === pointer) tracker.move(e.clientX, e.clientY, e.timeStamp);
  }
  function release() {
    pointer = null;
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
  }
  function up(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    release();
    tracker.up(e.timeStamp);
  }
  function cancel(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    release();
    tracker.cancel();
  }
  onDestroy(release);

  // A new level (or a reload that removed the pressed tile) drops any half-finished press.
  $effect(() => {
    void levelKey;
    tracker.cancel();
    release();
  });
</script>

<div
  class="stage"
  bind:clientWidth={stageW}
  bind:clientHeight={stageH}
  onpointerdown={down}
  oncontextmenu={(e) => e.preventDefault()}
  role="application"
  aria-label="{snap.profile_name} deck"
>
  {#key levelKey}
    <div
      class="grid"
      style:grid-template-columns="repeat({cols}, {cell.w}px)"
      style:grid-template-rows="repeat({rows}, {cell.h}px)"
    >
      {#each emptyCells as [x, y] (`${x},${y}`)}
        <div class="socket" style:grid-column={x + 1} style:grid-row={y + 1}></div>
      {/each}
      {#each layout.tiles as tile, i (tile.id)}
        <Tile
          {tile}
          index={i}
          pressed={activeTile === tile.id}
          activeSub={activeTile?.startsWith(`${tile.id}#`) ? activeTile.slice(tile.id.length + 1) : null}
          flash={flashes[tile.id] ?? 0}
          {flashes}
          holdMs={HOLD_MS}
          {send}
        />
      {/each}
    </div>
  {/key}
  {#if layout.tiles.length === 0}
    <div class="empty">
      <p class="empty-title">Nothing here yet</p>
      <p class="empty-sub">Add tiles to <span class="mono">profiles/{snap.profile || '…'}.toml</span> on your PC.</p>
    </div>
  {/if}
</div>

<style>
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    touch-action: none;
  }
  .grid {
    display: grid;
    gap: var(--gap);
    /* Transform only: fading an ancestor would cut the glass tiles off from the wallpaper. */
    animation: level-in 360ms var(--ease-out) backwards;
  }
  .socket {
    border-radius: var(--radius);
    border: 1px dashed color-mix(in oklab, var(--line) 70%, transparent);
    background: color-mix(in oklab, var(--surface) 30%, transparent);
  }
  .empty {
    position: absolute;
    text-align: center;
    pointer-events: none;
  }
  .empty-title { margin: 0 0 6px; font-weight: 700; font-size: 17px; }
  .empty-sub { margin: 0; color: var(--muted); font-size: 13.5px; }
  @keyframes level-in {
    from { transform: scale(0.985); }
  }
</style>
