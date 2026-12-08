# Tessel Editor, Wallpapers & Ricing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Full on-device control of the deck — move/resize/add/delete cards, separate landscape and portrait layouts, shared or device-only pages, wallpapers (image, live, album art), theme presets and ricing — plus the three M2a fixes.

**Architecture:** TOML in `%APPDATA%\Tessel` stays the single source of truth. `tessel-core` grows the model (tile ids, optional landscape pos, `[portrait]` placements, device-only profiles, layered theme + wallpaper with presets) and resolves it into the per-device snapshot. The host applies small edit ops from the app to the TOML with `toml_edit` (format-preserving), validates, writes atomically, keeps history for per-device undo; hot reload pushes snapshots. The Svelte client renders theme/wallpaper from the snapshot and adds edit mode, card editor, Customise and Settings sheets.

**Tech Stack:** Rust (tessel-core, tessel-host: axum 0.8, toml_edit, serde, schemars), Svelte 5 + TS + Vite + Vitest, WebGL for live wallpapers, Tauri v2 Android (barcode-scanner windowed mode).

**Spec:** `docs/superpowers/specs/2026-12-08-tessel-editor-design.md` (and `2026-12-07-tessel-mvp-design.md` for the base system).

## Global Constraints

- Branch `tessel-m2`; commit per task; never push. Commit messages end with a blank line + `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Existing config files must keep loading unchanged (all new keys optional, defaults = today's look: accent `#7c5cff`, radius 18, gap 10, font "Plus Jakarta Sans", idle_minutes 5).
- Unknown TOML keys stay errors (`deny_unknown_fields`) — new keys must be added to the structs.
- Fonts: never Geist. Bundled choices: Plus Jakarta Sans, DM Sans, Space Grotesk, JetBrains Mono (via `@fontsource/*`, offline).
- Dialogs/sheets are BIG: editor/forms `max-w-4xl w-[85vw]` equivalent (≈85vw, max 56rem), data/gallery views ≈95vw max 72rem; padding ≥ 24px; vertical spacing ≥ 24px. Phone portrait: full-screen sheet.
- Motion: ease-out curves only (`--ease-out: cubic-bezier(0.22,1,0.36,1)`), no bounce/elastic.
- No card fires an action while in edit mode. Edit mode is entered only by the pencil button.
- Power `restart`/`shutdown` may only be bound to `hold` (existing validation; editor enforces it in the UI).
- Uploads: ≤ 15 MB, JPEG/PNG/WebP by magic bytes; stored `%APPDATA%\Tessel\wallpapers\<sha256>.<ext>`; served only with a valid token.
- Target 60 fps on Galaxy Tab A8 (SM-X205) with live wallpaper; quality tiers auto-step down (spec §8).
- Device key in config = device **name** (from `devices.toml`), e.g. `[devices."SM-X205"]`, `devices/SM-X205/profiles/*.toml`.

## Review Focus

1. Hand-written TOML with comments and odd formatting (inline tables, `on.tap = {…}`, folders) → every edit op preserves comments and untouched content byte-for-byte. Test: Task 3 `edit_preserves_comments_and_folder_tables`.
2. Two devices editing the same page at once → the second edit with a stale `rev` is rejected with "Changed elsewhere", never silently overwrites. Test: Task 3 `stale_rev_rejected`.
3. An edit that would make the config invalid (overlap, out of bounds, power shutdown on tap) → rejected with the validation message; file bytes unchanged. Test: Task 3 `invalid_edit_leaves_file_untouched`.
4. Device names with spaces/quotes/unicode (`"Arpit's Tab A8"`) → device-only folder and `[devices."…"]` keys round-trip. Test: Task 2 `device_name_with_quotes_and_spaces`; Task 3 `fork_page_for_odd_device_name`.
5. Live wallpaper on a slow device or while the screensaver/hidden → render loop paused when hidden, tier steps down when frame time > 20 ms for 2 s. Test: Task 5 `quality_steps_down_on_slow_frames`, `loop_pauses_when_hidden`.

---

### Task 1: M2a fixes — scan overlay, Settings sheet (Switch PC / Unpair), centred code

