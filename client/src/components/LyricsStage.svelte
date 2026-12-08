<!--
  A Bountiful Lyrics Stage (backdrop, lyrics, edge glow) filling its box. Used by the lyrics
  screen, lyrics cards and the Bountiful wallpaper looks (`lyrics={null}`, no glow).

  The frame loop runs only while it has something to move (synced lyrics, a moving glow or the
  night sky) and the stage is on screen, not paused (screensaver, hidden page, covered) and the
  page is visible. Paused, every CSS animation inside holds too.
-->
<script lang="ts">
  import type { Palette } from '@bountiful/core/color';
  import type { SyncedLyrics } from '@bountiful/core/lyrics/model';
  import type { Stage } from '@bountiful/core/stage';
  import { untrack } from 'svelte';
  import { loadBountiful, paletteFromHost, sampleArt, settingsFor } from '../lib/bountiful';
  import type { LyricsLook } from '../lib/protocol';

  let { look, lyrics = null, art = null, hostPalette = null, position = () => 0, playing = false, glow = true, small = false, paused = false, showLyrics = true }: {
    look: LyricsLook;
    lyrics?: SyncedLyrics | null;
    /** Cover URL (the host's `/art/<hash>`, or a data URL). */
    art?: string | null;
    /** The host's colours for the cover, used if its pixels can't be read. */
    hostPalette?: string[] | null;
    /** Playback position now (ms), read each frame. */
    position?: () => number;
    playing?: boolean;
    glow?: boolean;
    /** A card: smaller words. */
    small?: boolean;
    paused?: boolean;
    /** `false`: backdrop (and glow) only. */
    showLyrics?: boolean;
  } = $props();

  let box = $state<HTMLDivElement>();
  let stage = $state.raw<Stage | null>(null);
  let onScreen = $state(true);
  let pageHidden = $state(typeof document !== 'undefined' && document.hidden);

  $effect(() => {
    const host = box;
    if (!host) return;
    let s: Stage | null = null;
    let gone = false;
    void loadBountiful().then((core) => {
      if (gone) return;
      s = new core.Stage(host, settingsFor(untrack(() => look), { small: untrack(() => small), glow: untrack(() => glow) }), {
        lyrics: untrack(() => showLyrics),
        glow: untrack(() => glow),
        transparent: false,
      });
      // No beat data from SMTC: Bountiful's glow falls back to its own pulse.
      s.setBeats([]);
      stage = s;
    }).catch(() => {
      // The chunk didn't load (network blip, stale page): the next mount tries again.
    });
    const io = new IntersectionObserver((entries) => (onScreen = entries.some((e) => e.isIntersecting)));
    io.observe(host);
    const vis = () => (pageHidden = document.hidden);
    document.addEventListener('visibilitychange', vis);
    return () => {
      io.disconnect();
      document.removeEventListener('visibilitychange', vis);
      gone = true;
      s?.destroy();
      stage = null;
    };
  });

  $effect(() => {
    stage?.applySettings(settingsFor(look, { small, glow }));
  });

  $effect(() => {
    const s = stage;
    if (!s) return;
    s.setLyrics(showLyrics ? lyrics : null);
    s.update(untrack(() => position()));
  });

  // Art and its palette: the palette waits for the pixels; a late answer for old art is dropped.
  $effect(() => {
    const s = stage;
    const url = art;
    const fallback = untrack(() => paletteFromHost(hostPalette));
    if (!s) return;
    s.setArt(url);
    if (!url) {
      if (fallback) s.setPalette(fallback);
      return;
    }
    let current = true;
    sampleArt(url).then((p: Palette | null) => {
      const pal = p ?? fallback;
      if (current && pal) s.setPalette(pal);
    });
    return () => (current = false);
  });

  const still = $derived(paused || !onScreen || pageHidden);
  const moving = $derived(!!stage && !still && ((showLyrics && !!lyrics) || (glow && look.glow !== 'none') || look.background === 'sky'));

  $effect(() => {
    const s = stage;
    if (!s || !moving) return;
    let frame = 0;
    const tick = () => {
      s.update(position());
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  });

  // The glow runs on Web Animations, which CSS can't hold: pause and resume them by hand.
  $effect(() => {
    const host = box;
    if (!host || !stage || !still) return;
    const held = host.getAnimations({ subtree: true }).filter((a) => a.playState === 'running');
    held.forEach((a) => a.pause());
    return () => held.forEach((a) => a.playState === 'paused' && a.play());
  });

  // Paused while playing stops: one update keeps the words where the song is.
  $effect(() => {
    void playing;
    if (stage && !moving) stage.update(untrack(() => position()));
  });
</script>

<div class="lyrics-stage" class:bl-paused={still} bind:this={box}></div>

<style>
  .lyrics-stage {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    container-type: size;
  }
</style>
