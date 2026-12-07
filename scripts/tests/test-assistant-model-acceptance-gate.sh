#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

VMFB="$TMP/model.vmfb"
NORMALIZATION="$TMP/model.norm.f32le"
RESULT="$TMP/evaluation-result.txt"
INTEGRITY="$TMP/training-integrity.tsv"
DATASET_MANIFEST="$TMP/dataset.tsv"
REPORT="$TMP/evaluation"
LAB="$TMP/lab"
mkdir -p "$REPORT" "$LAB/iree-install/lib" \
  "$LAB/source/third_party/iree/runtime/src" "$LAB/source/iree-build/runtime/src"
printf 'fixture-vmfb' > "$VMFB"
printf 'fixture-normalization' > "$NORMALIZATION"
printf 'fixture-predictions\n' > "$REPORT/npu-test-predictions.tsv"
printf 'fixture-dataset-manifest\n' > "$DATASET_MANIFEST"
printf 'artifact_or_sample_id\tsha256\nfixture\t%s\ndataset_manifest\t%s\n' \
  "$(printf fixture | sha256sum | awk '{print $1}')" \
  "$(sha256sum "$DATASET_MANIFEST" | awk '{print $1}')" > "$INTEGRITY"
INTEGRITY_SHA256="$(sha256sum "$INTEGRITY" | awk '{print $1}')"

VMFB_SHA256="$(sha256sum "$VMFB" | awk '{print $1}')"
NORMALIZATION_SHA256="$(sha256sum "$NORMALIZATION" | awk '{print $1}')"
MANIFEST_SHA256="$(sha256sum "$DATASET_MANIFEST" | awk '{print $1}')"
TEST_AUDIO_SET_SHA256="$(printf 'audio-set' | sha256sum | awk '{print $1}')"
cat > "$REPORT/evaluation.log" <<EOF
ZERO_PHOENIX_BATCH_EVAL=COMPLETE
INTEGRITY_SHA256=$INTEGRITY_SHA256
VMFB_SHA256=$VMFB_SHA256
NORMALIZATION_SHA256=$NORMALIZATION_SHA256
MANIFEST_SHA256=$MANIFEST_SHA256
MANIFEST=$DATASET_MANIFEST
TEST_AUDIO_SET_SHA256=$TEST_AUDIO_SET_SHA256
MODEL_ACCEPTANCE=NOT_CLAIMED
EOF
(
  cd "$REPORT"
  sha256sum npu-test-predictions.tsv evaluation.log > SHA256SUMS
)
PREDICTIONS_SHA256="$(sha256sum "$REPORT/npu-test-predictions.tsv" | awk '{print $1}')"
EVALUATION_LOG_SHA256="$(sha256sum "$REPORT/evaluation.log" | awk '{print $1}')"
cat > "$RESULT" <<EOF
ZERO_PHOENIX_BATCH_EVAL=COMPLETE
MODEL_ACCEPTANCE=NOT_CLAIMED
INTEGRITY_SHA256=$INTEGRITY_SHA256
INTEGRITY_FILE=$INTEGRITY
VMFB_SHA256=$VMFB_SHA256
NORMALIZATION_SHA256=$NORMALIZATION_SHA256
MANIFEST_SHA256=$MANIFEST_SHA256
TEST_AUDIO_SET_SHA256=$TEST_AUDIO_SET_SHA256
PREDICTIONS_SHA256=$PREDICTIONS_SHA256
EVALUATION_LOG_SHA256=$EVALUATION_LOG_SHA256
REPORT_DIR=$REPORT
EOF

set +e
LIVE_OUTPUT="$(ZERO_PHOENIX_LAB="$LAB" bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" --live 2>&1)"
LIVE_STATUS=$?
set -e
if [[ "$LIVE_STATUS" -eq 0 ]] || ! grep -Fq "Model quality acceptance has not been established" <<< "$LIVE_OUTPUT"; then
  printf '%s\n' "$LIVE_OUTPUT" >&2
  echo "live assistant launch did not fail closed for an unaccepted model" >&2
  exit 1
fi

