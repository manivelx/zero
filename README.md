# ZERO

Hold a key, speak, let go. ZERO runs the command or types what you said.
Everything happens on this PC; no audio or transcript is stored.

| Key | Does |
| --- | --- |
| F8 (hold 2 s while asleep) | wake: ZERO says hello and listens |
| F8 (hold, while awake) | spoken command |
| F9 (hold) | dictation into the focused window |
| F10 | cancel |

Commands: volume up, down, mute, "set volume to 30"; brightness; play, pause,
next, previous; "open Firefox"; "open terminal"; "workspace 3"; "what time is
it"; lock the screen; shut down and restart (each asks you to say "confirm").

## Where things run

Speech recognition is Parakeet TDT 0.6B v2. Its 24 encoder layers run on the
AMD Phoenix NPU. Audio features, the first downsampling step and the decoder run
on the CPU. Moving those to the NPU too is the goal and is not done yet. If the
NPU fails, ZERO stops listening and says so; it never switches to the CPU.
Spoken replies are clips generated once during setup.

## Install

Needs `xrt`, `xrt-plugin-amdxdna` (matching versions), PipeWire, `libnotify`,
`xdotool` and Rust.

    scripts/setup.sh

The NPU buffers need locked memory. For one terminal:
`sudo prlimit --pid $fish_pid --memlock=unlimited`. To make it permanent, add
`your-user - memlock unlimited` to `/etc/security/limits.d/90-zero-npu.conf`
and log in again.

## Use

    zero daemon

## Start with your session

Once, after `scripts/setup.sh`:

    scripts/autostart.sh           # `scripts/autostart.sh remove` undoes it

Then log out and in. ZERO starts asleep, with no speech model in RAM. Hold F8
for 2 seconds and it says hello, listens, and stops when you stop speaking.
It stays awake until you say "go to sleep". `ZERO_WAKE_HOLD_MS` changes the
hold; `ZERO_AWAKE_SECONDS=600` would make it sleep after 10 unused minutes, and
`ZERO_START_AWAKE=1` starts it awake.

### "Hey Zero"

While awake, say "Hey Zero, open Firefox". After a request you can say the next
one without the name for a few seconds. The detector runs on the CPU, keeps the
last two seconds of sound in RAM and nothing else. It watches a wired or USB
microphone; a Bluetooth headset is left alone, because watching it would keep
it in call-quality sound. `ZERO_WAKE_DEVICE` names another source (`off` turns
the phrase off) and `ZERO_WAKE_THRESHOLD` (0.25) is higher to wake less easily.

### Headset button

    scripts/headset.sh             # `scripts/headset.sh remove` undoes it

A long press on a Bluetooth headset then wakes ZERO, using the headset's own
microphone. This installs a small root-owned program that may read Bluetooth
traffic (`CAP_NET_RAW`) and runs as you; it looks for the button's message and
saves nothing.

### The pill and the settings app

A small pill at the bottom of the screen shows listening, what was heard and
what happened. `zero settings` (or "ZERO" in the app launcher) changes the
settings above; they are kept in `~/.config/zero/config`. Both need Qt 6;
without it ZERO uses notifications.

### Reminders and songs

"Remind me to stretch in 20 minutes", "remind me at 5 pm to call home", "what
are my reminders", "cancel my reminders". "Play <name>" and "stop the song":
with `mpv` and `yt-dlp` installed the song plays in the background, otherwise
the browser shows the search.

Other keys: set `ZERO_KEY_COMMAND`, `ZERO_KEY_DICTATE` or `ZERO_KEY_CANCEL` to
F1-F12, Pause, Scroll_Lock, Menu, Control_R or Alt_R. `zero toggle` and
`zero dictate` work as ordinary desktop shortcuts if a key cannot be grabbed.

The speech model leaves RAM after 2 minutes without use and loads again on the
next key press, so that one answer is slower. `ZERO_IDLE_SECONDS` changes the
time; 0 keeps it loaded.

`zero status` shows the last result, `zero transcribe file.wav` prints what the
model hears, and `zero eval <dataset>` scores recorded validation clips without
running anything.

## Agent mode

Anything the fixed commands do not match goes to a small intent classifier. It
only names the action; code reads every value (amounts, times, names, addresses)
from the request.

Runs at once: volume, brightness, media, workspaces, opening apps, files and web
pages, searches and timers. Waits for a spoken "confirm": power, lock and typing.
Say "undo" to take back a volume, brightness, media or workspace change where
ZERO knows how. When the classifier is only half sure (0.5 up to its cut-off),
ZERO asks "Did you mean ...?" and does nothing until you say "confirm".

To make the model, open `training/zero_intent.ipynb` in Google Colab with a GPU
and upload rows of `request<TAB>expected_tool<TAB>argument`. Then:

    mkdir -p ~/.local/share/zero/intent
    bsdtar -xf ~/Downloads/zero-intent.zip -C ~/.local/share/zero/intent
    zero agent "nudge the loudness up by five"    # shows, runs nothing
    zero agent-eval tests/agent_requests.tsv

## Not built yet

Screen context, connectors, and live spoken answers.

## Credits

The NPU program and model bundle come from
[ryzenai-npu-lab](https://github.com/AbhiramJayasankar/ryzenai-npu-lab) (MIT).
Parakeet is by NVIDIA (CC BY 4.0); the reply voice is Kokoro (Apache-2.0).
