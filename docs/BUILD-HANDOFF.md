# ZERO build handoff — current authoritative state

**Updated:** 2026-12-08  
**Active branch:** `development`  
**Preserved branch:** `rust-only`  
**Target:** CachyOS/Linux, AMD Phoenix XDNA1, IREE AMD-AIE / `amdxdna`.

## Owner decision: no more recordings

The owner has completed the personal command-recording work and explicitly does not want to record or re-record any more phrases. Do not run `record-personal-command-corpus.sh`, do not request additional takes, and do not treat new personal recordings as a build prerequisite.

Preserve the existing private personal corpus and all model experiments. The corpus remains on the owner's PC and must not be uploaded or committed.

## Two independent model tracks

1. **Personal voice model:** retain the owner's existing single-speaker corpus, manifest, experiments and local artifacts. This model is for the owner's own use. It is experimental and not yet accepted for live actions.
2. **Public multi-speaker model:** develop separately using legally reusable public data/model resources and speaker-disjoint evaluation. It must not depend on the owner's private recordings.

Never mix the personal validation/test data into public model training or evaluation. Personalization is optional and must not be required by the public release.

## Latest personal-model evidence

The latest temporal-moments validation-only run used:
- 180 training samples;
- 90 samples from validation session `validation-20261206-0739`;
- 640 F32 features (`zero-logmel-temporal-moments-v1`);
- hidden width 32 and AdamW weight decay 0.5.

The 2026-12-08 train-only augmentation experiment reached **40.00% validation macro accuracy** (+2.22 percentage points versus the previous 37.78% run). Training accuracy reached 100% by epoch 7, so severe overfitting remains. Validation recall was especially weak for shutdown (10%) and media play/pause (30%). Test evaluation, export and NPU inference were skipped. This candidate is not accepted. Do not enable live OS actions with it.

The audio audit inspected non-test WAVs read-only. It found no decode/path failures and two clipping heuristic flags; the owner listened to both and chose to retain them. 48 kHz capture inputs are supported and resampled by the shared frontend.

## What is already implemented

- Rust application core, typed intent mapping, exact-action confirmation gate, conservative transcript-to-intent parser and allowlisted Linux skill executor. The transcript parser is a future ASR integration point; it is not yet connected to a speech model.
- PipeWire capture transport, deterministic Rust DSP/log-Mel frontend, VAD/endpointing and fixed-shape feature packing.
- Rust personal command trainer, dataset manifest validation, integrity hashing, validation-only mode and evaluation reporting.
- Rust-to-IREE C API adapter, Phoenix NPU worker and bounded IPC protocol.
- Phoenix known-answer matmul and fused matmul+bias smoke fixtures have passed on the owner's hardware.
- CI #1622 (run `47845373462`, exact head `25b1133836fcd46908e9f15e046943409bda1e5d`) passed both `rust-policy` and `native-iree-api`, including dry-run-by-default and the verified live-launch marker. CI #1627 (run `47845725456`, exact head `ba222ace83dd3ad404977dc7550ac79f5c53e1b9`) passed both jobs after PipeWire overflow/EOF hardening. CI #1647 (run `47847102017`, exact head `70ec3be4d0ca5f49ea4bdd10e53670c7c6df5d1b`) passed both jobs for the train-only augmentation code. CI #1665 (run `47848041470`, exact head `e3f4102b13752285fc64ab28068fe89c7990d9d9`) passed both jobs for logind lock-state verification and the one-second LockedHint timeout. Check the latest head's run before declaring CI green.

The owner acceptance run on 2026-12-08 completed with `ACCEPTANCE_EXIT=0`: formatting, Rust policy, workspace/trainer tests, strict Clippy, shell regressions, native IREE binding generation, native adapter compilation and shared-runtime link tests passed. The pinned IREE generic BF16 256×256 matmul smoke executed through explicit `amdxdna` on Phoenix and checked all outputs. These are software/runtime and generic NPU milestones; they do not prove a trained ZERO command model has run successfully on Phoenix.

## Remaining build gates

- **Project licence:** Apache-2.0 is selected and committed in the root `LICENSE`, workspace Cargo metadata and standalone trainer manifest. Third-party dependencies, models and datasets retain their own licences; see `docs/LICENSING-STATUS.md`.

### Repository/software work
- Keep CI green for the latest `development` head.
- Keep documentation consistent with the no-more-recording decision and two-model split.
- Audit runtime failure handling, confirmation state, skill postconditions and artifact/model-version binding.
- Continue the public ASR feasibility gate: Moonshine Tiny Streaming is only a compiler-investigation candidate; no complete ASR model is proven on Phoenix. See `docs/research/2026-12-07-public-asr-phoenix-feasibility.md`.
- Keep the personal candidate separate and unaccepted until it meets predeclared quality criteria.

