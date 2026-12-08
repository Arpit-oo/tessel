<!--
  Processes: the top 8 processes by CPU, RAM or GPU (opened from a gauge card, sorted by its
  metric), refreshed every second by the host while the sheet is open. Each row has a
  hold-to-confirm End task; core Windows processes and Tessel itself can't be ended.
-->
<script lang="ts">
  import HoldRing from '../components/HoldRing.svelte';
  import Icon from '../components/Icon.svelte';
  import Sheet from '../components/Sheet.svelte';
  import { buzz } from '../lib/haptics';
  import { ui } from '../lib/icons';
  import { pressable } from '../lib/press';
  import { ENDING_MS, endingPrune, endingStart, formatMb, formatPct, sortRows, type Ending, type GpuInfo, type ProcRow, type ProcSort } from '../lib/procs';
  import type { ClientMsg } from '../lib/protocol';

  const HOLD_MS = 800;

  let { open, sort = $bindable('cpu'), ending = $bindable({}), rows, gauge, live, send, onclose }: {
    open: boolean;
    /** Order of the rows (the host sends the top 8 by it). */
    sort: ProcSort;
    /**
     * End task sent, row shows "Ending…". The owner clears a PID when the host refuses
     * (`kill_result` with ok false); here it clears when the row leaves the list, or after
     * ENDING_MS if no answer came.
     */
    ending: Ending;
    rows: ProcRow[] | null;
    /** The tapped gauge's latest payload: machine totals and GPU details for the summary. */
    gauge: Record<string, unknown> | undefined;
    /** Connected and on screen: only then does the host stream. */
    live: boolean;
    send: (m: ClientMsg) => void;
    onclose: () => void;
  } = $props();

  // Stream while open, connected and visible; re-sent on every reconnect or sort change.
  $effect(() => {
    if (!open || !live) return;
    send({ t: 'processes', open: true, sort });
    return () => send({ t: 'processes', open: false });
  });

  /** Row under a finger: its position is frozen until the finger lifts, so the hold stays on it. */
  let holding = $state<number | null>(null);
  let frozen: ProcRow[] = [];

  const sorted = $derived(sortRows(rows ?? [], sort));
  const shown = $derived.by(() => {
    if (holding === null) return sorted;
    const now = new Map((rows ?? []).map((r) => [r.pid, r]));
    return frozen.map((r) => now.get(r.pid) ?? r);
  });

  const listed = $derived(new Set((rows ?? []).map((r) => r.pid)));
  function prune() { ending = endingPrune(ending, listed, Date.now()); }
  $effect(prune);
  $effect(() => { if (!open) { holding = null; ending = {}; } });

  function onactive(pid: number, active: boolean) {
    if (active) {
      frozen = shown;
      holding = pid;
    } else if (holding === pid) {
      holding = null;
    }
  }

  function end(r: ProcRow) {
    if (r.protected || ending[r.pid]) return;
    ending = endingStart(ending, r.pid, Date.now());
    buzz('press');
    send({ t: 'kill', pid: r.pid, name: r.name });
    setTimeout(prune, ENDING_MS + 50); // even if the stream stalls, the row comes back
  }

  const COLS: { key: ProcSort; label: string }[] = [
    { key: 'cpu', label: 'CPU' },
    { key: 'ram', label: 'RAM' },
    { key: 'gpu', label: 'GPU' },
  ];

  const num = (k: string) => (typeof gauge?.[k] === 'number' ? (gauge[k] as number) : null);
  const totals = $derived(
    [
      { k: 'CPU', v: num('cpu') },
      { k: 'RAM', v: num('ram') },
      { k: 'GPU', v: num('gpu') },
    ].filter((t) => t.v !== null),
  );
  const gpu = $derived(gauge?.gpu_info as GpuInfo | undefined);
</script>

