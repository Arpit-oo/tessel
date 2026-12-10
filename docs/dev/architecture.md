# Architecture

[Back to the README](../../README.md) · [Building](building.md)

```mermaid
flowchart LR
  subgraph PC["Windows PC"]
    CC["Claude Code"] -- "hooks (stdin JSON)" --> HK["tessel-hook.exe"]
    HK -- "HTTP 127.0.0.1:7421" --> H["tessel.exe"]
    PCB["PC browser<br/>settings window"] -- "127.0.0.1:7421" --> H
  end
  subgraph Tablet["Android tablet"]
    UI["Svelte deck<br/>(WebView)"] -- "HTTP / WS" --> R["tessel-relay<br/>127.0.0.1:random"]
    NS["Notify service<br/>(Kotlin)"]
  end
  R -- "TLS :7443, SPKI pinned" --> H
  NS -- "WS role=notify, pinned" --> H
  BR["Browser deck"] -- "HTTP / WS :7420" --> H
  BT["BtLink (Kotlin)<br/>127.0.0.1:7420 / :7443"] -- "RFCOMM, tessel-link v1" --> H
  H -- "HTTPS" --> LR["lrclib.net"]
```

## Pieces

| Path | What it is |
| --- | --- |
| `crates/tessel-core` | Config types and parsing (`tessel.toml`, profiles), layout, validation, the snapshot sent to decks, theme, wallpaper and lyrics settings |
| `crates/tessel-host` | `tessel.exe`: tray, axum server, WebSocket sessions, pairing, actions (keys, launch, media, power), widgets (media session, audio, gauges, processes), Claude agents, lyrics lookups, the editor and undo history, TLS and mDNS |
| `crates/tessel-hook` | `tessel-hook.exe`: called by Claude Code hooks; forwards status and permission requests to the host on loopback and waits for the answer |
| `crates/tessel-link` | The Bluetooth link protocol: frames and the PC-side engine that opens each tablet stream to the host's own plain or TLS port, with per-stream flow control |
| `crates/tessel-relay` | Pinned-TLS relay used by the app: listens on `127.0.0.1`, pipes each connection to the host over TLS that accepts only the pinned key, and re-finds the host by mDNS |
| `client/` | The deck: Svelte 5 + TypeScript + Vite. Built into `client/dist` and embedded into `tessel.exe` |
| `app/` | Tauri 2 Android app that runs the same client. `app/src-tauri` holds the relay glue; `app/tauri-plugin-tessel-notify` is the foreground service for lock-screen approvals |
| `vendor/bountiful-lyrics` | Git submodule. The client imports `packages/core` through the `@bountiful/core` alias; nothing in `vendor/` is patched |
| `scripts/android.sh` | Build, install and launch the APK |

## Ports

| Port | Bind | Who uses it |
| --- | --- | --- |
| 7420 | LAN | Browser decks (plain HTTP and WebSocket) and USB mode through `adb reverse` |
| 7443 | LAN | The app, over TLS with a self-signed certificate whose SPKI SHA-256 is pinned |
| 7421 | 127.0.0.1 | `tessel-hook`, the pair page and the PC settings window |

All three can be changed on the command line and must differ.

## Bluetooth link

The host advertises an RFCOMM service (UUID `5e7d6c3a-1b2f-4c8e-9a41-7e55e1a7d001`, encryption
required; `crates/tessel-host/src/bt.rs`). On the tablet, `BtLink.kt` connects to the paired PC
and listens on `127.0.0.1:7420` and `:7443` only while the link is up, carrying each connection as
a stream (`crates/tessel-link`, spec in `docs/superpowers/specs/2026-12-11-tessel-bluetooth-design.md`).
So it works like a wireless `adb reverse`: the relay and notify service connect to `127.0.0.1`,
and TLS with the pinned key runs end to end over it.

## Pairing and keys

- The pair page shows a 6-digit code (one use, 5 minutes) and a QR link
  `http://<ip>:7420/#pair=<code>&fp=<pin>&id=<host id>&tls=7443`. Browsers only read `pair`.
- `/api/pair` returns a device token. Tokens are stored hashed in `devices.toml`.
- On first run the host writes `tls-cert.der`, `tls-key.der` and `host-id` to the config folder,
  readable only by the current user. The fingerprint is never advertised over mDNS; the pin comes
  only from the QR (or, when pairing by typed address, from the first answer).
- mDNS advertises `_tessel._tcp` with the host `id` and TLS port, so the relay can find the same
  host after an IP change and prove its key before using it.

## Deck protocol

The deck opens `/ws?token=…` (role `deck`). The host sends a full **snapshot** (pages, theme,
wallpaper, lyrics look, agents) on connect and after each change, plus live widget data. The deck
sends presses, navigation, edit operations, agent decisions and subscriptions such as
`lyrics_sub`. Types live in `crates/tessel-host/src/protocol.rs` and `client/src/lib/protocol.ts`.

The notify service connects with `role=notify`. It only receives the list of waiting permission
requests and may only send `agent_decision`. The host refuses an Allow from it for requests that
need a hold.

## Config and editing

Edits from the tablet or the PC window become edit operations on the host. The host validates
them, writes the TOML files, records an undo entry in `history/`, and broadcasts a new snapshot.
Hand edits to the files are hot-reloaded; an invalid file keeps the last good config and shows
the error on every deck.

## Design notes

Specs, plans and handoffs for each milestone are in [docs/superpowers](../superpowers/).
