#!/usr/bin/env bash
# One-shot local build: train from real data, compile for Phoenix, then evaluate on the NPU.
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -lt 2 || $# -gt 5 ]]; then
  echo "Usage: $0 <dataset-root> <manifest.tsv> [epochs=100] [seed=20261205] [split-mode=session-independent]" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT/scripts/lib/zero-model-integrity.sh"
DATASET_ROOT="$(realpath "$1")"
MANIFEST="$(realpath "$2")"
EPOCHS="${3:-100}"
SEED="${4:-20261205}"
SPLIT_MODE="${5:-session-independent}"
ROWS="${ZERO_PHOENIX_ROWS:-4}"
COLS="${ZERO_PHOENIX_COLS:-4}"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
IREE_SOURCE="$LAB/source"
IREE_INSTALL="$LAB/iree-install"
PEANO_INSTALL="$LAB/peano/llvm-aie"
REPORT="$HOME/Downloads/zero-complete-model-build-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$REPORT"

[[ -d "$DATASET_ROOT" && -s "$MANIFEST" ]] || { echo "Dataset root or manifest is missing" >&2; exit 2; }
[[ -d "$IREE_SOURCE" && -d "$IREE_INSTALL" && -d "$PEANO_INSTALL" ]] || {
  echo "Pinned Phoenix compiler toolchain is incomplete under $LAB" >&2
  exit 2
}
[[ "$SPLIT_MODE" == "speaker-independent" || "$SPLIT_MODE" == "session-independent" ]] || {
  echo "Invalid split mode: $SPLIT_MODE" >&2
  exit 2
}

export CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer"
cd "$ROOT"

echo "ZERO_COMPLETE_MODEL_BUILD=START" | tee "$REPORT/build.log"
echo "DATASET_ROOT=$DATASET_ROOT" | tee -a "$REPORT/build.log"
echo "SPLIT_MODE=$SPLIT_MODE" | tee -a "$REPORT/build.log"
echo "CORE_GEOMETRY=${ROWS}x${COLS}" | tee -a "$REPORT/build.log"

cargo fmt --manifest-path tools/zero-model-trainer/Cargo.toml -- --check \
  2>&1 | tee "$REPORT/format.log"
cargo test --manifest-path tools/zero-model-trainer/Cargo.toml \
  2>&1 | tee "$REPORT/trainer-tests.log"

TRAIN_OUTPUT="$(bash scripts/model/train-command-model.sh \
  "$DATASET_ROOT" "$MANIFEST" "$EPOCHS" "$SEED" "$SPLIT_MODE" 2>&1 | tee "$REPORT/training.log")"
MODEL_FILE="$(awk -F= '/^MODEL_FILE=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
NORMALIZATION="$(awk -F= '/^NORMALIZATION_FILE=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
INTEGRITY_FILE="$(awk -F= '/^INTEGRITY_FILE=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
INTEGRITY_SHA256="$(awk -F= '/^INTEGRITY_SHA256=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
MLIR="$(awk -F= '/^MLIR_FILE=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
METRICS_FILE="$(awk -F= '/^METRICS_FILE=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
TRAIN_DIR="$(awk -F= '/^REPORT_DIR=/{value=$2} END{print value}' <<< "$TRAIN_OUTPUT")"
for artifact in "$MODEL_FILE" "$NORMALIZATION" "$INTEGRITY_FILE" "$MLIR" "$METRICS_FILE" "$TRAIN_DIR"; do
  [[ -n "$artifact" && -e "$artifact" ]] || { echo "Training output is incomplete: $artifact" >&2; exit 20; }
done

zero_verify_integrity_manifest "$INTEGRITY_FILE" "$INTEGRITY_SHA256" || exit 20
zero_verify_training_artifact "$INTEGRITY_FILE" model "$MODEL_FILE" || exit 20
zero_verify_training_artifact "$INTEGRITY_FILE" normalization "$NORMALIZATION" || exit 20
zero_verify_training_artifact "$INTEGRITY_FILE" mlir "$MLIR" || exit 20
zero_verify_training_artifact "$INTEGRITY_FILE" metrics "$METRICS_FILE" || exit 20
zero_verify_training_artifact "$INTEGRITY_FILE" dataset_manifest "$MANIFEST" || exit 20
echo "TRAINING_ARTIFACTS=HASH_VERIFIED" | tee -a "$REPORT/build.log"

COMPILE_OUTPUT="$(bash scripts/research/compile-phoenix-command-model.sh \
  "$MLIR" "$IREE_SOURCE" "$IREE_INSTALL" "$PEANO_INSTALL" "$ROWS" "$COLS" 2>&1 | tee "$REPORT/compile.log")"
