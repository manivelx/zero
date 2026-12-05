#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

VMFB="$TMP/model.vmfb"
NORMALIZATION="$TMP/model.norm.f32le"
RESULT="$TMP/evaluation-result.txt"
printf 'fixture-vmfb' > "$VMFB"
printf 'fixture-normalization' > "$NORMALIZATION"
cat > "$RESULT" <<'EOF'
ZERO_PHOENIX_BATCH_EVAL=COMPLETE
MODEL_ACCEPTANCE=NOT_CLAIMED
EOF

set +e
OUTPUT="$(bash "$ROOT/scripts/model/run-zero-assistant.sh" "$VMFB" "$NORMALIZATION" "$RESULT" 2>&1)"
STATUS=$?
set -e

if [[ "$STATUS" -eq 0 ]]; then
  echo "assistant launch unexpectedly accepted a model without quality acceptance" >&2
  exit 1
fi
if ! grep -Fq "Model quality acceptance has not been established" <<< "$OUTPUT"; then
  printf '%s\n' "$OUTPUT" >&2
  echo "assistant launch did not fail at the model-quality gate" >&2
  exit 1
fi

echo "ZERO_ASSISTANT_MODEL_ACCEPTANCE_GATE=PASS"