### Owner-PC / Phoenix work — only when the software gates are ready
- If the owner wants to continue personal-model training, run the prepared validation-only train-feature-augmentation experiment against the existing corpus. It requires no new recordings, leaves the manifest/WAVs unchanged, and does not read held-out test WAV contents. It can be run directly with `bash scripts/model/run-validation-augmentation-experiment.sh`, or opted into the one-shot acceptance run with `ZERO_RUN_PERSONAL_AUGMENTATION=1 bash scripts/build/zero-owner-acceptance.sh`. Review validation results before any model export.
- Build/link the latest native adapter against the installed shared IREE runtime.
- Compile the complete candidate graph using the pinned Phoenix toolchain. The compile-only gate `scripts/npu/phoenix-compile-zero-command-model.sh` verifies the model, normalization, metrics, learning-curve and MLIR hashes against the trainer integrity manifest, verifies the pinned IREE source/submodule revisions, then emits a VMFB without dispatching it. Its stubbed-toolchain regression passed in CI #1721 and #1725 both passed `rust-policy` and `native-iree-api`; #1725 includes the symlink-hardening regression. It requires a previously exported full-training candidate; the 2026-12-08 validation-only run intentionally produced no model/MLIR export.

  Run it against an existing full-training export (not the 2026-12-08 validation-only directory):
  `bash scripts/npu/phoenix-compile-zero-command-model.sh "$HOME/Downloads/zero-command-model-<timestamp>/zero-command-v1.mlir"`.
- Inspect the lowered graph to prove normalization, learned layers, rejection and class selection stay on the NPU.
- Dispatch golden vectors and held-out audio on the physical Phoenix NPU.
- Validate PipeWire microphone capture, end-to-end push-to-talk, feedback, and each Linux skill on CachyOS. In particular, confirm the owner's existing Quickshell/X11 locker handles logind's Lock signal and sets `LockedHint=yes`; do not modify Quickshell, SDDM or desktop configuration as part of this check.
- Verify shutdown/restart confirmation and failure/cancellation behavior without risking accidental power actions.

## Safety and product constraints

- The compiled assistant and its shell launcher both default to dry-run. Live execution requires explicit `--live` plus `--evaluation-result <RESULT.txt>`: the **executable itself** re-hashes the VMFB, normalization, integrity manifest, dataset manifest, predictions, evaluation log and every `SHA256SUMS` entry, and then **recomputes acceptance from the hash-bound NPU predictions** against the compiled-in policy (`AcceptancePolicy::CURRENT`). No environment variable, flag or `MODEL_ACCEPTANCE=PASS` text can authorize live mode. The policy is currently provisional and unapproved, so live mode is refused for every model until the owner approves thresholds in a reviewed change. This verifies integrity and consistency, not authenticity (the evidence is unsigned). The assistant passes pinned descriptor paths to the worker; the worker re-hashes the opened artifacts and pins its own descriptors before IREE initialization. This prevents pathname replacement between verification and loading. It is still not cryptographic authenticity: a same-UID process able to modify the underlying inode in place remains outside this integrity guarantee.
- Do not let the current low-accuracy personal model execute Linux skills.
- Shutdown/restart require a fresh, exact-intent confirmation; unknown or mismatched commands fail closed.
- No arbitrary shell text from recognition.
- No CPU/GPU/remote learned-inference fallback.
- CPU may perform deterministic capture, DSP, routing, policy and OS actions only.
- Do not modify kernel, driver, firmware, boot, permissions, udev or desktop configuration without separate owner approval.
- V1 is push-to-talk direct command recognition, not conversational AI. `Hey Zero` wake-word support is later work.
- Feedback is currently a local generated beep; do not claim the beep speaks natural-language prompts.

## Build completion definition

- **Software build complete:** clean reproducible build, formatting, tests, Clippy, shell checks and CI all pass.
- **Phoenix model validated:** the complete accepted command model is compiled and dispatched on the physical NPU with golden and held-out evidence, with no learned CPU/GPU fallback. The new compile-only gate is a prerequisite check, not this validation.
- **ZERO v1 complete:** microphone-to-NPU-to-safe-skill-to-feedback flow passes on CachyOS, model quality is accepted, all required skills and destructive-action safeguards are validated.

Do not report the project as complete until all three gates have evidence. The current state is not yet complete.
