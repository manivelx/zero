#!/usr/bin/env bash
# Compile an integrity-bound ZERO command-model MLIR graph for Phoenix.
# This is compile-only: it never opens the NPU or runs inference.
set -Eeuo pipefail

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
require_dir() { [[ -d "$2" ]] || die "$1 directory not found: $2"; }
require_file() { [[ -f "$2" && ! -L "$2" ]] || die "$1 must be a regular non-symlink file: $2"; }

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
MLIR_INPUT="${1:-}"
[[ -n "$MLIR_INPUT" ]] || die "Usage: $0 <zero-command-v1.mlir>"
require_file "ZERO command-model MLIR" "$MLIR_INPUT"
MLIR="$(realpath "$MLIR_INPUT")"
MODEL_DIR="$(dirname -- "$MLIR")"
MODEL="$MODEL_DIR/zero-command-v1.zmodel"
NORMALIZATION="$MODEL.norm.f32le"
METRICS="$MODEL.metrics.tsv"
LEARNING_CURVE="$MODEL.learning-curve.tsv"
INTEGRITY="$MODEL.integrity.tsv"

for artifact in "$MODEL" "$NORMALIZATION" "$METRICS" "$LEARNING_CURVE" "$INTEGRITY"; do
  require_file "Integrity-bound training artifact" "$artifact"
done
command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required"
command -v awk >/dev/null 2>&1 || die "awk is required"

# Confirm this is the expected static command graph before invoking a compiler.
grep -Fq 'func.func @zero_command_classifier(%input: tensor<640xf32>) -> tensor<1xi32>' "$MLIR" \
  || die "MLIR entry point or 640-input/one-class-ID contract mismatch"
grep -Fq 'tensor<1xi32>' "$MLIR" || die "MLIR does not return one i32 class ID"

# Feature-contract gate: artifacts produced under the retired v1 extractor
# (linear-interpolation resampler without an anti-alias filter) are
# incompatible and must be retrained, never compiled.
FEATURE_CONTRACT_EXPECTED="zero-logmel-temporal-moments-v2"
grep -Fxq "// zero-feature-contract: $FEATURE_CONTRACT_EXPECTED" "$MLIR" \
  || die "MLIR was not exported under feature contract $FEATURE_CONTRACT_EXPECTED; legacy (v1) artifacts are incompatible and must be retrained"
[[ "$(head -c 8 "$MODEL")" == "ZEROZML2" ]] \
  || die "model artifact is not ZEROZML2 (legacy v1 model is incompatible with $FEATURE_CONTRACT_EXPECTED); retrain"
[[ "$(head -c 8 "$NORMALIZATION")" == "ZERONRM2" ]] \
  || die "normalization artifact is not ZERONRM2 (legacy v1 normalization is incompatible with $FEATURE_CONTRACT_EXPECTED); retrain"

integrity_digest() {
  local key="$1"
  awk -F '\t' -v key="$key" '
    NR == 1 { if ($1 != "artifact_or_sample_id" || $2 != "sha256") exit 2; next }
    $1 == key { count++; digest=$2 }
    END { if (count != 1 || digest !~ /^[0-9a-f]{64}$/) exit 3; print digest }
  ' "$INTEGRITY"
}

verify_artifact() {
  local key="$1" file="$2" expected actual
  expected="$(integrity_digest "$key")" || die "Integrity manifest must contain exactly one valid $key digest"
  actual="$(sha256sum "$file" | awk '{print $1}')"
  [[ "$actual" == "$expected" ]] || die "$key artifact SHA-256 does not match the training integrity manifest"
  printf '%s_SHA256=%s\n' "${key^^}" "$actual"
}

echo "===== Verify integrity-bound training artifacts ====="
verify_artifact model "$MODEL"
verify_artifact normalization "$NORMALIZATION"
verify_artifact mlir "$MLIR"
verify_artifact metrics "$METRICS"
verify_artifact learning_curve "$LEARNING_CURVE"
INTEGRITY_SHA="$(sha256sum "$INTEGRITY" | awk '{print $1}')"
echo "TRAINING_INTEGRITY_SHA256=$INTEGRITY_SHA"

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
IREE_AMD_AIE_ROOT="${IREE_AMD_AIE_ROOT:-$LAB/source}"
IREE_INSTALL_DIR="${IREE_INSTALL_DIR:-$LAB/iree-install}"
PEANO_INSTALL_DIR="${PEANO_INSTALL_DIR:-$LAB/peano/llvm-aie}"
EXPECTED_AMD_AIE="fddfec1be6ceefbdb890079d957947dfa1fe0848"
EXPECTED_IREE="26083307b8753a11870b8caf590afea15c9429fa"

