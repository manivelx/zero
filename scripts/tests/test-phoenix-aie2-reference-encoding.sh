#!/usr/bin/env bash
# Synthetic regression test for the AIE2 reference-encoding probe.
# Uses fake LLVM tools; never executes an NPU or requires LLVM-AIE installed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zero-aie2-reference-test.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
BIN="$TMP/bin"
OUT="$TMP/reports"
mkdir -p "$BIN" "$OUT"

cat >"$BIN/llvm-mc" <<'TOOL'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "LLVM version synthetic-aie2-reference-test"
  exit 0
fi
out=""
while (($#)); do
  if [[ "$1" == "-o" && $# -ge 2 ]]; then
    out="$2"
    shift 2
  else
    shift
  fi
done
[[ -n "$out" ]] || exit 2
printf 'synthetic AIE2 object fixture\n' >"$out"
TOOL

cat >"$BIN/llvm-objdump" <<'TOOL'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "LLVM objdump synthetic-aie2-reference-test"
  exit 0
fi
cat <<'DISASSEMBLY'
0: 99 20 ca 10 add r5, r3, r2
4: 39 2b 00 1a vadd.16 x4, x5, x6
8: 09 54 11 4b vmac cm5, cm6, x4, x5, r9
DISASSEMBLY
TOOL

chmod +x "$BIN/llvm-mc" "$BIN/llvm-objdump"

ZERO_AIE2_LLVM_MC="$BIN/llvm-mc" \
ZERO_AIE2_LLVM_OBJDUMP="$BIN/llvm-objdump" \
ZERO_DIAGNOSTICS_DIR="$OUT" \
  bash "$ROOT/scripts/research/validate-phoenix-aie2-reference-encoding.sh" >/dev/null

LOG="$(find "$OUT" -maxdepth 1 -type f -name 'zero-phoenix-aie2-reference-encoding-*.log' -print -quit)"
[[ -n "$LOG" && -f "$LOG" ]] || { echo "FAIL: reference probe report missing" >&2; exit 1; }

grep -Fq "SCALAR_ADD_r5_r3_r2=PASS" "$LOG" || { echo "FAIL: scalar ADD golden bytes not recognized" >&2; exit 1; }
grep -Fq "VECTOR_VADD16_x4_x5_x6=PASS" "$LOG" || { echo "FAIL: vector VADD golden bytes not recognized" >&2; exit 1; }
grep -Fq "DENSE_VMAC_cm5_cm6_x4_x5_r9=PASS" "$LOG" || { echo "FAIL: dense VMAC golden bytes not recognized" >&2; exit 1; }
grep -Fq "RESULT=PASS_REFERENCE_BYTES_MATCH" "$LOG" || { echo "FAIL: reference probe did not report PASS" >&2; exit 1; }
grep -Fq "Hardware access: NONE" "$LOG" || { echo "FAIL: hardware safety marker missing" >&2; exit 1; }

echo "PASS: scalar ADD, vector VADD.16 and dense VMAC reference bytes validated with synthetic LLVM tools"
