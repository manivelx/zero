# ZERO Development Plan — Hybrid First Build

Last reviewed: 2026-12-06  
Active branch: `development`  
Preserved Rust-only branch: `rust-only`  
Status: persistent Phoenix input-buffer allocation/reuse is implemented with a runtime byte-length guard. Worker IPC now enforces an absolute five-second wall-clock request deadline across frame transmission/reception; partial reads cannot extend it, and timeout terminates the worker. CI #1410, #1411 and #1415 passed both jobs; #1420 passed both jobs for `8c22ed7f22104c88bd7cca44aa3917c08b3acdfd`; #1423 passed Rust-policy checks; #1426 passed both jobs for exact head `dca949b6a4cc5344d798c3bf4beb271f6a697c55`. These are software/CI results only: no current-source owner-runtime link, command-model load, generated model compilation, physical NPU command inference or full microphone-to-skill acceptance is claimed.

## Mission and fixed decisions

Build ZERO as a local-first, direct voice-command assistant, not conversational AI. ZERO's application, core, typed contracts, skills, safety policy, orchestration and Linux integration remain Rust. The first build uses IREE AMD-AIE/Peano and IREE's `amdxdna` HAL for the owner's AMD Phoenix XDNA1 NPU. The former all-Rust compiler/runtime research remains preserved on `rust-only`.

- CachyOS/Linux now; Windows adapter is future work only.
- Phoenix XDNA1 `npu1_4col` only.
- All learned operations, confidence/rejection and final class selection execute on the NPU.
- CPU is allowed for deterministic capture/DSP/features, policy, routing and OS actions.
- No CPU/GPU/software inference fallback.
- Do not change host kernel, driver, firmware, boot, permissions, udev or desktop settings without separate approval.

## Evidence and current gates

### Completed
- [x] Preserve Rust-only research on `rust-only`.
- [x] Accept hybrid-first architecture and record ADR-0001.
- [x] Build IREE AMD-AIE Phoenix artifacts with Peano.
- [x] Owner ran a BF16 256×256×256 matmul through explicit IREE `amdxdna` HAL on Phoenix `npu1_4col`; runner returned `RESULT=PASS` and `NPU_EXECUTION=SUCCESS` (exit 0).
- [x] Add fail-closed Rust NPU identity contract.
- [x] Add Rust Phoenix backend bridge into the fail-closed NPU engine, with input-shape and class-ID bounds checks.
- [x] Add typed command routing, exact-action confirmation and authorization-token skill executor interface.
- [x] Add deterministic CPU-side audio/log-Mel preprocessing with shared capture/training feature contract and unit tests.
- [x] Add Rust trainer, validation-calibrated rejection, MLIR exporter with NPU-side normalization, Phoenix evaluator and SHA-256 integrity manifest covering model/normalization/MLIR/metrics/dataset manifest/source recordings.
- [x] Add real-microphone PipeWire/VAD collector with playback and explicit human approval before labelled manifest insertion.
- [x] Add terminal push-to-talk assistant loop, isolated Rust NPU worker over versioned bounded Unix IPC, peer-credential validation and 5-second request timeout; NPU-selected typed intents, 15-second spoken same-intent confirmation, local beep feedback and dry-run mode that cannot execute Linux skills.
- [x] Add in-process evidence verification and acceptance recomputation; textual markers and environment variables cannot authorize live OS actions.
- [x] Add allowlisted Rust Linux skill executor with exact power-action confirmation, media-state postcondition verification and unit tests.
- [x] Verify time formatting and before/after media/volume postconditions; lock-screen, terminal-window and power-transition outcomes remain host-validation gates.
- [x] Add bounded NPU worker peer read/write timeouts, private socket-directory creation and pre-device input-dimension bounds.
- [x] Bind live launch to the exact integrity-verified dataset manifest and add dataset-tamper regression coverage.
- [x] Add strict compiler evidence checksum-path validation, including duplicate, traversal, symlink and tamper rejection tests.
- [x] Add synthetic log-Mel golden values, PipeWire truncated-stream rejection and private recording/manifest regression tests.
- [x] Add separate trainer formatting, unit-test and strict Clippy checks; refactor the trainer and collector to pass them.
- [x] Expand the owner acceptance script to run trainer and shell regression checks while preserving a locally modified root `Cargo.lock`.
- [x] CI #1410, #1411 and #1415 passed both `rust-policy` and `native-iree-api` jobs. CI #1415 verifies the current IREE header declarations, complete adapter symbol preflight, input-view byte-length guard, assistant/evaluator/worker type-checks and trainer IPC tests. The current head is `5e9ed140467dec1b82cd0b37f9d05c509cb39bcb`.


