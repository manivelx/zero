# ZERO — Claude Handoff (2026-12-12)

## Starting point

- Repository: https://github.com/manivelx/zero
- Working branch: `audit/reviewed-fixes`
- Latest branch commit at handoff publication: `685a4fef507f647101c79afdb6e0336dcf79bd0b`
- Housekeeping commit (nested Cargo target ignore): `ad7d24832883d02917342535aa59d522facce15a`
- Audited code commit: `af46038d76337b29727b163fa74fcb1796ffd1a3`
- Draft PR: https://github.com/manivelx/zero/pull/1
- PR base: `development`; do not merge automatically.
- The PR contains the audited code plus housekeeping and handoff documentation. Confirm exact ahead/behind counts from GitHub before rebasing or merging.

## User's goal and non-negotiable constraints

ZERO v1.0 is a lightweight, offline, Rust-first Linux voice-command assistant for CachyOS. It listens, recognizes a small fixed set of intents, executes allowlisted Linux actions, and gives audio confirmation. It is not a conversational AI.

- Keep application implementation Rust-first. Do not introduce Python or C++ application code.
- No hosted APIs or cloud inference.
- Do not request, generate, or record new user voice samples.
- Preserve the user's existing private voice corpus and private personal model. Never upload the corpus.
- Keep private single-speaker data separate from any future public multi-speaker dataset/model.
- Do not change the user's desktop/session setup, SDDM, Quickshell, or lock-screen configuration.
- Keep live execution disabled until the user explicitly approves the policy and all evidence gates are genuinely satisfied.
- Never claim the trained command model works on the Phoenix NPU based only on generic NPU smoke tests.
- Do not merge the PR or change the target branch without explicit user approval.
- User prefers sustained progress with few interruptions. Work through all repository-only tasks and stop only at genuine PC-only checkpoints.

## Hardware / local environment

