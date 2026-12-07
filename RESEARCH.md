# Deck: research & feature list

> Goal: an Android phone or tablet as a touch control surface for the PC. Aimed at **productivity, ergonomics, looking cool and being riceable**, not gaming.
> Reference design: **Macro Deck 3**. Implementation language: **Rust**.
> Status: research only. Nothing is built yet. Last updated 2026-12-05.

Legend: **P** = productivity, **E** = ergonomics, **C** = cool factor, **R** = rice / customisation.
Priority: **MVP** (first usable build) · **v1** (daily driver) · **later** (nice to have).

---

## 1. Projects surveyed

| Project | ⭐ | Stack | License | Why it matters to us |
|---|---|---|---|---|
| [Macro-Deck-App/Macro-Deck](https://github.com/Macro-Deck-App/Macro-Deck) | 2.0k | .NET host + Tauri shell + TS web client | Apache-2.0 (name and logo **not** included) | **Reference.** Most complete architecture: profiles, folders, widgets, flows, variables, plugins, MCP, USB |
| [nekename/OpenDeck](https://github.com/nekename/OpenDeck) | 2.5k | **Rust** + Tauri + Svelte | GPL-3.0 | Closest stack to ours. Runs Elgato SDK plugins, multi/toggle actions, app-based profile switching |
| [bitfocus/companion](https://github.com/bitfocus/companion) | 2.4k | Node/TS | MIT | Over 700 modules, web button emulator, "satellite" remote surfaces |
| [StreamController/StreamController](https://github.com/StreamController/StreamController) | 1.2k | Python/GTK | GPL-3.0 | Wallpapers/video backgrounds, screensaver, sticky actions, auto-lock, **CLI + D-Bus API** |
| [Lenochxd/WebDeck](https://github.com/Lenochxd/WebDeck) | 960 | Python/Flask | — | No app needed: the phone scans a QR code from the tray and opens the deck in its browser |
| [rivafarabi/deckboard](https://github.com/rivafarabi/deckboard) | 640 | closed | — | Simple, polished. Shows the minimum feature set people expect |
| [muesli/deckmaster](https://github.com/muesli/deckmaster) | 300 | Go | MIT | Config as **TOML files**, widgets with update `interval`, short and long press, D-Bus calls |
| [catorendal-a11y/tessera-deck](https://github.com/catorendal-a11y/tessera-deck) | 80 | ESP32 + Python host | MIT | **Best ergonomics/UX ideas**, a **Claude Code approve/deny panel**, mixer, gauges, `deckctl` |
| [BlommeJan/Starkpad](https://github.com/BlommeJan/Starkpad) | 70 | LVGL + RP2040 | — | Virtual **touchpad + keyboard** modes alongside macros. Watchdog releases stuck keys |
| [KDE/kdeconnect-kde](https://github.com/KDE/kdeconnect-kde) | 4.2k | Qt/C++ | GPL | Shared clipboard, notification sync, touchpad, file sharing, TLS pairing, clean JSON packet protocol |
| [b3nab/deckpad](https://github.com/b3nab/deckpad) | 50 | Electron + RN | — | Up to 150 buttons per page, GIF icons, circle/square/transparent button shapes, `.board` files |
| Closed products (Elgato Stream Deck, Touch Portal, Loupedeck) | — | — | — | Feature expectations: multi-action, dials, sliders, smart profiles, logic/events |

---

## 2. Reference architecture (from Macro Deck, adapted to Rust)

Macro Deck 3 splits into: **host** (owns all state and logic) ← REST + JSON WebSocket → **clients** (render only), plus a **Tauri bootstrapper** (window, tray, updater). Ideas worth copying, with the ADR each comes from:

| Idea | Macro Deck ADR | Take it? |
|---|---|---|
| Host is the **single source of truth**. Clients never hold a second model | arch.md | ✅ core rule |
| Host pushes a **full snapshot per device session** (debounced, content-compared) instead of diffs | 0068 | ✅ simpler, fewer bugs |
| Each device has its **own navigation state** (profile, folder, history) | 0068 | ✅ phone and tablet can show different pages |
| **One flow engine** for button presses, events, automations and scripts | 0010, 0012 | ✅ |
| Events reuse the action parameter schema, so **forms are generated from metadata** | 0010 | ✅ no UI work per action |
| **Variables** with typed attributes (unit, min/max/step, decimals) used in labels and templates | 0081 | ✅ |
| Button **states** driven by a state-provider action (e.g. mic muted/unmuted) | button-states | ✅ |
| Profiles stored as **JSON with durable writes**. Portable import/export format is versioned | 0001, 0009 | ✅ (TOML/JSON, see §5) |
| Trust model: loopback listener (desktop UI, per-launch secret) is separate from the public listener (phones) | 0003, 0098 | ✅ security |
| Pairing code, then a long-lived refresh token. Device revocation | 0083, 0091 | ✅ |
| LAN discovery via **mDNS** (`_macrodeck._tcp`) | 0082 | ✅ (`_deck._tcp`) |
| **USB over ADB reverse tunnel**, which lands on the *public* listener | 0030 | ✅ v1: low latency, no Wi-Fi needed |
| USB **without** debugging (AOA bulk pipe + multiplexed link protocol) | 0095 | later |
| **Host renders key images** (Skia) for hardware decks | 0115 | later (only if we support physical Stream Decks) |
| Responsive widget layouts chosen by the client from the tile size | 0094 | v1 |
| Declarative UI tree + patch model for plugin UIs | 0038 | later |
| **MCP server** as an untrusted principal with its own token scope | 0113 | v1, so AI agents can drive the deck |
| Video streams brokered by the host (MJPEG/HLS), e.g. a camera widget | 0099, 0101 | later |
| Built-in integrations are built as **extractable plugins** | 0107 | ✅ design rule |

**Planned Rust shape**

```
deck-host (Rust, tokio)          deck-client (web/PWA first, Tauri-Android later)
 ├─ core: profiles, folders,      ├─ renders snapshot pushed by host
 │   widgets, variables, flows    ├─ gestures, haptics, wake lock
 ├─ actions: input, apps,         └─ sends: press / hold / slide / gesture
 │   media, audio, windows
 ├─ transports: axum REST + WS, mDNS, ADB tunnel
 ├─ plugins (WASM or out-of-process JSON-WS)
 ├─ MCP server, CLI (deckctl)
 └─ tray + editor UI (Tauri v2)
```

---

## 3. Feature list

### 3.1 Layout & structure
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Profiles → folders → widgets. Back/parent navigation | P | Macro Deck, all | MVP |
| Configurable grid (rows × cols) per profile, spacing, corner radius | R | Macro Deck, deckpad | MVP |
| **Wide/tall tiles** (a widget spans 2–3 cells) | P R | Tessera, Macro Deck | MVP |
| Per-device start profile and independent navigation | P | Macro Deck | MVP |
| Next/Previous folder actions (folder order, alphabetical, custom, wrap) | P | Macro Deck | v1 |
| **Sticky/pinned buttons** shown on every page | P E | StreamController, Tessera | v1 |
| Side **rail** of screens (Keys, Mixer, Status, Agents) plus up to 3 shortcuts | E | Tessera | v1 |
| Profile templates (Coding, Meetings, Media, Browser) | P | Tessera, Macro Deck | v1 |
| Virtual/read-only profiles supplied by plugins | P | Macro Deck | later |
| Responsive layouts per screen size (phone portrait vs tablet landscape) | E | Macro Deck ADR 0094 | v1 |

### 3.2 Context awareness (the biggest productivity win)
| Feature | Tags | Source | Priority |
|---|---|---|---|
| **Auto-switch profile by the active window/app** (VS Code → coding page) | P | OpenDeck, StreamController, Tessera, Macro Deck | MVP |
| **Hold Home to lock the profile** (stop following the app) | E | Tessera | v1 |
| Deck locks when the PC locks. Screen off/on with PC lock/unlock | E | StreamController, Macro Deck | v1 |
| Buttons show live state (mic muted, playing, recording) and update by themselves | P C | Tessera, Macro Deck states | MVP |
| Variables in labels: `{cpu}%`, `{track}`, `{timer:tea}` | P R | Macro Deck, Tessera | v1 |

### 3.3 Input & interaction (ergonomics)
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Tap / **long press** / **double tap**: separate actions | P E | deckmaster, Tessera, Macro Deck | MVP |
| **Hold to confirm** (filling ring) for dangerous actions like shutdown | E C | Tessera | MVP |
| **Gestures**: 1 finger sideways = sibling folder, up/down = parent/child, 2 fingers = profile, 3 fingers = next PC | E C | Macro Deck companion | v1 |
| A swipe never presses the key it started on. A tap on a dark screen only wakes | E | Tessera, Macro Deck | MVP |
| **Haptic feedback** per press (toggleable) | E C | Macro Deck companion | MVP |
| A key highlights on touch-down and fires on lift (can be cancelled by sliding off) | E | Tessera | MVP |
| **Sliders/faders** (volume, brightness) | P | Touch Portal, Macro Deck, Tessera | v1 |
| **Virtual touchpad + keyboard** mode | P | KDE Connect, Starkpad | v1 |
| Watchdog: auto-release held keys if the connection drops | E | Starkpad | MVP |
| Lock panel (ignore taps, hold logo 2 s to unlock) | E | Tessera | v1 |
| Big hit targets, one-hand zones, landscape lock, keep screen awake | E | general | MVP |

### 3.4 Actions
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Hotkey / key sequence / type text | P | all | MVP |
| Open app / file / folder / URL | P | all | MVP |
| Run script/command (ps1, bat, py, ahk, sh) without a window | P | Tessera, deckmaster | MVP |
| Media keys + **now playing** (Windows SMTC) | P C | Deckboard, Tessera | MVP |
| **Multi-action** (sequence with delays) | P | Elgato, OpenDeck, Tessera | MVP |
| **Toggle / multi-state keys** (2–8 states) | P | OpenDeck, Tessera | v1 |
| Window management: minimise, maximise, always on top, **move to next monitor**, bring to front | P | Tessera | v1 |
| Per-app volume mixer, mic/speaker mute, switch audio device | P | Tessera, Macro Deck | v1 |
| Clipboard: copy a snippet, **shared clipboard** phone ↔ PC | P | KDE Connect, Tessera | v1 |
| HTTP/webhook request (Discord, ntfy, Home Assistant) with secrets kept in env/keystore | P | Tessera, Macro Deck | v1 |
| Counters, **timers, Pomodoro** shown on the key, persisted across restarts | P C | Tessera, Macro Deck | v1 |
| Power: sleep, lock, restart, shutdown (hold to confirm) | P | Tessera | MVP |
| Wake-on-LAN | P | Macro Deck | later |
| D-Bus / COM / AutoHotkey bridges | P | deckmaster, Macro Deck | later |

### 3.5 Widgets (live tiles)
| Widget | Tags | Source | Priority |
|---|---|---|---|
| Clock / date | C | all | MVP |
| **System gauges**: CPU, GPU, RAM, VRAM, temps, net, disk (thresholds turn the colour amber/red) | P C R | Tessera, Macro Deck, deckmaster | v1 |
| History graph (sparkline) | C | Macro Deck | v1 |
| Music player with album art and controls | C | Macro Deck, Tessera | v1 |
| **Calendar / next meeting** with countdown | P | Tessera, Macro Deck | v1 |
| Email unread count (IMAP) | P | Macro Deck | later |
| Weather (Open-Meteo, no key) | C | Tessera, Macro Deck | later |
| Battery overview (phone, headset, controller) | P | Macro Deck | later |
| Command output widget (run a cmd every N ms, show its stdout) | P R | deckmaster | v1 |
| RSS / feeds | P | Macro Deck | later |
| Camera / stream preview | C | Macro Deck video streams | later |

### 3.6 AI / dev workflow (our differentiator)
| Feature | Tags | Source | Priority |
|---|---|---|---|
| **Agents screen**: shows what Claude Code / Codex are doing, with **Allow / Deny on the deck** for permission prompts (through hooks) | P C | Tessera | v1 ⭐ |
| **MCP server**, so an AI client can read the deck and build buttons and flows (user policy: allow / ask / off) | P | Macro Deck ADR 0113 | v1 |
| Ready-made VS Code / git / terminal / browser dev profiles | P | Tessera | v1 |
| `deckctl` CLI + local API: switch page, set label, press key, `say "build done"` banner | P | StreamController, Tessera | v1 |
| Notifications/banners pushed to the deck (build done, CI failed) | P | Tessera, Macro Deck | v1 |

### 3.7 Look & rice
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Themes: accent, fonts, corner radius, spacing, shadows on/off | R | Macro Deck | MVP |
| Per-key background/label/outline colours. **Copy/paste style** | R | Macro Deck, Tessera | v1 |
| **Wallpapers and video backgrounds** per page. Transparent tiles over them | R C | StreamController, Macro Deck | v1 |
| Animated GIF/WebP icons | C R | deckpad, Tessera | v1 |
| Icon packs: Lucide/Phosphor offline + real app icons pulled from the PC + Iconify search | R | Tessera, OpenDeck | MVP (Lucide) |
| Label styling: outline, box, shadow, free position | R | Macro Deck | v1 |
| Button shapes: square, circle, transparent | R | deckpad | v1 |
| **Idle screensaver/clock** (tile clock, weather) and auto-dim, quiet hours | C E | Tessera, StreamController | v1 |
| Boot/connect animation | C | Tessera | later |
| **Theme sync with the desktop** (pywal/matugen-style palette from the PC wallpaper) | R C | our idea | later ⭐ |
| Shareable theme/profile files (`.deck` export) | R | deckpad, Macro Deck | v1 |
| WCAG contrast check on text | E | Tessera | v1 |

### 3.8 Connectivity & reliability
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Web client (PWA) works with no install. **QR code from the tray** to connect | E | WebDeck, Macro Deck | MVP |
| mDNS auto-discovery | E | Macro Deck, KDE Connect | MVP |
| Pairing code → token. TLS. Device list with revoke | P | Macro Deck, KDE Connect | MVP |
| **USB via ADB reverse** (low latency, charging at the same time) | E | Macro Deck | v1 |
| Multiple devices at once (phone + tablet) and multiple PCs | P | Macro Deck | v1 |
| Offline fallback: show the last layout when the PC is off | E | Tessera | later |
| Press while loading waits up to 2 s, then runs once or explains why | E | Macro Deck | v1 |
| Banner that says *why* a key failed | E | Tessera | MVP |
| PC can control the device: brightness, screen on/off, vibrate, orientation | E | Macro Deck companion | later (needs native app) |
| Android automation hook (Tasker intent → run a flow) | P | Macro Deck companion | later |
| Multiple PCs: 3-finger swipe between hosts | P | Macro Deck | later |

### 3.9 Editor & DX
| Feature | Tags | Source | Priority |
|---|---|---|---|
| Drag-and-drop editor, multi-select, copy/paste, undo/redo | P | Macro Deck, Tessera | v1 |
| Searchable action list (`/` to search). Click an action to drop it on the next free slot | P | Tessera | v1 |
| **Test key** (dry run explains what it would do) and Run now | P | Tessera, Macro Deck | v1 |
| Unfinished key gets a yellow dot. Changes apply to the deck live | P | Tessera | v1 |
| **Config-as-files** (TOML) that you can hand-edit and keep in git | P R | deckmaster | MVP |
| Getting-started checklist that ticks itself off | E | Tessera | later |
| Plugin SDK + signed store | P | Macro Deck, OpenDeck | later |
| Elgato/OpenAction plugin compatibility | P | OpenDeck | later |

---

## 4. Rust building blocks (candidates, to verify before building)

| Need | Crate(s) |
|---|---|
| Async runtime / HTTP / WS | `tokio`, `axum`, `tokio-tungstenite` |
| Serialisation / config | `serde`, `serde_json`, `toml` |
| Input simulation | `enigo` (cross-platform), `windows` crate `SendInput` |
| Windows APIs (active window, SMTC media, audio endpoints, power) | `windows` (windows-rs) |
| System stats | `sysinfo`, `nvml-wrapper` (NVIDIA) |
| mDNS | `mdns-sd` |
| TLS / certs | `rustls`, `rcgen` |
| Secrets | `keyring` |
| Storage | plain files + atomic writes, or `rusqlite`/`redb` |
| Tray + desktop editor | `tauri` v2 (also has an Android target for a native client later) |
| QR code | `qrcode` |
| ADB tunnel | `adb_client` or shell out to `adb reverse` |
| Scripting in flows | `rhai` or `mlua` |
| Plugins | `extism`/`wasmtime` (WASM) or out-of-process JSON-WS |
| MCP server | `rmcp` (official Rust SDK) |
| Image rendering (only if hardware decks are added) | `tiny-skia`, `resvg`, `image` |
| Physical Stream Deck support | `elgato-streamdeck` (OpenAction) |

Client: start with a **web client/PWA** served by the host (zero install, works on both Androids). Move to Tauri-Android later only for native extras (haptics beyond `navigator.vibrate`, screen control, background connection).

---

## 5. Licensing notes
- **Macro Deck** is Apache-2.0. We can study it and port ideas or code with attribution (NOTICE). **We must use our own name and logo.** It's C#, so we reimplement in Rust anyway.
- **OpenDeck, StreamController and KDE Connect are GPL.** Ideas are fine, but copying their code would make our project GPL.
- **Tessera, deckmaster and Companion are MIT.** Code can be reused with attribution.

---

## 6. Open questions (to decide before building)
1. Project name?
2. Client: PWA only for MVP, or a Tauri-Android native app from day one?
3. Windows only at first, or cross-platform from the start?
4. Config format: TOML files (git-friendly, riceable) vs a DB + editor UI? Or both, with files as the source of truth?
5. Plugin system: WASM vs out-of-process. Elgato SDK compatibility now or later?
6. Should the Claude Code agents panel be part of the MVP (high personal value)?