mkdir -p "$TMP/bin"
cat > "$TMP/bin/cargo" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$@" > "$ZERO_TEST_CARGO_ARGS"
mkdir -p "$CARGO_TARGET_DIR/release"
cat > "$CARGO_TARGET_DIR/release/zero-assistant" <<'ASSISTANT'
#!/usr/bin/env bash
printf '%s\n' "$@" > "$ZERO_TEST_ASSISTANT_ARGS"
printf '%s' "${ZERO_LIVE_GATE_VERIFIED:-}" > "$ZERO_TEST_LIVE_GATE"
exit 0
ASSISTANT
chmod +x "$CARGO_TARGET_DIR/release/zero-assistant"
cat > "$CARGO_TARGET_DIR/release/zero-npu-worker" <<'WORKER'
#!/usr/bin/env bash
exit 0
WORKER
chmod +x "$CARGO_TARGET_DIR/release/zero-npu-worker"
exit 0
EOF
chmod +x "$TMP/bin/cargo"
ZERO_TEST_CARGO_ARGS="$TMP/cargo-args.txt"
ZERO_TEST_ASSISTANT_ARGS="$TMP/assistant-args.txt"
ZERO_TEST_LIVE_GATE="$TMP/live-gate.txt"
export ZERO_TEST_CARGO_ARGS ZERO_TEST_ASSISTANT_ARGS ZERO_TEST_LIVE_GATE
DRY_OUTPUT="$(PATH="$TMP/bin:$PATH" ZERO_PHOENIX_LAB="$LAB" CARGO_TARGET_DIR="$TMP/cargo-target" bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" --dry-run 2>&1)"
grep -Fq "EXECUTION_MODE=DRY_RUN" <<< "$DRY_OUTPUT"
grep -Fxq -- "--dry-run" "$ZERO_TEST_ASSISTANT_ARGS"
[[ ! -s "$ZERO_TEST_LIVE_GATE" ]]
grep -Fxq -- "zero-npu-worker" "$ZERO_TEST_CARGO_ARGS"

# The launcher also defaults to dry-run even when no mode is specified.
DEFAULT_OUTPUT="$(PATH="$TMP/bin:$PATH" ZERO_PHOENIX_LAB="$LAB" CARGO_TARGET_DIR="$TMP/cargo-target" bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" 2>&1)"
grep -Fq "EXECUTION_MODE=DRY_RUN" <<< "$DEFAULT_OUTPUT"
grep -Fxq -- "--dry-run" "$ZERO_TEST_ASSISTANT_ARGS"

# A model accepted in both the result record and evidence log may enter live mode.
sed -i 's/^MODEL_ACCEPTANCE=NOT_CLAIMED$/MODEL_ACCEPTANCE=PASS/' "$REPORT/evaluation.log"
(
  cd "$REPORT"
  sha256sum npu-test-predictions.tsv evaluation.log > SHA256SUMS
)
EVALUATION_LOG_SHA256="$(sha256sum "$REPORT/evaluation.log" | awk '{print $1}')"
sed -i 's/^MODEL_ACCEPTANCE=NOT_CLAIMED$/MODEL_ACCEPTANCE=PASS/' "$RESULT"
sed -i "s/^EVALUATION_LOG_SHA256=.*/EVALUATION_LOG_SHA256=$EVALUATION_LOG_SHA256/" "$RESULT"
LIVE_ACCEPTED_OUTPUT="$(PATH="$TMP/bin:$PATH" ZERO_PHOENIX_LAB="$LAB" CARGO_TARGET_DIR="$TMP/cargo-target" bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" --live 2>&1)"
grep -Fq "EXECUTION_MODE=LIVE" <<< "$LIVE_ACCEPTED_OUTPUT"
grep -Fxq -- "--live" "$ZERO_TEST_ASSISTANT_ARGS"
grep -Fxq "1" "$ZERO_TEST_LIVE_GATE"

printf 'tampered-dataset-manifest\n' >> "$DATASET_MANIFEST"
set +e
TAMPER_OUTPUT="$(PATH="$TMP/bin:$PATH" ZERO_PHOENIX_LAB="$LAB" CARGO_TARGET_DIR="$TMP/cargo-target" bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" --dry-run 2>&1)"
TAMPER_STATUS=$?
set -e
if [[ "$TAMPER_STATUS" -eq 0 ]] || ! grep -Fq "Dataset manifest does not match the integrity-verified training corpus" <<< "$TAMPER_OUTPUT"; then
  printf '%s\n' "$TAMPER_OUTPUT" >&2
  echo "assistant launch accepted a modified dataset manifest" >&2
  exit 1
fi

echo "ZERO_ASSISTANT_MODEL_ACCEPTANCE_GATE=PASS"
