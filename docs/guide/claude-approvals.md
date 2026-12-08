# Claude Code approvals

[Back to the README](../../README.md)

Tessel puts Claude Code's permission prompts on your tablet, so you can answer them without going
back to the terminal.

![A permission request on the Agents screen](../media/approval.png)

## Set it up

1. Keep `tessel-hook.exe` next to `tessel.exe`.
2. Run `tessel install-hooks`, or use tray → **Install Claude hooks**. It adds Tessel's hooks to
   `~/.claude/settings.json` and backs the file up first. Use `--settings <path>` for another
   settings file.
3. Restart any Claude Code sessions that are already running.

## Answer on the deck

Requests appear on the **Agents** screen (the robot button, or an Agents card). It also lists
your Claude Code sessions and what each one is doing.

- **Deny** is one tap.
- **Allow** is one tap for `Read`, `Glob`, `Grep`, `Edit`, `Write`, `MultiEdit`, `NotebookEdit`,
  `WebFetch` and `WebSearch`.
- Everything else, including `Bash`, needs a **600 ms hold** on Allow. So does any request whose
  summary was too long to show in full.
- A request waits 20 seconds for an answer. After that it goes back to Claude Code's own prompt in
  the terminal, and the card shows "Answered in terminal".

## Answer from the lock screen

New in M3; still being tested on devices. When the tablet is locked or the app is in the background, a notification with **Allow** and
**Deny** appears (Android asks for notification permission the first time).

- **Deny** always works from the notification.
- **Allow** works from the notification for the one-tap tools above.
- For `Bash`-class requests the notification opens the app: unlock, then hold Allow. The PC
  refuses a lock-screen Allow for these too, so a changed app can't skip the hold.

A small "Tessel connected" notification stays while the app keeps this link open. Unpairing stops
it.

![Allow and Deny on the lock screen](../media/approval-locked.png)

## What Tessel never does

Tessel never allows anything on its own. If no device is connected, or Tessel isn't running,
Claude Code shows its normal terminal prompt. Quitting Tessel hands any waiting prompts back to the
terminal.
