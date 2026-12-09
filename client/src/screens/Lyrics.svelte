<!--
  Lyrics screen (`screen = "lyrics"`): the song playing on the PC as Bountiful Lyrics draws it,
  full screen. A tap shows or hides the controls (back, the track, Look); Look opens the style
  panel beside the lyrics so every pick previews live. Lyrics without timing show as still text;
  a song without lyrics gets a calm card, never an endless spinner.
-->
<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import LyricsLookPicker from '../components/LyricsLookPicker.svelte';
  import LyricsStage from '../components/LyricsStage.svelte';
  import { backStack } from '../lib/back';
  import { artUrl, FONTS } from '../lib/bountiful';
  import type { Editor } from '../lib/edit';
  import { buzz } from '../lib/haptics';
  import { ui } from '../lib/icons';
  import { live } from '../lib/live.svelte';
  import { lyricsFeed } from '../lib/lyricsFeed.svelte';
  import { LyricsLookSaver, type LookPatch } from '../lib/lyricsLook';
  import type { LyricsLook } from '../lib/protocol';

  let { look: savedLook, editor, ready, rev, paused = false, waiting = 0, onagents, onclose, onerror }: {
    look: LyricsLook;
    editor: Editor;
    /** App's reactive `editor.ready`. */
    ready: boolean;
    /** Config revision of the snapshot on screen. */
    rev: number;
    /** Screensaver / hidden page. */
    paused?: boolean;
    /** Permission cards waiting: a button to them stays up whatever the chrome does. */
    waiting?: number;
    onagents: () => void;
    onclose: () => void;
    onerror: (msg: string) => void;
  } = $props();

  const CHROME_MS = 4500;

  $effect(() => lyricsFeed.retain());

  // ── Look: saved per device; picks show at once. ──
  let bump = $state(0);
  const saver = new LyricsLookSaver({
    send: (op) => editor.sendEdit(op, { quiet: true }),
    ready: () => editor.ready,
    hasSnapshot: (r) => editor.hasSnapshot(r),
    onError: (m) => onerror(m),
  });
  saver.onchange = () => bump++;
  $effect(() => {
    void rev;
    void ready;
    saver.kick();
  });
  const look = $derived.by(() => {
    void bump;
    return saver.apply(savedLook);
  });
  function pick(p: LookPatch) {
    buzz('press');
    saver.pick(p);
  }

  // ── What's playing. ──
  const np = $derived(live.nowPlaying);
  const view = $derived(lyricsFeed.view);
  const art = $derived(artUrl(np?.artHash ?? null) ?? np?.artUrl ?? null);
  const synced = $derived(view.kind === 'synced' ? view.lyrics : null);
  const position = () => lyricsFeed.clock.position();
  const fontFamily = $derived(FONTS.find((f) => f.id === look.font)?.family ?? 'inherit');

  // ── Chrome: shown on a tap, hides by itself; the Look panel keeps it up. ──
  let chrome = $state(true);
  let panel = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    chrome = true;
    clearTimeout(timer);
    if (!panel) timer = setTimeout(() => (chrome = false), CHROME_MS);
  }
  $effect(() => {
    wake();
    return () => clearTimeout(timer);
  });
  function tapStage() {
    if (panel) { closePanel(); return; }
    if (chrome) { chrome = false; clearTimeout(timer); } else wake();
  }
  function openPanel() {
    buzz('press');
    panel = true;
    chrome = true;
    clearTimeout(timer);
  }
  function closePanel() {
    panel = false;
    wake();
  }
  // Android Back: the panel first, then the screen.
  $effect(() => backStack().push(() => onclose()));
  $effect(() => {
    if (!panel) return;
    return backStack().push(() => closePanel());
  });

  const status = $derived.by(() => {
    switch (view.kind) {
      case 'idle': return { title: 'Nothing playing', sub: 'Play something on your PC and its lyrics show here.' };
      case 'loading': return { title: 'Finding lyrics…', sub: null };
      case 'none':
        return {
          title: 'No lyrics for this song',
          sub: view.reason === 'disabled' ? 'Lyrics are turned off in tessel.toml on your PC.'
            : view.reason === 'error' || view.reason === 'timeout' ? 'LRCLIB couldn’t be reached. They’ll come back with the next song.'
            : 'LRCLIB has no lyrics for it yet. Enjoy the music.',
        };
      default: return null;
    }
  });
