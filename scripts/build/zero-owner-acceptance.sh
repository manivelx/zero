#!/usr/bin/env bash
# One-shot owner-side repository + Phoenix acceptance run.
# It does not install packages or modify kernel/driver/firmware/permissions.
set -Eeuo pipefail

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
cd "$ROOT"

command -v git >/dev/null || die "git is required"
command -v cargo >/dev/null || die "Rust/Cargo is required"
[[ "$(git branch --show-current)" == "development" ]] || die "Switch to the development branch before running this script."

# The owner's root Cargo.lock may contain a deliberate local modification.
# Preserve it, but refuse unrelated dirty files or any upstream lockfile change.
DIRTY_PATHS="$( { git diff --name-only; git diff --cached --name-only; git ls-files --others --exclude-standard; } | sort -u )"
while IFS= read -r dirty_path; do
  [[ -z "$dirty_path" || "$dirty_path" == "Cargo.lock" ]] || die "Unrelated working-tree change must be preserved before acceptance: $dirty_path"
done <<< "$DIRTY_PATHS"
LOCAL_LOCK_DIRTY=NO
LOCAL_LOCK_SHA256=""
if ! git diff --quiet -- Cargo.lock || ! git diff --cached --quiet -- Cargo.lock; then
  [[ -f Cargo.lock ]] || die "The locally modified root Cargo.lock is missing."
  LOCAL_LOCK_DIRTY=YES
  LOCAL_LOCK_SHA256="$(sha256sum Cargo.lock | awk '{print $1}')"
fi

git fetch origin development
if [[ "$LOCAL_LOCK_DIRTY" == "YES" ]] && ! git diff --quiet HEAD origin/development -- Cargo.lock; then
  die "origin/development changes Cargo.lock; refusing to update so the owner's local lockfile remains untouched."
fi
git pull --ff-only origin development
if [[ "$LOCAL_LOCK_DIRTY" == "YES" ]]; then
  [[ "$(sha256sum Cargo.lock | awk '{print $1}')" == "$LOCAL_LOCK_SHA256" ]] || die "Root Cargo.lock changed unexpectedly; stop and restore the preserved local copy."
  echo "LOCAL_ROOT_CARGO_LOCK=PRESERVED"
fi

STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT_DIR="$HOME/Downloads/zero-owner-acceptance-$STAMP"
mkdir -p "$REPORT_DIR"
REPORT="$REPORT_DIR/acceptance.log"
exec > >(tee "$REPORT") 2>&1
trap 'rc=$?; printf "\nACCEPTANCE_EXIT=%s\nREPORT=%s\n" "$rc" "$REPORT"; exit "$rc"' EXIT

echo "ZERO owner acceptance"
echo "COMMIT=$(git rev-parse HEAD)"
echo "KERNEL=$(uname -r)"
echo "RUSTC=$(rustc --version)"
echo "CARGO=$(cargo --version)"
echo "DATE=$(date --iso-8601=seconds)"
PERSONAL_AUGMENTATION="${ZERO_RUN_PERSONAL_AUGMENTATION:-0}"
[[ "$PERSONAL_AUGMENTATION" == "0" || "$PERSONAL_AUGMENTATION" == "1" ]] || die "ZERO_RUN_PERSONAL_AUGMENTATION must be 0 or 1"

echo "===== Rust formatting ====="
cargo fmt --all -- --check

echo "===== Rust policy ====="
bash scripts/check-rust-only-policy.sh

echo "===== Workspace tests ====="
cargo test --workspace --locked

echo "===== Rust command-model trainer ====="
cargo fmt --manifest-path tools/zero-model-trainer/Cargo.toml -- --check
cargo test --manifest-path tools/zero-model-trainer/Cargo.toml
cargo clippy --manifest-path tools/zero-model-trainer/Cargo.toml --all-targets -- -D warnings

echo "===== Clippy ====="
cargo clippy --workspace --all-targets --locked -- -D warnings

echo "===== Shell syntax ====="
while IFS= read -r -d '' script; do bash -n "$script"; done < <(find scripts -type f -name '*.sh' -print0)

echo "===== Repository shell regression tests ====="
bash scripts/tests/test-assistant-model-acceptance-gate.sh
bash scripts/tests/test-zero-model-integrity.sh
bash scripts/tests/test-phoenix-provenance-response-files.sh
bash scripts/tests/test-phoenix-aie2-reference-encoding.sh
bash scripts/tests/test-phoenix-aie2-clang-integrated-assembler.sh

if [[ "$PERSONAL_AUGMENTATION" == "1" ]]; then
  echo "===== Optional personal-model validation-only augmentation (no new recordings) ====="
  bash scripts/model/run-validation-augmentation-experiment.sh
else
  echo "PERSONAL_MODEL_AUGMENTATION=SKIPPED (set ZERO_RUN_PERSONAL_AUGMENTATION=1 to opt in)"
fi

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
export IREE_AMD_AIE_ROOT="${IREE_AMD_AIE_ROOT:-$LAB/source}"
export IREE_INSTALL_DIR="${IREE_INSTALL_DIR:-$LAB/iree-install}"
export PEANO_INSTALL_DIR="${PEANO_INSTALL_DIR:-$LAB/peano/llvm-aie}"
export IREE_PYTHON3_EXECUTABLE="${IREE_PYTHON3_EXECUTABLE:-$LAB/venv/bin/python}"

