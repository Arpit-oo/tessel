<p align="center">
  <img src="assets/brand/banner.svg" alt="Tessel: your Android tablet, a touch deck for your PC" width="100%">
</p>

<p align="center">
  <b>Tessel turns an Android tablet into a touch control deck for your Windows PC,<br>
  with Claude Code Allow/Deny approvals that work even from the lock screen.</b>
</p>

<p align="center">
  <a href="LICENSE"><img alt="Licence: MIT" src="https://img.shields.io/badge/licence-MIT-7c5cff?style=flat-square"></a>
  <img alt="Host: Windows 10/11" src="https://img.shields.io/badge/host-Windows%2010%2F11-0b0b10?style=flat-square&logo=windows&logoColor=white">
  <img alt="App: Android 7+" src="https://img.shields.io/badge/app-Android%207%2B-0b0b10?style=flat-square&logo=android&logoColor=white">
  <img alt="APK about 11 MB" src="https://img.shields.io/badge/APK-~11%20MB-38d996?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-host%20%26%20relay-0b0b10?style=flat-square&logo=rust&logoColor=white">
  <img alt="Svelte 5" src="https://img.shields.io/badge/Svelte%205-deck-0b0b10?style=flat-square&logo=svelte&logoColor=white">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri%202-Android%20app-0b0b10?style=flat-square&logo=tauri&logoColor=white">
</p>

<p align="center">
  <img src="docs/media/deck-landscape.png" alt="Tessel deck on a tablet in landscape: dot-matrix clock, now playing, volume and cards over the Aurora wallpaper" width="88%">
</p>

## What it does

<table>
<tr>
<td width="33%" valign="top">

**Claude Code approvals**<br>
Permission prompts show up as cards. Deny with a tap; `Bash` and other command tools need a hold
to Allow. Locked tablet? Answer from the notification <sub>(new in M3)</sub>.

</td>
<td width="33%" valign="top">

**Cards for everything**<br>
Hotkeys, app launchers, typed text, media keys and volume. Profiles switch on their own when
you focus an app.

</td>
<td width="33%" valign="top">

**Live widgets**<br>
Dot-matrix clock and timer, now playing, ten audio visualizers, volume, "life in weeks", and
CPU/RAM/GPU gauges with a Processes sheet and End task. A Close app card ends the app in front
(hold to confirm). GPU load and temperature gauges need an NVIDIA GPU.

</td>
</tr>
<tr>
<td valign="top">

**Edit on the tablet**<br>
Drag, resize, add and delete cards with undo. Separate landscape and portrait layouts. Pages
shared by every device or kept for one.

</td>
<td valign="top">

**Make it yours**<br>
Twelve presets plus 24 Omarchy themes (and import your own), glass, solid, outline or minimal
cards, four fonts, and wallpapers up to live Aurora, Orbs, Grain and the playing album cover.

</td>
<td valign="top">

**Lyrics on the deck**<br>
Synced lyrics in 11 styles from
[Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics), with frosted, grain and
cinematic backdrops and an edge glow in the album's colours.

</td>
</tr>
<tr>
<td valign="top">

**PC settings window**<br>
The same editor in your PC browser, with mouse and keyboard, for any paired device.

</td>
<td valign="top">

**Encrypted and pinned** <sub>(new in M3)</sub><br>
The app talks to your PC over TLS pinned to the PC's key from the QR code, and finds the PC
again by mDNS when its IP changes (implemented, device test pending).

</td>
<td valign="top">

**Small**<br>
One tray app on the PC. A signed, arm64-only APK of about 11 MB on the tablet. Or skip the app
and open the deck in any browser.

</td>
</tr>
</table>

<p align="center">
  <img src="docs/media/deck-landscape.png" alt="The deck in landscape: clock, now playing, gauges and hotkey cards" width="49%">
  <img src="docs/media/approval.png" alt="A Claude Code permission request on the Agents screen" width="49%">
</p>

## How it works

```mermaid
flowchart LR
  CC["Claude Code"] -- hooks --> HK["tessel-hook.exe"]
  HK -- "127.0.0.1:7421" --> H["tessel.exe<br/>(tray host)"]
  H -- "keys, apps, media,<br/>volume, gauges" --> W["Windows"]
  H <-- "TLS :7443, key pinned" --> A["Tessel app<br/>(Android)"]
  H <-- "HTTP :7420" --> B["Browser deck<br/>(any device)"]
  H -- "track info" --> L["lrclib.net<br/>(lyrics, optional)"]
```