### 2026-12-05 development evidence

- [x] Remove broad IREE driver registration; retain explicit `amdxdna` driver/device creation.
- [x] Compile/type-check the native Rust IREE adapter and Phoenix inference harness in CI.
- [x] Complete the Rust trainer, human-reviewed collector, normalization graph export, evaluation integrity binding, push-to-talk assistant and safe dry-run/live launch gates.
- [x] Add failure-path cleanup for partially created IREE proactor pools and output buffer views.
- [x] Verify the current source state in CI #1272: both jobs passed. This is repository/CI evidence, not owner-PC shared-runtime linking or physical command-model inference.
- [ ] Verify exact local Peano source/patch and binary hashes, IREE runtime build configuration, installed headers/shared-library symbols and actual Rust shared-runtime linking on the owner PC.
- [ ] Compile the generated 1,280→32→9 graph with the pinned Phoenix toolchain and inspect lowered IR to confirm normalization, all learned operations, rejection, argmax and final class selection remain on NPU.
- [x] Collect and approve a real personal command corpus. The original four sessions contain 360 samples (180 train / 90 validation / 90 test); the local manifest subsequently grew to 392 rows after a fifth partial validation session added 32 samples. Provenance is personal-use-only. The first model trained successfully but is a poor baseline: 32.22% held-out test accuracy, 70.00% false-accept rate and 26.25% false-reject rate. It is not accepted.
- [ ] Improve corpus quality/quantity and retrain; validation checkpoint selection now uses nine-class macro accuracy/loss to avoid overweighting classes with more validation rows.
- [ ] Run the held-out evaluator on the physical NPU only after software quality is adequate; approve the policy in a reviewed change only after statistical evidence supports it. The first model has not been compiled or dispatched.
- [ ] Run the microphone-to-NPU dry-run on the owner PC, then complete live voice-to-skill acceptance after the model gate passes.


### 2026-12-06 configurable model capacity

- [x] Add `--hidden-size` (4..=128) to the Rust trainer while retaining 32 as the default.
- [x] Make training/backpropagation, model serialization and MLIR export derive all hidden-layer dimensions from the selected width.
- [x] Expose `ZERO_HIDDEN_SIZE` in the training wrapper and add regression tests for width-8 MLIR and model-artifact shapes.
- [x] Add `scripts/model/run-validation-capacity-sweep.sh` to compare widths 4, 8 and 16 at fixed weight decay 0.5. The sweep uses the original 90-row validation session, preserves the manifest hash, and skips held-out test evaluation, export and NPU dispatch.
- [x] CI #1524 (run `47646557834`) passed both `rust-policy` and `native-iree-api`. These are software checks, not local Phoenix hardware evidence.
- [x] Run the capacity sweep on the owner's existing private audio corpus. Results and train/validation gaps are recorded in `docs/research/2026-12-06-validation-capacity-results.md`; the test split remained untouched.
- [ ] After selecting a candidate from validation only, train/export once, compile with the pinned Phoenix toolchain, and perform the reserved held-out NPU evaluation and microphone dry-run.

### 2026-12-06 validation-only regularization experiments

- Added decoupled AdamW weight decay as an explicit trainer parameter. It applies only to learned weight matrices; biases are not decayed. Default zero decay preserves the previous training behavior.
- Added validation-only mode. It selects a checkpoint using the chosen validation session and writes the learning curve, but skips test evaluation, rejection calibration and model export. The wrapper exposes `ZERO_WEIGHT_DECAY` and `ZERO_VALIDATION_ONLY=1`.
- Added unit tests for non-zero AdamW decay and zero-decay compatibility. CI #1503 (run `47636642587`) passed both `rust-policy` and `native-iree-api`.
- Added `scripts/model/run-validation-capacity-sweep.sh`, a consolidated three-setting experiment at weight decay 0.01, 0.1 and 0.5. It preserves per-run logs, summarizes validation metrics and checks the manifest SHA-256 before/after. It never evaluates test metrics or invokes the NPU. CI #1505 (run `47636767156`) passed both `rust-policy` and `native-iree-api`.
- No quality improvement is claimed until the owner runs this sweep on the private real-audio corpus. Keep the held-out test split untouched during regularization/architecture selection.


