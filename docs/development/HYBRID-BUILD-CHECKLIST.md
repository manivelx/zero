## Authoritative update — 2026-12-07 (supersedes older recording and model instructions)

- **No more owner recordings.** The owner has completed the personal command corpus and explicitly opted out of recording/re-recording. Do not run the corpus recorder or request further samples.
- **Toolchain governance is resolved.** The owner's 2026-12-04 superseding decision and accepted ADR-0001 authorize the hybrid IREE AMD-AIE/Peano toolchain on `development`, while ZERO's application/core/skills remain Rust and the `rust-only` research stays preserved. The earlier 2026-12-05 checklist note describing an unresolved ADR conflict is historical and superseded.
- The private personal corpus is preserved locally: 392 manifest rows (180 train, 122 validation, 90 test); the selected experiment uses 180 train and the original 90-row validation session `validation-20261206-0739`. The additional 32 validation rows remain preserved and excluded from the selected validation run. Never upload or commit personal WAVs, transcripts or the private manifest.
- **Two independent model tracks are mandatory:** preserve the current personal voice model privately; develop the public multi-speaker model separately from legally reusable public resources. Never mix the personal corpus/test split into public model training or evaluation.
- Latest personal validation-only temporal-moments candidate: 37.78% best validation macro accuracy; training reached 100% by epoch 15. It is not accepted. Shutdown recall was 10%; no live OS actions, model export or NPU inference may use this candidate.
- The read-only audio audit has been run by the owner. It inspected 302 non-test WAVs, found zero decode/path failures and two clipping heuristic flags. The owner listened to both and elected to retain them. 48 kHz audio is supported and resampled by the shared frontend. No further personal recording is a follow-up action.
- CI #1590 (run `47843660310`, exact head `da97280bb9113b1b8b679b22f064d8a55d23430b`) passed both `rust-policy` and `native-iree-api`. This is software CI only, not command-model compilation or physical inference.
- A safety hardening change now makes the compiled assistant default to dry-run; the launcher passes explicit `--live` only after its model/evidence acceptance checks. Its latest CI run is pending; do not mark that change verified until CI completes.
- Public ASR research is recorded in [the Phoenix ASR feasibility note](../research/2026-12-07-public-asr-phoenix-feasibility.md). Moonshine English Tiny Streaming is a compiler-only candidate, not a supported Phoenix model. The community Whisper-XDNA project is a research reference only because it uses Python/C++/XRT, keeps the decoder on CPU and has host fallback paths.
- Added `scripts/npu/phoenix-compile-zero-command-model.sh`: verifies the exported candidate's model/normalization/metrics/learning-curve/MLIR hashes against the trainer integrity manifest, checks pinned IREE AMD-AIE and IREE submodule revisions, and compiles for `npu1_4col`/`amdxdna` without dispatch. It requires a previously exported full-training candidate; the latest validation-only augmentation run intentionally has no model/MLIR export.
- Remaining gates: verify latest CI; compile the integrity-bound candidate graph; prove the complete command graph dispatches on Phoenix; validate microphone-to-skill behavior on CachyOS. The current personal model remains rejected and the full assistant is not complete.

---

## Session update — 2026-12-07 (temporal-moment owner validation)

- Owner archive received and inspected: 180 training samples, 90 samples from the original `validation-20261206-0739` session, 640-feature `zero-logmel-temporal-moments-v1`, hidden widths 8/16/32, AdamW weight decay 0.5.
- Best validation macro accuracy/loss: width 8 = 27.78% / 2.195699; width 16 = 36.67% / 2.397950; width 32 = 37.78% / 2.172970. Width 32 is only the relative winner in this sweep.
- Learning curves show substantial overfitting: width 32 reaches 100% train accuracy by epoch 15 while validation peaks at 37.78%; width 16 reaches 99.44% train accuracy and 36.67% validation; width 8 reaches 88.89% train accuracy and 27.78% validation.
- The temporal-moment frontend has not improved on the earlier width-32 validation macro result of 41.11%; do not export or accept this candidate. No test WAV contents, test metrics, model export or NPU dispatch were included in the uploaded archive.
- Added `scripts/model/run-validation-temporal-moments-strong-decay-sweep.sh`: widths 4/8/16/32 at weight decay 1.0, original validation session only, manifest before/after guard, no test evaluation/export/NPU dispatch. The uploaded archive does not itself include the manifest digest or console logs.
- Exact next owner action: run the new strong-decay sweep and upload `temporal-moments-strong-decay-results.tar.gz`. Reassess the feature candidate only after inspecting those curves.

