#!/usr/bin/env bash
# Build and verify ZERO's Rust Phoenix adapter against the installed native IREE runtime.
# This performs a host build/link check only; it does not open the NPU or run inference.
set -Eeuo pipefail

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || die "run this script from inside the ZERO git repository"
LAB_ROOT="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
IREE_SOURCE="${IREE_AMD_AIE_ROOT:-$LAB_ROOT/source}/third_party/iree"
IREE_BUILD="${IREE_BUILD_ROOT:-$LAB_ROOT/source/iree-build}"
IREE_LIB_DIR="${ZERO_IREE_LIB_DIR:-$LAB_ROOT/iree-install/lib}"
IREE_LIBRARY="$IREE_LIB_DIR/libiree_runtime_unified.so"

for tool in cargo bindgen clang nm ldd; do
  command -v "$tool" >/dev/null 2>&1 || die "required tool not found: $tool"
done
[[ -f "$IREE_LIBRARY" ]] || die "installed shared runtime not found: $IREE_LIBRARY"
[[ -f "$IREE_SOURCE/runtime/src/iree/runtime/api.h" ]] || die "pinned IREE runtime headers not found under $IREE_SOURCE"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_IREE_LINK_REPORT_DIR:-$HOME/Downloads/zero-iree-rust-link-$STAMP}"
mkdir -p "$OUT_DIR"
REPORT="$OUT_DIR/rust-link.log"
exec > >(tee "$REPORT") 2>&1

echo "ZERO Rust native IREE link preflight"
echo "REPO_ROOT=$REPO_ROOT"
echo "IREE_SOURCE=$IREE_SOURCE"
echo "IREE_BUILD=$IREE_BUILD"
echo "IREE_LIBRARY=$IREE_LIBRARY"

# bindgen needs the pinned source headers plus any build-generated IREE headers.
INCLUDE_DIRS=("$IREE_SOURCE/runtime/src")
while IFS= read -r header; do
  [[ -n "$header" ]] || continue
  root="$(dirname "$(dirname "$(dirname "$header")")")"
  INCLUDE_DIRS+=("$root")
done < <(find "$IREE_SOURCE" "$IREE_BUILD" -type f -path '*/iree/base/config.h' -print 2>/dev/null)

# Preserve order while removing duplicate include roots.
UNIQUE_DIRS=()
for directory in "${INCLUDE_DIRS[@]}"; do
  [[ -d "$directory" ]] || continue
  duplicate=0
  for existing in "${UNIQUE_DIRS[@]}"; do
    [[ "$existing" == "$directory" ]] && duplicate=1
  done
  (( duplicate == 0 )) && UNIQUE_DIRS+=("$directory")
done
(("${#UNIQUE_DIRS[@]}" > 0)) || die "no usable IREE include directories found"
for directory in "${UNIQUE_DIRS[@]}"; do
  echo "IREE_INCLUDE_DIR=$directory"
done

# Confirm the shared object still exposes the native C API expected by ZERO.
DYNAMIC_SYMBOLS="$(nm -D --defined-only "$IREE_LIBRARY")"
DYNAMIC_SYMBOL_NAMES="$(awk '{print $NF}' <<< "$DYNAMIC_SYMBOLS")"
for symbol in iree_allocator_libc_ctl iree_runtime_instance_create iree_runtime_call_invoke iree_hal_driver_registry_allocate iree_hal_driver_registry_free iree_hal_driver_registry_try_create iree_hal_amdxdna_driver_module_register iree_async_proactor_pool_options_default iree_async_proactor_pool_create iree_async_proactor_pool_retain iree_async_proactor_pool_release iree_hal_driver_create_device_by_path iree_hal_amdxdna_driver_create; do
  grep -Fqx "$symbol" <<< "$DYNAMIC_SYMBOL_NAMES" || die "installed runtime is missing exported symbol: $symbol"
  echo "INSTALLED_RUNTIME_SYMBOL=PASS $symbol"
done

printf -v INCLUDE_PATH '%s:' "${UNIQUE_DIRS[@]}"
export ZERO_IREE_INCLUDE_DIRS="${INCLUDE_PATH%:}"
export ZERO_IREE_LIB_DIR="$IREE_LIB_DIR"

echo "===== Build and link the Rust Phoenix inference example ====="
cd "$REPO_ROOT"
cargo build --package zero-iree-runtime --features native-iree --example phoenix-infer

BINARY="$REPO_ROOT/target/debug/examples/phoenix-infer"
[[ -x "$BINARY" ]] || die "Cargo did not produce the expected example binary: $BINARY"

echo "===== Verify executable runtime resolution ====="
LDD_OUTPUT="$(ldd "$BINARY")"
printf '%s\n' "$LDD_OUTPUT"
if grep -Fq 'not found' <<< "$LDD_OUTPUT"; then
  die "Rust executable has unresolved dynamic dependencies"
fi
if ! grep -Fq 'libiree_runtime_unified.so' <<< "$LDD_OUTPUT"; then
  die "Rust executable is not dynamically linked to libiree_runtime_unified.so"
fi

echo "ZERO_RUST_NATIVE_IREE_BUILD=PASS"
echo "ZERO_RUST_NATIVE_IREE_LINK=PASS"
echo "ZERO_RUST_NATIVE_IREE_RUNTIME_RESOLUTION=PASS"
echo "NPU_DEVICE_OPENED=NO"
echo "NPU_INFERENCE=NOT_RUN"
echo "REPORT=$REPORT"
