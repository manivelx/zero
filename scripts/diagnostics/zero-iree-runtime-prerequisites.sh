#!/usr/bin/env bash
# Read-only audit of the exact local IREE headers and libraries needed before
# implementing/enabling ZERO's native Rust C-API adapter.
set -Eeuo pipefail

SOURCE_ROOT="${IREE_AMD_AIE_ROOT:-$HOME/Downloads/zero-npu-lab/phoenix/source}"
INSTALL_ROOT="${IREE_INSTALL_DIR:-$HOME/Downloads/zero-npu-lab/phoenix/iree-install}"
BUILD_ROOT="${IREE_BUILD_ROOT:-$SOURCE_ROOT/iree-build}"
PEANO_INSTALL_DIR="${PEANO_INSTALL_DIR:-$HOME/Downloads/zero-npu-lab/phoenix/peano/llvm-aie}"
EXPECTED_AMD_AIE="fddfec1be6ceefbdb890079d957947dfa1fe0848"
EXPECTED_IREE="26083307b8753a11870b8caf590afea15c9429fa"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_IREE_AUDIT_DIR:-$HOME/Downloads/zero-iree-runtime-audit-$STAMP}"
mkdir -p "$OUT_DIR"
REPORT="$OUT_DIR/iree-runtime-prerequisites.log"
exec > >(tee "$REPORT") 2>&1

echo "ZERO IREE runtime prerequisite audit (read-only)"
echo "SOURCE_ROOT=$SOURCE_ROOT"
echo "INSTALL_ROOT=$INSTALL_ROOT"
echo "BUILD_ROOT=$BUILD_ROOT"
echo "KERNEL=$(uname -r)"

if [[ -d "$SOURCE_ROOT/.git" || -f "$SOURCE_ROOT/.git" ]]; then
  ACTUAL_AMD_AIE="$(git -C "$SOURCE_ROOT" rev-parse HEAD)"
  echo "IREE_AMD_AIE_COMMIT=$ACTUAL_AMD_AIE"
  if [[ "$ACTUAL_AMD_AIE" == "$EXPECTED_AMD_AIE" ]]; then
    echo "IREE_AMD_AIE_PIN=PASS"
  else
    echo "IREE_AMD_AIE_PIN=FAIL"
  fi
else
  echo "IREE_AMD_AIE_SOURCE=NOT_FOUND"
fi

if [[ -d "$SOURCE_ROOT/third_party/iree/.git" || -f "$SOURCE_ROOT/third_party/iree/.git" ]]; then
  ACTUAL_IREE="$(git -C "$SOURCE_ROOT/third_party/iree" rev-parse HEAD)"
  echo "IREE_SUBMODULE_COMMIT=$ACTUAL_IREE"
  if [[ "$ACTUAL_IREE" == "$EXPECTED_IREE" ]]; then
    echo "IREE_SUBMODULE_PIN=PASS"
  else
    echo "IREE_SUBMODULE_PIN=FAIL"
  fi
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
  runtime/src/iree/hal/buffer.h; do
  found=0
  for header in \
    "$SOURCE_ROOT/third_party/iree/$relative" \
    "$SOURCE_ROOT/$relative" \
    "$INSTALL_ROOT/include/${relative#runtime/src/}"; do
    if [[ -f "$header" ]]; then
      echo "IREE_HEADER=$header"
      found=1
      if [[ "$relative" == "runtime/src/iree/runtime/api.h" ]]; then
        HEADER_FOUND=1
      fi
      break
    fi
  done
  if [[ "$found" -eq 0 ]]; then
    echo "IREE_HEADER_MISSING=$relative"
  fi
done

if command -v bindgen >/dev/null 2>&1 && bindgen --version >/dev/null 2>&1; then
  echo "BINDGEN=$(bindgen --version)"
else
  echo "BINDGEN=NOT_AVAILABLE"
