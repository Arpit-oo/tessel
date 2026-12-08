# Tessel — In-app editor, wallpapers, ricing (design)

Date: 2026-12-08 · Status: draft for approval · Builds on: `2026-12-07-tessel-mvp-design.md`, M2a (`plans/2026-12-08-tessel-m2.md`) · Branch: `tessel-m2`

## 1. Intent

Arpit wants **complete control** of the deck from the tablet itself, and it must look "cool as fuck". Today every change means editing TOML on the PC and the only theming is accent/radius/gap/font. After this work the user can, on the device:

- move cards, resize them, add their own cards, delete cards;
- lay out **landscape and portrait separately**;
- choose whether an edit applies to **all devices (shared) or only this device**;
- set their own **wallpaper** (from the gallery, or a live one), per device and per orientation;
- rice the look: theme presets, tile styles, glass, fonts, colours — all from the app.

Also fixes three M2a issues: no viewfinder/Cancel while scanning a QR, no way to switch PC/unpair, pairing-code boxes left-aligned.

## 2. Decided by Arpit (2026-12-08)

- Layouts are **shared by default (A)**, and the user can make any page **device-only (B)**. "I just want the user to have complete control."
- Landscape and portrait are **separate layouts**.
- Wallpaper per device (A/B): each device can have its own.

## 3. Goals / non-goals / anti-goals

Goals: everything in §1, edits persisted to the PC config so it stays the single source of truth; TOML stays hand-editable and AI-friendly.

Non-goals (this round): desktop editor, theme/profile sharing or marketplace, iOS, context-rule (app→profile) editing UI, per-tile scripting/plugins.

Anti-goals:
- An edit that corrupts a profile file or silently drops hand-written content/comments.
- A card firing its action while the user is editing.
- Entering edit mode by accident during normal use.
- Wallpaper or effects that make the deck stutter (target 60 fps on the Tab A8) or kill the battery when idle.

## 4. Approaches (how edits are persisted)

1. **Host applies edit operations to the TOML (chosen).** The app sends small ops ("move tile X to 2,1", "set wallpaper") over the existing WebSocket; the host edits the file format-preservingly (`toml_edit`), validates with `tessel-core`, writes atomically, and the existing hot-reload pushes the new snapshot. One source of truth, comments survive, works for every device at once.
2. App sends the whole profile, host re-serialises TOML. Simple, but wipes comments and hand formatting — breaks "hand-editable, AI-friendly".
3. Separate JSON overlay file for app edits layered over TOML. Two sources of truth; confusing for the user and for AI tools.

Arpit handed over the how; builder's pick is 1.

## 5. Config model changes (TOML stays the source of truth)

### 5.1 Stable tile ids
Tiles gain an optional `id = "build"`. Ids are unique within a profile (incl. folders). The editor assigns one (slug of the label, else `t1`, `t2`…) the first time it touches a tile that lacks one. Snapshot/press ids use `id` when present, else the current position-based id (back-compat).

### 5.2 Landscape + portrait layouts
- Existing `grid` + `[[tile]]` = the **landscape** layout (unchanged files keep working).
- New optional `[portrait]` table: `grid = {cols, rows}` and `place = [{ id, pos, span }]`. Tiles are defined once (label, icon, actions, widget); portrait only overrides **where** they sit.
- No `[portrait]` → current behaviour (wide grid transposed on a portrait screen).
- First portrait edit: host seeds `[portrait]` from the transposed layout, then applies the edit.
- **Not placed tray, both orientations (builder call):** landscape `pos` becomes optional (absent = not placed in landscape); portrait placements are optional per tile. Unplaced cards sit in the editor's "Not placed" tray for that orientation and are dragged in from there.
- Adding a card places it in the current orientation, and in the first free cell of the other orientation (tray if full).
- **Delete** removes the card everywhere (with confirm). **"Remove from this layout"** only unplaces it (to the tray).
- **Shrinking the grid** sends cards that no longer fit to the tray; nothing is deleted.
- Folders get the same `[portrait]` option.