# Hybrid First-Build Checklist

This checklist is active on `development`. The original Rust-only checklist remains on `rust-only`.

## Current authoritative state — 2026-12-06

This section supersedes contradictory statements in the earlier chronological session notes below.

- The 2026-12-04 owner decision explicitly authorizes the hybrid IREE AMD-AIE/Peano toolchain on `development`; the separate `rust-only` branch remains preserved.
- CI #1410, #1411, #1415, #1420 and #1426 passed both `rust-policy` and `native-iree-api` on 2026-12-06. CI #1426 passed for exact head `dca949b6a4cc5344d798c3bf4beb271f6a697c55`. It verifies explicit pinned IREE ABI headers, the full set of C symbols called by the Rust adapter in the read-only prerequisite audit, persistent input-view byte-length validation, assistant/evaluator/worker type-checks and the absolute IPC deadline regression. Native CI remains compile/type-check only, not current-host shared-runtime linking or physical dispatch.
- The isolated NPU worker is compile-checked only in CI. Its IPC verifies peer credentials, validates feature dimensions before device initialization and returns only a selected class ID. Each inference request has an absolute five-second wall-clock deadline covering writes and reads; partial-frame traffic cannot extend it, and a timeout kills the worker. The worker has not been linked/launched against the owner's installed runtime in this CI path.
- Training-derived normalization is emitted as graph constants and applied in generated MLIR before the first dense layer. The runtime passes raw DSP features. Compiler lowering and actual graph placement remain unverified.
- Training emits a Rust-native SHA-256 integrity TSV covering model, normalization, MLIR, metrics, exact dataset manifest and every source recording. Build/evaluation/launch scripts verify the dataset manifest and artifacts; compiler evidence checksums reject traversal, duplicates, symlinks and tampering.
- The collector plays each WAV back and requires explicit human approval before adding its prompt-derived label to the manifest. This is a quality gate, not independent transcription. Recordings/manifests use private permissions; failed manifest insertion removes the candidate WAV.
- The audio frontend has synthetic log-Mel golden-value tests and WAV/live-capture parity tests. PipeWire rejects unexpected truncated samples/frames while distinguishing intentional capture stop. Feature contract v0 remains experimental pending microphone calibration.
- The allowlisted Linux skills validate time output and verify before/after media and volume state. Lock-screen, terminal-window and power-transition postconditions still need owner-host validation.
- Destructive actions require the same spoken intent within 15 seconds. The live assistant uses terminal Enter-to-speak push-to-talk; the dedicated `Hey Zero` wake-word model remains future work. Feedback is a locally generated beep; no external TTS is invoked.
- No real command corpus, trained ZERO model, compiled command VMFB, physical command-model inference or full voice-to-action acceptance is claimed. Those require genuine recordings and owner-side toolchain/NPU testing.
- The owner acceptance script runs the separate trainer checks and shell regressions. It preserves a locally modified root `Cargo.lock` and refuses to pull if the remote branch changes that lockfile.

## H0 — Architecture preservation
- [x] Create `rust-only` snapshot branch from the pre-transition `development` head.
- [x] Record ADR-0001 and update README, architecture, plan and status.
- [x] Select IREE AMD-AIE + Peano + `amdxdna` HAL as the primary Phoenix candidate; qualify HRX as secondary.
- [x] Record the `rust-only` snapshot base commit: `eae47364fcf286dd7b925bf231d34c4feead5aa9`; original README, plan and status blobs were verified unchanged on that branch.

## Session update — 2026-12-05 (GitHub review)

