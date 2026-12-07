<!--
  Master volume. Drag anywhere on the tile (relative, so a touch alone never changes it): up/down in
  a square or tall tile, left/right in a wide one. Sends `Slider` at most 30×/s plus the final value
  on release; shows the dragged value at once and goes back to the host's value after it settles.
  The speaker button is `<id>#mute`, pressed through the deck's tracker like any tile.
-->
<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { buzz } from '../lib/haptics';
  import { ui } from '../lib/icons';
  import { live } from '../lib/live.svelte';
  import type { ClientMsg } from '../lib/protocol';
  import { createThrottle } from '../lib/widgets';

  const SEND_HZ = 30;
  /** After release, trust the local value this long unless the host agrees sooner. */
  const SETTLE_MS = 700;

  let { id, send, activeSub = null }: {
    id: string;
    send: (m: ClientMsg) => void;
    activeSub?: string | null;
  } = $props();

  const host = $derived(live.tiles.get(id) as { level?: number; muted?: boolean } | undefined);
  const hostLevel = $derived(typeof host?.level === 'number' ? host.level : null);
  const muted = $derived(!!host?.muted);

  let local = $state<number | null>(null);
  let dragging = $state(false);
  let settleTimer: ReturnType<typeof setTimeout> | undefined;

  const shown = $derived(local ?? hostLevel ?? 0);
  const pct = $derived(Math.round(shown * 100));
  const icon = $derived(muted || shown === 0 ? ui.VolumeX : shown < 0.5 ? ui.Volume1 : ui.Volume2);

  // Host caught up with the released value: drop the override early.
  $effect(() => {
    if (!dragging && local != null && hostLevel != null && Math.abs(hostLevel - local) < 0.011) {
      clearTimeout(settleTimer);
      local = null;
    }
  });

  const throttle = createThrottle((v: number) => send({ t: 'slider', tile: id, value: v }), 1000 / SEND_HZ);

  let el: HTMLDivElement;
  let pointer: number | null = null;
  let start = { x: 0, y: 0, v: 0, horizontal: false, len: 1 };

  function down(e: PointerEvent) {
    if (pointer != null || e.button !== 0) return;
    // The deck's tracker must not see this touch: a drag here is never a swipe or a press.
    e.stopPropagation();
    pointer = e.pointerId;
    el.setPointerCapture(e.pointerId);
    const r = el.getBoundingClientRect();
    const horizontal = r.width > r.height * 1.3;
    start = { x: e.clientX, y: e.clientY, v: shown, horizontal, len: Math.max(40, (horizontal ? r.width : r.height) * 0.9) };
    clearTimeout(settleTimer);
  }
  function move(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    const d = start.horizontal ? e.clientX - start.x : start.y - e.clientY;
    if (!dragging && Math.abs(d) < 4) return;
    dragging = true;
    const v = Math.round(Math.min(1, Math.max(0, start.v + d / start.len)) * 100) / 100;
    if (v !== local) {
      if ((v === 0 || v === 1) && local !== v) buzz('press');
      local = v;
      throttle.push(v);
    }
  }
  function up(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    pointer = null;
    if (!dragging) return;
    dragging = false;
    throttle.flush();
    settleTimer = setTimeout(() => (local = null), SETTLE_MS);
  }
  $effect(() => () => { clearTimeout(settleTimer); throttle.flush(); });
</script>

<div class="vol" class:muted class:dragging style:--v={shown}>
  <div
    class="drag"
    bind:this={el}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    role="slider"
    aria-label="Volume"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={pct}
    tabindex="-1"
  >
    <div class="fill"><i class="edge"></i></div>
  </div>
  <div class="readout"><span class="num">{hostLevel == null && local == null ? '–' : pct}</span><span class="pc">%</span></div>
  <div class="mute" class:active={activeSub === 'mute'} data-tile="{id}#mute" role="button" aria-label={muted ? 'Unmute' : 'Mute'}>
    <Icon node={icon} size="100%" stroke={2} />
  </div>
</div>

<style>
  .vol {
    position: absolute;
    inset: 0;
    container-type: size;
    overflow: hidden;
    border-radius: inherit;
  }
  .drag {
    position: absolute;
    inset: 0;
    touch-action: none;
    cursor: ns-resize;
  }
  /* Vertical (default): liquid fill from the bottom. */
  .fill {
    position: absolute;
    inset: 0;
    transform-origin: 50% 100%;
    transform: scaleY(var(--v));
    background:
      linear-gradient(180deg, color-mix(in oklab, var(--accent) 85%, white 15%), color-mix(in oklab, var(--accent) 55%, black 30%));
    opacity: 0.9;
    transition: transform 240ms var(--ease-out), filter 240ms;
  }
  .dragging .fill { transition: none; }
  .muted .fill { filter: grayscale(1) brightness(0.55); }
  .edge {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 2px;
    background: rgb(255 255 255 / 0.85);
    box-shadow: 0 0 14px 2px var(--accent-glow);
  }
  .readout {
    position: absolute;
    top: clamp(8px, 9cqmin, 16px);
    left: 0;
    right: 0;
    text-align: center;
    pointer-events: none;
    font-variant-numeric: tabular-nums;
    text-shadow: 0 1px 8px rgb(0 0 0 / 0.5);
  }
  .num { font-size: clamp(16px, 22cqmin, 38px); font-weight: 800; letter-spacing: -0.03em; }
  .pc { font-size: clamp(10px, 10cqmin, 16px); font-weight: 700; opacity: 0.7; margin-left: 1px; }
  .mute {
    position: absolute;
    left: 50%;
    bottom: clamp(8px, 9cqmin, 16px);
    width: clamp(34px, 30cqmin, 52px);
    aspect-ratio: 1;
    padding: clamp(7px, 7cqmin, 12px);
    transform: translateX(-50%);
    border-radius: 50%;
    background: rgb(10 10 14 / 0.45);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.12), 0 4px 14px -4px rgb(0 0 0 / 0.7);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    transition: transform 160ms var(--ease-out), background-color 160ms;
  }
  .mute.active { transform: translateX(-50%) scale(0.86); background: color-mix(in oklab, var(--accent) 40%, black); }
  .muted .mute { color: var(--danger); }

  /* Wide: fill from the left, mute on the left, number on the right. */
  @container (aspect-ratio > 1.3) {
    .drag { cursor: ew-resize; }
    .fill { transform-origin: 0 50%; transform: scaleX(var(--v)); }
    .edge { left: auto; right: 0; top: 0; bottom: 0; width: 2px; height: auto; }
    .readout { top: 50%; left: auto; right: clamp(12px, 8cqh, 22px); transform: translateY(-50%); text-align: right; }
    .num { font-size: clamp(16px, 30cqh, 40px); }
    .mute {
      left: clamp(10px, 9cqh, 18px);
      bottom: 50%;
      width: clamp(34px, 44cqh, 52px);
      transform: translateY(50%);
    }
    .mute.active { transform: translateY(50%) scale(0.86); }
  }
</style>
