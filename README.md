# Tessel

Tessel turns an Android phone or tablet into a touch deck for your Windows PC. The phone opens a web
page served by a small Rust host on the PC. From that page you can press hotkeys, launch apps,
control media and volume, see widgets (clock, now playing, audio visualizer, gauges, timers), and
approve or deny Claude Code permission requests.

- **Host** (`tessel.exe`): runs in the tray, serves the deck on port 7420 (LAN) and hooks on 7421
  (loopback only).
- **Client**: a Svelte app embedded in `tessel.exe`. It opens in the phone's browser.
- **Hook** (`tessel-hook.exe`): called by Claude Code hooks. It forwards status and permission
  requests to the host.

## Build

You need Rust (stable) and Node 22+. The lyrics screen uses
[Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics), a git submodule in
`vendor/bountiful-lyrics`: clone with `--recurse-submodules`, or fetch it once with

```sh
git submodule update --init
```

```sh
cd client
npm ci
npm run build          # writes client/dist, which is embedded into tessel.exe
cd ..
cargo build --release  # target/release/tessel.exe and target/release/tessel-hook.exe
```

`cargo build` stops with "client/dist missing" if you skip the client build. Keep `tessel.exe` and
`tessel-hook.exe` in the same folder.

## Run

Double-click `tessel.exe`, or run it from a terminal. A tray icon appears (four tiles, one purple).
On the first run, with no paired devices, the pair page opens in your browser.

Tray menu:

| Item | What it does |
|---|---|
| Pair a device | Opens the pair page (QR code and 6-digit code) |
| Open config folder | Opens `%APPDATA%\Tessel` |
| Install Claude hooks | Adds Tessel's hooks to `~/.claude/settings.json` (backs it up first) |
| Quit | Stops the server, releases any held keys and returns waiting Claude prompts to the terminal |

If Tessel is already running, starting it again opens the pair page and exits.

Command line:

```text
tessel                      run with a tray icon
tessel --no-tray            run without a tray icon (Ctrl+C quits)
tessel install-hooks [--settings <path>]
  --config-dir <path>       config folder (default %APPDATA%\Tessel)
  --lan-port <n>            phone port (default 7420)
  --loopback-port <n>       hooks/pair-page port (default 7421)
```

Logs go to the terminal when there is one. Otherwise they go to `%APPDATA%\Tessel\tessel.log`.
`RUST_LOG` sets the level (default `warn,tessel=info`).

## Pair a phone

1. Connect the phone to the same Wi-Fi as the PC.
2. Choose **Pair a device** from the tray and scan the QR code with the phone's camera. The deck
   opens and pairs on its own.
3. Or open `http://<pc-ip>:7420` on the phone and type the 6-digit code.

A code works once and expires after 5 minutes. The page shows a new one automatically. After 5 wrong
tries, pairing locks for 1 minute. Paired devices are stored, hashed, in `devices.toml`. Delete a
device's entry there to unpair it.

Tip: in Chrome on the phone, use **Add to Home screen** to get a full-screen deck.

## Security

**Pairing a device gives it full control of your PC.** Treat it like handing over your keyboard.

- A paired device can edit cards and set what they do: launch any program, type any text, press any
  hotkey. Then it can press them. That is the same as running any command as you.
- Every paired device sees every card's actions, including any text a card types.
- The connection is plain HTTP on your Wi-Fi. The device's key travels in the open, so anyone who
  can watch your Wi-Fi traffic could copy it and get the same control.
- So: only pair your own devices, and only on a Wi-Fi network you trust (not public or office
  Wi-Fi).
- USB mode (`adb reverse`) keeps the tablet's traffic off the Wi-Fi entirely.
- To remove a device's access, tap **Unpair** in its Settings, or delete its entry in
  `devices.toml`. Do this for a lost or sold device.
- The PC editor (tray → **Settings…**) only listens on `127.0.0.1`, so other machines can't reach
  it. Any program on this PC can, though.
- Encrypted connections with a pinned certificate (TLS pinning) are planned (M2c).

## Claude Code integration

```sh
tessel install-hooks
```

You can also use the tray item. Restart running Claude Code sessions afterwards. Claude Code's
permission prompts then appear as cards on the deck's Agents screen. Deny takes a tap. Read and edit
tools are allowed with a tap. Everything else, including `Bash`, needs a 600 ms hold on Allow. If no
device is connected, or the host isn't running, Claude Code falls back to its normal terminal prompt.
Tessel never allows anything on its own.

## Configuration

Everything lives in `%APPDATA%\Tessel` (tray: **Open config folder**). The files are written with
defaults on first run and hot-reloaded on save. If a file has an error, Tessel keeps the last good
config and shows the file and line on the deck.

```text
%APPDATA%\Tessel\
  tessel.toml        theme, start profile per device, auto-switch rules
  profiles\*.toml    one deck per file (grid, tiles, folders)
  devices.toml       paired devices (managed by Tessel)
```

`tessel.toml`:

```toml
[theme]
accent = "#7c5cff"
radius = 18
gap = 10
font = "Plus Jakarta Sans"
idle_minutes = 5          # screensaver after this long without touches

[devices.default]
start_profile = "home"

[[context]]               # follow the focused app; first match wins
app = "Code.exe"
profile = "coding"
```

`profiles\home.toml`:

```toml
name = "Home"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
span = [2, 1]
widget = { kind = "flip_clock", seconds = false, h24 = true }

[[tile]]
pos = [2, 0]
label = "Terminal"
icon = "terminal"
on.tap = { hotkey = "ctrl+alt+t" }

[[tile]]
pos = [3, 0]
label = "Play"
icon = "play"
on.tap = { media = "play_pause" }

[[tile]]
pos = [4, 0]
label = "Notepad"
icon = "notebook"
on.tap = { launch = { path = "notepad.exe" } }

[[tile]]
pos = [0, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }
```

Icons are [Lucide](https://lucide.dev/icons) names. Widgets: `now_playing`, `flip_clock`,
`visualizer`, `volume`, `gauge`, `timer`. Power actions (`power = "restart" | "shutdown"`) are only
allowed on `on.hold`.

## Troubleshooting

- **The phone can't open the page.** On first run Windows asks whether Tessel may use the network.
  Allow it on **private networks**. If you dismissed the prompt, open *Windows Security → Firewall &
  network protection → Allow an app through firewall* and tick Tessel for Private. Also make sure
  Windows treats your Wi-Fi as a *Private* network.
- **Phone and PC must be on the same Wi-Fi.** Guest networks and "AP isolation" block
  device-to-device traffic.
- **Wrong address in the QR code** (for example a VPN or virtual adapter). The pair page lists other
  addresses under "Not connecting? Try …". Open one on the phone and type the code.
- **"Port 7420 is in use".** Another program is using the port. Close it, or run with
  `--lan-port`/`--loopback-port`. For other loopback ports, set `TESSEL_LOOPBACK_PORT` for
  `tessel-hook`.
- **Keys don't reach an app.** If the focused window runs as administrator, Windows blocks input
  from Tessel (the deck shows a banner). Run that app normally, or run Tessel as administrator.
- **Client development.** Set `TESSEL_CLIENT_DIR=client\dist` to serve the client from disk instead
  of the embedded copy, or run `npm run dev` in `client/`. It proxies `/api` and `/ws` to the host.
