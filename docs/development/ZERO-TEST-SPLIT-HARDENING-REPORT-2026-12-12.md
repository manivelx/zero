# ZERO held-out test-split acceptance hardening

Date: 2026-12-12

## Finding addressed

The live-evidence verifier previously recomputed acceptance metrics from the
prediction file's own `expected_class_id` values without proving that the
prediction sample IDs came from the dataset manifest's `test` split. A
self-consistent prediction bundle for an easier subset, or for samples from
another split, could therefore be evaluated as though it were the held-out test
set.

## Change

`tools/zero-model-trainer/src/acceptance.rs` now parses the hash-verified
10-column dataset manifest and constructs the exact set of test-split sample IDs
and their class IDs. Before calculating acceptance metrics, it requires that:

- every prediction ID exists in the manifest's test split;
- each prediction's expected class equals the class recorded in the manifest;
- every test-split sample appears exactly once (the prediction parser and
  manifest parser both reject duplicate IDs);
- the manifest header, row width, required fields, split names and command labels
  are valid; and
- the manifest contains at least one test sample.

The manifest is the same file whose SHA-256 is checked against both the training
integrity manifest and the evaluation result. The verifier does not trust labels
or split membership asserted by the prediction file.

## Regression tests added

Five tests cover missing test samples, validation samples included as test
predictions, expected-label mismatch, unexpected prediction IDs, and duplicate
manifest sample IDs. The earlier three Claude-session regression tests remain.

## Checks performed in this environment

- `bash -n` on every shell script: PASS.
- All six `scripts/tests/*.sh` scripts: PASS.
- Static inspection confirms the test-split check runs after prediction parsing
  and before acceptance metrics are recomputed.
- No Rust toolchain is installed in this environment. `cargo fmt`, `cargo test`,
  `cargo clippy`, and the Cargo dependency-graph policy check were NOT run.

The trainer test count is expected to be 120 if the original 112 tests and the
three earlier Claude-session tests are all present; confirm with Cargo on the
CachyOS development machine. This is an expectation, not a test result.

## Remaining limitations

- The new Rust code and tests remain uncompiled and unexecuted until PC-side
  Cargo validation succeeds.
- This check establishes that the prediction rows cover the manifest's declared
  test split. It does not independently prove the dataset split was correctly
  assigned at dataset-creation time, nor does it provide cryptographic
  authenticity against an actor able to rewrite every artifact and recompute
  every hash.
- Model retraining, sealed test evaluation, Phoenix command-model compilation,
  actual NPU inference, CPU-vs-NPU comparison, and microphone end-to-end testing
  remain PC/NPU-only tasks.

Live execution remains disabled. No acceptance policy was approved or changed,
no private voice data was accessed or included, and nothing was merged.
