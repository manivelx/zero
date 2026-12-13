#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -lt 2 || $# -gt 5 ]]; then
  echo "Usage: $0 <dataset-root> <manifest.tsv> [epochs=100] [seed=20261205] [speaker-independent|session-independent]" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
DATASET_ROOT="$(realpath "$1")"
MANIFEST="$(realpath "$2")"
EPOCHS="${3:-100}"
SEED="${4:-20261205}"
SPLIT_MODE="${5:-speaker-independent}"
VALIDATION_SESSION_ID="${ZERO_VALIDATION_SESSION_ID:-}"
WEIGHT_DECAY="${ZERO_WEIGHT_DECAY:-0.0}"
HIDDEN_SIZE="${ZERO_HIDDEN_SIZE:-32}"
VALIDATION_ONLY="${ZERO_VALIDATION_ONLY:-0}"
AUGMENT_TRAINING="${ZERO_TRAIN_AUGMENTATION:-0}"
VALIDATION_CANDIDATE_EXPORT="${ZERO_VALIDATION_CANDIDATE_EXPORT:-0}"
OUT="$HOME/Downloads/zero-command-model-$(date -u +%Y%m%d-%H%M%S)"
MODEL="$OUT/zero-command-v1.zmodel"

[[ -d "$DATASET_ROOT" ]] || { echo "Dataset root is not a directory" >&2; exit 2; }
[[ -f "$MANIFEST" ]] || { echo "Manifest does not exist" >&2; exit 2; }
[[ "$EPOCHS" =~ ^[0-9]+$ ]] && (( EPOCHS >= 1 && EPOCHS <= 2000 )) || {
  echo "Epochs must be in 1..=2000" >&2
  exit 2
}
[[ "$SEED" =~ ^[0-9]+$ ]] || { echo "Seed must be an unsigned integer" >&2; exit 2; }
[[ "$SPLIT_MODE" == "speaker-independent" || "$SPLIT_MODE" == "session-independent" ]] || {
  echo "Split mode must be speaker-independent or session-independent" >&2
  exit 2
}
[[ "$WEIGHT_DECAY" =~ ^([0-9]+([.][0-9]*)?|[.][0-9]+)$ ]] || {
  echo "ZERO_WEIGHT_DECAY must be a non-negative decimal" >&2
  exit 2
}
[[ "$HIDDEN_SIZE" =~ ^[0-9]+$ ]] && (( HIDDEN_SIZE >= 4 && HIDDEN_SIZE <= 128 )) || {
  echo "ZERO_HIDDEN_SIZE must be in 4..=128" >&2
  exit 2
}
[[ "$VALIDATION_ONLY" == "0" || "$VALIDATION_ONLY" == "1" ]] || {
  echo "ZERO_VALIDATION_ONLY must be 0 or 1" >&2
  exit 2
}
[[ "$AUGMENT_TRAINING" == "0" || "$AUGMENT_TRAINING" == "1" ]] || {
  echo "ZERO_TRAIN_AUGMENTATION must be 0 or 1" >&2
  exit 2
}
[[ "$VALIDATION_CANDIDATE_EXPORT" == "0" || "$VALIDATION_CANDIDATE_EXPORT" == "1" ]] || {
  echo "ZERO_VALIDATION_CANDIDATE_EXPORT must be 0 or 1" >&2
  exit 2
}
[[ "$VALIDATION_CANDIDATE_EXPORT" == "0" || "$VALIDATION_ONLY" == "1" ]] || {
  echo "Validation candidate export requires ZERO_VALIDATION_ONLY=1" >&2
  exit 2
}
command -v cargo >/dev/null 2>&1 || { echo "Cargo is required" >&2; exit 2; }
command -v sha256sum >/dev/null 2>&1 || { echo "sha256sum is required" >&2; exit 2; }

mkdir -p "$OUT"
LOG="$OUT/training.log"
{
  echo "ZERO_COMMAND_MODEL_BUILD=START"
  echo "DATASET_ROOT=$DATASET_ROOT"
  echo "MANIFEST=$MANIFEST"
  echo "LABELS=$ROOT/models/manifests/command-v1.labels"
  echo "OUTPUT_DIR=$OUT"
  echo "RUST_ONLY_TRAINER=YES"
  echo "SYNTHETIC_DATA=NO"
  echo "SPLIT_MODE=$SPLIT_MODE"
  echo "WEIGHT_DECAY=$WEIGHT_DECAY"
  echo "HIDDEN_SIZE=$HIDDEN_SIZE"
  echo "VALIDATION_ONLY=$VALIDATION_ONLY"
  echo "TRAIN_AUGMENTATION=$AUGMENT_TRAINING"
  echo "VALIDATION_CANDIDATE_EXPORT=$VALIDATION_CANDIDATE_EXPORT"
} | tee "$LOG"

