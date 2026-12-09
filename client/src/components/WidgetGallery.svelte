<!--
  Widget gallery: every widget as a live preview (the real widget components, fed sample data),
  and the chosen one's options. `value` null = no widget (a button card).
-->
<script module lang="ts">
  import { BANDS } from '../lib/widgets';
  import { live, PREVIEW_PREFIX } from '../lib/live.svelte';
  import type { WidgetName } from '../lib/actions';
  import { synthBands } from '../widgets/vis/dsp';

  /** Tile id a preview of `kind` reads its sample data from. */
  export const previewId = (kind: WidgetName) => `${PREVIEW_PREFIX}${kind}`;

  const ART =
    'data:image/svg+xml,' +
    encodeURIComponent(
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff7a59"/><stop offset=".55" stop-color="#b44cff"/><stop offset="1" stop-color="#2b2fff"/></linearGradient></defs><rect width="120" height="120" fill="url(#g)"/><circle cx="60" cy="60" r="30" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="2"/><circle cx="60" cy="60" r="6" fill="#fff" fill-opacity=".6"/></svg>`,
    );

  /** Put sample payloads in the live store for the previews (kept across snapshots, see `retain`). */
  export function seedPreviews() {
    live.tiles.set(previewId('now_playing'), {
      title: 'Midnight City', artist: 'M83', album: 'Hurry Up, We’re Dreaming', playing: true,
      posMs: 94_000, durMs: 243_000, at: Date.now(), artUrl: ART, artHash: 'preview', palette: ['#b44cff', '#ff7a59'],
    });
    live.tiles.set(previewId('volume'), { level: 0.62, muted: false });
    live.tiles.set(previewId('gauge'), {
      cpu: 38, ram: 61, gpu: 72, gpu_temp: 64, net_down: 2_400_000, net_up: 180_000,
      history: { cpu: [22, 30, 28, 41, 35, 52, 47, 38, 44, 31, 36, 40, 38] },
    });
  }

  type FrameListener = (bands: Float32Array) => void;
  const listeners = new Set<FrameListener>();
  let timer: ReturnType<typeof setInterval> | undefined;

  /** Sample visualizer frames (~30 fps) while any preview listens: a synthetic song with a beat. */
  export function sampleFrames(l: FrameListener): () => void {
    listeners.add(l);
    if (!timer) {
      const bands = new Float32Array(BANDS);
      const t0 = performance.now();
      timer = setInterval(() => {
        synthBands(performance.now() - t0, bands);
        for (const f of listeners) f(bands);
      }, 33);
    }
    return () => {
      listeners.delete(l);
      if (listeners.size === 0) { clearInterval(timer); timer = undefined; }
    };
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte';
  import DotClock from '../widgets/DotClock.svelte';
  import DotTimer from '../widgets/DotTimer.svelte';
  import FlipClock from '../widgets/FlipClock.svelte';
  import Gauge from '../widgets/Gauge.svelte';
  import LifeWeeks from '../widgets/LifeWeeks.svelte';
  import Lyrics from '../widgets/Lyrics.svelte';
  import NowPlaying from '../widgets/NowPlaying.svelte';
  import Visualizer from '../widgets/Visualizer.svelte';
  import Volume from '../widgets/Volume.svelte';
  import { WIDGET_DEFAULTS } from '../lib/actions';
  import { ui } from '../lib/icons';
  import type { WidgetKind } from '../lib/protocol';

  let { value, onchange }: {
    value: WidgetKind | null;
    onchange: (w: WidgetKind) => void;
  } = $props();

  $effect(() => seedPreviews());

  const CARDS: { kind: WidgetName; name: string; blurb: string; wide: boolean }[] = [
    { kind: 'clock', name: 'Clock', blurb: 'Dot matrix or flip, plus a timer', wide: true },
    { kind: 'now_playing', name: 'Now playing', blurb: 'Track, art and controls', wide: true },
    { kind: 'lyrics', name: 'Lyrics', blurb: 'Synced lyrics, Bountiful styles', wide: true },
    { kind: 'visualizer', name: 'Visualizer', blurb: 'Your PC’s audio, live', wide: true },
    { kind: 'volume', name: 'Volume', blurb: 'Drag to set, tap to mute', wide: false },
    { kind: 'gauge', name: 'Gauge', blurb: 'CPU, RAM, GPU, network', wide: false },
    { kind: 'timer', name: 'Timer', blurb: 'Countdown or stopwatch', wide: false },
    { kind: 'life_weeks', name: 'Life in weeks', blurb: 'Every week of your life, one dot', wide: true },
  ];

  /** Options as shown in the previews: the chosen card's draft, defaults for the rest. */
  const shown = (kind: WidgetName): WidgetKind => (value?.kind === kind ? value : WIDGET_DEFAULTS[kind]);
  const noop = () => {};

  function pick(kind: WidgetName) {
    if (value?.kind !== kind) onchange({ ...WIDGET_DEFAULTS[kind] });
  }
  const set = (patch: Partial<WidgetKind>) => value && onchange({ ...value, ...patch } as WidgetKind);

  const METRICS = [
    ['cpu', 'CPU'], ['ram', 'RAM'], ['gpu', 'GPU'], ['gpu_temp', 'GPU temp'], ['net', 'Network'],
  ] as const;
  const STYLES = [
    ['bars', 'Bars'], ['mirror', 'Mirror'], ['radial', 'Radial'], ['wave', 'Wave'], ['ring', 'Ring'],
    ['led', 'LED'], ['peaks', 'Peaks'], ['orb', 'Orb'], ['particles', 'Particles'], ['terrain', 'Terrain'],
  ] as const;
  const VIS_COLORS = [['accent', 'Accent'], ['rainbow', 'Rainbow'], ['palette', 'Album art']] as const;
  const CLOCK_STYLES = [['dot_matrix', 'Dot matrix'], ['flip', 'Flip']] as const;
  const TIMER_MODES = [['countdown', 'Countdown'], ['stopwatch', 'Stopwatch']] as const;
  /** The card's own chips (lib/widgets TIMER_PRESETS); any other length is typed in. */
  const MINUTES = [1, 5, 10, 25];
</script>

<div class="gallery" role="radiogroup" aria-label="Widgets">
  {#each CARDS as c (c.kind)}
    {@const w = shown(c.kind)}
    <button
      class="card"
      class:wide={c.wide}
      class:on={value?.kind === c.kind}
      role="radio"
      aria-checked={value?.kind === c.kind}
      onclick={() => pick(c.kind)}
    >
      <div class="preview" inert>
        {#if w.kind === 'clock'}
          {#if w.style === 'flip'}
            <FlipClock seconds={w.seconds} h24={w.h24} date={w.date} />
          {:else}
            <DotClock seconds={w.seconds} h24={w.h24} date={w.date} />
          {/if}
        {:else if w.kind === 'now_playing'}
          <NowPlaying id={previewId('now_playing')} />
        {:else if w.kind === 'visualizer'}
          <Visualizer style={w.style} color={w.color} caps={w.caps} frames={sampleFrames} />
        {:else if w.kind === 'volume'}
          <Volume id={previewId('volume')} send={noop} />
        {:else if w.kind === 'gauge'}
          <Gauge id={previewId('gauge')} metric={w.metric} />
        {:else if w.kind === 'timer'}
          <DotTimer id={previewId('timer')} minutes={w.minutes} mode={w.mode} />
        {:else if w.kind === 'lyrics'}
          <Lyrics />
        {:else if w.kind === 'life_weeks'}
          <LifeWeeks birth={w.birth} years={w.years} />
        {/if}
      </div>
      <div class="cap">
        <div>
          <div class="name">{c.name}</div>
          <div class="blurb">{c.blurb}</div>
        </div>
        <span class="tick" aria-hidden="true"><Icon node={ui.Check} size={16} stroke={3} /></span>
      </div>
    </button>
  {/each}
</div>

{#if value?.kind === 'lyrics'}
  <p class="note">Draws in this device's lyrics look (Customise → Lyrics, or Look on the lyrics screen). Tap the card to open lyrics full screen.</p>
{:else if value && value.kind !== 'now_playing' && value.kind !== 'volume'}
  <section class="opts" aria-label="Widget options">
    {#if value.kind === 'clock'}
      <div class="opt col">
        <span class="k">Style</span>
        <div class="seg" role="radiogroup" aria-label="Clock style">
          {#each CLOCK_STYLES as [v, l] (v)}
            <button role="radio" aria-checked={value.style === v} class:on={value.style === v} onclick={() => set({ style: v })}>{l}</button>
          {/each}
        </div>
      </div>
      <div class="opt">
        <span class="k">Seconds</span>
        <button class="switch" role="switch" aria-checked={value.seconds} aria-label="Show seconds" onclick={() => set({ seconds: !(value as { seconds: boolean }).seconds })}><span class="knob"></span></button>
      </div>
      <div class="opt">
        <span class="k">24-hour</span>
        <button class="switch" role="switch" aria-checked={value.h24} aria-label="24-hour clock" onclick={() => set({ h24: !(value as { h24: boolean }).h24 })}><span class="knob"></span></button>
      </div>
      <div class="opt">
        <span class="k">Date</span>
        <button class="switch" role="switch" aria-checked={value.date} aria-label="Show the date" onclick={() => set({ date: !(value as { date: boolean }).date })}><span class="knob"></span></button>
      </div>
      <p class="note">On the deck, the small timer icon in the card's corner turns it into a timer.</p>
    {:else if value.kind === 'visualizer'}
      {@const vis = value}
      <div class="opt col">
        <span class="k">Style</span>
        <div class="styles" role="radiogroup" aria-label="Visualizer style">
          {#each STYLES as [v, l] (v)}
            <button role="radio" class="vstyle" aria-checked={vis.style === v} class:on={vis.style === v} onclick={() => set({ style: v })}>
              <span class="mini" inert><Visualizer style={v} color={vis.color ?? 'accent'} caps={vis.caps ?? true} frames={sampleFrames} /></span>
              <span class="vname">{l}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="opt col">
        <span class="k">Colour</span>
        <div class="seg" role="radiogroup" aria-label="Visualizer colour">
          {#each VIS_COLORS as [v, l] (v)}
            <button role="radio" aria-checked={(vis.color ?? 'accent') === v} class:on={(vis.color ?? 'accent') === v} onclick={() => set({ color: v })}>{l}</button>
          {/each}
        </div>
      </div>
      {#if vis.style === 'bars'}
        <div class="opt">
          <span class="k">Peak caps</span>
          <button class="switch" role="switch" aria-checked={vis.caps ?? true} aria-label="Falling peak caps" onclick={() => set({ caps: !(vis.caps ?? true) })}><span class="knob"></span></button>
        </div>
      {/if}
    {:else if value.kind === 'gauge'}
      <div class="opt col">
        <span class="k">Shows</span>
        <div class="seg" role="radiogroup" aria-label="Gauge metric">
          {#each METRICS as [v, l] (v)}
            <button role="radio" aria-checked={value.metric === v} class:on={value.metric === v} onclick={() => set({ metric: v })}>{l}</button>
          {/each}
        </div>
      </div>
    {:else if value.kind === 'life_weeks'}
      <div class="opt col">
        <span class="k">Born</span>
        <input
          class="date"
          type="date"
          value={value.birth}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).value;
            if (/^\d{4}-\d{2}-\d{2}$/.test(v)) set({ birth: v });
          }}
        />
      </div>
      <div class="opt col">
        <span class="k">Life length (years)</span>
        <div class="seg" role="radiogroup" aria-label="Life length">
          {#each [80, 90, 100] as y (y)}
            <button role="radio" aria-checked={value.years === y} class:on={value.years === y} onclick={() => set({ years: y })}>{y}</button>
          {/each}
        </div>
      </div>
      <p class="note">Your birth date is saved only in your Tessel config on this PC.</p>
    {:else if value.kind === 'timer'}
      <div class="opt col">
        <span class="k">Counts</span>
        <div class="seg" role="radiogroup" aria-label="Timer mode">
          {#each TIMER_MODES as [v, l] (v)}
            <button role="radio" aria-checked={value.mode === v} class:on={value.mode === v} onclick={() => set({ mode: v })}>{l}</button>
          {/each}
        </div>
      </div>
      {#if value.mode === 'countdown'}
      <div class="opt col">
        <span class="k">Minutes</span>
        <div class="seg" role="radiogroup" aria-label="Timer length">
          {#each MINUTES as m (m)}
            <button role="radio" aria-checked={value.minutes === m} class:on={value.minutes === m} onclick={() => set({ minutes: m })}>{m}</button>
          {/each}
          <label class="custom">
            <span class="sr">Custom minutes</span>
            <input
              type="number"
              min="1"
              max="1440"
              inputmode="numeric"
              value={value.minutes}
              oninput={(e) => {
                const n = Math.round(Number((e.currentTarget as HTMLInputElement).value));
                if (Number.isFinite(n) && n >= 1) set({ minutes: Math.min(1440, n) });
              }}
            />
            <span>min</span>
          </label>
        </div>
      </div>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
    grid-auto-flow: dense;
    gap: 16px;
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    text-align: left;
    border-radius: 22px;
    padding: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    transition: transform 180ms var(--ease-out), border-color 180ms var(--ease-out), box-shadow 220ms var(--ease-out);
    animation: pop 360ms var(--ease-out) backwards;
  }
  .card.wide { grid-column: span 2; }
  .card:active { transform: scale(0.985); }
  .card.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft), 0 18px 40px -24px var(--accent-glow);
  }
  .preview {
    position: relative;
    height: 132px;
    border-radius: 14px;
    overflow: hidden;
    background: rgb(var(--glass-rgb) / 0.75);
    border: 1px solid var(--line);
    container-type: size;
    pointer-events: none;
  }
  .cap { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 6px 4px; }
  .name { font-size: 16px; font-weight: 800; letter-spacing: -0.01em; }
  .blurb { font-size: 13px; color: var(--muted); margin-top: 2px; }
  .tick {
    flex: none;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--on-accent);
    background: var(--accent);
    opacity: 0;
    transform: scale(0.6);
    transition: opacity 180ms var(--ease-out), transform 220ms var(--ease-out);
  }
  .card.on .tick { opacity: 1; transform: none; }

  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: 16px 32px;
    padding: 20px 24px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    animation: pop 260ms var(--ease-out) backwards;
  }
  .opt { display: flex; align-items: center; gap: 16px; min-height: 48px; }
  .opt.col { flex-direction: column; align-items: flex-start; gap: 10px; width: 100%; }
  .k { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .seg { display: flex; flex-wrap: wrap; gap: 8px; }
  .seg > button, .custom {
    min-height: 48px;
    min-width: 56px;
    padding: 0 18px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out);
  }
  .seg > button.on { background: var(--accent); color: var(--on-accent); border-color: transparent; }
  /* Visualizer styles: each choice is its own live preview. */
  .styles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    gap: 10px;
    width: 100%;
  }
  .vstyle {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 6px 10px;
    border-radius: 16px;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: border-color 160ms var(--ease-out), box-shadow 200ms var(--ease-out);
  }
  .vstyle.on { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  .mini {
    position: relative;
    display: block;
    height: 76px;
    border-radius: 11px;
    overflow: hidden;
    background: rgb(var(--glass-rgb) / 0.75);
    pointer-events: none;
  }
  .vname { font-size: 14px; font-weight: 700; padding-left: 4px; }
  .vstyle.on .vname { color: var(--accent-ink); }
  .custom { display: inline-flex; align-items: center; gap: 8px; color: var(--muted); }
  .custom input {
    width: 64px;
    height: 34px;
    font: inherit;
    font-weight: 800;
    color: var(--text);
    text-align: right;
    background: transparent;
    border: 0;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .date {
    height: 44px;
    padding: 0 14px;
    font: inherit;
    font-weight: 700;
    color: var(--text);
    color-scheme: dark;
    background: rgb(var(--glass-rgb) / 0.6);
    border: 1px solid color-mix(in srgb, var(--text) 18%, transparent);
    border-radius: 12px;
    user-select: text;
    -webkit-user-select: text;
  }
  .note { flex-basis: 100%; margin: 0; font-size: 13.5px; color: var(--muted); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }

  .switch {
    flex: none;
    width: 64px;
    height: 36px;
    padding: 4px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: background-color 200ms var(--ease-out);
  }
  .knob { display: block; width: 26px; height: 26px; border-radius: 50%; background: var(--text); transition: transform 200ms var(--ease-out); }
  .switch[aria-checked='true'] { background: var(--accent); border-color: transparent; }
  .switch[aria-checked='true'] .knob { transform: translateX(28px); background: var(--on-accent); }

  @media (max-width: 600px) { .card.wide { grid-column: auto; } }
  @keyframes pop { from { opacity: 0; transform: translateY(10px) scale(0.98); } }
</style>
