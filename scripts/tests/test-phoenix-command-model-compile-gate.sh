#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
COMPILE_GATE="$ROOT/scripts/npu/phoenix-compile-zero-command-model.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

mkdir -p "$TMP/bin" "$TMP/iree-source/third_party/iree" "$TMP/iree-install/bin" "$TMP/peano" "$TMP/model"
cat > "$TMP/bin/git" <<'GIT'
#!/usr/bin/env bash
set -Eeuo pipefail
[[ "$1" == "-C" ]] || exit 90
repo="$2"
shift 2
case "$*" in
  "rev-parse HEAD")
    if [[ "$repo" == *"/third_party/iree" ]]; then
      echo "26083307b8753a11870b8caf590afea15c9429fa"
    else
      echo "fddfec1be6ceefbdb890079d957947dfa1fe0848"
    fi
    ;;
  "status --porcelain") ;;
  *) exit 91 ;;
esac
GIT
chmod +x "$TMP/bin/git"

cat > "$TMP/iree-install/bin/iree-compile" <<'COMPILER'
#!/usr/bin/env bash
set -Eeuo pipefail
if [[ "${1:-}" == "--version" ]]; then
  echo "iree-compile test stub"
  exit 0
fi
output=""
dump_dir=""
args=("$@")
for ((i=0; i<${#args[@]}; i++)); do
  case "${args[i]}" in
    -o) output="${args[i+1]}" ;;
    --iree-hal-dump-executable-files-to=*) dump_dir="${args[i]#*=}" ;;
  esac
done
[[ -n "$output" && -n "$dump_dir" ]] || exit 92
for required in \
  --iree-hal-target-backends=amd-aie \
  --iree-amdaie-target-device=npu1_4col \
  --iree-amdaie-device-hal=amdxdna; do
  found=NO
  for arg in "${args[@]}"; do [[ "$arg" == "$required" ]] && found=YES; done
  [[ "$found" == YES ]] || exit 93
done
mkdir -p "$dump_dir"
printf 'stub-vmfb\n' > "$output"
printf 'stub-executable\n' > "$dump_dir/executable.bin"
COMPILER
chmod +x "$TMP/iree-install/bin/iree-compile"

MODEL_DIR="$TMP/model"
MLIR="$MODEL_DIR/zero-command-v1.mlir"
MODEL="$MODEL_DIR/zero-command-v1.zmodel"
NORMALIZATION="$MODEL.norm.f32le"
METRICS="$MODEL.metrics.tsv"
CURVE="$MODEL.learning-curve.tsv"
INTEGRITY="$MODEL.integrity.tsv"
cat > "$MLIR" <<'MLIR'
// zero-feature-contract: zero-logmel-temporal-moments-v2
module {
  func.func @zero_command_classifier(%input: tensor<640xf32>) -> tensor<1xi32> {
    %result = tensor.from_elements %class : tensor<1xi32>
    return %result : tensor<1xi32>
  }
}
MLIR
printf 'ZEROZML2model bytes\n' > "$MODEL"
printf 'ZERONRM2normalization bytes\n' > "$NORMALIZATION"
printf 'metrics bytes\n' > "$METRICS"
printf 'learning curve bytes\n' > "$CURVE"

{
  printf 'artifact_or_sample_id\tsha256\n'
  printf 'model\t%s\n' "$(sha256sum "$MODEL" | awk '{print $1}')"
  printf 'normalization\t%s\n' "$(sha256sum "$NORMALIZATION" | awk '{print $1}')"
  printf 'mlir\t%s\n' "$(sha256sum "$MLIR" | awk '{print $1}')"
  printf 'metrics\t%s\n' "$(sha256sum "$METRICS" | awk '{print $1}')"
  printf 'learning_curve\t%s\n' "$(sha256sum "$CURVE" | awk '{print $1}')"
} > "$INTEGRITY"

export PATH="$TMP/bin:$PATH"
export IREE_AMD_AIE_ROOT="$TMP/iree-source"
export IREE_INSTALL_DIR="$TMP/iree-install"
export PEANO_INSTALL_DIR="$TMP/peano"
export ZERO_COMMAND_COMPILE_DIR="$TMP/compile-success"

OUTPUT="$(bash "$COMPILE_GATE" "$MLIR")"
grep -Fq 'ZERO_COMMAND_MODEL_COMPILE=PASS' <<< "$OUTPUT"
grep -Fq 'NPU_DISPATCH=NOT_RUN' <<< "$OUTPUT"
[[ -s "$TMP/compile-success/zero-command-v1.vmfb" ]]
[[ -s "$TMP/compile-success/SHA256SUMS" ]]

# Artifacts from the retired v1 feature extractor must never be compiled.
expect_legacy_rejection() {
  local name="$1" pattern="$2"
  rm -rf "$TMP/legacy-$name"
  cp -R "$MODEL_DIR" "$TMP/legacy-$name"
  case "$name" in
    mlir) sed -i '/zero-feature-contract/d' "$TMP/legacy-$name/zero-command-v1.mlir" ;;
    model) printf 'ZEROZML1model bytes\n' > "$TMP/legacy-$name/zero-command-v1.zmodel" ;;
    norm) printf 'ZERONRM1normalization bytes\n' > "$TMP/legacy-$name/zero-command-v1.zmodel.norm.f32le" ;;
  esac
  export ZERO_COMMAND_COMPILE_DIR="$TMP/legacy-compile-$name"
  if bash "$COMPILE_GATE" "$TMP/legacy-$name/zero-command-v1.mlir" > "$TMP/legacy-$name.log" 2>&1; then
    echo "compile gate accepted a legacy $name artifact" >&2
    exit 1
  fi
  grep -Fq "$pattern" "$TMP/legacy-$name.log"
  [[ ! -e "$TMP/legacy-compile-$name" ]] || { echo "compiler ran for legacy $name" >&2; exit 1; }
}
expect_legacy_rejection mlir 'was not exported under feature contract'
expect_legacy_rejection model 'legacy v1 model is incompatible'
expect_legacy_rejection norm 'legacy v1 normalization is incompatible'

# Tampering with a training artifact must fail before invoking the compiler.
printf 'ZEROZML2tampered model bytes\n' > "$MODEL"
export ZERO_COMMAND_COMPILE_DIR="$TMP/compile-tampered"
if bash "$COMPILE_GATE" "$MLIR" > "$TMP/tamper.log" 2>&1; then
  echo "compile gate accepted a tampered model artifact" >&2
  exit 1
fi
grep -Fq 'model artifact SHA-256 does not match' "$TMP/tamper.log"

# Symlinked model artifacts are rejected even when their target bytes match.
printf 'model bytes\\n' > "$MODEL_DIR/model-target"
rm -f "$MODEL"
ln -s model-target "$MODEL"
export ZERO_COMMAND_COMPILE_DIR="$TMP/compile-symlink"
if bash "$COMPILE_GATE" "$MLIR" > "$TMP/symlink.log" 2>&1; then
  echo "compile gate accepted a symlinked model artifact" >&2
  exit 1
fi
grep -Fq 'regular non-symlink file' "$TMP/symlink.log"

echo "PHOENIX_COMMAND_MODEL_COMPILE_GATE_TEST=PASS"
