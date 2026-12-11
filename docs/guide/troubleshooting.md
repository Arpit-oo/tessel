# Troubleshooting

[Back to the README](../../README.md)

## The tablet can't reach the PC

- **Firewall.** On the first run Windows asks whether Tessel may use the network. Allow it on
  **private networks**. If you dismissed the prompt, open *Windows Security → Firewall & network
  protection → Allow an app through firewall* and tick Tessel for Private. Make sure Windows treats
  your Wi-Fi as a *Private* network.
- **Same Wi-Fi.** Guest networks and "AP isolation" block device-to-device traffic.
- **Wrong address in the QR code** (for example a VPN or a virtual adapter). The pair page lists
  other addresses under "Not connecting? Try …". Type one in the app with the code.
- **Still stuck?** Use USB: connect the cable, run `adb reverse tcp:7420 tcp:7420`, tap **USB**.

## Bluetooth won't connect

- Pair the tablet and the PC in the system Bluetooth settings first; the app only lists paired
  devices.
- Tessel must be running on the PC, and not started with `--no-bluetooth`. The log says
  `bluetooth: link service up` when it is ready.
- Bluetooth on both, PC in range (a few metres, fewer through walls).
- Android 12 and newer: allow *Nearby devices* for Tessel.
- "USB cable in use meanwhile": a cable's `adb reverse` holds the ports; the deck uses the cable
  until you unplug it, then Bluetooth takes over.
- The other way round: while Bluetooth is up it holds the ports, so `adb reverse` says
  `cannot bind listener: Address already in use`. Nothing is wrong; the deck keeps using
  Bluetooth. Turn the link off in Settings if you want the cable instead.
- The app is stuck on "Waiting for your PC…": tap **Switch PC** under it to pick USB, Bluetooth or
  another address.

## "Security check failed: the PC key changed"

The PC answered with a different key from the one the app pinned. That happens if Tessel's config
folder was reset (the key lives in `tls-cert.der` and `tls-key.der`) or if it is a different PC.
If you know why, scan the QR code on the PC again to pair with the new key. If you don't, don't
pair: something else may be answering on that address.

## The PC moved to another IP address

The app looks for the PC on the network (mDNS) and checks its key before it uses the new address.
If your network blocks mDNS, pair again with the QR code.

## "Port 7420 is in use"

Another program uses the port. Close it, or start Tessel with `--lan-port`, `--tls-port` or
`--loopback-port`. For another loopback port, also set `TESSEL_LOOPBACK_PORT` for `tessel-hook`.

## Keys don't reach an app

If the focused window runs as administrator, Windows blocks input from Tessel (the deck shows a
banner). Run that app normally, or run Tessel as administrator.

## No lock-screen approvals

- Allow notifications for Tessel in Android settings.
- Some phones stop background apps to save battery. Set Tessel's battery use to *Unrestricted*.

## No lyrics

- Check `[lyrics] enabled` in `tessel.toml` (it is on by default).
- The PC needs internet access to reach lrclib.net.
- Not every song has synced lyrics. Those show plain text or "No lyrics for this song".

## A config file has an error

Tessel keeps the last good config and shows the file and line on the deck. Fix the line and save;
the deck reloads.

## Logs

With a terminal, logs go there. Otherwise they go to `%APPDATA%\Tessel\tessel.log`. Set
`RUST_LOG=debug` for more detail.
