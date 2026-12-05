#!/usr/bin/env bash
# Open the explicitly selected Phoenix amdxdna device through ZERO's Rust/IREE
# adapter, then drop it cleanly. No VMFB is loaded and no inference is run.
set -Eeuo pipefail

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || die "run inside the ZERO repository"
LAB_ROOT="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
SOURCE_ROOT="${IREE_AMD_AIE_ROOT:-$LAB_ROOT/source}"
IREE_SOURCE="$SOURCE_ROOT/third_party/iree"
IREE_BUILD="${IREE_BUILD_ROOT:-$SOURCE_ROOT/iree-build}"
IREE_LIB_DIR="${ZERO_IREE_LIB_DIR:-$LAB_ROOT/iree-install/lib}"
[[ -f "$IREE_LIB_DIR/libiree_runtime_unified.so" ]] || die "installed IREE runtime missing"

command -v cargo >/dev/null 2>&1 || die "cargo is required"
command -v bindgen >/dev/null 2>&1 || die "bindgen is required"
[[ -f "$IREE_SOURCE/runtime/src/iree/runtime/api.h" ]] || die "pinned IREE headers missing"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_PHOENIX_DEVICE_REPORT_DIR:-$HOME/Downloads/zero-phoenix-device-$STAMP}"
mkdir -p "$OUT_DIR"
REPORT="$OUT_DIR/device-init.log"
exec > >(tee "$REPORT") 2>&1

INCLUDE_DIRS=("$IREE_SOURCE/runtime/src")
while IFS= read -r header; do
  [[ -n "$header" ]] || continue
  INCLUDE_DIRS+=("$(dirname "$(dirname "$(dirname "$header")")")")
done < <(find "$IREE_SOURCE" "$IREE_BUILD" -type f -path '*/iree/base/config.h' -print 2>/dev/null)

UNIQUE_DIRS=()
for directory in "${INCLUDE_DIRS[@]}"; do
  [[ -d "$directory" ]] || continue
  duplicate=0
  for existing in "${UNIQUE_DIRS[@]}"; do
    [[ "$existing" == "$directory" ]] && duplicate=1
  done
  (( duplicate == 0 )) && UNIQUE_DIRS+=("$directory")
done
(("${#UNIQUE_DIRS[@]}" > 0)) || die "no IREE include directories found"
printf -v INCLUDE_PATH '%s:' "${UNIQUE_DIRS[@]}"
export ZERO_IREE_INCLUDE_DIRS="${INCLUDE_PATH%:}"
export ZERO_IREE_LIB_DIR="$IREE_LIB_DIR"

echo "ZERO Phoenix device initialization smoke test"
echo "REPO_ROOT=$REPO_ROOT"
echo "IREE_LIB_DIR=$IREE_LIB_DIR"
echo "IREE_INCLUDE_DIRS=$ZERO_IREE_INCLUDE_DIRS"
echo "DEVICE_NODE=/dev/accel/accel0"
echo "BACKEND=amdxdna"
echo "INFERENCE=DISABLED"

cd "$REPO_ROOT"
cargo run --package zero-iree-runtime --features native-iree --example phoenix-device-smoke

echo "REPORT=$REPORT"
