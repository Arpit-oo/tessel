<!--
  "Your life in weeks": every week of a `years`-long life as a dot. Lived weeks glow in the
  accent, this week pulses, the rest wait faintly. A gap every ten years. The grid turns on its
  side when that gives bigger dots (wide cards), and the numbers sit beside or above it.
-->
<script lang="ts">
  import { lifeWeeks, parseBirth } from '../lib/lifeweeks';

  let { birth, years = 90 }: { birth: string; years?: number } = $props();

  const born = $derived(parseBirth(birth));
  let now = $state(new Date());
  $effect(() => {
    const t = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(t);
  });
  const r = $derived(born ? lifeWeeks(born, years, now) : null);

  let box = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let size = $state({ w: 0, h: 0 });
  $effect(() => {
    if (!box) return;
    const ro = new ResizeObserver(([e]) => (size = { w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(box);
    return () => ro.disconnect();
  });

  /** Accent / text colours as the card shows them (theme or album tint). */
  function ink(el: HTMLElement) {
    const cs = getComputedStyle(el);
    return { accent: cs.getPropertyValue('--accent').trim() || '#7c5cff', text: cs.color || '#ffffff' };
  }

  // Draw the grid; the current week's pulse is CSS (a dot placed over the canvas).
  let pulse = $state<{ x: number; y: number; d: number } | null>(null);
  $effect(() => {
    const c = canvas, v = r, { w, h } = size;
    if (!c || !v || w < 4 || h < 4) return;
    const rows = Math.max(1, years);
    const gaps = Math.floor((rows - 1) / 10);
    // Upright: 52 across, a row per year. Sideways: a column per year.
    const up = Math.min(w / 52, h / (rows + gaps * 0.8));
    const side = Math.min(w / (rows + gaps * 0.8), h / 52);
    const sideways = side > up * 1.15;
    const cell = Math.max(1, sideways ? side : up);
    const gridW = sideways ? cell * (rows + gaps * 0.8) : cell * 52;
    const gridH = sideways ? cell * 52 : cell * (rows + gaps * 0.8);
    const ox = (w - gridW) / 2, oy = (h - gridH) / 2;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    const g = c.getContext('2d')!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const { accent, text } = ink(c);
    const dot = Math.max(0.8, cell * 0.36);
    const at = (year: number, week: number) => {
      const yo = year + Math.floor(year / 10) * 0.8;
      return sideways
        ? { x: ox + (yo + 0.5) * cell, y: oy + (week + 0.5) * cell }
        : { x: ox + (week + 0.5) * cell, y: oy + (yo + 0.5) * cell };
    };
    for (let y = 0; y < rows; y++) {
      for (let k = 0; k < 52; k++) {
        const i = y * 52 + k;
        const p = at(y, k);
        if (i < v.lived) {
          g.globalAlpha = 0.55 + 0.45 * (i / Math.max(1, v.lived)); // brighter toward now
          g.fillStyle = accent;
        } else {
          g.globalAlpha = 0.16;
          g.fillStyle = text;
        }
        g.beginPath();
        g.arc(p.x, p.y, dot, 0, Math.PI * 2);
        g.fill();
      }
    }
    g.globalAlpha = 1;
    const p = at(Math.min(v.age, rows - 1), v.week);
    pulse = v.lived < v.total ? { x: p.x, y: p.y, d: Math.max(9, cell * 2.2) } : null;
  });

  const fmt = (n: number) => n.toLocaleString();
</script>

<div class="life" class:wide={size.w > size.h * 1.6}>
  {#if r}
    <div class="stats">
      <div class="big">{(r.share * 100).toFixed(1)}<span class="pct">%</span></div>
      <div class="line">week <b>{fmt(r.lived + 1)}</b> of {fmt(r.total)}</div>
      <div class="line muted">
        {#if r.toBirthday === 0}happy birthday · {r.age}{:else}{r.age} yrs · birthday in {r.toBirthday}d{/if}
      </div>
    </div>
    <div class="grid" bind:this={box}>
      <canvas bind:this={canvas}></canvas>
      {#if pulse}
        <span class="now" style:left="{pulse.x}px" style:top="{pulse.y}px" style:--d="{pulse.d}px"></span>
      {/if}
    </div>
  {:else}
    <div class="bad">Set a birth date (YYYY-MM-DD) in the card editor.</div>
  {/if}
</div>

<style>
  .life {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 14px;
  }
  .life.wide { flex-direction: row; align-items: stretch; gap: 14px; }
  .stats { display: flex; flex-direction: column; justify-content: center; flex: none; min-width: 0; }
  .life.wide .stats { width: 32%; }
  .big {
    font-size: clamp(22px, 9cqmin, 54px);
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.03em;
    color: var(--accent);
    text-shadow: 0 0 18px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .pct { font-size: 0.5em; margin-left: 2px; opacity: 0.8; }
  .line { font-size: 12.5px; margin-top: 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .line b { font-weight: 800; }
  .muted { color: var(--muted); }
  .grid { position: relative; flex: 1; min-height: 0; min-width: 0; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .now {
    position: absolute;
    width: var(--d);
    height: var(--d);
    margin: calc(var(--d) / -2) 0 0 calc(var(--d) / -2);
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 35%, transparent), 0 0 14px var(--accent);
    animation: beat 1.6s ease-in-out infinite;
    pointer-events: none;
  }
  @keyframes beat {
    0%, 100% { transform: scale(0.75); opacity: 0.85; }
    50% { transform: scale(1.15); opacity: 1; }
  }
  @media (prefers-reduced-motion: reduce) { .now { animation: none; } }
  .bad { margin: auto; text-align: center; color: var(--muted); font-size: 13px; }
</style>