- **`tessel.exe`** runs in the tray. It serves the deck, presses keys, launches apps, controls
  media and volume, reads the gauges and fetches lyrics.
- **The Tessel app** is a Tauri 2 Android app running the same Svelte deck. It reaches the PC
  through a small local relay that speaks TLS pinned to the PC's key.
- **`tessel-hook.exe`** is what Claude Code's hooks call. It forwards status and permission
  requests to the host and waits for your answer.

More in [docs/dev/architecture.md](docs/dev/architecture.md).

## Install

> **Releases are coming.** There are no prebuilt downloads on the
> [Releases page](https://github.com/Arpit-oo/tessel/releases) yet. Until then,
> [build from source](#build-from-source).

When releases are up:

1. **PC:** download `tessel.exe` and `tessel-hook.exe` into the same folder and run `tessel.exe`.
   Allow it on **private networks** when Windows asks.
2. **Tablet:** download the APK and install it (allow installs from your browser or file manager
   when Android asks). Android 7 or newer, arm64.

No app? Any phone or tablet browser on the same Wi-Fi works as a deck at `http://<pc-ip>:7420`.

## Pair in 3 steps

1. Put the tablet on the same Wi-Fi as the PC.
2. On the PC, choose **Pair a device** from the Tessel tray icon. A page with a QR code and a
   6-digit code opens.
3. In the app, tap **Scan QR code** and point it at the code. That's it: the deck appears.

No shared Wi-Fi? Pair the tablet with the PC in Bluetooth settings and tap **Bluetooth** on the
connect screen: same encryption, and approvals still reach the lock screen.

Prefer a cable? Connect the tablet over USB, run `adb reverse tcp:7420 tcp:7420`, tap **USB** on
the connect screen and type the code. Details and fixes in
[Getting started](docs/guide/getting-started.md).

<p align="center">
  <img src="docs/media/pair.png" alt="The app's connect screen" width="30%">
  <img src="docs/media/pair-page.png" alt="The pair page on the PC with a QR code" width="62%">
</p>

## Claude Code approvals

```sh
tessel install-hooks
```

(or tray → **Install Claude hooks**, then restart running Claude Code sessions). Claude Code's
permission prompts then appear on the deck's Agents screen.

- **Deny** is one tap.
- **Allow** is one tap for `Read`, `Glob`, `Grep`, `Edit`, `Write`, `MultiEdit`, `NotebookEdit`,
  `WebFetch` and `WebSearch`. Every other tool, including `Bash`, needs a 600 ms hold.
- **Tablet locked or app in the background?** <sub>(new in M3)</sub> A notification with Allow
  and Deny appears. The one-tap tools above can be allowed from the lock screen. Hold-class
  requests such as `Bash` open the app so you unlock and hold. The host enforces this rule too.
- If no device is connected, or Tessel isn't running, Claude Code falls back to its normal
  terminal prompt. Tessel never allows anything on its own.

<p align="center">
  <img src="docs/media/approval-locked.png" alt="Allow and Deny on the Android lock screen" width="30%">
</p>

More: [Claude Code approvals guide](docs/guide/claude-approvals.md).

## Lyrics

The lyrics screen and the lyrics card are drawn by
**[Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics)**, Arpit's lyrics visualiser,
used as a git submodule and not forked.

- 11 styles. **Fisheye** and **Texting** are featured; the others are Constellation, Garden,
  Code, Brat, Zine, Riso, Riot, Typewriter and Karaoke.
- Backdrops: frosted album art, film grain, cinematic, ambient, sky, gradient and more, with an
  edge glow in the album's colours.
- Lyrics come from [LRCLIB](https://lrclib.net). The host sends the track's artist, title, album and
  length there. Turn it off with `[lyrics] enabled = false` in `tessel.toml`.

More: [Lyrics guide](docs/guide/lyrics.md).

## Customise

Tap the palette on the deck (or use the PC settings window):

- **Presets:** Ember, Midnight, Synth, Paper, Moss, Mono, Ink, Candy, Arcade and Blob, plus
  **Album** and **Vinyl**, whose background is the cover of the song playing (frosted, or under
  film grain) with the accent taken from its colours.
- **Cards:** glass, solid, outline or minimal; corner radius, gaps, opacity, blur and icon size.
- **Fonts:** Plus Jakarta Sans, DM Sans, Space Grotesk, JetBrains Mono.
- **Accent:** any colour, or taken from the album art.
- **Wallpapers:** colour, gradient, photo, live Aurora, Orbs or Grain, or the album art
  (drift, frosted, film grain, cinematic or ambient).
- Apply a look to every device or just this one. A quality governor steps effects down on a slow
  GPU.

<p align="center">
  <img src="docs/media/presets.png" alt="The same page in four presets" width="88%">
</p>

More: [Customise guide](docs/guide/customise.md) and [Editing guide](docs/guide/editing.md).

## Security

**Pairing a device gives it control of your PC.** A paired device can set a card to launch any
program or type any text, then press it. Treat it like handing over your keyboard.

- **The app** <sub>(new in M3)</sub> connects over TLS on port 7443, pinned to the PC's key from the QR code. If you pair
  by typing an address instead, the app pins the key the PC sends on that first contact.
- **Browser decks** use plain HTTP on port 7420, and their key travels in the open. Use them only
  on a Wi-Fi network you trust. **USB mode** keeps traffic off the Wi-Fi.
- **The PC settings window** listens on `127.0.0.1` only.
- **Unpair** a lost or sold device from its Settings, or delete its entry in `devices.toml`.

Found a security problem? Please report it privately: see [SECURITY.md](SECURITY.md).

## Build from source

You need Windows 10/11, Rust (stable), Node 22+ and git. The lyrics come from a submodule:

```sh
git clone --recurse-submodules https://github.com/Arpit-oo/tessel.git
cd tessel
git submodule update --init --recursive   # if you cloned without --recurse-submodules

cd client
npm ci
npm run build          # client/dist, embedded into tessel.exe
cd ..
cargo build --release  # target/release/tessel.exe and tessel-hook.exe
```

The Android app needs JDK 17, the Android SDK and NDK 27. See
[docs/dev/building.md](docs/dev/building.md) and
[docs/dev/android-release.md](docs/dev/android-release.md).

## Documentation

| Guide | For developers |
| --- | --- |
| [Getting started](docs/guide/getting-started.md) | [Architecture](docs/dev/architecture.md) |
| [Editing the deck](docs/guide/editing.md) | [Building](docs/dev/building.md) |
| [Customise](docs/guide/customise.md) | [Android release](docs/dev/android-release.md) |
| [Lyrics](docs/guide/lyrics.md) | [Contributing](CONTRIBUTING.md) |
| [Claude Code approvals](docs/guide/claude-approvals.md) | [Design notes](docs/superpowers/) |
| [Troubleshooting](docs/guide/troubleshooting.md) | |

## Roadmap

- [x] Deck, hotkeys, apps, media, widgets, auto-switching profiles
- [x] In-app editor, PC settings window, Customise
- [x] Small signed APK
- [ ] Lock-screen approvals, pinned TLS and mDNS re-find: built in M3, device test pending
- [x] Lyrics from Bountiful Lyrics
- [ ] First release: `tessel.exe` and the APK on the Releases page
- [ ] Grout (the mascot) in the app: launcher icon, loading and empty screens
- [ ] More testing of lock-screen approvals when Android puts the tablet into deep sleep (Doze)

## Meet Grout

<img src="assets/brand/grout-icon.svg" alt="Grout" width="72" align="left">

Grout is the tile that holds the deck together, named after the stuff between tiles. Drawn by
hand as SVG. Find the variants in [assets/brand](assets/brand/).

<br clear="left">

## Contributing and licence

Issues and pull requests are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Code of Conduct](CODE_OF_CONDUCT.md) first.

Tessel is released under the [MIT licence](LICENSE). Bountiful Lyrics is a separate project with
its own licence.

The 24 bundled Omarchy palettes (`crates/tessel-core/omarchy/*.toml`) are copied from
[basecamp/omarchy](https://github.com/basecamp/omarchy), Copyright (c) 37signals, LLC, released
under the MIT licence. Omarchy is a trademark of its owners; Tessel is not affiliated with it.