- Current checked head before this note: `c0b44c86a25aee798dc5615a0969e32748f4f98f` on `development`.
- CI #1114 for `8392822a7fc2bfb8664191b7bcf4e8f997350bc9` completed successfully. CI #1120 exposed a trainer rustfmt failure; its native IREE API job later passed. CI #1125 showed the first prompt-format correction passed the main formatting gate but failed the trainer formatter at a second line; that second formatter correction is now committed in `c0b44c86`. CI #1131 is running for that commit; do not mark the head CI-verified until it completes.
- Compiler helper default geometry corrected from 1x1 to 4x4 in commit `0d868c8ee920d5f3766b87e5d9e75826fe88f419`; explicit 1..=4 overrides remain available. This is a source correction only; no generated command-model compile was run.
- Dataset/trainer source audit confirms no real command corpus is available in repository evidence. No command model is trained, compiled or accepted.
- The collector stores the displayed prompt as the transcript. This is prompted-label metadata, not independent speech transcription; a human review/quality audit of the captured utterance remains necessary before treating each label as verified.
- Trainer and runtime currently apply training-derived mean/inverse-standard-deviation normalization on CPU before NPU dispatch. This conflicts with the inference-boundary statement that normalization is NPU-resident. Resolve by moving learned normalization into the exported NPU graph (with golden parity tests) or make an explicitly justified architecture decision; do not treat the current graph as satisfying the blanket NPU-resident normalization requirement.
- Historical architecture note: the 2026-12-04 superseding owner decision later explicitly authorized the hybrid IREE AMD-AIE/Peano toolchain for the first build, as recorded in accepted ADR-0001 and `docs/USER-DECISIONS.md`. The earlier apparent conflict with the 2026-12-01 Rust-only constraint is resolved for `development`; the Rust-only branch remains preserved for the later rebuild.
- The root `Cargo.lock` was not modified by this session. Its GitHub blob SHA at the checked head remained `8ddd88510ba68c79c0d487f9f80d25a36ceaf4c4`.

## Next exact actions
1. Wait for and inspect CI #1131 on `c0b44c86`; fix every failure and rerun against the resulting head.
2. Reconcile ADR-0001 with the hybrid plan before promoting IREE/Peano into the production chain.
3. Move training-derived normalization into the generated NPU graph and add compiled graph / CPU-oracle parity checks, or document the explicit architecture decision if it is truly deterministic DSP.
4. Obtain real, consented, correctly reviewed command recordings; validate corpus quality and provenance, then train. Do not fabricate data or claim a trained model.
5. Compile the actual generated MLIR with the pinned toolchain, inspect final lowered IR and generated artifact hashes; no physical NPU dispatch without the owner-side acceptance action.
6. Complete reusable runtime buffers/lifecycle cleanup, NPU golden-vector dispatch, spoken confirmations and the full microphone-to-skill loop.

## Session update — 2026-12-05 (continued CI and corpus audit)

- Latest reviewed branch head at audit time: `e2f52f6d20903c7497fe61816ba8c6853008a9bd`; active branch remains `development`.
- Run #1136 for `a38507186ba95cc0637c7e229be86f9f8772aa3b`: `rust-policy` completed successfully, including Rust-only policy, formatting, workspace tests, Clippy, trainer tests, shell syntax and the three Phoenix research regression tests. `native-iree-api` was still in progress at the last check. Do not call this run green until the native job completes.
- The collector now prompts with one of the four prompt banks and automatically captures a VAD-delimited microphone utterance; this removes per-sample Enter input. Split defaults are train offset 0, validation 20 and test 30. Each sample is still assigned the displayed prompt text as its transcript; this is prompted metadata, not independent speech recognition. Owner must review recordings for correct phrase, intent and usable audio before training.
- Trainer session-independent validation rejects transcript text reused across splits and requires at least 10 samples per each of nine labels in train, validation and test. The personal one-speaker configuration evaluates session-to-session consistency only, not speaker-independent generalization.
- Manifest is still ten columns and has no sample-level content hash. The documented corpus policy requires checksums. No hashing dependency exists in the root lockfile/workspace; adding a new external crate was deferred to avoid changing the protected Cargo.lock. Sample integrity hashing and verification remain required before provenance acceptance.
- No real labelled recordings, trained model, generated command MLIR compile or hardware model inference were found in the repository evidence reviewed during this session.
- No IREE compiler or physical NPU test was executed from this session. Existing evidence remains owner-provided BF16 matmul and device-init reports only.
- Architecture conflict and normalization mismatch recorded in the prior session note remain unresolved. Accepted ADR-0001 is not silently superseded.

