#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -ne 3 ]]; then
  echo "Usage: $0 <compiled-model.vmfb> <model.norm.f32le> <successful-npu-evaluation-RESULT.txt>" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
VMFB="$(realpath "$1")"
NORMALIZATION="$(realpath "$2")"
EVAL_RESULT="$(realpath "$3")"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
LIB_DIR="$LAB/iree-install/lib"
INCLUDE_DIRS="$LAB/source/third_party/iree/runtime/src:$LAB/source/iree-build/runtime/src"

[[ -s "$VMFB" ]] || { echo "Missing model VMFB: $VMFB" >&2; exit 2; }
[[ -s "$NORMALIZATION" ]] || { echo "Missing normalization artifact: $NORMALIZATION" >&2; exit 2; }
[[ -s "$EVAL_RESULT" ]] || { echo "Missing NPU evaluation result: $EVAL_RESULT" >&2; exit 2; }
grep -Fq "ZERO_PHOENIX_BATCH_EVAL=PASS" "$EVAL_RESULT" || {
  echo "Held-out Phoenix NPU evaluation has not passed" >&2
  exit 2
}
[[ -d "$LIB_DIR" ]] || { echo "Missing IREE library directory: $LIB_DIR" >&2; exit 2; }
[[ -d "${INCLUDE_DIRS%%:*}" ]] || { echo "Missing IREE headers: ${INCLUDE_DIRS%%:*}" >&2; exit 2; }

export ZERO_IREE_INCLUDE_DIRS="$INCLUDE_DIRS"
export ZERO_IREE_LIB_DIR="$LIB_DIR"
export LD_LIBRARY_PATH="$LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer"

cd "$ROOT"
echo "ZERO_ASSISTANT_BUILD=START"
echo "MODEL_VMFB=$VMFB"
echo "MODEL_NORMALIZATION=$NORMALIZATION"
echo "NPU_EVALUATION_RESULT=$EVAL_RESULT"
echo "NPU_TARGET=Phoenix_XDNA1"
echo "MODEL_ACCEPTANCE=REQUIRES_REAL_TRAINED_MODEL_AND_HARDWARE_TEST"

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --features native-iree --bin zero-assistant -- \
  --vmfb "$VMFB" \
  --normalization "$NORMALIZATION"