VMFB="$(awk -F= '/^VMFB=/{value=$2} END{print value}' <<< "$COMPILE_OUTPUT")"
COMPILE_DIR="$(awk -F= '/^REPORT_DIR=/{value=$2} END{print value}' <<< "$COMPILE_OUTPUT")"
COMPILED_MLIR_SHA256="$(awk -F= '/^MODEL_MLIR_SHA256=/{value=$2} END{print value}' <<< "$COMPILE_OUTPUT")"
EXPECTED_MLIR_SHA256="$(awk -F '\t' '$1 == "mlir" { value=$2 } END { print value }' "$INTEGRITY_FILE")"
[[ -s "$VMFB" ]] || { echo "Phoenix compiler did not produce a VMFB" >&2; exit 21; }
[[ -d "$COMPILE_DIR" && -s "$COMPILE_DIR/SHA256SUMS" ]] || {
  echo "Phoenix compiler report or checksum manifest is missing" >&2
  exit 21
}
zero_verify_checksum_manifest "$COMPILE_DIR" || {
  echo "Phoenix compiler report failed artifact checksum verification" >&2
  exit 21
}
echo "COMPILE_ARTIFACTS=HASH_VERIFIED" | tee -a "$REPORT/build.log"
[[ "$COMPILED_MLIR_SHA256" =~ ^[0-9a-f]{64}$ && "$COMPILED_MLIR_SHA256" == "$EXPECTED_MLIR_SHA256" ]] || {
  echo "Phoenix compiler did not compile the integrity-verified trained MLIR" >&2
  exit 21
}

EVAL_DIR="NOT_RUN"
if [[ "${ZERO_ENABLE_NPU_EVALUATION:-0}" == "1" ]]; then
  echo "NPU_EVALUATION=EXPLICITLY_ENABLED" | tee -a "$REPORT/build.log"
  EVAL_OUTPUT="$(bash scripts/npu/evaluate-phoenix-command-model.sh \
    "$VMFB" "$NORMALIZATION" "$INTEGRITY_FILE" "$INTEGRITY_SHA256" "$DATASET_ROOT" "$MANIFEST" 2>&1 | tee "$REPORT/npu-evaluation.log")"
  EVAL_DIR="$(awk -F= '/^REPORT_DIR=/{value=$2} END{print value}' <<< "$EVAL_OUTPUT")"
else
  echo "NPU_EVALUATION=NOT_RUN (set ZERO_ENABLE_NPU_EVALUATION=1 only when explicitly ready for physical NPU dispatch)" | tee -a "$REPORT/build.log"
fi

{
  echo "TRAINING_ARTIFACTS=HASH_VERIFIED"
  echo "ZERO_MODEL_COMPILE_BUILD=PASS"
  echo "MODEL_FILE=$MODEL_FILE"
  echo "NORMALIZATION_FILE=$NORMALIZATION"
  echo "INTEGRITY_FILE=$INTEGRITY_FILE"
  echo "INTEGRITY_SHA256=$INTEGRITY_SHA256"
  echo "MLIR_FILE=$MLIR"
  echo "COMPILED_MLIR_SHA256=$COMPILED_MLIR_SHA256"
  echo "COMPILE_ARTIFACTS=HASH_VERIFIED"
  echo "TRAINING_REPORT=$TRAIN_DIR"
  echo "VMFB=$VMFB"
  echo "COMPILER_REPORT=$COMPILE_DIR"
  echo "NPU_EVALUATION_REPORT=$EVAL_DIR"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
  if [[ "$EVAL_DIR" == "NOT_RUN" ]]; then
    echo "ZERO_COMPLETE_MODEL_BUILD=NOT_COMPLETE_NPU_PENDING"
    echo "NPU_INFERENCE=NOT_RUN"
    echo "NEXT=Review training metrics, then explicitly opt in to NPU evaluation with ZERO_ENABLE_NPU_EVALUATION=1 when ready"
  else
    echo "ZERO_COMPLETE_MODEL_BUILD=PASS"
    echo "NEXT=Review NPU metrics and establish owner-approved model acceptance; use dry-run for no-side-effect integration testing"
    echo "DRY_RUN_ASSISTANT_COMMAND=bash scripts/model/run-zero-assistant.sh $VMFB $NORMALIZATION $EVAL_DIR/RESULT.txt --dry-run"
    echo "LIVE_ASSISTANT_COMMAND=bash scripts/model/run-zero-assistant.sh $VMFB $NORMALIZATION $EVAL_DIR/RESULT.txt (requires MODEL_ACCEPTANCE=PASS)"
  fi
  echo "REPORT_DIR=$REPORT"
} | tee "$REPORT/RESULT.txt"
