# Tessel MVP — Design

Date: 2026-12-07 · Status: draft for approval · Research: `RESEARCH.md`

## 1. Intent

Tessel turns an Android phone or tablet into a touch control surface for a Windows PC. It is aimed at productivity, ergonomics, cool factor and ricing, not gaming. The MVP must be a daily-usable deck **and** show the differentiator: a live Claude Code agents panel where permission prompts are approved or denied from the deck.

## 2. Goals / non-goals / anti-goals

Goals (MVP):
- Rust host on Windows that owns all state; client only renders.
- Pair a device, see a grid of tiles, press them, get actions run on the PC.
- Profiles auto-switch on the foreground app.
- Agents screen: live Claude Code sessions + Allow/Deny for permission prompts.
- Config as hand-editable TOML (AI- and git-friendly), hot-reloaded.
- Looks good out of the box: dark theme, accent colour, Lucide icons, smooth press feedback.

Non-goals (MVP): plugin system, drag-and-drop editor, physical Stream Deck support, MCP server, multi-PC, USB/ADB tunnel, video backgrounds, macOS/Linux.

Anti-goals:
- A deck that ever fires a key the user did not intend (swipe/press confusion, stuck modifiers).
- A Claude hook that blocks Claude Code when the deck/host is down. The hook must fail open to the normal terminal prompt fast.
- Unauthenticated LAN control of the PC.

## 3. Approaches considered

- **A. Shared web UI, native wrap second (chosen).** Host serves the Svelte client; dev on phone browser over Wi-Fi. Milestone 2 wraps the same UI in Tauri v2 Android for haptics, keep-awake, background connection. Fast loop; ends as the native app the user chose.
- B. Tauri-Android from first commit. Native from day one, but every change = APK build, and the Android toolchain (not installed) blocks all work.
- C. Kotlin/Compose client. Most native feel, but second language and codebase.

User picked A on 2026-12-07.

## 4. Decided by the user

- Name: **Tessel**. Host binary `tessel`, CLI `tesselctl` (later).
- Final client: **Tauri-Android native** (milestone 2); web UI is the shared code.
- Agents panel is the MVP centerpiece.
- Config: TOML files are the source of truth.
- Language: Rust host.

## 5. Architecture

```
tessel (Rust, tokio)                         client (Svelte + TS, Vite)
 ├─ config: TOML load/validate/watch           ├─ served by host at / (dev: browser)
 ├─ state: profiles, nav per device, vars      ├─ later wrapped by Tauri-Android
 ├─ actions: hotkey, text, launch, url,        ├─ renders snapshot from host
 │   media, power, multi, folder nav           └─ sends press/hold/gesture events
 ├─ context: foreground-app watcher
 ├─ agents: Claude Code hook endpoint + session store
 ├─ transport: axum HTTP + WS on 0.0.0.0:7420, mDNS _tessel._tcp
 ├─ auth: pairing code → device token
 └─ tray: icon, QR code window, quit
```

Rules (from Macro Deck research):
- Host = single source of truth. Client holds no model.
- Host pushes a **full snapshot per device** on any change (debounced ~16 ms, skipped if unchanged). No diffs.
- Each device has its own navigation state (profile, folder stack, locked flag).
- Two listeners: loopback `127.0.0.1:7421` (hooks, CLI; no token needed, loopback only) and LAN `0.0.0.0:7420` (devices; token required).

Cargo workspace:
- `crates/tessel-core` — config model, validation, nav state, snapshot building. Pure, unit-tested.
- `crates/tessel-host` — binary: transports, actions, Windows integrations, tray, agents.
- `client/` — Svelte app; build output embedded into the host binary (`rust-embed`).
- `hooks/` — the Claude Code hook script (`tessel-hook`, a tiny Rust bin in the workspace so there is no runtime dependency).

## 6. Config (TOML)

Location: `%APPDATA%\Tessel\` — `tessel.toml` (global) + `profiles\*.toml` (one file per profile). Watched; on change, re-validate and push snapshots. Invalid file → keep last good config, show a banner on the deck and log the error with file + line.

```toml
# tessel.toml
[theme]
accent = "#7c5cff"
radius = 18
gap = 10
font = "Plus Jakarta Sans"

[devices.default]
start_profile = "home"

[[context]]               # auto-switch rules, first match wins
app = "Code.exe"
profile = "coding"
```

```toml
# profiles/coding.toml
name = "Coding"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
label = "Build"
icon = "hammer"
on.tap = { hotkey = "ctrl+shift+b" }

[[tile]]
pos = [1, 0]
span = [2, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }

[[tile]]
pos = [4, 2]
label = "Shutdown"
icon = "power"
style = { bg = "#3a1212" }
on.hold = { power = "shutdown" }   # hold = hold-to-confirm ring
```

Tile triggers: `tap`, `long`, `double`, `hold` (hold-to-confirm, ~800 ms ring). The config schema is documented with JSON Schema generated from the Rust types (`schemars`), so AI tools and editors get validation and completion.

## 7. Actions (MVP)

`hotkey`, `text`, `launch` (exe/file/folder, args), `url`, `media` (play/pause/next/prev/vol±/mute), `power` (lock/sleep/restart/shutdown; restart/shutdown must be on `hold`), `multi` (list of actions with `delay_ms`), `folder` / `back` / `profile` (navigation), `open_screen` (agents). Hotkey/text via `enigo` with a watchdog: modifiers pressed by an action are always released when the action ends or errors. Failures go back to the device as a banner naming the reason. The host runs as a normal user (builder call): Windows UIPI blocks simulated input to elevated (admin) windows, so those are unsupported in MVP; when the foreground window is elevated, the banner says so instead of failing silently.

## 8. Context switching

A Windows foreground-window watcher (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` via the `windows` crate) maps the process exe name to the `[[context]]` rules. Each device follows unless it is locked (long-press Home toggles lock; a lock icon shows). No rule match → stay on current profile.

