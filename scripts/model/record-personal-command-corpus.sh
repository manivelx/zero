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
# Persist the session IDs before recording so rerunning this workflow resumes
# the same sessions instead of silently creating a second validation/test set.
SESSION_STATE="$DATASET_ROOT/.zero-recorder-session-state"
umask 077
if [[ -e "$SESSION_STATE" ]]; then
  [[ -f "$SESSION_STATE" && ! -L "$SESSION_STATE" ]] || { echo "Unsafe session-state file" >&2; exit 2; }
  # shellcheck disable=SC1090
  source "$SESSION_STATE"
  [[ "${STATE_SPEAKER_ID:-}" == "$SPEAKER_ID" && "${STATE_SAMPLES_PER_CLASS:-}" == "$SAMPLES_PER_CLASS" && "${STATE_TRAINING_SESSIONS:-}" == "$TRAINING_SESSIONS" ]] || {
    echo "Existing session state belongs to a different corpus configuration; do not overwrite it. Use a new dataset root for a new collection plan." >&2
    exit 2
  }
else
  STATE_TRAIN1="train-$STAMP"
  STATE_TRAIN2="train2-$STAMP"
  STATE_VALIDATION="validation-$STAMP"
  STATE_TEST="test-$STAMP"
  STATE_SPEAKER_ID="$SPEAKER_ID"
  STATE_SAMPLES_PER_CLASS="$SAMPLES_PER_CLASS"
  STATE_TRAINING_SESSIONS="$TRAINING_SESSIONS"
  STATE_TMP="$SESSION_STATE.tmp.$"
  {
    printf 'STATE_TRAIN1=%q\\n' "$STATE_TRAIN1"
    printf 'STATE_TRAIN2=%q\\n' "$STATE_TRAIN2"
    printf 'STATE_VALIDATION=%q\\n' "$STATE_VALIDATION"
    printf 'STATE_TEST=%q\\n' "$STATE_TEST"
    printf 'STATE_SPEAKER_ID=%q\\n' "$STATE_SPEAKER_ID"
    printf 'STATE_SAMPLES_PER_CLASS=%q\\n' "$STATE_SAMPLES_PER_CLASS"
    printf 'STATE_TRAINING_SESSIONS=%q\\n' "$STATE_TRAINING_SESSIONS"
  } > "$STATE_TMP"
  chmod 600 "$STATE_TMP"
  mv -n "$STATE_TMP" "$SESSION_STATE"
  [[ -f "$SESSION_STATE" ]] || { echo "Could not persist session state" >&2; exit 2; }
fi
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
echo "SESSION_STATE=$SESSION_STATE"
echo "SESSION_STATE_REUSED=YES"
echo "TOTAL_UTTERANCES=$(((TRAINING_SESSIONS + 2) * SAMPLES_PER_CLASS * 9))"
echo "The same speaker is recorded in separate sessions; training uses disjoint phrase sets and session-independent validation."
echo "No audio is uploaded. Only record your own voice or voices with explicit consent."

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "$STATE_TRAIN1" \
  --split train \
  --samples-per-class "$SAMPLES_PER_CLASS"

read -r -p "Training session 1 complete. Take a 5-10 minute break, then press Enter to continue: "

if [[ "$TRAINING_SESSIONS" -eq 2 ]]; then
  "$RECORDER" \
    --dataset-root "$DATASET_ROOT" \
    --speaker-id "$SPEAKER_ID" \
    --session-id "$STATE_TRAIN2" \
    --split train \
    --samples-per-class "$SAMPLES_PER_CLASS" \
    --prompt-offset 10
  read -r -p "Training session 2 complete. Take a 5-10 minute break, then press Enter to continue: "
fi

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "$STATE_VALIDATION" \
  --split validation \
  --samples-per-class "$SAMPLES_PER_CLASS" \
  --prompt-offset 20

read -r -p "Validation session complete. Take a 5-10 minute break, then press Enter to continue: "

"$RECORDER" \
  --dataset-root "$DATASET_ROOT" \
  --speaker-id "$SPEAKER_ID" \
  --session-id "$STATE_TEST" \
  --split test \
  --samples-per-class "$SAMPLES_PER_CLASS"

echo "ZERO_PERSONAL_CORPUS=PASS"
echo "MANIFEST=$DATASET_ROOT/manifest.tsv"
echo "NEXT=bash scripts/model/build-zero-command-model.sh $DATASET_ROOT $DATASET_ROOT/manifest.tsv 100 20261205 session-independent"
