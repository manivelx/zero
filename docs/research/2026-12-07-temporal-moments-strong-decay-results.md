# ZERO model validation update — 2026-12-07

## Scope

Owner-provided archive: `temporal-moments-strong-decay-results.tar.gz`

Feature contract: `zero-logmel-temporal-moments-v1` (640 F32 inputs)  
Validation session: `validation-20261206-0739`  
Training set: 180 samples  
Validation set: 90 samples  
Optimizer regularization: AdamW weight decay 1.0  
Widths: 4, 8, 16, 32

The owner's terminal reported a before/after manifest SHA-256 of:

`b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`

The archive itself contains `summary.tsv` and four train/validation learning curves, but not the manifest digest or trainer console logs. The digest is therefore owner-terminal evidence, not independently recomputed from this archive. The final recorded epoch is not necessarily the selected best-validation checkpoint epoch.

## Results

| Hidden width | Best validation macro accuracy | Best validation macro loss | Training accuracy at final recorded epoch |
|---:|---:|---:|---:|
| 4 | 32.22% | 2.086509 | 73.89% |
| 8 | 31.11% | 2.171136 | 93.33% |
| 16 | **37.78%** | 2.178607 | 99.44% |
| 32 | 36.67% | **2.066495** | 100.00% |

Width 16 has the highest validation macro accuracy. Width 32 has the lowest validation macro loss. Under the existing checkpoint rule (macro accuracy first, macro loss as tie-breaker), width 16 is the within-sweep accuracy leader; this does not make it an accepted model.

## Learning-curve observations

- Width 4 reaches its best validation accuracy at epoch 34, while training accuracy is 70%. This candidate is less overfit than the wider models but has low absolute validation accuracy.
- Width 8 reaches 93.33% training accuracy by epoch 32; validation peaks at 31.11%.
- Width 16 reaches 96.67% training accuracy by epoch 10, with a 37.78% validation peak; training continues toward 99.44%.
- Width 32 reaches 100% training accuracy by epoch 3, while validation remains around 34–37%.

Strong weight decay 1.0 does not remove the generalization gap. The strongest validation accuracy in this sweep (37.78%) matches the earlier temporal-moment sweep's best result (37.78%) and is below the prior original-feature capacity-sweep candidate (41.11%).

## Evidence boundary

The archive contains no test metrics or test WAV contents. Its own terminal output states:
- `TEST_EVALUATION=SKIPPED`
- `MODEL_EXPORT=SKIPPED`
- `NPU_INFERENCE=NOT_RUN`
- `MODEL_ACCEPTANCE=NOT_CLAIMED`

The trainer source confirms validation-only mode filters test rows before audio loading/feature extraction, then returns before rejection calibration, test evaluation and release-artifact writing. This is source inspection plus owner-run validation evidence; it is not a hardware result.

## Engineering decision

1. Do not export or accept any temporal-moment candidate from this sweep.
2. Do not inspect or use the held-out test split for further feature or hyperparameter selection.
3. Stop spending experiments solely on hidden width and weight decay against the same 180/90 split. Those axes have not materially improved generalization.
4. The next useful investigation is the corpus/recording quality and session-shift problem: inspect local recording metadata and quality characteristics without changing WAVs or the manifest, then decide whether additional owner-approved real utterances and additional capture sessions are needed. Any future capture must remain separate from the sealed test session and be assigned to a clearly defined training/validation protocol.
5. Once a candidate shows stable validation generalization under a predeclared criterion, perform the reserved held-out evaluation once, then proceed to Phoenix compilation, NPU command inference and microphone-to-skill acceptance.

## CI

GitHub Actions ZERO CI run #1561 (run ID `47817068328`) completed successfully for commit `636cfe844d8652593bd91635ff49b6faaa867cf8`.

This confirms CI for that source commit only. It does not validate the newly uploaded private-corpus archive or any model artifact.
