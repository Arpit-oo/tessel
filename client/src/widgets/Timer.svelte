<!--
  Countdown ring. Tap = start/pause, long press = reset (the deck sends them; the host keeps the
  timer, so it survives restarts and buzzes every device when it finishes).
-->
<script lang="ts">
  import { live } from '../lib/live.svelte';

  let { id, minutes }: { id: string; minutes: number } = $props();

  const d = $derived(live.tiles.get(id) as { remaining_s?: number; total_s?: number; running?: boolean } | undefined);
  const total = $derived(d?.total_s ?? minutes * 60);
  const left = $derived(d?.remaining_s ?? total);
  const running = $derived(!!d?.running);
  const done = $derived(!running && left === 0 && total > 0);
  const paused = $derived(!running && left > 0 && left < total);
  const frac = $derived(total > 0 ? left / total : 0);

  const mmss = $derived.by(() => {
    const h = Math.floor(left / 3600);
    const m = Math.floor((left % 3600) / 60);
    const s = String(left % 60).padStart(2, '0');
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
  });
  const phase = $derived(done ? 'Done' : running ? 'Focus' : paused ? 'Paused' : 'Ready');
  const hint = $derived(running ? 'Tap to pause' : done || paused ? 'Long-press to reset' : 'Tap to start');
</script>

<div class="timer" class:running class:done class:paused role="timer" aria-label="{phase}, {mmss} left">
  <div class="dial">
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <circle class="track" cx="50" cy="50" r="44" />
      <circle class="arc" cx="50" cy="50" r="44" pathLength="100" style:stroke-dashoffset={100 - frac * 100} />
    </svg>
    <div class="read">
      <span class="time">{mmss}</span>
      <span class="state">{phase}</span>
    </div>
  </div>
  <div class="hint">{hint}</div>
</div>

<style>
  .timer {
    position: absolute;
    inset: 0;
    container-type: size;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: clamp(8px, 8cqmin, 16px);
  }
  .dial {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
    display: grid;
    place-items: center;
  }
  svg {
    position: absolute;
    height: 100%;
    max-width: 100%;
    aspect-ratio: 1;
    transform: rotate(-90deg) scaleX(-1); /* depletes clockwise from 12 o'clock */
    overflow: visible;
  }
  circle { fill: none; stroke-width: 6; }
  .track { stroke: rgb(255 255 255 / 0.08); }
  .arc {
    stroke: var(--accent-ink);
    stroke-linecap: round;
    stroke-dasharray: 100 100;
    filter: drop-shadow(0 0 5px var(--accent-glow));
    transition: stroke-dashoffset 400ms var(--ease-out);
  }
  .running .arc { transition: stroke-dashoffset 1s linear; }
  .paused .arc { stroke: var(--muted); filter: none; }
  .done .arc { stroke: var(--ok); }
  .done .dial { animation: done-pulse 1.6s ease-in-out infinite; }
  .read {
    position: relative;
    display: grid;
    justify-items: center;
    line-height: 1;
    gap: clamp(2px, 2cqmin, 6px);
  }
  .time {
    font-size: clamp(15px, 19cqmin, 46px);
    font-weight: 800;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .state {
    font-size: clamp(8px, 7cqmin, 12px);
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .running .state { color: var(--accent-ink); }
  .done .state { color: var(--ok); }
  .hint {
    flex: none;
    font-size: clamp(8.5px, 7cqmin, 12px);
    font-weight: 600;
    color: var(--faint);
  }
  @container (max-height: 110px) { .hint { display: none; } }
  @container (aspect-ratio > 1.45) {
    .timer { flex-direction: row; gap: clamp(10px, 6cqw, 22px); }
    .dial { flex: none; width: auto; height: 100%; aspect-ratio: 1; }
    .hint { display: block; flex: 1; font-size: clamp(10px, 10cqh, 14px); }
  }
  @keyframes done-pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.55; }
  }
</style>