User's PC:
- CachyOS, Ryzen 7 8700F, 32 GB RAM.
- AMD Phoenix XDNA1 NPU, PCI ID `1022:1502`, device `RyzenAI-npu1`.
- NPU firmware previously reported as `1.5.2.380`.
- IREE AMD-AIE source pin: `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- IREE submodule pin: `26083307b8753a11870b8caf590afea15c9429fa`.
- User's private dataset: `$HOME/zero-speech-data`; manifest: `$HOME/zero-speech-data/manifest.tsv`.

The assistant cannot access this PC filesystem or run its hardware tests. Ask the user for a command/log only when a real PC-side step is reached.

## Intent classes

Nine classes:
1. `unknown`
2. `show_time`
3. `media_play_pause`
4. `volume_up`
5. `volume_down`
6. `open_terminal`
7. `lock_screen`
8. `shutdown`
9. `restart`

The recognized audio/model output must map only to typed intents and allowlisted commands. Never interpret recognized text as a shell command. Shutdown/restart need independent explicit confirmation and remain disabled unless the complete safety policy is approved.

## Dataset and previous model evidence

Manifest previously had 392 rows: 180 train, 122 validation, 90 test. Existing private corpus had 302 non-test WAVs audited with no path/decode failures; two mild clipping flags were retained by user choice.

Latest validation-only augmentation experiment before this audit:
- 180 training / 90 validation samples.
- Best validation macro accuracy: 40.00% (previous experiment 37.78%).
- Class recalls: unknown 80%, show_time 20%, media_play_pause 40%, volume_up 40%, volume_down 40%, open_terminal 30%, lock_screen 40%, shutdown 20%, restart 50%.
- Test evaluation skipped; model export and NPU inference skipped.
- Training accuracy reached 100% by epoch 7; this is a warning for overfitting, not a quality claim.
- Augmentation operated on training feature copies only; source WAVs and manifest were unchanged.
- Manifest SHA256 at that point: `b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`.

Historical full-training candidate had raw test accuracy 33.33%, post-rejection accuracy 32.22%, unknown FAR 70%, known FRR 26.25%. Do not conflate those old metrics with the later validation-only experiment. Neither candidate is accepted.

## NPU status

Previously passed:
- Generic IREE Phoenix NPU BF16 matmul smoke (256x256, 4x4 core grid, output checked).
- Generic fused matmul+bias fixture through Rust adapter (1024 outputs, zero mismatches).

Not yet demonstrated:
- ZERO trained command model compilation to Phoenix-compatible artifact.
- Actual command model dispatch on Phoenix NPU.
- End-to-end microphone -> features -> command model -> intent -> dry-run skill.
- Safe live execution.

Generic matmul success is not evidence of command-model success.

## What changed in the audited branch

Commit `af46038d76337b29727b163fa74fcb1796ffd1a3` contains:
- Feature contract v2 and band-limited resampling; old v1 model/normalization artifacts are intentionally rejected.
- Class-aware rejection calibration and stricter destructive-intent margin handling.
- Wilson confidence intervals and sample-size / validation-selection limitations in evaluation reporting.
- Bounded subprocess execution, trusted system-control executable resolution, process-group cleanup, and captured-output limits.
- In-process evidence verification and retained artifact file descriptors through worker startup to reduce path replacement / TOCTOU risk.
- Provisional evaluator framework; it does not emit an acceptance PASS marker.
- Live execution remains gated off.

Housekeeping commit `ad7d24832883d02917342535aa59d522facce15a` adds `/tools/zero-model-trainer/target/` to `.gitignore`, preventing nested Cargo build output from being accidentally staged.

## Validation evidence already reported by user

On the local CachyOS machine, before the housekeeping/handoff documentation commits:
- `cargo fmt --all -- --check` passed.
- `git diff --check` passed.
- `cargo clippy --workspace --all-targets -- -D warnings` passed.
- `bash scripts/check-rust-only-policy.sh` passed.
- `cargo test --workspace`: 308 passed, 0 failed.
- `cargo test --manifest-path tools/zero-model-trainer/Cargo.toml`: 112 passed, 0 failed.
- Total: 420 tests passed, 0 failed.

These were local results, not CI results. At handoff preparation, GitHub Actions workflow runs and commit status checks for the branch head returned no runs/status entries. Re-check current PR checks rather than assuming CI is configured.

## Required next work — proceed autonomously where possible

### 1. Re-establish repository state
- Fetch the latest `audit/reviewed-fixes` and inspect the draft PR.
- Read the current `docs/STATUS.md`, `docs/BUILD-HANDOFF.md`, `docs/development/HYBRID-BUILD-CHECKLIST.md`, `docs/models/AUDIO-FEATURE-CONTRACT.md`, and `docs/models/DATASET-AND-TRAINING-PIPELINE.md`.
- Confirm branch and PR head SHAs. Do not overwrite the user's work.
- Review the changes in `af46038` independently, especially acceptance evidence binding, process-group cleanup, calibration math, and feature resampler tests. Fix only demonstrable defects and add regression tests.

### 2. Finish repository-only validation
- Inspect all CI workflows and determine why the pushed commit has no workflow runs/status checks. Do not claim CI passed if no run exists.
- Run or configure reproducible Rust-only checks in CI if the repository already supports this; avoid introducing large unrelated workflow changes.
- Ensure nested Cargo targets are ignored.
- Ensure documentation consistently says v2 artifacts require retraining and live execution remains disabled.
- Review whether artifact evidence binds the exact model, normalization, class map, feature contract, dataset split, and predictions. Identify any remaining mutable-path or stale-evidence weaknesses.
- Keep all changes on `audit/reviewed-fixes` (or a clearly named follow-up branch) and report commit SHAs. Do not merge.

### 3. Retrain feature-contract v2 using only existing private data
- Inspect the current training CLI/scripts and document the exact safe command for the user's machine.
- Reuse only the existing private corpus and manifest. No new recordings, no re-recordings, no public-data mixing.
- Preserve train/validation/test boundaries. Do not use test WAV contents, labels, or metrics for epoch, threshold, feature, or hyperparameter selection.
- Keep the test set sealed until the model/checkpoint and thresholds are frozen.
- Do not run broad arbitrary hyperparameter sweeps. Explain any proposed experiment and its rationale.
- Record exact command, code SHA, manifest hash, feature-contract version, seed, split IDs, and artifact hashes.
- If a PC-only operation is required, prepare a single safe command sequence and stop for the user's execution/logs.

### 4. Evaluate honestly
- Evaluate the frozen v2 candidate on the untouched test split once.
- Report confusion matrix, per-class recall/support, macro-F1, accuracy, unknown false acceptance, known false rejection, destructive false activations, shutdown/restart cross-confusions, and Wilson intervals.
- Explicitly discuss tiny sample sizes and session/speaker correlation.
- Never convert a weak result into an acceptance claim. Current provisional targets (90% held-out accuracy, macro F1 >=0.90, every class recall >=80%, unknown false acceptance <=5%, zero observed unintended destructive activations, with confidence intervals supporting applicable limits) are NOT approved policy and are not permission to enable live execution.

### 5. Phoenix NPU and voice pipeline — PC-only gate
- Prepare build prerequisites and a deterministic command-model compilation flow using the pinned IREE/Peano toolchain.
- Compile the actual trained v2 command model, not a generic matmul fixture.
- Run deterministic CPU-vs-NPU comparisons on all classes and report numerical tolerances/mismatches.
- Then perform end-to-end microphone inference and skill dry-run.
- Keep shutdown/restart and all live actions disabled.
- Stop and request user-side execution when hardware access is required. Never pretend to run PC commands remotely.

## Handoff response expected from Claude

Return:
1. Exact branch/commit and PR state.
2. Repository/CI review findings, with file/line references and severity.
3. Fixes made and tests run, with actual counts and outputs.
4. Exact next PC-side command(s), only when ready.
5. Remaining blockers, clearly separating repository work from PC/NPU work.
6. Explicit confirmation that no new recordings were requested, private data was not uploaded, and live execution remains disabled.

Do not stop after a superficial status summary. Complete all safe repository-only work, but do not cross the PC-only or user-approval gates.
