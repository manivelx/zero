#!/usr/bin/env bash
# Runs the test-only dispatch fixture on the real Phoenix NPU.
# It does not claim learned-model inference or ZERO model acceptance.
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -ne 1 ]]; then
  echo "Usage: $0 <fixture-output-directory>" >&2
  exit 2
fi
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT="$(realpath "$1")"
VMFB="$OUT/phoenix-dispatch-smoke.vmfb"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
LIB_DIR="$LAB/iree-install/lib"
INCLUDE_DIRS="$LAB/source/third_party/iree/runtime/src:$LAB/source/iree-build/runtime/src"

[[ -s "$VMFB" ]] || { echo "Missing fixture VMFB: $VMFB" >&2; exit 2; }
[[ -s "$OUT/input-high.f32le" && -s "$OUT/input-low.f32le" ]] || {
  echo "Missing golden input files in $OUT" >&2; exit 2;
}
[[ -d "$LIB_DIR" ]] || { echo "Missing IREE library directory: $LIB_DIR" >&2; exit 2; }
[[ -d "${INCLUDE_DIRS%%:*}" ]] || { echo "Missing IREE headers: ${INCLUDE_DIRS%%:*}" >&2; exit 2; }

export ZERO_IREE_INCLUDE_DIRS="$INCLUDE_DIRS"
export ZERO_IREE_LIB_DIR="$LIB_DIR"
export LD_LIBRARY_PATH="$LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

REPORT="$OUT/hardware-run-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$REPORT"
echo "REPORT_DIR=$REPORT"
cd "$ROOT"

cargo build -p zero-iree-runtime --example phoenix-dispatch-smoke --features dispatch-smoke,native-iree --locked 2>&1 | tee "$REPORT/build.log"
BIN="$ROOT/target/debug/examples/phoenix-dispatch-smoke"
[[ -x "$BIN" ]] || { echo "Missing built smoke executable: $BIN" >&2; exit 1; }
ldd "$BIN" | tee "$REPORT/ldd.log"
grep -Fq "$LIB_DIR/libiree_runtime_unified.so" "$REPORT/ldd.log" || {
  echo "Rust smoke executable is not resolving the configured IREE runtime" >&2
  exit 1
}

run_case() {
  local label="$1" input="$2" expected="$3"
  local log="$REPORT/$label.log"
  echo "===== $label expected=$expected =====" | tee "$log"
  "$BIN" --vmfb "$VMFB" --input-f32le "$input" --expected-class-id "$expected" 2>&1 | tee -a "$log"
  grep -Fq "ZERO_PHOENIX_DISPATCH_SMOKE=PASS" "$log"
  grep -Fq "GOLDEN_OUTPUT_MATCH=PASS" "$log"
}
run_case input-high "$OUT/input-high.f32le" 2
run_case input-low "$OUT/input-low.f32le" 8

{
  echo "ZERO_PHOENIX_DISPATCH_HARDWARE=PASS"
  echo "FIXTURE_VMFB=$VMFB"
  echo "TARGET=npu1_4col"
  echo "BACKEND=amdxdna"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
} | tee "$REPORT/RESULT.txt"
echo "REPORT_DIR=$REPORT"
