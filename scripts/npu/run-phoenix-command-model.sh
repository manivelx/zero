#!/usr/bin/env bash
# End-to-end file-based model inference check on the physical Phoenix NPU.
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -ne 4 ]]; then
  echo "Usage: $0 <model.vmfb> <model.norm.f32le> <consented-input.wav> <expected-class-id>" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
VMFB="$(realpath "$1")"
NORMALIZATION="$(realpath "$2")"
WAV="$(realpath "$3")"
EXPECTED="$4"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
LIB_DIR="$LAB/iree-install/lib"
INCLUDE_DIRS="$LAB/source/third_party/iree/runtime/src:$LAB/source/iree-build/runtime/src"

[[ -s "$VMFB" ]] || { echo "Missing model VMFB: $VMFB" >&2; exit 2; }
[[ -s "$NORMALIZATION" ]] || { echo "Missing normalization artifact: $NORMALIZATION" >&2; exit 2; }
[[ -s "$WAV" ]] || { echo "Missing input WAV: $WAV" >&2; exit 2; }
[[ "$EXPECTED" =~ ^[0-8]$ ]] || { echo "Expected class ID must be in 0..8" >&2; exit 2; }
[[ -d "$LIB_DIR" ]] || { echo "Missing IREE library directory: $LIB_DIR" >&2; exit 2; }
[[ -d "${INCLUDE_DIRS%%:*}" ]] || { echo "Missing IREE headers: ${INCLUDE_DIRS%%:*}" >&2; exit 2; }

export ZERO_IREE_INCLUDE_DIRS="$INCLUDE_DIRS"
export ZERO_IREE_LIB_DIR="$LIB_DIR"
export LD_LIBRARY_PATH="$LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

REPORT="$HOME/Downloads/zero-phoenix-command-model-hardware-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$REPORT"
FEATURES="$REPORT/input.f32le"
cd "$ROOT"

{
  echo "ZERO_PHOENIX_COMMAND_MODEL_HARDWARE=START"
  echo "VMFB=$VMFB"
  echo "NORMALIZATION=$NORMALIZATION"
  echo "INPUT_WAV=$WAV"
  echo "EXPECTED_CLASS_ID=$EXPECTED"
  echo "FEATURE_COUNT=1280"
  echo "CLASS_COUNT=9"
  echo "ENTRY_POINT=module.zero_command_classifier"
} | tee "$REPORT/run.log"

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --bin zero-prepare-audio -- \
  --input-wav "$WAV" --output-f32le "$FEATURES" 2>&1 | tee "$REPORT/preprocess.log"

cargo build -p zero-iree-runtime --example phoenix-infer --features native-iree --locked \
  2>&1 | tee "$REPORT/build.log"
BIN="$ROOT/target/debug/examples/phoenix-infer"
[[ -x "$BIN" ]] || { echo "Missing inference executable: $BIN" >&2; exit 1; }
ldd "$BIN" | tee "$REPORT/ldd.log"
grep -Fq "$LIB_DIR/libiree_runtime_unified.so" "$REPORT/ldd.log" || {
  echo "Inference executable is not resolving the configured IREE runtime" >&2
  exit 1
}

"$BIN" \
  --vmfb "$VMFB" \
  --input-f32le "$FEATURES" \
  --normalization "$NORMALIZATION" \
  --entry-point module.zero_command_classifier \
  --feature-count 1280 \
  --class-count 9 2>&1 | tee "$REPORT/inference.log"

grep -Fq "ZERO_PHOENIX_INFER=PASS" "$REPORT/inference.log"
grep -Fq "NPU_CLASS_ID=$EXPECTED" "$REPORT/inference.log"

{
  echo "ZERO_PHOENIX_COMMAND_MODEL_HARDWARE=PASS"
  echo "NPU_TARGET=npu1_4col"
  echo "BACKEND=amdxdna"
  echo "EXPECTED_CLASS_ID=$EXPECTED"
  echo "MODEL_ACCEPTANCE=HARDWARE_VECTOR_PASS_PENDING_DATASET_METRICS"
  echo "REPORT_DIR=$REPORT"
} | tee "$REPORT/RESULT.txt"
echo "REPORT_DIR=$REPORT"
