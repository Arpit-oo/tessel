# Tessel Bluetooth link: design

Date: 2026-12-11. Status: approved by Arpit ("do it, final build").

## Intent

Use the tablet without a cable and without a shared Wi-Fi (campus Wi-Fi blocks device-to-device
traffic). Priority: always-on Claude approvals, including from the lock screen, so reconnects and
battery matter more than raw speed.

## Goals

- Deck, approvals (app open, background or locked) and editing over Bluetooth Classic.
- Nothing above the transport changes: same pairing code, same pinned TLS, same token checks.
- One pairing works over USB (`adb reverse`) and Bluetooth: both serve the tablet's
  `127.0.0.1:7420` / `127.0.0.1:7443`.

## Non-goals

- BLE (too slow). iOS. Automatic Wi-Fi ↔ Bluetooth switching (later). Bluetooth on browser decks.

## Anti-goals

- Any path where Bluetooth weakens security: TLS + SPKI pin stay end-to-end; Bluetooth is a pipe.
- Holding `127.0.0.1:7420/7443` on the tablet while the Bluetooth link is down (it would block a
  plugged-in cable's `adb reverse`).

## Approaches considered

1. **Wireless `adb reverse` (chosen).** A Kotlin bridge on the tablet listens on
   `127.0.0.1:7420/7443` and multiplexes every connection over one RFCOMM socket to the PC; the
   PC opens each stream to its own `127.0.0.1:<port>`. Relay, client, pairing and notify service
   are unchanged, and the bridge lives in the process the foreground service keeps alive, so
   lock-screen approvals work after a reboot with the app closed.
2. Mux in the Rust relay with a raw RFCOMM pipe from Kotlin. Shares Rust code both sides, but the
   Rust side does not run when only the notify service is alive (boot, app closed), so approvals
   over Bluetooth would need the app open. Rejected.
3. Bluetooth PAN (tethering). No code, but the Tab A8 Wi-Fi model may not offer it and it is
   flaky on Windows. Documented as an experiment only.

## Link protocol (tessel-link v1)

One RFCOMM stream, frames `type:u8 | stream:u32 BE | len:u16 BE | payload[len]`, payload ≤ 16 KiB.

| Type | Name | Direction | Payload |
|---|---|---|---|
| 0 | HELLO | both, stream 0, first frame | `TSLK` + version `1` |
| 1 | OPEN | tablet → PC | target `u8`: 0 = plain port (7420), 1 = TLS port (7443) |
| 2 | DATA | both | bytes |
| 3 | FIN | both | none: sender finished writing (half close) |
| 4 | RST | both | none: abort stream |
| 5 | WINDOW | both | `u32` credit in bytes |
| 6 | PING | tablet → PC, stream 0 | 8 bytes |
| 7 | PONG | PC → tablet, stream 0 | echo |

- Stream ids are chosen by the tablet (nonzero, increasing). Only the tablet opens streams.
- Flow control per stream: each side may have at most 256 KiB of DATA not yet credited; the
  receiver sends WINDOW after writing bytes to its local socket. A slow socket never stalls the
  other streams.
- Liveness: tablet PINGs every 15 s; either side drops the link after 45 s of silence.
- Unknown frame types close the link (version mismatch shows in HELLO first).

## PC side

- New crate `crates/tessel-link`: frame codec and the PC-side `serve()` engine over any
  `AsyncRead + AsyncWrite`; tested over in-memory pipes with a Rust test client.
- `tessel-host/src/bt.rs` (Windows): WinRT `RfcommServiceProvider` with service UUID
  `5e7d6c3a-1b2f-4c8e-9a41-7e55e1a7d001`, `StreamSocketListener`, encryption required. Each
  accepted socket is bridged to tokio and handed to `serve()` with targets `127.0.0.1:<lan port>`
  and `127.0.0.1:<tls port>`. Starts with the host; `--no-bluetooth` turns it off. No adapter or
  Bluetooth off → logged, host runs normally, retried every 30 s.

## Tablet side

- `BtLink.kt` in the notify plugin: bonded device address in prefs. Connects a secure RFCOMM
  socket (needs the OS-level bond), exchanges HELLO, then binds `127.0.0.1:7420` and `:7443`
  (retries every 3 s if `adb reverse` holds them). Down link → listeners closed, reconnect with
  backoff 2 s → 30 s.
- Started by the plugin (`bt_start`) and by `NotifyService.onCreate` when an address is saved.
- Commands: `bt_permission`, `bt_devices` (bonded list), `bt_start {address}`, `bt_stop`,
  `bt_status`.
- Permissions: `BLUETOOTH_CONNECT` (Android 12+, runtime), `BLUETOOTH` (≤ 11).

## Client

- Connect screen: **Bluetooth** button next to USB → asks permission → list of paired devices →
  pick the PC → link starts → address becomes `127.0.0.1` → type the code. Pairing then follows
  the existing typed-address path (TLS, pin from the PC's answer).
- Settings: Bluetooth line (device, state) with Turn off. Switch PC / Unpair stop the link.

## Left to the builder

Thread layout in Kotlin, WinRT ↔ tokio bridging, exact UI copy, tests.
