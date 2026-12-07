# ZERO command model trainer

This standalone Rust package trains and evaluates the bounded ZERO v1 command classifier. It is deliberately outside the root Cargo workspace so its training dependencies and lockfile cannot alter the hardware/runtime workspace lockfile.

## Input manifest

The tab-separated manifest must have this exact header:

`sample_id	speaker_id	session_id	split	label	transcript	audio_path	source_id	license_id	consent_scope`

- `session_id` identifies one recording session and may not cross splits.
- `split` is `train`, `validation`, or `test`.
- `label` must match one of `models/manifests/command-v1.labels`.
- `audio_path` is relative to the dataset root and must resolve inside it.
- WAV audio must be PCM 16/24/32-bit or IEEE float32. It is converted to mono 16 kHz by the existing Rust audio feature crate.
- Default `speaker-independent` mode requires each speaker to appear in exactly one split. For a personal assistant trained on one consenting owner, `session-independent` mode permits the same anonymized speaker across all three splits but requires distinct recording sessions per split. It measures session-to-session stability, not generalization to other speakers.
- Every included row must carry a source, licence and consent-scope record.
- No raw recordings or private audio should be committed to Git.

## Record a real personal command corpus

The repository includes a PipeWire/VAD collector. It stores recordings locally and does not upload audio. Only record your own voice or voices for which explicit consent has been obtained.

For convenience, one script records two distinct training sessions plus separate validation and test sessions, with 10 real utterances per class in each:

```sh
bash scripts/model/record-personal-command-corpus.sh "$HOME/zero-speech-data" owner-01 10
```

It records 360 utterances in total by default (270 if you pass `1` as the fourth argument to use one training session). A private `.zero-recorder-session-state` file stores the generated session IDs; rerunning the same script with the same corpus settings reuses those IDs, allowing the collector to resume rather than creating another validation/test session. Do not delete or edit this state file during collection. Training, validation and test use disjoint phrase text so the held-out metrics do not simply memorize the prompts. If recording manually, always pass the exact same `--session-id` when resuming an interrupted session.

For a personal single-speaker model, record two distinct training sessions plus separate validation and test sessions. Use the same anonymized speaker ID and unique session IDs. The prompt offsets keep the phrase text disjoint across all four sessions:

```sh
cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands -- \
  --dataset-root "$HOME/zero-speech-data" \
  --speaker-id owner-01 --session-id owner-train-01 --split train --samples-per-class 10 --prompt-offset 0

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands -- \
  --dataset-root "$HOME/zero-speech-data" \
  --speaker-id owner-01 --session-id owner-train-02 --split train --samples-per-class 10 --prompt-offset 10

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands -- \
  --dataset-root "$HOME/zero-speech-data" \
  --speaker-id owner-01 --session-id owner-validation-01 --split validation --samples-per-class 10 --prompt-offset 20

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands -- \
  --dataset-root "$HOME/zero-speech-data" \
  --speaker-id owner-01 --session-id owner-test-01 --split test --samples-per-class 10 --prompt-offset 30
```

Each session records 10 distinct curated text prompts for each of the nine classes, including ordinary non-command speech for `unknown`. The collector displays a distinct curated text phrase for every class and split; train, validation and test use disjoint prompt text to avoid transcript leakage. It automatically opens the microphone after each prompt; speak the displayed phrase naturally when it says it is listening. The audio is captured from the real microphone and the displayed text is stored as its transcript—no generated speech or synthetic audio is used. Audio directories are created with mode `0700`; new WAVs and the manifest use mode `0600`. Symlinked audio directories and manifest paths are rejected. The default metadata is `owner-recording-consent` and `personal-use-only`. This mode evaluates session-to-session consistency for that speaker; it does not prove multi-speaker generalization. Keep the resulting recordings private and outside Git.

## Select one validation session when a manifest contains accidental extras

The trainer normally includes every row in the manifest. If a validation split contains multiple sessions, select the intended session without editing or deleting any source recordings. For the current owner corpus, the intended original validation session is `validation-20261206-0739`; the additional partial session `validation-20261206-1246` remains preserved but excluded pending review:

```sh
ZERO_VALIDATION_SESSION_ID=validation-20261206-0739 \
  bash scripts/model/train-command-model.sh \
  "$HOME/zero-speech-data" \
  "$HOME/zero-speech-data/manifest.tsv" \
  100 20261205 session-independent
```

The filter applies only to validation rows. All training and test rows remain unchanged, and the integrity record still binds the complete original manifest hash. The trainer fails if the selected session has no rows or does not meet the per-class minimum.

## Run

```sh
cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-model-trainer -- \
  --dataset-root /path/to/zero-command-data \
  --manifest /path/to/zero-command-data/manifest.tsv \
  --labels models/manifests/command-v1.labels \
  --output /path/to/zero-command-v1.zmodel \
  --epochs 100 --seed 20261205 --split-mode session-independent
```

