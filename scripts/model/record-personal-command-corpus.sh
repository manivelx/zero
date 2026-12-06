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
umask 077
mkdir -p "$DATASET_ROOT"
# Persist exact session IDs before the first recording. A rerun reuses these
# IDs, allowing the Rust collector to resume rather than creating a new split.
SESSION_STATE="$DATASET_ROOT/.zero-recorder-session-state"
if [[ -e "$SESSION_STATE" ]]; then
  [[ -f "$SESSION_STATE" && ! -L "$SESSION_STATE" ]] || { echo "Unsafe session-state file" >&2; exit 2; }
  mapfile -t STATE_LINES < "$SESSION_STATE"
  [[ "${#STATE_LINES[@]}" -eq 7 ]] || { echo "Session-state file is malformed; preserve it and inspect manually." >&2; exit 2; }
  STATE_TRAIN1="${STATE_LINES[0]#train1=}"
  STATE_TRAIN2="${STATE_LINES[1]#train2=}"
  STATE_VALIDATION="${STATE_LINES[2]#validation=}"
  STATE_TEST="${STATE_LINES[3]#test=}"
  STATE_SPEAKER_ID="${STATE_LINES[4]#speaker=}"
  STATE_SAMPLES_PER_CLASS="${STATE_LINES[5]#samples_per_class=}"
  STATE_TRAINING_SESSIONS="${STATE_LINES[6]#training_sessions=}"
  [[ "${STATE_LINES[0]}" == train1=* && "${STATE_LINES[1]}" == train2=* && "${STATE_LINES[2]}" == validation=* && "${STATE_LINES[3]}" == test=* && "${STATE_LINES[4]}" == speaker=* && "${STATE_LINES[5]}" == samples_per_class=* && "${STATE_LINES[6]}" == training_sessions=* ]] || {
    echo "Session-state file has invalid keys; preserve it and inspect manually." >&2; exit 2;
  }
  [[ "$STATE_SPEAKER_ID" == "$SPEAKER_ID" && "$STATE_SAMPLES_PER_CLASS" == "$SAMPLES_PER_CLASS" && "$STATE_TRAINING_SESSIONS" == "$TRAINING_SESSIONS" ]] || {
    echo "Existing session state belongs to a different corpus configuration; do not overwrite it. Use a new dataset root for a new collection plan." >&2
    exit 2
  }
  SESSION_STATE_STATUS="REUSED"
else
  if [[ -s "$DATASET_ROOT/manifest.tsv" ]] && (( $(wc -l < "$DATASET_ROOT/manifest.tsv") > 1 )); then
    echo "The manifest already contains recordings but no session-state file exists. Refusing to create new sessions over an existing corpus. Resume manually with the exact existing --session-id, or use a new dataset root for a new collection." >&2
    exit 2
  fi
  STATE_TRAIN1="train-$STAMP"
  STATE_TRAIN2="train2-$STAMP"
  STATE_VALIDATION="validation-$STAMP"
  STATE_TEST="test-$STAMP"
  STATE_TMP="$SESSION_STATE.tmp.$$"
  if ! (
    set -o noclobber
    {
      printf 'train1=%s\n' "$STATE_TRAIN1"
      printf 'train2=%s\n' "$STATE_TRAIN2"
      printf 'validation=%s\n' "$STATE_VALIDATION"
      printf 'test=%s\n' "$STATE_TEST"
      printf 'speaker=%s\n' "$SPEAKER_ID"
      printf 'samples_per_class=%s\n' "$SAMPLES_PER_CLASS"
      printf 'training_sessions=%s\n' "$TRAINING_SESSIONS"
    } > "$STATE_TMP"
  ) 2>/dev/null; then
    echo "Could not safely create temporary session state." >&2
    exit 2
  fi
  chmod 600 "$STATE_TMP"
  if ! mv -n -- "$STATE_TMP" "$SESSION_STATE"; then
    rm -f -- "$STATE_TMP"
    echo "Could not persist session state." >&2
    exit 2
  fi
  if [[ -e "$STATE_TMP" ]]; then
    rm -f -- "$STATE_TMP"
    echo "Session state was created concurrently; rerun to load the saved IDs." >&2
    exit 2
  fi
  SESSION_STATE_STATUS="CREATED"
fi
CARGO_TARGET_DIR="$ROOT/target/zero-model-trainer"
export CARGO_TARGET_DIR
cd "$ROOT"

cargo build --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-record-commands
RECORDER="$CARGO_TARGET_DIR/release/zero-record-commands"
[[ -x "$RECORDER" ]] || { echo "Recorder binary was not built" >&2; exit 1; }

echo "ZERO_PERSONAL_CORPUS=START"
echo "DATASET_ROOT=$DATASET_ROOT"
echo "SPEAKER_ID=$SPEAKER_ID"
echo "SAMPLES_PER_CLASS=$SAMPLES_PER_CLASS"
echo "TRAINING_SESSIONS=$TRAINING_SESSIONS"
echo "SESSION_STATE=$SESSION_STATE"
echo "SESSION_STATE_STATUS=$SESSION_STATE_STATUS"
echo "TRAIN1_SESSION_ID=$STATE_TRAIN1"
echo "TRAIN2_SESSION_ID=$STATE_TRAIN2"
echo "VALIDATION_SESSION_ID=$STATE_VALIDATION"
echo "TEST_SESSION_ID=$STATE_TEST"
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
