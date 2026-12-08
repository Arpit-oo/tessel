<!--
  Now playing: blurred album-art backdrop, art, title/artist (marquee when too long), progress, and
  prev / play / next zones. The zones are `data-tile="<id>#prev|play|next"`, so the deck's press
  tracker drives them with the same rules as tiles (fire on lift, slide-off cancels, swipes never
  press).
-->
<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { ui } from '../lib/icons';
  import { hostClock, live } from '../lib/live.svelte';
  import { formatClock, positionAt, type NowPlayingView } from '../lib/widgets';
  import Marquee from './Marquee.svelte';

  let { id, activeSub = null, flashes = {} }: {
    id: string;
    activeSub?: string | null;
    /** Fire counters by full press id (`<id>#next`), to replay the zone flash. */
    flashes?: Record<string, number>;
  } = $props();

  const np = $derived(live.tiles.get(id) as NowPlayingView | undefined);
  const has = $derived(!!np?.title);

  $effect(() => hostClock.retain());
  const pos = $derived.by(() => {
    void hostClock.now; // re-read every second
    return np ? positionAt(np) : 0;
  });
  const frac = $derived(np && np.durMs > 0 ? pos / np.durMs : 0);

  const zones = ['prev', 'play', 'next'] as const;
</script>

<div class="np" class:empty={!has} class:playing={np?.playing}>
  {#if np?.artUrl}
    {#key np.artHash}
      <div class="wash" style:background-image={`url("${np.artUrl}")`} aria-hidden="true"></div>
    {/key}
  {/if}
  <div class="scrim" aria-hidden="true"></div>

  <div class="body">
    <div class="art" aria-hidden="true">
      {#if np?.artUrl}
        {#key np.artHash}<img src={np.artUrl} alt="" draggable="false" />{/key}
      {:else}
        <div class="art-empty"><Icon node={ui.Music} size="42%" stroke={1.6} /></div>
      {/if}
    </div>

    <div class="info">
      <div class="meta">
        {#if has}
          <Marquee text={np!.title!} class="title" />
          {#if np!.artist}<Marquee text={np!.artist} class="artist" />{/if}
        {:else}
          <div class="title idle">Nothing playing</div>
          <div class="artist">Start music on your PC</div>
        {/if}
      </div>

      {#if has && np!.durMs > 0}
        <div class="progress" aria-label="{formatClock(pos)} of {formatClock(np!.durMs)}">
          <div class="track"><div class="fill" style:transform="scaleX({frac})"></div></div>
          <div class="times"><span>{formatClock(pos)}</span><span>−{formatClock(np!.durMs - pos)}</span></div>
        </div>
      {/if}

      <div class="controls">
        {#each zones as z (z)}
          <div
            class="zone {z}"
            class:active={activeSub === z}
            data-tile="{id}#{z}"
            role="button"
            aria-label={z === 'play' ? (np?.playing ? 'Pause' : 'Play') : z === 'prev' ? 'Previous track' : 'Next track'}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              {#if z === 'prev'}
                <path d="M6 5.5v13" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" />
                <path d="M19 6.3v11.4a1 1 0 0 1-1.53.85l-9.1-5.7a1 1 0 0 1 0-1.7l9.1-5.7A1 1 0 0 1 19 6.3Z" />
              {:else if z === 'next'}
                <path d="M18 5.5v13" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" />
                <path d="M5 6.3v11.4a1 1 0 0 0 1.53.85l9.1-5.7a1 1 0 0 0 0-1.7l-9.1-5.7A1 1 0 0 0 5 6.3Z" />
              {:else if np?.playing}
                <rect x="6" y="4.5" width="4.2" height="15" rx="1.3" />
                <rect x="13.8" y="4.5" width="4.2" height="15" rx="1.3" />
              {:else}
                <path d="M7.5 5.2v13.6a1 1 0 0 0 1.52.85l10.6-6.8a1 1 0 0 0 0-1.7L9.02 4.35A1 1 0 0 0 7.5 5.2Z" />
              {/if}
            </svg>
            {#key flashes[`${id}#${z}`] ?? 0}
              {#if (flashes[`${id}#${z}`] ?? 0) > 0}<span class="ping" aria-hidden="true"></span>{/if}
            {/key}
          </div>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .np {
    position: absolute;
    inset: 0;
    container-type: size;
    overflow: hidden;
    border-radius: inherit;
  }
  .wash {
    position: absolute;
    inset: -20%;
    background-size: cover;
    background-position: center;
    filter: blur(28px) saturate(1.5) brightness(var(--wash-bright));
    transform: scale(1.1);
    opacity: 0.85;
    animation: wash-in 700ms var(--ease-out) both;
  }
  .scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(180deg, rgb(var(--veil) / var(--veil-0)), rgb(var(--veil) / var(--veil-1)) 70%, rgb(var(--veil) / var(--veil-2))),
      radial-gradient(120% 90% at 0% 0%, transparent, rgb(var(--veil) / calc(var(--veil-0) + 0.2)));
  }
  .empty .scrim { background: none; }

  /* Wide (default): art left, info right. */
  .body {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    gap: clamp(10px, 5cqw, 20px);
    padding: clamp(10px, 9cqh, 18px);
  }
  .art {
    position: relative;
    flex: none;
    height: 100%;
    aspect-ratio: 1;
    max-width: 44cqw;
    border-radius: calc(var(--radius) * 0.7);
    overflow: hidden;
    background: var(--surface);
    box-shadow:
      0 12px 28px -10px var(--shadow-deep),
      0 0 0 1px var(--line);
    transition: transform 500ms var(--ease-out);
  }
  .np:not(.playing) .art { transform: scale(0.94); }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    animation: art-in 500ms var(--ease-out) both;
  }
  .art-empty {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--faint);
    background:
      radial-gradient(80% 80% at 30% 20%, var(--accent-soft), transparent 70%),
      var(--surface);
  }
  .info {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
  }
  .meta { min-width: 0; display: grid; gap: 2px; }
  .meta :global(.title) {
    font-size: clamp(13px, 13cqh, 22px);
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text);
  }
  .meta :global(.artist) {
    font-size: clamp(11px, 9.5cqh, 16px);
    font-weight: 500;
    color: color-mix(in oklab, var(--text) 72%, transparent);
  }
  .title.idle { color: var(--muted); }
  .empty .artist { color: var(--faint); }

  .progress { display: grid; gap: 4px; }
  .track {
    height: 4px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    width: 100%;
    transform-origin: 0 50%;
    background: var(--accent-ink);
    box-shadow: 0 0 10px var(--accent-glow);
    /* Steps once a second, no gliding transition: a bar that is always animating makes the WebView
       repaint every frame, and with glass cards that halves the frame rate on the Tab A8. On a
       song the step is a pixel or two. */
  }
  .times {
    display: flex;
    justify-content: space-between;
    font-size: clamp(9px, 7cqh, 11.5px);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  .controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }
  .zone {
    position: relative;
    flex: 1;
    height: clamp(34px, 26cqh, 56px);
    display: grid;
    place-items: center;
    border-radius: 999px;
    color: var(--text);
    transition: transform 160ms var(--ease-out), background-color 160ms var(--ease-out);
  }
  .zone svg { width: clamp(18px, 15cqh, 28px); height: auto; fill: currentColor; }
  .zone.play svg { width: clamp(22px, 19cqh, 34px); }
  .zone.play {
    flex: 1.3;
    background: var(--chip-bg);
    box-shadow: inset 0 1px 0 var(--sheen);
  }
  .zone.active {
    transform: scale(0.88);
    background: color-mix(in oklab, var(--accent) 30%, transparent);
    color: var(--accent-ink);
  }
  .empty .zone { color: var(--muted); }
  .ping {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    background: radial-gradient(closest-side, var(--accent-glow), transparent);
    animation: ping 480ms var(--ease-out) forwards;
  }

  /* Tall (portrait 1×2): art on top, info below. */
  @container (aspect-ratio < 0.8) {
    .body {
      flex-direction: column;
      align-items: stretch;
      padding: clamp(10px, 7cqw, 16px);
      gap: clamp(8px, 4cqh, 16px);
    }
    .art { height: auto; width: 100%; max-width: none; max-height: 52cqh; align-self: center; }
    .info { height: auto; flex: 1; }
    .meta :global(.title) { font-size: clamp(13px, 10cqw, 22px); }
    .meta :global(.artist) { font-size: clamp(11px, 7.5cqw, 16px); }
    .zone { height: clamp(34px, 20cqw, 56px); }
    .zone svg { width: clamp(18px, 12cqw, 28px); }
    .zone.play svg { width: clamp(22px, 15cqw, 34px); }
    .times { font-size: clamp(9px, 6cqw, 11.5px); }
  }

  /* Square (1×1): the art is the backdrop; title and controls over it. */
  @container (0.8 <= aspect-ratio < 1.45) {
    .art { display: none; }
    .wash { filter: blur(6px) saturate(1.3) brightness(0.6); inset: -6%; }
    .body { padding: clamp(8px, 8cqmin, 14px); }
    .info { height: 100%; }
    .meta :global(.title) { font-size: clamp(12px, 12cqmin, 18px); }
    .meta :global(.artist) { font-size: clamp(10px, 9cqmin, 14px); }
    .times { display: none; }
    .zone { height: clamp(30px, 26cqmin, 48px); }
    .zone svg { width: clamp(16px, 15cqmin, 24px); }
    .zone.play svg { width: clamp(20px, 19cqmin, 30px); }
  }

  @keyframes wash-in { from { opacity: 0; } }
  @keyframes art-in { from { opacity: 0; transform: scale(1.04); } }
  @keyframes ping {
    from { opacity: 0.9; transform: scale(0.5); }
    to { opacity: 0; transform: scale(1.3); }
  }
</style>
