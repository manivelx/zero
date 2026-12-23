# ZERO project status and handoff

Last updated: 2026-12-23
Repository: https://github.com/manivelx/zero
Working branch: `audit/reviewed-fixes`

## Current stage

ZERO is in the **training/validation diagnostic hardening stage**, before the final Phoenix NPU compile and microphone acceptance test. The project is not complete or accepted yet.

### Implemented / previously reported

- Rust training pipeline and deterministic multinomial logistic-regression diagnostic have been developed.
- The diagnostic is intended for training/evaluation only; it must not become a product inference path, export a model, alter MLP state or acceptance state, or use held-out test data for hyperparameter selection.
- The 640-feature `zero-logmel-temporal-moments-v2` feature contract is the current documented target.
- Claude's **`zero-logreg-diagnostic(1).patch`** (the numbered revision, not the older patch) has now been applied to this GitHub branch. The four source changes were committed in this sequence; final patch commit: `b22a643891042aad2b8d53dd7693fc1811b0b517`.
- The user previously reported `cargo fmt` passing and 146 tests passing.
- A previous Clippy run reported four `clippy::useless_vec` findings in test fixtures. These must be checked against the current tree; do not blindly change all Vecs to arrays.
- A validation-protocol review identified a possible ordering issue: validation-class coverage must not influence cross-validation or lambda selection. Confirm the exact implementation in the current source before changing it, and keep validation scoring to the intended single final evaluation.

These test counts and results are historical user-reported results, not a fresh CI claim for this commit.

## Not yet accepted / outstanding

1. [x] Apply Claude patch `zero-logreg-diagnostic(1).patch` to the exact expected base blobs on `audit/reviewed-fixes`. Added `src/logreg.rs` and updated `src/main.rs`, `src/lib.rs`, and `README.md`. The patch's expected base blob hashes matched GitHub before application.
2. Inspect and resolve the four previously reported Clippy findings, if still present (not yet re-run).
3. Verify that cross-validation and lambda selection use training sessions only, and that the validation split is consulted only for the final validation evaluation.
4. Run formatting, full tests, and Clippy; record exact commands and results in CI or this file.
5. Compile the generated model to VMFB using the owner's pinned Phoenix/XDNA1 toolchain.
6. Run real microphone inference on the AMD Phoenix NPU (`/dev/accel/accel0`) and capture measured results.
7. Only after successful NPU compile and microphone testing, assess model acceptance. Do not claim completion before then.

## Hardware and safety constraints

- Target: AMD Phoenix XDNA1 NPU, `/dev/accel/accel0`, PCI `1022:1502`.
- Rust-only project. No Python/C++ inference implementation and no CPU/GPU inference fallback.
- Fail closed if the NPU path is unavailable or inference cannot be verified.
- CPU may perform capture, VAD, feature extraction, policy and permitted actions; learned inference/classification must run on the NPU.
- No live actions, shutdown or restart without explicit confirmation.
- Keep MRX integration out of scope until ZERO's model and voice pipeline are validated.

## Known compiler work

The previously identified IREE AMD-AIE compiler blocker involved dispatch
`zero_command_classifier_dispatch_1_matmul_1x16x640_f32`, with the M0/numRows=4 zero-pack sentinel issue in `KernelDispatch.cpp`. A separate bias-constant NPU-safe handling issue was also open. Re-check these against the current compiler/toolchain before assuming they remain unchanged.

## Collaboration rules

- Claude/GitHub Actions: remote analysis, review, and CI.
- Codex/local PC: owner-side Phoenix compiler, VMFB and microphone testing.
- Do not ask the owner to paste Rust source into a shell. Shell commands should be executable commands only; source changes belong in files/patches/commits.
- Prefer making and committing repository changes directly when the GitHub connection supports it. Report exact commit SHA, branch and CI evidence.
- Do not silently claim local uncommitted changes are present on GitHub. Verify branch contents before reporting a patch as committed.
- Preserve project history; do not force-push or overwrite unrelated work.
