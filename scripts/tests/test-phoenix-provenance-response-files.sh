#!/usr/bin/env bash
# Synthetic, host-only regression test for the provenance collector's Ninja
# response-file discovery. All generated files are confined to a temp dir.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zero-provenance-response-test.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

LAB="$TMP/lab"
BUILD="$LAB/source/iree-build"
BIN="$TMP/bin"
OUT="$TMP/reports"
RSP="$BUILD/CMakeFiles/libIREECompiler.so.rsp"
mkdir -p "$BUILD/CMakeFiles" "$BIN" "$OUT"

cat >"$BIN/ninja" <<'NINJA'
#!/usr/bin/env bash
printf '%s\n' '/usr/bin/c++ @CMakeFiles/libIREECompiler.so.rsp -o lib/libIREECompiler.so'
NINJA
chmod +x "$BIN/ninja"

cat >"$BIN/llvm-mc" <<'TOOL'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then
  echo "LLVM version synthetic-provenance-test"
  exit 0
fi
exit 1
TOOL
chmod +x "$BIN/llvm-mc"

cat >"$RSP" <<'RESPONSE'
-Wl,--whole-archive
/fixture/lib/libiree-aie-bootgen.a
/fixture/lib/cdo_driver.c.o
-Wl,--no-whole-archive
RESPONSE

ZERO_PHOENIX_LAB="$LAB" \
ZERO_DIAGNOSTICS_DIR="$OUT" \
PATH="$BIN:$PATH" \
  bash "$ROOT/scripts/research/phoenix-iree-bootgen-provenance.sh" >/dev/null

LOG="$(find "$OUT" -maxdepth 1 -type f -name 'phoenix-iree-bootgen-provenance-*.log' -print -quit)"
[[ -n "$LOG" && -f "$LOG" ]] || { echo "FAIL: collector report missing" >&2; exit 1; }

grep -Fq "LINK RESPONSE FILE $RSP" "$LOG" || { echo "FAIL: final-link response file not resolved" >&2; exit 1; }
grep -Fq "/fixture/lib/libiree-aie-bootgen.a" "$LOG" || { echo "FAIL: Bootgen archive argument not extracted" >&2; exit 1; }
grep -Fq "/fixture/lib/cdo_driver.c.o" "$LOG" || { echo "FAIL: Bootgen object argument not extracted" >&2; exit 1; }
grep -Fq "response_files_resolved=1" "$LOG" || { echo "FAIL: response-file count incorrect" >&2; exit 1; }
grep -Fq "PATH_TOOL: llvm-mc" "$LOG" || { echo "FAIL: PATH compiler tool not inventoried" >&2; exit 1; }
grep -Fq "LLVM version synthetic-provenance-test" "$LOG" || { echo "FAIL: compiler tool version not captured" >&2; exit 1; }

echo "PASS: response-file chain, Bootgen archive/object arguments and PATH compiler identity captured"
