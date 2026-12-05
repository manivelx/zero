# ZERO command-model build handoff

**Current state:** Rust trainer, prompted real-voice collector, shared audio frontend, MLIR exporter, Phoenix batch evaluator and live assistant are implemented. The physical Phoenix fused-matmul smoke test has already passed. No personal speech corpus has been recorded, no trained command model exists yet, and no final model acceptance is claimed.

## Tomorrow: collect the real voice corpus

Run from the repository root on CachyOS:

\`\`\`sh
bash scripts/model/record-personal-command-corpus.sh "$HOME/zero-speech-data" owner-01 10 2
\`\`\`

- Captures 360 real microphone utterances: 20 training, 10 validation and 10 test examples per class.
- Uses 360 curated text prompts, with disjoint text across train/validation/test; the training examples are the user's real microphone recordings, not generated audio.
- Records the user's actual voice as local PCM16 WAV. No TTS or synthetic audio is used.
- Writes \`~/zero-speech-data/manifest.tsv\` and \`audio/\`; nothing is uploaded or committed.
- The same anonymized speaker ID is used across distinct recording sessions. This is session-independent personal-voice evaluation, not multi-speaker generalization.
- The collector retries missed or overlong phrases up to three times.

If you want a shorter initial corpus, pass \`1\` as the fourth argument for one training session (270 utterances). The trainer still requires at least 10 samples per class in each split.

## Train, compile and evaluate

After recording completes:

\`\`\`sh
bash scripts/model/build-zero-command-model.sh \\
  "$HOME/zero-speech-data" \\
  "$HOME/zero-speech-data/manifest.tsv" \\
  100 20261205 session-independent
\`\`\`

This runs trainer formatting/tests, trains the candidate, exports the \`.zmodel\`, normalization sidecar and MLIR, compiles for \`amdxdna/npu1_4col\`, then loads the compiled model once and evaluates every held-out WAV on the physical Phoenix NPU.

Reports are written under \`~/Downloads/zero-complete-model-build-*\`, with separate training, compiler and NPU evaluation reports. The compiler defaults to 1×1 geometry; if a compiler topology issue is observed, preserve the report and inspect it before changing geometry. The script also supports \`ZERO_PHOENIX_ROWS\` and \`ZERO_PHOENIX_COLS\`.

Review test accuracy, false-accept rate, false-reject rate, per-class precision/recall, confusion matrix and NPU dispatch latency. A successful dispatch evaluation does not automatically mean the model is good enough; \`MODEL_ACCEPTANCE=NOT_CLAIMED\` remains intentional.

## Start the live assistant

Only after reviewing the NPU test metrics, use the exact \`LIVE_ASSISTANT_COMMAND\` printed in the build report. The launcher requires the successful NPU evaluation \`RESULT.txt\`.

The live loop is:

\`PipeWire → VAD → shared PCM16-consistent DSP → normalization → Phoenix NPU model → typed intent router → allowlisted Linux skills\`.

- No CPU/GPU inference fallback or external inference API.
- Unknown/low-margin output is rejected by the NPU graph.
- Shutdown and restart require exact typed confirmation.
- Local feedback prefers an already-installed \`spd-say\` or \`espeak-ng\`, then falls back to a short beep via \`pw-play\` or \`aplay\`; microphone input is suppressed briefly during feedback to avoid loops.
- No kernel, driver, firmware, boot, permission or desktop configuration changes are made.

## What remains unproven

The model has not yet been trained on your recordings, the generated model graph has not yet been compiled, and the complete live assistant has not yet been run on your PC. Those are the next hardware-dependent gates.
