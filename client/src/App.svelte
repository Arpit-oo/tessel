<script lang="ts">
  import { untrack } from 'svelte';
  import Banner from './components/Banner.svelte';
  import TopBar from './components/TopBar.svelte';
  import Agents from './screens/Agents.svelte';
  import Deck from './screens/Deck.svelte';
  import Lyrics from './screens/Lyrics.svelte';
  import EditDeck from './screens/EditDeck.svelte';
  import Pair from './screens/Pair.svelte';
  import Settings from './screens/Settings.svelte';
  import Customise from './sheets/Customise.svelte';
  import Processes from './sheets/Processes.svelte';
  import Screensaver from './screens/Screensaver.svelte';
  import Wallpaper from './components/Wallpaper.svelte';
  import { emptyOverlay, type LookOverlay } from './lib/customise';
  import { Editor } from './lib/edit';
  import { isTyping } from './lib/desktop';
  import { clockFaces } from './lib/faces.svelte';
  import { buzz } from './lib/haptics';
  import { clearHost, getHost, isApp, mediaUrl } from './lib/host';
  import { createIdleTimer } from './lib/idle';
  import { hostClock, ingestBinary, live } from './lib/live.svelte';
  import { layoutFor, levelTiles, orientationOf } from './lib/layout';
  import { lyricsFeed } from './lib/lyricsFeed.svelte';
  import type { AgentSession, ClientMsg, NavCmd, Pending, ServerMsg, Snapshot, Theme, ThemeStatus, TileView, Wallpaper as WallpaperT } from './lib/protocol';
  import { loadPerfMode, QualityGovernor, type PerfMode, type Tier } from './lib/quality';
  import { keepEqual } from './lib/stable';
  import { applyTheme, pickAccent, resolveAccent } from './lib/theme';
  import { keepAwake } from './lib/wake';
  import { CLOCK_FACE, NOW_PLAYING_FEED, visibleWidgets, type GaugeMetric } from './lib/widgets';
  import { endingReply, sheetSort, type Ending, type ProcRow, type ProcSort } from './lib/procs';
  import { connectDeck, TOKEN_KEY, type ConnStatus, type DeckSocket } from './lib/ws';
  import { startNotify, stopNotify, takeOpenRequest } from './lib/notify';
  import { ensureRelay, onRelayMoved, relayStartFailed, stopRelay } from './lib/relay';
  import { btStop } from './lib/bluetooth';

  const TOAST_MS = 6000;
  const VIEWPORT_SETTLE_MS = 800;

  /** A `#pair=` link pairs again; in the app a token is useless without the host it belongs to. */
  function savedToken(): string | null {
    if (/[#&]pair=\d{6}/.test(location.hash)) return null;
    if (isApp() && !getHost()) return null;
    return localStorage.getItem(TOKEN_KEY);
  }

  let token = $state<string | null>(savedToken());
  /** App with a pinned PC (M2c): the TLS relay is up, so requests can go out. Until then the deck
   * does not connect at all (nothing may leave over plain HTTP). */
  let relayReady = $state(false);
  void ensureRelay().then((ok) => {
    relayReady = ok;
    if (ok) return;
    // Paired but no relay: leave the boot screen (it has no way out) for Pair, with the reason.
    pairNotice = relayStartFailed();
    void stopNotify();
    snap = null;
    token = null;
  });
  // The relay found the PC at a new address (mDNS): point the background service there too.
  onRelayMoved(() => {
    if (token) void startNotify(token);
  });
  let pairNotice = $state<string | null>(null);
  let settingsOpen = $state(false);
  let customiseOpen = $state(false);
  /** Processes sheet: the gauge tile it was opened from, its order, and the latest rows. */
  let procsTile = $state<string | null>(null);
  let procsSort = $state<ProcSort>('cpu');
  let procRows = $state<ProcRow[] | null>(null);
  /** The host's latest answer to an Omarchy theme import / delete from this device. */
  let themeStatus = $state<ThemeStatus | null>(null);
  /** Rows with End task in flight (see Processes.svelte). */
  let procEnding = $state<Ending>({});
  /** Customise: the unsaved look laid over the snapshot's (instant preview while saving). */
  let lookOverlay = $state<LookOverlay>(emptyOverlay());
  let snap = $state<Snapshot | null>(null);
  let sessions = $state<AgentSession[]>([]);
  let pending = $state<Pending[]>([]);
  let status = $state<ConnStatus>('connecting');
  /** Host clock − local clock, from the latest snapshot. */
  let offset = $state(0);
  let toasts = $state<{ id: number; level: string; text: string }[]>([]);
  let toastSeq = 0;

  let sock: DeckSocket | null = null;
  const send = (m: ClientMsg) => sock?.send(m) ?? false;
  const nav = (cmd: NavCmd) => send({ t: 'nav', cmd });

  function toast(level: string, text: string) {
    const id = ++toastSeq;
    toasts = [...toasts, { id, level, text }].slice(-3);
    setTimeout(() => (toasts = toasts.filter((x) => x.id !== id)), TOAST_MS);
  }

  // ── Edit mode (pencil in the top bar; Done leaves). ──
  let editing = $state(false);
  const editor = new Editor({ send, onError: (msg) => toast('error', msg) });
  const editState = () => ({ canUndo: editor.canUndo, canRedo: editor.canRedo, ready: editor.ready });
  let edit = $state(editState());
  editor.onchange = () => (edit = editState());

  function stopEditing() {
    editing = false;
    editor.clearRedo();
  }
  // The host can take the deck away (agents screen): edit mode ends rather than coming back.
  $effect(() => { if (editing && snap && snap.screen !== 'deck') stopEditing(); });

  function onMessage(m: ServerMsg) {
    switch (m.t) {
      case 'snapshot': {
        const { t: _, ...s } = m;
        offset = s.server_time_ms - Date.now();
        hostClock.offset = offset;
        // A clock card's timer face keeps its data too (the host doesn't resend it after a snapshot).
        live.retain([
          ...levelTiles(s).flatMap((t) => (t.widget?.kind === 'clock' ? [t.id, t.id + CLOCK_FACE] : t.widget ? [t.id] : [])),
          NOW_PLAYING_FEED,
        ]);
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
      case 'agents':
        sessions = m.sessions;
        pending = m.pending;
        break;
      case 'banner':
        toast(m.level, m.text);
        break;
      case 'processes':
        if (procsTile) procRows = m.rows;
        break;
      case 'lyrics':
        lyricsFeed.ingest(m);
        break;
      case 'theme_status': {
        const { t: _, ...s } = m;
        themeStatus = s;
        break;
      }
      case 'kill_result':
        procEnding = endingReply(procEnding, m.pid, m.ok);
        break;
      case 'haptic':
        buzz(m.pattern);
        if (m.pattern === 'finish') wake(); // a timer finished: show it
        break;
      case 'widget':
        live.ingest(
          m.tile,
          m.tile === NOW_PLAYING_FEED ? 'now_playing' : snap ? levelTiles(snap).find((t) => t.id === m.tile)?.widget?.kind : undefined,
          m.data,
        );
        break;
    }
  }

  $effect(() => {
    const tk = token;
    if (!tk || !relayReady) return;
    // untrack: connectDeck reports status synchronously, and the handlers read state (themeStatus,
    // editor) that must not become dependencies — any change to it would close and reopen the socket.
    const s = untrack(() => connectDeck(tk, {
      onMessage,
      onBinary: ingestBinary,
      onStatus: (st) => {
        // A new or lost connection: nothing sent before will be answered, and a restarted host
        // (or another PC) counts revisions from 1 again.
        editor.disconnected();
        if (themeStatus?.state === 'working') themeStatus = { state: 'error', text: 'Lost the connection to the PC while importing. Check Imported, or try again.' };
        status = st;
        if (st === 'open') {
          lyricsFeed.reconnected();
          void showOpenRequest();
        }
      },
      // Drop the token only: in the app the host stays, so pairing again needs just a new code.
      onUnauthorized: () => {
        void stopNotify();
        localStorage.removeItem(TOKEN_KEY);
        snap = null;
        editing = false;
        pairNotice = 'This device is no longer paired. Enter a new code.';
        token = null;
      },
    }));
    sock = s;
    lyricsFeed.attach(send);
    // App: the background service answers permission requests while the deck is not on screen.
    void startNotify(tk);
    return () => {
      s.close();
      if (sock === s) sock = null;
    };
  });

  $effect(() => keepAwake());

  // ── Look: viewport orientation, wallpaper, accent, quality tier → theme on :root. ──

  let viewport = $state({ width: window.innerWidth, height: window.innerHeight });
  $effect(() => {
    const on = () => (viewport = { width: window.innerWidth, height: window.innerHeight });
    window.addEventListener('resize', on);
    return () => window.removeEventListener('resize', on);
  });
  const orientation = $derived(orientationOf(viewport));

  // Tell the host this screen's size (on connect and after a resize settles), so the PC editor
  // can preview this device. Not while typing: the on-screen keyboard shrinks the window.
  $effect(() => {
    if (status !== 'open') return;
    const { width, height } = viewport;
    const t = setTimeout(() => {
      if (isTyping(document.activeElement)) return;
      send({ t: 'viewport', w: Math.round(width), h: Math.round(height), dpr: window.devicePixelRatio || 1 });
    }, VIEWPORT_SETTLE_MS);
    return () => clearTimeout(t);
  });

  /** Before the first snapshot (pairing, connecting): today's look. */
  const NO_WALLPAPER: WallpaperT = {
    kind: 'none', live: 'aurora', album_look: 'drift', color: '#0b0b10', gradient: [], angle: 155, image: null,
    dim: 0, blur: 0, saturation: 1, parallax: false,
  };
  // Every snapshot is a new object tree: keep the wallpaper's identity while its value is the
  // same, so nothing downstream (shader, picture bake, accent sampling) restarts on navigation.
  const sameWallpaper = keepEqual<WallpaperT>();
  const wallpaper = $derived(sameWallpaper(
    snap ? { ...$state.snapshot(snap.wallpaper[orientation]), ...$state.snapshot(lookOverlay.wallpaper[orientation]) } : NO_WALLPAPER,
  ));
  /** The snapshot's resolved theme with Customise's preview over it. */
  const theme = $derived<Theme | null>(snap ? { ...snap.theme, ...lookOverlay.theme } : null);

  let tier = $state<Tier>(1);
  /** Customise → Performance (stored per device, localStorage["tessel.quality"]). */
  const startMode = loadPerfMode();
  let perfMode = $state<PerfMode>(startMode);
  const governor = new QualityGovernor((t) => (tier = t), startMode);
  tier = governor.tier;
  // A new mode starts from its own tier; a different wallpaper (for this orientation) starts
  // again from the top: the old tier measured a different load.
  $effect(() => governor.setMode(perfMode));
  $effect(() => {
    void wallpaper;
    untrack(() => governor.reset());
  });

  // Accent from the wallpaper image: sampled once per picture.
  let imageAccent = $state<string | null>(null);
  const accentImage = $derived(
    theme?.accent_from === 'wallpaper' && wallpaper.kind === 'image' ? wallpaper.image : null,
  );
  $effect(() => {
    const file = accentImage;
    imageAccent = null;
    if (!file) return;
    let current = true;
    pickAccent(mediaUrl(file)).then((c) => current && (imageAccent = c));
    return () => (current = false);
  });
  const accent = $derived(
    theme ? resolveAccent(theme, { wallpaper, albumPalette: live.nowPlaying?.palette, imageAccent }) : '#7c5cff',
  );

  $effect(() => {
    const root = document.documentElement;
    if (theme) applyTheme({ ...theme, accent }, root);
    root.setAttribute('data-tier', String(tier));
    root.setAttribute('data-wall', wallpaper.kind);
  });

  /**
   * Album art drives the look (wallpaper in either orientation, so it's ready on rotation, or
   * the accent): keep now-playing data coming.
   */
  const onLyrics = $derived(snap?.screen === 'lyrics');
  const needsArt = $derived(
    !!snap && (snap.wallpaper.landscape.kind === 'album_art' || snap.wallpaper.portrait.kind === 'album_art'
      || theme?.accent_from === 'album_art' || snap.screen === 'lyrics'),
  );
  // Lyrics follow every now-playing frame (clock, answer timer).
  $effect(() => {
    void live.nowPlaying;
    untrack(() => lyricsFeed.tick());
  });

  // ── Screensaver: after theme.idle_minutes without a touch; never while a permission card waits.
  let asleep = $state(false);
  const idle = createIdleTimer({ minutes: 5, onIdle: () => (asleep = true) });
  function wake() {
    asleep = false;
    idle.touch();
  }
  const cardsWaiting = $derived(pending.some((p) => p.state === 'pending'));
  $effect(() => idle.setMinutes(snap?.theme.idle_minutes ?? 5));
  // Never fall asleep in the middle of editing.
  // Nor on the lyrics screen while music plays: it is something to watch.
  $effect(() => idle.setPaused(!snap || cardsWaiting || editing || (snap.screen === 'lyrics' && !!live.nowPlaying?.playing)));
  // A permission prompt must never sit behind the screensaver.
  $effect(() => { if (cardsWaiting) asleep = false; });
  $effect(() => {
    const touch = () => idle.touch();
    // A key wakes the screensaver too (hardware keyboard, tablet remote): it is never focused.
    const key = () => { if (asleep) wake(); else idle.touch(); };
    window.addEventListener('pointerdown', touch, true);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('pointerdown', touch, true);
      window.removeEventListener('keydown', key, true);
      idle.stop();
    };
  });
  const saverClock = $derived.by(() => {
    const w = snap?.tiles.find((t) => t.widget?.kind === 'clock')?.widget;
    return w?.kind === 'clock' ? { seconds: w.seconds, h24: w.h24 } : { seconds: false, h24: true };
  });

  /** App: a notification's "Allow…" (hold-to-allow tools) opened the app; show the card. Kept
   * (with its time) until the deck shows the agents screen: right after a resume the socket may
   * be stale, so the nav is sent again with every new snapshot for a short while. */
  let openAgentsAt = $state(0);
  const OPEN_AGENTS_MS = 30_000;
  async function showOpenRequest() {
    if (await takeOpenRequest()) openAgentsAt = Date.now();
  }
  $effect(() => {
    if (!openAgentsAt || status !== 'open' || !snap) return;
    if (snap.screen === 'agents' || Date.now() - openAgentsAt > OPEN_AGENTS_MS) openAgentsAt = 0;
    else nav({ open_screen: 'agents' });
  });

  let pageHidden = $state(document.hidden);
  $effect(() => {
    const on = () => {
      pageHidden = document.hidden;
      if (!pageHidden) void showOpenRequest();
    };
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  });
  // Nobody can read lyrics: don't have the PC look songs up.
  $effect(() => lyricsFeed.setHidden(pageHidden || asleep));

  /*
   * Tell the host which widgets are on screen (it only streams data for those). Sent after every
   * snapshot, because the host resolves the ids against the session's level when this arrives.
   * Hidden page or agents screen: no cards. Screensaver: only now playing (its strip shows it).
   * Ids are those of the layout on screen (portrait has its own). An album-art look adds the
   * now-playing feed when no now-playing card brings the art.
   */
  $effect(() => {
    if (status !== 'open' || !snap) return;
    const widgets = visibleWidgets({
      shown: layoutFor(snap, viewport).tiles,
      onDeck: snap.screen === 'deck',
      hidden: pageHidden,
      asleep,
      needsArt,
      timerFaces: clockFaces.timer,
    });
    send({ t: 'visible', widgets });
  });

  function openProcesses(tile: TileView, metric: GaugeMetric) {
    procRows = null;
    procEnding = {};
    procsSort = sheetSort(metric);
    procsTile = tile.id;
  }
  // The deck went away (agents screen, edit mode, lost pairing): the sheet goes with it.
  $effect(() => { if (procsTile && (!snap || snap.screen !== 'deck' || editing)) procsTile = null; });

  function goHome() {
    if (!snap) return;
    nav('home'); // host: start profile, top level, deck (also from Coding/Media or Agents/Lyrics)
  }
  function toCrumb(depth: number) {
    if (!snap) return;
    for (let i = depth; i < snap.path.length; i++) nav('back');
  }
  function toggleAgents() {
    nav({ open_screen: snap?.screen === 'agents' ? 'deck' : 'agents' });
  }

  /** Forget the token here (after Unpair, or Switch PC); the Pair screen takes over. */
  function leave(notice: string | null, forgetHost: boolean) {
    void stopNotify();
    localStorage.removeItem(TOKEN_KEY);
    editing = false;
    if (forgetHost) {
      clearHost();
      void stopRelay();
      void btStop();
    }
    settingsOpen = false;
    snap = null;
    pairNotice = notice;
    token = null;
  }

  function onPaired(tk: string) {
    relayReady = true; // Pair started the relay if this pairing uses TLS
    localStorage.setItem(TOKEN_KEY, tk);
    pairNotice = null;
    token = tk;
  }
</script>

<Wallpaper
  {wallpaper}
  albumArt={live.nowPlaying?.artUrl ?? null}
  albumPalette={live.nowPlaying?.palette ?? null}
  {tier}
  {accent}
  paused={asleep || pageHidden || onLyrics}
  onframe={(dt) => governor.frame(dt)}
/>

<div class="shell">
  {#if !token}
    <Pair onpaired={onPaired} notice={pairNotice} />
  {:else if !snap}
    <div class="boot" role="status">
      <svg class="boot-mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect x="2" y="2" width="12.5" height="12.5" rx="3.5" />
        <rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" />
        <rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" />
        <rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" />
      </svg>
      <p>{status === 'reconnecting' ? 'Waiting for your PC…' : 'Connecting…'}</p>
      {#if status === 'reconnecting'}
        <!-- Without a snapshot there is no Settings, so this is the only way to another PC or link. -->
        <button class="boot-switch" onclick={() => leave(null, true)}>Switch PC</button>
      {/if}
    </div>
  {:else if editing && snap.screen === 'deck'}
    <EditDeck {snap} {viewport} {editor} {edit} {send} oncustomise={() => (customiseOpen = true)} ondone={stopEditing} />
  {:else if snap.screen === 'lyrics'}
    <Lyrics
      look={snap.lyrics}
      {editor}
      ready={edit.ready}
      rev={snap.rev}
      paused={asleep || pageHidden}
      waiting={pending.filter((p) => p.state === 'pending').length}
      onagents={() => nav({ open_screen: 'agents' })}
      onclose={() => nav({ open_screen: 'deck' })}
      onerror={(msg) => toast('error', msg)}
    />
  {:else}
    <TopBar
      profileName={snap.profile_name}
      path={snap.path}
      locked={snap.locked}
      screen={snap.screen}
      badge={snap.agents_badge}
      {status}
      onhome={goHome}
      onlock={() => nav('toggle_lock')}
      onagents={toggleAgents}
      oncustomise={() => (customiseOpen = true)}
      onedit={() => (editing = true)}
      onsettings={() => (settingsOpen = true)}
      oncrumb={toCrumb}
    />
    {#if snap.screen === 'agents'}
      <Agents {sessions} {pending} {offset} {send} onclose={() => nav({ open_screen: 'deck' })} />
    {:else if !asleep}
      <!-- Unmounted while the screensaver covers it: nothing animates behind the opaque layer. -->
      <Deck {snap} {send} {viewport} onprocesses={openProcesses} />
    {/if}
  {/if}

  {#if token && snap}
    <Settings
      open={settingsOpen}
      onclose={() => (settingsOpen = false)}
      onswitch={() => leave(null, true)}
      onunpaired={() => leave('Unpaired. Enter a new code to pair again.', false)}
    />
  {/if}

  {#if token && snap}
    <Customise
      open={customiseOpen}
      onclose={() => (customiseOpen = false)}
      {snap}
      {editor}
      ready={edit.ready}
      {orientation}
      {accent}
      albumArt={live.nowPlaying?.artUrl ?? null}
      {perfMode}
      {tier}
      onperf={(m) => (perfMode = m)}
      onpreview={(o) => (lookOverlay = o)}
      {themeStatus}
      onthemeimport={(url) => { themeStatus = { state: 'working', text: 'Asking the PC…' }; if (!send({ t: 'theme_import', url })) themeStatus = { state: 'error', text: 'Not connected to the PC.' }; }}
      onthemedelete={(name) => { if (!send({ t: 'theme_delete', name })) themeStatus = { state: 'error', text: 'Not connected to the PC.' }; }}
    />
  {/if}

  {#if token && snap}
    <Processes
      open={procsTile !== null}
      bind:sort={procsSort}
      bind:ending={procEnding}
      rows={procRows}
      gauge={procsTile ? (live.tiles.get(procsTile) as Record<string, unknown> | undefined) : undefined}
      live={status === 'open' && !pageHidden && !asleep}
      {send}
      onclose={() => (procsTile = null)}
    />
  {/if}

  {#if asleep && token && snap}
    <Screensaver seconds={saverClock.seconds} h24={saverClock.h24} onwake={wake} />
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
</div>

<style>
  .shell {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding:
      calc(var(--safe-t) + 10px)
      calc(var(--safe-r) + 14px)
      calc(var(--safe-b) + 14px)
      calc(var(--safe-l) + 14px);
  }
  .banners {
    position: absolute;
    left: 50%;
    bottom: calc(var(--safe-b) + 16px);
    transform: translateX(-50%);
    width: min(560px, calc(100% - 28px));
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
    z-index: 10;
  }
  .boot {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 18px;
    color: var(--muted);
    font-size: 14px;
    font-weight: 600;
  }
  .boot p { margin: 0; }
  .boot-switch {
    margin-top: 12px;
    min-height: 48px;
    padding: 0 22px;
    border-radius: 14px;
    border: 1px solid var(--line-2);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    font-size: 15px;
    font-weight: 700;
    transition: transform 160ms var(--ease-out);
  }
  .boot-switch:active { transform: scale(0.97); }
  .boot-mark { width: 44px; height: 44px; }
  .boot-mark rect {
    fill: var(--accent);
    opacity: 0.15;
    animation: boot 1.6s ease-in-out infinite;
  }
  .boot-mark rect:nth-child(2) { animation-delay: 200ms; }
  .boot-mark rect:nth-child(3) { animation-delay: 400ms; }
  .boot-mark rect:nth-child(4) { animation-delay: 600ms; }
  @keyframes boot {
    0%, 100% { opacity: 0.15; }
    30% { opacity: 1; }
  }
</style>
