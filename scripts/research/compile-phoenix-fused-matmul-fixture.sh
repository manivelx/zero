#!/usr/bin/env bash
# Compile-only fused matmul + elementwise fixture for Phoenix XDNA1.
# Never opens /dev/accel and never submits work to the NPU.
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -lt 3 || $# -gt 6 ]]; then
  echo "Usage: $0 <pinned-iree-amd-aie-source> <iree-install> <peano-install> [rows=2] [cols=2] [packet-flow=none|auto|inputs|outputs|all]" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
FIXTURE="$ROOT/models/fixtures/phoenix-fused-matmul-bias-smoke.mlir"
SRC="$(realpath "$1")"
IREE_INSTALL="$(realpath "$2")"
PEANO="$(realpath "$3")"
ROWS="${4:-2}"
COLS="${5:-2}"
PACKET_FLOW="${6:-none}"
[[ "$ROWS" =~ ^[1-4]$ ]] || { echo "Invalid row count: $ROWS" >&2; exit 2; }
[[ "$COLS" =~ ^[1-4]$ ]] || { echo "Invalid column count: $COLS" >&2; exit 2; }
case "$PACKET_FLOW" in none|auto|inputs|outputs|all) ;; *) echo "Invalid packet-flow strategy: $PACKET_FLOW" >&2; exit 2 ;; esac
IREE_COMPILE="$IREE_INSTALL/bin/iree-compile"
readonly IREE_AIE_SHA=fddfec1be6ceefbdb890079d957947dfa1fe0848
readonly IREE_SHA=26083307b8753a11870b8caf590afea15c9429fa
readonly PEANO_VERSION='19.0.0.2025052701+31d2aa6e'

[[ -f "$FIXTURE" ]] || { echo "Missing fixture: $FIXTURE" >&2; exit 2; }
[[ -x "$IREE_COMPILE" ]] || { echo "Missing compiler: $IREE_COMPILE" >&2; exit 2; }
[[ -d "$SRC/.git" || -f "$SRC/.git" ]] || { echo "Not a Git checkout: $SRC" >&2; exit 2; }
[[ -d "$SRC/third_party/iree" ]] || { echo "Missing IREE submodule: $SRC/third_party/iree" >&2; exit 2; }
for tool in clang opt llc llvm-readelf; do
  [[ -x "$PEANO/bin/$tool" ]] || { echo "Missing Peano tool: $PEANO/bin/$tool" >&2; exit 2; }
done

actual_aie="$(git -C "$SRC" rev-parse HEAD)"
actual_iree="$(git -C "$SRC/third_party/iree" rev-parse HEAD)"
[[ "$actual_aie" == "$IREE_AIE_SHA" ]] || { echo "IREE AMD-AIE pin mismatch: $actual_aie" >&2; exit 10; }
[[ "$actual_iree" == "$IREE_SHA" ]] || { echo "IREE submodule pin mismatch: $actual_iree" >&2; exit 10; }
git -C "$SRC" diff --quiet --ignore-submodules=all || { echo "IREE AMD-AIE source tree has tracked modifications" >&2; exit 10; }
git -C "$SRC/third_party/iree" diff --quiet || { echo "IREE submodule has tracked modifications" >&2; exit 10; }

