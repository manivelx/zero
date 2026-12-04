#!/usr/bin/env bash
# One-command owner validation: collect local compiler provenance, then compare
# a tiny AIE2 reference instruction fixture against the local LLVM tools.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
COLLECTOR="$ROOT/scripts/research/phoenix-iree-bootgen-provenance.sh"
REFERENCE="$ROOT/scripts/research/validate-phoenix-aie2-reference-encoding.sh"

echo "ZERO Phoenix compiler provenance + AIE2 reference validation"
echo "Repository: $ROOT"
echo "Hardware access: NONE"

collector_rc=0
bash "$COLLECTOR" || collector_rc=$?

reference_rc=0
bash "$REFERENCE" || reference_rc=$?

echo
echo "===== OWNER VALIDATION SUMMARY ====="
echo "PROVENANCE_COLLECTOR_EXIT=$collector_rc"
echo "AIE2_REFERENCE_ENCODING_EXIT=$reference_rc"
echo "Reports: $HOME/Downloads/zero-diagnostics/"
echo "No device node, ioctl, firmware, BO/HWCTX, command submission or inference was used."

if [[ "$collector_rc" -ne 0 ]]; then
  exit "$collector_rc"
fi
exit "$reference_rc"
