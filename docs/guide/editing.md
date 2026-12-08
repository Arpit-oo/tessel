# Editing the deck

[Back to the README](../../README.md)

You can edit on the tablet, in the PC settings window, or in the TOML files. All three change the
same config, and every deck updates live.

![Edit mode on the tablet](../media/edit-mode.png)

## On the tablet

Tap the **pencil** (top right) to enter edit mode.

- **Drag** a card to move it. **Drag the corner handle** to resize it.
- **Tap a card** to open the card editor: label, icon, colours, picture, actions and widget
  options.
- **+** adds a card or a page. **Undo** is in the edit bar. **Done** leaves edit mode.
- Landscape and portrait have **separate layouts**. Turn the tablet to edit the other one.

<img src="../media/card-editor.png" alt="The card editor with the hotkey builder" width="62%"> <img src="../media/deck-portrait.png" alt="The same page in its portrait layout" width="30%">

### Shared or device-only pages

A page can be shared by every device, or copied for one tablet only. In edit mode, the page menu
has **Make a copy for** *(device name)* and **Use the shared page**. Deleting a shared page asks
whether to delete it for all devices.

### What a card can do

- Press a **hotkey** (build it with the hotkey builder), **type text**, **launch** a program,
  open a **URL**.
- **Media** keys: play/pause, next, previous, volume up and down, mute.
- **Power**: lock and sleep, or restart and shut down (only on a hold).
- Run **several steps** in a row, open a **folder** of cards, switch **profile**, open a
  **screen** (Agents, Lyrics) or start a **timer**.

Don't put passwords in "Type text" cards: every paired device can read every card's actions.

### Widgets

Clock (dot-matrix or flip) with a timer view, now playing, audio visualizer, volume, gauges (CPU,
RAM, GPU, GPU temperature, network) and lyrics. The GPU load and temperature gauges and the GPU
model/VRAM line need an NVIDIA GPU (read through NVML); without one they are hidden. The per-process
GPU column in Processes uses Windows' own GPU counters, so it works on any GPU. Tap a gauge to open **Processes**: a sortable
table where you can **hold End task** to end a process. Protected system processes can't be
ended.

![Processes sheet](../media/processes.png)

## On the PC (tray → Settings…)

The settings window opens in your browser at `http://127.0.0.1:7421/settings`. It only listens on
this PC.

- **Editing for**: *All devices* (shared pages and look) or one device, shown at its exact screen
  size with its device-only pages.
- Drag to move, drag the corner to resize, **double-click** a card to edit it, **Del** deletes.
  **Ctrl+Z** undoes; **Ctrl+Y** or **Ctrl+Shift+Z** redoes.
- Landscape/portrait, scope and the column and row counts sit in the top bar.

![PC settings window](../media/pc-settings.png)

## Profiles that follow the app

A profile is one deck (a set of pages). Tessel can switch profile when you focus an app. Add rules
to `tessel.toml`; the first match wins:

```toml
[[context]]
app = "Code.exe"
profile = "coding"
```

## The files

Everything lives in `%APPDATA%\Tessel` (tray → **Open config folder**). Files are written with
defaults on the first run and reloaded when you save. If a file has an error, Tessel keeps the
last good config and shows the file and line on the deck.

| Path | What |
| --- | --- |
| `tessel.toml` | Global settings, theme and wallpaper (global and per device), context rules, `[lyrics]` |
| `profiles/*.toml` | Shared pages |
| `devices/<name>/profiles/*.toml` | Device-only page copies |
| `devices.toml` | Paired devices (managed by Tessel) |
| `wallpapers/` | Uploaded photos |
| `history/` | Undo entries |

A card in `profiles/home.toml`:

```toml
name = "Home"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
span = [2, 1]
widget = { kind = "clock", style = "dot_matrix", h24 = true }

[[tile]]
pos = [2, 0]
label = "Terminal"
icon = "terminal"
on.tap = { hotkey = "ctrl+alt+t" }
```

Icons are [Lucide](https://lucide.dev/icons) names.
