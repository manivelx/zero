#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C
umask 077

if [[ $# -lt 2 || $# -gt 3 ]]; then
  echo "Usage: bash $0 <dataset-root> <manifest.tsv> [validation-session-id]" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
DATASET_ROOT="$(realpath "$1")"
MANIFEST="$(realpath "$2")"
VALIDATION_SESSION_ID="${3:-${ZERO_VALIDATION_SESSION_ID:-validation-20261206-0739}}"
EPOCHS="${ZERO_EXPERIMENT_EPOCHS:-100}"
SEED="${ZERO_EXPERIMENT_SEED:-20261205}"
HIDDEN_SIZES=(4 8 16)
WEIGHT_DECAY=0.5
STAMP="$(date -u +%Y%m%d-%H%M%S)"
SWEEP_DIR="$HOME/Downloads/zero-model-capacity-sweep-$STAMP"
SUMMARY="$SWEEP_DIR/summary.tsv"

[[ -d "$DATASET_ROOT" ]] || { echo "Dataset root is not a directory" >&2; exit 2; }
[[ -f "$MANIFEST" ]] || { echo "Manifest does not exist" >&2; exit 2; }
[[ "$VALIDATION_SESSION_ID" =~ ^[A-Za-z0-9_-]{1,64}$ ]] || {
  echo "Validation session ID is invalid" >&2
  exit 2
}
[[ "$EPOCHS" =~ ^[0-9]+$ ]] && (( EPOCHS >= 1 && EPOCHS <= 2000 )) || {
  echo "ZERO_EXPERIMENT_EPOCHS must be in 1..=2000" >&2
  exit 2
}
[[ "$SEED" =~ ^[0-9]+$ ]] || { echo "ZERO_EXPERIMENT_SEED must be an unsigned integer" >&2; exit 2; }

mkdir -p "$SWEEP_DIR"
MANIFEST_SHA256_BEFORE="$(sha256sum "$MANIFEST" | awk '{print $1}')"
printf 'hidden_size\tweight_decay\ttrain_samples\tvalidation_samples\tbest_validation_macro_accuracy\tbest_validation_macro_loss\tselected_validation_accuracy\tselected_validation_loss\tearly_stopping_epoch\treport_dir\n' > "$SUMMARY"

echo "ZERO_MODEL_CAPACITY_SWEEP=START"
echo "VALIDATION_SESSION_ID=$VALIDATION_SESSION_ID"
echo "TEST_EVALUATION=SKIPPED"
echo "HIDDEN_SIZE_VALUES=${HIDDEN_SIZES[*]}"
echo "WEIGHT_DECAY=$WEIGHT_DECAY"

for hidden_size in "${HIDDEN_SIZES[@]}"; do
  CAPTURE="$SWEEP_DIR/hidden-size-$hidden_size.console.log"
  ZERO_VALIDATION_SESSION_ID="$VALIDATION_SESSION_ID" \
  ZERO_WEIGHT_DECAY="$WEIGHT_DECAY" \
  ZERO_HIDDEN_SIZE="$hidden_size" \
  ZERO_VALIDATION_ONLY=1 \
    bash "$ROOT/scripts/model/train-command-model.sh" \
      "$DATASET_ROOT" "$MANIFEST" "$EPOCHS" "$SEED" session-independent \
      > "$CAPTURE" 2>&1 || {
        echo "SWEEP_RUN=FAIL HIDDEN_SIZE=$hidden_size"
        tail -n 35 "$CAPTURE"
        exit 20
      }

  REPORT_DIR="$(sed -n 's/^REPORT_DIR=//p' "$CAPTURE" | tail -n 1)"
  [[ -n "$REPORT_DIR" && -s "$REPORT_DIR/training.log" ]] || {
    echo "Missing trainer report for hidden size $hidden_size" >&2
    exit 21
  }
  TRAINING_LOG="$REPORT_DIR/training.log"
  read_metric() {
    awk -F= -v key="$1" '$1 == key { value=$2 } END { print value }' "$TRAINING_LOG"
  }

  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$hidden_size" \
    "$WEIGHT_DECAY" \
    "$(read_metric TRAIN_SAMPLES)" \
    "$(read_metric VALIDATION_SAMPLES)" \
    "$(read_metric BEST_VALIDATION_MACRO_ACCURACY)" \
    "$(read_metric BEST_VALIDATION_MACRO_LOSS)" \
    "$(read_metric SELECTED_VALIDATION_ACCURACY)" \
    "$(read_metric SELECTED_VALIDATION_LOSS)" \
    "$(read_metric EARLY_STOPPING_EPOCH)" \
    "$REPORT_DIR" >> "$SUMMARY"

  echo "SWEEP_RUN=PASS HIDDEN_SIZE=$hidden_size WEIGHT_DECAY=$WEIGHT_DECAY BEST_VALIDATION_MACRO_ACCURACY=$(read_metric BEST_VALIDATION_MACRO_ACCURACY) BEST_VALIDATION_MACRO_LOSS=$(read_metric BEST_VALIDATION_MACRO_LOSS)"
  sleep 2
done

MANIFEST_SHA256_AFTER="$(sha256sum "$MANIFEST" | awk '{print $1}')"
[[ "$MANIFEST_SHA256_BEFORE" == "$MANIFEST_SHA256_AFTER" ]] || {
  echo "Dataset manifest changed during sweep; refusing summary success" >&2
  exit 22
}

RESULTS_DIR="$SWEEP_DIR/results"
mkdir -p "$RESULTS_DIR"
cp "$SUMMARY" "$RESULTS_DIR/summary.tsv"
for hidden_size in "${HIDDEN_SIZES[@]}"; do
  REPORT_DIR="$(awk -F '\\t' -v width="$hidden_size" 'NR > 1 && $1 == width { print $10 }' "$SUMMARY")"
  CURVE="$REPORT_DIR/zero-command-v1.zmodel.learning-curve.tsv"
  [[ -s "$CURVE" ]] || {
    echo "Missing learning curve for hidden size $hidden_size" >&2
    exit 23
  }
  cp "$CURVE" "$RESULTS_DIR/hidden-size-$hidden_size.learning-curve.tsv"
done
RESULTS_ARCHIVE="$SWEEP_DIR/capacity-results.tar.gz"
tar -czf "$RESULTS_ARCHIVE" -C "$RESULTS_DIR" .

echo "MANIFEST_SHA256=$MANIFEST_SHA256_AFTER"
echo "TEST_EVALUATION=SKIPPED"
echo "NPU_INFERENCE=NOT_RUN"
echo "MODEL_EXPORT=SKIPPED"
echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
echo "SUMMARY_FILE=$SUMMARY"
echo "RESULTS_ARCHIVE=$RESULTS_ARCHIVE"
echo "SWEEP_DIR=$SWEEP_DIR"
echo "ZERO_MODEL_CAPACITY_SWEEP=PASS"