peano_found=""
for metadata in "$PEANO"/*.dist-info/METADATA "$PEANO"/../llvm_aie-*.dist-info/METADATA "$PEANO"/../llvm-aie-*.dist-info/METADATA; do
  [[ -f "$metadata" ]] || continue
  peano_found="$(sed -n 's/^Version: //p' "$metadata" | head -n1)"
  [[ -n "$peano_found" ]] && break
done
[[ "$peano_found" == "$PEANO_VERSION" ]] || {
  echo "Peano version mismatch/unverified: expected $PEANO_VERSION, found ${peano_found:-unknown}" >&2
  exit 10
}

for tool in git realpath grep sha256sum find; do
  command -v "$tool" >/dev/null 2>&1 || { echo "Missing tool: $tool" >&2; exit 11; }
done

HELP="$(mktemp)"
BACKENDS="$(mktemp)"
trap 'rm -f "$HELP" "$BACKENDS"' EXIT
"$IREE_COMPILE" --help-hidden > "$HELP" 2>&1 || "$IREE_COMPILE" --help > "$HELP" 2>&1 || true
required_flags=(
  iree-hal-target-backends
  iree-amdaie-target-device
  iree-amdaie-lower-to-aie-pipeline
  iree-amdaie-tile-pipeline
  iree-amdaie-matmul-elementwise-fusion
  iree-amdaie-enable-control-packet
  iree-amdaie-packet-flow-strategy
  iree-amdaie-device-hal
  iree-amdaie-enable-ukernels
  iree-amdaie-stack-size
  iree-amdaie-num-rows
  iree-amdaie-num-cols
  iree-amd-aie-peano-install-dir
  iree-amd-aie-install-dir
  iree-amd-aie-enable-chess
  iree-amd-aie-enable-chess-for-ukernel
  iree-hal-dump-executable-files-to
  iree-scheduling-optimize-bindings
  iree-hal-memoization
  iree-hal-indirect-command-buffers
  mlir-print-ir-after-all
  mlir-print-ir-tree-dir
)
for flag in "${required_flags[@]}"; do
  grep -Eq -- "^[[:space:]]+--${flag}([=[:space:]]|$)" "$HELP" || {
    echo "Installed compiler does not advertise --$flag" >&2
    exit 12
  }
done
"$IREE_COMPILE" --iree-hal-list-target-backends > "$BACKENDS" 2>&1 || {
  echo "Unable to query compiler target backends" >&2
  exit 12
}
grep -q 'amd-aie' "$BACKENDS" || { echo "amd-aie backend is unavailable" >&2; exit 12; }

OUT="$HOME/Downloads/zero-phoenix-fused-matmul-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$OUT/dumped-executables" "$OUT/mlir-ir"
LOG="$OUT/compile.log"
VMFB="$OUT/phoenix-fused-matmul-bias-smoke.vmfb"
{
  echo "REPORT_DIR=$OUT"
  echo "ZERO_PHOENIX_FUSED_MATMUL_COMPILE=START"
  echo "IREE_AMD_AIE_SHA=$actual_aie"
  echo "IREE_SHA=$actual_iree"
  echo "PEANO_VERSION=$peano_found"
  echo "TARGET=npu1_4col"
  echo "CORE_GEOMETRY=${ROWS}x${COLS}"
  echo "BACKEND=amdxdna"
  echo "TILE_PIPELINE=pack-peel"
  echo "MATMUL_ELEMENTWISE_FUSION=true"
  echo "PACKET_FLOW_STRATEGY=$PACKET_FLOW"
  echo "CONTROL_PACKETS=false"
  echo "FIXTURE=$FIXTURE"
  echo "MLIR_IR_DUMP=$OUT/mlir-ir"
  echo "MLIR_IR_PRINTING=after-every-pass"
} | tee "$LOG"

COMPILE=(
  "$IREE_COMPILE" "$FIXTURE"
  --iree-hal-target-backends=amd-aie
  --iree-amdaie-target-device=npu1_4col
  --iree-amdaie-lower-to-aie-pipeline=objectFifo
  --iree-amdaie-tile-pipeline=pack-peel
  --iree-amdaie-matmul-elementwise-fusion
  --iree-amdaie-enable-control-packet=false
  --iree-amdaie-packet-flow-strategy=$PACKET_FLOW
  "--iree-amd-aie-peano-install-dir=$PEANO"
  "--iree-amd-aie-install-dir=$IREE_INSTALL"
  --iree-amdaie-device-hal=amdxdna
  --iree-amdaie-enable-ukernels=none
  --iree-amdaie-stack-size=1024
  --iree-amdaie-num-rows=$ROWS
  --iree-amdaie-num-cols=$COLS
  --iree-amd-aie-enable-chess=false
  --iree-amd-aie-enable-chess-for-ukernel=false
  "--iree-hal-dump-executable-files-to=$OUT/dumped-executables"
  --mlir-print-ir-after-all
  "--mlir-print-ir-tree-dir=$OUT/mlir-ir"
  --iree-scheduling-optimize-bindings=false
  --iree-hal-memoization=false
  --iree-hal-indirect-command-buffers=false
  --mlir-elide-resource-strings-if-larger=10
  --iree-amd-aie-show-invoked-commands
  -o "$VMFB"
)
if "${COMPILE[@]}" 2>&1 | tee -a "$LOG"; then
  :
else
  rc=${PIPESTATUS[0]}
  echo "ZERO_PHOENIX_FUSED_MATMUL_COMPILE=FAIL exit=$rc" | tee -a "$LOG"
  exit "$rc"
fi

[[ -s "$VMFB" ]] || { echo "Compiler returned success without a VMFB" | tee -a "$LOG"; exit 20; }
(
  cd "$OUT"
  find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
)
{
  echo "VMFB=$VMFB"
  echo "NPU_DEVICE_OPENED=NO"
  echo "NPU_INFERENCE=NOT_RUN"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
  echo "ZERO_PHOENIX_FUSED_MATMUL_COMPILE=PASS"
  echo "REPORT_DIR=$OUT"
} | tee -a "$LOG"
