#!/usr/bin/env bash
# Compile and run one deterministic IREE AMD-AIE matmul correctness test on Phoenix.
# This performs real NPU work. It never selects a CPU backend and never resets/reloads the driver.
set -Eeuo pipefail

die() { echo "ERROR: $*" >&2; exit 1; }
require_dir() { [[ -d "$2" ]] || die "$1 directory not found: $2"; }
require_file() { [[ -f "$2" ]] || die "$1 file not found: $2"; }

ZERO_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
IREE_AMD_AIE_ROOT="${IREE_AMD_AIE_ROOT:-}"
IREE_INSTALL_DIR="${IREE_INSTALL_DIR:-}"
PEANO_INSTALL_DIR="${PEANO_INSTALL_DIR:-}"
EXPECTED_COMMIT="${IREE_AMD_AIE_EXPECTED_COMMIT:-fddfec1be6ceefbdb890079d957947dfa1fe0848}"
PYTHON="${IREE_PYTHON3_EXECUTABLE:-python3}"

[[ -n "$IREE_AMD_AIE_ROOT" ]] || die "Set IREE_AMD_AIE_ROOT to the existing iree-amd-aie source checkout."
[[ -n "$IREE_INSTALL_DIR" ]] || die "Set IREE_INSTALL_DIR to the matching IREE install prefix."
[[ -n "$PEANO_INSTALL_DIR" ]] || die "Set PEANO_INSTALL_DIR to the matching Peano/LLVM-AIE install prefix."
require_dir "IREE AMD-AIE source" "$IREE_AMD_AIE_ROOT"
require_dir "IREE install" "$IREE_INSTALL_DIR"
require_dir "Peano install" "$PEANO_INSTALL_DIR"

GENERATOR="$IREE_AMD_AIE_ROOT/build_tools/ci/generate_e2e_matmul_tests.py"
require_file "IREE matmul generator" "$GENERATOR"
IREE_COMPILE="$IREE_INSTALL_DIR/bin/iree-compile"
TEST_RUNNER="$IREE_INSTALL_DIR/bin/iree-e2e-matmul-test"
[[ -x "$IREE_COMPILE" ]] || IREE_COMPILE="$(command -v iree-compile || true)"
if [[ ! -x "$TEST_RUNNER" ]]; then
  for candidate in "$IREE_INSTALL_DIR/iree-e2e-matmul-test" "$IREE_INSTALL_DIR/tools/iree-e2e-matmul-test" "$IREE_INSTALL_DIR/tools/testing/e2e/iree-e2e-matmul-test"; do
    if [[ -x "$candidate" ]]; then TEST_RUNNER="$candidate"; break; fi
  done
fi
[[ -x "$IREE_COMPILE" ]] || die "iree-compile not found in IREE_INSTALL_DIR/bin or PATH."
[[ -x "$TEST_RUNNER" ]] || die "iree-e2e-matmul-test not found in IREE install. The IREE build must include the AMD-AIE runtime e2e test runner."
command -v "$PYTHON" >/dev/null 2>&1 || die "Python executable not found: $PYTHON"
command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required."

ACTUAL_COMMIT="$(git -C "$IREE_AMD_AIE_ROOT" rev-parse HEAD)"
[[ "$ACTUAL_COMMIT" == "$EXPECTED_COMMIT" ]] || die "IREE AMD-AIE source commit mismatch: expected $EXPECTED_COMMIT, found $ACTUAL_COMMIT. Set IREE_AMD_AIE_EXPECTED_COMMIT only after reviewing the new pin."
[[ -z "$(git -C "$IREE_AMD_AIE_ROOT" status --porcelain)" ]] || die "IREE AMD-AIE source checkout is dirty. Preserve it and resolve provenance before hardware execution."

# Require the matching Phoenix target and AMD XDNA HAL in this compiler.
echo "IREE compiler version:"
"$IREE_COMPILE" --version 2>&1 || true
echo "IREE test runner version:"
"$TEST_RUNNER" --version 2>&1 || true

"$PYTHON" - <<'PY'
import sys
try:
    import yaml  # noqa: F401
except Exception as exc:
    print(f"PyYAML unavailable in {sys.executable}: {exc}", file=sys.stderr)
    raise SystemExit(1)
PY

