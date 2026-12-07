#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -lt 3 || $# -gt 4 ]]; then
  echo "Usage: $0 <compiled-model.vmfb> <model.norm.f32le> <completed-npu-evaluation-RESULT.txt> [--live|--dry-run]" >&2
  exit 2
fi
# Safe by default. Live execution requires an explicit --live opt-in.
EXECUTION_MODE="DRY_RUN"
if [[ $# -eq 4 ]]; then
  case "$4" in
    --live) EXECUTION_MODE="LIVE" ;;
    --dry-run) EXECUTION_MODE="DRY_RUN" ;;
    *) echo "Unknown optional argument: $4" >&2; exit 2 ;;
  esac
fi
unset ZERO_LIVE_GATE_VERIFIED

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT/scripts/lib/zero-model-integrity.sh"
VMFB="$(realpath "$1")"
NORMALIZATION="$(realpath "$2")"
EVAL_RESULT="$(realpath "$3")"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
LIB_DIR="$LAB/iree-install/lib"
INCLUDE_DIRS="$LAB/source/third_party/iree/runtime/src:$LAB/source/iree-build/runtime/src"

[[ -s "$VMFB" ]] || { echo "Missing model VMFB: $VMFB" >&2; exit 2; }
[[ -s "$NORMALIZATION" ]] || { echo "Missing normalization artifact: $NORMALIZATION" >&2; exit 2; }
[[ -s "$EVAL_RESULT" ]] || { echo "Missing NPU evaluation result: $EVAL_RESULT" >&2; exit 2; }
grep -Fq "ZERO_PHOENIX_BATCH_EVAL=COMPLETE" "$EVAL_RESULT" || {
  echo "Held-out Phoenix NPU evaluation has not completed" >&2
  exit 2
}
if [[ "$EXECUTION_MODE" == "LIVE" ]]; then
  grep -Fq "MODEL_ACCEPTANCE=PASS" "$EVAL_RESULT" || {
    echo "Model quality acceptance has not been established; live OS actions remain disabled (use --dry-run for no-side-effect testing)" >&2
    exit 2
  }
fi
EXPECTED_INTEGRITY_SHA256="$(awk -F= '/^INTEGRITY_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
INTEGRITY_FILE="$(awk -F= '/^INTEGRITY_FILE=/{value=$2} END{print value}' "$EVAL_RESULT")"
EXPECTED_VMFB_SHA256="$(awk -F= '/^VMFB_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
EXPECTED_NORMALIZATION_SHA256="$(awk -F= '/^NORMALIZATION_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
EXPECTED_MANIFEST_SHA256="$(awk -F= '/^MANIFEST_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
EXPECTED_PREDICTIONS_SHA256="$(awk -F= '/^PREDICTIONS_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
EXPECTED_EVALUATION_LOG_SHA256="$(awk -F= '/^EVALUATION_LOG_SHA256=/{value=$2} END{print value}' "$EVAL_RESULT")"
REPORT_DIR="$(awk -F= '/^REPORT_DIR=/{value=$2} END{print value}' "$EVAL_RESULT")"
for digest in "$EXPECTED_INTEGRITY_SHA256" "$EXPECTED_VMFB_SHA256" "$EXPECTED_NORMALIZATION_SHA256" "$EXPECTED_MANIFEST_SHA256" "$EXPECTED_PREDICTIONS_SHA256" "$EXPECTED_EVALUATION_LOG_SHA256"; do
  [[ "$digest" =~ ^[0-9a-f]{64}$ ]] || { echo "Evaluation result is missing required artifact hashes" >&2; exit 2; }
