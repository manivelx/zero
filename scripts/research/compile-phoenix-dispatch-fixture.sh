#!/usr/bin/env bash
# Compile the deterministic Phoenix dispatch fixture. This script is compile-only:
# it never opens /dev/accel, invokes IREE runtime APIs, or submits NPU work.
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -ne 3 ]]; then
  echo "Usage: $0 <pinned-iree-amd-aie-source> <iree-install> <peano-install>" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
FIXTURE="$ROOT/models/fixtures/phoenix-dispatch-smoke.mlir"
SRC="$(realpath "$1")"
IREE_INSTALL="$(realpath "$2")"
PEANO="$(realpath "$3")"
IREE_COMPILE="$IREE_INSTALL/bin/iree-compile"
readonly IREE_AIE_SHA=fddfec1be6ceefbdb890079d957947dfa1fe0848
readonly IREE_SHA=26083307b8753a11870b8caf590afea15c9429fa
readonly PEANO_VERSION='19.0.0.2025052701+31d2aa6e'

[[ -f "$FIXTURE" ]] || { echo "Missing fixture: $FIXTURE" >&2; exit 2; }
[[ -x "$IREE_COMPILE" ]] || { echo "Missing compiler: $IREE_COMPILE" >&2; exit 2; }
[[ -d "$SRC/.git" || -f "$SRC/.git" ]] || { echo "Not a Git checkout: $SRC" >&2; exit 2; }
[[ -d "$SRC/third_party/iree" ]] || { echo "Missing IREE submodule: $SRC/third_party/iree" >&2; exit 2; }
[[ -x "$PEANO/bin/clang" && -x "$PEANO/bin/opt" && -x "$PEANO/bin/llc" && -x "$PEANO/bin/llvm-readelf" ]] || {
  echo "Peano toolchain is incomplete: $PEANO" >&2; exit 2;
}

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
  iree-amdaie-packet-flow-strategy
  iree-amdaie-enable-control-packet
  iree-scheduling-optimize-bindings
  iree-amd-aie-peano-install-dir
  iree-amd-aie-install-dir
  iree-amdaie-device-hal
  iree-amdaie-enable-ukernels
  iree-amd-aie-enable-chess
  iree-amd-aie-enable-chess-for-ukernel
  iree-hal-dump-executable-files-to
  iree-hal-memoization
  iree-hal-indirect-command-buffers
  mlir-elide-resource-strings-if-larger
  iree-amd-aie-show-invoked-commands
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
grep -q 'amd-aie' "$BACKENDS" || {
  echo "Installed compiler does not list the amd-aie backend" >&2
  exit 12
}

OUT="$HOME/Downloads/zero-phoenix-dispatch-fixture-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$OUT/dumped-executables"
LOG="$OUT/compile.log"
VMFB="$OUT/phoenix-dispatch-smoke.vmfb"
echo "REPORT_DIR=$OUT" | tee "$LOG"
{
  echo "ZERO_PHOENIX_DISPATCH_FIXTURE_COMPILE=START"
  echo "IREE_AMD_AIE_SHA=$actual_aie"
  echo "IREE_SHA=$actual_iree"
  echo "PEANO_VERSION=$peano_found"
  echo "TARGET=npu1_4col"
  echo "BACKEND=amdxdna"
  echo "FIXTURE=$FIXTURE"
} | tee -a "$LOG"

COMPILE=(
  "$IREE_COMPILE" "$FIXTURE"
  --iree-hal-target-backends=amd-aie
  --iree-amdaie-target-device=npu1_4col
  --iree-amdaie-lower-to-aie-pipeline=objectFifo
  --iree-amdaie-tile-pipeline=general-copy
  --iree-amdaie-enable-control-packet=true
  --iree-amdaie-packet-flow-strategy=auto
  "--iree-amd-aie-peano-install-dir=$PEANO"
  "--iree-amd-aie-install-dir=$IREE_INSTALL"
  --iree-amdaie-device-hal=amdxdna
  --iree-amdaie-enable-ukernels=none
  --iree-amd-aie-enable-chess=false
  --iree-amd-aie-enable-chess-for-ukernel=false
  "--iree-hal-dump-executable-files-to=$OUT/dumped-executables"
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
  echo "ZERO_PHOENIX_DISPATCH_FIXTURE_COMPILE=FAIL exit=$rc" | tee -a "$LOG"
  exit "$rc"
fi

[[ -s "$VMFB" ]] || { echo "Compiler returned success without a VMFB" | tee -a "$LOG"; exit 20; }
for _ in {1..16}; do printf '\x00\x00\x40\x3f'; done > "$OUT/input-high.f32le"
for _ in {1..16}; do printf '\x00\x00\x80\x3e'; done > "$OUT/input-low.f32le"
{
  echo "FIXTURE_VMFB=$VMFB"
  echo "INPUT_HIGH=0.75"
  echo "EXPECTED_HIGH_CLASS_ID=2"
  echo "INPUT_LOW=0.25"
  echo "EXPECTED_LOW_CLASS_ID=8"
  echo "NPU_DEVICE_OPENED=NO"
  echo "NPU_INFERENCE=NOT_RUN"
} | tee -a "$LOG"
(
  cd "$OUT"
  find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
)
echo "ZERO_PHOENIX_DISPATCH_FIXTURE_COMPILE=PASS" | tee -a "$LOG"
echo "REPORT_DIR=$OUT"