- Added decoupled AdamW weight decay as an explicit trainer parameter. It applies only to learned weight matrices; biases are not decayed. Default zero decay preserves the previous training behavior.
- Added validation-only mode. It selects a checkpoint using the chosen validation session and writes the learning curve, but skips test evaluation, rejection calibration and model export. The wrapper exposes `ZERO_WEIGHT_DECAY` and `ZERO_VALIDATION_ONLY=1`.
- Added unit tests for non-zero AdamW decay and zero-decay compatibility. This provides a safe validation-only experiment path; it does not claim a better model. Keep the held-out test split untouched during regularization/architecture selection.
- CI pending for commits `eb25c16`, `8341a68`, `401409c` and `485ec59`.

### 2026-12-06 command-model evaluation diagnostics

- The first owner-trained candidate used 180 train / 90 validation / 90 test recordings from the four intended sessions. Held-out post-rejection accuracy was 32.22%, unknown false-accept rate 70.00%, and known false-reject rate 26.25%; it remains rejected as a release candidate.
- The original metrics confusion matrix represented predictions after the rejection gate only. It could not distinguish a raw neural-classifier error from a rejection decision.
- Commit `170ed880dc5444e2e2fa4169dc765bf866638e34` adds raw pre-rejection accuracy, raw unknown false-accept and known false-reject rates, and a separate raw confusion matrix. Existing post-rejection metrics remain unchanged for comparison.
- This change is diagnostic, not a model-quality improvement. CI #1477 (run `47627805765`) passed both `rust-policy` and `native-iree-api` for commit `97b2c077c34e1827b0280e8d0d18ae7b26f9ef92`. Retrain against the same selected validation session and untouched test split before selecting any architecture, feature, or calibration changes.
- The owner supplied the new metrics and matching artifact checksums. Raw held-out classifier accuracy is 33.33% versus 32.22% after rejection; raw unknown false-accept rate is 70.00%, and raw known false-reject rate is 25.00%. The gate changes only one of 90 test predictions, confirming that threshold tuning alone cannot solve the classifier's errors. The model, normalization and MLIR hashes are byte-identical to the prior run despite the new diagnostics. Commit `91da8d23362a68df7705193e7bd0522400ec1f65` adds per-epoch train accuracy/loss and macro metrics alongside validation metrics. Follow-up commits persist the learning curve as a machine-readable, integrity-bound TSV and verify its format in a unit test, so the next local run can distinguish underfitting from session overfitting.
- The owner supplied the 09:26 UTC learning-curve run. Training reaches 100% accuracy by epoch 9 and training loss falls to 0.0177 by epoch 20, while validation peaks at 37.78% and validation loss increases from 2.31 to 3.04. This is severe overfitting across the held-out recording session. The current MLP has 41,289 trainable parameters for only 180 training samples (~229 parameters/sample), a strong capacity/data imbalance. The six uploaded artifact SHA-256 values match `SHA256SUMS`; model, normalization and MLIR are byte-identical to the previous run. CI #1493 passed both jobs for commit `06c2ea08a38a13da5390fe0a033498ea7d38a6eb`. Next: evaluate a smaller-capacity/regularized model using validation only; do not use the test split for architecture selection. Do not dispatch the current candidate to Phoenix or enable live actions; model quality remains below acceptance.

### 2026-12-06 corpus-resume and validation-session correction

- Root cause: the top-level corpus script generated a fresh timestamp-derived session ID on every invocation. The Rust collector resumes correctly only when the exact original `--session-id` is reused; rerunning the wrapper could append a second validation session rather than continue the original. The additional 32 rows are preserved and are not deleted.
- Fixed the collection script to persist the four session IDs in a private `.zero-recorder-session-state` file before capture and reuse them on rerun. The state file is parsed as data, not sourced as shell code, and mismatched corpus settings fail closed.
- Added `--validation-session-id` to the Rust trainer and `ZERO_VALIDATION_SESSION_ID` to the training wrapper. Only validation rows from the selected exact session are included; train/test remain unchanged and the integrity manifest still hashes the complete source manifest.
- Current intended validation set is the original `validation-20261206-0739` session (90 rows). The later `validation-20261206-1246` session (32 rows) remains preserved but excluded pending review.

- The combined model-build script now defaults to training plus compile-only. Physical Phoenix dispatch requires the explicit `ZERO_ENABLE_NPU_EVALUATION=1` opt-in; no NPU evaluation is started by the default build path.
- CI #1447 passed both `rust-policy` and `native-iree-api`; subsequent CI #1480–#1484 also passed both jobs across the trainer diagnostics and documentation revisions. The owner reran training with the original 90-row validation session. The model remains rejected; no NPU command-model inference or live skill execution is claimed.

### Current v1 scope boundaries