echo "===== Read-only native IREE runtime prerequisites ====="
bash scripts/diagnostics/zero-iree-runtime-prerequisites.sh

echo "===== Phoenix IREE NPU correctness smoke ====="
echo "IREE_AMD_AIE_ROOT=$IREE_AMD_AIE_ROOT"
echo "IREE_INSTALL_DIR=$IREE_INSTALL_DIR"
echo "PEANO_INSTALL_DIR=$PEANO_INSTALL_DIR"
bash scripts/npu/phoenix-iree-smoke.sh

NATIVE_BINDING_RESULT=SKIPPED
if command -v bindgen >/dev/null 2>&1 && bindgen --version >/dev/null 2>&1 && [[ -f "$IREE_AMD_AIE_ROOT/third_party/iree/runtime/src/iree/runtime/api.h" ]]; then
  export ZERO_IREE_INCLUDE_DIRS="${ZERO_IREE_INCLUDE_DIRS:-$IREE_AMD_AIE_ROOT/third_party/iree/runtime/src:$IREE_AMD_AIE_ROOT/iree-build/runtime/src}"
  echo "===== Generate/check Rust bindings from pinned IREE headers ====="
  if cargo check -p zero-iree-sys --features native-iree --locked; then
    NATIVE_BINDING_RESULT=PASS
  else
    NATIVE_BINDING_RESULT=FAIL
  fi
else
  echo "NATIVE_BINDING_GENERATION=SKIPPED (bindgen CLI or pinned IREE headers unavailable)"
fi
echo "NATIVE_BINDING_GENERATION=$NATIVE_BINDING_RESULT"

if [[ "$NATIVE_BINDING_RESULT" == "PASS" ]]; then
  echo "===== Type-check assistant, evaluator and isolated worker; test worker IPC ====="
  cargo check --manifest-path tools/zero-model-trainer/Cargo.toml \
    --features native-api --bin zero-assistant --bin zero-evaluate-phoenix
  ZERO_IREE_TYPECHECK_ONLY=1 cargo check --manifest-path tools/zero-model-trainer/Cargo.toml \
    --features native-iree --bin zero-npu-worker
  cargo test --manifest-path tools/zero-model-trainer/Cargo.toml \
    --features native-api --lib
fi
[[ "$NATIVE_BINDING_RESULT" != "FAIL" ]] || exit 1

NATIVE_RUNTIME_API_RESULT=SKIPPED
if [[ "$NATIVE_BINDING_RESULT" == "PASS" ]]; then
  echo "===== Compile native Rust adapter against pinned IREE headers ====="
  if cargo check -p zero-iree-runtime --all-targets --features native-api --locked; then
    NATIVE_RUNTIME_API_RESULT=PASS
  else
    NATIVE_RUNTIME_API_RESULT=FAIL
  fi
else
  echo "NATIVE_RUNTIME_API=SKIPPED (bindgen or pinned IREE headers unavailable)"
fi
echo "NATIVE_RUNTIME_API=$NATIVE_RUNTIME_API_RESULT"
[[ "$NATIVE_RUNTIME_API_RESULT" != "FAIL" ]] || exit 1

NATIVE_RUNTIME_LINK_RESULT=SKIPPED
if [[ "$NATIVE_BINDING_RESULT" == "PASS" && ! -f "$IREE_INSTALL_DIR/lib/libiree_runtime_unified.so" ]]; then
  echo "===== Build the pinned shared IREE runtime for Rust linking ====="
  bash scripts/build/zero-build-iree-runtime-shared.sh
fi
if [[ "$NATIVE_BINDING_RESULT" == "PASS" && -f "$IREE_INSTALL_DIR/lib/libiree_runtime_unified.so" ]]; then
  export ZERO_IREE_LIB_DIR="$IREE_INSTALL_DIR/lib"
  echo "===== Link and resolve the generated bindings against the shared IREE runtime ====="
  if cargo test -p zero-iree-sys --features link-runtime --locked \
    && cargo test -p zero-iree-runtime --features native-iree --locked \
    && cargo build -p zero-iree-runtime --example phoenix-infer --features native-iree --locked; then
    NATIVE_RUNTIME_LINK_RESULT=PASS
  else
    NATIVE_RUNTIME_LINK_RESULT=FAIL
  fi
else
  echo "NATIVE_RUNTIME_LINK=SKIPPED (shared IREE runtime library not installed or bindings unavailable)"
fi
echo "NATIVE_RUNTIME_LINK=$NATIVE_RUNTIME_LINK_RESULT"
[[ "$NATIVE_RUNTIME_LINK_RESULT" != "FAIL" ]] || exit 1

echo "REPOSITORY_VALIDATION=PASS"
echo "PHOENIX_MATMUL_CORRECTNESS=PASS"
echo "NOTE=Rust/IREE link acceptance covers symbol resolution and harness linking only; no ZERO classifier VMFB has yet been dispatched through this adapter."