### Updated next actions
1. Verify CI #1138 (latest head at the time of the commit) and its exact head; fix any failures and wait for a completed run.
2. Resolve ADR-0001 vs the active hybrid plan before treating IREE/Peano as approved production dependencies.
3. Move training-derived normalization into the NPU graph, or make the documented inference boundary consistently classify it as allowed deterministic preprocessing. Verify the exported graph, not only emitted text.
4. Add per-sample SHA-256 generation and trainer-side verification without changing the protected lockfile unexpectedly; use a Rust-native implementation or an explicitly reviewed dependency update.
5. Collect real consented recordings, review every prompted transcript/audio/label, and train only when every class/split meets the validated quality gate.
6. Compile the actual generated MLIR on the owner toolchain, inspect the full lowered graph and artifact hashes, then run the owner-controlled NPU acceptance when ready.
7. Finish runtime buffer reuse/lifecycle/timeout hardening and spoken safety confirmation before enabling the complete assistant loop.

## Session update — live launch precondition and current CI

- The held-out evaluator writes sample count, accuracy, false-accept/false-reject rates, confusion matrix and per-class precision/recall, while explicitly emitting `MODEL_ACCEPTANCE=NOT_CLAIMED`. This is an evaluation report, not proof of acceptable quality until owner policy thresholds and real-data results exist.
- The live assistant build script now requires an evaluation result file containing `ZERO_PHOENIX_BATCH_EVAL=PASS` before proceeding. This is a useful fail-closed prerequisite; it currently checks a marker, not a cryptographic binding of report to VMFB, normalization artifact, dataset and target. Artifact/report binding and integrity verification remain open.
- Run #1136 for `a385071` completed successfully in both jobs. Rust policy/tests and native IREE API type-check passed for that exact commit. Run #1138 and newer follow-up runs remain in progress at this update; do not transfer #1136's CI verification to later commits.
- The launch requirement does not remove remaining blockers: no real dataset/model, no generated model compile against the pinned Phoenix toolchain, no whole-graph lowered-IR inspection, and no held-out physical NPU result exists in the evidence reviewed here.

## H1 — Toolchain preflight and pinning
- [x] Add read-only consolidated host/toolchain preflight script.
- [x] Add explicit IREE AMD-AIE / amdxdna known-answer NPU smoke script; shell syntax passed CI.
- [x] Owner ran the preflight/inventory and uploaded the report.
- [x] Locate and validate the existing IREE AMD-AIE source/build/install tree and compile-only artifacts.
- [x] Pin IREE AMD-AIE source commit `fddfec1be6ceefbdb890079d957947dfa1fe0848` and IREE submodule commit `26083307b8753a11870b8caf590afea15c9429fa`.
- [ ] Pin Peano/LLVM-AIE revision, build identity and binary hashes (prior evidence records commit `31d2aa6e9f865e4e2a567252244e033a381a1ba1` plus a local `SmallVector.h` patch; clean provenance/hash audit pending).
- [ ] Pin IREE runtime/HAL build and its transitive dependencies.
- [ ] Audit licences, provenance, ABI and runtime dependencies.
- [ ] Confirm exact compatibility with CachyOS kernel 6.18.66 family and firmware 1.5.2.380.
- [ ] Verify `npu1_4col` is selected and no CPU backend is enabled.

## H2 — Known-answer NPU smoke
- [x] Compile deterministic BF16 256×256×256 matmul with the owner's pinned IREE AMD-AIE toolchain.
- [x] Force the `amdxdna` HAL explicitly; no CPU HAL was selected.
- [x] Verify the e2e runner executed on Phoenix NPU1 (`1022:1502`, `0000:14:00.1`, `amdxdna`).
- [x] Dispatch known inputs and compare every output element with the generated reference (`--max_elements_to_check=0` means all elements at the pinned IREE revision).
- [ ] Capture cold/warm latency, transfer/dispatch timing, CPU usage and RSS.
- [x] Preserve complete owner log and generated artifacts under `~/Downloads/zero-npu-real-inference-20261204-201230`.