**Files:**
- Modify: `client/src/screens/Pair.svelte` (scan flow, centring)
- Create: `client/src/components/ScanOverlay.svelte`, `client/src/components/Sheet.svelte` (shared big sheet used by Tasks 6–8), `client/src/screens/Settings.svelte`
- Modify: `client/src/components/TopBar.svelte` (gear button), `client/src/App.svelte` (settings + unpair wiring)
- Modify: `crates/tessel-host/src/server.rs` (route), `crates/tessel-host/src/devices.rs` (`remove`)
- Test: `crates/tessel-host/tests/unpair.rs`, `client/src/lib/scan.test.ts`

**Interfaces:**
- Produces: `Devices::remove(&self, id: &DeviceId) -> anyhow::Result<bool>`; `POST /api/unpair?token=` → 204 (token revoked, live sessions for that device closed) / 401. Client `unpair(): Promise<void>` in `client/src/lib/ws.ts`. `Sheet.svelte` props: `open: boolean`, `title: string`, `size: 'form' | 'wide'`, `onclose: () => void`, children snippet.

- [ ] **Step 1: Host test** `tests/unpair.rs`: pair a device, `POST /api/unpair?token=T` → 204; then `/api/whoami?token=T` → 401 and an open WS for T is closed within 1 s; `POST /api/unpair?token=bogus` → 401.
- [ ] **Step 2:** run `cargo test -p tessel-host --test unpair` → FAIL (404).
- [ ] **Step 3:** implement `Devices::remove` (persist `devices.toml`), route on the LAN router, close that device's sessions via `AppState`. Device config sections are NOT touched.
- [ ] **Step 4:** test passes.
- [ ] **Step 5: Scan overlay.** `scan.test.ts`: `scanFlow` (in `client/src/lib/scan.ts`) with a fake plugin: `cancel()` while scanning resolves to `{ cancelled: true }` and restores page visibility; a scanned QR resolves to `{ host, code }`. Implement `scanFlow(plugin)` using `scan({ windowed: true, formats: [QRCode] })`; while scanning add `html.scanning` class that makes `html, body` and the app root transparent and shows `ScanOverlay` (dimmed surround with a cut-out rounded viewfinder ≈ 64vmin, animated corner brackets, hint "Point at the QR code in Tessel's tray window", big Cancel button → `plugin.cancel()`); Android Back (`popstate`/`backbutton` via history entry) cancels too.
- [ ] **Step 6:** Pair screen: pairing-code cells centred (whole form column centred, max width 34rem in app mode stack).
- [ ] **Step 7: Settings sheet** (gear in TopBar, app and browser): device name (read-only for now), connected PC (`displayHost`), haptics toggle (`tessel.haptics`), **Switch PC** (app only: clear token + host → connect screen), **Unpair** (confirm in the sheet → `unpair()` → clear token → pair screen), version string from `package.json`.
- [ ] **Step 8:** `npx vitest run`, `npm run check`, `cargo test --workspace` green. Commit "Fixes: scan viewfinder + cancel, Settings sheet with Switch PC/Unpair, centred code".

### Task 2: Core model — tile ids, landscape/portrait layouts, device-only pages, theme & wallpaper layers

**Files:**
- Modify: `crates/tessel-core/src/config.rs`, `validate.rs`, `snapshot.rs`, `nav.rs` (lookups by device)
- Create: `crates/tessel-core/src/theme.rs` (presets + resolution), `crates/tessel-core/src/wallpaper.rs`, `crates/tessel-core/src/layout.rs` (placement resolution)
- Modify: `crates/tessel-host/src/app.rs` / `ws.rs` callers (pass device name), `client/src/lib/protocol.ts` (types only; client keeps rendering `grid`/`tiles`)
- Test: unit tests in each new core module + `crates/tessel-core/tests/model.rs`

