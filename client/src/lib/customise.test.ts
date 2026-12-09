import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import themeRs from '../../../crates/tessel-core/src/theme.rs?raw';
import { LookSaver, PresetUndo, presetOp, shadowOf, themeOp, themePatch, wallPaint, wallpaperOp, wallpaperPatch, type Hidden, type LookChange } from './customise';
import { BUSY, LOST } from './edit';
import { matchPreset, OMARCHY_PRESETS, presetByName, PRESETS, setImported } from './presets';
import type { EditOp, EditResult, ImportedTheme, Overrides } from './protocol';

/** A saver over a fake editor: records ops; each answer is given by hand with `answer`. */
function setup(hidden?: Hidden) {
  const sent: EditOp[] = [];
  const errors: string[] = [];
  let resolve: ((r: EditResult) => void) | null = null;
  const state = { ready: true, snapRev: 1 };
  const saver = new LookSaver({
    send: (op) => {
      sent.push(op);
      return new Promise((r) => (resolve = r));
    },
    ready: () => state.ready,
    hasSnapshot: (rev) => rev == null || state.snapRev >= rev,
    onError: (m) => errors.push(m),
    hidden,
  });
  /** Answer the op in flight; `ok` with `rev` delivers that snapshot too unless `snapshot` is false. */
  async function answer(r: Partial<EditResult> & { ok: boolean }, snapshot = true) {
    const res = resolve!;
    resolve = null;
    res({ can_undo: true, ...r });
    await Promise.resolve();
    await Promise.resolve();
    if (r.ok && r.rev != null && snapshot) {
      state.snapRev = r.rev;
      saver.kick();
    }
  }
  return { saver, sent, errors, state, answer };
}

const theme = (patch: Record<string, unknown>, scope: 'global' | 'device' = 'global'): LookChange =>
  ({ kind: 'theme', scope, patch });

