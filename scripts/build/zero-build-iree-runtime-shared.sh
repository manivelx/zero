#!/usr/bin/env bash
# Build an installable shared IREE C runtime from the already-pinned
# IREE/AMD-AIE source tree, temporarily enabling the unified runtime target.
# The source CMakeLists is restored on every exit path.
set -Eeuo pipefail

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
LAB_ROOT="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
SOURCE_ROOT="${IREE_AMD_AIE_ROOT:-$LAB_ROOT/source}"
BUILD_ROOT="${IREE_BUILD_ROOT:-$SOURCE_ROOT/iree-build}"
INSTALL_ROOT="${IREE_INSTALL_DIR:-$LAB_ROOT/iree-install}"
EXPECTED_AMD_AIE="fddfec1be6ceefbdb890079d957947dfa1fe0848"
EXPECTED_IREE="26083307b8753a11870b8caf590afea15c9429fa"
JOBS="${ZERO_BUILD_JOBS:-4}"

command -v git >/dev/null || die "git is required"
command -v cmake >/dev/null || die "cmake is required"
command -v ninja >/dev/null || die "ninja is required"
command -v nm >/dev/null || die "nm is required"
command -v strings >/dev/null || die "strings is required"
[[ -d "$SOURCE_ROOT/.git" || -f "$SOURCE_ROOT/.git" ]] || die "IREE AMD-AIE source not found: $SOURCE_ROOT"
[[ -d "$SOURCE_ROOT/third_party/iree" ]] || die "IREE submodule not found"
[[ -f "$BUILD_ROOT/CMakeCache.txt" ]] || die "Existing IREE build cache not found: $BUILD_ROOT"
CMAKE_SOURCE="$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$BUILD_ROOT/CMakeCache.txt" | tail -n 1)"
[[ -n "$CMAKE_SOURCE" && -f "$CMAKE_SOURCE/CMakeLists.txt" ]] || die "Cannot resolve the configured IREE CMake source directory from CMakeCache.txt"

actual_amd="$(git -C "$SOURCE_ROOT" rev-parse HEAD)"
actual_iree="$(git -C "$SOURCE_ROOT/third_party/iree" rev-parse HEAD)"
[[ "$actual_amd" == "$EXPECTED_AMD_AIE" ]] || die "unexpected IREE AMD-AIE commit: $actual_amd"
[[ "$actual_iree" == "$EXPECTED_IREE" ]] || die "unexpected IREE submodule commit: $actual_iree"
EXTERNAL_DRIVERS="$(sed -n 's/^IREE_EXTERNAL_HAL_DRIVERS:STRING=//p' "$BUILD_ROOT/CMakeCache.txt" | tail -n 1)"
[[ ";$EXTERNAL_DRIVERS;" == *";amdxdna;"* ]] || die "configured IREE build does not list amdxdna in IREE_EXTERNAL_HAL_DRIVERS (found: ${EXTERNAL_DRIVERS:-unset})"

RUNTIME_CMAKE="$SOURCE_ROOT/third_party/iree/runtime/src/iree/runtime/CMakeLists.txt"
[[ -f "$RUNTIME_CMAKE" ]] || die "pinned IREE runtime CMakeLists not found"
grep -Fq 'iree_cc_unified_library(' "$RUNTIME_CMAKE" || die "unified runtime target declaration not found"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_IREE_RUNTIME_BUILD_DIR:-$HOME/Downloads/zero-iree-runtime-build-$STAMP}"
mkdir -p "$OUT_DIR"
REPORT="$OUT_DIR/runtime-build.log"
exec > >(tee "$REPORT") 2>&1

BACKUP="$OUT_DIR/CMakeLists.txt.original"
cp -a "$RUNTIME_CMAKE" "$BACKUP"
restore_source() {
  if [[ -f "$BACKUP" ]]; then
    cp -a "$BACKUP" "$RUNTIME_CMAKE"
    rm -f "$BACKUP"
    echo "IREE_RUNTIME_CMAKE_SOURCE=RESTORED"
  fi
}
trap restore_source EXIT

