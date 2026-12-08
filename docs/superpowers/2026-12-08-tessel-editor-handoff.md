# Tessel editor — Handoff (2026-12-08)

Arpit, this covers everything built on branch `tessel-m2` for the in-app editor milestone.
Spec: `specs/2026-12-08-tessel-editor-design.md`. Plan: `plans/` (tessel-editor). Tasks 1–12 are
done and each was reviewed. Task 9 tested it all on your Galaxy Tab A8 (SM-X205, Android 14,
WebView 158) and fixed what broke (commit `d6f879b`).

## What's new

- **Edit the deck on the tablet.** Move, resize, add, delete and edit cards. Undo and redo work.
  Landscape and portrait have separate layouts.
- **Edit from the PC.** The tray has a **Settings…** item. It opens `http://127.0.0.1:7421/settings`
  in your browser: the same editor with mouse and keyboard, for any paired device. Changes show on
  the tablet live.
- **Shared or device-only pages.** A page can be shared by every device, or copied for this tablet
  only.
- **Look.** There are 6 theme presets (Ember, Midnight, Synth, Paper, Moss, Mono), plus an accent
  colour, which can also be taken from the album art.
- **Wallpapers:** colour, gradient, your own photo, live shaders (Aurora, Orbs, Grain), or album
  art. Each can be set for all devices or just this one.
- **Quality governor.** Auto steps the look down on a slow GPU and back up when it's smooth. There
  are also *Best looks* and *Smooth* modes.
- **Dot-matrix clock** (replaces the flip clock), with a timer view: 1/5/10/25 min presets and a
  stopwatch. The screensaver uses the dot matrix too.
- **Gauges.**
  - CPU, RAM and **GPU** gauges, each with a "who's hogging it" line (top process and PID).
  - Tap a gauge to open the **Processes** sheet: a sortable CPU/RAM/GPU table, GPU model, VRAM and
    temperature.
  - **Hold End task** to kill a process. Protected system processes can't be ended.
- **Pairing and settings.**
  - The QR scan overlay now shows a live camera behind the frame, and Cancel and Back both work.
  - The Settings sheet has an Unpair button.
  - USB pairing works with a code.

## How to use it

### Tablet

- **Edit mode:** tap the pencil (top right). Then:
  - **Drag** a card to move it.
  - **Drag the corner handle** to resize.
  - **Tap a card** to open its editor (label, icon, colours, picture, actions, widget options).
  - **+** adds a card or page. **Undo** is in the bar. **Done** leaves edit mode.
- **Page menu (in edit mode):**
  - "Make a copy for this tablet" makes a device-only page.
  - "Use the shared page" goes back to the shared one.
  - A delete asks "Delete for all devices" when the page is shared.
- **Customise:** tap the palette.
  - *Look applies to*: All devices / This device.
  - Pick a preset, an accent (or "From album art") and a wallpaper (Photo opens the Android
    picker).
  - Performance: Auto / Best looks / Smooth. This is stored per tablet.
  - Hold the preview to peek at the deck.
- **Clock card:** tap the small timer icon (top right of the card) to switch to the timer. Pick
  1/5/10/25 m, or the stopwatch.
- **Gauge card:** tap it for Processes. To end a task, hold its button until the ring fills.
- **Back button:** closes the top sheet. With no sheet open, it leaves the app as normal.
- **Agents:** the robot button opens permission requests. **Hold to allow**, or tap Deny.
- **Settings (gear):** device name, connection, and Unpair. To re-pair, use the QR, or USB with
  the code from the PC tray item *Pair a device*.

### PC (tray → Settings…)

- The left column shows **Editing for**: *All devices* (shared pages and look) or one device. Pick
  a device to see its exact screen size and its device-only pages.
- **Editing:**
  - Drag to move. Drag the corner to resize.
  - **Double-click** a card to edit it. **Del** deletes. **Ctrl+Z** undoes; **Ctrl+Y** or **Ctrl+Shift+Z** redoes.
  - Landscape/Portrait and All devices/Only <device> toggles sit in the top bar. So do the
    column and row counts.
- **Processes** (bottom left): the same table as the tablet, with hold-to-End.
- The page only listens on loopback (127.0.0.1), so nobody else on the LAN can open it.

## Security (read this before pairing anything)

**Pairing a device now gives it full control of your PC.** Treat it like handing over your
keyboard.

- With the editor, a paired device can set any card to launch a program, type text or press a
  hotkey, and then press that card. That is the same as running any command as you. (In M1 a device
  could only press cards you had written.)