TRAINER_EXTRA_ARGS=()
if [[ -n "$VALIDATION_SESSION_ID" ]]; then
  TRAINER_EXTRA_ARGS+=(--validation-session-id "$VALIDATION_SESSION_ID")
  echo "VALIDATION_SESSION_ID=$VALIDATION_SESSION_ID" | tee -a "$LOG"
fi
TRAINER_EXTRA_ARGS+=(--weight-decay "$WEIGHT_DECAY")
TRAINER_EXTRA_ARGS+=(--hidden-size "$HIDDEN_SIZE")
TRAINER_EXTRA_ARGS+=(--validation-only "$([[ "$VALIDATION_ONLY" == "1" ]] && echo true || echo false)")
TRAINER_EXTRA_ARGS+=(--augment-training "$([[ "$AUGMENT_TRAINING" == "1" ]] && echo true || echo false)")
TRAINER_EXTRA_ARGS+=(--validation-candidate-export "$([[ "$VALIDATION_CANDIDATE_EXPORT" == "1" ]] && echo true || echo false)")

CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer" cargo run --release \
  --manifest-path "$ROOT/tools/zero-model-trainer/Cargo.toml" --bin zero-model-trainer -- \
  --dataset-root "$DATASET_ROOT" \
  --manifest "$MANIFEST" \
  --labels "$ROOT/models/manifests/command-v1.labels" \
  --output "$MODEL" \
  --epochs "$EPOCHS" \
  --seed "$SEED" \
  --split-mode "$SPLIT_MODE" \
  "${TRAINER_EXTRA_ARGS[@]}" 2>&1 | tee -a "$LOG"

if [[ "$VALIDATION_ONLY" == "1" ]]; then
  CURVE="$MODEL.learning-curve.tsv"
  [[ -s "$CURVE" ]] || { echo "Missing validation learning curve: $CURVE" | tee -a "$LOG"; exit 20; }
  echo "ZERO_VALIDATION_EXPERIMENT=PASS" | tee -a "$LOG"
  echo "TEST_EVALUATION=SKIPPED" | tee -a "$LOG"
  echo "MODEL_EXPORT=$([[ "$VALIDATION_CANDIDATE_EXPORT" == "1" ]] && echo VALIDATION_ONLY_CANDIDATE || echo SKIPPED)" | tee -a "$LOG"
  echo "NPU_INFERENCE=NOT_RUN" | tee -a "$LOG"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED" | tee -a "$LOG"
  echo "REPORT_DIR=$OUT" | tee -a "$LOG"
  exit 0
fi

NORMALIZATION="$MODEL.norm.f32le"
MLIR="$OUT/zero-command-v1.mlir"
METRICS="$MODEL.metrics.tsv"
LEARNING_CURVE="$MODEL.learning-curve.tsv"
RELEASE_MANIFEST="$OUT/zero-command-v1.manifest.md"
for artifact in "$MODEL" "$NORMALIZATION" "$MLIR" "$METRICS" "$LEARNING_CURVE" "$RELEASE_MANIFEST"; do
  [[ -s "$artifact" ]] || { echo "Missing or empty model artifact: $artifact" | tee -a "$LOG"; exit 20; }
done

(
  cd "$OUT"
  sha256sum "$(basename "$MODEL")" "$(basename "$NORMALIZATION")" \
    "$(basename "$MLIR")" "$(basename "$METRICS")" "$(basename "$LEARNING_CURVE")" \
    "$(basename "$RELEASE_MANIFEST")" > SHA256SUMS
)
{
  echo "MODEL_SHA256=$(sha256sum "$MODEL" | awk '{print $1}')"
  echo "NORMALIZATION_SHA256=$(sha256sum "$NORMALIZATION" | awk '{print $1}')"
  echo "MLIR_SHA256=$(sha256sum "$MLIR" | awk '{print $1}')"
  echo "RELEASE_MANIFEST_SHA256=$(sha256sum "$RELEASE_MANIFEST" | awk '{print $1}')"
  echo "ZERO_COMMAND_MODEL_BUILD=PASS"
  echo "NPU_INFERENCE=NOT_RUN"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
  echo "REPORT_DIR=$OUT"
} | tee -a "$LOG"
