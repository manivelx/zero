#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
DATASET_ROOT="${ZERO_DATASET_ROOT:-$HOME/zero-speech-data}"
MANIFEST="${ZERO_MANIFEST:-$DATASET_ROOT/manifest.tsv}"
VALIDATION_SESSION_ID="${ZERO_VALIDATION_SESSION_ID:-validation-20261206-0739}"

[[ -d "$DATASET_ROOT" ]] || { echo "Dataset root not found: $DATASET_ROOT" >&2; exit 2; }
[[ -f "$MANIFEST" ]] || { echo "Manifest not found: $MANIFEST" >&2; exit 2; }
command -v sha256sum >/dev/null 2>&1 || { echo "sha256sum is required" >&2; exit 2; }

BEFORE="$(sha256sum "$MANIFEST" | awk '{print $1}')"
echo "ZERO_AUGMENTATION_EXPERIMENT=START"
echo "AUGMENTATION_SCOPE=TRAINING_FEATURES_ONLY"
echo "VALIDATION_SESSION_ID=$VALIDATION_SESSION_ID"
echo "HELD_OUT_TEST_AUDIO=NOT_OPENED"
echo "PERSONAL_RECORDING_REQUIRED=NO"

ZERO_VALIDATION_SESSION_ID="$VALIDATION_SESSION_ID" \
ZERO_WEIGHT_DECAY=0.5 \
ZERO_HIDDEN_SIZE=32 \
ZERO_VALIDATION_ONLY=1 \
ZERO_TRAIN_AUGMENTATION=1 \
bash "$ROOT/scripts/model/train-command-model.sh" \
  "$DATASET_ROOT" "$MANIFEST" 100 20261205 session-independent

AFTER="$(sha256sum "$MANIFEST" | awk '{print $1}')"
[[ "$BEFORE" == "$AFTER" ]] || {
  echo "Dataset manifest changed during validation-only experiment" >&2
  exit 20
}
echo "MANIFEST_SHA256=$AFTER"
echo "MANIFEST_UNCHANGED=YES"
echo "TEST_EVALUATION=SKIPPED"
echo "MODEL_EXPORT=SKIPPED"
echo "NPU_INFERENCE=NOT_RUN"
echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
echo "ZERO_AUGMENTATION_EXPERIMENT=PASS"
