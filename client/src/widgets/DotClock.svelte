<!--
  Dot-matrix clock on host time (local clock + snapshot offset). HH:MM sits in a row when the box
  is wide and stacks hours over minutes when it is square or tall, whichever gives bigger dots.
  Without seconds digits, a thin bar under the time fills over each minute. The canvas is drawn
  only when a dot changes (DotMatrix.ts).
-->
<script lang="ts">
  import { hostClock } from '../lib/live.svelte';
  import { clockFrame, dotDisplay, type DotDisplay } from './DotMatrix';

  let { seconds = false, h24 = true, date = false }: {
    seconds?: boolean;
    h24?: boolean;
    /** Weekday and date under the time. */
    date?: boolean;
  } = $props();

  $effect(() => hostClock.retain());

  const now = $derived(new Date(hostClock.now));
  const frames = $derived.by(() => {
    const t = { h: now.getHours(), m: now.getMinutes(), s: now.getSeconds() };
    return [clockFrame(t, { seconds, h24, shape: 'row' }), clockFrame(t, { seconds, h24, shape: 'stack' })];
  });
  const dateText = $derived(date ? now.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' }) : '');
  const label = $derived(
    now.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit', hour12: !h24, ...(seconds ? { second: '2-digit' } : {}) }),
  );

  let canvas = $state<HTMLCanvasElement>();
  let display = $state.raw<DotDisplay | null>(null);
  $effect(() => {
    if (!canvas) return;
    const d = dotDisplay(canvas);
    display = d;
    return () => {
      d.destroy();
      display = null;
    };
  });
  $effect(() => display?.show(frames));
</script>

<div class="dc" class:dated={date} role="timer" aria-label={label}>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  {#if date}<div class="date">{dateText}</div>{/if}
</div>

<style>
  .dc {
    position: absolute;
    inset: 0;
    container-type: size;
    display: flex;
    flex-direction: column;
    padding: clamp(4px, 4cqmin, 14px);
  }
  canvas {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
    /* The unlit field fades out towards the card's edges. */
    mask-image: radial-gradient(120% 120% at 50% 50%, #000 58%, transparent 100%);
  }
  .date {
    flex: none;
    text-align: center;
    padding-bottom: clamp(2px, 2cqh, 10px);
    font-size: clamp(10px, 7cqmin, 30px);
    font-weight: 700;
    letter-spacing: 0.24em;
    text-indent: 0.24em; /* balances the tracking after the last letter */
    text-transform: uppercase;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  @container (max-height: 90px) { .date { display: none; } }
</style>
