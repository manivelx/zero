# ZERO validation regularization results — 2026-12-06

## Scope

This report records the owner's local validation-only regularization sweep on the existing private voice corpus. No WAV recordings, manifest rows, or personal audio are included in this repository.

- Validation session: `validation-20261206-0739` (90 rows)
- Training split: 180 rows across two sessions
- Held-out test split: 90 rows; **not evaluated**
- Additional partial validation session: preserved and excluded
- Feature contract: `zero-logmel-experimental-v0`
- Model: MLP 1280 → 32 → 9
- Seed: 20261205
- Epoch limit: 100
- Sweep mode: validation-only; no export, rejection calibration, VMFB compilation, or NPU inference

## Results

| AdamW weight decay | Best validation macro accuracy | Best validation macro loss |
|---:|---:|---:|
| 0.01 | 38.89% | 2.654596 |
| 0.1 | 37.78% | 2.530646 |
| 0.5 | **41.11%** | **2.449767** |

The sweep completed successfully and verified that the source manifest SHA-256 remained unchanged:

`b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`

The best setting is 0.5 among the three tested values, but 41.11% macro accuracy is not an acceptable command model and does not establish generalization.

## Overfitting evidence

The uploaded learning curve for weight decay 0.5 contains 28 epochs. Training accuracy reached 100% by epoch 8 and remained near 100%, while validation accuracy peaked at 41.11% and fell to 36.67% at epoch 28. At the final recorded epoch, training loss was approximately 0.0512 while validation loss was approximately 2.6465.

This confirms that stronger weight decay alone has not resolved the large train/validation gap. It does not establish whether the remaining limitation is primarily model capacity, feature representation, recording variability, or a combination.

## Decision and next experiment

1. Keep the held-out test split sealed. Do not use it to select architecture or hyperparameters.
2. Do not export or accept any model from this sweep.
3. Next, add a validated configurable hidden width to the Rust trainer and generated MLIR/model format, then run a validation-only capacity comparison at widths 4, 8 and 16 with weight decay fixed at 0.5. Keep all other settings and the selected validation session fixed.
4. Compare macro accuracy, macro loss and train/validation gaps. Select nothing unless the validation evidence is materially better and stable.
5. Only after validation-based selection, perform one final training/export and the reserved held-out test evaluation. Physical Phoenix inference and end-to-end microphone tests remain separate acceptance gates.

## Execution boundary

- `TEST_EVALUATION=SKIPPED`
- `NPU_INFERENCE=NOT_RUN`
- `MODEL_EXPORT=SKIPPED`
- `MODEL_ACCEPTANCE=NOT_CLAIMED`

The local summary was written under `~/Downloads/zero-regularization-sweep-20261206-103241/summary.tsv`. The personal recording corpus remains local and private.