- Every paired device gets every card's actions in its snapshot, including text a card types. Don't
  put passwords in "Type text" cards.
- The connection is plain HTTP on the Wi-Fi. The device's key is sent in the open (in the web
  address), so anyone who can watch your Wi-Fi traffic could copy it and get the same control.
- So:
  - Only pair your own devices. Don't pair a tablet that other people use unsupervised.
  - Only use Wi-Fi mode on a network you trust (your home Wi-Fi, not public or office Wi-Fi).
  - **USB mode** (`adb reverse`) keeps the tablet's traffic off the Wi-Fi entirely.
  - **Unpair** in the tablet's Settings removes its access at once. For a lost device, delete its
    entry in `devices.toml`.
- The PC editor (`127.0.0.1:7421`) can't be reached from other machines, but any program running
  on this PC can use it.
- Encrypted connections with a pinned certificate (TLS pinning) are planned for **M2c**.

## Where config lives (`%APPDATA%\Tessel`)

| Path | What |
| --- | --- |
| `tessel.toml` | Global settings, theme/wallpaper (global and `[devices.<name>.*]`), context rules |
| `profiles/*.toml` | Shared pages (`[[tile]]` with `id`, `pos`, `size`, `widget`/`on`, optional `[portrait]`) |
| `devices/<name>/profiles/*.toml` | Device-only page copies |
| `wallpapers/` | Uploaded photos (`<sha256>.jpg/png/webp`) |
| `history/` | Undo entries, one JSON file per edit |
| `devices.toml` | Paired devices (token hashes) and the screen size each one reported |
| `timers.toml` | Running timers/stopwatches |

Edits go through the host with `toml_edit`, so your comments and ordering survive. Hand edits still
work; the deck reloads on save. Your config before Task 9 is backed up at
`%APPDATA%\Tessel.bak-task9`.

### What Task 9 changed in your config

I compared your live folder against the backup. These are all the differences:

- **`profiles/home.toml`:**
  - The flip clock is now the dot-matrix clock. Its widget line reads
    `{ date = false, h24 = true, kind = "clock", seconds = false, style = "dot_matrix" }`, so it is
    still 24 h with no seconds.
  - All 10 Home cards got a stable `id`: `t1` (clock), `t2` (now playing), `t3` (volume),
    `agents`, `apps`, `coding`, `media`, `lock`, `sleep`, `shutdown`. The editor adds an id the
    first time it touches a page's cards, and timers and clock faces use it.
  - No position or size changed.
  - A portrait test briefly added a `[portrait]` table. I removed it, so portrait follows the
    landscape layout again. The file from before that removal is at
    `%APPDATA%\home.toml.bak-task9-fix1`.
- **`profiles/coding.toml`:** a new **GPU gauge** card (`id = "t1"`, `pos = [3, 2]`, that is
  column 4, row 3) under your CPU/RAM gauges.
  - You asked for it "next to CPU/RAM on Home", but your Home has no CPU/RAM gauges: they are on
    Coding.
  - Move it from the editor if you want it on Home.
- **`tessel.toml`:** unchanged. Test theme and wallpaper changes were removed.
- **`devices.toml`:**
  - SM-X205 was unpaired and re-paired as a test, so it has a new id and token hash.
  - The tablet's reported screen size was added (`[viewports.SM-X205]`).
  - The "Android tablet" entry was already there before Task 9.
- **`history/`:** new, holding the undo entries.
  - The clock and gauge edits came from the PC editor.
  - The tablet's own entries are test moves. They were all put back, but pressing Undo in the
    tablet's edit mode replays them one step at a time. Delete the `history` folder if you'd
    rather start clean.

## Decisions made during the build (review and override if wrong)

- Device name is read-only in Settings. Rename (moving `[devices.X]` sections) is deferred.
- A device preset also brings its default wallpaper. Layering order:
  global preset → global → device preset → device → page.
- A preset "applies fully": it replaces that scope's wallpaper, with an Undo toast.
- There is one global `rev`. An edit is refused ("Changed elsewhere — try again") if any config file
  changed meanwhile.
- Deleting a shared page removes it for all devices, and the confirm says so. A device-only page
  offers "Back to shared version".
- History is keyed by device id, so re-pairing starts a fresh undo history. A refused undo drops
  its entry, so Undo never gets stuck.
- Odd device names are percent-encoded for folder names.
- Tier 3 (wallpaper frozen) sticks until the mode or wallpaper changes, or the app reloads. This
  saves battery.
- Gauges send the top process keyed by metric. GPU per process comes from Windows PDH counters;
  the GPU total comes from NVML.
