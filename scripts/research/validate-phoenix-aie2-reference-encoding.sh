#!/usr/bin/env bash
# Read-only compiler-reference probe for a tiny AIE2 instruction subset.
# Creates only a timestamped report under Downloads and temporary files.
set -uo pipefail

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT="$OUT_DIR/zero-phoenix-aie2-reference-encoding-$STAMP.log"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zero-aie2-reference.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

exec > >(tee "$REPORT") 2>&1

echo "ZERO Phoenix AIE2 reference-encoding probe"
echo "Started: $(date --iso-8601=seconds)"
echo "Repository: $(git -C "$(dirname "$0")/../.." rev-parse --show-toplevel 2>/dev/null || true)"
echo "Lab: $LAB"
echo "Reference source: Xilinx/llvm-aie@92ac8eebf63aef08ef055b0a309cba7dbf4a8a64"
echo "Scope: scalar ADD, vector VADD.16 and dense integer VMAC only"
echo "Hardware access: NONE"

resolve_tool() {
  local override="$1"
  local name="$2"
  local found=""
  if [[ -n "$override" && -x "$override" ]]; then
    found="$override"
  elif command -v "$name" >/dev/null 2>&1; then
    found="$(command -v "$name")"
  elif [[ -d "$LAB" ]]; then
    found="$(find "$LAB" -type f -name "$name" -perm /111 -print -quit 2>/dev/null || true)"
  fi
  if [[ -n "$found" ]]; then
    readlink -f "$found" 2>/dev/null || printf '%s' "$found"
  fi
}

LLVM_MC="$(resolve_tool "${ZERO_AIE2_LLVM_MC:-}" llvm-mc)"
LLVM_OBJDUMP="$(resolve_tool "${ZERO_AIE2_LLVM_OBJDUMP:-}" llvm-objdump)"

echo
echo "===== TOOL DISCOVERY ====="
echo "LLVM_MC=${LLVM_MC:-NOT_FOUND}"
echo "LLVM_OBJDUMP=${LLVM_OBJDUMP:-NOT_FOUND}"

if [[ -z "$LLVM_MC" || -z "$LLVM_OBJDUMP" ]]; then
  echo "RESULT=BLOCKED_TOOL_NOT_FOUND"
  echo "Set ZERO_AIE2_LLVM_MC and ZERO_AIE2_LLVM_OBJDUMP to executable paths if the tools are outside PATH and the lab."
  echo "Report: $REPORT"
  echo "Exit: 2"
  exit 2
fi

for tool in "$LLVM_MC" "$LLVM_OBJDUMP"; do
  echo
  echo "--- TOOL: $tool ---"
  stat -c 'size=%s bytes mode=%a mtime=%y' "$tool" 2>&1 || true
  sha256sum "$tool" 2>&1 || true
  file "$tool" 2>&1 || true
  readelf -n "$tool" 2>&1 | grep -E 'Build ID|Displaying notes' || true
  "$tool" --version 2>&1 | head -n 6 || true
done

ASM="$TMP/aie2-reference.s"
OBJ="$TMP/aie2-reference.o"
DIS="$TMP/aie2-reference.dis"
cat >"$ASM" <<'ASM'
.text
add r5, r3, r2
vadd.16 x4, x5, x6
vmac cm5, cm6, x4, x5, r9
ASM

echo
echo "===== ASSEMBLY FIXTURE ====="
cat "$ASM"
sha256sum "$ASM"

echo
echo "===== LLVM MC OBJECT ASSEMBLY ====="
if "$LLVM_MC" -triple=aie2 -filetype=obj -o "$OBJ" "$ASM"; then
  echo "ASSEMBLY_EXIT=0"
else
  rc=$?
  echo "ASSEMBLY_EXIT=$rc"
  echo "RESULT=BLOCKED_ASSEMBLER_REJECTED_FIXTURE"
  echo "Report: $REPORT"
  echo "Exit: $rc"
  exit "$rc"
fi

echo
echo "===== OBJECT IDENTITY ====="
stat -c 'size=%s bytes' "$OBJ" 2>&1 || true
sha256sum "$OBJ" 2>&1 || true
file "$OBJ" 2>&1 || true
readelf -h "$OBJ" 2>&1 || true
readelf -S "$OBJ" 2>&1 || true

echo
echo "===== AIE2 DISASSEMBLY / ENCODED BYTES ====="
if "$LLVM_OBJDUMP" --triple=aie2 -dr --no-print-imm-hex "$OBJ" >"$DIS" 2>&1; then
  cat "$DIS"
else
  rc=$?
  cat "$DIS"
  echo "DISASSEMBLY_EXIT=$rc"
  echo "RESULT=BLOCKED_DISASSEMBLER_FAILED"
  echo "Report: $REPORT"
  echo "Exit: $rc"
  exit "$rc"
fi

NORMALIZED="$(tr '[:upper:]' '[:lower:]' <"$DIS")"
MATCH_FAIL=0
check_expected() {
  local name="$1"
  local bytes="$2"
  local mnemonic="$3"
  if grep -Fq "$bytes" <<<"$NORMALIZED" && grep -Fq "$mnemonic" <<<"$NORMALIZED"; then
    echo "$name=PASS"
  else
    echo "$name=MISMATCH"
    MATCH_FAIL=1
  fi
}

echo
echo "===== PINNED PUBLIC-SOURCE GOLDEN BYTE COMPARISON ====="
check_expected "SCALAR_ADD_r5_r3_r2" "99 20 ca 10" "add r5, r3, r2"
check_expected "VECTOR_VADD16_x4_x5_x6" "39 2b 00 1a" "vadd.16 x4, x5, x6"
check_expected "DENSE_VMAC_cm5_cm6_x4_x5_r9" "09 54 11 4b" "vmac cm5, cm6, x4, x5, r9"

echo
echo "===== SCOPE AND SAFETY ====="
echo "This is an offline compiler-reference test, not a ZERO production encoder."
echo "It does not access /dev/accel, issue ioctls, load firmware, create BO/HWCTX, submit commands or run inference."
echo "No lab artifact, source checkout, compiler installation or system configuration was modified."
echo "Temporary files were created under $TMP and are removed on exit."
if [[ "$MATCH_FAIL" -eq 0 ]]; then
  echo "RESULT=PASS_REFERENCE_BYTES_MATCH"
else
  echo "RESULT=REFERENCE_BYTES_MISMATCH_REVIEW_REQUIRED"
fi
echo "Finished: $(date --iso-8601=seconds)"
echo "Report: $REPORT"
echo "Exit: $MATCH_FAIL"
exit "$MATCH_FAIL"