The trainer uses a fixed 256-frame × 40-band log-Mel window, pools it into 32 ordered temporal bins (1,280 features), and trains a configurable 1,280 → H → 9 MLP. The default hidden width is 32; `--hidden-size` accepts 4..=128. This is an experimental compiler-friendly candidate, not a frozen architecture. The selected hidden width is encoded in the model header, release manifest and generated MLIR shapes. Audio exceeding the fixed window is rejected, not silently truncated.

For controlled generalization experiments, `--weight-decay` configures decoupled AdamW decay on weight matrices (biases are not decayed); the default `0.0` preserves the original optimizer behavior. `--validation-only true` trains and selects checkpoints from the chosen validation session, writes only the learning-curve TSV, and deliberately skips test evaluation, model export and rejection calibration. The shell wrapper exposes these as `ZERO_WEIGHT_DECAY` and `ZERO_VALIDATION_ONLY=1`. Use validation-only runs for hyperparameter exploration; do not inspect or use the held-out test split to select settings. A separate final run with validation-only disabled is required to evaluate the test split once a candidate is chosen.

Run the owner-corpus capacity sweep with one command (it runs three validation-only experiments at hidden widths 4, 8 and 16 with weight decay fixed at 0.5, keeps separate timestamped logs/reports under `~/Downloads`, and verifies the source manifest hash is unchanged):

```sh
bash scripts/model/run-validation-capacity-sweep.sh \\
  "$HOME/zero-speech-data" \\
  "$HOME/zero-speech-data/manifest.tsv" \\
  validation-20261206-0739
```

The sweep deliberately does not evaluate the held-out test split, export a model, compile a VMFB or access the NPU. It compares hidden widths 4, 8 and 16 with AdamW weight decay fixed at 0.5, using the original validation session. Compare validation macro accuracy/loss and train/validation gaps; no candidate is accepted from this experiment alone. It also bundles the summary and three learning curves into `capacity-results.tar.gz` so only one small, non-audio report needs to be shared for review.

Validation checkpoint selection uses nine-class macro accuracy and macro loss, so each class contributes equally even when the validation split has uneven per-class counts. The log also retains micro accuracy/loss for comparison. Each epoch also reports train and validation micro/macro accuracy and loss side by side, making it possible to distinguish training-set fit from session-to-session generalization. The test split is not used for checkpoint selection. A machine-readable `.learning-curve.tsv` stores these eight metrics per epoch and is included in the artifact-integrity manifest and wrapper SHA-256 list. The command writes a binary `.zmodel` containing normalization statistics, learned weights, the validation-calibrated rejection margin and feature-contract version; a `.norm.f32le` sidecar retained for artifact-integrity and format validation (the deployed graph embeds normalization and receives raw DSP features); a generated `.mlir` graph with both dense layers, ReLU, top-two selection and rejection on the NPU; a `.metrics.tsv` report with post-rejection test confusion matrix, per-class precision/recall, false-accept rate and false-reject rate, plus separate pre-rejection raw classifier metrics and confusion matrix; and a provenance-bearing release manifest. The test metrics follow the declared speaker-independent or personal session-independent split policy. The test split is evaluated only after validation-based model selection. The MLIR graph returns exactly one i32 class ID in `tensor<1xi32>`; the runtime host must not calculate argmax or rejection.

The package also includes Rust WAV preprocessing, a local PipeWire/VAD recording collector, a batch held-out Phoenix evaluator, and an optional live voice-to-skill assistant. The generated graph must still be compiled with the pinned IREE AMD-AIE toolchain and validated on the physical Phoenix NPU before model acceptance. The runtime has no CPU/GPU inference fallback.

## One-shot training, compilation and NPU evaluation

After the recording sessions have populated the local dataset, this script runs trainer tests, trains the model and compiles its MLIR with the pinned Phoenix toolchain. **It does not dispatch to the NPU by default.** For the current corpus, select the original 90-row validation session:

```sh
ZERO_VALIDATION_SESSION_ID=validation-20261206-0739 \
  bash scripts/model/build-zero-command-model.sh \
  "$HOME/zero-speech-data" \
  "$HOME/zero-speech-data/manifest.tsv" \
  100 20261205 session-independent
```

It stops on the first failure and preserves separate logs/reports under `~/Downloads/zero-complete-model-build-*`. Physical NPU evaluation is a separate explicit opt-in: set `ZERO_ENABLE_NPU_EVALUATION=1` only when you are ready for real Phoenix NPU dispatch. A successful hardware evaluation is not by itself a quality acceptance; review the measured metrics before enabling the live assistant.

## Prepare a real WAV for the inference harness

The shared Rust frontend converts a single real WAV recording to the raw fixed-shape feature vector. The Rust trainer embeds the training-derived normalization constants in the generated NPU graph. The runtime validates the sidecar and passes raw deterministic DSP features; it does not normalize on the CPU:

```sh
cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --bin zero-prepare-audio -- \
  --input-wav /path/to/consented-command.wav \
  --output-f32le /tmp/zero-command-input.f32le
```

