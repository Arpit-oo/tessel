<!--
  Lyrics card: a Bountiful Lyrics Stage sized to the card, in this device's lyrics look (no edge
  glow: the card has its own frame). On the live deck it subscribes to the lyrics feed and runs
  while on screen; the deck unmounts it under the screensaver, and the stage holds while the
  page is hidden. Elsewhere (editor, gallery) it is a still preview. Tap opens the lyrics screen.
-->
<script lang="ts">
  import LyricsStage from '../components/LyricsStage.svelte';
  import { artUrl } from '../lib/bountiful';
  import { ui } from '../lib/icons';
  import { live } from '../lib/live.svelte';
  import { lyricsFeed } from '../lib/lyricsFeed.svelte';
  import type { LyricsLook } from '../lib/protocol';
  import Icon from '../components/Icon.svelte';

  let { look, deck = false }: { look?: LyricsLook; deck?: boolean } = $props();
  const shown = $derived(look ?? lyricsFeed.look);

  $effect(() => (deck ? lyricsFeed.retain() : undefined));

  const np = $derived(live.nowPlaying);
  const view = $derived(lyricsFeed.view);
  const art = $derived(artUrl(np?.artHash ?? null) ?? np?.artUrl ?? null);
  const position = () => lyricsFeed.clock.position();
  const note = $derived(
    view.kind === 'synced' ? null
    : view.kind === 'idle' ? 'Nothing playing'
    : view.kind === 'loading' ? 'Finding lyrics…'
    : view.kind === 'plain' ? (view.lines.find((l) => l) ?? 'Lyrics')
    : 'No lyrics for this song',
  );
</script>

<div class="lyr">
  {#if deck}
    <LyricsStage look={shown} lyrics={view.kind === 'synced' ? view.lyrics : null} {art} hostPalette={np?.palette ?? null} {position}
      playing={np?.playing ?? false} glow={false} small />
    {#if note}
      <div class="note"><Icon node={ui.MicVocal} size={18} stroke={2} /><span>{note}</span></div>
    {/if}
  {:else}
    <div class="still" aria-hidden="true">
      <span class="dim">neon rain</span>
      <span class="hot">soft</span>
      <span class="dim">on the glass</span>
    </div>
  {/if}
</div>

<style>
  .lyr {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    background: #07060b;
  }
  .note {
    position: absolute;
    inset: auto 0 0 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 0 14px 14px;
    font-size: 14px;
    font-weight: 700;
    color: rgb(255 255 255 / 0.78);
    text-shadow: 0 1px 12px rgb(0 0 0 / 0.6);
    pointer-events: none;
  }
  .note span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .still {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.35em;
    font-family: 'BL Jakarta', 'Plus Jakarta Sans', sans-serif;
    color: #fff;
    background: radial-gradient(70% 90% at 25% 15%, color-mix(in oklab, var(--accent) 50%, #000), transparent 70%), radial-gradient(70% 80% at 90% 100%, #3a1d6e, transparent 70%), #08070d;
  }
  .still .dim { font-size: 15px; font-weight: 600; opacity: 0.5; }
  .still .hot { font-size: 34px; font-weight: 800; text-shadow: 0 0 22px color-mix(in oklab, var(--accent) 70%, #fff); }
</style>
