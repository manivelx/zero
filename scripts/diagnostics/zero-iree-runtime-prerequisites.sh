#!/usr/bin/env bash
# Read-only audit of the exact local IREE C runtime needed by ZERO's native
# Rust adapter. Compiler libraries alone do not satisfy this prerequisite.
set -Eeuo pipefail

LAB_ROOT="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
SOURCE_ROOT="${IREE_AMD_AIE_ROOT:-$LAB_ROOT/source}"
INSTALL_ROOT="${IREE_INSTALL_DIR:-$LAB_ROOT/iree-install}"
BUILD_ROOT="${IREE_BUILD_ROOT:-$SOURCE_ROOT/iree-build}"
PEANO_INSTALL_DIR="${PEANO_INSTALL_DIR:-$HOME/Downloads/zero-npu-lab/phoenix/peano/llvm-aie}"
EXPECTED_AMD_AIE="fddfec1be6ceefbdb890079d957947dfa1fe0848"
EXPECTED_IREE="26083307b8753a11870b8caf590afea15c9429fa"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_IREE_AUDIT_DIR:-$HOME/Downloads/zero-iree-runtime-audit-$STAMP}"
mkdir -p "$OUT_DIR"
REPORT="$OUT_DIR/iree-runtime-prerequisites.log"
exec > >(tee "$REPORT") 2>&1

echo "ZERO IREE native runtime prerequisite audit (read-only)"
echo "SOURCE_ROOT=$SOURCE_ROOT"
echo "INSTALL_ROOT=$INSTALL_ROOT"
echo "BUILD_ROOT=$BUILD_ROOT"
echo "KERNEL=$(uname -r)"

if [[ -d "$SOURCE_ROOT/.git" || -f "$SOURCE_ROOT/.git" ]]; then
  ACTUAL_AMD_AIE="$(git -C "$SOURCE_ROOT" rev-parse HEAD)"
  echo "IREE_AMD_AIE_COMMIT=$ACTUAL_AMD_AIE"
  [[ "$ACTUAL_AMD_AIE" == "$EXPECTED_AMD_AIE" ]] && echo "IREE_AMD_AIE_PIN=PASS" || echo "IREE_AMD_AIE_PIN=FAIL"
else
  echo "IREE_AMD_AIE_SOURCE=NOT_FOUND"
fi

if [[ -d "$SOURCE_ROOT/third_party/iree/.git" || -f "$SOURCE_ROOT/third_party/iree/.git" ]]; then
  ACTUAL_IREE="$(git -C "$SOURCE_ROOT/third_party/iree" rev-parse HEAD)"
  echo "IREE_SUBMODULE_COMMIT=$ACTUAL_IREE"
  [[ "$ACTUAL_IREE" == "$EXPECTED_IREE" ]] && echo "IREE_SUBMODULE_PIN=PASS" || echo "IREE_SUBMODULE_PIN=FAIL"
else
  echo "IREE_SUBMODULE=NOT_INITIALIZED_OR_NOT_GIT_CHECKOUT"
fi

HEADER_FOUND=0
for relative in \
  runtime/src/iree/runtime/api.h \
  runtime/src/iree/runtime/instance.h \
  runtime/src/iree/runtime/session.h \
  runtime/src/iree/runtime/call.h \
  runtime/src/iree/hal/driver_registry.h \
  runtime/src/iree/hal/driver.h \
  runtime/src/iree/hal/buffer_view_util.h \
  runtime/src/iree/hal/buffer_view.h \
  runtime/src/iree/hal/buffer_transfer.h \
  runtime/src/iree/hal/buffer.h; do
  found=0
  for header in \
    "$SOURCE_ROOT/third_party/iree/$relative" \
    "$SOURCE_ROOT/$relative" \
    "$INSTALL_ROOT/include/${relative#runtime/src/}"; do
    if [[ -f "$header" ]]; then
      echo "IREE_HEADER=$header"
      found=1
      [[ "$relative" == "runtime/src/iree/runtime/api.h" ]] && HEADER_FOUND=1
      break
    fi
  done
  [[ "$found" -eq 0 ]] && echo "IREE_HEADER_MISSING=$relative"
