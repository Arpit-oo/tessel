<!--
  Idle screensaver: the deck dims under a full-screen dot-matrix clock and a now-playing strip. A touch
  only wakes: the whole pointer sequence (down, moves, up, click) stays on this layer, so nothing
  underneath is ever pressed. The content drifts a few pixels each minute against burn-in.
-->
<script lang="ts">
  import { fade } from 'svelte/transition';
  import { hostClock, live } from '../lib/live.svelte';
  import { positionAt } from '../lib/widgets';
  import DotClock from '../widgets/DotClock.svelte';

  const DRIFT_EVERY_MS = 60_000;
  const DRIFT_PX = 14;
  /** Clicks are swallowed this long after the wake touch lifts (the layer may already be gone). */
  const CLICK_GUARD_MS = 500;

  let { seconds = false, h24 = true, onwake }: {
    seconds?: boolean;
    h24?: boolean;
    onwake: () => void;
  } = $props();

  const np = $derived(live.nowPlaying?.title ? live.nowPlaying : null);
  $effect(() => hostClock.retain());
  const frac = $derived.by(() => {
    void hostClock.now;
    return np && np.durMs > 0 ? positionAt(np) / np.durMs : 0;
  });

  let drift = $state({ x: 0, y: 0 });
  $effect(() => {
    const id = setInterval(() => {
      drift = { x: Math.round((Math.random() * 2 - 1) * DRIFT_PX), y: Math.round((Math.random() * 2 - 1) * DRIFT_PX) };
    }, DRIFT_EVERY_MS);
    return () => clearInterval(id);
  });

  // ── Wake: swallow the touch, wake when the last finger lifts. ──
  const pointers = new Set<number>();
  function swallowClick(e: Event) {
    e.preventDefault();
    e.stopPropagation();
  }
  function armClickGuard() {
    window.addEventListener('click', swallowClick, true);
    setTimeout(() => window.removeEventListener('click', swallowClick, true), CLICK_GUARD_MS);
  }
  function down(e: PointerEvent) {
    e.preventDefault();
    e.stopPropagation();
    pointers.add(e.pointerId);
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  }
  function up(e: PointerEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (!pointers.delete(e.pointerId) || pointers.size > 0) return;
    armClickGuard();
    onwake();
  }
  function stop(e: Event) {
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div
  class="saver"
  role="button"
  tabindex="-1"
  aria-label="Screensaver. Tap to wake."
  onpointerdown={down}
  onpointerup={up}
  onpointercancel={up}
  onpointermove={stop}
  onclick={stop}
  oncontextmenu={stop}
  onkeydown={stop}
  in:fade={{ duration: 450 }}
  out:fade={{ duration: 200 }}
  onoutrostart={(e) => ((e.currentTarget as HTMLElement).style.pointerEvents = 'none')}
>
  {#if np?.artUrl}
    {#key np.artHash}<div class="wash" style:background-image={`url("${np.artUrl}")`} aria-hidden="true"></div>{/key}
  {/if}
  <div class="glow" aria-hidden="true"></div>

  <div class="content" style:transform="translate({drift.x}px, {drift.y}px)">
    <div class="clock"><DotClock {seconds} {h24} date /></div>

    {#if np}
      <div class="strip" class:playing={np.playing}>
        <div class="art">
          {#if np.artUrl}<img src={np.artUrl} alt="" draggable="false" />{/if}
        </div>
        <div class="meta">
          <div class="title">{np.title}</div>
          {#if np.artist}<div class="artist">{np.artist}</div>{/if}
          {#if np.durMs > 0}
            <div class="track"><div class="fill" style:transform="scaleX({frac})"></div></div>
          {/if}
        </div>
        <div class="eq" aria-label={np.playing ? 'Playing' : 'Paused'}><i></i><i></i><i></i><i></i></div>
      </div>
    {/if}
  </div>
</div>

<style>
  .saver {
    position: fixed;
    inset: 0;
    z-index: 50;
    overflow: hidden;
    background: var(--saver-bg); /* opaque: the deck under it neither shows nor burns in */
    touch-action: none;
    cursor: none;
  }
  .wash {
    position: absolute;
    inset: -15%;
    background-size: cover;
    background-position: center;
    filter: blur(60px) saturate(1.4);
    opacity: 0.16;
    animation: in 1.2s var(--ease-out) both;
  }
  .glow {
    position: absolute;
    inset: 0;
    background: radial-gradient(60% 50% at 50% 42%, color-mix(in oklab, var(--accent) 9%, transparent), transparent 70%);
  }
  .content {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    padding:
      calc(var(--safe-t) + 4vh)
      calc(var(--safe-r) + 5vw)
      calc(var(--safe-b) + 4vh)
      calc(var(--safe-l) + 5vw);
    gap: 3vh;
    transition: transform 4s ease-in-out;
  }
  .clock {
    position: relative;
    flex: 1;
    min-height: 0;
    /* A touch dimmer than on the deck: easy on the eyes and the panel. */
    --dot-lit: color-mix(in oklab, var(--accent) 72%, var(--text));
    --dot-off: color-mix(in oklab, var(--text) 6%, transparent);
  }

  .strip {
    flex: none;
    align-self: center;
    width: min(560px, 100%);
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 14px 10px 10px;
    border-radius: 18px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .art {
    width: 52px;
    height: 52px;
    flex: none;
    border-radius: 10px;
    overflow: hidden;
    background: var(--surface-2);
  }
  .art img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .meta { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .title, .artist { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .title { font-size: 15px; font-weight: 700; color: var(--text); }
  .artist { font-size: 13px; font-weight: 500; color: var(--muted); }
  .track { margin-top: 4px; height: 3px; border-radius: 2px; background: var(--track); overflow: hidden; }
  .fill {
    height: 100%;
    transform-origin: 0 50%;
    background: var(--accent-ink);
    opacity: 0.8;
    transition: transform 1s linear;
  }
  .eq { display: flex; align-items: flex-end; gap: 3px; height: 18px; flex: none; }
  .eq i {
    width: 3px;
    height: 100%;
    border-radius: 2px;
    background: var(--accent-ink);
    transform-origin: 50% 100%;
    transform: scaleY(0.25);
    opacity: 0.8;
  }
  .playing .eq i { animation: eq 1.1s ease-in-out infinite alternate; }
  .playing .eq i:nth-child(2) { animation-delay: -0.4s; animation-duration: 0.9s; }
  .playing .eq i:nth-child(3) { animation-delay: -0.7s; animation-duration: 1.3s; }
  .playing .eq i:nth-child(4) { animation-delay: -0.2s; animation-duration: 1s; }

  @media (orientation: landscape) and (max-height: 500px) {
    .content { gap: 2vh; padding-top: calc(var(--safe-t) + 2vh); padding-bottom: calc(var(--safe-b) + 2vh); }
    .strip { padding: 6px 12px 6px 6px; }
    .art { width: 40px; height: 40px; }
  }

  @keyframes in { from { opacity: 0; } }
  @keyframes eq {
    from { transform: scaleY(0.25); }
    to { transform: scaleY(1); }
  }
</style>