## H3 — ZERO command model
- [x] Audit repository and owner-provided local lab evidence for existing model/data assets and provenance; no reusable command corpus or trained model was found.
- [x] Define the nine Indian-English command labels, unknown/reject class and deterministic audio feature contract.
- [x] Select a provisional compact 1,280→32→9 MLP candidate based on available NPU1 operator research; final compiler support/quality remains a gate.
- [ ] Obtain/train the model and record dataset/licence provenance.
- [ ] Compile complete model and all learned post-processing to NPU artifacts.
- [ ] Validate golden vectors and final class selection on NPU.

## H4 — Rust product integration
- [x] Audit the pinned IREE C runtime API surface and `amdxdna` device-creation parameters.
- [x] Implement the native Rust IREE C-API adapter and Phoenix inference harness; pinned-header compilation passed in the preceding CI run.
- [x] Build/link the installed shared IREE runtime after the proactor-pool additions; all required exports, Rust example compilation and `ldd` runtime resolution passed in owner report `zero-iree-rust-link-20261205-131049/rust-link.log`.
- [x] Open the actual Phoenix device through the Rust adapter and cleanly release it after the latest source changes; owner hardware report: `zero-phoenix-device-20261205-131050/device-init.log`.
- [x] Re-run host link/build preflight after the latest proactor-pool and formatting commits.
- [ ] Load a deterministic VMFB fixture, dispatch it on Phoenix and verify the returned class ID.
- [x] Implement persistent Phoenix input-buffer allocation/reuse through the pinned IREE H2D transfer API; verify the created typed view's byte length before retaining it. Native adapter compile/type-check passed CI #1415. [ ] Add runtime fault-injection/lifecycle stress tests and validate allocation/reuse against the installed shared runtime.
- [x] Add Rust-native artifact/sample SHA-256 recording and evaluation-to-launch artifact binding; CI verification passed through #1217.
- [x] Implement the isolated persistent NPU worker process/context with bounded versioned IPC and peer verification; [ ] prove installed-runtime linking/device inference and output-buffer reuse on the owner host.
- [x] Enforce Phoenix device identity, NPU-only model contract and fail-closed inference.
- [x] Add an absolute five-second wall-clock worker IPC request deadline across writes/reads, including partial-frame handling; timeout terminates the worker. CI #1426 passes the partial-read deadline regression alongside clean-EOF/truncated-frame, oversized-frame, invalid-dimension and non-finite-input tests. [ ] Add runtime lifecycle stress coverage and validate timeout behaviour against the installed shared runtime.
- [ ] Prove no compiler/helper process is needed for each product inference.

## H5 — ZERO application
- [x] Rust core, typed intents, versioned bounded Unix IPC and allowlisted skill registry.
- [x] PipeWire audio capture, deterministic preprocessing and terminal push-to-talk capture mode.
- [ ] NPU-only command-classifier integration using the genuine nine-class model. Dedicated `Hey Zero` wake phrase is deferred; v1 uses terminal push-to-talk.
- [x] Spoken same-intent destructive-action confirmation with a 15-second expiry.
- [ ] Validate the OS-managed Polkit/admin boundary and remaining lock-screen, terminal and power-transition postconditions; time, media and volume postconditions are implemented.
- [x] Initial v1 skills: time, media play/pause, volume up/down, terminal, lock screen, shutdown and restart; broader package/application/network/file/developer skills remain future work.
- [x] Local beep feedback with microphone capture stopped during playback.
- [ ] Prerecorded natural-language audio confirmations with approved asset provenance/licence/hash manifest.

## H6 — Ready for owner NPU acceptance
- [ ] Clean reproducible build.
- [x] Synthetic audio-feature golden values, WAV/live feature parity and software IPC/launch/integrity regression tests pass CI; [ ] compiled model golden-vector dispatch tests remain pending.
- [ ] No CPU/GPU inference fallback can be selected.
- [x] Add one consolidated owner acceptance script and a read-only native IREE prerequisite audit.
- [ ] Owner hardware report proves model dispatch and correct outputs.
- [ ] Update status only with evidence-backed acceptance claims.


## Engineering update — 2026-12-05 (normalization graph correction)