**Interfaces (Produces):**
- `Tile { id: Option<String>, pos: Option<[u8;2]>, … }`; `Profile { …, portrait: Option<Portrait>, wallpaper: Option<WallpaperLayer> }`; `Folder { …, portrait: Option<Portrait> }`; `Portrait { grid: Grid, place: Vec<Placement> }`; `Placement { id: String, pos: [u8;2], span: [u8;2] }` (span default `[1,1]`).
- `fn tile_key(t: &Tile, prefix: &str) -> String` = `"{prefix}/{id}"` when `id` set, else today's `"{prefix}/{x},{y}"` (landscape pos; unplaced tiles without id get `"{prefix}/#{index}"`).
- `Config { global, profiles, device_profiles: BTreeMap<String /*device name*/, BTreeMap<String, Profile>> }` loaded from `devices/<name>/profiles/*.toml`.
- `fn profile_for<'a>(cfg: &'a Config, device: &str, key: &str) -> Option<(&'a Profile, Scope)>`; `enum Scope { Shared, Device }` (serde `"shared" | "device"`); device copy wins.
- `ThemeLayer { preset: Option<String>, accent, accent_from, radius, gap, font, tile_style, tile_opacity, blur, labels, icon_scale, idle_minutes: all Option }` (this is the TOML `[theme]`); `Theme` = fully resolved (all fields concrete). `AccentFrom { Manual, Wallpaper, AlbumArt }`, `TileStyleKind { Glass, Solid, Outline, Minimal }`.
- `fn preset(name: &str) -> Option<ThemeLayer>` for `ember, midnight, synth, paper, moss, mono` (each also has a default wallpaper via `fn preset_wallpaper(name) -> Option<WallpaperLayer>`); `fn resolve_theme(global: &ThemeLayer, device: Option<&ThemeLayer>) -> Theme` — per layer: preset values then explicit keys; global then device.
- `WallpaperLayer { kind, live, color, gradient: Option<Vec<String>>, image, dim, blur, saturation, parallax: all Option; landscape: Option<Box<WallpaperLayer>>, portrait: Option<Box<WallpaperLayer>> }`; `Wallpaper` resolved; `WallKind { None, Color, Gradient, Image, Live, AlbumArt }`, `LiveKind { Aurora, Orbs, Grain }`; `fn resolve_wallpaper(layers: &[&WallpaperLayer], o: Orientation) -> Wallpaper` (layers least→most specific; each layer applies base keys then its `o` sub-table). Order passed by the snapshot builder: global, global preset default (first), device, page. `Orientation { Landscape, Portrait }`.
- `TileStyle` gains `image: Option<String>` (media file name), `glass: Option<bool>`, `accent: Option<String>`.
- `DeviceCfg { start_profile: Option<String>, theme: Option<ThemeLayer>, wallpaper: Option<WallpaperLayer> }`; `GlobalConfig { theme: ThemeLayer, wallpaper: Option<WallpaperLayer>, … }`.
- Snapshot additions (all serialised): `theme: Theme` (resolved), `portrait: Option<LevelLayout>`, `unplaced: Unplaced { landscape: Vec<TileView>, portrait: Vec<TileView> }`, `wallpaper: WallpaperSet { landscape: Wallpaper, portrait: Wallpaper }`, `scope: Scope`, `pages: Vec<PageInfo { key, name, scope }>`, `rev: u64`, `device_name: String`. `LevelLayout { grid: Grid, tiles: Vec<TileView> }`. Existing `grid`/`tiles` = landscape layout of placed tiles. `TileView` gains `key: Option<String>` (the TOML `id`). `build_snapshot` takes `device_name: &str` and `rev: u64`.
- Validation: ids unique per profile (incl. folders); placements reference existing ids, in bounds, no overlap; landscape same as today for placed tiles.

- [ ] **Step 1:** tests (core): `old_profile_loads_unchanged` (current default `home.toml` fixture → same tiles/ids as before); `portrait_placements_resolve` (tile `id="a"` placed at [0,2] span [1,1] in portrait); `unplaced_tile_goes_to_tray` (no `pos` → in `unplaced.landscape`); `duplicate_ids_rejected`; `placement_unknown_id_rejected`; `device_profile_overrides_shared` (`devices/Tab/profiles/home.toml` → `Scope::Device`); `device_name_with_quotes_and_spaces` (`devices/Arpit's Tab A8/…` + `[devices."Arpit's Tab A8"]`); `preset_then_explicit` (global `preset="synth"`, `accent="#ff0000"` → accent `#ff0000`, other synth values kept); `device_preset_beats_global_explicit` (global `accent="#ff0000"`, device `preset="moss"` → moss accent); `wallpaper_most_specific_wins` (global live aurora, device portrait image → portrait image, landscape aurora; page `wallpaper.kind="color"` beats both); `defaults_match_today` (empty theme → accent `#7c5cff`, radius 18, gap 10, Plus Jakarta Sans, glass, idle 5).
- [ ] **Step 2:** run `cargo test -p tessel-core` → FAIL.
- [ ] **Step 3:** implement per Interfaces; update `json_schema()` output; adapt host callers (`AppState` passes `devices.name_of(device)` and a `rev: AtomicU64` bumped on every successful reload) and client `protocol.ts` types.
- [ ] **Step 4:** `cargo test --workspace`, `npx vitest run`, `npm run check` green. Commit "Core: tile ids, portrait layouts, device-only pages, theme presets and wallpaper layers".

