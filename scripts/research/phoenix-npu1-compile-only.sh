#!/usr/bin/env bash
# Research-only Phoenix/NPU1 artifact generation. Never runs device/runtime commands.
set -Eeuo pipefail

if [[ $# -ne 4 ]]; then
  echo "Usage: $0 <pinned-iree-amd-aie-source> <iree-install> <peano-install> <output-dir>" >&2
  exit 2
fi

SRC=$(realpath "$1")
IREE_INSTALL=$(realpath "$2")
PEANO=$(realpath "$3")
OUT=$(realpath -m "$4")

readonly IREE_AIE_SHA=fddfec1be6ceefbdb890079d957947dfa1fe0848
readonly IREE_SHA=26083307b8753a11870b8caf590afea15c9429fa
readonly LLVM_SHA=8be29edc20dfb19245ab8cf49669c80125ece4f5
readonly BOOTGEN_SHA=92e09bf37ea17d7b1f0e102a2548f27fb768651c
readonly AIE_RT_SHA=a6196ebd905ceaf92cabc2e594017fa11b9e4323
readonly MLIR_AIR_SHA=ca2448548d66d7e8e05bacb9e81e7df48a9ef729
readonly OPENSSL_SHA=0e04e101507df752500093ff4b04cce5a898abaa
readonly FLATCC_SHA=9362cd00f0007d8cbee7bff86e90fb4b6b227ff3
readonly GOOGLETEST_SHA=52204f78f94d7512df1f0f3bea1d47437a2c3a58
readonly BENCHMARK_SHA=192ef10025eb2c4cdd392bc502f0c852196baa48
readonly HIP_BUILD_DEPS_SHA=f7d58d4b1b82896458dd52aebc7328f88eaa5b16
readonly HSA_HEADERS_SHA=cc2b5f429de4d1cb2be96ed10e6f45246e408d0e
readonly MUSL_SHA=3f701faace7addc75d16dea8a6cd769fa5b3f260
readonly SPIRV_CROSS_SHA=7affe74d77f93a622bb5002789d5332d32e512ee
readonly TRACY_SHA=5479a42ef9346b64e6d1b860ae58aa8abdb0c7f6
readonly VULKAN_HEADERS_SHA=df60f0316899460eeaaefa06d2dd7e4e300c1604
readonly WEBGPU_HEADERS_SHA=fa1c6ab4927ef1fa5731907b42b62ea93119866c
readonly PEANO_VERSION='19.0.0.2025052701+31d2aa6e'

check_sha() {
  local path=$1 expected=$2 actual
  [[ -d "$path" ]] || { echo "Missing pinned submodule: $path" >&2; exit 1; }
  actual=$(git -C "$path" rev-parse HEAD)
  if [[ "$actual" != "$expected" ]]; then
    echo "Pinned revision mismatch: $path" >&2
    echo " expected: $expected" >&2
    echo " actual:   $actual" >&2
    exit 1
  fi
}

for p in "$SRC" "$IREE_INSTALL" "$PEANO"; do
  [[ -d "$p" ]] || { echo "Missing directory: $p" >&2; exit 1; }
done

check_sha "$SRC" "$IREE_AIE_SHA"
check_sha "$SRC/third_party/iree" "$IREE_SHA"
check_sha "$SRC/third_party/iree/third_party/llvm-project" "$LLVM_SHA"
check_sha "$SRC/third_party/bootgen" "$BOOTGEN_SHA"
check_sha "$SRC/third_party/aie-rt" "$AIE_RT_SHA"
check_sha "$SRC/third_party/mlir-air" "$MLIR_AIR_SHA"
check_sha "$SRC/third_party/openssl" "$OPENSSL_SHA"
check_sha "$SRC/third_party/iree/third_party/flatcc" "$FLATCC_SHA"
check_sha "$SRC/third_party/iree/third_party/googletest" "$GOOGLETEST_SHA"
check_sha "$SRC/third_party/iree/third_party/benchmark" "$BENCHMARK_SHA"
check_sha "$SRC/third_party/iree/third_party/hip-build-deps" "$HIP_BUILD_DEPS_SHA"
check_sha "$SRC/third_party/iree/third_party/hsa-runtime-headers" "$HSA_HEADERS_SHA"
check_sha "$SRC/third_party/iree/third_party/musl" "$MUSL_SHA"
check_sha "$SRC/third_party/iree/third_party/spirv_cross" "$SPIRV_CROSS_SHA"
check_sha "$SRC/third_party/iree/third_party/tracy" "$TRACY_SHA"
check_sha "$SRC/third_party/iree/third_party/vulkan_headers" "$VULKAN_HEADERS_SHA"
check_sha "$SRC/third_party/iree/third_party/webgpu-headers" "$WEBGPU_HEADERS_SHA"

[[ -x "$IREE_INSTALL/bin/iree-compile" ]] || { echo "Missing $IREE_INSTALL/bin/iree-compile" >&2; exit 1; }
for tool in opt llc clang llvm-readelf; do
  [[ -x "$PEANO/bin/$tool" ]] || { echo "Missing Peano tool: $PEANO/bin/$tool" >&2; exit 1; }
done

if ! grep -Rsl --include=METADATA "^Version: $PEANO_VERSION$" "$PEANO"/*dist-info 2>/dev/null | grep -q .; then
  echo "Peano package metadata does not report the pinned version $PEANO_VERSION" >&2
  exit 1
fi

python3 -c 'import yaml' || { echo "Python module PyYAML is required for the pinned MLIR generator" >&2; exit 1; }

mkdir -p "$OUT/dumped-executables"
OUT=$(realpath "$OUT")
exec > >(tee -a "$OUT/compile-only.log") 2>&1

printf 'ZERO Phoenix/NPU1 compile-only research run\n'
printf 'source=%s\niree_install=%s\npeano=%s\noutput=%s\n' "$SRC" "$IREE_INSTALL" "$PEANO" "$OUT"
printf 'source_sha=%s\niree_sha=%s\nllvm_sha=%s\nbootgen_sha=%s\naie_rt_sha=%s\nmlir_air_sha=%s\nopenssl_sha=%s\nflatcc_sha=%s\n' \
  "$IREE_AIE_SHA" "$IREE_SHA" "$LLVM_SHA" "$BOOTGEN_SHA" "$AIE_RT_SHA" "$MLIR_AIR_SHA" "$OPENSSL_SHA" "$FLATCC_SHA"
printf 'peano_version=%s\n' "$PEANO_VERSION"

GENERATOR="$SRC/build_tools/ci/generate_e2e_matmul_tests.py"
[[ -f "$GENERATOR" ]] || { echo "Missing pinned generator: $GENERATOR" >&2; exit 1; }

python3 "$GENERATOR" \
  --lhs_rhs_type=bf16 --acc_type=f32 \
  --m=64 --n=64 --k=64 \
  --dynamicity=static --accumulate=false \
  --output_matmuls_mlir="$OUT/phoenix_matmul.mlir" \
  --output_calls_mlir="$OUT/unused_calls.mlir"

COMPILE=(
  "$IREE_INSTALL/bin/iree-compile" "$OUT/phoenix_matmul.mlir"
  --iree-hal-target-backends=amd-aie
  --iree-amdaie-target-device=npu1_4col
  --iree-amdaie-lower-to-aie-pipeline=objectFifo
  --iree-amdaie-tile-pipeline=pack-peel
  --iree-amdaie-packet-flow-strategy=none
  "--iree-amd-aie-peano-install-dir=$PEANO"
  "--iree-amd-aie-install-dir=$IREE_INSTALL"
  --iree-amdaie-device-hal=amdxdna
  --iree-amdaie-enable-ukernels=none
  --iree-amd-aie-enable-chess=false
  --iree-amd-aie-enable-chess-for-ukernel=false
  "--iree-hal-dump-executable-files-to=$OUT/dumped-executables"
  --iree-hal-memoization=false
  --iree-hal-indirect-command-buffers=false
  --mlir-elide-resource-strings-if-larger=10
  --iree-amd-aie-show-invoked-commands
  -o "$OUT/phoenix_matmul.vmfb"
)

printf '\nCompile-only command (no runtime/test runner follows):\n'
printf ' %q' "${COMPILE[@]}"
printf '\n\n'
"${COMPILE[@]}"

printf '\nCompiler finished. No runtime/device command was invoked.\n'
printf '\nGenerated files and SHA-256:\n'
find "$OUT" -type f ! -name 'compile-only.log' -print0 | sort -z | xargs -0 -r sha256sum
printf '\nPDI candidates (if any):\n'
find "$OUT" -type f \( -iname '*.pdi' -o -iname '*.bin' -o -iname '*.cdo' -o -iname '*.elf' \) -printf '%p (%s bytes)\n' | sort
printf '\nReview compile-only.log and dumped-executables before treating any file as raw PDI.\n'
