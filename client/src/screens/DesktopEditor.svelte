<!--
  PC settings window (tray → Settings…, `http://127.0.0.1:7421/settings`): the deck editor in the
  PC's browser. Left: which device to edit (All devices = the shared view, or a paired device by
  name) and its pages. Centre: that device's screen at its last reported size, with its wallpaper,
  look and top bar, scaled to fit; landscape / portrait switch in the bar. The card editor,
  Customise and Processes open as the same big sheets the tablet uses.

  The session talks to the host's loopback socket (`/ws-local`, no token). It acts as the picked
  device (`as_device`), so device-only pages, theme and wallpaper show and edit as on that device;
  edits are recorded for undo as `pc-editor`. Nothing on a card ever runs from here (the host
  ignores presses from this session); widgets are live.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import Banner from '../components/Banner.svelte';
  import Icon from '../components/Icon.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Wallpaper from '../components/Wallpaper.svelte';
  import EditDeck from './EditDeck.svelte';
  import Customise from '../sheets/Customise.svelte';
  import Processes from '../sheets/Processes.svelte';
  import { emptyOverlay, type LookOverlay } from '../lib/customise';
  import { describeViewport, naturalOrientation, previewSize } from '../lib/desktop';
  import { Editor } from '../lib/edit';
  import { mediaUrl } from '../lib/host';
  import { ui } from '../lib/icons';
  import { layoutFor, levelTiles } from '../lib/layout';
  import { lyricsFeed } from '../lib/lyricsFeed.svelte';
  import { hostClock, ingestBinary, live } from '../lib/live.svelte';
  import { endingReply, type Ending, type ProcRow, type ProcSort } from '../lib/procs';
  import type { ClientMsg, Orientation, ServerMsg, Snapshot, Theme, Wallpaper as WallpaperT } from '../lib/protocol';
  import { keepEqual } from '../lib/stable';
  import { applyTheme, pickAccent, resolveAccent } from '../lib/theme';
  import { NOW_PLAYING_FEED, visibleWidgets } from '../lib/widgets';
  import { connectPcEditor, type ConnStatus, type DeckSocket } from '../lib/ws';

  const TOAST_MS = 6000;
  /** The device picked last time (by name), so a reload comes back to it. */
  const PICK_KEY = 'tessel.pcEditor.device';
  const noop = () => {};

  let snap = $state<Snapshot | null>(null);
  let status = $state<ConnStatus>('connecting');
  let toasts = $state<{ id: number; level: string; text: string }[]>([]);
  let toastSeq = 0;
  function toast(level: string, text: string) {
    const id = ++toastSeq;
    toasts = [...toasts, { id, level, text }].slice(-3);
    setTimeout(() => (toasts = toasts.filter((x) => x.id !== id)), TOAST_MS);
  }

  let sock: DeckSocket | null = null;
  const send = (m: ClientMsg) => sock?.send(m) ?? false;

  const editor = new Editor({ send, onError: (msg) => toast('error', msg) });
  const editState = () => ({ canUndo: editor.canUndo, canRedo: editor.canRedo, ready: editor.ready });
  let edit = $state(editState());
  editor.onchange = () => (edit = editState());

  // ── Which device this window edits as. ──

  let picked = $state<string | null>(localStorage.getItem(PICK_KEY));
  let orientation = $state<Orientation>('landscape');
  /** The device the orientation was last set for (a new pick starts on its own orientation). */
  let orientedFor: string | null | undefined;

  function pick(name: string | null) {
    if (name === picked) return;
    picked = name;
    if (name) localStorage.setItem(PICK_KEY, name);
    else localStorage.removeItem(PICK_KEY);
    editor.clearRedo();
    send({ t: 'as_device', name });
  }

  const devices = $derived(snap?.devices ?? []);
  const deviceViewport = $derived(devices.find((d) => d.name === picked)?.viewport ?? null);
  // A device that is no longer paired can't be edited as: back to the shared view.
  $effect(() => {
    if (snap?.devices && picked && !snap.devices.some((d) => d.name === picked)) untrack(() => pick(null));
  });
  $effect(() => {
    if (!snap?.devices || orientedFor === picked) return;
    orientedFor = picked;
    orientation = naturalOrientation(untrack(() => deviceViewport));
  });

  /** The previewed screen: the picked device's, turned to the orientation being edited. */
  const frame = $derived(previewSize(deviceViewport, orientation));
  const viewport = $derived({ width: frame.w, height: frame.h });
  /** The host has switched to the picked device (until then the bar would offer the wrong scope). */
  const viewing = $derived(snap ? snap.device_name || null : null);

  // ── Socket ──

  let procsOpen = $state(false);
  let procsSort = $state<ProcSort>('cpu');
  let procRows = $state<ProcRow[] | null>(null);
  let procEnding = $state<Ending>({});

  function onMessage(m: ServerMsg) {
    switch (m.t) {
      case 'snapshot': {
        const { t: _, ...s } = m;
        hostClock.offset = s.server_time_ms - Date.now();
        live.retain([...levelTiles(s).filter((t) => t.widget).map((t) => t.id), NOW_PLAYING_FEED]);
        snap = s;
        lyricsFeed.look = s.lyrics;
        editor.onSnapshot(s.rev, s.can_undo);
        break;
      }
      case 'edit_result': {
        const { t: _, ...r } = m;
        editor.onResult(r);
        break;
      }
      case 'banner':
        toast(m.level, m.text);
        break;
      case 'processes':
        if (procsOpen) procRows = m.rows;
        break;
      case 'kill_result':
        procEnding = endingReply(procEnding, m.pid, m.ok);
        break;
      case 'widget':
        live.ingest(
          m.tile,
          m.tile === NOW_PLAYING_FEED ? 'now_playing' : snap ? levelTiles(snap).find((t) => t.id === m.tile)?.widget?.kind : undefined,
          m.data,
        );
        break;
      // Agents and haptics are for the devices.
    }
  }

  $effect(() => {
    const s = connectPcEditor({
      onMessage,
      onBinary: ingestBinary,
      onStatus: (st) => {
        editor.disconnected();
        status = st;
        // A new session starts on the shared view: pick the device again.
        const name = untrack(() => picked);
        if (st === 'open' && name) s.send({ t: 'as_device', name });
      },
    });
    sock = s;
    return () => {
      s.close();
      if (sock === s) sock = null;
    };
  });

  let pageHidden = $state(document.hidden);
  $effect(() => {
    const on = () => (pageHidden = document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  });

  // ── Look: the previewed device's theme and wallpaper (with Customise's unsaved preview). ──

  let customiseOpen = $state(false);
  let lookOverlay = $state<LookOverlay>(emptyOverlay());
  const NO_WALLPAPER: WallpaperT = {
    kind: 'none', live: 'aurora', album_look: 'drift', color: '#0b0b10', gradient: [], angle: 155, image: null,
    dim: 0, blur: 0, saturation: 1, parallax: false,
  };
  const sameWallpaper = keepEqual<WallpaperT>();
  const wallpaper = $derived(sameWallpaper(
    snap ? { ...$state.snapshot(snap.wallpaper[orientation]), ...$state.snapshot(lookOverlay.wallpaper[orientation]), parallax: false } : NO_WALLPAPER,
  ));
  const theme = $derived<Theme | null>(snap ? { ...snap.theme, ...lookOverlay.theme } : null);

  let imageAccent = $state<string | null>(null);
  const accentImage = $derived(theme?.accent_from === 'wallpaper' && wallpaper.kind === 'image' ? wallpaper.image : null);
  $effect(() => {
    const file = accentImage;
    imageAccent = null;
    if (!file) return;
    let current = true;
    pickAccent(mediaUrl(file)).then((c) => current && (imageAccent = c));
    return () => (current = false);
  });
  const accent = $derived(theme ? resolveAccent(theme, { wallpaper, albumPalette: live.nowPlaying?.palette, imageAccent }) : '#7c5cff');

  $effect(() => {
    const root = document.documentElement;
    if (theme) applyTheme({ ...theme, accent }, root);
    root.setAttribute('data-tier', '1');
    root.setAttribute('data-wall', wallpaper.kind);
    root.setAttribute('data-pc', '');
  });
  $effect(() => {
    const who = viewing ?? 'All devices';
    document.title = `${who} · Tessel Settings`;
  });

  const needsArt = $derived(
    !!snap && (snap.wallpaper.landscape.kind === 'album_art' || snap.wallpaper.portrait.kind === 'album_art'
      || theme?.accent_from === 'album_art'),
  );
  // Live widgets: the host streams data for the cards on the previewed layout.
  $effect(() => {
    if (status !== 'open' || !snap) return;
    const widgets = visibleWidgets({
      shown: layoutFor(snap, viewport).tiles, onDeck: true, hidden: pageHidden, asleep: false, needsArt,
    });
    send({ t: 'visible', widgets });
  });

  function openProcesses() {
    procRows = null;
    procEnding = {};
    procsOpen = true;
  }
</script>

<div class="pc">
  {#if !snap}
    <div class="boot" role="status">
      <svg class="mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect x="2" y="2" width="12.5" height="12.5" rx="3.5" />
        <rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" />
        <rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" />
        <rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" />
      </svg>
      <p>{status === 'reconnecting' ? 'Waiting for Tessel… is it running?' : 'Connecting to Tessel…'}</p>
    </div>
  {:else}
    <EditDeck
      {snap}
      {viewport}
      {editor}
      {edit}
      {send}
      deviceLabel={viewing}
      oncustomise={() => (customiseOpen = true)}
      desktop={{ frame, onorientation: (o) => (orientation = o), sidebar, sidefoot, backdrop, topbar }}
    />
  {/if}
</div>

{#snippet sidebar()}
  <header class="brand">
    <svg class="logo" viewBox="0 0 32 32" aria-hidden="true">
      <rect x="2" y="2" width="12.5" height="12.5" rx="3.5" class="a" />
      <rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" />
      <rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" />
      <rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" />
    </svg>
    <div class="title"><b>Tessel</b><span>Settings</span></div>
    <span class="conn" class:off={status !== 'open'} title={status === 'open' ? 'Changes show on your devices as you make them' : 'Lost the connection to Tessel'}>
      <i></i>{status === 'open' ? 'Live' : 'Offline'}
    </span>
  </header>

  <section class="devices" aria-label="Device to edit">
    <h3 class="side-h">Editing for</h3>
    <button class="dev" class:on={picked == null} aria-pressed={picked == null} onclick={() => pick(null)}>
      <span class="ic"><Icon node={ui.Globe} size={18} /></span>
      <span class="txt"><b>All devices</b><small>Shared pages and look</small></span>
    </button>
    {#each devices as d (d.name)}
      <button class="dev" class:on={picked === d.name} aria-pressed={picked === d.name} onclick={() => pick(d.name)}>
        <span class="ic"><Icon node={ui.Tablet} size={18} /></span>
        <span class="txt"><b>{d.name}</b><small>{describeViewport(d.viewport)}</small></span>
      </button>
    {:else}
      <p class="none">No paired devices yet. Pair one from the Tessel tray icon to give it pages and a look of its own.</p>
    {/each}
  </section>
{/snippet}

{#snippet sidefoot()}
  <button class="procs" onclick={openProcesses}>
    <Icon node={ui.Cpu} size={18} />
    <span>Processes</span>
    <Icon node={ui.ChevronRight} size={16} />
  </button>
  <p class="foot">Changes save to your Tessel config on this PC and show on your devices right away.</p>
{/snippet}

{#snippet backdrop()}
  <Wallpaper {wallpaper} albumArt={live.nowPlaying?.artUrl ?? null} albumPalette={live.nowPlaying?.palette ?? null} tier={1} {accent} paused={pageHidden} />
{/snippet}

{#snippet topbar()}
  {#if snap}
    <TopBar
      profileName={snap.profile_name}
      path={snap.path}
      locked={snap.locked}
      screen="deck"
      badge={snap.agents_badge}
      status="open"
      onhome={noop}
      onlock={noop}
      onagents={noop}
      oncustomise={noop}
      onedit={noop}
      onsettings={noop}
      oncrumb={noop}
    />
  {/if}
{/snippet}

{#if snap}
  <Customise
    open={customiseOpen}
    onclose={() => (customiseOpen = false)}
    {snap}
    {editor}
    ready={edit.ready}
    {orientation}
    {accent}
    albumArt={live.nowPlaying?.artUrl ?? null}
    perfMode="best"
    tier={1}
    onperf={noop}
    onpreview={(o) => (lookOverlay = o)}
  />
  <Processes
    open={procsOpen}
    bind:sort={procsSort}
    bind:ending={procEnding}
    rows={procRows}
    gauge={undefined}
    live={status === 'open' && !pageHidden}
    {send}
    onclose={() => (procsOpen = false)}
  />
{/if}

{#if (snap?.banners.length ?? 0) > 0 || toasts.length > 0}
  <div class="banners">
    {#each snap?.banners ?? [] as b, i (`s${i}:${b.text}`)}
      <Banner level={b.level} text={b.text} />
    {/each}
    {#each toasts as b (b.id)}
      <Banner level={b.level} text={b.text} ondismiss={() => (toasts = toasts.filter((x) => x.id !== b.id))} />
    {/each}
  </div>
{/if}

<style>
  .pc {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    background:
      radial-gradient(60% 50% at 0% 0%, color-mix(in oklab, var(--accent) 14%, transparent), transparent 70%),
      radial-gradient(50% 60% at 100% 100%, color-mix(in oklab, var(--accent) 8%, transparent), transparent 70%),
      var(--bg);
    -webkit-user-select: none;
    user-select: none;
  }

  .boot {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 18px;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
  }
  .boot p { margin: 0; }
  .mark { width: 52px; height: 52px; }
  .mark rect { fill: var(--accent); opacity: 0.15; animation: boot 1.6s ease-in-out infinite; }
  .mark rect:nth-child(2) { animation-delay: 200ms; }
  .mark rect:nth-child(3) { animation-delay: 400ms; }
  .mark rect:nth-child(4) { animation-delay: 600ms; }
  @keyframes boot { 0%, 100% { opacity: 0.15; } 30% { opacity: 1; } }

  .brand { display: flex; align-items: center; gap: 12px; padding: 0 6px; }
  .logo { width: 30px; height: 30px; flex: none; }
  .logo rect { fill: color-mix(in oklab, var(--text) 30%, transparent); }
  .logo rect.a { fill: var(--accent); }
  .title { display: flex; flex-direction: column; line-height: 1.15; min-width: 0; }
  .title b { font-size: 17px; font-weight: 800; letter-spacing: -0.01em; }
  .title span { font-size: 12.5px; font-weight: 600; color: var(--muted); }
  .conn {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 26px;
    padding: 0 10px;
    border-radius: 99px;
    font-size: 11.5px;
    font-weight: 800;
    letter-spacing: 0.04em;
    color: var(--ok);
    background: color-mix(in oklab, var(--ok) 12%, transparent);
  }
  .conn i { width: 7px; height: 7px; border-radius: 50%; background: currentColor; box-shadow: 0 0 10px currentColor; }
  .conn.off { color: var(--warn); background: color-mix(in oklab, var(--warn) 12%, transparent); }

  .devices { display: flex; flex-direction: column; gap: 6px; }
  .side-h {
    margin: 0 0 4px;
    padding: 0 6px;
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .dev {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 12px;
    border-radius: 14px;
    text-align: left;
    border: 1px solid transparent;
    transition: background-color 180ms var(--ease-out), border-color 180ms var(--ease-out);
  }
  .dev:hover { background: var(--surface); }
  .dev.on { background: var(--surface-2); border-color: var(--line-2); }
  .ic {
    flex: none;
    width: 38px;
    height: 38px;
    display: grid;
    place-items: center;
    border-radius: 11px;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line);
    transition: color 180ms var(--ease-out), background-color 180ms var(--ease-out);
  }
  .dev.on .ic { color: var(--on-accent); background: var(--accent); border-color: transparent; box-shadow: 0 6px 18px -6px var(--accent-glow); }
  .txt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .txt b { font-size: 14.5px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .txt small { font-size: 12px; font-weight: 600; color: var(--faint); font-variant-numeric: tabular-nums; }
  .none { margin: 2px 6px 0; font-size: 13px; line-height: 1.5; color: var(--muted); }

  .procs {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 46px;
    padding: 0 14px;
    border-radius: 14px;
    font-size: 14px;
    font-weight: 700;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line);
    transition: background-color 180ms var(--ease-out);
  }
  .procs span { flex: 1; text-align: left; }
  .procs:hover { background: var(--surface-2); }
  .foot { margin: 14px 6px 0; font-size: 12px; line-height: 1.5; color: var(--faint); }

  .banners {
    position: fixed;
    left: 50%;
    bottom: 24px;
    transform: translateX(-50%);
    width: min(560px, calc(100% - 48px));
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
    z-index: 50;
  }
</style>
