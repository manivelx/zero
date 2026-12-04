#!/usr/bin/env bash
# Synthetic regression test for the Peano clang integrated-assembler probe.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zero-aie2-clang-test.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
BIN="$TMP/bin"
OUT="$TMP/reports"
mkdir -p "$BIN" "$OUT"

cat >"$BIN/clang" <<'TOOL'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "clang version synthetic-aie2"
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
printf 'synthetic AIE2 object\n' >"$out"
TOOL

cat >"$BIN/llvm-objdump" <<'TOOL'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "LLVM objdump synthetic-aie2"
  exit 0
fi
printf '%s\n' \
  "synthetic AIE2 disassembly" \
  "       0: 99 20 ca 10   add r5, r3, r2" \
  "       4: 39 2b 00 1a   vadd.16 x4, x5, x6" \
  "       8: 09 54 11 4b   vmac cm5, cm6, x4, x5, r9"
TOOL

chmod +x "$BIN/clang" "$BIN/llvm-objdump"
ZERO_AIE2_CLANG="$BIN/clang" \
ZERO_AIE2_LLVM_OBJDUMP="$BIN/llvm-objdump" \
ZERO_DIAGNOSTICS_DIR="$OUT" \
  bash "$ROOT/scripts/research/probe-phoenix-aie2-clang-integrated-assembler.sh" >/dev/null

LOG="$(find "$OUT" -type f -name 'zero-phoenix-aie2-clang-assembler-*.log' -print -quit)"
[[ -n "$LOG" ]]
grep -Fq "ASSEMBLY_EXIT=0" "$LOG"
grep -Fq "synthetic AIE2 disassembly" "$LOG"
grep -Fq "GOLDEN_PASS=ADD 99 20 ca 10" "$LOG"
grep -Fq "GOLDEN_PASS=VADD.16 39 2b 00 1a" "$LOG"
grep -Fq "GOLDEN_PASS=VMAC 09 54 11 4b" "$LOG"
grep -Fq "RESULT=ASSEMBLY_DISASSEMBLY_AND_3_OF_3_GOLDEN_BYTES_PASS" "$LOG"
grep -Fq "Hardware access: NONE" "$LOG"
echo "PASS: synthetic clang integrated-assembler golden-byte regression"
