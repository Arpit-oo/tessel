/** Processes: the gauge cards' "who's using it" line and the Processes sheet (host procs.rs). */
import type { GaugeMetric } from './widgets';

/** What the Processes sheet is ordered by (host `procs::Sort`). */
export type ProcSort = 'cpu' | 'ram' | 'gpu';

/** One sheet row. `cpu`/`gpu` are % of the whole machine; `protected`: End task is refused. */
export interface ProcRow {
  pid: number;
  name: string;
  cpu: number;
  ram_mb: number;
  gpu: number;
  protected: boolean;
}

/** A gauge's top process. `value`: % for CPU/GPU, MB for RAM. */
export interface TopProc { name: string; pid: number; value: number }

/** NVML details on GPU gauges. */
export interface GpuInfo { name: string | null; vram_used_mb: number; vram_total_mb: number; temp_c: number }

/** Which top list (and sheet order) a metric uses; network has no per-process figure. */
function topKey(metric: GaugeMetric): ProcSort | null {
  switch (metric) {
    case 'cpu': return 'cpu';
    case 'ram': return 'ram';
    case 'gpu':
    case 'gpu_temp': return 'gpu';
    default: return null;
  }
}

/** The sheet opened from a gauge sorts by that gauge's metric (CPU for network). */
export function sheetSort(metric: GaugeMetric): ProcSort {
  return topKey(metric) ?? 'cpu';
}

const isTop = (t: unknown): t is TopProc =>
  !!t && typeof t === 'object' && typeof (t as TopProc).name === 'string' && typeof (t as TopProc).pid === 'number' && typeof (t as TopProc).value === 'number';

/** The gauge payload's top list for this metric, if the host sent one. */
export function gaugeTop(metric: GaugeMetric, data: Record<string, unknown>): TopProc[] | undefined {
  const key = topKey(metric);
  const list = key ? (data.top as Record<string, unknown> | undefined)?.[key] : undefined;
  return Array.isArray(list) && list.every(isTop) ? list : undefined;
}

/** `850 MB`, `1.5 GB`, `10 GB`. */
export function formatMb(mb: number): string {
  if (mb < 999.5) return `${Math.round(mb)} MB`;
  const gb = mb / 1024;
  return `${gb < 9.95 ? gb.toFixed(1) : Math.round(gb)} GB`;
}

/** `38%`, `<1%` for a trace, `0%` for none. */
export function formatPct(v: number): string {
  if (v > 0 && v < 0.5) return '<1%';
  return `${Math.round(v)}%`;
}

/** The card's line under the gauge: `chrome.exe · 38%` (PID shown beside it in small type). */
export function topLine(metric: GaugeMetric, top: TopProc[] | undefined): { text: string; pid: number } | null {
  const key = topKey(metric);
  const t = top?.[0];
  if (!key || !t) return null;
  return { text: `${t.name} · ${key === 'ram' ? formatMb(t.value) : formatPct(t.value)}`, pid: t.pid };
}

const value = (r: ProcRow, by: ProcSort) => (by === 'ram' ? r.ram_mb : by === 'gpu' ? r.gpu : r.cpu);
/** Comparison order, as on the host: the metric, then the others. */
const KEYS: Record<ProcSort, ProcSort[]> = { cpu: ['cpu', 'ram', 'gpu'], ram: ['ram', 'cpu', 'gpu'], gpu: ['gpu', 'cpu', 'ram'] };

/** Rows highest first by `by`; ties by the other metrics, then name, then PID. Returns a new array. */
export function sortRows(rows: readonly ProcRow[], by: ProcSort): ProcRow[] {
  return [...rows].sort((a, b) => {
    for (const k of KEYS[by]) {
      const d = value(b, k) - value(a, k);
      if (d) return d;
    }
    return a.name.localeCompare(b.name) || a.pid - b.pid;
  });
}

// ── End task in flight ───────────────────────────────────────────────────────

/** Rows showing "Ending…": PID → when that lapses (ms). */
export type Ending = Record<number, number>;
/** Fallback: a reply that never arrives doesn't leave a row stuck. */
export const ENDING_MS = 5000;

/** End task sent for `pid` at `now`. */
export function endingStart(e: Ending, pid: number, now: number): Ending {
  return { ...e, [pid]: now + ENDING_MS };
}

/** The host answered: a refusal re-enables the row at once; success waits for it to leave the list. */
export function endingReply(e: Ending, pid: number, ok: boolean): Ending {
  if (ok || !(pid in e)) return e;
  const { [pid]: _, ...rest } = e;
  return rest;
}

/** Drop PIDs no longer listed and ones whose fallback lapsed. Returns `e` itself when nothing changes. */
export function endingPrune(e: Ending, listed: ReadonlySet<number>, now: number): Ending {
  const keep = Object.entries(e).filter(([pid, until]) => listed.has(Number(pid)) && until > now);
  return keep.length === Object.keys(e).length ? e : Object.fromEntries(keep);
}