describe('customise', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('preset_tap_sends_preset_only', () => {
    // A preset clears the scope's explicit keys on the host: nothing else rides along.
    expect(presetOp('device', 'synth')).toEqual({ op: 'set_theme', scope: 'device', preset: 'synth', patch: {} });
    expect(themeOp('global', { radius: 12 })).toEqual({ op: 'set_theme', scope: 'global', patch: { radius: 12 } });

    const { saver, sent } = setup();
    saver.push({ kind: 'theme', scope: 'global', preset: 'moss', patch: {} });
    vi.advanceTimersByTime(300);
    expect(sent).toEqual([{ op: 'set_theme', scope: 'global', preset: 'moss', patch: {} }]);
  });

  it('slider_release_sends_single_patch', async () => {
    const { saver, sent, state, answer } = setup();
    // Dragging previews every value and sends nothing.
    for (const r of [19, 21, 23.6, 24.2]) saver.preview(theme(themePatch('radius', r)));
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual([]);
    expect(saver.overlay().theme).toEqual({ radius: 24 });
    // Release: one op, 300 ms later, with the final (whole-number) value only.
    saver.push(theme(themePatch('radius', 24.2)));
    vi.advanceTimersByTime(299);
    expect(sent).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(sent).toEqual([{ op: 'set_theme', scope: 'global', patch: { radius: 24 } }]);
    // The preview holds until the snapshot with the saved value is in, then the snapshot rules.
    await answer({ ok: true, rev: 2 }, false);
    expect(saver.overlay().theme).toEqual({ radius: 24 });
    state.snapRev = 2;
    saver.kick();
    expect(saver.overlay().theme).toEqual({});
    expect(sent).toHaveLength(1);
  });

  it('changes_while_saving_are_coalesced_not_refused', async () => {
    const { saver, sent, state, answer, errors } = setup();
    saver.push(theme(themePatch('radius', 10)));
    vi.advanceTimersByTime(300);
    expect(sent).toHaveLength(1);
    // Two quick changes while the first is in flight: merged into one next op.
    saver.push(theme(themePatch('gap', 6)));
    saver.push(theme(themePatch('blur', 12.4)));
    vi.advanceTimersByTime(300);
    expect(sent).toHaveLength(1);
    // The answer arrives before its snapshot: the editor is not ready, so wait.
    state.ready = false;
    await answer({ ok: true, rev: 2 }, false);
    expect(sent).toHaveLength(1);
    state.ready = true;
    state.snapRev = 2;
    saver.kick();
    expect(sent[1]).toEqual({ op: 'set_theme', scope: 'global', patch: { gap: 6, blur: 12 } });
    expect(errors).toEqual([]);
  });

  it('different_targets_stay_separate_ops_in_order', () => {
    const { saver, sent } = setup();
    saver.push(theme({ gap: 4 }));
    saver.push({ kind: 'wallpaper', target: { scope: 'device', orientation: 'portrait', profile: 'home' }, patch: { dim: 0.5 } });
    saver.push(theme({ gap: 8 }, 'device'));
    vi.advanceTimersByTime(300);
    expect(sent).toHaveLength(1);
    expect(saver.pending).toBe(3);
  });

  it('a_preset_absorbs_later_tweaks_and_replaces_earlier_ones', () => {
    const { saver, sent } = setup();
    saver.push(theme({ radius: 30 }));
    saver.push({ kind: 'theme', scope: 'global', preset: 'paper', patch: {} });
    saver.push(theme(themePatch('accent', '#ff0000')));
    vi.advanceTimersByTime(300);
    expect(sent).toEqual([
      { op: 'set_theme', scope: 'global', preset: 'paper', patch: { accent: '#ff0000', accent_from: 'manual' } },
    ]);
    // The preview is the preset's whole look, then the tweak.
    const o = saver.overlay().theme;
    expect(o.font).toBe('DM Sans');
    expect(o.tile_style).toBe('solid');
    expect(o.accent).toBe('#ff0000');
    expect(o.radius).toBe(10);
  });

  it('refusal_drops_the_change_and_its_preview', async () => {
    const { saver, errors, answer } = setup();
    saver.push(theme({ radius: 99 }));
    vi.advanceTimersByTime(300);
    await answer({ ok: false, msg: 'theme.radius is too big' });
    expect(errors).toEqual(['theme.radius is too big']);
    expect(saver.overlay().theme).toEqual({});
    expect(saver.pending).toBe(0);
  });

  it('lost_connection_keeps_the_change_for_later', async () => {
    const { saver, sent, state, answer, errors } = setup();
    saver.push(theme({ gap: 3 }));
    vi.advanceTimersByTime(300);
    state.ready = false;
    await answer({ ok: false, msg: LOST });
    expect(errors).toEqual([]);
    expect(saver.overlay().theme).toEqual({ gap: 3 });
    state.ready = true;
    saver.kick();
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
    // A "still saving" refusal from the editor is retried the same way.
    await answer({ ok: false, msg: BUSY });
    saver.kick();
    expect(sent).toHaveLength(3);
  });

  it('flush_sends_without_waiting_for_the_debounce', () => {
    const { saver, sent } = setup();
    saver.push(theme({ gap: 3 }));
    saver.flush();
    expect(sent).toHaveLength(1);
  });

  it('wallpaper_scope_page_includes_profile', () => {
    const patch = wallpaperPatch('dim', 0.456);
    expect(patch).toEqual({ dim: 0.46 });
    expect(wallpaperOp({ scope: 'page', orientation: 'both', profile: 'coding' }, patch)).toEqual({
      op: 'set_wallpaper', scope: 'page', profile: 'coding', patch: { dim: 0.46 },
    });
    // Other scopes never name a page; "Both" sends no orientation.
    expect(wallpaperOp({ scope: 'device', orientation: 'portrait', profile: 'coding' }, patch)).toEqual({
      op: 'set_wallpaper', scope: 'device', orientation: 'portrait', patch: { dim: 0.46 },
    });
    expect(wallpaperOp({ scope: 'global', orientation: 'both', profile: 'coding' }, patch)).toEqual({
      op: 'set_wallpaper', scope: 'global', patch: { dim: 0.46 },
    });
  });

  it('patch_builders_shape_values_for_the_host', () => {
    expect(themePatch('accent', '#FF00AA')).toEqual({ accent: '#ff00aa', accent_from: 'manual' });
    expect(themePatch('accent_from', 'album_art')).toEqual({ accent_from: 'album_art' });
    expect(themePatch('tile_opacity', 0.5555)).toEqual({ tile_opacity: 0.56 });
    expect(themePatch('tile_opacity', 3)).toEqual({ tile_opacity: 1 });
    expect(themePatch('gap', -4)).toEqual({ gap: 0 });
    expect(themePatch('icon_scale', 1.234)).toEqual({ icon_scale: 1.23 });
    expect(themePatch('labels', false)).toEqual({ labels: false });
    // Picking a wallpaper source switches the kind with it.
    expect(wallpaperPatch('image', 'ab.jpg')).toEqual({ kind: 'image', image: 'ab.jpg' });
    expect(wallpaperPatch('live', 'orbs')).toEqual({ kind: 'live', live: 'orbs' });
    expect(wallpaperPatch('gradient', ['#000000', '#FFFFFF'])).toEqual({ kind: 'gradient', gradient: ['#000000', '#ffffff'] });
    expect(wallpaperPatch('color', '#ABCDEF')).toEqual({ kind: 'color', color: '#abcdef' });
    expect(wallpaperPatch('angle', 400.4)).toEqual({ angle: 360 });
    expect(wallpaperPatch('blur', 7.6)).toEqual({ blur: 8 });
    expect(wallpaperPatch('saturation', 1.234)).toEqual({ saturation: 1.23 });
    expect(wallpaperPatch('kind', 'album_art')).toEqual({ kind: 'album_art' });
  });

  it('wallpaper_preview_follows_orientation', () => {
    const { saver } = setup();
    saver.preview({ kind: 'wallpaper', target: { scope: 'global', orientation: 'portrait', profile: 'home' }, patch: { dim: 0.7 } });
    expect(saver.overlay().wallpaper).toEqual({ landscape: {}, portrait: { dim: 0.7 } });
    saver.preview({ kind: 'wallpaper', target: { scope: 'global', orientation: 'both', profile: 'home' }, patch: { blur: 4 } });
    expect(saver.overlay().wallpaper).toEqual({ landscape: { blur: 4 }, portrait: { blur: 4 } });
  });

  it('preset_mirror_matches_the_host', () => {
    // The client copy (thumbnails and instant preview only) must match crates/tessel-core/src/theme.rs.
    const style: Record<string, string> = { Glass: 'glass', Solid: 'solid', Outline: 'outline', Minimal: 'minimal', Ink: 'ink', Candy: 'candy', Glow: 'glow' };
    for (const p of PRESETS) {
      const t = new RegExp(`"${p.name}" => layer\\(\\["(#\\w+)", "(#\\w+)", "(#\\w+)"\\], (\\d+), (\\d+), "([^"]+)", (\\w+), ([\\d.]+), (\\d+)\\)`).exec(themeRs);
      expect(t, p.name).not.toBeNull();
      const [, accent, text, muted, radius, gap, font, ts, op, blur] = t!;
      expect({ ...p.theme }).toMatchObject({
        accent, text, muted, radius: +radius, gap: +gap, font, tile_style: style[ts], tile_opacity: +op, blur: +blur,
      });
      const w = new RegExp(`"${p.name}" => wall\\((\\w+), (None|Some\\(LiveKind::(\\w+)\\)), Some\\("(#\\w+)"\\), &\\[([^\\]]*)\\], ([\\d.]+)\\)`).exec(themeRs);
      expect(w, p.name).not.toBeNull();
      const [, kind, , live, color, grad, dim] = w!;
      const gradient = grad ? grad.split(',').map((s) => s.trim().replace(/"/g, '')) : [];
      expect(p.wallpaper).toMatchObject({ kind: kind.replace(/(.)([A-Z])/g, '$1_$2').toLowerCase(), color, gradient, dim: +dim, ...(live ? { live: live.toLowerCase() } : {}) });
    }
    expect(PRESETS.map((p) => p.name)).toEqual(['ember', 'midnight', 'synth', 'paper', 'moss', 'mono', 'ink', 'candy', 'arcade', 'blob', 'album', 'vinyl', 'grimoire']);
    // Same names, same order as the host's PRESETS list.
    const names = /pub const PRESETS: \[&str; \d+\] = \[([^\]]*)\]/.exec(themeRs)![1];
    expect(PRESETS.map((p) => p.name)).toEqual(names.split(',').map((s) => s.trim().replace(/"/g, '')));
  });

  it('omarchy_presets_match_the_hosts_names', () => {
    // omarchy.json is generated and checked by crates/tessel-core/tests/omarchy.rs; its names must
    // be the ones theme.rs's schema accepts, in BUILTINS order.
    const slugs = /omarchy-\(([^)]*)\)/.exec(themeRs)![1].split('|');
    expect(OMARCHY_PRESETS).toHaveLength(24);
    expect([...OMARCHY_PRESETS.map((p) => p.name)].sort()).toEqual(slugs.map((s) => `omarchy-${s}`).sort());
    for (const p of OMARCHY_PRESETS) {
      expect(p.theme.font).toBe('JetBrains Mono');
      expect(presetByName(p.name)).toBe(p);
      expect(p.wallpaper.kind).toBe('gradient');
    }
    const tokyo = presetByName('omarchy-tokyo-night')!;
    expect(tokyo.label).toBe('Tokyo Night');
    expect(tokyo.theme.accent).toBe('#7aa2f7');
    expect(matchPreset(tokyo.theme)).toBe('omarchy-tokyo-night');
  });

  it('imported_themes_are_presets_with_their_background', () => {
    const tokyo = presetByName('omarchy-tokyo-night')!;
    const pic = `${'a'.repeat(64)}.jpg`;
    const imp: ImportedTheme = {
      name: 'imported-osaka-jade',
      label: 'Osaka Jade',
      source: 'https://github.com/Justikun/omarchy-osaka-jade-theme',
      light: false,
      theme: { ...tokyo.theme, accent: '#509475', text: '#c1c497' },
      wallpaper: { kind: 'image', live: 'aurora', album_look: 'drift', color: '#111c18', gradient: ['#0b1210', '#111c18', '#233b31'], angle: 155, image: pic, dim: 0.3, blur: 0, saturation: 1, parallax: true },
      backgrounds: [pic, `${'b'.repeat(64)}.jpg`],
    };
    expect(presetByName(imp.name)).toBeUndefined();
    const list = setImported([imp]);
    expect(list[0]).toMatchObject({ name: 'imported-osaka-jade', label: 'Osaka Jade', blurb: '2 backgrounds' });
    expect(presetByName(imp.name)?.wallpaper.image).toBe(pic);
    expect(matchPreset(imp.theme)).toBe('imported-osaka-jade');
    // A tap previews its whole look, its picture included.
    const { saver, sent } = setup();
    saver.push({ kind: 'theme', scope: 'device', preset: imp.name, patch: {} });
    expect(saver.overlay().theme.accent).toBe('#509475');
    expect(saver.overlay().wallpaper.landscape).toMatchObject({ kind: 'image', image: pic, dim: 0.3 });
    vi.advanceTimersByTime(300);
    expect(sent).toEqual([{ op: 'set_theme', scope: 'device', preset: 'imported-osaka-jade', patch: {} }]);
    setImported(undefined);
    expect(presetByName(imp.name)).toBeUndefined();
  });

  it('pattern_wallpapers_paint_their_shapes_over_their_colour', () => {
    const drip = wallPaint({ kind: 'live', live: 'drip', color: '#1d1b3a', gradient: ['#f6f1e7'] }, '#f8b48a');
    expect(drip).toContain('data:image/svg+xml');
    expect(drip).toContain('%23f6f1e7');
    expect(drip.trim().endsWith('#1d1b3a')).toBe(true);
    const sparkle = wallPaint({ kind: 'live', live: 'sparkle', color: '#f4efe4', gradient: ['#111111'] }, '#111111');
    expect(sparkle).toContain('data:image/svg+xml');
    expect(sparkle).toContain('%23111111');
    // The shader kinds keep their soft gradient preview.
    expect(wallPaint({ kind: 'live', live: 'orbs', color: '#05070f', gradient: [] }, '#4f8dff')).not.toContain('svg');
  });

  it('preset_preview_brings_its_wallpaper', () => {
    const { saver } = setup();
    saver.push({ kind: 'theme', scope: 'global', preset: 'moss', patch: {} });
    const w = saver.overlay().wallpaper;
    expect(w.landscape).toMatchObject({ kind: 'gradient', gradient: ['#07130d', '#14301f', '#2a5a3c'], blur: 0, saturation: 1 });
    expect(w.portrait).toEqual(w.landscape);
  });

  it('shadow_tells_which_layer_overrides_a_key', () => {
    const ov: Overrides = {
      theme: ['radius'],
      device_wallpaper: { landscape: ['dim'], portrait: ['dim', 'kind'] },
      page_wallpaper: { landscape: ['blur'], portrait: [] },
    };
    expect(shadowOf(ov, { kind: 'theme', scope: 'global' }, 'radius', 'landscape')).toBe('device');
    expect(shadowOf(ov, { kind: 'theme', scope: 'device' }, 'radius', 'landscape')).toBeNull();
    expect(shadowOf(ov, { kind: 'theme', scope: 'global' }, 'gap', 'landscape')).toBeNull();
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'global' }, 'kind', 'portrait')).toBe('device');
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'global' }, 'kind', 'landscape')).toBeNull();
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'global' }, 'blur', 'landscape')).toBe('page');
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'device' }, 'blur', 'landscape')).toBe('page');
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'device' }, 'dim', 'landscape')).toBeNull();
    expect(shadowOf(ov, { kind: 'wallpaper', scope: 'page' }, 'blur', 'landscape')).toBeNull();
  });

  it('overridden_keys_are_saved_but_not_previewed', () => {
    const ov: Overrides = {
      theme: ['radius', 'font'],
      device_wallpaper: { landscape: [], portrait: ['dim'] },
      page_wallpaper: { landscape: [], portrait: [] },
    };
    const { saver, sent } = setup((at, key, side) => shadowOf(ov, at, key, side) != null);
    saver.preview(theme({ radius: 30 }));
    expect(saver.overlay().theme).toEqual({});
    saver.push(theme({ radius: 30, gap: 4 }));
    expect(saver.overlay().theme).toEqual({ gap: 4 });
    vi.advanceTimersByTime(300);
    expect(sent[0]).toEqual({ op: 'set_theme', scope: 'global', patch: { radius: 30, gap: 4 } });
    // Per orientation: the device's portrait dim hides only the portrait preview.
    saver.preview({ kind: 'wallpaper', target: { scope: 'global', orientation: 'both', profile: 'home' }, patch: { dim: 0.8 } });
    expect(saver.overlay().wallpaper).toEqual({ landscape: { dim: 0.8 }, portrait: {} });
    // A preset at All devices previews only the keys this device doesn't set.
    saver.push({ kind: 'theme', scope: 'global', preset: 'mono', patch: {} });
    const o = saver.overlay().theme;
    expect(o.font).toBeUndefined();
    expect(o.tile_style).toBe('outline');
  });

  it('push_resolves_with_the_ops_result', async () => {
    const { saver, answer } = setup();
    const a = saver.push({ kind: 'theme', scope: 'global', preset: 'moss', patch: {} });
    const b = saver.push(theme({ gap: 2 })); // merged into the same op
    vi.advanceTimersByTime(300);
    await answer({ ok: false, msg: 'Changed elsewhere' });
    expect(await a).toMatchObject({ ok: false, msg: 'Changed elsewhere' });
    expect(await b).toMatchObject({ ok: false });
    const c = saver.push(theme({ gap: 3 }));
    vi.advanceTimersByTime(300);
    await answer({ ok: true, rev: 4 });
    expect(await c).toMatchObject({ ok: true, rev: 4 });
  });

  describe('preset_undo', () => {
    function undoSetup(rev = 5) {
      const state = { rev };
      const calls: number[] = [];
      const u = new PresetUndo({
        rev: () => state.rev,
        undo: async () => { calls.push(state.rev); return { ok: true, can_undo: false }; },
      });
      return { u, state, calls };
    }

    it('refused_preset_shows_no_toast_and_never_undoes', async () => {
      const { u, calls } = undoSetup();
      await u.applied('Moss', Promise.resolve({ ok: false, msg: 'Changed elsewhere', can_undo: true }));
      expect(u.shown).toBeNull();
      expect(await u.undo()).toBeNull();
      expect(calls).toEqual([]);
    });

    it('toast_after_success_and_undo_only_while_latest', async () => {
      const { u, state, calls } = undoSetup(5);
      await u.applied('Moss', Promise.resolve({ ok: true, rev: 5, can_undo: true }));
      expect(u.shown).toBe('Moss');
      expect(u.canUndo).toBe(true);
      expect(await u.undo()).toMatchObject({ ok: true });
      expect(calls).toEqual([5]);
      expect(u.shown).toBeNull();
      // A later edit (any device, any kind) moves the revision on: the offer goes.
      await u.applied('Paper', Promise.resolve({ ok: true, rev: 6, can_undo: true }));
      state.rev = 7;
      u.seen(7);
      expect(u.shown).toBeNull();
      expect(await u.undo()).toBeNull();
      expect(calls).toEqual([5]);
    });

    it('closed_or_superseded_before_the_answer_shows_nothing', async () => {
      const { u, calls } = undoSetup(5);
      let answer!: (r: { ok: boolean; rev?: number; can_undo: boolean }) => void;
      const p = u.applied('Moss', new Promise((r) => (answer = r)));
      u.drop(); // the sheet closed, or another change was made
      answer({ ok: true, rev: 5, can_undo: true });
      await p;
      expect(u.shown).toBeNull();
      // Even if rev matches, nothing to undo was offered.
      expect(await u.undo()).toBeNull();
      expect(calls).toEqual([]);
    });

    it('rev_moved_since_the_preset_refuses_undo', async () => {
      const { u, state, calls } = undoSetup(5);
      await u.applied('Moss', Promise.resolve({ ok: true, rev: 5, can_undo: true }));
      state.rev = 6; // a card move landed, its snapshot not yet seen
      expect(u.canUndo).toBe(false);
      expect(await u.undo()).toBeNull();
      expect(calls).toEqual([]);
      expect(u.shown).toBeNull();
    });
  });
});
