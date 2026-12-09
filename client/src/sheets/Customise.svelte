<!--
  Customise ("ricing") sheet, from the palette button in the top bar: presets as live mini decks,
  the bundled Omarchy themes, imported Omarchy themes (paste a git URL: the host fetches it and
  answers with `theme_status`; each imported theme's backgrounds can be swapped), accent, card
  look, font, the wallpaper studio and the performance mode.

  Every change previews at once — App lays the saver's overlay over the snapshot's resolved theme
  and wallpaper — and is saved through the editor as one set_theme / set_wallpaper op on release
  (lib/customise.ts LookSaver: 300 ms debounce, coalesced, one request at a time). Hold "Peek" (or
  drag any slider) to see the deck through the sheet. Performance is this screen's own choice,
  stored locally.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import PresetCard from '../components/PresetCard.svelte';
  import Sheet from '../components/Sheet.svelte';
  import Slider from '../components/Slider.svelte';
  import WallpaperPicker from '../components/WallpaperPicker.svelte';
  import LyricsLookPicker from '../components/LyricsLookPicker.svelte';
  import { LyricsLookSaver } from '../lib/lyricsLook';
  import {
    emptyOverlay, LookSaver, PresetUndo, SHADOW_NOTE, shadowOf, themePatch,
    type LookOverlay, type Patch, type ThemeField, type ThemeScope, type WallOrientation, type WallScope,
  } from '../lib/customise';
  import type { Editor } from '../lib/edit';
  import { buzz } from '../lib/haptics';
  import { mediaUrl } from '../lib/host';
  import { ui } from '../lib/icons';
  import { matchPreset, OMARCHY_PRESETS, presetByName, PRESETS, setImported } from '../lib/presets';
  import type { AccentFrom, Orientation, Snapshot, Theme, ThemeStatus, TileStyleKind } from '../lib/protocol';
  import { savePerfMode, type PerfMode, type Tier } from '../lib/quality';
  import { fontStack, FONTS } from '../lib/theme';

  let {
    open, onclose, snap, editor, ready, orientation, accent, albumArt, perfMode, tier, onperf, onpreview,
    themeStatus = null, onthemeimport = () => {}, onthemedelete = () => {},
  }: {
    open: boolean;
    onclose: () => void;
    snap: Snapshot;
    editor: Editor;
    /** The editor would take a request now (App's reactive mirror of `editor.ready`). */
    ready: boolean;
    /** The screen's orientation now. */
    orientation: Orientation;
    /** The accent being painted (after "from wallpaper / album art"). */
    accent: string;
    albumArt: string | null;
    perfMode: PerfMode;
    tier: Tier;
    onperf: (m: PerfMode) => void;
    /** Unsaved look to lay over the snapshot (empty when everything is saved). */
    onpreview: (o: LookOverlay) => void;
    /** The host's latest answer to this device's Omarchy import / delete. */
    themeStatus?: ThemeStatus | null;
    /** Ask the host to import the Omarchy theme at this git URL. */
    onthemeimport?: (url: string) => void;
    /** Ask the host to delete an imported theme. */
    onthemedelete?: (name: string) => void;
  } = $props();

  const ACCENTS = ['#7c5cff', '#4f8dff', '#22d3ee', '#38d996', '#6fcf8a', '#ffb547', '#ff6b3d', '#ff4d8d', '#ff3dcd', '#e8e8e8'];
  const HEX = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i;
  const STYLES: { id: TileStyleKind; label: string }[] = [
    { id: 'glass', label: 'Glass' },
    { id: 'solid', label: 'Solid' },
    { id: 'outline', label: 'Outline' },
    { id: 'minimal', label: 'Minimal' },
    { id: 'ink', label: 'Ink' },
    { id: 'candy', label: 'Candy' },
    { id: 'glow', label: 'Glow' },
  ];
  const SOURCES: { id: AccentFrom; label: string }[] = [
    { id: 'manual', label: 'Pick' },
    { id: 'wallpaper', label: 'From wallpaper' },
    { id: 'album_art', label: 'From album art' },
  ];
  const PERF: { id: PerfMode; label: string; blurb: string }[] = [
    { id: 'auto', label: 'Auto', blurb: 'Full looks; steps down by itself if frames drop' },
    { id: 'best', label: 'Best looks', blurb: 'Always full quality, even if it stutters' },
    { id: 'smooth', label: 'Smooth', blurb: 'Lighter live wallpaper and blur, steady motion' },
  ];
  const TIER_LABEL: Record<Tier, string> = { 1: 'Full quality', 2: 'Lighter effects', 3: 'Still wallpaper' };

  let themeScope = $state<ThemeScope>('global');
  let wallScope = $state<WallScope>('global');
  let wallOrient = $state<WallOrientation>('both');
  let error = $state<string | null>(null);
  let overlay = $state<LookOverlay>(emptyOverlay());
  let pending = $state(0);
  let dragging = $state(false);
  let peeking = $state(false);
  /** The preset whose "Undo" offer stands: shown only after its op succeeded (lib/customise.ts PresetUndo). */
  let presetToast = $state<string | null>(null);
  let undoing = $state(false);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  const presetUndo = new PresetUndo({ rev: () => editor.rev, undo: () => editor.undo({ quiet: true }) });
  presetUndo.onchange = () => {
    presetToast = presetUndo.shown;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = presetToast ? setTimeout(() => presetUndo.drop(), 10_000) : null;
  };
  // Any later edit (this device's or another's) ends the offer.
  $effect(() => {
    const rev = snap.rev;
    untrack(() => presetUndo.seen(rev));
  });
  /** Keys changed in this session ("theme:radius", "wall:dim"): notes show only for those. */
  let touched = $state<string[]>([]);

  const saver = new LookSaver({
    send: (op) => editor.sendEdit(op, { quiet: true }),
    ready: () => editor.ready,
    hasSnapshot: (rev) => editor.hasSnapshot(rev),
    onError: (msg) => (error = msg),
    // A key a more specific layer sets is saved but not previewed: it would snap back.
    hidden: (at, key, side) => shadowOf(snap.overrides, at, key, side) != null,
  });
  saver.onchange = () => {
    overlay = saver.overlay();
    pending = saver.pending;
    onpreview(overlay);
  };
  // Lyrics look (this device only): saved on its own, one key per pick.
  let lyricsBump = $state(0);
  const lyricsSaver = new LyricsLookSaver({
    send: (op) => editor.sendEdit(op, { quiet: true }),
    ready: () => editor.ready && saver.pending === 0,
    hasSnapshot: (rev) => editor.hasSnapshot(rev),
    onError: (msg) => (error = msg),
  });
  lyricsSaver.onchange = () => lyricsBump++;
  const lyricsLook = $derived.by(() => {
    void lyricsBump;
    return lyricsSaver.apply(snap.lyrics);
  });

  // A new snapshot or a free editor: confirm what's saved, send what's next.
  $effect(() => {
    void snap.rev;
    void ready;
    untrack(() => {
      saver.kick();
      lyricsSaver.kick();
    });
  });
  $effect(() => () => {
    saver.dispose();
    if (toastTimer) clearTimeout(toastTimer);
    onpreview(emptyOverlay());
  });

  function close() {
    presetUndo.drop();
    saver.flush();
    peeking = dragging = false;
    onclose();
  }

  const hasName = $derived(snap.device_name !== '');
  const theme = $derived<Theme>({ ...snap.theme, ...overlay.theme });
  const shownOrient = $derived<Orientation>(wallOrient === 'both' ? orientation : wallOrient);
  const wall = $derived({ ...snap.wallpaper[shownOrient], ...overlay.wallpaper[shownOrient] });
  // Imported Omarchy themes as presets (also what the saver previews and matchPreset knows).
  const importedPresets = $derived(setImported(snap.themes));
  const activePreset = $derived((void importedPresets, matchPreset(theme)));
  /** The imported theme the look still is: its backgrounds can be swapped below it. */
  const activeImported = $derived((snap.themes ?? []).find((t) => t.name === activePreset) ?? null);

  // ── Omarchy import ──

  let importUrl = $state('');
  let confirmDelete = $state<string | null>(null);
  let confirmTimer: ReturnType<typeof setTimeout> | null = null;
  const importing = $derived(themeStatus?.state === 'working');
  /** A finished import empties the field. */
  $effect(() => {
    if (themeStatus?.state === 'done') untrack(() => (importUrl = ''));
  });
  $effect(() => () => {
    if (confirmTimer) clearTimeout(confirmTimer);
  });
  function startImport() {
    const url = importUrl.trim();
    if (!url || importing) return;
    buzz('press');
    error = null;
    onthemeimport(url);
  }
  /** Delete needs a second tap within 4 s. */
  function askDelete(name: string) {
    buzz('press');
    if (confirmTimer) clearTimeout(confirmTimer);
    if (confirmDelete === name) {
      confirmDelete = null;
      onthemedelete(name);
      return;
    }
    confirmDelete = name;
    confirmTimer = setTimeout(() => (confirmDelete = null), 4000);
  }
  /** Show one of the active imported theme's backgrounds (or its palette gradient) at the look's scope. */
  function pickBackground(file: string | null) {
    if (!activeImported) return;
    buzz('press');
    error = null;
    dropToast();
    const w = activeImported.wallpaper;
    const patch: Patch = file
      ? { kind: 'image', image: file }
      : { kind: 'gradient', gradient: w.gradient, color: w.color, angle: w.angle };
    touch(Object.keys(patch).map((k) => `wall:${k}`));
    saver.push({ kind: 'wallpaper', target: { scope: themeScope, orientation: 'both', profile: snap.profile }, patch });
  }

  // ── Changes ──

  const themeChange = (patch: Patch, preset?: string) => ({ kind: 'theme' as const, scope: themeScope, patch, ...(preset ? { preset } : {}) });
  const wallChange = (patch: Patch) => ({ kind: 'wallpaper' as const, target: { scope: wallScope, orientation: wallOrient, profile: snap.profile }, patch });

  function touch(keys: string[]) {
    const add = keys.filter((k) => !touched.includes(k));
    if (add.length) touched = [...touched, ...add];
  }
  const dropToast = () => presetUndo.drop();

  function tPreview<K extends ThemeField>(field: K, v: Theme[K]) {
    touch([`theme:${field}`]);
    saver.preview(themeChange(themePatch(field, v)));
  }
  function tSave<K extends ThemeField>(field: K, v: Theme[K]) {
    error = null;
    dropToast();
    touch([`theme:${field}`]);
    saver.push(themeChange(themePatch(field, v)));
  }
  function pickPreset(name: string) {
    buzz('press');
    error = null;
    touch(['theme:preset']);
    // No confirm: the tap replaces the look (and that scope's wallpaper); once it has landed,
    // the toast offers Undo for as long as it is still the latest edit.
    void presetUndo.applied(presetByName(name)?.label ?? name, saver.push(themeChange({}, name)));
  }
  async function undoPreset() {
    if (undoing) return;
    undoing = true;
    const r = await presetUndo.undo();
    undoing = false;
    if (r === null) error = 'Something changed since — that preset can no longer be undone here.';
    else if (!r.ok) error = r.msg ?? 'Couldn’t undo.';
  }

  /** "This device overrides this" for a control the user changed where it won't show. */
  function themeNote(...keys: string[]): string | null {
    for (const k of keys) {
      if (!touched.includes(`theme:${k}`)) continue;
      const sh = shadowOf(snap.overrides, { kind: 'theme', scope: themeScope }, k, orientation);
      if (sh) return SHADOW_NOTE[sh];
    }
    return null;
  }
  function wallNote(key: string): string | null {
    if (!touched.includes(`wall:${key}`)) return null;
    const sh = shadowOf(snap.overrides, { kind: 'wallpaper', scope: wallScope }, key, shownOrient);
    return sh ? SHADOW_NOTE[sh] : null;
  }
  /** A preset at All devices while this device has theme keys of its own. */
  const presetNote = $derived(
    touched.includes('theme:preset') && themeScope === 'global' && snap.overrides.theme.length > 0
      ? 'This device overrides some of this look — switch to This device to change it here'
      : null,
  );
  // A photo re-bakes for every blur / saturation value: preview those at most every 150 ms.
  const BAKE_MS = 150;
  let lastBake = 0;
  let bakeTimer: ReturnType<typeof setTimeout> | null = null;
  function wPreview(p: Patch) {
    if (bakeTimer) clearTimeout(bakeTimer);
    bakeTimer = null;
    const bakes = (wall.kind === 'image' || wall.kind === 'album_art') && ('blur' in p || 'saturation' in p);
    const wait = bakes ? lastBake + BAKE_MS - Date.now() : 0;
    if (wait > 0) {
      bakeTimer = setTimeout(() => wPreview(p), wait);
      return;
    }
    if (bakes) lastBake = Date.now();
    touch(Object.keys(p).map((k) => `wall:${k}`));
    saver.preview(wallChange(p));
  }
  function wSave(p: Patch) {
    if (bakeTimer) clearTimeout(bakeTimer);
    bakeTimer = null;
    error = null;
    dropToast();
    touch(Object.keys(p).map((k) => `wall:${k}`));
    saver.push(wallChange(p));
  }
  function cancelDrag() {
    if (bakeTimer) clearTimeout(bakeTimer);
    bakeTimer = null;
    saver.endPreview();
  }
  const onDrag = (d: boolean) => (dragging = d);

  // Custom accent hex.
  let typed = $state('');
  $effect(() => { typed = theme.accent; });
  function commitHex() {
    const m = HEX.exec(typed.trim());
    if (!m) { typed = theme.accent; return; }
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1];
    tSave('accent', `#${h.toLowerCase()}`);
  }
  const fullHex = (c: string) => (/^#[0-9a-f]{6}$/i.test(c) ? c : '#7c5cff');

  function setPerf(m: PerfMode) {
    buzz('press');
    savePerfMode(m);
    onperf(m);
  }

  const pct = (v: number) => `${Math.round(v * 100)}%`;
  const px = (v: number) => `${v} px`;
</script>

<Sheet {open} title="Customise" size="wide" see={peeking ? 'peek' : dragging ? 'drag' : null} onclose={close}>
  <div class="cz">
    <div class="topline">
      <div class="scope">
        <span class="k">Look applies to</span>
        <div class="seg small" role="radiogroup" aria-label="Look applies to">
          <button role="radio" aria-checked={themeScope === 'global'} class:on={themeScope === 'global'} onclick={() => (themeScope = 'global')}>
            <Icon node={ui.Globe} size={16} />All devices
          </button>
          <button role="radio" aria-checked={themeScope === 'device'} class:on={themeScope === 'device'} disabled={!hasName} onclick={() => (themeScope = 'device')}>
            <Icon node={ui.Tablet} size={16} />This device
          </button>
        </div>
      </div>
      <span class="grow"></span>
      {#if pending > 0}<span class="saving" role="status"><span class="pulse"></span>Saving</span>{/if}
      <button
        class="peek"
        aria-label="Hold to peek at the deck"
        onpointerdown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); peeking = true; }}
        onpointerup={() => (peeking = false)}
        onpointercancel={() => (peeking = false)}
        onkeydown={(e) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); peeking = true; } }}
        onkeyup={() => (peeking = false)}
        oncontextmenu={(e) => e.preventDefault()}
      >
        <Icon node={ui.Monitor} size={18} />Hold to peek
      </button>
    </div>

    {#if error}<p class="err" role="alert">{error}</p>{/if}

    <section class="sec">
      <h3>Presets</h3>
      <div class="presets">
        {#each PRESETS as p (p.name)}
          <PresetCard preset={p} active={activePreset === p.name} onpick={() => pickPreset(p.name)} />
        {/each}
      </div>
      <p class="note">A preset replaces the look and wallpaper for {themeScope === 'device' ? 'this device' : 'all devices'}; tweak anything after.</p>
      {#if presetNote}<p class="shadow" role="status">{presetNote}</p>{/if}
    </section>

    <section class="sec">
      <h3>Omarchy</h3>
      <p class="note">The themes that ship with <a href="https://omarchy.org" target="_blank" rel="noreferrer">Omarchy</a>: its palettes on a gradient of their own colours.</p>
      <div class="presets">
        {#each OMARCHY_PRESETS as p (p.name)}
          <PresetCard preset={p} active={activePreset === p.name} onpick={() => pickPreset(p.name)} />
        {/each}
      </div>
    </section>

    <section class="sec">
      <h3>Imported</h3>
      <form class="import" novalidate onsubmit={(e) => { e.preventDefault(); startImport(); }}>
        <label class="url">
          <Icon node={ui.Link} size={18} />
          <input
            type="text"
            inputmode="url"
            bind:value={importUrl}
            placeholder="https://github.com/owner/omarchy-name-theme or owner/repo"
            aria-label="Omarchy theme git URL"
            spellcheck="false"
            autocomplete="off"
            autocapitalize="off"
            disabled={importing}
          />
        </label>
        <button class="go" type="submit" disabled={importing || importUrl.trim() === ''}>
          {#if importing}<span class="spin" aria-hidden="true"></span>Importing{:else}<Icon node={ui.Plus} size={18} />Import Omarchy theme{/if}
        </button>
      </form>
      {#if themeStatus}
        <p class="istatus {themeStatus.state}" role={themeStatus.state === 'error' ? 'alert' : 'status'}>{themeStatus.text}</p>
      {/if}
      {#if importedPresets.length > 0}
        <div class="presets">
          {#each importedPresets as p (p.name)}
            <div class="imp">
              <PresetCard preset={p} active={activePreset === p.name} onpick={() => pickPreset(p.name)} />
              <button class="del" class:sure={confirmDelete === p.name} onclick={() => askDelete(p.name)} aria-label="Delete {p.label}">
                <Icon node={ui.Trash} size={16} />{confirmDelete === p.name ? 'Tap again to delete' : 'Delete'}
              </button>
            </div>
          {/each}
        </div>
      {:else}
        <p class="note">Paste the git URL of any Omarchy community theme (GitHub or GitLab). The PC downloads its colours and up to four of its backgrounds; nothing from the theme runs.</p>
      {/if}
      {#if activeImported && activeImported.backgrounds.length > 0}
        <div class="bgs" role="radiogroup" aria-label="Background of {activeImported.label}">
          <span class="k">{activeImported.label} backgrounds</span>
          <div class="bgrow">
            {#each activeImported.backgrounds as b, i (b)}
              <button class="bg" role="radio" aria-checked={wall.kind === 'image' && wall.image === b} class:on={wall.kind === 'image' && wall.image === b}
                aria-label="Background {i + 1}" onclick={() => pickBackground(b)}>
                <img src={mediaUrl(b)} alt="" loading="lazy" decoding="async" />
              </button>
            {/each}
            <button class="bg grad" role="radio" aria-checked={wall.kind === 'gradient'} class:on={wall.kind === 'gradient'}
              aria-label="Palette gradient" style:background="linear-gradient({activeImported.wallpaper.angle}deg, {activeImported.wallpaper.gradient.join(', ')})"
              onclick={() => pickBackground(null)}>
              <span>Palette</span>
            </button>
          </div>
        </div>
      {/if}
    </section>

    <div class="cols">
      <div class="col">
        <section class="sec">
          <h3>Accent</h3>
          <div class="seg" role="radiogroup" aria-label="Accent source">
            {#each SOURCES as s (s.id)}
              <button role="radio" aria-checked={theme.accent_from === s.id} class:on={theme.accent_from === s.id} onclick={() => tSave('accent_from', s.id)}>
                {#if s.id === 'wallpaper'}<Icon node={ui.ImageIcon} size={16} />{:else if s.id === 'album_art'}<Icon node={ui.Music} size={16} />{:else}<Icon node={ui.Palette} size={16} />{/if}
                {s.label}
              </button>
            {/each}
          </div>
          <div class="swatches">
            {#each ACCENTS as c (c)}
              <button class="sw" style:--c={c} class:on={theme.accent_from === 'manual' && theme.accent.toLowerCase() === c}
                aria-label="Accent {c}" onclick={() => tSave('accent', c)}></button>
            {/each}
            <label class="sw pick" title="Any colour">
              <input type="color" value={fullHex(theme.accent)} aria-label="Any accent colour"
                oninput={(e) => tPreview('accent', e.currentTarget.value)} onchange={(e) => tSave('accent', e.currentTarget.value)} />
              <Icon node={ui.Palette} size={18} />
            </label>
            <label class="hex">
              <span class="dot" style:background={accent}></span>
              <input class="mono" bind:value={typed} maxlength="7" spellcheck="false" autocomplete="off" aria-label="Accent hex"
                onblur={commitHex} onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commitHex(); } }} />
            </label>
          </div>
          {#if themeNote('accent', 'accent_from')}<p class="shadow" role="status">{themeNote('accent', 'accent_from')}</p>{/if}
          {#if theme.accent_from !== 'manual'}
            <p class="note">Following the {theme.accent_from === 'album_art' ? 'album art' : 'wallpaper'}; the picked colour stands in when there is none.</p>
          {/if}
        </section>

        <section class="sec">
          <h3>Cards</h3>
          <div class="styles" role="radiogroup" aria-label="Card style">
            {#each STYLES as s (s.id)}
              <button class="style {s.id}" role="radio" aria-checked={theme.tile_style === s.id} class:on={theme.tile_style === s.id} onclick={() => tSave('tile_style', s.id)}>
                <span class="mini"><i></i><i></i></span>
                <span>{s.label}</span>
              </button>
            {/each}
          </div>
          {#if themeNote('tile_style')}<p class="shadow" role="status">{themeNote('tile_style')}</p>{/if}
          <div class="sliders">
            <Slider label="Opacity" value={theme.tile_opacity} min={0} max={1} step={0.01} reset={0.55} format={pct}
              note={themeNote('tile_opacity')} oninput={(v) => tPreview('tile_opacity', v)} onchange={(v) => tSave('tile_opacity', v)} oncancel={cancelDrag} ondrag={onDrag} />
            <Slider label="Glass blur" value={theme.blur} min={0} max={48} reset={24} format={px}
              note={themeNote('blur')} oninput={(v) => tPreview('blur', v)} onchange={(v) => tSave('blur', v)} oncancel={cancelDrag} ondrag={onDrag} />
            <Slider label="Corner radius" value={theme.radius} min={0} max={36} reset={18} format={px}
              note={themeNote('radius')} oninput={(v) => tPreview('radius', v)} onchange={(v) => tSave('radius', v)} oncancel={cancelDrag} ondrag={onDrag} />
            <Slider label="Gap" value={theme.gap} min={0} max={28} reset={10} format={px}
              note={themeNote('gap')} oninput={(v) => tPreview('gap', v)} onchange={(v) => tSave('gap', v)} oncancel={cancelDrag} ondrag={onDrag} />
            <Slider label="Icon size" value={theme.icon_scale} min={0.6} max={1.6} step={0.05} reset={1} format={(v) => `${v.toFixed(2)}×`}
              note={themeNote('icon_scale')} oninput={(v) => tPreview('icon_scale', v)} onchange={(v) => tSave('icon_scale', v)} oncancel={cancelDrag} ondrag={onDrag} />
          </div>
          <div class="toggle">
            <div><span class="tk">Labels</span><span class="ts">Names under the icons</span></div>
            <button class="switch" role="switch" aria-checked={theme.labels} aria-label="Labels" onclick={() => tSave('labels', !theme.labels)}><span class="knob"></span></button>
          </div>
          {#if themeNote('labels')}<p class="shadow" role="status">{themeNote('labels')}</p>{/if}
        </section>

        <section class="sec">
          <h3>Font</h3>
          <div class="fonts" role="radiogroup" aria-label="Font">
            {#each FONTS as f (f)}
              <button class="font" role="radio" aria-checked={theme.font === f} class:on={theme.font === f} style:font-family={fontStack(f)} onclick={() => tSave('font', f)}>
                <span class="aa">Aa</span>
                <span class="fn">{f}</span>
                <span class="fs">12:45 · Mute mic</span>
              </button>
            {/each}
          </div>
          {#if themeNote('font')}<p class="shadow" role="status">{themeNote('font')}</p>{/if}
        </section>
      </div>

      <div class="col">
        <section class="sec">
          <h3>Wallpaper</h3>
          <div class="wscope">
            <div class="seg small" role="radiogroup" aria-label="Wallpaper applies to">
              <button role="radio" aria-checked={wallScope === 'global'} class:on={wallScope === 'global'} onclick={() => (wallScope = 'global')}>All devices</button>
              <button role="radio" aria-checked={wallScope === 'device'} class:on={wallScope === 'device'} disabled={!hasName} onclick={() => (wallScope = 'device')}>This device</button>
              <button role="radio" aria-checked={wallScope === 'page'} class:on={wallScope === 'page'} onclick={() => (wallScope = 'page')}>This page</button>
            </div>
            <div class="seg small" role="radiogroup" aria-label="Orientation">
              <button role="radio" aria-checked={wallOrient === 'both'} class:on={wallOrient === 'both'} onclick={() => (wallOrient = 'both')}>Both</button>
              <button role="radio" aria-checked={wallOrient === 'landscape'} class:on={wallOrient === 'landscape'} onclick={() => (wallOrient = 'landscape')}>
                <Icon node={ui.RectangleHorizontal} size={16} />Landscape
              </button>
              <button role="radio" aria-checked={wallOrient === 'portrait'} class:on={wallOrient === 'portrait'} onclick={() => (wallOrient = 'portrait')}>
                <Icon node={ui.RectangleVertical} size={16} />Portrait
              </button>
            </div>
          </div>
          {#if wallScope === 'page'}<p class="note">Only behind “{snap.profile_name || snap.profile}”.</p>{/if}
          {#if shownOrient !== orientation}<p class="note">Editing the {shownOrient} wallpaper — turn the tablet to see it.</p>{/if}
          <WallpaperPicker {wall} {accent} {albumArt} note={wallNote} oninput={wPreview} onchange={wSave} oncancel={cancelDrag} ondrag={onDrag} />
        </section>

        <section class="sec">
          <h3>Lyrics</h3>
          {#if hasName}
            <LyricsLookPicker look={lyricsLook} compact onpick={(p) => { buzz('press'); error = null; lyricsSaver.pick(p); }} />
            <p class="note">Saved for {snap.device_name}: its lyrics screen and lyrics cards draw in this look.</p>
          {:else}
            <p class="note">Each device keeps its own lyrics look: pick a device to change its look.</p>
          {/if}
        </section>

        <section class="sec">
          <h3>Performance</h3>
          <div class="perf" role="radiogroup" aria-label="Performance">
            {#each PERF as m (m.id)}
              <button role="radio" aria-checked={perfMode === m.id} class:on={perfMode === m.id} onclick={() => setPerf(m.id)}>
                <span class="pn">{m.label}</span>
                <span class="pb">{m.blurb}</span>
              </button>
            {/each}
          </div>
          <p class="note"><span class="tier t{tier}"></span>Now: {TIER_LABEL[tier]} · this device only</p>
        </section>
      </div>
    </div>

    {#if presetToast}
      <div class="toast" role="status">
        <Icon node={ui.Check} size={18} stroke={2.6} />
        <span>{presetToast} applied</span>
        <button class="undo" onclick={undoPreset} disabled={undoing}><Icon node={ui.Undo2} size={16} />{undoing ? 'Undoing…' : 'Undo'}</button>
        <button class="tx" aria-label="Dismiss" onclick={dropToast}><Icon node={ui.X} size={16} /></button>
      </div>
    {/if}
  </div>
</Sheet>

<style>
  .cz { display: flex; flex-direction: column; gap: 28px; }
  .topline { display: flex; flex-wrap: wrap; align-items: center; gap: 14px; }
  .scope { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .k { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .grow { flex: 1; }
  .saving { display: inline-flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 700; color: var(--muted); }
  .pulse { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); animation: blink 1s ease-in-out infinite; }
  @keyframes blink { 50% { opacity: 0.25; } }
  .peek {
    min-height: 48px;
    padding: 0 18px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border-radius: 14px;
    font-size: 14px;
    font-weight: 700;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line-2);
    touch-action: none;
    -webkit-touch-callout: none;
  }
  .peek:active { background: var(--accent); color: var(--on-accent); border-color: transparent; }
  .err { margin: 0; color: var(--danger); font-weight: 600; font-size: 15px; }
  .shadow { margin: 0; font-size: 13px; line-height: 1.4; font-weight: 600; color: var(--warn); }
  .toast {
    position: sticky;
    bottom: 0;
    align-self: center;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 8px 8px 16px;
    border-radius: 16px;
    font-size: 15px;
    font-weight: 700;
    color: var(--text);
    background: var(--card);
    border: 1px solid var(--line-2);
    box-shadow: 0 18px 40px -16px var(--shadow-deep);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
    animation: toast-in 260ms var(--ease-out) backwards;
    z-index: 3;
  }
  .toast > :global(svg) { color: var(--ok); }
  .undo { min-height: 40px; padding: 0 14px; display: inline-flex; align-items: center; gap: 6px; border-radius: 12px; font-weight: 800; color: var(--on-accent); background: var(--accent); }
  .undo:disabled { opacity: 0.6; }
  .tx { width: 40px; height: 40px; display: grid; place-items: center; border-radius: 12px; color: var(--muted); }
  @keyframes toast-in { from { opacity: 0; transform: translateY(10px); } }

  .sec { display: flex; flex-direction: column; gap: 16px; min-width: 0; }
  h3 { margin: 0; font-size: 19px; font-weight: 800; letter-spacing: -0.02em; }
  .note { margin: 0; display: flex; align-items: center; gap: 8px; font-size: 13.5px; color: var(--muted); }
  .presets { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 14px; }
  .note a { color: var(--accent-ink, var(--accent)); font-weight: 700; }

  /* Omarchy import */
  .import { display: flex; flex-wrap: wrap; gap: 10px; }
  .url {
    flex: 1 1 340px;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 52px;
    padding: 0 16px;
    border-radius: 16px;
    color: var(--muted);
    background: var(--well);
    border: 1px solid var(--line);
  }
  .url:focus-within { border-color: var(--accent); color: var(--text); }
  .url input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    background: transparent;
    border: 0;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .url input::placeholder { color: var(--faint); }
  .go {
    min-height: 52px;
    padding: 0 20px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border-radius: 16px;
    font-size: 15px;
    font-weight: 800;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 10px 24px -14px var(--accent-glow);
    transition: transform 160ms var(--ease-out), opacity 180ms var(--ease-out);
  }
  .go:active { transform: scale(0.97); }
  .go:disabled { opacity: 0.5; }
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2.5px solid currentColor; border-right-color: transparent; animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .istatus { margin: 0; font-size: 14px; line-height: 1.45; font-weight: 600; color: var(--muted); }
  .istatus.error { color: var(--danger); }
  .istatus.done, .istatus.deleted { color: var(--ok); }
  .imp { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .imp > :global(.preset) { width: 100%; }
  .del {
    min-height: 40px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border-radius: 12px;
    font-size: 13.5px;
    font-weight: 700;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .del.sure { color: #fff; background: var(--danger); border-color: transparent; }
  .bgs { display: flex; flex-direction: column; gap: 10px; }
  .bgrow { display: flex; flex-wrap: wrap; gap: 10px; }
  .bg {
    position: relative;
    width: 132px;
    aspect-ratio: 16 / 10;
    padding: 0;
    overflow: hidden;
    border-radius: 14px;
    border: 1px solid var(--line-2);
    transition: transform 160ms var(--ease-out), box-shadow 200ms var(--ease-out);
  }
  .bg:active { transform: scale(0.96); }
  .bg.on { box-shadow: 0 0 0 2px var(--bg-2), 0 0 0 4px var(--accent); }
  .bg img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .bg.grad span { position: absolute; left: 8px; bottom: 6px; font-size: 12px; font-weight: 800; color: #fff; text-shadow: 0 1px 3px rgb(0 0 0 / 0.6); }

  .cols { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 40px; align-items: start; }
  .col { display: flex; flex-direction: column; gap: 36px; min-width: 0; }

  .seg { display: flex; flex-wrap: wrap; gap: 6px; padding: 5px; border-radius: 16px; background: var(--well); border: 1px solid var(--line); align-self: flex-start; }
  .seg button {
    min-height: 44px;
    padding: 0 16px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border-radius: 12px;
    font-size: 14.5px;
    font-weight: 700;
    color: var(--muted);
    transition: background-color 180ms var(--ease-out), color 180ms var(--ease-out);
  }
  .seg button.on { color: var(--on-accent); background: var(--accent); box-shadow: 0 8px 20px -12px var(--accent-glow); }
  .seg button:disabled { opacity: 0.4; }
  .wscope { display: flex; flex-wrap: wrap; gap: 10px; }

  .swatches { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .sw { position: relative; width: 44px; height: 44px; border-radius: 50%; display: grid; place-items: center; background: var(--c); border: 1px solid var(--line-2); color: #fff; overflow: hidden; transition: transform 160ms var(--ease-out), box-shadow 200ms var(--ease-out); }
  .sw:active { transform: scale(0.9); }
  .sw.on { box-shadow: 0 0 0 3px var(--bg-2), 0 0 0 5px var(--c), 0 0 22px var(--c); }
  .pick { background: conic-gradient(from 90deg, #ff5b6e, #ffb547, #38d996, #66a6ff, #b44cff, #ff5b6e); cursor: pointer; }
  .pick input { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; border: 0; padding: 0; }
  .hex { display: inline-flex; align-items: center; gap: 8px; height: 44px; padding: 0 12px 0 8px; border-radius: 14px; background: var(--well); border: 1px solid var(--line); }
  .hex:focus-within { border-color: var(--accent); }
  .hex .dot { width: 26px; height: 26px; border-radius: 8px; border: 1px solid var(--line-2); }
  .hex input { width: 80px; font-size: 14px; font-weight: 600; color: var(--text); background: transparent; border: 0; outline: none; text-transform: lowercase; user-select: text; -webkit-user-select: text; }

  .styles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; }
  .style { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 10px 6px 12px; border-radius: 16px; font-size: 13.5px; font-weight: 700; background: var(--surface); border: 1px solid var(--line); transition: border-color 180ms var(--ease-out), transform 160ms var(--ease-out); }
  .style:active { transform: scale(0.96); }
  .style.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .mini { display: flex; gap: 5px; padding: 8px; border-radius: 10px; background: linear-gradient(150deg, color-mix(in oklab, var(--accent) 40%, #101018), #0b0b10); }
  .mini i { width: 24px; height: 24px; border-radius: 7px; }
  .glass .mini i { background: rgb(255 255 255 / 0.16); border: 1px solid rgb(255 255 255 / 0.3); box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .solid .mini i { background: #23232d; border: 1px solid rgb(255 255 255 / 0.06); }
  .outline .mini i { border: 1.5px solid rgb(255 255 255 / 0.55); }
  .minimal .mini i { background: transparent; position: relative; }
  .minimal .mini i::after { content: ''; position: absolute; inset: 7px; border-radius: 3px; background: rgb(255 255 255 / 0.7); }
  .ink .mini { background: #f4efe4; }
  .ink .mini i { border-radius: 9px; background: #fbf8f1; border: 2px solid #111; box-shadow: 2px 2px 0 #111; }
  .candy .mini { background: #f6d0e0; }
  .candy .mini i { border-radius: 9px; background: #ef6f8e; }
  .candy .mini i + i { background: #1b6f64; }
  .glow .mini { background: linear-gradient(150deg, color-mix(in oklab, var(--accent) 25%, #1a0a0e), #12070a); }
  .glow .mini i { background: color-mix(in oklab, var(--accent) 24%, #140c0e); border: 1px solid color-mix(in oklab, var(--accent) 35%, transparent); box-shadow: 0 0 12px -3px var(--accent); }
  .sliders { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 16px 28px; }

  .toggle { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .toggle > div { display: flex; flex-direction: column; gap: 3px; }
  .tk { font-size: 15px; font-weight: 700; }
  .ts { font-size: 13px; color: var(--muted); }
  .switch { flex: none; width: 64px; height: 36px; padding: 4px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--line-2); transition: background-color 200ms var(--ease-out); }
  .knob { display: block; width: 26px; height: 26px; border-radius: 50%; background: var(--muted); transition: transform 240ms var(--ease-out), background-color 200ms var(--ease-out); }
  .switch[aria-checked='true'] { background: var(--accent); border-color: transparent; }
  .switch[aria-checked='true'] .knob { transform: translateX(28px); background: var(--on-accent); }

  .fonts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .font { display: grid; grid-template-columns: auto 1fr; grid-template-rows: auto auto; column-gap: 14px; align-items: center; padding: 14px 16px; text-align: left; border-radius: 18px; background: var(--surface); border: 1px solid var(--line); transition: border-color 180ms var(--ease-out), transform 160ms var(--ease-out); }
  .font:active { transform: scale(0.97); }
  .font.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .aa { grid-row: span 2; font-size: 34px; font-weight: 800; letter-spacing: -0.04em; color: var(--accent-ink); line-height: 1; }
  .fn { font-size: 15px; font-weight: 700; }
  .fs { font-size: 12.5px; color: var(--muted); }

  .perf { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .perf button { display: flex; flex-direction: column; gap: 4px; padding: 14px 16px; text-align: left; border-radius: 18px; background: var(--surface); border: 1px solid var(--line); transition: border-color 180ms var(--ease-out); }
  .perf button.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .pn { font-size: 15px; font-weight: 800; }
  .pb { font-size: 12.5px; line-height: 1.4; color: var(--muted); }
  .tier { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); }
  .tier.t2 { background: var(--warn); }
  .tier.t3 { background: var(--danger); }

  @media (max-width: 900px) {
    .cols { grid-template-columns: 1fr; }
  }
  @media (max-width: 560px) {
    .styles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .fonts, .perf { grid-template-columns: 1fr; }
  }
</style>
