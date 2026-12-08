<!--
  One system metric: a 270° ring (amber ≥ 70, red ≥ 90) with the value, a label, and a sparkline
  of recent values. Wide tiles put the sparkline beside the ring. Under it, the process using the
  most of it (`chrome.exe · 38%`, PID in small type); tapping the card opens the Processes sheet.
-->
<script module lang="ts">
  /** Recent values per tile, kept across re-mounts (navigation) for the sparkline. */
  const histories = new Map<string, number[]>();
  /** Last payload appended per tile: a remount (wake, back from agents) must not append it again. */
  const appended = new Map<string, unknown>();
  const HISTORY = 60;
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { ui, type IconNode } from '../lib/icons';
  import { live } from '../lib/live.svelte';
  import { formatMb, gaugeTop, topLine, type GpuInfo } from '../lib/procs';
  import { formatRate, gaugeReading, sparkPoints, type GaugeMetric } from '../lib/widgets';

  let { id, metric }: { id: string; metric: GaugeMetric } = $props();

  const META: Record<GaugeMetric, { label: string; icon: IconNode }> = {
    cpu: { label: 'CPU', icon: ui.Cpu },
    ram: { label: 'RAM', icon: ui.MemoryStick },
    gpu: { label: 'GPU', icon: ui.Microchip },
    gpu_temp: { label: 'GPU temp', icon: ui.Thermometer },
    net: { label: 'Network', icon: ui.ArrowDownUp },
  };

  const data = $derived(live.tiles.get(id) as Record<string, unknown> | undefined);
  const r = $derived(data ? gaugeReading(metric, data) : null);
  const up = $derived(metric === 'net' && typeof data?.net_up === 'number' ? formatRate(data.net_up as number) : null);
  const top = $derived(data ? topLine(metric, gaugeTop(metric, data)) : null);
  const vram = $derived.by(() => {
    const g = (metric === 'gpu' || metric === 'gpu_temp') ? (data?.gpu_info as GpuInfo | undefined) : undefined;
    return g && g.vram_total_mb > 0 ? `VRAM ${formatMb(g.vram_used_mb)} / ${formatMb(g.vram_total_mb)}` : null;
  });

  let history = $state<number[]>(untrack(() => histories.get(id) ?? []));
  $effect(() => {
    const d = data;
    if (!d || appended.get(id) === d) return;
    appended.set(id, d);
    const hostCpu = (d.history as { cpu?: number[] } | undefined)?.cpu;
    let h: number[];
    if (metric === 'cpu' && Array.isArray(hostCpu) && hostCpu.length > 1) {
      h = hostCpu.slice(-HISTORY);
    } else {
      const rd = gaugeReading(metric, d);
      if (!rd) return;
      h = [...(histories.get(id) ?? []), rd.value].slice(-HISTORY);
    }
    histories.set(id, h);
    history = h;
  });

  const SW = 100;
  const SH = 30;
  const pts = $derived(sparkPoints(history, SW, SH, metric === 'net' ? undefined : 100));
  const area = $derived(pts ? `0,${SH} ${pts} ${SW},${SH}` : '');
  const gid = `spark-${Math.random().toString(36).slice(2, 8)}`;
</script>

