# Getting started

[Back to the README](../../README.md)

## What you need

- A Windows 10 or 11 PC.
- An Android tablet or phone (Android 7 or newer, arm64) for the app, **or** any device with a
  web browser for a browser deck.
- Both on the same Wi-Fi, or the tablet on a USB cable.

## Install

Prebuilt downloads will go on the [Releases page](https://github.com/Arpit-oo/tessel/releases).
Until the first release, [build from source](../dev/building.md).

1. Put `tessel.exe` and `tessel-hook.exe` in the same folder.
2. Double-click `tessel.exe`. A tray icon appears (four tiles, one purple). On the first run, with
   no paired devices, the pair page opens in your browser.
3. When Windows asks whether Tessel may use the network, allow it on **private networks**.
4. On the tablet, install the APK.

If Tessel is already running, starting it again opens the pair page and exits.

### Tray menu

| Item | What it does |
| --- | --- |
| Settings… | Opens the PC settings window (`http://127.0.0.1:7421/settings`) |
| Pair a device | Opens the pair page (QR code and 6-digit code) |
| Open config folder | Opens `%APPDATA%\Tessel` |
| Install Claude hooks | Adds Tessel's hooks to `~/.claude/settings.json` (backs it up first) |
| Quit | Stops the server, releases any held keys and returns waiting Claude prompts to the terminal |

### Command line

```text
tessel                      run with a tray icon
tessel --no-tray            run without a tray icon (Ctrl+C quits)
tessel install-hooks [--settings <path>]
  --config-dir <path>       config folder (default %APPDATA%\Tessel)
  --lan-port <n>            browser decks, plain HTTP (default 7420)
  --tls-port <n>            the app, TLS (default 7443)
  --loopback-port <n>       hooks, pair page and PC settings (default 7421)
```

Logs go to the terminal when there is one, otherwise to `%APPDATA%\Tessel\tessel.log`. `RUST_LOG`
sets the level (default `warn,tessel=info`).

## Pair the app

1. Choose **Pair a device** from the tray. The pair page shows a QR code and a 6-digit code.
2. Open the Tessel app and tap **Scan QR code**. Point the camera at the code.
3. The deck appears. The app now talks to the PC over TLS pinned to the key in the QR code
   (new in M3).

Other ways in, on the app's connect screen:

- **Type the address** (`<pc-ip>:7420`) and the 6-digit code. The app pins the key the PC sends
  on that first contact. Use the QR when you can: it carries the key, so nothing on the network
  can swap it.
- **USB:** connect the tablet with a cable, run `adb reverse tcp:7420 tcp:7420` on the PC, tap
  **USB** and type the code. Traffic stays on the cable.
- **Bluetooth:** no Wi-Fi or cable needed. See below.

### Pair over Bluetooth

Use this when the PC and tablet can't share a Wi-Fi (campus and guest networks often block
device-to-device traffic).

1. Pair the tablet with the PC once in the system Bluetooth settings (Windows: *Settings →
   Bluetooth & devices → Add device*; accept the code on both).
2. Make sure Tessel runs on the PC (it offers the Bluetooth link on its own; `--no-bluetooth` turns
   that off).
3. In the app, tap **Bluetooth** on the connect screen, allow *Nearby devices*, and pick your PC.
4. When it says *Connected*, type the 6-digit code from the pair page.

The app keeps the link up in the background, so lock-screen approvals work with the app closed.
Traffic stays encrypted with TLS pinned to the PC's key, the same as over Wi-Fi; Bluetooth only
carries it. The same pairing also works over a USB cable (`adb reverse tcp:7420 tcp:7420` and
`tcp:7443 tcp:7443`). Bluetooth is slower than Wi-Fi, so big wallpapers and album art load slower.
Settings shows the link and has **Turn off**.

A code works once and expires after 5 minutes. The page shows a new one on its own. After 5 wrong
tries, pairing locks for 1 minute.

When the PC's IP address changes, the app finds it again on the network (mDNS) and checks that it
still has the same key before using it.

## Use a browser instead

Open `http://<pc-ip>:7420` in any browser on the same Wi-Fi and type the 6-digit code, or scan the
QR with the phone's camera. Browser decks use plain HTTP: see [Security](../../README.md#security).
In Chrome, **Add to Home screen** gives a full-screen deck.

## Unpair

Tap **Unpair this device** in the device's Settings (the gear). For a lost device, delete its entry in
`%APPDATA%\Tessel\devices.toml`.

## Next

- [Edit the deck](editing.md)
- [Customise the look](customise.md)
- [Set up Claude Code approvals](claude-approvals.md)
- [Troubleshooting](troubleshooting.md)