The first 9-class command model covers `unknown`, time, media play/pause, volume up/down, terminal, lock screen, shutdown and restart. The broader roadmap's package-management workflows, Spotify Web Player launch, next/previous transport, dedicated Hey Zero wake-word model and provenance-approved Nova recordings remain later feature work. Package update implementation must wait for inspection of the owner's installed pacman/yay/paru versions and exact supported AUR-only flags; no credentials may be captured from speech.
## Resource and performance rules

Load one runtime instance/session and reuse it. Measure cold start, warm inference, transfer, dispatch, CPU/RSS separately. No speedup or latency claim without same-host measurements. Keep raw audio/transcripts out of logs by default.

## Completion criteria

"Build complete" means reproducible source/toolchain/model packaging and all repository tests pass. "NPU validated" additionally requires owner-side logs proving the trained ZERO model's complete graph executes on Phoenix with verified output. "Assistant complete" additionally requires end-to-end microphone-to-safe-skill-to-audio-confirmation testing.


### 2026-12-06 software-only hardening

- Added strict Clippy coverage to the separate Rust command-model trainer. The initial run exposed previously unlinted training/collector code; loops, typed forward-pass output, release-manifest arguments and manifest-entry arguments were refactored rather than suppressing the warnings.
- Added synthetic log-Mel golden values and explicit truncated PipeWire stream handling. Unexpected partial samples/interleaved frames fail; intentional capture shutdown is distinguished.
- Added worker peer read/write timeouts and validation of input dimensions before opening the NPU device.
- Added exact dataset-manifest binding to the live launch gate; changing the manifest after evaluation is rejected.
- Hardened compiler report verification to reject absolute/traversal/duplicate paths, symlinked report directories, checksum manifests, evidence files and parent directories.
- The owner acceptance script now runs the trainer's formatter/tests/Clippy and repository shell regression tests. It permits only a locally modified root `Cargo.lock`, verifies that `origin/development` does not change that lockfile, and checks its hash after updating.
- These are software/CI changes. The generated command model, real corpus, pinned Phoenix command graph compilation and physical NPU inference still require the owner's PC.


### 2026-12-06 capacity sweep — owner evidence

- [x] Run the validation-only capacity sweep on the owner's existing private corpus using the original 90-row validation session.
- [x] Confirm the source manifest SHA-256 is unchanged: `b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`.
- [x] Record width 4/8/16 results in [the capacity report](../research/2026-12-06-validation-capacity-results.md). Width 32 from the earlier regularization experiment remains the leading validation candidate at 41.11% macro accuracy; width 16 reached 38.89%.
- [x] Keep the held-out test split sealed; no export or NPU dispatch occurred.
- [x] Verify CI #1531 (run `47646774829`) passed both `rust-policy` and `native-iree-api` for the capacity-sweep implementation.
- [ ] Investigate a lower-dimensional, temporally robust feature representation with one shared Rust training/inference contract; compare it using train and the original validation session only. Do not inspect the held-out test split.
- [ ] Once validation supports a stable candidate, perform the single reserved held-out evaluation, then complete Phoenix command-graph compilation, physical NPU inference and microphone-to-skill acceptance.



### 2026-12-06 temporal-moment feature candidate

- [x] Add a shared Rust temporal-moment frontend: eight relative-duration bins, each containing 40 log-Mel means and 40 population standard deviations (640 F32 inputs total).
- [x] Keep raw 40-band log-Mel extraction, finite-value checks and the 320-frame upper bound; do not truncate long utterances.
- [x] Route trainer, WAV evaluator, preparation CLI and live microphone assistant through the same extractor and update the NPU model input contract to 640 features.
- [x] Version the incompatible frontend as `zero-logmel-temporal-moments-v1`; old 1,280-feature model artifacts must not be paired with it.
- [ ] Run the validation-only feature/capacity sweep on the owner's private corpus. Test split, model export and NPU dispatch remain skipped.
- [ ] If validation establishes a candidate, train/export, compile the complete graph with pinned Phoenix toolchain, run reserved held-out NPU evaluation, then test the microphone-to-skill loop.

This representation is an experiment, not a claimed accuracy improvement or frozen production contract.


- [x] Harden validation-only training so held-out test WAV contents are not opened or feature-extracted during candidate selection; a regression test enforces this boundary. The reserved test audio remains for the final evaluation only.


### 2026-12-07 temporal-moment validation — owner evidence

