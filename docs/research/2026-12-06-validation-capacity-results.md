# Validation-only model-capacity sweep — 2026-12-06

## Scope and integrity

The owner ran `scripts/model/run-validation-capacity-sweep.sh` against the existing private corpus, selecting the original 90-row validation session `validation-20261206-0739`. All three runs used 180 training samples, 90 validation samples, AdamW weight decay 0.5, and the same seed/configuration apart from hidden width.

The script completed with `ZERO_MODEL_CAPACITY_SWEEP=PASS`. The source manifest SHA-256 was unchanged:

`b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`

The held-out test split was not evaluated. No release model, normalization sidecar, MLIR, VMFB or NPU dispatch was produced. No candidate is accepted.

## Results

| Hidden width | Train samples | Validation samples | Best validation macro accuracy | Best validation macro loss | Early-stop epoch |
|---:|---:|---:|---:|---:|---:|
| 4 | 180 | 90 | 27.78% | 2.191720 | 14 |
| 8 | 180 | 90 | 34.44% | 2.860030 | 31 |
| 16 | 180 | 90 | 38.89% | 2.322381 | 28 |

The earlier width-32, weight-decay-0.5 validation-only run achieved 41.11% macro accuracy and 2.449767 macro loss. Under the established checkpoint/candidate selection rule (macro accuracy first, macro loss as tie-breaker), width 32 remains the leading candidate. Width 16 has a lower loss but does not exceed width 32's macro accuracy.

## Generalization observations

- Width 4 stopped at epoch 14 with training accuracy 48.89% and validation macro accuracy 27.78%. It appears capacity-limited relative to the wider candidates; its lower validation loss does not compensate for low class-balanced accuracy.
- Width 8 reached 91.67% training accuracy by epoch 31 while validation peaked at 34.44% at epoch 19. Validation loss rose to 3.2889 by stopping, consistent with overfitting.
- Width 16 reached 100% training accuracy by epoch 18 while validation peaked at 38.89%. The train/validation gap is severe.
- Width 32 previously reached 100% training accuracy rapidly while validation peaked at 41.11%. Increasing capacity beyond 16 did not establish good generalization.

These results do not establish that hidden width alone is the cause. The current representation is 1,280 pooled log-Mel values from only 180 training utterances, with one speaker and session-independent validation. Representation/session variability and corpus size remain plausible contributors.

## Decision and next gate

1. Keep width 32 / weight decay 0.5 as the best *validation-only candidate* under the current metric; do not call it an accepted model.
2. Do not inspect or use the 90-row test split for more architecture or hyperparameter selection.
3. The next engineering investigation should focus on a lower-dimensional, temporally robust feature representation and its train/inference parity, rather than another unprincipled hidden-width sweep. Any alternative must be implemented in the shared Rust audio feature contract and evaluated on the same train/validation split only.
4. After validation establishes a materially better and stable candidate, run the reserved held-out evaluation once, then proceed to Phoenix graph compilation and physical NPU inference gates.

## Artifact provenance

The owner's uploaded `capacity-results.tar.gz` contained `summary.tsv` and learning curves for widths 4, 8 and 16. It contained no WAV recordings or manifest. The original local output directory was `~/Downloads/zero-model-capacity-sweep-20261206-120242`.