# Read-only identity guard. Do not open the accelerator here.
SYSFS_DEVICE=/sys/class/accel/accel0/device
[[ -e "$SYSFS_DEVICE" ]] || die "$SYSFS_DEVICE is missing."
PCI_PATH="$(readlink -f "$SYSFS_DEVICE")"
BDF="${PCI_PATH##*/}"
VENDOR="$(cat "$PCI_PATH/vendor")"
DEVICE="$(cat "$PCI_PATH/device")"
DRIVER="$(basename "$(readlink -f "$PCI_PATH/driver")")"
[[ "$BDF" == "0000:14:00.1" && "$VENDOR" == "0x1022" && "$DEVICE" == "0x1502" && "$DRIVER" == "amdxdna" ]] || die "Unexpected NPU identity: $BDF $VENDOR:$DEVICE driver=$DRIVER."

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_NPU_OUTPUT_DIR:-$HOME/Downloads/zero-npu-lab/iree-npu1-smoke-$STAMP}"
[[ ! -e "$OUT_DIR" ]] || die "Refusing to overwrite existing output directory: $OUT_DIR"
mkdir -p "$OUT_DIR"
LOG="$OUT_DIR/phoenix-iree-npu1-smoke.log"
exec > >(tee "$LOG") 2>&1
trap 'rc=$?; printf "\nSMOKE_EXIT=%s\n" "$rc"; printf "SMOKE_LOG=%s\n" "$LOG"; exit "$rc"' EXIT

echo "ZERO Phoenix IREE AMD-AIE NPU1 smoke"
echo "IREE_AMD_AIE_ROOT=$IREE_AMD_AIE_ROOT"
echo "IREE_AMD_AIE_COMMIT=$ACTUAL_COMMIT"
echo "IREE_INSTALL_DIR=$IREE_INSTALL_DIR"
echo "PEANO_INSTALL_DIR=$PEANO_INSTALL_DIR"
echo "IREE_COMPILE=$IREE_COMPILE"
echo "TEST_RUNNER=$TEST_RUNNER"
echo "PYTHON=$PYTHON"
echo "NPU_BDF=$BDF"
echo "NPU_PCI=$VENDOR:$DEVICE"
echo "NPU_DRIVER=$DRIVER"
echo "TARGET_DEVICE=npu1_4col"
echo "DEVICE_HAL=amdxdna"
echo "CORE_GRID=4x4"
echo "OUTPUT_DIR=$OUT_DIR"

export DEVICE_HAL=amdxdna
export AMDXDNA_N_CORE_ROWS=4
export AMDXDNA_N_CORE_COLS=4

MATMUL_MLIR="$OUT_DIR/phoenix-smoke-matmul.mlir"
CALLS_MLIR="$OUT_DIR/phoenix-smoke-calls.mlir"
MATMUL_VMFB="$OUT_DIR/phoenix-smoke-matmul.vmfb"
CALLS_VMFB="$OUT_DIR/phoenix-smoke-calls.vmfb"

echo
echo "===== Generate deterministic BF16 matmul and reference calls ====="
"$PYTHON" "$GENERATOR" \
  --lhs_rhs_type=bf16 --acc_type=f32 \
  --m=256 --n=256 --k=256 \
  --dynamicity=static --accumulate=false \
  --output_matmuls_mlir="$MATMUL_MLIR" \
  --output_calls_mlir="$CALLS_MLIR"

COMMON_FLAGS=(
  --iree-hal-target-backends=amd-aie
  --iree-amdaie-target-device=npu1_4col
  --iree-amdaie-lower-to-aie-pipeline=air
  --iree-amdaie-tile-pipeline=pack-peel
  --iree-amd-aie-peano-install-dir="$PEANO_INSTALL_DIR"
  --iree-amd-aie-install-dir="$IREE_INSTALL_DIR"
  --iree-amdaie-device-hal=amdxdna
  --iree-hal-memoization=false
  --iree-hal-indirect-command-buffers=false
  --iree-hal-dump-executable-files-to="$OUT_DIR"
  --iree-amd-aie-show-invoked-commands
)

echo
echo "===== Compile NPU workload ====="
START_MS="$(date +%s%3N)"
"$IREE_COMPILE" "$MATMUL_MLIR" "${COMMON_FLAGS[@]}" -o "$MATMUL_VMFB"
COMPILE_MS=$(( $(date +%s%3N) - START_MS ))

echo
echo "===== Compile host-side reference/test calls ====="
"$IREE_COMPILE" "$CALLS_MLIR" -o "$CALLS_VMFB"

echo
echo "===== Execute only through explicit amdxdna HAL ====="
echo "No local-task/local-sync/CPU device is permitted for this test."
RUN_START_MS="$(date +%s%3N)"
"$TEST_RUNNER" \
  --module="$MATMUL_VMFB" \
  --module="$CALLS_VMFB" \
  --device=amdxdna \
  --max_elements_to_check=0 \
  --amdxdna_n_core_rows=4 \
  --amdxdna_n_core_cols=4
RUN_MS=$(( $(date +%s%3N) - RUN_START_MS ))

echo
echo "===== Artifact hashes ====="
find "$OUT_DIR" -maxdepth 1 -type f -print0 | sort -z | xargs -0 -r sha256sum
echo
echo "COMPILE_MS=$COMPILE_MS"
echo "EXECUTION_AND_REFERENCE_MS=$RUN_MS"
echo "NPU_TARGET=npu1_4col"
echo "NPU_HAL=amdxdna"
echo "RESULT=PASS"
echo "A PASS means the IREE e2e runner returned success using the explicitly selected amdxdna HAL. Preserve the full log and artifact directory."
