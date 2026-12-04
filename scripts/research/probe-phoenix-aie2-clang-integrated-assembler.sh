#!/usr/bin/env bash
# Probe the existing Peano LLVM-AIE clang integrated assembler.
# This is a research-only, offline compile of three fixed AIE2 instructions.
set -uo pipefail

ROOT="$(git -C "$(dirname "$0")/../.." rev-parse --show-toplevel 2>/dev/null || true)"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
CLANG="${ZERO_AIE2_CLANG:-$LAB/peano/llvm-aie/bin/clang}"
OBJDUMP="${ZERO_AIE2_LLVM_OBJDUMP:-$LAB/peano/llvm-aie/bin/llvm-objdump}"
TRIPLE="${ZERO_AIE2_TRIPLE:-aie2-none-unknown-elf}"
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT="$OUT_DIR/zero-phoenix-aie2-clang-assembler-$STAMP.log"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zero-aie2-clang-probe.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
exec > >(tee "$REPORT") 2>&1

echo "ZERO Phoenix AIE2 integrated-assembler probe"
echo "Started: $(date --iso-8601=seconds)"
echo "Repository: $ROOT"
echo "Lab: $LAB"
echo "Target triple: $TRIPLE"
echo "Hardware access: NONE"
echo "Production dependency: NONE"

for tool in "$CLANG" "$OBJDUMP"; do
  if [[ ! -x "$tool" ]]; then
    echo "MISSING_TOOL=$tool"
    echo "RESULT=BLOCKED_TOOL_NOT_FOUND"
    echo "Report: $REPORT"
    exit 2
  fi
  echo
  echo "--- TOOL: $tool ---"
  readlink -f "$tool" || true
  sha256sum "$tool" || true
  readelf -n "$tool" 2>/dev/null | grep -E 'Build ID' || true
  "$tool" --version 2>&1 | head -n 8 || true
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
echo "===== CLANG INTEGRATED ASSEMBLER ====="
if "$CLANG" --target="$TRIPLE" -x assembler -c "$ASM" -o "$OBJ"; then
  echo "ASSEMBLY_EXIT=0"
else
  rc=$?
  echo "ASSEMBLY_EXIT=$rc"
  echo "RESULT=BLOCKED_CLANG_ASSEMBLER_REJECTED_FIXTURE"
  echo "Report: $REPORT"
  exit "$rc"
fi

echo
echo "===== OBJECT IDENTITY ====="
stat -c 'size=%s bytes' "$OBJ" || true
sha256sum "$OBJ" || true
file "$OBJ" || true
readelf -h "$OBJ" || true

echo
echo "===== AIE2 DISASSEMBLY ====="
if "$OBJDUMP" --triple=aie2 -dr "$OBJ" >"$DIS" 2>&1; then
  cat "$DIS"
else
  rc=$?
  cat "$DIS"
  echo "DISASSEMBLY_EXIT=$rc"
  echo "RESULT=BLOCKED_AIE2_DISASSEMBLY_FAILED"
  echo "Report: $REPORT"
  exit "$rc"
fi

echo
echo "===== REVIEW REQUIREMENTS ====="
echo "Confirm all three mnemonics and their raw 32-bit instruction bytes against the pinned LLVM-AIE BinaryOutput fixtures."
echo "This probe intentionally does not claim golden-byte parity from assembly success alone."
echo "No /dev/accel access, ioctl, firmware, BO/HWCTX, command submission or inference."
echo "No source checkout, lab artifact, compiler install or system configuration was modified."
echo "RESULT=ASSEMBLY_AND_DISASSEMBLY_AVAILABLE_REVIEW_BYTES"
echo "Finished: $(date --iso-8601=seconds)"
echo "Report: $REPORT"