- [x] Receive and inspect the owner's validation-only archive for feature contract `zero-logmel-temporal-moments-v1` (640 F32 inputs), using 180 training and the original 90-row `validation-20261206-0739` session.
- [x] Compare hidden widths 8, 16 and 32 at AdamW weight decay 0.5. Best validation macro accuracy/loss: width 8 = 27.78% / 2.195699; width 16 = 36.67% / 2.397950; width 32 = 37.78% / 2.172970. Width 32 is only the relative winner in this sweep, not an accepted model.
- [x] Inspect all three learning curves. Width 32 reaches 100% training accuracy by epoch 15 while validation peaks at 37.78%; width 16 reaches 99.44% training accuracy and 36.67% validation; width 8 reaches 88.89% training accuracy and 27.78% validation. The train/validation gap remains severe.
- [x] Preserve the held-out test split: the uploaded archive contains only summary and train/validation learning curves; the validation-only trainer path skips test WAV reads, evaluation, export and NPU dispatch.
- [ ] Do not accept or export the temporal-moment candidate. The 37.78% best validation macro accuracy is below the earlier width-32 capacity result of 41.11% recorded above; this frontend has not demonstrated an improvement.
- [x] Add a validation-only strong-decay follow-up sweep for widths 4/8/16/32 at the trainer's maximum supported AdamW weight decay 1.0. It reuses the original validation session, checks the manifest hash before/after, and skips test evaluation, model export and NPU inference.
- [ ] Run `scripts/model/run-validation-temporal-moments-strong-decay-sweep.sh` on the owner PC and inspect its archive before deciding whether to retain this frontend or revisit feature/corpus design.

The uploaded archive does not include the manifest hash or raw console logs, so the exact digest is not independently visible in this evidence package. No held-out test metric, trained release model, compiled command VMFB, or command-model hardware inference is claimed.


### 2026-12-07 temporal-moments strong-decay validation — owner evidence

- [x] Receive and inspect `temporal-moments-strong-decay-results.tar.gz` for `zero-logmel-temporal-moments-v1` (640 F32 inputs), 180 training samples and the original 90-row `validation-20261206-0739` session, at AdamW weight decay 1.0 and hidden widths 4/8/16/32.
- [x] Record best validation macro accuracy/loss: width 4 = 32.22% / 2.086509; width 8 = 31.11% / 2.171136; width 16 = 37.78% / 2.178607; width 32 = 36.67% / 2.066495. Width 16 is the within-sweep accuracy leader; width 32 has the lowest loss. Neither is accepted.
- [x] Inspect learning curves: width 32 reaches 100% training accuracy by epoch 3; width 16 reaches 96.67% by epoch 10 and 99.44% by its final epoch; validation remains at or below 37.78%. Stronger decay does not remove the generalization gap.
- [x] Compare against prior evidence: temporal-moment accuracy does not materially improve on the preceding 0.5-decay temporal sweep (37.78%) and remains below the earlier original-feature width-32 capacity result (41.11%).
- [x] Confirm owner terminal reported unchanged manifest SHA-256 `b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`. The archive lacks the digest and trainer console logs, so this hash is terminal-reported evidence, not independently recomputed from the archive.
- [x] Keep held-out test content sealed: uploaded archive has no test metrics/audio; terminal output says test evaluation skipped, model export skipped, NPU inference not run and model acceptance not claimed. Trainer validation-only source filters test rows before audio reads/features and exits before calibration/export.
- [x] Record the result in `docs/research/2026-12-07-temporal-moments-strong-decay-results.md`.
- [ ] Do not export or accept a temporal-moment model from these experiments.
- [ ] Next investigation: read-only audit of owner-local recording metadata and audio quality/session variability, without modifying recordings or manifest. Decide from that evidence whether additional owner-approved real recordings and a revised capture/split protocol are needed.
- [ ] Only after a stable validation candidate and predeclared quality criteria exist, reserve the held-out evaluation once, then compile the Phoenix graph, perform physical command-model NPU inference and run the microphone-to-skill acceptance flow.


### 2026-12-07 read-only corpus audit implementation

- [x] Add a Rust `zero-audio-audit` CLI to inspect training and validation WAV metadata and signal-level heuristics using the existing WAV decoder.
- [x] Report sample rate, channel count, bit depth, duration, RMS, peak, DC offset, near-silence ratio, clipping ratio and per-session/per-label sample counts without printing transcripts or local audio paths.
- [x] Keep the held-out test split sealed: the audit counts test manifest rows but deliberately does not resolve, stat, hash or open test WAV paths.
- [x] Document the invocation and explain that signal flags are triage heuristics, not transcript correctness or model acceptance.
- [ ] Run formatting, trainer tests and strict Clippy in CI for the new binary; no successful CI run for this addition is confirmed yet.
- [ ] Owner runs the audit locally and shares its TSV output. Only then decide whether capture quality/session variability requires new owner-approved train/validation sessions. Do not retrain or inspect test audio during this audit stage.
