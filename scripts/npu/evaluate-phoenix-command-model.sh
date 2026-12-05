#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -ne 6 ]]; then
  echo "Usage: $0 <model.vmfb> <model.norm.f32le> <integrity.tsv> <integrity-sha256> <dataset-root> <manifest.tsv>" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
VMFB="$(realpath "$1")"
NORMALIZATION="$(realpath "$2")"
INTEGRITY="$(realpath "$3")"
INTEGRITY_SHA256="$4"
DATASET_ROOT="$(realpath "$5")"
MANIFEST="$(realpath "$6")"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
LIB_DIR="$LAB/iree-install/lib"
INCLUDE_DIRS="$LAB/source/third_party/iree/runtime/src:$LAB/source/iree-build/runtime/src"
REPORT="$HOME/Downloads/zero-phoenix-command-eval-$(date -u +%Y%m%d-%H%M%S)"
mkdir -p "$REPORT"

[[ -s "$VMFB" && -s "$NORMALIZATION" && -s "$INTEGRITY" ]] || { echo "Missing model, normalization or integrity artifact" >&2; exit 2; }
[[ "$INTEGRITY_SHA256" =~ ^[0-9a-f]{64}$ ]] || { echo "Invalid integrity manifest SHA-256" >&2; exit 2; }
[[ "$(sha256sum "$INTEGRITY" | awk '{print $1}')" == "$INTEGRITY_SHA256" ]] || { echo "Training integrity manifest hash mismatch" >&2; exit 2; }
[[ -d "$DATASET_ROOT" && -s "$MANIFEST" ]] || { echo "Missing dataset root or manifest" >&2; exit 2; }
[[ -d "$LIB_DIR" && -d "${INCLUDE_DIRS%%:*}" ]] || { echo "Missing pinned IREE runtime or headers" >&2; exit 2; }

export ZERO_IREE_INCLUDE_DIRS="$INCLUDE_DIRS"
export ZERO_IREE_LIB_DIR="$LIB_DIR"
export LD_LIBRARY_PATH="$LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer"
cd "$ROOT"

{
  echo "ZERO_PHOENIX_BATCH_EVAL=START"
  echo "VMFB=$VMFB"
  echo "NORMALIZATION=$NORMALIZATION"
  echo "INTEGRITY=$INTEGRITY"
  echo "INTEGRITY_SHA256=$INTEGRITY_SHA256"
  echo "DATASET_ROOT=$DATASET_ROOT"
  echo "MANIFEST=$MANIFEST"
  echo "ENTRY_POINT=module.zero_command_classifier"
  echo "OUTPUT_SHAPE=[1]i32"
} | tee "$REPORT/run.log"

cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml \
  --features native-iree --bin zero-evaluate-phoenix -- \
  --vmfb "$VMFB" \
  --normalization "$NORMALIZATION" \
  --integrity "$INTEGRITY" \
  --integrity-sha256 "$INTEGRITY_SHA256" \
  --dataset-root "$DATASET_ROOT" \
  --manifest "$MANIFEST" \
  --output "$REPORT/npu-test-predictions.tsv" 2>&1 | tee "$REPORT/evaluation.log"

grep -Fq "ZERO_PHOENIX_BATCH_EVAL=COMPLETE" "$REPORT/evaluation.log"
INTEGRITY_SHA256_RESULT="$(awk -F= '/^INTEGRITY_SHA256=/{value=$2} END{print value}' "$REPORT/evaluation.log")"
VMFB_SHA256="$(awk -F= '/^VMFB_SHA256=/{value=$2} END{print value}' "$REPORT/evaluation.log")"
NORMALIZATION_SHA256="$(awk -F= '/^NORMALIZATION_SHA256=/{value=$2} END{print value}' "$REPORT/evaluation.log")"
MANIFEST_SHA256="$(awk -F= '/^MANIFEST_SHA256=/{value=$2} END{print value}' "$REPORT/evaluation.log")"
TEST_AUDIO_SET_SHA256="$(awk -F= '/^TEST_AUDIO_SET_SHA256=/{value=$2} END{print value}' "$REPORT/evaluation.log")"
for digest in "$INTEGRITY_SHA256_RESULT" "$VMFB_SHA256" "$NORMALIZATION_SHA256" "$MANIFEST_SHA256" "$TEST_AUDIO_SET_SHA256"; do
  [[ "$digest" =~ ^[0-9a-f]{64}$ ]] || { echo "Evaluation did not emit complete artifact hashes" >&2; exit 3; }
done
(
  cd "$REPORT"
  sha256sum npu-test-predictions.tsv evaluation.log > SHA256SUMS
)
PREDICTIONS_SHA256="$(sha256sum "$REPORT/npu-test-predictions.tsv" | awk '{print $1}')"
EVALUATION_LOG_SHA256="$(sha256sum "$REPORT/evaluation.log" | awk '{print $1}')"
{
  echo "ZERO_PHOENIX_BATCH_EVAL=COMPLETE"
  echo "INTEGRITY_SHA256=$INTEGRITY_SHA256_RESULT"
  echo "INTEGRITY_FILE=$INTEGRITY"
  echo "VMFB_SHA256=$VMFB_SHA256"
  echo "NORMALIZATION_SHA256=$NORMALIZATION_SHA256"
  echo "MANIFEST_SHA256=$MANIFEST_SHA256"
  echo "TEST_AUDIO_SET_SHA256=$TEST_AUDIO_SET_SHA256"
  echo "PREDICTIONS_SHA256=$PREDICTIONS_SHA256"
  echo "EVALUATION_LOG_SHA256=$EVALUATION_LOG_SHA256"
  grep -E '^(NPU_TEST_SAMPLE_COUNT|NPU_TEST_ACCURACY|NPU_FALSE_ACCEPT_RATE|NPU_FALSE_REJECT_RATE|NPU_DISPATCH_LATENCY_)=' "$REPORT/evaluation.log"
  echo "MODEL_ACCEPTANCE=NOT_CLAIMED"
  echo "REPORT_DIR=$REPORT"
} | tee "$REPORT/RESULT.txt"