require_dir "IREE AMD-AIE source" "$IREE_AMD_AIE_ROOT"
require_dir "IREE install" "$IREE_INSTALL_DIR"
require_dir "Peano install" "$PEANO_INSTALL_DIR"
require_dir "IREE submodule" "$IREE_AMD_AIE_ROOT/third_party/iree"
IREE_COMPILE="$IREE_INSTALL_DIR/bin/iree-compile"
[[ -x "$IREE_COMPILE" ]] || die "iree-compile not found: $IREE_COMPILE"

actual_amd="$(git -C "$IREE_AMD_AIE_ROOT" rev-parse HEAD)"
actual_iree="$(git -C "$IREE_AMD_AIE_ROOT/third_party/iree" rev-parse HEAD)"
[[ "$actual_amd" == "$EXPECTED_AMD_AIE" ]] || die "unexpected IREE AMD-AIE commit: $actual_amd"
[[ "$actual_iree" == "$EXPECTED_IREE" ]] || die "unexpected IREE submodule commit: $actual_iree"
[[ -z "$(git -C "$IREE_AMD_AIE_ROOT" status --porcelain)" ]] || die "IREE AMD-AIE source checkout is dirty"
[[ -z "$(git -C "$IREE_AMD_AIE_ROOT/third_party/iree" status --porcelain)" ]] || die "IREE submodule checkout is dirty"

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${ZERO_COMMAND_COMPILE_DIR:-$MODEL_DIR/phoenix-command-compile-$STAMP}"
[[ ! -e "$OUT_DIR" ]] || die "Refusing to overwrite existing compile directory: $OUT_DIR"
mkdir -p "$OUT_DIR"
LOG="$OUT_DIR/compile.log"
exec > >(tee "$LOG") 2>&1
trap 'rc=$?; printf "\nCOMMAND_MODEL_COMPILE_EXIT=%s\nCOMPILE_LOG=%s\n" "$rc" "$LOG"; exit "$rc"' EXIT

VMFB="$OUT_DIR/zero-command-v1.vmfb"
DUMPS="$OUT_DIR/executable-dumps"
mkdir -p "$DUMPS"

echo "ZERO Phoenix command-model compile-only"
echo "MLIR=$MLIR"
echo "IREE_AMD_AIE_COMMIT=$actual_amd"
echo "IREE_SUBMODULE_COMMIT=$actual_iree"
echo "IREE_COMPILE=$IREE_COMPILE"
echo "IREE_COMPILE_VERSION=$("$IREE_COMPILE" --version 2>&1 | head -n 1)"
echo "TARGET_DEVICE=npu1_4col"
echo "DEVICE_HAL=amdxdna"
echo "NPU_DISPATCH=NOT_RUN"

"$IREE_COMPILE" "$MLIR" \
  --iree-hal-target-backends=amd-aie \
  --iree-amdaie-target-device=npu1_4col \
  --iree-amdaie-lower-to-aie-pipeline=air \
  --iree-amdaie-tile-pipeline=pack-peel \
  --iree-amd-aie-peano-install-dir="$PEANO_INSTALL_DIR" \
  --iree-amd-aie-install-dir="$IREE_INSTALL_DIR" \
  --iree-amdaie-device-hal=amdxdna \
  --iree-hal-memoization=false \
  --iree-hal-indirect-command-buffers=false \
  --iree-hal-dump-executable-files-to="$DUMPS" \
  --iree-amd-aie-show-invoked-commands \
  -o "$VMFB"

[[ -s "$VMFB" ]] || die "Compiler returned success but the VMFB is missing or empty"
(
  cd "$OUT_DIR"
  find . -type f ! -name SHA256SUMS ! -name compile.log -print0 | sort -z | xargs -0 -r sha256sum > SHA256SUMS
)

echo "VMFB=$VMFB"
echo "VMFB_SHA256=$(sha256sum "$VMFB" | awk '{print $1}')"
echo "COMPILE_ARTIFACTS_SHA256=$(sha256sum "$OUT_DIR/SHA256SUMS" | awk '{print $1}')"
echo "ZERO_COMMAND_MODEL_COMPILE=PASS"
echo "NPU_DISPATCH=NOT_RUN"
echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
echo "NOTE=Successful compilation does not prove NPU dispatch, numerical correctness, or model acceptance."
