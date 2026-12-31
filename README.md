# ZERO

Hold a key, speak, let go. ZERO runs the command or types what you said.
Everything happens on this PC; no audio or transcript is stored.

| Key | Does |
| --- | --- |
| F8 (hold) | spoken command |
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

To start it with the desktop, keep its output in RAM:

    zero daemon >$XDG_RUNTIME_DIR/zero.log 2>&1 &

Other keys: set `ZERO_KEY_COMMAND`, `ZERO_KEY_DICTATE` or `ZERO_KEY_CANCEL` to
F1-F12, Pause, Scroll_Lock, Menu, Control_R or Alt_R. `zero toggle` and
`zero dictate` work as ordinary desktop shortcuts if a key cannot be grabbed.

The speech model leaves RAM after 2 minutes without use and loads again on the
next key press, so that one answer is slower. `ZERO_IDLE_SECONDS` changes the
time; 0 keeps it loaded.

`zero status` shows the last result, `zero transcribe file.wav` prints what the
model hears, and `zero eval <dataset>` scores recorded validation clips without
running anything.

## Agent mode (being tested)

A small local model picks a tool for free-form requests. So far it only answers;
nothing is run. It needs `llama-cpp` and about 1 GB of memory:

    llama-server -hf unsloth/Qwen3.5-0.8B-GGUF:Q4_K_M --no-mmproj --ctx-size 2048 -np 1 --cache-ram 0 --port 8080
    zero agent-eval tests/agent_requests.tsv

The model only chooses the tool. Code reads the value (amounts, times, names,
addresses, words to type) from the request, and drops choices that the words do
not support (refusals, things only mentioned).

### Training ZERO's own model

Open `training/zero_tune.ipynb` in Google Colab with a GPU and upload rows of
`request<TAB>expected_tool<TAB>argument`. It gives `zero-270m-q8.gguf`:

    llama-server -m zero-270m-q8.gguf --ctx-size 512 -np 1 --cache-ram 0 --port 8080
    ZERO_AGENT_TUNED=1 zero agent-eval tests/agent_requests.tsv

## Not built yet

Running the agent's choices, screen context, reminders, connectors, and live
spoken answers.

## Credits

The NPU program and model bundle come from
[ryzenai-npu-lab](https://github.com/AbhiramJayasankar/ryzenai-npu-lab) (MIT).
Parakeet is by NVIDIA (CC BY 4.0); the reply voice is Kokoro (Apache-2.0).
