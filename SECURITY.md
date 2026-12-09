# Security policy

Tessel controls a PC: a paired device can press keys, type text and launch programs. Security
bugs matter a lot here, so thank you for looking.

## Reporting a problem

**Please don't open a public issue for a security problem.**

Report it privately through GitHub: open the repository's **Security** tab and choose
**Report a vulnerability**
([direct link](https://github.com/Arpit-oo/tessel/security/advisories/new)). Only the maintainer
can see the report.

Please include:

- what an attacker can do, and what they need first (same Wi-Fi, a paired device, a program on
  the PC, physical access to the tablet…)
- steps to reproduce, and the Tessel version or commit
- whether it affects the app, browser decks, the PC host, the hook or the relay

You should get a first answer within a week. Fixes are released before details are made public,
and you will be credited if you want to be.

## What counts

Examples of things we want to hear about:

- controlling the PC, or reading card actions, without being paired
- getting around the pinned TLS key in the app, or the hold needed to allow `Bash`
- reaching the PC settings window or the hook port from another machine
- anything that leaks a device token

Known limits that are documented and not bugs:

- Browser decks use plain HTTP on port 7420. Someone who can watch the Wi-Fi traffic can copy a
  browser deck's key. Use the app, or USB mode, on networks you don't trust.
- Any program running as you on the PC can use the loopback port (7421).
- A paired device has full control of the PC by design.

## Supported versions

Only the latest release (and `main`) gets security fixes.