<div class="gauge {r?.level ?? 'normal'}" class:na={!r}>
  <div class="dial">
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <circle class="track" cx="50" cy="50" r="42" pathLength="100" />
      <circle class="arc" cx="50" cy="50" r="42" pathLength="100" style:stroke-dasharray="{(r?.frac ?? 0) * 75} 100" />
    </svg>
    <div class="value">
      {#if r}
        <span class="num">{r.text}</span><span class="unit">{r.unit}</span>
      {:else}
        <span class="num dim">–</span>
      {/if}
    </div>
    <div class="label"><Icon node={META[metric].icon} size="1.15em" stroke={2} />{META[metric].label}</div>
  </div>
  <div class="side">
    <div class="side-label">{META[metric].label}</div>
    {#if up}<div class="sub">↑ {up[0]} {up[1]}</div>{/if}
    {#if vram}<div class="sub">{vram}</div>{/if}
    {#if top}{@render topProc(top, 'beside')}{/if}
    <svg class="spark" viewBox="0 0 {SW} {SH}" preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id={gid} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="currentColor" stop-opacity="0.35" />
          <stop offset="1" stop-color="currentColor" stop-opacity="0" />
        </linearGradient>
      </defs>
      {#if pts}
        <polygon points={area} fill="url(#{gid})" />
        <polyline points={pts} fill="none" stroke="currentColor" stroke-width="1.6" vector-effect="non-scaling-stroke" stroke-linejoin="round" />
      {/if}
    </svg>
  </div>
  {#if top}{@render topProc(top, 'under')}{/if}
</div>

{#snippet topProc(t: { text: string; pid: number }, where: 'beside' | 'under')}
  <div class="top {where}" title="{t.text} (PID {t.pid})"><span class="tname">{t.text}</span><span class="pid">{t.pid}</span></div>
{/snippet}

<style>
  .gauge {
    --c: var(--accent-ink);
    --glow: var(--accent-glow);
    position: absolute;
    inset: 0;
    container-type: size;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    padding: clamp(8px, 8cqmin, 16px);
    gap: 4px;
  }
  .amber { --c: var(--warn); --glow: color-mix(in oklab, var(--warn) 55%, transparent); }
  .red { --c: var(--danger); --glow: color-mix(in oklab, var(--danger) 60%, transparent); }

  .dial {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
  }
  .dial svg {
    position: absolute;
    height: 100%;
    max-width: 100%;
    aspect-ratio: 1;
    transform: rotate(135deg);
    overflow: visible;
  }
  circle { fill: none; stroke-width: 7; stroke-linecap: round; }
  .track { stroke: var(--track); stroke-dasharray: 75 100; }
  .arc {
    stroke: var(--c);
    filter: drop-shadow(0 0 4px var(--glow));
    /* The arc steps with each 1 s sample, no 700 ms glide: three gauges gliding in turn kept the
       WebView repainting (and re-blurring every glass card) most of the time, ~33 fps on the Tab A8. */
    transition: stroke 400ms var(--ease-out);
  }
  .value {
    position: relative;
    display: flex;
    align-items: baseline;
    font-variant-numeric: tabular-nums;
    line-height: 1;
  }
  .num { font-size: clamp(16px, 21cqmin, 44px); font-weight: 800; letter-spacing: -0.04em; }
  .num.dim { color: var(--faint); }
  .unit { font-size: clamp(9px, 9cqmin, 16px); font-weight: 700; color: var(--muted); margin-left: 2px; }
  .label {
    position: absolute;
    bottom: 2%;
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: clamp(9px, 8.5cqmin, 13px);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .side { display: none; }
  .spark { color: var(--c); width: 100%; display: block; }

  /* Tall: sparkline under the dial. */
  @container (aspect-ratio < 0.8) {
    .side { display: block; flex: none; }
    .side-label { display: none; }
    .sub { text-align: center; }
    .spark { height: clamp(24px, 18cqh, 80px); }
    .dial { flex: none; height: min(100cqw, 66cqh); }
  }

  /* Wide: dial left, label + sparkline right. */
  @container (aspect-ratio > 1.45) {
    .gauge { flex-direction: row; align-items: center; gap: clamp(10px, 6cqw, 22px); }
    .dial { flex: none; height: 100%; aspect-ratio: 1; }
    .label { display: none; }
    .side { display: flex; flex-direction: column; justify-content: center; gap: 6px; flex: 1; min-width: 0; height: 100%; }
    .side-label {
      font-size: clamp(10px, 11cqh, 15px);
      font-weight: 700;
      letter-spacing: 0.08em;
      text-transform: uppercase;
      color: var(--muted);
    }
    .spark { height: 42cqh; }
  }
  .sub { font-size: clamp(9px, 8cqmin, 12px); font-weight: 600; color: var(--muted); font-variant-numeric: tabular-nums; }
  .na .dial svg { opacity: 0.5; }

  .top {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 0.4em;
    min-width: 0;
    font-size: clamp(9px, 8cqmin, 12.5px);
    font-weight: 650;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .tname { overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .pid { flex: none; font-size: 0.82em; font-weight: 600; color: var(--muted); }
  .top.under { flex: none; }
  .top.beside { display: none; }
  @container (aspect-ratio > 1.45) {
    .top.under { display: none; }
    .top.beside { display: flex; justify-content: flex-start; font-size: clamp(10px, 10cqh, 14px); }
  }
</style>