- The Rust trainer now accepts the training-derived mean and inverse-standard-deviation vectors when emitting MLIR and embeds both as graph constants.
- The generated graph applies `(input - mean) * inverse_std` through an NPU-side linalg.generic before the first dense layer. The dense layer consumes `%normalized_input`.
- The runtime contract now validates the retained normalization sidecar but passes raw DSP features to the IREE runtime; it no longer applies normalization on the CPU.
- Trainer unit coverage now checks that the generated MLIR contains the normalization operation and that the first matrix multiply consumes the normalized tensor.
- This is a source-level correction only. The generated MLIR has not yet been compiled with the owner's pinned compiler, lowered-IR placement has not been inspected, and physical NPU parity has not been measured. Those gates remain open.


## Engineering update — voice confirmation and artifact binding

- The live assistant no longer blocks on stdin for destructive-action confirmation. It requires the same NPU-recognized intent to be spoken again within 15 seconds; mismatches and expiry fail closed.
- ZERO now has a dependency-free Rust SHA-256 implementation with standard empty-string and `abc` test vectors.
- Training emits an integrity TSV covering the `.zmodel`, normalization sidecar, generated MLIR, metrics and every source recording.
- Phoenix evaluation records hashes for the VMFB, normalization sidecar, manifest and every held-out WAV, plus an aggregate held-out-audio digest. The launch script checks that the model, normalization artifact, predictions and evaluation log still match the successful evaluation record.
- These changes remain subject to current CI. No actual trained model, compiled VMFB or physical NPU evaluation is claimed.


## Dataset quality gate — 2026-12-05

- The Rust collector now plays each captured WAV through PipeWire's `pw-play` and requires explicit `y/yes` approval or `r/retry` before writing the manifest row.
- Rejected takes are deleted and never become labelled training samples. Playback/review errors also remove the candidate file and fail closed.
- This reduces prompt/recording mismatch risk but does not replace later dataset-level quality review or independent label audit.


## Voice feedback policy correction

- Removed `spd-say` and `espeak-ng` runtime TTS invocation from the live assistant because no external TTS dependency or voice asset has been approved for v1.
- Feedback now uses a short locally generated WAV beep and suppresses microphone re-entry while it plays.
- Natural-language prerecorded feedback remains blocked until a source/licence/redistribution manifest and content hashes are approved.


## Input-mode implementation — 2026-12-05

- The live assistant now uses explicit push-to-talk: the user presses Enter, ZERO starts PipeWire capture, VAD returns one utterance, capture is stopped, and only then does the model run.
- No microphone stream is left open while waiting for the next command or while the local feedback beep plays.
- The current trigger is terminal-based Enter-to-speak. The dedicated “Hey Zero” wake-word model remains future work and must be NPU-only; it is not claimed as implemented.


## Model-quality launch gate — 2026-12-05

- The batch evaluator now emits `ZERO_PHOENIX_BATCH_EVAL=COMPLETE` to mean the held-out NPU evaluation ran to completion; this marker does not claim model quality.
- The live assistant launcher separately requires `MODEL_ACCEPTANCE=PASS` in both the result record and evaluation log, in addition to matching artifact hashes.
- The current evaluator deliberately emits `MODEL_ACCEPTANCE=NOT_CLAIMED`, because no owner-approved quality thresholds or genuine command corpus have been established. Therefore live Linux actions remain disabled until real-data acceptance is established. The NPU batch evaluator remains available for testing.


## Safe integration-test mode — 2026-12-05

- Added `--dry-run` to the live assistant and launcher. It still requires a completed NPU evaluation and exact VMFB/normalization/report hash checks, but it never invokes Linux skill execution.
- Live mode separately requires `MODEL_ACCEPTANCE=PASS` in both the result record and evaluation log. The current evaluator emits `NOT_CLAIMED`, so only dry-run is available until owner-approved quality acceptance exists.
- Added a CI regression script that proves live mode rejects an unaccepted model and dry-run passes the evidence gate while forwarding the no-side-effect flag to the assistant.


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


### 2026-12-07 read-only audio-corpus audit

- [x] Add Rust `zero-audio-audit` CLI and document its use for train/validation capture-quality triage.
- [x] Keep test audio sealed: only count test manifest rows; do not resolve or read any test WAV.
- [x] Keep the report path-private and transcript-free; no source audio or manifest mutation.
- [ ] Verify the new binary with formatting, trainer tests and strict Clippy in CI.
- [ ] Owner runs the audit on the local corpus and shares the report. Decide on new train/validation capture only after reviewing the evidence.