</script>

<div class="lyrics" class:panel-open={panel}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="stage" onclick={tapStage}>
    <LyricsStage {look} lyrics={synced} {art} hostPalette={np?.palette ?? null} {position} playing={np?.playing ?? false} {paused} />

    {#if view.kind === 'plain'}
      <div class="plain" style:font-family={fontFamily}>
        {#each view.lines as line, i (i)}
          {#if line}<p>{line}</p>{:else}<p class="gap" aria-hidden="true"></p>{/if}
        {/each}
        <small>Timed lyrics aren’t available for this song.</small>
      </div>
    {:else if status}
      <div class="status" class:loading={view.kind === 'loading'} role="status">
        <div class="mark"><Icon node={view.kind === 'idle' ? ui.Music : ui.MicVocal} size={30} stroke={1.8} /></div>
        <p class="st">{status.title}</p>
        {#if status.sub}<p class="ss">{status.sub}</p>{/if}
      </div>
    {/if}
  </div>

  <div class="chrome" class:shown={chrome}>
    <button class="round back" aria-label="Back to the deck" onclick={() => { buzz('press'); onclose(); }}>
      <Icon node={ui.ChevronLeft} size={26} stroke={2.4} />
    </button>
    {#if np?.title}
      <div class="track">
        {#if np.artUrl}<img src={np.artUrl} alt="" />{/if}
        <div class="tm"><b>{np.title}</b>{#if np.artist}<span>{np.artist}</span>{/if}</div>
      </div>
    {/if}
    <span class="grow"></span>
    <button class="pill" onclick={openPanel} aria-expanded={panel}>
      <Icon node={ui.SlidersHorizontal} size={20} stroke={2.2} />Look
    </button>
  </div>

  {#if waiting > 0}
    <button class="pill ask" onclick={() => { buzz('press'); onagents(); }}>
      <Icon node={ui.ShieldAlert} size={20} stroke={2.2} />{waiting === 1 ? 'Claude is asking' : `${waiting} requests waiting`}
    </button>
  {/if}

  {#if panel}
    <aside class="look" aria-label="Lyrics look">
      <header>
        <h2>Lyrics look</h2>
        <button class="round" aria-label="Close" onclick={closePanel}><Icon node={ui.X} size={22} /></button>
      </header>
      <div class="scroll">
        <LyricsLookPicker {look} onpick={pick} />
        <p class="note">Saved for this device. Lyrics from LRCLIB; styles by Bountiful Lyrics.</p>
      </div>
    </aside>
  {/if}
</div>

<style>
  .lyrics {
    position: fixed;
    inset: 0;
    z-index: 5;
    background: #000;
    color: #fff;
    font-family: 'Plus Jakarta Sans', sans-serif;
  }
  .stage {
    position: absolute;
    inset: 0;
    transition: right 320ms var(--ease-out);
  }
  .panel-open .stage { right: min(46vw, 620px); }

  .plain {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: 12vh 8vw 14vh;
    text-align: center;
    font-size: clamp(22px, 3.4vmin, 40px);
    font-weight: 700;
    line-height: 1.35;
    text-shadow: 0 2px 24px rgb(0 0 0 / 0.5);
    -webkit-mask: linear-gradient(transparent, #000 10%, #000 88%, transparent);
    mask: linear-gradient(transparent, #000 10%, #000 88%, transparent);
  }
  .plain p { margin: 0 0 0.35em; }
  .plain .gap { height: 0.9em; }
  .plain small { display: block; margin-top: 2em; font: 600 14px 'Plus Jakarta Sans', sans-serif; opacity: 0.6; }

  .status {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(520px, 84%);
    display: grid;
    justify-items: center;
    gap: 10px;
    padding: 34px 30px 30px;
    text-align: center;
    border-radius: 28px;
    background: rgb(0 0 0 / 0.32);
    border: 1px solid rgb(255 255 255 / 0.12);
    -webkit-backdrop-filter: blur(18px);
    backdrop-filter: blur(18px);
    animation: rise 420ms var(--ease-out) both;
  }
  .mark { display: grid; place-items: center; width: 64px; height: 64px; border-radius: 50%; background: rgb(255 255 255 / 0.1); }
  .loading .mark { animation: breathe 1.8s ease-in-out infinite; }
  .st { margin: 6px 0 0; font-size: 24px; font-weight: 800; letter-spacing: -0.01em; }
  .ss { margin: 0; font-size: 15.5px; line-height: 1.5; color: rgb(255 255 255 / 0.72); }

  .chrome {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: calc(var(--safe-t, 0px) + 18px) calc(var(--safe-r, 0px) + 20px) 18px calc(var(--safe-l, 0px) + 20px);
    background: linear-gradient(rgb(0 0 0 / 0.45), transparent);
    opacity: 0;
    transform: translateY(-10px);
    pointer-events: none;
    transition: opacity 280ms var(--ease-out), transform 280ms var(--ease-out);
  }
  .chrome.shown { opacity: 1; transform: none; }
  .chrome.shown > * { pointer-events: auto; }
  .panel-open .chrome { right: min(46vw, 620px); }
  .grow { flex: 1; pointer-events: none !important; }
  .round {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    color: #fff;
    background: rgb(0 0 0 / 0.35);
    border: 1px solid rgb(255 255 255 / 0.16);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
  .track {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    max-width: 46vw;
    padding: 6px 16px 6px 6px;
    border-radius: 16px;
    background: rgb(0 0 0 / 0.3);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
  .track img { width: 42px; height: 42px; border-radius: 10px; object-fit: cover; }
  .tm { display: flex; flex-direction: column; min-width: 0; }
  .tm b, .tm span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tm b { font-size: 15px; }
  .tm span { font-size: 13px; color: rgb(255 255 255 / 0.68); }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: 52px;
    padding: 0 22px 0 18px;
    border-radius: 26px;
    font: 700 16px 'Plus Jakarta Sans', sans-serif;
    color: #fff;
    background: rgb(0 0 0 / 0.35);
    border: 1px solid rgb(255 255 255 / 0.16);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
  .ask {
    position: absolute;
    left: 50%;
    bottom: calc(var(--safe-b, 0px) + 22px);
    transform: translateX(-50%);
    z-index: 2;
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent, #fff);
    box-shadow: 0 16px 40px -18px var(--accent);
    animation: rise-pill 360ms var(--ease-out) both;
  }
  @keyframes rise-pill { from { opacity: 0; transform: translate(-50%, 12px); } }
  .pill[aria-expanded='true'] { background: var(--accent); border-color: transparent; color: var(--on-accent, #fff); }

  .look {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(46vw, 620px);
    display: flex;
    flex-direction: column;
    background: rgb(14 13 20 / 0.86);
    border-left: 1px solid rgb(255 255 255 / 0.1);
    -webkit-backdrop-filter: blur(24px) saturate(1.2);
    backdrop-filter: blur(24px) saturate(1.2);
    animation: slide 320ms var(--ease-out) both;
  }
  .look header { display: flex; align-items: center; justify-content: space-between; padding: calc(var(--safe-t, 0px) + 18px) 22px 10px 28px; }
  .look h2 { margin: 0; font-size: 22px; font-weight: 800; }
  .scroll { flex: 1; overflow-y: auto; padding: 10px 28px calc(var(--safe-b, 0px) + 28px); }
  .note { margin: 24px 0 0; font-size: 13px; color: rgb(255 255 255 / 0.55); }

  @media (orientation: portrait) {
    .panel-open .stage { right: 0; bottom: 58vh; }
    .panel-open .chrome { right: 0; }
    .look { top: auto; left: 0; width: auto; height: 58vh; border-left: 0; border-top: 1px solid rgb(255 255 255 / 0.1); border-radius: 26px 26px 0 0; }
  }
  @keyframes slide { from { transform: translateX(40px); opacity: 0; } }
  @keyframes rise { from { opacity: 0; transform: translate(-50%, -46%); } }
  @keyframes breathe { 50% { transform: scale(1.08); opacity: 0.7; } }
</style>