- The PC editor uses the theme of the device being viewed (what you see is what you get).
  Performance mode doesn't apply on the PC.
- Clock timer views are keyed by card id, and the old `flip_clock` widget kind is still accepted.
- **Task 9 decisions:**
  - While a card is dragged or resized on the tablet, glass blur is off. The blur returns on drop.
  - The now-playing progress bar and the gauge arcs step once a second instead of gliding.
  - Config writes put `kind` first in widget and wallpaper tables.

## Measured on the Tab A8 (after fixes)

| Scene | fps |
| --- | --- |
| Presets (all 6), deck idle | 57–60 |
| Photo wallpaper (tier 1) | 57 |
| Live: Aurora / Orbs / Grain (Best looks) | 57 / 57.8 / 56.4 |
| Album-art mode with music playing | ~55 (was 28) |
| Coding page (3 gauges, clock timer, visualizer) | ~53 (was 31) |
| Edit-mode drag | 48–54 (was ~25) |
| No wallpaper, backdrop drift frozen (Smooth / tier 2) | 59.4, no stalls |
| No wallpaper, backdrop drifting (Best looks / tier 1, portrait) | ~29 |

On this GPU, every repaint re-blurs all the glass, so anything that updates costs a frame. The dot
clock redraws once a second and costs one long frame (~50 ms) each time. You can't see it on a
static deck. Auto now ignores those lone frames when deciding to step back up.

The slow-drifting glow behind the default (no wallpaper) backdrop is the expensive case: while it
moves, every frame re-blurs the glass (~29 fps). Auto freezes it after 2 s of slow frames, and
when it unfreezes it carries on from the same spot rather than jumping back to the start.

## Known issues / deferred (none blocking)

**Tablet UI**
- Portrait edit bar wraps **Done** onto its own row.
- Preset preview cards show plain "12:45" digits, not the dot matrix.
- Esc (hardware keyboard) closes sheets; on the tablet's soft keyboard use Back to hide the
  keyboard.
- Settings shows "This device" as the name for older pairings that never reported a model.
- `devices.toml` still lists an older "Android tablet" pairing (from before Task 9) next to SM-X205. Its token is unused
  now, so remove it if you like.
- Unforking a page leaves an empty `devices/<name>/profiles` folder.
- Paper: the volume % can read low-contrast near 100 %.
- Customise:
  - Typing a hex accent can be overwritten by an incoming snapshot.
  - A failed undo shows twice.
  - A vertical mouse drag on a slider jumps it.
  - The preset preview forces a 155° gradient angle.
  - An upload network failure shows the raw "Failed to fetch".
- Edit mode:
  - It survives Unpair→re-pair, and a trip to Agents and back.
  - Redo carries across pages.
  - Page ops don't wait for an in-flight drag.
  - The resize handle can overlap a neighbour when the theme gap is under 10 px.
- Actions editor:
  - Shifted punctuation records as the shifted key.
  - Editing the same card's triggers from two devices at once can revert one side.

**Host**
- Gauges:
  - Sampling every second does a full process refresh and a GPU Engine wildcard query. Host CPU
    and memory over hours have not been measured.
  - The GPU total is NVML only, so it shows `–` on AMD/Intel.
  - GPU counters are probed once (restart the host after a driver change).
- Uploads:
  - No `nosniff` header.
  - An aborted upload reports 413 instead of 400.
  - Two simultaneous identical uploads can race on the temp file.
- Config:
  - Theme values (font, blur, colours) are only partly validated.
  - Wallpaper/picture names aren't shape-checked at load.
  - Multi-file edits aren't atomic as a set.

**Rendering**
- Auto quality keeps re-trying the better look (by design). After 10 s of smooth frames it steps
  up a tier; if that stutters for 2 s it steps back down, and doubles the wait before the next try
  (20 s, 40 s … up to 160 s). So a tablet right at the edge shows a short stutter now and then.
  Pick *Smooth* or *Best looks* to stop it.
- No WebGL context-loss recovery for live wallpapers. The app falls back to the still image until
  reload.

Full lists: `.superpowers/sdd/2026-12-08-tessel-editor/task-*-review.md` and `progress.md`.

## Rebuild / reinstall

- **Host:** `npm --prefix client run build`, then `cargo build --release`. Run
  `target\release\tessel.exe` (the tray icon appears). The client is embedded in the host, so build
  the client first.
- **Tablet:** `bash scripts/android.sh` builds the debug arm64 APK, installs it over USB, sets up
  `adb reverse tcp:7420` and launches the app. Tap **USB** on the connect screen.
