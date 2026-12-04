# ZERO Linux Skill Adapter

**Status:** first allowlisted process adapter implemented; hardware/model-to-skill end-to-end acceptance remains pending.

The Rust adapter accepts only an AuthorizedIntent issued by zero-core's confirmation gate. It does not accept shell strings, transcript text, model logits or arbitrary parameters.

## Implemented allowlist

| Typed intent | Fixed operation |
|---|---|
| ShowTime | date +%H:%M |
| MediaPlayPause | playerctl play-pause |
| VolumeUp | wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%+, then query volume |
| VolumeDown | wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-, then query volume |
| OpenTerminal | First available of konsole, kitty, foot, alacritty, xterm |
| LockScreen | loginctl lock-session |
| Shutdown | systemctl poweroff, only after exact confirmation |
| Restart | systemctl reboot, only after exact confirmation |

All commands are invoked with std::process::Command and fixed argument arrays. No shell is used. Shutdown/restart rely on the operating system's normal authorization policy; ZERO never collects passwords or invokes sudo.

## Limits

- The adapter reports command success, not a verified desktop/audio state for every operation.
- Time/volume output is captured as local status text; text-to-speech is not yet connected.
- Terminal choice is a fixed allowlist and may fail if none is installed.
- Media requires playerctl and a compatible MPRIS player.
- PipeWire capture, trained model, NPU runtime integration and end-to-end hardware tests remain separate release gates.
