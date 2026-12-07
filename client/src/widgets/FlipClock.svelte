<!--
  Split-flap clock on host time (local clock + snapshot offset). Lays out as HH:MM[:SS] in a row
  when its box is wide, and stacks HH / MM [/ SS] when it is square or tall (portrait 1×2, 1×1).
-->
<script lang="ts">
  import { hostClock } from '../lib/live.svelte';
  import FlipDigit from './FlipDigit.svelte';
  import { digitsFor, meridiem } from './flip';

  let { seconds = false, h24 = true, date = false }: {
    seconds?: boolean;
    h24?: boolean;
    /** Show the weekday and date under the clock (screensaver). */
    date?: boolean;
  } = $props();

  $effect(() => hostClock.retain());

  const now = $derived(new Date(hostClock.now));
  const d = $derived(digitsFor(now, { seconds, h24 }));
  const groups = $derived(seconds ? [d.slice(0, 2), d.slice(2, 4), d.slice(4, 6)] : [d.slice(0, 2), d.slice(2, 4)]);
  const ampm = $derived(h24 ? null : meridiem(now));
  const dateText = $derived(
    date ? now.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' }) : '',
  );
  const label = $derived(
    now.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit', hour12: !h24, ...(seconds ? { second: '2-digit' } : {}) }),
  );
</script>

<div class="fc" class:secs={seconds} class:h12={!h24} class:dated={date} role="timer" aria-label={label}>
  <div class="clock">
    {#each groups as g, gi (gi)}
      {#if gi > 0}<div class="colon" aria-hidden="true"><i></i><i></i></div>{/if}
      <div class="group">
        <FlipDigit ch={g[0]} />
        <FlipDigit ch={g[1]} />
      </div>
    {/each}
    {#if ampm}<span class="ampm">{ampm}</span>{/if}
  </div>
  {#if date}<div class="date">{dateText}</div>{/if}
</div>

<style>
  .fc {
    position: absolute;
    inset: 0;
    container-type: size;
    display: grid;
    place-content: center;
    justify-items: center;
  }
  .clock {
    /* Row: HH:MM is 3.1 card-heights wide (4.8 with seconds), plus AM/PM in 12-hour mode. */
    --dh: min(76cqh, calc(90cqw / 3.1));
    --gap: calc(var(--dh) * 0.05);
    display: flex;
    align-items: center;
  }
  .secs .clock { --dh: min(76cqh, calc(90cqw / 4.8)); }
  .h12 .clock { --dh: min(76cqh, calc(90cqw / 3.5)); }
  .h12.secs .clock { --dh: min(76cqh, calc(90cqw / 5.2)); }
  .dated .clock { --dh: min(56cqh, calc(88cqw / 3.1)); }
  .dated.secs .clock { --dh: min(56cqh, calc(88cqw / 4.8)); }

  .group { position: relative; display: flex; gap: var(--gap); }
  .colon {
    width: calc(var(--dh) * 0.28);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(var(--dh) * 0.2);
  }
  .colon i {
    width: calc(var(--dh) * 0.075);
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--accent-ink);
    box-shadow: 0 0 calc(var(--dh) * 0.08) var(--accent-glow);
    opacity: 0.85;
  }
  .ampm {
    align-self: flex-end;
    margin-left: calc(var(--dh) * 0.08);
    font-size: max(8px, calc(var(--dh) * 0.16));
    font-weight: 800;
    letter-spacing: 0.08em;
    line-height: 1;
    color: var(--muted);
  }
  .date {
    margin-top: calc(var(--dh, 10cqh) * 0.2);
    font-size: clamp(13px, 4.2cqmin, 30px);
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--muted);
  }

  /* Square or tall box: stack the groups, one per row. */
  @container (aspect-ratio < 1.4) {
    .clock {
      --dh: min(calc(86cqw / 1.41), calc(86cqh / 2.2));
      flex-direction: column;
      gap: calc(var(--dh) * 0.12);
    }
    .secs .clock { --dh: min(calc(86cqw / 1.41), calc(88cqh / 3.3)); }
    .dated .clock { --dh: min(calc(80cqw / 1.41), calc(70cqh / 2.2)); }
    .dated.secs .clock { --dh: min(calc(80cqw / 1.41), calc(74cqh / 3.3)); }
    .h12 .clock { --dh: min(calc(86cqw / 1.41), calc(80cqh / 2.45)); }
    .colon { display: none; }
    .ampm { align-self: center; margin: 0; }
  }
</style>
