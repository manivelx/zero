#!/usr/bin/env bash
# Host-only owner validation for ZERO's bounded AIE2 ELF32 writer.
set -Eeuo pipefail

ROOT="$(git -C "$(dirname "$0")/../.." rev-parse --show-toplevel)"
LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
OBJDUMP="${ZERO_AIE2_LLVM_OBJDUMP:-$LAB/peano/llvm-aie/bin/llvm-objdump}"
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT="$OUT_DIR/zero-aie2-elf-writer-$STAMP.log"
ELF="$OUT_DIR/zero-aie2-demo-$STAMP.elf"
exec > >(tee "$REPORT") 2>&1

echo "ZERO AIE2 ELF32 writer validation"
echo "Started: $(date --iso-8601=seconds)"
echo "Repository: $ROOT"
echo "ELF output: $ELF"
echo "LLVM-AIE objdump: $OBJDUMP"
echo "Hardware access: NONE"

if [[ ! -x "$OBJDUMP" ]]; then
  echo "MISSING_TOOL=$OBJDUMP"
  echo "RESULT=BLOCKED_AIE2_OBJDUMP_NOT_FOUND"
  echo "Report: $REPORT"
  exit 2
fi

cd "$ROOT"

echo
echo "===== FORMAT ====="
cargo fmt --all -- --check

echo
echo "===== FOCUSED TESTS ====="
cargo test --locked -p zero-aie-elf -p zero-aie2-encode

echo
echo "===== CLIPPY ====="
cargo clippy --locked -p zero-aie-elf -p zero-aie2-encode --all-targets --all-features -- -D warnings

echo
echo "===== BUILD DEMO ELF ====="
cargo run --locked -p zero-aie-elf --example build-aie2-demo -- "$ELF"
stat -c 'size=%s bytes' "$ELF"
sha256sum "$ELF"
file "$ELF"

echo
echo "===== ELF STRUCTURE ====="
readelf -h -l -S "$ELF"

echo
echo "===== LLVM-AIE DISASSEMBLY ====="
DIS="$OUT_DIR/zero-aie2-demo-$STAMP.dis"
"$OBJDUMP" --triple=aie2 -dr "$ELF" | tee "$DIS"

echo
echo "===== SIX INSTRUCTION GOLDEN-BYTE CHECK ====="
for bytes in \
  "99 20 ca 10" \
  "39 2b 00 1a" \
  "09 54 11 4b" \
  "d9 0d 80 02" \
  "19 d8 80 3a" \
  "d9 8c 10 0a"; do
  if grep -Fq "$bytes" "$DIS"; then
    echo "GOLDEN_PASS=$bytes"
  else
    echo "GOLDEN_FAIL=$bytes"
    echo "RESULT=ELF_DISASSEMBLY_GOLDEN_BYTE_MISMATCH"
    echo "Report: $REPORT"
    exit 3
  fi
done

echo
echo "RESULT=ELF32_BUILD_PARSE_AND_6_GOLDEN_BYTES_PASS"
echo "This proves host-side ELF serialization and disassembly only."
echo "It does not prove Phoenix tile-loader acceptance, command execution, DMA or inference."
echo "No /dev/accel access, ioctl, firmware, BO/HWCTX, command submission or inference."
echo "Finished: $(date --iso-8601=seconds)"
echo "ELF: $ELF"
echo "Disassembly: $DIS"
echo "Report: $REPORT"
