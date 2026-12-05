#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C

if [[ $# -lt 1 || $# -gt 4 ]]; then
  echo "Usage: $0 <dataset-root> [speaker-id=owner-01] [samples-per-class=10] [training-sessions=2]" >&2
  exit 2
fi

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
DATASET_ROOT="$(realpath -m "$1")"
SPEAKER_ID="${2:-owner-01}"
SAMPLES_PER_CLASS="${3:-10}"
TRAINING_SESSIONS="${4:-2}"
[[ "$SAMPLES_PER_CLASS" =~ ^([1-9]|10)$ ]] || { echo "Samples per class must be 1..10" >&2; exit 2; }
[[ "$TRAINING_SESSIONS" =~ ^[12]$ ]] || { echo "Training sessions must be 1 or 2" >&2; exit 2; }
STAMP="$(date -u +%Y%m%d-%H%M%S)"
CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer"
export CARGO_TARGET_DIR
cd "$ROOT"

mkdir -p "$DATASET_ROOT"
cargo build --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands
RECORDER="$CARGO_TARGET_DIR/release/zero-record-commands"
[[ -x "$RECORDER" ]] || { echo "Recorder binary was not built" >&2; exit 1; }

echo "ZERO_PERSONAL_CORPUS=START"
echo "DATASET_ROOT=$DATASET_ROOT"
echo "SPEAKER_ID=$SPEAKER_ID"
echo "SAMPLES_PER_CLASS=$SAMPLES_PER_CLASS"
echo "TRAINING_SESSIONS=$TRAINING_SESSIONS"
echo "TOTAL_UTTERANCES=$(((TRAINING_SESSIONS + 2) * SAMPLES_PER_CLASS * 9))"
echo "The same speaker is recorded in separate sessions; training uses disjoint phrase sets and session-independent validation."
echo "No audio is uploaded. Only record your own voice or voices with explicit consent."

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "train-$STAMP" \
  --split train \
  --samples-per-class "$SAMPLES_PER_CLASS"

read -r -p "Training session 1 complete. Take a 5-10 minute break, then press Enter to continue: "

if [[ "$TRAINING_SESSIONS" -eq 2 ]]; then
  "$RECORDER" \
    --dataset-root "$DATASET_ROOT" \
    --speaker-id "$SPEAKER_ID" \
    --session-id "train2-$STAMP" \
    --split train \
    --samples-per-class "$SAMPLES_PER_CLASS" \
    --prompt-offset 10
  read -r -p "Training session 2 complete. Take a 5-10 minute break, then press Enter to continue: "
fi

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "validation-$STAMP" \
  --split validation \
  --samples-per-class "$SAMPLES_PER_CLASS" \
  --prompt-offset 20

read -r -p "Validation session complete. Take a 5-10 minute break, then press Enter to continue: "

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "test-$STAMP" \
  --split test \
  --samples-per-class "$SAMPLES_PER_CLASS"

echo "ZERO_PERSONAL_CORPUS=PASS"
echo "MANIFEST=$DATASET_ROOT/manifest.tsv"
echo "NEXT=bash scripts/model/build-zero-command-model.sh $DATASET_ROOT $DATASET_ROOT/manifest.tsv 100 20261205 session-independent"