<Sheet {open} title="Processes" size="wide" {onclose}>
  {#if totals.length > 0 || gpu}
    <div class="summary">
      {#each totals as t (t.k)}
        <div class="total"><span class="tk">{t.k}</span><span class="tv">{formatPct(t.v ?? 0)}</span></div>
      {/each}
      {#if gpu}
        <div class="gpu">
          {#if gpu.name}<span class="gname">{gpu.name}</span>{/if}
          {#if gpu.vram_total_mb > 0}<span>VRAM {formatMb(gpu.vram_used_mb)} / {formatMb(gpu.vram_total_mb)}</span>{/if}
          <span>{Math.round(gpu.temp_c)}°C</span>
        </div>
      {/if}
    </div>
  {/if}

  <div class="table" role="table" aria-label="Top processes by {sort.toUpperCase()}">
    <div class="row head" role="row">
      <span role="columnheader" class="c-name">Name</span>
      <span role="columnheader" class="c-pid">PID</span>
      {#each COLS as c (c.key)}
        <span role="columnheader" class="c-num" aria-sort={sort === c.key ? 'descending' : 'none'}>
          <button class="sort" class:on={sort === c.key} onclick={() => (sort = c.key)}>
            {c.label}{#if sort === c.key}<Icon node={ui.ChevronDown} size={16} stroke={2.5} />{/if}
          </button>
        </span>
      {/each}
      <span role="columnheader" class="c-act"><span class="sr">End task</span></span>
    </div>

    {#if rows === null}
      <p class="note">Reading processes…</p>
    {:else if shown.length === 0}
      <p class="note">No processes reported.</p>
    {:else}
      {#each shown as r (r.pid)}
        <div class="row" role="row" class:held={holding === r.pid} class:gone={!!ending[r.pid]}>
          <span role="cell" class="c-name" title={r.name}>{r.name}</span>
          <span role="cell" class="c-pid">{r.pid}</span>
          <span role="cell" class="c-num" class:on={sort === 'cpu'}>{formatPct(r.cpu)}</span>
          <span role="cell" class="c-num" class:on={sort === 'ram'}>{formatMb(r.ram_mb)}</span>
          <span role="cell" class="c-num" class:on={sort === 'gpu'}>{formatPct(r.gpu)}</span>
          <span role="cell" class="c-act">
            {#if r.protected}
              <span class="locked" title="Windows or Tessel needs this process"><Icon node={ui.Lock} size={16} />Protected</span>
            {:else}
              <button
                class="end"
                class:active={holding === r.pid}
                disabled={!!ending[r.pid]}
                aria-label="End {r.name} ({r.pid}), hold to confirm"
                use:pressable={{
                  has: { hold: true },
                  holdMs: HOLD_MS,
                  disabled: !!ending[r.pid],
                  onpress: () => end(r),
                  onactive: (a) => onactive(r.pid, a),
                }}
              >
                <span class="ring"><HoldRing active={holding === r.pid} ms={HOLD_MS} size={22} stroke={4} /></span>
                {ending[r.pid] ? 'Ending…' : 'End task'}
              </button>
            {/if}
          </span>
        </div>
      {/each}
    {/if}
  </div>
  <p class="hint">Hold End task to confirm. Unsaved work in that app is lost.</p>
</Sheet>

<style>
  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 28px;
  }
  .total { display: flex; align-items: baseline; gap: 8px; }
  .tk { font-size: 13px; font-weight: 700; letter-spacing: 0.08em; color: var(--muted); }
  .tv { font-size: 26px; font-weight: 800; letter-spacing: -0.03em; font-variant-numeric: tabular-nums; }
  .gpu {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin-left: auto;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .gname { color: var(--text); }

  .table { display: flex; flex-direction: column; }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 5.5rem 5.5rem 6.5rem 5.5rem 9.5rem;
    align-items: center;
    gap: 12px;
    min-height: 60px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
    font-variant-numeric: tabular-nums;
    transition: background-color 200ms var(--ease-out), opacity 200ms var(--ease-out);
  }
  .row.head { min-height: 48px; border-bottom-color: var(--line-2); }
  .row.held { background: var(--surface); }
  .row.gone { opacity: 0.45; }
  [role='columnheader'] { font-size: 13px; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); }
  .c-name { font-size: 17px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .head .c-name { font-size: 13px; }
  .c-pid { font-size: 14px; color: var(--muted); }
  .c-num { text-align: right; font-size: 16px; font-weight: 600; color: var(--muted); }
  .c-num.on { color: var(--text); font-weight: 750; }
  .c-act { display: flex; justify-content: flex-end; }
  .sort {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    width: 100%;
    min-height: 44px;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    color: inherit;
  }
  .sort.on { color: var(--accent-ink); }
  .end {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    padding: 0 16px 0 12px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    color: var(--danger);
    background: color-mix(in oklab, var(--danger) 10%, transparent);
    border: 1px solid color-mix(in oklab, var(--danger) 35%, transparent);
    touch-action: none;
    user-select: none;
    transition: background-color 180ms var(--ease-out), transform 180ms var(--ease-out);
  }
  .end.active { background: color-mix(in oklab, var(--danger) 18%, transparent); transform: scale(0.98); }
  .end:disabled { opacity: 0.6; }
  .ring { display: grid; }
  .locked { display: inline-flex; align-items: center; gap: 6px; font-size: 14px; font-weight: 600; color: var(--muted); padding-right: 12px; }
  .note { margin: 0; padding: 24px 12px; color: var(--muted); font-size: 15px; }
  .hint { margin: 0; font-size: 14px; color: var(--muted); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }

  /* Narrow (phone portrait): drop the PID column, tighter numbers. */
  @media (max-width: 700px) {
    .row { grid-template-columns: minmax(0, 1fr) 3.6rem 4.6rem 3.6rem 7.5rem; gap: 8px; padding: 0 4px; }
    .c-pid { display: none; }
    .end { padding: 0 12px 0 8px; font-size: 14px; }
  }
</style>