echo "ZERO shared IREE runtime build"
echo "IREE_AMD_AIE_COMMIT=$actual_amd"
echo "IREE_SUBMODULE_COMMIT=$actual_iree"
echo "BUILD_ROOT=$BUILD_ROOT"
echo "CMAKE_SOURCE=$CMAKE_SOURCE"
grep -E '^(IREE_EXTERNAL_HAL_DRIVERS|IREE_ALLOCATOR_SYSTEM|IREE_HAL_DRIVER_[A-Z0-9_]+):' "$BUILD_ROOT/CMakeCache.txt" || true
echo "INSTALL_ROOT=$INSTALL_ROOT"
echo "JOBS=$JOBS"

# iree_cc_unified_library supports a SHARED mode. This temporarily changes only
# the unified runtime target type, allowing CMake to resolve and link its full
# transitive runtime/HAL dependency closure into one shared library.
sed -i 's/iree_cc_unified_library(/iree_cc_unified_library(SHARED/' "$RUNTIME_CMAKE"

echo "===== Reconfigure pinned IREE build with explicit AMD XDNA HAL ====="
cmake -S "$CMAKE_SOURCE" -B "$BUILD_ROOT"

echo "===== Build unified shared runtime target ====="
cmake --build "$BUILD_ROOT" --target iree_runtime_unified --parallel "$JOBS"

# Use the exact CMake target output path. Avoid find-order ambiguity and
# validate the same artifact that the iree_runtime_unified target just linked.
LIBRARY="$BUILD_ROOT/runtime/src/iree/runtime/libiree_runtime_unified.so"
[[ -f "$LIBRARY" ]] || die "canonical libiree_runtime_unified.so was not produced: $LIBRARY"

# Capture tool output before matching. With set -o pipefail, grep -q in a
# pipeline can exit early and make nm/strings receive SIGPIPE, falsely failing
# a successful symbol/string check.
DYNAMIC_SYMBOLS="$(nm -D --defined-only "$LIBRARY")"
DYNAMIC_SYMBOL_NAMES="$(awk '{print $NF}' <<< "$DYNAMIC_SYMBOLS")"
LIBRARY_STRINGS="$(strings "$LIBRARY")"

REQUIRED_SYMBOLS=(
  iree_allocator_libc_ctl
  iree_runtime_instance_create
  iree_runtime_session_create_with_device
  iree_runtime_session_append_bytecode_module_from_file
  iree_runtime_call_initialize_by_name
  iree_runtime_call_invoke
  iree_hal_driver_registry_allocate
  iree_hal_driver_registry_free
  iree_hal_driver_registry_try_create
  iree_hal_driver_create_device_by_path
  iree_hal_amdxdna_driver_module_register
  iree_hal_amdxdna_driver_create
  iree_hal_amdxdna_device_create
)
for symbol in "${REQUIRED_SYMBOLS[@]}"; do
  if ! grep -Fqx "$symbol" <<< "$DYNAMIC_SYMBOL_NAMES"; then
    die "required exported runtime symbol missing: $symbol"
  fi
  echo "IREE_RUNTIME_SYMBOL=PASS $symbol"
done

if ! grep -Fqi amdxdna <<< "$LIBRARY_STRINGS"; then
  die "shared runtime has no amdxdna driver string evidence; refusing to install it"
fi
echo "AMD_XDNA_HAL_STRING_EVIDENCE=PASS"

mkdir -p "$INSTALL_ROOT/lib"
DESTINATION="$INSTALL_ROOT/lib/libiree_runtime_unified.so"
install -m 0755 "$LIBRARY" "$DESTINATION"

if command -v ldd >/dev/null 2>&1; then
  echo "===== Shared runtime dependency resolution ====="
  LDD_OUTPUT="$(ldd "$DESTINATION")"
  printf '%s\n' "$LDD_OUTPUT"
  if grep -Fq 'not found' <<< "$LDD_OUTPUT"; then
    rm -f "$DESTINATION"
    die "shared runtime has unresolved dynamic dependencies"
  fi
fi

echo "IREE_RUNTIME_LIBRARY=$DESTINATION"
echo "IREE_RUNTIME_EXPORTS=PASS"
echo "IREE_RUNTIME_BUILD=PASS"
echo "NOTE=Driver string evidence is not a substitute for runtime device creation and real NPU dispatch."
echo "REPORT=$REPORT"