The WAV must decode to an utterance within the model's fixed 2.56-second feature window. Longer audio is rejected rather than truncated. The resulting vector contains exactly 1,280 little-endian f32 features and is not normalized yet.

## Evaluate the held-out test split on Phoenix

The batch evaluator verifies the training integrity manifest, exact dataset-manifest hash, normalization hash and every held-out WAV hash; it then loads the VMFB once, preprocesses each `test` WAV with the shared Rust frontend, and dispatches raw features to the physical NPU graph (where normalization runs), and writes a confusion matrix, per-class precision/recall, false-accept/false-reject rates and measured NPU dispatch latency (mean, p50, p95, max).

```sh
bash scripts/npu/evaluate-phoenix-command-model.sh \
  "$HOME/Downloads/zero-phoenix-command-model-<timestamp>/zero-command-v1.vmfb" \
  "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.zmodel.norm.f32le" \
  "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.zmodel.integrity.tsv" \
  "<INTEGRITY_SHA256 printed by the trainer>" \
  "$HOME/zero-speech-data" \
  "$HOME/zero-speech-data/manifest.tsv"
```

A passing batch run means all held-out samples were dispatched and classified successfully on Phoenix. It does not automatically accept the model; review class-wise accuracy, false accepts, false rejects and the source/licence record.

## Run the assistant in dry-run mode after NPU evaluation

After the model has been trained, its MLIR compiled, and the held-out evaluation completed on the physical NPU:

```sh
bash scripts/model/run-zero-assistant.sh \
  "$HOME/Downloads/zero-phoenix-command-model-<timestamp>/zero-command-v1.vmfb" \
  "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.zmodel.norm.f32le" \
  "$HOME/Downloads/zero-phoenix-command-eval-<timestamp>/RESULT.txt" --dry-run
```

The assistant uses terminal push-to-talk (press Enter, then speak one command), starts PipeWire capture only for that utterance, and stops capture before NPU inference and feedback. A separate Rust NPU worker owns the persistent IREE runtime/session; the assistant and worker communicate over a versioned, bounded Unix socket with peer-credential checks, private socket permissions and a 5-second request timeout. A timeout or worker failure terminates the worker and fails closed. Normalization runs inside the Phoenix graph. Shutdown/restart require the same spoken intent again within 15 seconds. `--dry-run` verifies the microphone/NPU/intent path without executing Linux skills. Live mode additionally requires `MODEL_ACCEPTANCE=PASS`, which is not yet available until genuine labelled recordings and owner-approved quality thresholds pass. Feedback is a local beep; no external TTS is invoked. No packages are installed by this launcher.

## Enable live Linux actions after model acceptance

The command without `--dry-run` is intentionally blocked until the evaluation result and log both contain `MODEL_ACCEPTANCE=PASS`. The current evaluator emits `MODEL_ACCEPTANCE=NOT_CLAIMED`, so this live command must fail closed until genuine labelled data pass an owner-approved quality policy:

```sh
bash scripts/model/run-zero-assistant.sh \
  "$HOME/Downloads/zero-phoenix-command-model-<timestamp>/zero-command-v1.vmfb" \
  "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.zmodel.norm.f32le" \
  "$HOME/Downloads/zero-phoenix-command-eval-<timestamp>/RESULT.txt"
```

## Compile the generated graph

After a real training run has completed, compile its generated MLIR with the owner's pinned Phoenix toolchain:

```sh
bash scripts/research/compile-phoenix-command-model.sh \
  "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.mlir" \
  "$HOME/Downloads/zero-npu-lab/phoenix/source" \
  "$HOME/Downloads/zero-npu-lab/phoenix/iree-install" \
  "$HOME/Downloads/zero-npu-lab/phoenix/peano/llvm-aie" 4 4
```

This compiler step is separate from training and remains compile-only. It does not open the NPU. The VMFB must be loaded and dispatched through the Rust IREE runtime on Phoenix before the model can be accepted.


## Read-only corpus quality audit

Before another training sweep, inspect the existing training and validation recordings for basic capture-quality and session-shift indicators. This command does not modify WAVs or the manifest, does not print transcripts or filesystem paths, and deliberately never resolves, stats, hashes or opens any test-split WAV:

```sh
cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --bin zero-audio-audit -- \
  "$HOME/zero-speech-data" \
  "$HOME/zero-speech-data/manifest.tsv" \
  | tee "$HOME/Downloads/zero-audio-audit-$(date -u +%Y%m%d-%H%M%S).tsv"
```

The report includes sample rate, channel count, bit depth, duration, RMS, peak, DC offset, near-silence ratio and clipping ratio for train/validation WAVs, plus per-session/per-label row counts. It flags very short or long recordings, low level, mostly silent samples, clipping, DC offset, resampling and multichannel input. These thresholds are triage heuristics only: a flagged recording is not automatically wrong, and an unflagged recording is not proof that its transcript is correct. The tool reports `TEST_AUDIO=NOT_READ`; do not use test audio to select features, thresholds or training settings. Review the output and decide whether new owner-approved train/validation sessions are needed before any further model experiment.
