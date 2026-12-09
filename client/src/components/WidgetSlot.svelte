<!-- Renders a tile's widget. Data comes from the live store (keyed by tile id), not the snapshot. -->
<script lang="ts">
  import { clockFaces } from '../lib/faces.svelte';
  import { ui } from '../lib/icons';
  import type { ClientMsg, TileView, WidgetKind } from '../lib/protocol';
  import { CLOCK_FACE, CLOCK_FACE_TIMER, FACE_SWITCH } from '../lib/widgets';
  import DotClock from '../widgets/DotClock.svelte';
  import DotTimer from '../widgets/DotTimer.svelte';
  import FlipClock from '../widgets/FlipClock.svelte';
  import Gauge from '../widgets/Gauge.svelte';
  import LifeWeeks from '../widgets/LifeWeeks.svelte';
  import Lyrics from '../widgets/Lyrics.svelte';
  import NowPlaying from '../widgets/NowPlaying.svelte';
  import Visualizer from '../widgets/Visualizer.svelte';
  import Volume from '../widgets/Volume.svelte';
  import Icon from './Icon.svelte';

  let { tile, widget, send, activeSub = null, flashes = {}, deck = false }: {
    tile: TileView;
    widget: WidgetKind;
    send: (m: ClientMsg) => void;
    /** Sub-target (`prev`, `mute`, ...) currently under the finger. */
    activeSub?: string | null;
    flashes?: Record<string, number>;
    /** On the live deck: widget controls that only make sense there (timer chips, face switch). */
    deck?: boolean;
  } = $props();

  /** A clock card turned to its timer face (deck only; everywhere else it shows the time). */
  const face = $derived(deck && widget.kind === 'clock' && clockFaces.timer.has(tile.id));
  /** `activeSub` inside the face: `"timer#m5"` → `"m5"`. */
  const faceSub = (sub: string | null) => {
    const pre = `${CLOCK_FACE.slice(1)}#`;
    return sub?.startsWith(pre) ? sub.slice(pre.length) : null;
  };
</script>

{#if widget.kind === 'clock'}
  {#if face}
    <DotTimer
      id={tile.id + CLOCK_FACE}
      minutes={CLOCK_FACE_TIMER.minutes}
      chips
      pressId={tile.id + CLOCK_FACE}
      activeSub={faceSub(activeSub)}
      pressed={activeSub === CLOCK_FACE.slice(1)}
    />
  {:else if widget.style === 'flip'}
    <FlipClock seconds={widget.seconds} h24={widget.h24} date={widget.date} />
  {:else}
    <DotClock seconds={widget.seconds} h24={widget.h24} date={widget.date} />
  {/if}
  {#if deck}
    <span
      class="face-switch"
      class:active={activeSub === FACE_SWITCH.slice(1)}
      data-tile={tile.id + FACE_SWITCH}
      role="button"
      aria-label={face ? 'Show the clock' : 'Show the timer'}
    >
      <Icon node={face ? ui.Clock : ui.Timer} size="100%" stroke={2.2} />
    </span>
  {/if}
{:else if widget.kind === 'now_playing'}
  <NowPlaying id={tile.id} {activeSub} {flashes} />
{:else if widget.kind === 'visualizer'}
  <Visualizer style={widget.style} color={widget.color} caps={widget.caps} />
{:else if widget.kind === 'volume'}
  <Volume id={tile.id} {send} {activeSub} />
{:else if widget.kind === 'gauge'}
  <Gauge id={tile.id} metric={widget.metric} />
{:else if widget.kind === 'timer'}
  <DotTimer id={tile.id} minutes={widget.minutes} mode={widget.mode} chips={deck} {activeSub} />
{:else if widget.kind === 'lyrics'}
  <Lyrics {deck} />
{:else if widget.kind === 'life_weeks'}
  <LifeWeeks birth={widget.birth} years={widget.years} />
{/if}

<style>
  /* Small, quiet switch in the corner; a generous invisible hit area around the icon. */
  .face-switch {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    width: 44px;
    height: 44px;
    padding: 12px;
    color: var(--muted);
    opacity: 0.55;
    transition: opacity 160ms var(--ease-out), transform 160ms var(--ease-out);
  }
  .face-switch.active { opacity: 1; transform: scale(0.88); }
</style>