### Task 3: Host edit engine — ops on TOML, validation, atomic write, history, undo

**Files:**
- Create: `crates/tessel-host/src/edit/mod.rs` (dispatch), `edit/ops.rs` (toml_edit document ops), `edit/history.rs`
- Modify: `crates/tessel-host/src/protocol.rs` (`ClientMsg::Edit`, `ClientMsg::Undo`, `ServerMsg::EditResult`), `ws.rs`/handler wiring, `Cargo.toml` (`toml_edit`)
- Test: `crates/tessel-host/tests/edit.rs` with fixture dirs under `crates/tessel-host/tests/fixtures/edit/`

**Interfaces:**
- Consumes: Task 2 model, `tessel_core::load_dir`, `validate_config`, `AppState.rev`, `reload::reload_now`.
- Produces (wire): `{"t":"edit","rev":N,"op":{"op":"move",…}}`; `{"t":"undo"}`; reply `{"t":"edit_result","ok":true|false,"msg":String?,"can_undo":bool}`.
- `EditOp` (serde `tag="op"`, snake_case). Common target `Target { profile: String, orientation: Orientation, folder: Vec<String> }` flattened into tile ops. Ops: `move {target, id, pos}`, `resize {target, id, span}`, `swap {target, a, b}`, `unplace {target, id}`, `place {target, id, pos, span}`, `add_tile {target, tile: serde_json::Value /* Tile fields minus pos/id */, pos, span}` (host assigns id; also places in other orientation's first free cell when that orientation exists, else tray), `update_tile {target, id, patch: serde_json::Value}` (keys `label, icon, style, on, widget`; `null` removes), `delete_tile {target, id}`, `set_grid {target, cols, rows}` (overflow → unplaced), `add_page {name, device_only: bool}` (key = slug of name, unique), `rename_page {profile, name}`, `delete_page {profile}` (refuse last page), `fork_page {profile}`, `unfork_page {profile}`, `set_theme {scope: "global"|"device", preset: Option<String>, patch: serde_json::Value}` (preset set ⇒ clear explicit keys at scope first), `set_wallpaper {scope: "global"|"device"|"page", profile: Option<String>, orientation: Option<Orientation>, patch: serde_json::Value}`.
- Ids: any op touching a tile without `id` first writes one (slug of label, else `t1`,`t2`…; unique). Client addresses id-less tiles by their snapshot `id` string; host maps it back.
- `fn apply(st: &AppState, device: &DeviceId, rev: u64, op: EditOp) -> Result<(), String>`: stale rev → `Err("Changed elsewhere — try again")`; edit in-memory `toml_edit::DocumentMut`s → load+validate the would-be config from a temp copy (or in-memory) → on error return message, no write → write `*.tmp` then rename → record history → `reload_now`.
- History: `%APPDATA%\Tessel\history\<entry-ts>-<device>.json` `{ device, op, files: [{path, before: Option<String>, after: Option<String>}] }`, keep last 50. `fn undo(st, device) -> Result<(), String>`: latest entry by this device; if every file's current content == `after` → restore `before` (None ⇒ delete); else `Err("Changed elsewhere — can't undo")`.
- Edits suppress nothing in the watcher; the reload after write is idempotent.

- [ ] **Step 1:** tests: `move_tile_updates_pos`; `edit_preserves_comments_and_folder_tables` (fixture with comments + `[tile.folder]` + inline `on.tap`; after `move` the rest of the file is byte-identical except the moved tile's `pos` and its new `id`); `portrait_edit_seeds_from_transpose`; `resize_into_occupied_rejected`; `swap_same_size`; `add_tile_assigns_unique_id_and_places_other_orientation`; `delete_tile_removes_everywhere`; `set_grid_shrink_unplaces`; `stale_rev_rejected`; `invalid_edit_leaves_file_untouched` (power shutdown on tap); `fork_and_unfork_page`; `fork_page_for_odd_device_name`; `set_theme_preset_clears_explicit_keys`; `set_wallpaper_device_portrait`; `undo_own_edit`; `undo_refused_after_foreign_change`; `history_keeps_50`.
- [ ] **Step 2:** `cargo test -p tessel-host --test edit` → FAIL.
- [ ] **Step 3:** implement per Interfaces.
- [ ] **Step 4:** `cargo test --workspace` green. Commit "Host: edit ops on TOML with history and per-device undo".

### Task 4: Host media — upload and serve wallpapers / card images

**Files:**
- Create: `crates/tessel-host/src/media.rs`
- Modify: `crates/tessel-host/src/server.rs` (routes, body limit 15 MB on this route only), CORS already covers app origins
- Test: `crates/tessel-host/tests/media.rs`

**Interfaces:**
- Produces: `POST /api/media?token=` body = raw image bytes, `content-type` any → `200 {"file":"<sha256>.<ext>"}`; 413 over 15 MB; 415 not JPEG/PNG/WebP (magic bytes); 401 bad token. `GET /media/<sha256>.<ext>?token=` → bytes with correct `content-type`, `cache-control: private, max-age=31536000, immutable`; 401 without valid token; 404 unknown; names not matching `^[0-9a-f]{64}\.(jpg|png|webp)$` → 404 (no path traversal).
- Client helper (used by Task 8): `mediaUrl(file: string): string` and `uploadMedia(blob: Blob): Promise<string>` in `client/src/lib/host.ts`.

- [ ] **Step 1:** tests: `upload_jpeg_returns_hash_name`, `same_bytes_same_name`, `rejects_gif_and_text`, `rejects_over_15mb`, `serve_requires_token`, `traversal_names_404`.
- [ ] **Step 2:** FAIL. **Step 3:** implement (sha2 crate if not present). **Step 4:** green; add client helpers + a Vitest for `mediaUrl`. Commit "Host: media upload and serving for wallpapers".

### Task 5: Client look — theme engine, glass tiles, fonts, wallpapers (image/gradient/album art/live), parallax, quality tiers, portrait layouts

**Files:**
- Create: `client/src/lib/theme.ts` (snapshot theme → CSS vars), `client/src/lib/quality.ts`, `client/src/components/Wallpaper.svelte`, `client/src/wallpapers/{aurora,orbs,grain}.ts` (WebGL fragment shaders + tiny runner `gl.ts`), `client/src/lib/parallax.ts`
- Modify: `client/src/styles/theme.css`, `client/src/components/Tile.svelte`, `client/src/screens/Deck.svelte`, `client/src/lib/layout.ts`, `client/src/App.svelte`, `client/package.json` (`@fontsource/dm-sans`, `@fontsource/space-grotesk`, `@fontsource/jetbrains-mono`)
- Test: `client/src/lib/theme.test.ts`, `quality.test.ts`, `layout.test.ts` (extend)

**Interfaces:**
- Consumes: snapshot `theme`, `wallpaper`, `portrait`, now_playing widget data (album art data URL + palette, existing).
- Produces: `applyTheme(t: Theme, root: HTMLElement): void` sets `--accent, --radius, --gap, --font, --tile-opacity, --blur, --icon-scale` and `data-tile-style` on root; `accentFrom` = album_art uses now_playing palette, = wallpaper samples the wallpaper image (canvas average of dominant cluster) — `pickAccent(src): Promise<string>`. `layoutFor(snapshot, viewport)` now returns host portrait layout when `snapshot.portrait` exists, else transpose (unchanged). `class QualityGovernor { constructor(onTier: (t: 1|2|3) => void, mode: 'auto'|'best'|'smooth'); frame(dtMs: number): void }` — steps down after frame time > 20 ms sustained 2 s, steps up after 10 s under 14 ms (auto only). `Wallpaper.svelte` props: `wallpaper: Wallpaper`, `albumArt?: string`, `tier`. Live renderer runs at ≤ 30 fps (tier 1), 15 fps at half resolution (tier 2), single still frame (tier 3); stops when `document.hidden` or screensaver.
- Tile styles: glass (`backdrop-filter: blur(var(--blur)) saturate(1.4)`, translucent fill at `--tile-opacity`, 1px top highlight, accent glow on press), solid, outline, minimal (no fill, icon+label only). Light preset (paper) must keep text contrast ≥ 4.5:1.

- [ ] **Step 1:** tests: `applyTheme_sets_vars`, `tile_style_attr`, `quality_steps_down_on_slow_frames`, `quality_steps_up_when_fast_auto_only`, `loop_pauses_when_hidden` (renderer stub + visibilitychange), `layout_uses_host_portrait_when_present`.
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** `npx vitest run`, `npm run check`, `npm run build` green; quick visual check in a desktop browser at 1920×1200 and 1200×1920 (screenshots to `.superpowers/shots/`). Commit "Client: theme engine, glass tiles, wallpapers and quality tiers".

### Task 6: Client edit mode — grid editing, tray, pages, scope, undo

**Files:**
- Create: `client/src/lib/editgrid.ts` (pure maths), `client/src/lib/edit.ts` (op builders + send/await result), `client/src/screens/EditDeck.svelte` (or edit layer inside Deck), `client/src/components/{EditBar,Tray,PageStrip}.svelte`
- Modify: `client/src/components/TopBar.svelte` (pencil), `client/src/screens/Deck.svelte`, `client/src/lib/protocol.ts` (`edit`, `undo`, `edit_result`)
- Test: `client/src/lib/editgrid.test.ts`, `edit.test.ts`

**Interfaces:**
- Consumes: Task 3 wire ops, Task 2 snapshot (`rev`, `pages`, `scope`, `unplaced`, `portrait`), `Sheet.svelte` (Task 1).
- Produces: `cellAt(point, gridRect, grid) -> [x,y]`; `canPlace(tiles, id, pos, span, grid) -> 'ok'|'swap'|'blocked'`; `clampResize(tiles, id, pos, span, grid) -> [w,h]`; `sendEdit(op): Promise<EditResult>` (uses current `rev`; on `ok:false` shows banner text; `can_undo` drives Undo button). Orientation for ops = current viewport orientation.
- Behaviour: pencil → edit mode (cards non-interactive for actions; long-press disabled); dotted cell outlines; drag with ghost + snap; drop → `move` or `swap`; corner handle → `resize`; "+" on empty cells → opens Task 7 sheet with `{pos}`; Tray (unplaced for this orientation) drag-in → `place`; EditBar: page name, orientation badge, scope toggle (All devices ↔ Only this device → `fork_page`/`unfork_page` with confirm), grid steppers (`set_grid`), Undo/Redo, Done; PageStrip: switch page, add page (sheet asks name + device-only toggle), rename, delete (confirm).
- Haptic tick on snap (app: plugin; browser: `navigator.vibrate(5)`).

- [ ] **Step 1:** tests: `cellAt_maps_points`, `canPlace_ok_swap_blocked`, `clampResize_stops_at_neighbours_and_bounds`, `ops_carry_rev_and_orientation`, `undo_disabled_when_cannot`.
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** green + browser check (move, resize, add, tray). Commit "Client: edit mode with drag, resize, tray, pages, scope and undo".

### Task 7: Client card editor sheet — look, actions, widgets

**Files:**
- Create: `client/src/sheets/CardEditor.svelte`, `client/src/components/{IconPicker,ActionPicker,HotkeyBuilder,WidgetGallery,ColorField}.svelte`, `client/src/lib/actions.ts`
- Modify: `client/src/lib/icons.ts` (export full Lucide name list lazily for search)
- Test: `client/src/lib/actions.test.ts`

**Interfaces:**
- Consumes: `sendEdit` (`add_tile`, `update_tile`, `delete_tile`, `unplace`), `uploadMedia`/`mediaUrl` (Task 4) for card images, `Sheet.svelte` size `form`.
- Produces: `actionToToml(a: ActionDraft): unknown` / `actionFromToml(v): ActionDraft` round-trip for every action kind (`hotkey, text, launch {path,args}, url, media, power, multi` (read-only display if present), `folder, back, profile, open_screen`); `hotkeyString(chips: string[]) -> "ctrl+shift+b"`.
- UI: tabs *Look* (label, IconPicker with search over all Lucide icons and recent icons, bg/fg colour, card image upload, glass toggle, per-card accent), *Actions* (tap/long/double/hold each: None or action form; power restart/shutdown only selectable for hold), *Widget* (WidgetGallery with live previews + options: flip clock seconds/24h, visualizer style, gauge metric, timer minutes). Footer: Delete (confirm), Remove from this layout, Save. New-card flow from "+" starts at a chooser: Button / Widget.

- [ ] **Step 1:** tests: `action_roundtrip_all_kinds`, `power_shutdown_only_on_hold`, `hotkey_string_order` (`ctrl,alt,shift,win,key`).
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** green + browser check. Commit "Client: card editor with icons, actions, hotkeys and widget gallery".

### Task 8: Client Customise sheet — presets, theme controls, wallpaper studio

**Files:**
- Create: `client/src/sheets/Customise.svelte`, `client/src/components/{PresetCard,WallpaperPicker,Slider}.svelte`
- Modify: `client/src/components/TopBar.svelte` (palette button)
- Test: `client/src/lib/customise.test.ts` (patch building)

**Interfaces:**
- Consumes: `set_theme`, `set_wallpaper` ops; `uploadMedia`; `applyTheme` for instant local preview; presets list mirrored client-side as names only (values come back in the snapshot).
- Produces: `themePatch(field, value)`, `wallpaperPatch(...)` builders; scope switch (All devices / This device; wallpaper also: This page) and orientation switch (Both / Landscape / Portrait).
- UI (`wide` sheet): Presets row of live mini-deck thumbnails; Accent (swatches + custom hex + From wallpaper / From album art); Cards (style segmented, opacity, blur, radius, gap, labels toggle, icon size); Font (four bundled, shown in their own face); Wallpaper studio (None / Color / Gradient builder (2–3 stops + angle) / Photo from gallery (file input `accept="image/*"`) / Live: Aurora, Orbs, Grain / Album art; dim, blur, saturation sliders; parallax toggle); Performance (Auto / Best looks / Smooth, stored in `localStorage['tessel.quality']`). Slider changes preview instantly and send one op on release (debounced 300 ms).

- [ ] **Step 1:** tests: `preset_tap_sends_preset_only`, `slider_release_sends_single_patch`, `wallpaper_scope_page_includes_profile`.
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** green + browser check. Commit "Client: Customise sheet with presets, theme and wallpaper studio".

### Task 10: System gauges — GPU on Home, top processes, Processes sheet, End task

**Files:**
- Modify: `crates/tessel-host/src/widgets/gauges.rs` (top processes, GPU details), `crates/tessel-host/src/defaults.rs` (GPU gauge on new installs), `crates/tessel-host/src/protocol.rs` (`ClientMsg::Kill { pid }`, `ClientMsg::Processes { open: bool, sort }`, `ServerMsg::Processes { rows }`)
- Create: `crates/tessel-host/src/procs.rs` (process sampling, per-process GPU via PDH "GPU Engine" counters, kill with protection list)
- Modify: `client/src/widgets/Gauge.svelte`; Create: `client/src/sheets/Processes.svelte`
- Test: `crates/tessel-host/tests/procs.rs`, `client/src/lib/procs.test.ts`

**Interfaces:**
- Produces: gauge widget data gains `top: Array<{name: string, pid: number, value: number}>` (3) and for gpu metrics `gpu: {name, vram_used_mb, vram_total_mb, temp_c}`; `procs::protected(name: &str, pid: u32) -> bool` (PIDs 0, 4; System, smss.exe, csrss.exe, wininit.exe, winlogon.exe, services.exe, lsass.exe, svchost.exe, dwm.exe, tessel.exe — case-insensitive); `procs::kill(pid) -> Result<(), KillError { Protected, NotFound, AccessDenied, Other(String) }>`; process rows `{pid, name, cpu, ram_mb, gpu}` sent every 1 s only while a Processes sheet is open for that session.
- Kill replies via existing banner (`info` "Ended chrome.exe (1234)" / `error` with reason).

- [ ] **Step 1:** tests: `protected_names_and_pids` (incl. case variants), `kill_unknown_pid_not_found`, `kill_spawned_child_works` (spawn `ping -n 30 127.0.0.1`, kill it by PID, it exits), `top3_sorted_desc`, `gpu_counter_parse` (PDH instance name `pid_1234_luid_..._engtype_3D` → pid 1234, summed per pid), client `top_line_format` (`chrome.exe · 38%`).
- [ ] **Step 2:** FAIL. **Step 3:** implement; card shows top line; tap gauge (not in edit mode) opens Processes sheet (`wide`), rows sortable, HoldRing End task. **Step 4:** green; screenshot. Commit "Gauges: GPU on Home, top processes, Processes sheet with End task".

### Task 11: PC settings window — editor in the PC browser

**Files:**
- Modify: `crates/tessel-host/src/server.rs` (loopback: `/settings`, `/settings/assets/*`, `/ws-local`), `crates/tessel-host/src/tray.rs` (Settings… item opens browser), `crates/tessel-host/src/app.rs`/`ws.rs` (session "as device", viewport store), `crates/tessel-host/src/devices.rs` (`last_viewport` per device), `protocol.rs` (`ClientMsg::AsDevice { name: Option<String> }`, `ClientMsg::Viewport { w, h, dpr }`, snapshot `devices: Vec<{name, viewport}>` for the PC editor only)
- Create: `client/src/screens/DesktopEditor.svelte`, `client/src/lib/desktop.ts`
- Modify: `client/src/App.svelte` (route `/settings` → desktop editor), `EditDeck`/sheets for mouse + keyboard
- Test: `crates/tessel-host/tests/settings.rs`, `client/src/lib/desktop.test.ts`

**Interfaces:**
- Consumes: Task 6 `EditDeck` + edit ops, Task 7 `CardEditor`, Task 8 `Customise`.
- Produces: loopback `/ws-local` accepts only loopback peers with the Host/Origin guard (Origin `http://127.0.0.1:7421` or none); sessions there never execute presses or kills from tiles (kill from the Processes sheet is allowed); `as_device` switches which device's view/scope the session builds and edits (`None` = shared, no device layer); history device id `pc-editor`. `previewSize(viewport | undefined, orientation) -> {w, h}` (default 1920×1200 landscape).

- [ ] **Step 1:** tests: `settings_page_served_on_loopback_only`, `ws_local_rejects_foreign_origin`, `as_device_switches_scope_and_pages`, `pc_editor_press_never_fires`, `viewport_persisted_per_device_name`, client `preview_size_defaults_and_orientation`, `keyboard_shortcuts_map_to_ops`.
- [ ] **Step 2:** FAIL. **Step 3:** implement (tray item opens `http://127.0.0.1:7421/settings` via `ShellExecuteW`). **Step 4:** green; screenshots of the PC editor with device picker. Commit "PC settings window: edit any device from the PC browser".

**Execution order:** Tasks 1–8, then 10, 11, then 9 (device verification covers everything).

### Task 12: Dot-matrix clock and timer

**Files:**
- Create: `client/src/widgets/DotMatrix.ts` (5×7 glyph table + canvas renderer), `client/src/widgets/DotClock.svelte`, `client/src/widgets/DotTimer.svelte`
- Modify: `crates/tessel-core/src/config.rs` (`WidgetKind::Clock { style: ClockStyle (dot_matrix default | flip), seconds, h24, date }`, `flip_clock` accepted as alias → `Clock { style: Flip }`; `Timer { minutes, mode: countdown|stopwatch }`), `crates/tessel-host/src/defaults.rs` (new installs use clock dot_matrix), `crates/tessel-host/src/widgets/timer.rs` (stopwatch + presets), `client/src/widgets/` slot mapping, `client/src/screens/Screensaver.svelte` (dot clock), card editor widget options (style, presets)
- Test: core `flip_clock_alias_loads`, `clock_default_is_dot_matrix`; host timer `stopwatch_counts_up`, `preset_sets_minutes`; client `glyphs_cover_digits_colon_letters`, `redraw_only_on_change`

- [ ] Step 1: failing tests. Step 2: FAIL. Step 3: implement (canvas, dot pitch from tile size, lit = accent with glow, unlit = 8% text colour; dot-by-dot ease-out transition ≤ 250 ms; finish = haptic `finish` + dots flash). Step 4: green + screenshots (landscape/portrait, 3 presets). Commit "Dot-matrix clock and timer".

**Execution order (updated):** 1–8, 10, 11, 12, then 9.

### Task 9: On-device verification and polish (Tab A8)

**Files:** whatever fixes the device run requires; `docs/superpowers/2026-12-08-tessel-editor-handoff.md`.

- [ ] **Step 1:** rebuild host (`cargo build --release`), restart `tessel.exe`; `scripts/android.sh`.
- [ ] **Step 2:** on the tablet via adb (input taps/swipes + screenshots + CDP on port 9333): scan overlay + Cancel; Settings → Unpair → re-pair; edit mode move/resize/add/delete in landscape and portrait; device-only fork; each preset; photo wallpaper upload (push a test image to the device gallery with `adb push` + media scan); live wallpapers at tier 1 with measured fps (CDP `requestAnimationFrame` sampler) ≥ 55 avg, else confirm tier step-down works; album-art mode with music playing.
- [ ] **Step 3:** fix what breaks (each fix with a test where practical), re-run all suites. Commit fixes. Write the handoff doc (what changed, how to use, decisions, known issues). Commit.