done
echo "IREE_RUNTIME_HEADER_FOUND=$HEADER_FOUND"

if command -v bindgen >/dev/null 2>&1 && bindgen --version >/dev/null 2>&1; then
  echo "BINDGEN=$(bindgen --version)"
else
  echo "BINDGEN=NOT_AVAILABLE"
fi
if command -v clang >/dev/null 2>&1; then
  echo "CLANG=$(clang --version | head -n 1)"
else
  echo "CLANG=NOT_FOUND"
fi

if [[ -f "$BUILD_ROOT/CMakeCache.txt" ]]; then
  CMAKE_SOURCE="$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$BUILD_ROOT/CMakeCache.txt" | tail -n 1)"
  echo "CMAKE_SOURCE=$CMAKE_SOURCE"
  echo "===== Relevant IREE CMake configuration ====="
  grep -E '^(CMAKE_INSTALL_PREFIX|IREE_BUILD_COMPILER|IREE_BUILD_PYTHON_BINDINGS|IREE_BUILD_TESTS|IREE_EXTERNAL_HAL_DRIVERS|IREE_ALLOCATOR_SYSTEM|IREE_HAL_DRIVER_[A-Z0-9_]+):' "$BUILD_ROOT/CMakeCache.txt" || true
fi

# These C ABI entry points must be linkable by the Rust process. Merely finding
# libIREECompiler.so or the e2e test executable is not sufficient.
REQUIRED_SYMBOLS=(
  # Runtime, session and reusable-call lifecycle.
  iree_allocator_libc_ctl
  iree_runtime_instance_create
  iree_runtime_instance_driver_registry
  iree_runtime_instance_options_initialize
  iree_runtime_instance_release
  iree_runtime_session_create_with_device
  iree_runtime_session_options_initialize
  iree_runtime_session_append_bytecode_module_from_file
  iree_runtime_session_release
  iree_runtime_call_initialize_by_name
  iree_runtime_call_deinitialize
  iree_runtime_call_reset
  iree_runtime_call_inputs_push_back_buffer_view
  iree_runtime_call_invoke
  iree_runtime_call_outputs_pop_front_buffer_view
  iree_status_free
  # Explicit AMD-XDNA device creation and async proactor lifetime.
  iree_hal_amdxdna_driver_module_register
  iree_hal_driver_registry_allocate
  iree_hal_driver_registry_free
  iree_hal_driver_registry_try_create
  iree_hal_driver_create_device_by_path
  iree_hal_driver_release
  iree_hal_device_allocator
  iree_hal_device_release
  iree_async_proactor_pool_create
  iree_async_proactor_pool_options_default
  iree_async_proactor_pool_release
  # Persistent input allocation, H2D refresh and output readback.
  iree_hal_device_transfer_h2d
  iree_hal_buffer_view_allocate_buffer_copy
  iree_hal_buffer_view_buffer
  iree_hal_buffer_view_byte_length
  iree_hal_buffer_view_element_type
  iree_hal_buffer_view_shape_dim
  iree_hal_buffer_view_shape_rank
  iree_hal_buffer_view_release
  iree_hal_buffer_retain
  iree_hal_buffer_release
  iree_hal_buffer_map_read
)
ALL_SYMBOLS=""
RUNTIME_LIBRARY_COUNT=0
declare -a LIBRARY_ROOTS=()
[[ -d "$INSTALL_ROOT" ]] && LIBRARY_ROOTS+=("$INSTALL_ROOT")
[[ -d "$BUILD_ROOT" ]] && LIBRARY_ROOTS+=("$BUILD_ROOT")
[[ -d "$SOURCE_ROOT/iree-install" ]] && LIBRARY_ROOTS+=("$SOURCE_ROOT/iree-install")