## 9. Agents panel (centerpiece)

Claude Code hooks configured in the user's `~/.claude/settings.json` call `tessel-hook <event>`. The hook reads the hook JSON on stdin and POSTs it to `127.0.0.1:7421/hooks/<event>`.

- Status events — `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Notification`, `Stop`, `SessionEnd`: fire-and-forget (200 ms timeout). Host keeps a session store: session id, cwd/project name, state (thinking / running tool X / waiting for you / idle / done), last tool, start time.
- `PermissionRequest`: the hook **blocks** on the host until a deck decision or a timeout (**20 s**, user decision 2026-12-07; configurable). While it waits, the terminal prompt does not show (Claude Code shows its dialog only after the hook returns). **No device connected → host answers "no decision" at once**, so the terminal prompt appears with no delay. The deck shows a full-width card: project, tool, command or file path, countdown ring, Allow / Deny. Gestures (builder call): Deny = tap; Allow = tap for read-only and edit tools; **Allow for `Bash` and any other tool = hold-to-confirm** (600 ms), per the "no unintended fire" anti-goal. Decision → hook prints the allow/deny JSON response Claude Code expects. Timeout, host down, or connection refused → hook exits with no decision (connect fail within 300 ms) so Claude Code falls back to its normal terminal prompt (fail open to the user, never auto-allow).
- Timed-out card: stays visible greyed as "answered in terminal" until the next status event for that session clears it.
- Pending request → every connected device shows a pulsing badge on the Agents tile, and the device vibrates (Android: native haptics in milestone 2; browser: `navigator.vibrate`).
- `tessel install-hooks` merges the hook entries into `~/.claude/settings.json` (backup first, idempotent).

The exact hook event names and response JSON are verified against current Claude Code docs during planning.

## 10. Client

Svelte 5 + TypeScript + Vite. Screens: Pair, Deck (grid), Agents. Interaction rules: highlight on touch-down, fire on lift, cancel on slide-off; a swipe never presses; tap on a dimmed screen only wakes; hold-to-confirm ring. Keep screen awake: Wake Lock API needs HTTPS, so M1 on plain LAN HTTP uses a muted looping hidden video fallback (builder call); native keep-awake in M2. Layout fills the screen: tile size derived from grid and viewport; landscape default on tablets, both orientations supported. Device class: phone and tablet both supported; per-device start profile in `tessel.toml`.

Look: dark base, accent from theme, Plus Jakarta Sans, Lucide icons (bundled offline), subtle press scale + glow, live-state tiles (e.g. mic muted) deferred to v1 except agent badges and now-playing title on the media tile if SMTC lands in time.

## 11. Pairing & security

First run generates a 6-digit code shown in the tray QR window; the QR encodes `http://<lan-ip>:7420/#pair=<code>`. Device submits the code → host returns a random 256-bit token stored on the device; tokens persisted hashed in `%APPDATA%\Tessel\devices.toml` with name + last seen. Code is single-use and expires in 5 minutes; 5 wrong tries → lockout for 1 min. WS requires the token. MVP uses plain HTTP on LAN; TLS (self-signed + pinned in the native app) lands with milestone 2. Loopback listener never accepts non-loopback peers.

## 11b. Widgets (added by user 2026-12-07: "music, flip clock, visualizer, sky's the limit")

Widgets are tiles with `widget = "<kind>"` and may span cells. Host pushes widget data on its own WS channel (not in the snapshot) so fast updates don't rebuild snapshots.
- `now_playing` — Windows SMTC (`Windows.Media.Control`): title, artist, album art (sent as data URL, cached by hash), position/duration, play state; tap areas prev / play-pause / next. Art colours tint the tile.
- `flip_clock` — animated split-flap clock (HH:MM, optional seconds/date), runs client-side from host time offset. Also the **idle screensaver**: after N min with no touch, deck dims and shows a full-screen flip clock + now playing; tap wakes only.
- `visualizer` — WASAPI loopback capture of the default output (`cpal`), FFT (`rustfft`), 48 log-spaced bands, ~30 fps, sent as compact binary WS frames only while a visualizer is on screen. Styles: bars, mirrored bars, radial. Colours follow accent or album art.
- `volume` — master volume slider + mute (Core Audio `IAudioEndpointVolume`), drag to set.
- `gauge` — CPU %, RAM %, GPU % + temp (NVML if NVIDIA present), net up/down; amber/red thresholds; sparkline history.
- `timer` — Pomodoro/countdown with ring, persisted across restarts, vibrates on finish.

## 12. Milestones

1. **M1 — Web deck + agents (MVP).** Everything above, tested from a phone browser.
2. **M2 — Tauri-Android app.** Install Android SDK/NDK/JDK, wrap client, native haptics, keep-awake, mDNS discovery, TLS pinning, sideload APK.
3. v1 features from RESEARCH.md (gauges, mixer, sliders, editor, MCP, ...).

## 13. Testing

- `tessel-core`: unit tests for config parsing/validation, nav state, snapshot building, context rule matching.
- Host: integration tests for pairing, WS auth, hook endpoint (status + blocking permission with timeout), using a test server on random ports. Actions behind a trait so tests use a recording fake.
- Client: Vitest for gesture/press logic.
- Manual: phone on LAN, real Claude Code session triggering a permission prompt.

## 14. Left to the builder

Crate versions, exact module layout, snapshot JSON shape, tray library (`tray-icon` vs Tauri desktop shell), styling details, log format (`tracing`).
