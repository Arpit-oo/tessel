<!--
  Timer in the dot-matrix look: countdown or stopwatch. Tap = start/pause, long press = reset (the
  deck sends them; the host keeps the timer, so it survives restarts and buzzes every device when
  a countdown ends). While it is stopped at the start, chips pick 1/5/10/25 minutes or the
  stopwatch. When a countdown ends while on screen, the dots flash.
-->
<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { ui } from '../lib/icons';
  import { live } from '../lib/live.svelte';
  import type { TimerData, TimerMode } from '../lib/protocol';
  import { TIMER_PRESETS } from '../lib/widgets';
  import { dotDisplay, timerFrame, type DotDisplay, type TimerReading } from './DotMatrix';

  /** Finish flash: this many blinks, each half this long. */
  const FLASHES = 6;
  const FLASH_MS = 380;
  /** Readout brightness at the dark half of a blink. */
  const FLASH_LOW = 0.12;

  let { id, minutes, mode = 'countdown', chips = false, pressId = null, activeSub = null, pressed = false }: {
    /** Timer key the host feeds (a timer tile's id, or `"<clock tile>#timer"`). */
    id: string;
    /** From config: what it shows before the host says otherwise. */
    minutes: number;
    mode?: TimerMode;
    /** Show the preset chips (deck only: they are press targets). */
    chips?: boolean;
    /** Press id of the whole face, when it isn't the tile's own (a clock card's timer face). */
    pressId?: string | null;
    /** Chip under the finger (`m5`, `sw`). */
    activeSub?: string | null;
    pressed?: boolean;
  } = $props();

  const d = $derived(live.tiles.get(id) as TimerData | undefined);
  const t = $derived.by<TimerReading>(() => {
    if (d) return { mode: d.mode ?? 'countdown', remaining_s: d.remaining_s, total_s: d.total_s, running: d.running, elapsed_s: d.elapsed_s ?? 0 };
    const total = mode === 'countdown' ? minutes * 60 : 0;
    return { mode, remaining_s: total, total_s: total, running: false, elapsed_s: 0 };
  });
  const countdown = $derived(t.mode === 'countdown');
  const done = $derived(countdown && !t.running && t.remaining_s === 0 && t.total_s > 0);
  /** Stopped at the start: the chips can change it. */
  const fresh = $derived(!t.running && (countdown ? t.remaining_s === t.total_s : t.elapsed_s === 0));
  const paused = $derived(!t.running && !done && !fresh);

  // ── Finish flash: only for a countdown seen ending here (not one found finished). ──
  let low = $state(false);
  let wasRunning: boolean | null = null;
  $effect(() => {
    const ended = wasRunning === true && done;
    wasRunning = t.running;
    if (!ended) return;
    let n = 0;
    const timer = setInterval(() => {
      low = !low;
      if (++n >= FLASHES * 2) clearInterval(timer);
    }, FLASH_MS);
    return () => {
      clearInterval(timer);
      low = false;
    };
  });

  const frames = $derived.by(() => {
    const level = low ? FLASH_LOW : 1;
    return [timerFrame(t, { shape: 'row', level }), timerFrame(t, { shape: 'stack', level })];
  });

  const readout = $derived.by(() => {
    const v = countdown ? t.remaining_s : t.elapsed_s;
    const h = Math.floor(v / 3600);
    const m = Math.floor((v % 3600) / 60);
    const s = String(v % 60).padStart(2, '0');
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
  });
  const phase = $derived(done ? 'Done' : t.running ? (countdown ? 'Running' : 'Stopwatch') : paused ? 'Paused' : 'Ready');
  const hint = $derived(t.running ? 'Tap to pause' : done || paused ? 'Hold to reset' : 'Tap to start');
  const picked = (p: (typeof TIMER_PRESETS)[number]) =>
    p.minutes == null ? !countdown : countdown && t.total_s === p.minutes * 60;

  let canvas = $state<HTMLCanvasElement>();
  let display = $state.raw<DotDisplay | null>(null);
  $effect(() => {
    if (!canvas) return;
    const dd = dotDisplay(canvas);
    display = dd;
    return () => {
      dd.destroy();
      display = null;
    };
  });
  $effect(() => display?.show(frames));
</script>

<div
  class="dt"
  class:running={t.running}
  class:done
  class:pressed
  data-tile={pressId ?? undefined}
  role="timer"
  aria-label="{phase}, {readout}"
>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  <div class="foot">
    {#if chips && fresh}
      <div class="chips" role="group" aria-label="Timer length">
        {#each TIMER_PRESETS as p (p.sub)}
          <span
            class="chip"
            class:on={picked(p)}
            class:active={activeSub === p.sub}
            data-tile="{id}#{p.sub}"
            role="button"
            aria-label={p.minutes == null ? 'Stopwatch' : `${p.minutes} minutes`}
          >
            {#if p.minutes == null}<Icon node={ui.Timer} size="1.15em" stroke={2.4} />{:else}{p.label}<small>m</small>{/if}
          </span>
        {/each}
      </div>
    {:else}
      <div class="status"><b>{phase}</b><span>{hint}</span></div>
    {/if}
  </div>
</div>

<style>
  .dt {
    position: absolute;
    inset: 0;
    container-type: size;
    display: flex;
    flex-direction: column;
    gap: clamp(2px, 3cqmin, 10px);
    padding: clamp(4px, 4cqmin, 14px);
  }
  canvas {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
    mask-image: radial-gradient(120% 120% at 50% 50%, #000 58%, transparent 100%);
    transition: transform 160ms var(--ease-out);
  }
  .pressed canvas { transform: scale(0.97); }
  .foot { flex: none; display: flex; justify-content: center; }
  .status {
    display: flex;
    align-items: baseline;
    gap: 10px;
    font-size: clamp(9px, 6.5cqmin, 13px);
    line-height: 1.2;
  }
  .status b {
    font-weight: 800;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .status span { font-weight: 600; color: var(--faint); }
  .running .status b { color: var(--accent-ink); }
  .done .status b { color: var(--ok); }
  .chips { display: flex; gap: clamp(4px, 2.5cqw, 8px); }
  .chip {
    display: inline-grid;
    grid-auto-flow: column;
    align-items: baseline;
    justify-content: center;
    min-width: clamp(30px, 15cqw, 46px);
    height: clamp(26px, 15cqh, 36px);
    line-height: clamp(26px, 15cqh, 36px);
    padding: 0 8px;
    border-radius: 99px;
    font-size: clamp(11px, 6cqmin, 14px);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
    background: color-mix(in oklab, var(--text) 6%, transparent);
    border: 1px solid color-mix(in oklab, var(--text) 10%, transparent);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out), transform 160ms var(--ease-out);
  }
  .chip small { font-size: 0.72em; font-weight: 700; margin-left: 1px; opacity: 0.7; }
  .chip :global(svg) { align-self: center; }
  .chip.on {
    color: var(--accent-ink);
    background: color-mix(in oklab, var(--accent) 16%, transparent);
    border-color: color-mix(in oklab, var(--accent) 45%, transparent);
  }
  .chip.active { transform: scale(0.92); }
  @container (max-height: 120px) { .foot { display: none; } }
  @container (max-width: 210px) { .chip small { display: none; } }
</style>
