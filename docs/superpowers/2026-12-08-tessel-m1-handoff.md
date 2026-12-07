# Tessel M1 — Handoff (2026-12-08)

Branch `tessel-m1`. Spec: `specs/2026-12-07-tessel-mvp-design.md`. Plan: `plans/2026-12-07-tessel-m1.md`.
All 12 tasks complete, each task-reviewed; whole-branch review clean after one fix wave (5027f8a).

## Manual phone checklist (not automatable — do before daily use)

1. `npm ci && npm run build` in `client/`, then `cargo build --release`. Run `target\release\tessel.exe`. Allow the Windows Firewall prompt for **Private** networks.
2. Phone on same Wi-Fi: scan the QR. Check the QR address is your Wi-Fi IP. Deck opens and pairs.
3. Press a hotkey tile (into Notepad), a launch tile (Apps folder), a media tile with music playing. Check now playing (title, album art, palette), volume, visualizer bars, flip clock.
4. Focus VS Code → deck switches to `coding`. Refresh the phone while VS Code is focused → starts on `coding`.
5. `tessel install-hooks` (or tray item). New Claude Code session, trigger a Bash permission → card + vibration on phone. Hold Allow → command runs.
6. Trigger another permission, lock the phone → terminal prompt appears at once.
7. Tray Quit during a hold/multi action → no stuck key; tray icon disappears.
8. Check on device: 60 fps, keep-awake (hidden-video fallback on Android Chrome), screensaver after 5 min idle, tray icon at 16/24 px. Optional: mDNS browser lists `_tessel._tcp`.

## Decisions made during the build (review and override if wrong)

- Theme `idle_minutes` (default 5); widget options `flip_clock{seconds,h24}`, `visualizer{style}`, `gauge{metric}`, `timer{minutes}`.
- Unknown TOML keys are errors (`deny_unknown_fields`) so typos surface.
- Phone portrait: wide grids are shown transposed (5×3 → 3×5); wide widgets become tall. Alternative later: per-profile portrait layout.
- A press that can't start within 500 ms because another action is sending keys is dropped with a "busy" banner (never queued).
- WS liveness: ping 5 s, stale after 15 s. Client disconnects when hidden/locked, reconnects on show. Cost: no vibration on a locked phone until the native app (M2).
- Status hooks: 50 ms connect timeout; permission hook 300 ms. Permission deck window 20 s.
- Permission card text up to 4000 chars; longer → Allow disabled ("approve in terminal").
- LAN IP for the QR: adapter with the default route first (hotspot adapters were wrongly chosen otherwise).
- Flip clock fold half eases in (falling flap), landing eases out; no bounce anywhere.

## Known small issues (deferred, none blocking)

- Config: table-form widget errors may lose the line number; startup with invalid config shows an empty deck + error banner.
- Host: 20 s permission timeout not configurable; 2 MB hook body limit → no decision; pair code compare not constant-time (lockout limits guessing).
- Actions: `ShellExecuteW` runs on a tokio worker without `CoInitializeEx`.
- Widgets: timers on removed tiles are never cleaned up; timer-finish alert lost if no device connected; visualizer dB range (-80..-10) needs tuning by eye.
- Client: tiles lack keyboard access; screensaver now-playing strip is stale if the current page has no now-playing tile.
- Tray: logoff/shutdown (`WM_ENDSESSION`) not handled in tray mode.

## Next (M2)

Tauri-Android native app (Android SDK/NDK/JDK not installed yet): native haptics, keep-awake, background connection, mDNS discovery, TLS with pinning.
