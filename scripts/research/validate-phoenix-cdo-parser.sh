#!/usr/bin/env bash
# Host-only validation for ZERO's Phoenix CDO v2 parser/comparator.
# Writes a complete report under ~/Downloads/zero-diagnostics by default.
# No NPU device, driver, firmware, ioctl, BO/HWCTX, or command submission access.

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || {
    printf 'ERROR: run this script from inside the ZERO repository.\n' >&2
    exit 2
}
cd "$ROOT"

OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
REPORT="$OUT_DIR/zero-phoenix-cdo-parser-validation-$STAMP.log"
: > "$REPORT"

overall=0
declare -a RESULTS=()

log() {
    printf '%s\n' "$*" | tee -a "$REPORT"
}

run_check() {
    local label="$1"
    shift
    log ""
    log "===== $label ====="
    "$@" 2>&1 | tee -a "$REPORT"
    local status=${PIPESTATUS[0]}
    if (( status == 0 )); then
        RESULTS+=("PASS | $label")
        log "RESULT: PASS (exit $status)"
    else
        RESULTS+=("FAIL($status) | $label")
        overall=1
        log "RESULT: FAIL (exit $status)"
    fi
}

log "ZERO Phoenix CDO parser validation"
log "Started: $(date --iso-8601=seconds)"
log "Repository: $ROOT"
log "Branch: $(git branch --show-current)"
log "HEAD: $(git rev-parse HEAD)"
log "Working tree:"
git status --short 2>&1 | tee -a "$REPORT"
log "Host: $(uname -srmo)"
log "Rust: $(rustc --version 2>&1)"
log "Cargo: $(cargo --version 2>&1)"
log "Scope: host-only Rust tests and static policy checks; no NPU operations"

run_check "Rust formatting" cargo fmt --all -- --check
run_check "Locked workspace tests" cargo test --workspace --locked
run_check "All-target/all-feature Clippy" cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
run_check "Rust-only source/dependency policy" bash scripts/check-rust-only-policy.sh

log ""
log "===== RESULTS SUMMARY ====="
for result in "${RESULTS[@]}"; do
    log "$result"
done
log "Overall: $([[ $overall -eq 0 ]] && printf PASS || printf FAIL)"
log "Finished: $(date --iso-8601=seconds)"
log "Report: $REPORT"
log "No device node was opened; no ioctl, firmware action, BO/HWCTX creation, command submission, or inference was performed."

printf '\nValidation %s. Full report: %s\n' "$([[ $overall -eq 0 ]] && printf PASS || printf FAIL)" "$REPORT"
exit "$overall"