### 5.3 Shared vs device-only pages
- Shared pages: `profiles/<name>.toml` (as today).
- Device-only copy: `devices/<device-id>/profiles/<name>.toml`. When it exists, that device sees it instead of the shared one. Same schema.
- Editor toggle per page: **"All devices" / "Only this tablet"**. Switching to device-only copies the shared file; "Back to shared" deletes the copy (with confirm). Device-only *new* pages are allowed (exist only in the device folder).
- **Device key (builder call):** per-device config is keyed by the device **name** (as the existing `[devices.<name>]` table already is), e.g. `[devices."Tab A8"]` and `devices/Tab A8/profiles/`. Human-readable, AI-friendly, and it survives re-pairing: pairing again with the same name reclaims the setup. Renaming the device in Settings moves its sections and folder. Unpair revokes the token only; the device's config is kept.

### 5.4 Theme and wallpaper
`tessel.toml` `[theme]` grows (all optional, defaults = today's look):

```toml
[theme]
preset = "ember"            # starting point; explicit keys below override it
accent = "#7c5cff"
accent_from = "manual"      # manual | wallpaper | album_art
radius = 18
gap = 10
font = "Plus Jakarta Sans"  # one of the bundled fonts
tile_style = "glass"        # glass | solid | outline | minimal
tile_opacity = 0.55
blur = 24                   # backdrop blur px for glass
labels = true
icon_scale = 1.0
idle_minutes = 5

[wallpaper]                 # global default
kind = "live"               # none | color | gradient | image | live | album_art
live = "aurora"             # aurora | grain | orbs (built-in, GPU-light)
dim = 0.35
blur = 0
saturation = 1.0
parallax = true             # tilt parallax via device orientation
```

Per device, per orientation overrides (any subset of keys):

```toml
[devices.<device-id>.theme]          # optional partial theme override
[devices.<device-id>.wallpaper.landscape]
kind = "image"
image = "a3f9…e1.jpg"                # file in %APPDATA%\Tessel\wallpapers\
[devices.<device-id>.wallpaper.portrait]
kind = "album_art"
```

**Resolution, most specific wins (builder call):** page wallpaper (+orientation) → device+orientation → device → global+orientation → global. The global `[wallpaper]` may also have `.landscape` / `.portrait` sub-tables. Each layer only overrides the keys it sets.

**Presets (builder call):** each scope layer is "its preset's values, then its explicit keys". Layers apply global → device, so a device preset beats global explicit keys. Tapping a preset in Customise clears the explicit theme keys at that scope, so the preset applies fully; later tweaks are written as explicit keys on top.

Presets (original names, each a full theme + default wallpaper): **Ember** (current warm), **Midnight** (cool blue-black), **Synth** (neon magenta/cyan, glow), **Paper** (light, ink accents), **Moss** (deep green), **Mono** (pure greys, outline tiles). Presets are data in the host (also documented in the JSON Schema), so TOML can reference them.

Per-card look (in `style`): `bg`, `fg`, plus new `image` (uploaded picture as the card background), `glass = bool`, `accent` (per-card accent for glow/ring).

### 5.5 Media files
Uploads (`POST /api/media`, token required, ≤ 15 MB, JPEG/PNG/WebP checked by magic bytes) are stored as `%APPDATA%\Tessel\wallpapers\<sha256>.<ext>` and served at `GET /media/<sha256>.<ext>?token=…`. Unreferenced files are kept (cheap; a later cleanup command can prune).

## 6. Edit protocol

- WS message `{ t: "edit", rev, op }`; host answers `{ t: "edit_ok", rev }` or `{ t: "edit_err", msg }`. `rev` = the per-file revision the client last saw (in the snapshot); a stale rev is rejected and the client re-renders from the new snapshot (another device edited).
- Ops: `move {id, pos}`, `resize {id, span}`, `swap {a, b}`, `add_tile {tile, pos, span}`, `update_tile {id, patch}`, `delete_tile {id}`, `set_grid {cols, rows}`, `add_page {name}`, `rename_page`, `delete_page`, `fork_page` (device-only), `unfork_page`, `set_theme {patch, scope: global|device}`, `set_wallpaper {orientation?, patch, scope}`. Each op carries `profile`, `orientation` (landscape|portrait) and, where relevant, `folder` path.
- Host: apply with `toml_edit` → validate whole config with `tessel-core` → on failure reject with the message, file untouched → write `*.tmp` + rename → keep the previous version in `%APPDATA%\Tessel\history\<file>\<timestamp>.toml` (last 50) → hot reload pushes snapshots to all devices.
- **Undo (builder call):** per device, own edits only. Each history entry records device, op, and the file content before and after (multi-file ops such as fork/unfork/add/delete page record every file they touch as one entry). Undo restores this device's latest entry only if the files still match its "after" state; if another device or a hand edit changed them since, the deck says "Changed elsewhere — can't undo". Redo is per session on the client: it re-sends the undone op and may fail the same way.

## 7. Editor UX (tablet-first, big touch targets)

- **Enter:** pencil button in the top bar (only way; no long-press shortcut, per anti-goal). Exit: **Done**. While editing, no card fires actions.
- **Grid in edit mode:** faint dotted cell outlines; cards lift with a soft shadow and gentle settle animation (ease-out, no bounce). Header shows page name, orientation badge (Landscape/Portrait), scope toggle (All devices / Only this tablet), Undo, grid size steppers.
- **Move:** drag a card; it snaps to cells with a ghost preview; dropping on an occupied spot swaps (same size) or is refused with a shake-free red outline (different size).
- **Resize:** drag the corner handle; clamps to free space and grid bounds.
- **Add:** every empty cell shows a "+". Tap → **big sheet** (`max-w-4xl w-[85vw]`, p-6+, per Arpit's UI rule) with two tabs: *Button* and *Widget gallery* (live previews of clock, now playing, visualizer, volume, gauge, timer).
- **Edit a card:** tap it → big sheet: *Look* (label, icon search over all Lucide icons, colours, card image, glass), *Actions* (tap / long / double / hold — each picks an action: hotkey via a key-chip builder, type text, launch app, open URL, media, power, go to page/folder, open Agents; power shutdown/restart forced onto hold), *Widget options*, Delete.
- **Pages:** page switcher strip in edit mode: add, rename, delete, reorder later.
- **Theme & wallpaper:** "Customise" sheet (palette icon in top bar, also usable outside edit mode): presets as live thumbnail cards, accent picker + "from wallpaper" / "from album art", tile style, opacity, blur, radius, gap, font, labels, icon size; Wallpaper section: gallery pick (image), live styles, gradient builder, album-art mode, dim/blur/saturation sliders, parallax toggle, per-orientation and scope (all devices / this tablet). Changes preview instantly; saved on release of a control (debounced).
- **Settings sheet** (gear): device name, connected PC, haptics on/off, **Switch PC**, **Unpair** (host revokes this token), app version.

## 8. Look ("cool as fuck")

- Glass cards over the wallpaper: `backdrop-filter: blur()` + subtle inner highlight + 1px light edge; accent glow on press.
- Live wallpapers (WebGL fragment shaders, 30 fps cap, paused when hidden/screensaver, falls back to static gradient if WebGL is slow): **Aurora** (flowing accent-tinted bands), **Orbs** (slow blurred colour blobs), **Grain** (animated film grain over a gradient).
- **Album-art mode:** blurred, slowly drifting current album art as the wallpaper; accent follows the art palette (palette already extracted for now_playing).
- Tilt parallax (a few px) on wallpaper when `parallax = true`.
- Must hold 60 fps on the Tab A8; the builder measures it on device.
- **Quality tiers (builder call):** the client measures frame time; if it can't hold 60 fps it steps down automatically — (1) full: live shader + glass blur; (2) shader at half resolution and 15 fps, blur halved; (3) wallpaper frozen to a still frame behind full glass. A "Performance" choice in Customise (Auto / Best looks / Smooth) overrides it.

## 9. QR scan, pairing, settings fixes

- Scan uses the plugin's windowed mode (camera behind a transparent WebView) with our own overlay: dimmed surround, rounded viewfinder with animated corners, hint text, big **Cancel** (calls the plugin's cancel). Back button also cancels.
- Pairing-code boxes centred with the rest of the form.
- Switch PC / Unpair in the Settings sheet (§7).

## 10. Testing

- `tessel-core`: ids, portrait placements, device-only resolution, theme/wallpaper resolution, presets, validation.
- Host: every edit op on fixture TOML incl. comment preservation, stale-rev rejection, invalid edit leaves file untouched, history/undo, upload limits and type checks, media served only with token.
- Client: Vitest for drag/snap/swap/resize maths, op building, theme resolution.
- On device (Tab A8 over adb): edit flows, 60 fps with live wallpaper, scan overlay, switch PC/unpair; screenshots.

## 11. Left to the builder

Exact op JSON shape, `toml_edit` details, shader code, preset colour values, icon-search implementation, history file naming, how the client measures fps, module layout.

## 12. PC settings window (added by Arpit 2026-12-08: "I should change it from the laptop")

- Tray gets **Settings…** (first item): opens the default browser at `http://127.0.0.1:7421/settings`.
- The loopback listener serves the same client there, plus a loopback WebSocket. No pairing: the loopback listener only accepts local connections and keeps its Host/Origin (DNS-rebinding) guard. Any local process of the same user could use it — acceptable, the same user can already edit the TOML.
- Desktop editor layout: left sidebar (device picker: **All devices (shared)** + each paired device by name; page list), centre a **device-shaped preview** (that device's last reported screen size, default 16:10), landscape/portrait switch, fit-to-window zoom; the card editor and Customise open as big side panels/sheets.
- The PC session acts **as the picked device** (`as_device` message; "All devices" = no device layer), so device-only pages, device theme and device wallpaper show and edit correctly. Its edits use the same ops and history (history device = `pc-editor`).
- Mouse/keyboard: drag to move, corner to resize, double-click or right-click to edit a card, Delete (with confirm), Ctrl+Z / Ctrl+Shift+Z.
- Presses never fire from the PC editor. Widgets are live (real clock, now playing, gauges).
- Devices report their viewport (`viewport {w, h, dpr}`) on connect/resize; the host keeps the last one per device name (in `devices.toml`) for the preview frame.

## 13. System gauges: GPU + "who's hogging it" (added by Arpit 2026-12-08)

- New installs get a **GPU %** gauge on Home next to CPU and RAM; existing configs are not rewritten; the widget gallery lists CPU, RAM, GPU, GPU temp, network.
- Gauge data adds `top: [{name, pid, value}]` (top 3 for that metric): CPU = per-process CPU %, RAM = per-process memory, GPU = per-process GPU % from Windows "GPU Engine" performance counters (works on any vendor; NVML as fallback). GPU data also carries the card name, VRAM used/total and temperature.
- The card shows the top process under the gauge: `chrome.exe · 38%` (PID in small type).
- Tapping a gauge (outside edit mode) opens a big **Processes** sheet: top 8 by that metric, columns name, PID, CPU %, RAM, GPU %, sortable, updates every second. Each row has a **hold-to-confirm End task**.
- End task (`kill {pid}`) is refused for PIDs 0 and 4, core Windows processes (System, smss, csrss, wininit, winlogon, services, lsass, svchost, dwm, explorer is allowed), and Tessel itself; access-denied (elevated/other user) is shown as a banner. Only paired devices (and the PC editor) can send it; every kill is logged.

## 14. Dot-matrix clock + timer (added by Arpit 2026-12-08: "flip clock doesn't look that good — go for a dot matrix clock, add a timer")

- The clock widget gets `style = "dot_matrix" | "flip"`; **dot_matrix is the new default** (new installs and the screensaver); flip stays as a choice in the card editor and TOML (existing `flip_clock` tiles keep working; `kind = "clock"` is the new name, `flip_clock` an alias).
- Dot matrix look: LED/LCD dot grid (5×7 glyphs), lit dots in the accent (or `text`) colour with a soft glow, unlit dots faintly visible; seconds as a thin dot bar or optional digits; date line optional; digit changes animate dot-by-dot (short ease-out fade, no bounce). Rendered on a canvas, redrawn only when a digit changes.
- Timer: the existing `timer` widget is restyled in the same dot-matrix look, and gains **countdown presets (1/5/10/25 min + custom)** and a **stopwatch mode**; tap = start/pause, long-press = reset; finish = vibration + flashing dots. The clock card can also flip to a timer view with a swipe-free toggle button (small icon), so one card does both.