fi
LIBCLANG_ROOTS=()
[[ -d /usr/lib ]] && LIBCLANG_ROOTS+=(/usr/lib)
[[ -d /usr/local/lib ]] && LIBCLANG_ROOTS+=(/usr/local/lib)
[[ -d "$PEANO_INSTALL_DIR/lib" ]] && LIBCLANG_ROOTS+=("$PEANO_INSTALL_DIR/lib")
if [[ "${#LIBCLANG_ROOTS[@]}" -gt 0 ]]; then
  while IFS= read -r -d '' library; do
    echo "LIBCLANG_LIBRARY=$library"
  done < <(find "${LIBCLANG_ROOTS[@]}" -type f -name 'libclang.so*' -print0 2>/dev/null)
fi
if command -v clang >/dev/null 2>&1; then
  echo "CLANG=$(clang --version | head -n 1)"
else
  echo "CLANG=NOT_FOUND"
fi
if [[ "$HEADER_FOUND" -eq 0 ]]; then
  echo "IREE_RUNTIME_HEADER=NOT_FOUND"
fi

SEARCH_ROOTS=()
[[ -d "$INSTALL_ROOT" ]] && SEARCH_ROOTS+=("$INSTALL_ROOT")
[[ -d "$BUILD_ROOT" ]] && SEARCH_ROOTS+=("$BUILD_ROOT")
LIBRARY_COUNT=0
if [[ "${#SEARCH_ROOTS[@]}" -gt 0 ]]; then
  while IFS= read -r -d '' library; do
    echo "IREE_RUNTIME_LIBRARY=$library"
    LIBRARY_COUNT=$((LIBRARY_COUNT + 1))
  done < <(
    find "${SEARCH_ROOTS[@]}" -type f \
      \( -name 'libiree_runtime*.so*' -o -name 'libiree_runtime*.a' \
         -o -name 'libiree_hal*.so*' -o -name 'libiree*.so*' \
         -o -name 'libiree*.a' \) -print0 | sort -z
  )
fi
echo "IREE_RUNTIME_LIBRARY_COUNT=$LIBRARY_COUNT"

if command -v nm >/dev/null 2>&1 && [[ "${#SEARCH_ROOTS[@]}" -gt 0 ]]; then
  while IFS= read -r -d '' library; do
    case "$library" in
      *.a)
        symbols="$(nm -g --defined-only "$library" 2>/dev/null | awk '{print $3}' | grep -E '^(iree_runtime_instance_create|iree_runtime_session_create_with_device|iree_runtime_session_append_bytecode_module_from_file|iree_runtime_call_initialize_by_name|iree_runtime_call_invoke|iree_hal_driver_registry_try_create|iree_hal_driver_create_device_by_path)$' || true)"
        ;;
      *)
        symbols="$(nm -D --defined-only "$library" 2>/dev/null | awk '{print $3}' | grep -E '^(iree_runtime_instance_create|iree_runtime_session_create_with_device|iree_runtime_session_append_bytecode_module_from_file|iree_runtime_call_initialize_by_name|iree_runtime_call_invoke|iree_hal_driver_registry_try_create|iree_hal_driver_create_device_by_path)$' || true)"
        ;;
    esac
    if [[ -n "$symbols" ]]; then
      echo "===== EXPORTED_RUNTIME_SYMBOLS: $library ====="
      printf '%s\n' "$symbols"
    fi
  done < <(
    find "${SEARCH_ROOTS[@]}" -type f \( -name '*.so*' -o -name '*.a' \) -print0
  )
else
  echo "NM_SYMBOL_AUDIT=SKIPPED"
fi

if [[ "$HEADER_FOUND" -eq 1 && "$LIBRARY_COUNT" -gt 0 ]]; then
  echo "NATIVE_ADAPTER_PREREQUISITES=INSPECTED"
else
  echo "NATIVE_ADAPTER_PREREQUISITES=INCOMPLETE"
fi
echo "REPORT=$REPORT"
