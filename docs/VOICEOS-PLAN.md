# ZERO voice plan (written 2026-12-29)

Goal: ZERO as our own local voice layer for the owner's desktop, modelled on what
VoiceOS does (voice commands, dictation, agent actions). Behaviour only: no
VoiceOS code, name or assets. NPU execution is a goal for later, not a gate for
now.

This plan proposes changes to the NPU-only rule in USER-DECISIONS.md, STATUS.md
and ARCHITECTURE.md (CPU allowed until the NPU track catches up). The owner said
he wants NPU use "one day"; confirm the rule change before editing those files.

## Where things stand

- Branch `claude/npu-v1`, tool `tools/zero-npu1` (binary `zero`): typed commands,
  old one-matmul NPU classifier (`listen`), and `stt-eval` (Parakeet TDT 0.6B v2
  int8 on CPU via sherpa-onnx, strict text rules in `intent.rs`).
- Owner's PC, 122 validation clips: Parakeet 73 right, 48 missed, 1 wrong
  (harmless), 0.06 s per clip. Old classifier: 41 right. Weakest: lock screen
  2/10, volume down 3/10, mostly misheard words.
- `zero listen` still uses the old classifier.
- Owner's clone `~/Projects/zero` (audit/reviewed-fixes) has uncommitted trainer
  work: never touch it. New code is run from the worktree `~/Projects/zero-v1`.

## Research notes (checked 2026-12-28/29; re-check before relying on them)

- VoiceOS uses cloud processing: https://www.voiceos.com/blog/voice-for-every-app
- Handy (MIT, Rust/Tauri) already does offline push-to-talk dictation with
  Parakeet/Whisper on X11: https://github.com/cjpais/Handy . Voxtype is similar:
  https://voxtype.io/ . Study them; if code is reused, keep licence and credit.
- Whisper encoder runs on XDNA1 (decoder on CPU):
  https://github.com/drakosha/whisper-xdna (MIT). A Rust port exists in a fork:
  https://github.com/felipe-NR/voxtype/issues/1 . Its large-v3-turbo figures are
  seconds per clip, slower than an iGPU. Expect the NPU to be slower than the
  current CPU Parakeet.
- No ready Parakeet-on-XDNA1 path was found.
- AMD's LLM stacks do not support XDNA1. A community project runs 135M-0.5B
  models: https://github.com/dondetir/hawkpoint-npu-llm
- Small local tool-calling models: Qwen3.5 4B is often recommended (third-party
  tests, not verified by us).

## Design

    hotkey -> zero daemon (model stays in RAM) -> speech-to-text
      command key -> strict rules -> typed action allowlist -> notify
                     (later, if no rule matches: local LLM picks an allowed tool)
      dictate key -> light cleanup -> type into the focused window

- One Rust daemon, a small CLI (`zero voice start|stop|toggle`) over a socket in
  `$XDG_RUNTIME_DIR`. Any desktop integrates by binding keys to the CLI.
- Reuse what the repo has (`zero-core`, `zero-linux-skills`,
  `zero-audio-capture`) where it fits; check before writing new code.
- Model output is only ever text or a typed action, never a shell command.
  Power actions need explicit confirmation. Anything read from the screen, files
  or web is untrusted input to agent mode.

## Phases (each needs the owner's OK, then a real test on his PC)

0. **Pick the model.** Extend `stt-eval` to compare Parakeet v2, Parakeet v3 and
   a Whisper model on the existing 122 clips. No new recordings. Done when one is
   chosen by accuracy and time.
1. **Live commands.** Daemon plus hold-to-talk key (bspwm/sxhkd first), dry run
   first. Done: 20 spoken commands, no wrong action that changes anything, under
   about 0.5 s after release.
2. **Dictation.** Second key; types into the focused field (XTEST/xdotool, paste
   fallback). Done: works in Firefox, kitty and VS Code.
3. **MRX.** Keybinds and a listening indicator in the MRX shell. Read the MRX
   repo's IPC first; do not guess a plugin interface.
4. **Agent mode.** First measure a small local model on CPU with a fixed set of
   tool-calling tests. Build only if accuracy and delay are acceptable. Note that
   llama.cpp-style runtimes are C++.
5. **Connectors** (files, reminders, mail, calendar). Opt-in; online services
   need internet.

**NPU track (separate, never blocks the above):**
N1 reproduce Whisper tiny encoder on his Phoenix NPU (needs higher memlock);
N2 compare time, accuracy and power with CPU; N3 decide whether to use it, and
only then look at small LLM experiments.

## Owner's working rules

- Show a blueprint and wait for OK before implementing.
- Own branch; never merge for him.
- Commands for him: Fish, one line, batched; read-only checks first.
- Nothing that writes to the SSD repeatedly (logs, caches, transcripts).
- USER-DECISIONS.md says not to ask him for more recordings.
- Older decisions still standing unless he changes them: Indian English first,
  Tamil later, wake word "Hey Zero" deferred.