declare -a CANDIDATES=()
if [[ "${#LIBRARY_ROOTS[@]}" -gt 0 ]]; then
  while IFS= read -r -d '' candidate; do
    CANDIDATES+=("$candidate")
  done < <(
    find "${LIBRARY_ROOTS[@]}" -type f \
      \( -iname 'libiree*' -o -iname '*iree*runtime*' \) \
      \( -name '*.so' -o -name '*.so.*' -o -name '*.a' \) -print0 | sort -zu
  )
fi

for library in "${CANDIDATES[@]}"; do
  case "$library" in
    *.a) symbols="$(nm -g --defined-only "$library" 2>/dev/null | awk '{print $NF}' || true)" ;;
    *) symbols="$(nm -D --defined-only "$library" 2>/dev/null | awk '{print $NF}' || true)" ;;
  esac
  if [[ -n "$symbols" ]]; then
    ALL_SYMBOLS+=$'\n'"$symbols"
  fi
  found_runtime_symbol=0
  for required in "${REQUIRED_SYMBOLS[@]}"; do
    if grep -Fxq "$required" <<< "$symbols"; then
      echo "IREE_RUNTIME_SYMBOL=$required LIBRARY=$library"
      found_runtime_symbol=1
    fi
  done
  if [[ "$found_runtime_symbol" -eq 1 ]]; then
    RUNTIME_LIBRARY_COUNT=$((RUNTIME_LIBRARY_COUNT + 1))
    echo "IREE_RUNTIME_LIBRARY_CANDIDATE=$library"
  fi
done

SYMBOL_COUNT=0
for required in "${REQUIRED_SYMBOLS[@]}"; do
  if grep -Fxq "$required" <<< "$ALL_SYMBOLS"; then
    SYMBOL_COUNT=$((SYMBOL_COUNT + 1))
  else
    echo "IREE_RUNTIME_SYMBOL_MISSING=$required"
  fi
done
echo "IREE_RUNTIME_LIBRARY_COUNT=$RUNTIME_LIBRARY_COUNT"
echo "IREE_RUNTIME_C_API_SYMBOLS_FOUND=$SYMBOL_COUNT/${#REQUIRED_SYMBOLS[@]}"

# A driver-name string is useful evidence but not by itself proof of registration.
AMD_XDNA_HAL_STRING_EVIDENCE=0
while IFS= read -r -d '' candidate; do
  if strings "$candidate" 2>/dev/null | grep -qi 'amdxdna'; then
    echo "AMD_XDNA_HAL_STRING_CANDIDATE=$candidate"
    AMD_XDNA_HAL_STRING_EVIDENCE=1
  fi
done < <(
  find "$BUILD_ROOT" "$INSTALL_ROOT" -type f \
    \( -name 'iree-e2e-matmul-test' -o -iname '*iree*runtime*.so*' -o -iname '*iree*runtime*.a' -o -iname '*amdxdna*.so*' -o -iname '*amdxdna*.a' \) \
    -print0 2>/dev/null
)
echo "AMD_XDNA_HAL_STRING_EVIDENCE=$AMD_XDNA_HAL_STRING_EVIDENCE"

if command -v nm >/dev/null 2>&1; then
  echo "NM=$(nm --version | head -n 1)"
else
  echo "NM=NOT_FOUND"
fi
echo "REPORT=$REPORT"

if [[ "$HEADER_FOUND" -eq 1 && "$SYMBOL_COUNT" -eq "${#REQUIRED_SYMBOLS[@]}" && "$AMD_XDNA_HAL_STRING_EVIDENCE" -eq 1 ]]; then
  echo "NATIVE_ADAPTER_PREREQUISITES=READY_FOR_LINK_VALIDATION"
else
  echo "NATIVE_ADAPTER_PREREQUISITES=BLOCKED"
  echo "NOTE=Header presence or compiler binaries alone do not prove a linkable IREE C runtime with the AMD XDNA HAL."
fi
