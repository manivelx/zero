#!/usr/bin/env bash
# Host-only parser/comparator for the compiler-produced Phoenix CDO fixture.
# Reads the four BIF-ordered CDO inputs and the extracted merged CDO partition.
# Writes a complete report under ~/Downloads/zero-diagnostics by default.
# Never opens an NPU device or performs driver/firmware/BO/HWCTX operations.

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || {
    printf 'ERROR: run this script from inside the ZERO repository.\n' >&2
    exit 2
}
cd "$ROOT"

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
DUMP="$LAB/output-compile/dumped-executables"
OUTPUT="${ZERO_CDO_MERGED_OUTPUT:-$LAB/pdi-partition-dump/aie_image.0.0.bin}"
INPUTS=(
    "$DUMP/aie_cdo_elfs.bin"
    "$DUMP/aie_cdo_init.bin"
    "$DUMP/aie_cdo_switches.bin"
    "$DUMP/aie_cdo_enable.bin"
)
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT="$OUT_DIR/zero-phoenix-cdo-fixture-comparison-$STAMP.log"

{
    echo "ZERO Phoenix CDO fixture parser/comparator"
    echo "Started: $(date --iso-8601=seconds)"
    echo "Repository: $ROOT"
    echo "HEAD: $(git rev-parse HEAD)"
    echo "Branch: $(git branch --show-current)"
    echo "Lab: $LAB"
    echo "Merged output: $OUTPUT"
    echo
    echo "===== BIF input order ====="
    printf '%s\n' "${INPUTS[@]}"
    echo
    echo "===== Input/output file identity ====="
    for path in "${INPUTS[@]}" "$OUTPUT"; do
        if [[ ! -f "$path" ]]; then
            echo "MISSING: $path"
            exit 2
        fi
        stat --printf='size=%s bytes mtime=%y inode=%i %n\n' "$path"
        sha256sum "$path"
    done
    echo
    echo "===== Rust CDO parser and semantic comparison ====="
    cargo run --locked -p zero-phoenix-artifact --bin zero-cdo-inspect -- "$OUTPUT" "${INPUTS[@]}"
    status=$?
    echo
    echo "Inspector exit: $status"
    echo "Hardware access: NONE"
    echo "No device node, ioctl, firmware, BO/HWCTX, command submission or inference was used."
    echo "Finished: $(date --iso-8601=seconds)"
    exit "$status"
} 2>&1 | tee "$REPORT"

status=${PIPESTATUS[0]}
printf '\nReport: %s\nExit: %s\n' "$REPORT" "$status"
exit "$status"
