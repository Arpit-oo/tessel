# Tessel M3 handoff — small APK, lyrics, lock-screen approvals, encrypted app link

Branch `tessel-m3`, built from main `5086e62`. Spec: `specs/2026-12-08-tessel-m3-design.md`.
Plan: `plans/2026-12-08-tessel-m3.md`.

## What shipped

| Part | What it does |
| --- | --- |
| Small signed APK | arm64-only, R8 + resource shrinking, Rust `opt-level = "s"` + LTO. 11 MB (debug was 139 MB). `scripts/android.sh --release`. Keystore lives in `%USERPROFILE%\.tessel-signing\`, never in the repo. |
| Lyrics | Host fetches synced lyrics from LRCLIB only while a deck is subscribed (50-entry cache, 6 s timeout). Client renders them with the Bountiful Lyrics submodule (`vendor/bountiful-lyrics`): 11 styles, Fisheye and Texting featured, frosted / grain / cinematic / ambient backdrops, edge glow. Lyrics screen + lyrics card. `[lyrics] enabled = false` turns it off. |
| M2b lock-screen approvals | Kotlin foreground service keeps its own WebSocket to the PC. A Claude Code permission request becomes a heads-up notification with Deny / Allow. Bash-class tools open the app for hold-to-allow; read/edit/web tools allow in one tap. Survives the app being swiped away; boot receiver; Doze watchdog alarm. |
| M2c encrypted app link | Host serves TLS on 7443 with a self-signed key. The QR carries the key fingerprint; a typed address pins the key on first contact. App traffic goes through an in-app loopback relay (`crates/tessel-relay`) that only accepts the pinned key. If the PC's address changes, the relay and the notify service re-find it over mDNS by host id. Browser decks keep plain HTTP on 7420. |
| Repo polish | Mascot "Grout" (`assets/brand/`), new README, `docs/guide/`, `docs/dev/`, MIT licence, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, issue templates, device screenshots in `docs/media/`. |

## Verified (2026-12-09)

- `cargo test --workspace -j 1`: all pass, 2 ignored. Client vitest: 240/240. Client build OK.
- Release APK built (Kotlin, R8, aarch64 ring) and installed on the Galaxy Tab A8 (SM-X205, Android 14).
- Typed-address pairing (over `adb reverse` 7420 + 7443): key pinned, every deck request went over TLS
  7443, Settings shows "Encrypted (key learned on first connect)".
- Notify service connected over TLS. App in background → Bash request posted a notification
  (importance high, Deny + Allow…). Tapping **Deny** returned `{"decision":"deny"}` to the hook.
- Agents screen: countdown ring, Deny, hold-to-allow. Presets Ember / Synth / Paper / Mono switch live.
- Browser deck on plain `http://<pc>:7420` still loads.

## Not verified on a device

The PC and tablet were on a campus Wi-Fi that blocks client-to-client traffic (the tablet can't
even ping the PC), so everything that needs the tablet to reach the PC over Wi-Fi is untested:

1. QR-pinned pairing with the camera (unit-tested; the camera flow worked in M2).
2. IP-change re-find: app relay and notify service finding the PC at a new address via mDNS.
3. Impostor host (same mDNS name, different key) being refused.
4. Real mDNS browsing and the Android MulticastLock in practice.
5. A true screen-locked state: the test tablet never showed its keyguard after `adb` sleep, so the
   locked test used "app in background", which goes through the same notification path.

To test at home: same Wi-Fi for PC and tablet, set the network to **Private** in Windows, scan the
QR from tray → Pair, lock the tablet, trigger a permission prompt. For re-find, restart the host
with `--lan-port 7520 --tls-port 7543` (or renew the PC's DHCP lease) and check the app reconnects
within ~10 s without re-pairing.

## Rulings made without you

1. Per-device lyrics look lives in `tessel.toml` `[devices.<name>.lyrics]`, like other per-device
   settings. If wrong: move the keys.
2. Screenshots with real lyrics or song titles are never committed (copyright). The README has no
   lyric screenshots until demo lyrics exist.
3. Lock-screen **Allow** for non-Bash tools (Edit, Write, WebFetch…) is one tap without unlocking;
   Bash-class tools need unlock + hold. If wrong: someone holding your locked tablet can approve a
   file edit. Adding "require unlock" is a one-line Android change.
4. M2c marked complete with the Wi-Fi items above untested, because the network blocked them.
5. Screenshots that could not be captured honestly (demo GIF, lyric demos, edit mode, card editor,
   processes, PC settings) were removed from the README/guides instead of left as broken images.
   `docs/media/SHOTLIST.md` still lists them.

## Your to-dos

- Back up `%USERPROFILE%\.tessel-signing\` (keystore + passwords). Losing it means users must
  uninstall to update.
- Turn on GitHub **Private vulnerability reporting** (repo Settings → Code security).
- `git push` in `C:\code\bountifullyrics` (commit `70bff26` is local only), then bump the submodule.
- Run the "Not verified" checks above on a home network.
