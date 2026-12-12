# ZERO Linux Skill Adapter

**Status:** allowlisted Rust process adapter implemented with verified time, media, volume and logind lock-state postconditions; terminal-window and power-transition host acceptance remains pending.

The Rust adapter accepts only an AuthorizedIntent issued by zero-core's confirmation gate. It does not accept shell strings, transcript text, model logits or arbitrary parameters.

## Implemented allowlist

| Typed intent | Fixed operation |
|---|---|
| ShowTime | date +%H:%M; validates the returned 24-hour `HH:MM` value |
| MediaPlayPause | Reads player state, runs playerctl play-pause, and verifies the expected resulting state |
| VolumeUp | Reads volume, applies `5%+`, re-reads it and requires a valid increase |
| VolumeDown | Reads volume, applies `5%-`, re-reads it and requires a valid decrease |
| OpenTerminal | First available of konsole, kitty, foot, alacritty, xterm |
| LockScreen | loginctl lock-session, then poll the current session's LockedHint property; report success only when it becomes yes |
| Shutdown | systemctl --no-ask-password poweroff, only after exact confirmation |
| Restart | systemctl --no-ask-password reboot, only after exact confirmation |

All commands are invoked with std::process::Command and fixed argument arrays. No shell is used. Shutdown/restart rely on the operating system's normal authorization policy; ZERO never collects passwords or invokes sudo.

## Limits

- Time output is checked for valid 24-hour formatting; volume and media changes are checked against before/after state. LockScreen verifies `LockedHint=yes` after logind sends the Lock() signal. The active desktop/session locker must handle that signal and set the hint; otherwise ZERO reports failure instead of claiming success. Terminal-window and power-transition postconditions still require host validation.
- Time/volume output is captured as local status text; text-to-speech is not connected. v1 feedback is a local beep.
- Terminal choice is a fixed allowlist and may fail if none is installed.
- Media requires playerctl and a compatible MPRIS player.
- PipeWire capture, trained model, NPU runtime integration and end-to-end hardware tests remain separate release gates.


Systemd logind session-lock behavior and `LockedHint` are documented at https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html; the `loginctl show-session self`, `lock-session` and `--value` CLI semantics are documented at https://www.freedesktop.org/software/systemd/man/latest/loginctl.html.


## Subprocess execution limits

`SystemProcessRunner` (the only implementation that touches the machine) enforces the following. The typed-intent, `AuthorizedIntent` and confirmation architecture is unchanged; these limits sit below it.

- **Deadline.** Every `run` has a 10 second wall-clock limit. On expiry the child is killed and reaped, and the skill fails with "outcome is unknown". A hung `playerctl`, `wpctl` or `pw-play` can no longer freeze the assistant.
- **Closed stdin.** Children cannot read the assistant's terminal, so a polkit or password prompt cannot hang the session. `systemctl` is additionally started with `--no-ask-password`, so an unauthorised power action fails instead of prompting.
- **Bounded output.** Captured stdout/stderr is capped at 64 KiB per stream; pipes are always drained.
- **Trusted resolution for system control.** `systemctl` and `loginctl` are resolved only from `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`; the inherited `PATH` is never consulted for them, and `LD_PRELOAD`, `LD_LIBRARY_PATH` and `LD_AUDIT` are removed from their environment. Desktop programs (`playerctl`, `wpctl`, terminals) still resolve through `PATH`, so user-installed players and terminals keep working. Relative and empty `PATH` entries are ignored.
- **No zombies.** Spawned terminals get null stdio and are reaped by a background thread.

Limits that remain: a timed-out child's own descendants are not killed (only the child is), and a terminal that outlives the assistant is not tracked.
