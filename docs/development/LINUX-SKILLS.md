# ZERO Linux Skill Adapter

**Status:** allowlisted Rust process adapter implemented with verified time, media and volume postconditions; hardware/model-to-skill end-to-end acceptance remains pending.

The Rust adapter accepts only an AuthorizedIntent issued by zero-core's confirmation gate. It does not accept shell strings, transcript text, model logits or arbitrary parameters.

## Implemented allowlist

| Typed intent | Fixed operation |
|---|---|
| ShowTime | date +%H:%M; validates the returned 24-hour `HH:MM` value |
| MediaPlayPause | Reads player state, runs playerctl play-pause, and verifies the expected resulting state |
| VolumeUp | Reads volume, applies `5%+`, re-reads it and requires a valid increase |
| VolumeDown | Reads volume, applies `5%-`, re-reads it and requires a valid decrease |
| OpenTerminal | First available of konsole, kitty, foot, alacritty, xterm |
| LockScreen | loginctl lock-session |
| Shutdown | systemctl poweroff, only after exact confirmation |
| Restart | systemctl reboot, only after exact confirmation |

All commands are invoked with std::process::Command and fixed argument arrays. No shell is used. Shutdown/restart rely on the operating system's normal authorization policy; ZERO never collects passwords or invokes sudo.

## Limits

- Time output is checked for valid 24-hour formatting; volume and media changes are checked against before/after state. Lock-screen, terminal-window and power-transition postconditions are not independently verified yet.
- Time/volume output is captured as local status text; text-to-speech is not connected. v1 feedback is a local beep.
- Terminal choice is a fixed allowlist and may fail if none is installed.
- Media requires playerctl and a compatible MPRIS player.
- PipeWire capture, trained model, NPU runtime integration and end-to-end hardware tests remain separate release gates.