done
zero_verify_integrity_manifest "$INTEGRITY_FILE" "$EXPECTED_INTEGRITY_SHA256" || {
  echo "Training integrity manifest does not match the evaluated corpus/model" >&2
  exit 2
}
ACTUAL_VMFB_SHA256="$(sha256sum "$VMFB" | awk '{print $1}')"
ACTUAL_NORMALIZATION_SHA256="$(sha256sum "$NORMALIZATION" | awk '{print $1}')"
[[ "$ACTUAL_VMFB_SHA256" == "$EXPECTED_VMFB_SHA256" ]] || {
  echo "Compiled model does not match the evaluated VMFB" >&2
  exit 2
}
[[ "$ACTUAL_NORMALIZATION_SHA256" == "$EXPECTED_NORMALIZATION_SHA256" ]] || {
  echo "Normalization artifact does not match the evaluated artifact" >&2
  exit 2
}
zero_verify_checksum_manifest "$REPORT_DIR" || {
  echo "Evaluation evidence files failed checksum verification" >&2
  exit 2
}
mapfile -t MANIFEST_LINES < <(grep '^MANIFEST=' "$REPORT_DIR/evaluation.log" || true)
[[ "${#MANIFEST_LINES[@]}" -eq 1 ]] || {
  echo "Evaluation log must identify exactly one dataset manifest" >&2
  exit 2
}
DATASET_MANIFEST="${MANIFEST_LINES[0]#MANIFEST=}"
zero_verify_training_artifact "$INTEGRITY_FILE" dataset_manifest "$DATASET_MANIFEST" || {
  echo "Dataset manifest does not match the integrity-verified training corpus" >&2
  exit 2
}
ACTUAL_MANIFEST_SHA256="$(sha256sum "$DATASET_MANIFEST" | awk '{print $1}')"
[[ "$ACTUAL_MANIFEST_SHA256" == "$EXPECTED_MANIFEST_SHA256" ]] || {
  echo "Dataset manifest does not match the evaluated manifest hash" >&2
  exit 2
}
grep -Fxq "INTEGRITY_SHA256=$EXPECTED_INTEGRITY_SHA256" "$REPORT_DIR/evaluation.log" || {
  echo "Evaluation log does not identify the expected training integrity manifest" >&2
  exit 2
}
grep -Fxq "VMFB_SHA256=$EXPECTED_VMFB_SHA256" "$REPORT_DIR/evaluation.log" || {
  echo "Evaluation log does not identify the expected VMFB" >&2
  exit 2
}
grep -Fxq "MANIFEST_SHA256=$EXPECTED_MANIFEST_SHA256" "$REPORT_DIR/evaluation.log" || {
  echo "Evaluation log does not identify the expected dataset manifest" >&2
  exit 2
}
grep -Fxq "NORMALIZATION_SHA256=$EXPECTED_NORMALIZATION_SHA256" "$REPORT_DIR/evaluation.log" || {
  echo "Evaluation log does not identify the expected normalization artifact" >&2
  exit 2
}
grep -Fq "ZERO_PHOENIX_BATCH_EVAL=COMPLETE" "$REPORT_DIR/evaluation.log" || {
  echo "Evaluation log does not contain the completed NPU batch marker" >&2
  exit 2
}
if [[ "$EXECUTION_MODE" == "LIVE" ]]; then
  grep -Fq "MODEL_ACCEPTANCE=PASS" "$REPORT_DIR/evaluation.log" || {
    echo "Evaluation log does not establish model quality acceptance" >&2
    exit 2
  }
fi
[[ "$(sha256sum "$REPORT_DIR/npu-test-predictions.tsv" | awk '{print $1}')" == "$EXPECTED_PREDICTIONS_SHA256" ]] || {
  echo "Evaluation predictions do not match the result record" >&2
  exit 2
}
[[ "$(sha256sum "$REPORT_DIR/evaluation.log" | awk '{print $1}')" == "$EXPECTED_EVALUATION_LOG_SHA256" ]] || {
  echo "Evaluation log does not match the result record" >&2
  exit 2
}
[[ -d "$LIB_DIR" ]] || { echo "Missing IREE library directory: $LIB_DIR" >&2; exit 2; }
[[ -d "${INCLUDE_DIRS%%:*}" ]] || { echo "Missing IREE headers: ${INCLUDE_DIRS%%:*}" >&2; exit 2; }

export ZERO_IREE_INCLUDE_DIRS="$INCLUDE_DIRS"
export ZERO_IREE_LIB_DIR="$LIB_DIR"
export LD_LIBRARY_PATH="$LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target/zero-model-trainer}"

cd "$ROOT"
echo "ZERO_ASSISTANT_BUILD=START"
echo "MODEL_VMFB=$VMFB"
echo "MODEL_NORMALIZATION=$NORMALIZATION"
echo "NPU_EVALUATION_RESULT=$EVAL_RESULT"
echo "NPU_TARGET=Phoenix_XDNA1"
echo "EXECUTION_MODE=$EXECUTION_MODE"
echo "MODEL_ACCEPTANCE=REQUIRES_REAL_TRAINED_MODEL_AND_HARDWARE_TEST"
if [[ "$EXECUTION_MODE" == "LIVE" ]]; then
  export ZERO_LIVE_GATE_VERIFIED=1
fi
ASSISTANT_MODE_ARGS=(--dry-run)
if [[ "$EXECUTION_MODE" == "LIVE" ]]; then
  ASSISTANT_MODE_ARGS=(--live)
fi

cargo build --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --features native-iree --bin zero-assistant --bin zero-npu-worker
ASSISTANT_BIN="$CARGO_TARGET_DIR/release/zero-assistant"
WORKER_BIN="$CARGO_TARGET_DIR/release/zero-npu-worker"
[[ -x "$ASSISTANT_BIN" && -x "$WORKER_BIN" ]] || {
  echo "ZERO assistant or isolated NPU worker binary was not built" >&2
  exit 2
}
"$ASSISTANT_BIN" \
  --vmfb "$VMFB" \
  --normalization "$NORMALIZATION" \
  "${ASSISTANT_MODE_ARGS[@]}"
