<!--
  Tactile slider for the Customise sheet. Drag sideways (vertical swipes still scroll the sheet),
  or tap the track to jump. While dragging: the thumb swells, a bubble shows the value and a
  light tick plays every tenth of the range. `oninput` fires on every new value (preview),
  `onchange` once on release (save); a cancelled drag calls `oncancel`. Arrow keys / Home / End
  work too (each key press is a release). Double-tap the value to go back to `reset`.
-->
<script lang="ts">
  import { buzz } from '../lib/haptics';

  let { label, value, min, max, step = 1, reset, format = (v: number) => String(v), note = null, oninput, onchange, oncancel, ondrag }: {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    /** Double-tapping the value readout restores this. */
    reset?: number;
    format?: (v: number) => string;
    /** A line under the slider (e.g. "This device overrides this"). */
    note?: string | null;
    oninput: (v: number) => void;
    onchange: (v: number) => void;
    oncancel?: () => void;
    /** A drag started / ended (the sheet turns see-through meanwhile). */
    ondrag?: (dragging: boolean) => void;
  } = $props();

  let track: HTMLDivElement | undefined = $state();
  /** The value under the finger while dragging; `null` = show `value`. */
  let held = $state<number | null>(null);
  let dragging = $state(false);
  let start: { x: number; y: number; id: number } | null = null;

  const shown = $derived(held ?? value);
  const pct = $derived(max > min ? ((Math.min(max, Math.max(min, shown)) - min) / (max - min)) * 100 : 0);
  const decimals = $derived((String(step).split('.')[1] ?? '').length);

  function snap(v: number): number {
    const s = Math.round((v - min) / step) * step + min;
    return Number(Math.min(max, Math.max(min, s)).toFixed(decimals));
  }
  function at(clientX: number): number {
    const r = track!.getBoundingClientRect();
    return snap(min + ((clientX - r.left) / Math.max(1, r.width)) * (max - min));
  }
  const tenth = (v: number) => Math.floor(((v - min) / (max - min || 1)) * 10);

  function set(v: number) {
    if (held != null && tenth(v) !== tenth(held)) buzz('tick');
    if (v === held) return;
    held = v;
    oninput(v);
  }

  function down(e: PointerEvent) {
    if (e.button > 0 || !track) return;
    start = { x: e.clientX, y: e.clientY, id: e.pointerId };
  }
  function move(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    if (!dragging) {
      const dx = Math.abs(e.clientX - start.x);
      const dy = Math.abs(e.clientY - start.y);
      if (dx < 5 || dx < dy) return;
      dragging = true;
      track?.setPointerCapture(e.pointerId);
      held = value;
      ondrag?.(true);
    }
    set(at(e.clientX));
  }
  function up(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    start = null;
    if (!dragging) {
      // A tap: jump there.
      const v = at(e.clientX);
      buzz('tick');
      oninput(v);
      onchange(v);
      return;
    }
    const v = held ?? value;
    end();
    onchange(v);
  }
  function cancel() {
    start = null;
    if (!dragging) return;
    end();
    oncancel?.();
  }
  function end() {
    dragging = false;
    held = null;
    ondrag?.(false);
  }

  function key(e: KeyboardEvent) {
    const big = (max - min) / 10;
    const by: Record<string, number> = {
      ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step, PageUp: big, PageDown: -big,
    };
    let v: number | null = null;
    if (e.key in by) v = snap(value + by[e.key] * (e.shiftKey ? 10 : 1));
    else if (e.key === 'Home') v = min;
    else if (e.key === 'End') v = max;
    if (v == null) return;
    e.preventDefault();
    oninput(v);
    onchange(v);
  }

  function restore() {
    if (reset == null || reset === value) return;
    buzz('tick');
    oninput(reset);
    onchange(reset);
  }
</script>

<div class="slider" class:dragging>
  <div class="head">
    <span class="k">{label}</span>
    <button class="v mono" ondblclick={restore} title={reset != null ? 'Double-tap to reset' : undefined} tabindex="-1">{format(shown)}</button>
  </div>
  <div
    class="track"
    bind:this={track}
    role="slider"
    tabindex="0"
    aria-label={label}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={shown}
    aria-valuetext={format(shown)}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={cancel}
    onlostpointercapture={() => { if (dragging && start) cancel(); }}
    onkeydown={key}
  >
    <div class="rail">
      <div class="fill" style:width="{pct}%"></div>
    </div>
    <div class="thumb" style:left="{pct}%">
      <span class="bubble mono" aria-hidden="true">{format(shown)}</span>
    </div>
  </div>
  {#if note}<p class="note" role="status">{note}</p>{/if}
</div>

<style>
  .slider { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .note { margin: 0; font-size: 12.5px; line-height: 1.4; font-weight: 600; color: var(--warn); }
  .head { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
  .k { font-size: 15px; font-weight: 700; color: var(--text); }
  .v {
    padding: 2px 8px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
    background: var(--chip-bg);
    font-variant-numeric: tabular-nums;
    transition: color 160ms var(--ease-out), background-color 160ms var(--ease-out);
  }
  .dragging .v { color: var(--on-accent); background: var(--accent); }

  .track {
    position: relative;
    height: 44px;
    margin: 0 15px;
    display: flex;
    align-items: center;
    cursor: pointer;
    /* Vertical swipes still scroll the sheet; sideways drags are ours. */
    touch-action: pan-y;
    outline: none;
  }
  .rail {
    position: absolute;
    left: -15px;
    right: -15px;
    height: 10px;
    border-radius: 99px;
    background: var(--track);
    box-shadow: inset 0 1px 2px rgb(0 0 0 / 0.35);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    min-width: 15px;
    border-radius: inherit;
    background: linear-gradient(90deg, color-mix(in oklab, var(--accent) 55%, transparent), var(--accent));
    box-shadow: 0 0 14px var(--accent-glow);
  }
  .thumb {
    position: absolute;
    top: 50%;
    width: 30px;
    height: 30px;
    margin: -15px 0 0 -15px;
    border-radius: 50%;
    background: radial-gradient(circle at 50% 35%, #fff, #e9e9ef);
    box-shadow: 0 0 0 3px var(--accent), 0 6px 16px -4px rgb(0 0 0 / 0.55);
    transition: transform 220ms var(--ease-out), box-shadow 220ms var(--ease-out);
    pointer-events: none;
  }
  .track:focus-visible .thumb { box-shadow: 0 0 0 3px var(--accent), 0 0 0 7px var(--accent-soft); }
  .dragging .thumb { transform: scale(1.18); box-shadow: 0 0 0 3px var(--accent), 0 0 24px var(--accent-glow), 0 8px 20px -4px rgb(0 0 0 / 0.6); }
  .bubble {
    position: absolute;
    left: 50%;
    bottom: calc(100% + 10px);
    padding: 5px 10px;
    border-radius: 10px;
    font-size: 13px;
    font-weight: 800;
    white-space: nowrap;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 10px 22px -10px var(--accent-glow);
    opacity: 0;
    transform: translate(-50%, 6px) scale(0.9);
    transition: opacity 160ms var(--ease-out), transform 220ms var(--ease-out);
  }
  .dragging .bubble { opacity: 1; transform: translate(-50%, 0) scale(calc(1 / 1.18)); }
</style>
