#!/usr/bin/env bash
# ZERO owner-side safe preflight for the next development/hardware session.
# Read-only with respect to source and host configuration. Runs software checks only.
# It NEVER fetches/pulls/checks out branches, edits Cargo.lock, opens /dev/accel,
# issues ioctls, submits work to the NPU, installs packages, or changes permissions.
set -Eeuo pipefail
export LC_ALL=C

usage() {
  cat <<'USAGE'
Usage: zero-owner-next-test-preflight.sh [--compile-only <generated-model.mlir>]

Default: collect repository/toolchain inventory and run Rust formatting, tests,
Clippy and shell syntax checks. No NPU device access or submission occurs.

Optional --compile-only: also invoke the pinned Phoenix compiler script on the
provided generated MLIR. This is compilation only; it must not open or submit to
/dev/accel. Use only after a real dataset has produced the MLIR.

Output: ~/Downloads/zero-owner-next-test-preflight-<UTC timestamp>/
USAGE
}

COMPILE_MLIR=""
while (($#)); do
  case "$1" in
    --compile-only)
      (($# >= 2)) || { usage >&2; exit 2; }
      COMPILE_MLIR="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "required command missing: $1"; }

need git
need cargo
need rustc
need sha256sum
need tee
need find
need bash

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
[[ -d "$ROOT/.git" ]] || fail "script must reside in the ZERO repository under scripts/diagnostics"
cd "$ROOT"

STAMP="$(date -u +%Y%m%d-%H%M%S)"
OUT="$HOME/Downloads/zero-owner-next-test-preflight-$STAMP"
mkdir -p "$OUT"
exec > >(tee "$OUT/summary.log") 2>&1

STATUS=0
run_check() {
  local name="$1"; shift
  printf '\n===== %s =====\n' "$name"
  if "$@" 2>&1 | tee "$OUT/${name//[^A-Za-z0-9_.-]/_}.log"; then
    printf '%s=PASS\n' "$name"
  else
    local rc=${PIPESTATUS[0]}
    printf '%s=FAIL exit=%s\n' "$name" "$rc"
    STATUS=1
  fi
}

{
  echo "ZERO_OWNER_NEXT_TEST_PREFLIGHT=START"
  echo "UTC_TIMESTAMP=$STAMP"
  echo "REPOSITORY=$ROOT"
  echo "BRANCH=$(git branch --show-current)"
  echo "HEAD=$(git rev-parse HEAD)"
  echo "HEAD_SUBJECT=$(git log -1 --pretty=%s)"
  echo "RUSTC=$(rustc --version)"
  echo "CARGO=$(cargo --version)"
  echo "KERNEL=$(uname -r)"
  echo "ARCH=$(uname -m)"
  echo "CARGO_LOCK_SHA256=$(sha256sum Cargo.lock | awk '{print $1}')"
  if git diff --quiet -- Cargo.lock && git diff --cached --quiet -- Cargo.lock; then
    echo "CARGO_LOCK_WORKTREE_MODIFIED=NO"
  else
    echo "CARGO_LOCK_WORKTREE_MODIFIED=YES_PRESERVED"
  fi
  echo "WORKTREE_STATUS_BEGIN"
  git status --short --untracked-files=normal
  echo "WORKTREE_STATUS_END"
  echo "DIFF_STAT_BEGIN"
  git diff --stat
  git diff --cached --stat
  echo "DIFF_STAT_END"
  echo "NO_FETCH_PULL_CHECKOUT_RESET_OR_CLEAN=YES"
  echo "NO_DEVICE_NODE_ACCESS=YES"
  echo "NO_IOCTL_OR_NPU_SUBMISSION=YES"
  echo "NO_HOST_CONFIGURATION_CHANGES=YES"
} | tee "$OUT/inventory.log"

if [[ "$(git branch --show-current)" != "development" ]]; then
  echo "BRANCH_CHECK=FAIL expected development; found $(git branch --show-current)"
  STATUS=1
else
  echo "BRANCH_CHECK=PASS"
fi

run_check "rust-format-workspace" cargo fmt --all -- --check
run_check "rust-workspace-tests" cargo test --workspace --locked
run_check "rust-workspace-clippy" cargo clippy --workspace --all-targets --locked -- -D warnings
run_check "rust-trainer-format" cargo fmt --manifest-path tools/zero-model-trainer/Cargo.toml -- --check
run_check "rust-trainer-tests" cargo test --manifest-path tools/zero-model-trainer/Cargo.toml

printf '\n===== Shell syntax =====\n'
if while IFS= read -r -d '' script; do bash -n "$script" || exit 1; done < <(find scripts -type f -name '*.sh' -print0); then
  echo "shell-syntax=PASS"
else
  echo "shell-syntax=FAIL"
  STATUS=1
fi

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
IREE_SOURCE="$LAB/source"
IREE_INSTALL="$LAB/iree-install"
PEANO_INSTALL="$LAB/peano/llvm-aie"
printf '\n===== Phoenix toolchain inventory (read-only) =====\n'
echo "PHOENIX_LAB=$LAB"
for item in "$IREE_SOURCE" "$IREE_INSTALL" "$PEANO_INSTALL"; do
  if [[ -d "$item" ]]; then echo "FOUND=$item"; else echo "NOT_FOUND=$item"; fi
done
if [[ -d "$IREE_SOURCE/.git" ]]; then
  echo "IREE_AMD_AIE_COMMIT=$(git -C "$IREE_SOURCE" rev-parse HEAD)"
  echo "IREE_AMD_AIE_TRACKED_DIRTY=$(if git -C "$IREE_SOURCE" diff --quiet --ignore-submodules=all; then echo NO; else echo YES; fi)"
  if [[ -d "$IREE_SOURCE/third_party/iree/.git" || -f "$IREE_SOURCE/third_party/iree/.git" ]]; then
    echo "IREE_SUBMODULE_COMMIT=$(git -C "$IREE_SOURCE/third_party/iree" rev-parse HEAD)"
    echo "IREE_SUBMODULE_TRACKED_DIRTY=$(if git -C "$IREE_SOURCE/third_party/iree" diff --quiet; then echo NO; else echo YES; fi)"
  else
    echo "IREE_SUBMODULE=NOT_AVAILABLE"
  fi
else
  echo "IREE_AMD_AIE_SOURCE=NOT_AVAILABLE"
fi
if [[ -x "$IREE_INSTALL/bin/iree-compile" ]]; then
  echo "IREE_COMPILE=$IREE_INSTALL/bin/iree-compile"
  sha256sum "$IREE_INSTALL/bin/iree-compile" || true
else
  echo "IREE_COMPILE=NOT_AVAILABLE"
fi
for tool in clang opt llc llvm-readelf; do
  if [[ -x "$PEANO_INSTALL/bin/$tool" ]]; then
    echo "PEANO_TOOL=$PEANO_INSTALL/bin/$tool"
    sha256sum "$PEANO_INSTALL/bin/$tool" || true
  else
    echo "PEANO_TOOL_MISSING=$PEANO_INSTALL/bin/$tool"
  fi
done

if [[ -n "$COMPILE_MLIR" ]]; then
  COMPILE_MLIR="$(realpath "$COMPILE_MLIR")"
  [[ -s "$COMPILE_MLIR" ]] || fail "compile-only MLIR missing/empty: $COMPILE_MLIR"
  [[ -d "$IREE_SOURCE" && -d "$IREE_INSTALL" && -d "$PEANO_INSTALL" ]] || fail "pinned IREE/Peano toolchain directories are incomplete"
  printf '\n===== Phoenix model compile-only =====\n'
  export ZERO_PHOENIX_ROWS="${ZERO_PHOENIX_ROWS:-4}"
  export ZERO_PHOENIX_COLS="${ZERO_PHOENIX_COLS:-4}"
  if bash scripts/research/compile-phoenix-command-model.sh \
      "$COMPILE_MLIR" "$IREE_SOURCE" "$IREE_INSTALL" "$PEANO_INSTALL" \
      "$ZERO_PHOENIX_ROWS" "$ZERO_PHOENIX_COLS" 2>&1 | tee "$OUT/phoenix-compile-only.log"; then
    echo "PHOENIX_MODEL_COMPILE_ONLY=PASS"
    echo "PHYSICAL_NPU_INFERENCE=NOT_RUN"
  else
    rc=${PIPESTATUS[0]}
    echo "PHOENIX_MODEL_COMPILE_ONLY=FAIL exit=$rc"
    STATUS=1
  fi
else
  echo "PHOENIX_MODEL_COMPILE_ONLY=SKIPPED (no real generated MLIR provided)"
fi

LOCK_AFTER="$(sha256sum Cargo.lock | awk '{print $1}')"
LOCK_BEFORE="$(sed -n 's/^CARGO_LOCK_SHA256=//p' "$OUT/inventory.log" | head -n1)"
if [[ "$LOCK_AFTER" == "$LOCK_BEFORE" ]]; then
  echo "CARGO_LOCK_PRESERVED=PASS"
else
  echo "CARGO_LOCK_PRESERVED=FAIL expected=$LOCK_BEFORE actual=$LOCK_AFTER"
  STATUS=1
fi

if (( STATUS == 0 )); then
  echo "ZERO_OWNER_NEXT_TEST_PREFLIGHT=PASS"
else
  echo "ZERO_OWNER_NEXT_TEST_PREFLIGHT=FAIL"
fi
echo "EXIT_STATUS=$STATUS"
echo "REPORT_DIR=$OUT"
exit "$STATUS"
