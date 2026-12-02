#!/usr/bin/env bash
# ZERO Phoenix/NPU1 compile-only research run (v3).
#
# Compile-only: never touches device nodes, never runs XRT or any runtime/test
# runner, never writes into the pinned source tree, never needs root.
#
# One run = one complete diagnostic bundle in <output-dir>. Every stage records
# its result; a failure reports ALL problems found in that stage, not only the
# first one, so nobody has to retry with guessed commands.
#
# Usage:
#   phoenix-npu1-compile-only.sh [--probe-only] [--pins=enforce|warn] [--timeout=SECONDS]
#       [--generator=PATH_INSIDE_SOURCE] <pinned-iree-amd-aie-source> <iree-install> <peano-install> <output-dir>
#
# Exit codes: 0 ok | 2 usage | 3 refused | 10 pins | 11 tools | 12 flag probe |
#             13 generator | 20 compile failed | 21 compile timeout | 30 unexpected
set -Eeuo pipefail
export LC_ALL=C PYTHONDONTWRITEBYTECODE=1

readonly SCRIPT_VERSION=3

# ---------------------------------------------------------------- pinned revisions
# Do NOT edit these to make a run pass. A mismatch means the checkout is wrong.
readonly IREE_AIE_SHA=fddfec1be6ceefbdb890079d957947dfa1fe0848
readonly IREE_SHA=26083307b8753a11870b8caf590afea15c9429fa
readonly LLVM_SHA=8be29edc20dfb19245ab8cf49669c80125ece4f5
readonly BOOTGEN_SHA=92e09bf37ea17d7b1f0e102a2548f27fb768651c
readonly AIE_RT_SHA=a6196ebd905ceaf92cabc2e594017fa11b9e4323
readonly MLIR_AIR_SHA=ca2448548d66d7e8e05bacb9e81e7df48a9ef729
readonly OPENSSL_SHA=0e04e101507df752500093ff4b04cce5a898abaa
readonly FLATCC_SHA=9362cd00f0007d8cbee7bff86e90fb4b6b227ff3
readonly GOOGLETEST_SHA=52204f78f94d7512df1f0f3bea1d47437a2c3a58
readonly BENCHMARK_SHA=192ef10025eb2c4cdd392bc502f0c852196baa48
readonly HIP_BUILD_DEPS_SHA=f7d58d4b1b82896458dd52aebc7328f88eaa5b16
readonly HSA_HEADERS_SHA=cc2b5f429de4d1cb2be96ed10e6f45246e408d0e
readonly MUSL_SHA=3f701faace7addc75d16dea8a6cd769fa5b3f260
readonly SPIRV_CROSS_SHA=7affe74d77f93a622bb5002789d5332d32e512ee
readonly TRACY_SHA=5479a42ef9346b64e6d1b860ae58aa8abdb0c7f6
readonly VULKAN_HEADERS_SHA=df60f0316899460eeaaefa06d2dd7e4e300c1604
readonly WEBGPU_HEADERS_SHA=fa1c6ab4927ef1fa5731907b42b62ea93119866c
readonly PEANO_VERSION='19.0.0.2025052701+31d2aa6e'

# Tier A: provenance of the compiler/toolchain. Enforced.
# Tier B: IREE test/benchmark/HIP/Vulkan/WebGPU/tracing vendored deps. Recorded;
#         enforced only with ZERO_PINS_STRICT_ALL=1 (iree-compile is prebuilt, so a
#         compile-only run does not read them).
PINS_A=(
  ".|iree-amd-aie|$IREE_AIE_SHA"
  "third_party/iree|iree|$IREE_SHA"
  "third_party/iree/third_party/llvm-project|llvm-project|$LLVM_SHA"
  "third_party/bootgen|bootgen|$BOOTGEN_SHA"
  "third_party/aie-rt|aie-rt|$AIE_RT_SHA"
  "third_party/mlir-air|mlir-air|$MLIR_AIR_SHA"
  "third_party/openssl|openssl|$OPENSSL_SHA"
  "third_party/iree/third_party/flatcc|flatcc|$FLATCC_SHA"
)
PINS_B=(
  "third_party/iree/third_party/googletest|googletest|$GOOGLETEST_SHA"
  "third_party/iree/third_party/benchmark|benchmark|$BENCHMARK_SHA"
  "third_party/iree/third_party/hip-build-deps|hip-build-deps|$HIP_BUILD_DEPS_SHA"
  "third_party/iree/third_party/hsa-runtime-headers|hsa-runtime-headers|$HSA_HEADERS_SHA"
  "third_party/iree/third_party/musl|musl|$MUSL_SHA"
  "third_party/iree/third_party/spirv_cross|spirv_cross|$SPIRV_CROSS_SHA"
  "third_party/iree/third_party/tracy|tracy|$TRACY_SHA"
  "third_party/iree/third_party/vulkan_headers|vulkan_headers|$VULKAN_HEADERS_SHA"
  "third_party/iree/third_party/webgpu-headers|webgpu-headers|$WEBGPU_HEADERS_SHA"
)

# ---------------------------------------------------------------- compile definition
# Single source of truth: the same list is probed against `iree-compile --help-hidden`
# and then used to build the command. @NAME@ tokens are substituted at run time.
IREE_FLAGS=(
  "iree-hal-target-backends=amd-aie"
  "iree-amdaie-target-device=npu1_4col"
  "iree-amdaie-lower-to-aie-pipeline=objectFifo"
  "iree-amdaie-tile-pipeline=pack-peel"
  "iree-amdaie-packet-flow-strategy=none"
  "iree-amd-aie-peano-install-dir=@PEANO@"
  "iree-amd-aie-install-dir=@IREE_INSTALL@"
  "iree-amdaie-device-hal=amdxdna"
  "iree-amdaie-enable-ukernels=none"
  "iree-amd-aie-enable-chess=false"
  "iree-amd-aie-enable-chess-for-ukernel=false"
  "iree-hal-dump-executable-files-to=@OUT@/dumped-executables"
  "iree-hal-memoization=false"
  "iree-hal-indirect-command-buffers=false"
  "mlir-elide-resource-strings-if-larger=10"
  "iree-amd-aie-show-invoked-commands"
)
# Flags whose VALUE is one of a fixed set and can be checked against the help text.
ENUM_FLAGS=(
  iree-amdaie-target-device iree-amdaie-lower-to-aie-pipeline iree-amdaie-tile-pipeline
  iree-amdaie-packet-flow-strategy iree-amdaie-device-hal iree-amdaie-enable-ukernels
)
GEN_FLAGS=(--lhs_rhs_type --acc_type --m --n --k --dynamicity --accumulate
           --output_matmuls_mlir --output_calls_mlir)

# ---------------------------------------------------------------- state / helpers
LOG=""; DIAG=""; STAGE="args"; FINAL_STATUS="FAIL"; PINS_MODE="enforce"
PROBE_ONLY=0; TIMEOUT_S=900; GENERATOR_OVERRIDE=""

log() {
  if [[ -n "$LOG" ]]; then printf '%s\n' "$*" | tee -a "$LOG"; else printf '%s\n' "$*" >&2; fi
}
die() { # die <exit-code> <message...>
  local code=$1; shift
  log "ERROR[$STAGE]: $*"
  exit "$code"
}
log_cat() { tee -a "$LOG" < "$1"; }   # show a file on screen AND append it to the log
# run_logged <label> <cmd...>: runs synchronously, mirrors output into the log, sets RC.
RC=0
run_logged() {
  local label=$1; shift
  log ">>> [$label] $(printf '%q ' "$@")"
  if "$@" 2>&1 | tee -a "$LOG"; then RC=0; else RC=${PIPESTATUS[0]}; fi
  log "<<< [$label] exit=$RC"
}
on_err() { log "UNEXPECTED FAILURE: exit=$1 line=$2 stage=$STAGE"; exit 30; }
finalize() {
  local rc=$?
  [[ -n "$LOG" && -d "${OUT:-/nonexistent}" ]] || exit "$rc"
  {
    echo "status=$FINAL_STATUS"
    echo "stage=$STAGE"
    echo "exit_code=$rc"
    echo "script_version=$SCRIPT_VERSION"
    if [[ $PINS_MODE == warn ]]; then
      echo "pins_mode=warn (PINS NOT ENFORCED: results are not pinned research evidence)"
    else
      echo "pins_mode=enforce"
    fi
    echo "probe_only=$PROBE_ONLY"
    echo "finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  } > "$OUT/RESULT.txt"
  echo "RESULT: status=$FINAL_STATUS stage=$STAGE exit=$rc (details: $OUT/RESULT.txt, $LOG)" >&2
  exit "$rc"
}
trap 'on_err $? $LINENO' ERR
trap finalize EXIT

usage() {
  sed -n '2,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
}

# ---------------------------------------------------------------- argument parsing
POS=()
for a in "$@"; do
  case "$a" in
    --probe-only) PROBE_ONLY=1 ;;
    --pins=enforce|--pins=warn) PINS_MODE=${a#--pins=} ;;
    --timeout=*) TIMEOUT_S=${a#--timeout=} ;;
    --generator=*) GENERATOR_OVERRIDE=${a#--generator=} ;;
    -h|--help) usage; FINAL_STATUS=USAGE; exit 2 ;;
    --*) echo "Unknown option: $a" >&2; usage; exit 2 ;;
    *) POS+=("$a") ;;
  esac
done
[[ ${#POS[@]} -eq 4 ]] || { usage; exit 2; }
[[ $TIMEOUT_S =~ ^[0-9]+$ ]] || { echo "--timeout must be an integer" >&2; exit 2; }

[[ $EUID -ne 0 ]] || { echo "Refusing to run as root (compile-only research must not need privileges)." >&2; exit 3; }
for d in "${POS[0]}" "${POS[1]}" "${POS[2]}"; do
  [[ -d "$d" ]] || { echo "Missing directory: $d" >&2; exit 2; }
done
SRC=$(realpath "${POS[0]}")
IREE_INSTALL=$(realpath "${POS[1]}")
PEANO=$(realpath "${POS[2]}")
OUT=$(realpath -m "${POS[3]}")
case "$OUT/" in "$SRC"/*) echo "Output dir must be outside the pinned source tree." >&2; exit 3 ;; esac

mkdir -p "$OUT/dumped-executables" "$OUT/diagnostics"
LOG="$OUT/compile-only.log"; DIAG="$OUT/diagnostics"
: > "$LOG"

log "ZERO Phoenix/NPU1 compile-only research run (script v$SCRIPT_VERSION)"
log "started=$(date -u +%Y-%m-%dT%H:%M:%SZ) pins_mode=$PINS_MODE probe_only=$PROBE_ONLY timeout=${TIMEOUT_S}s"
log "source=$SRC"; log "iree_install=$IREE_INSTALL"; log "peano=$PEANO"; log "output=$OUT"
if [[ $PINS_MODE == warn ]]; then log "WARNING: --pins=warn: pin mismatches are reported but NOT enforced."; fi

# ---------------------------------------------------------------- stage 1: pins
STAGE="pins"
pin_state() { # pin_state <abs-path> <expected> -> prints "state|actual"
  local p=$1 want=$2 top actual
  [[ -d $p ]] || { echo "missing|-"; return; }
  top=$(git -C "$p" rev-parse --show-toplevel 2>/dev/null || true)
  # An un-initialised submodule is an empty dir INSIDE the parent repo; git then
  # reports the PARENT's HEAD. Require the directory to be its own work tree.
  if [[ -z $top || $(realpath "$top") != "$(realpath "$p")" ]]; then echo "uninitialised|-"; return; fi
  actual=$(git -C "$p" rev-parse HEAD)
  if [[ $actual == "$want" ]]; then echo "ok|$actual"; else echo "mismatch|$actual"; fi
}
PIN_FAILS=0
: > "$DIAG/pins.tsv"
printf 'tier\tlabel\tpath\tstate\texpected\tactual\n' >> "$DIAG/pins.tsv"
check_pins() { # check_pins <tier> <enforce:0|1> <entries...>
  local tier=$1 enforce=$2; shift 2
  local e rel label want res state actual path
  for e in "$@"; do
    IFS='|' read -r rel label want <<<"$e"
    path="$SRC/$rel"; if [[ $rel == . ]]; then path=$SRC; fi
    res=$(pin_state "$path" "$want"); state=${res%%|*}; actual=${res#*|}
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$tier" "$label" "$rel" "$state" "$want" "$actual" >> "$DIAG/pins.tsv"
    if [[ $state != ok ]]; then
      log "PIN[$tier] $label ($rel): $state; expected $want actual $actual$([[ $enforce -eq 1 ]] || echo ' [recorded, not enforced]')"
      if [[ $enforce -eq 1 ]]; then PIN_FAILS=$((PIN_FAILS+1)); fi
    fi
  done
}
STRICT_B=0; if [[ ${ZERO_PINS_STRICT_ALL:-0} == 1 ]]; then STRICT_B=1; fi
ENF=1; if [[ $PINS_MODE == warn ]]; then ENF=0; fi
check_pins A "$ENF" "${PINS_A[@]}"
check_pins B $(( ENF && STRICT_B )) "${PINS_B[@]}"
if git -C "$SRC" diff --quiet --ignore-submodules=all 2>/dev/null; then :; else
  log "PIN[A] source tree has local modifications (git diff not clean)"
  if [[ $ENF -eq 1 ]]; then PIN_FAILS=$((PIN_FAILS+1)); fi
fi

# Peano version: the wheel layout puts *.dist-info NEXT TO the llvm-aie/ install dir.
peano_version_from_metadata() {
  local d m v
  for d in "$PEANO"/*.dist-info "$PEANO"/../llvm_aie-*.dist-info "$PEANO"/../llvm-aie-*.dist-info; do
    m="$d/METADATA"; [[ -f $m ]] || continue
    v=$(sed -n 's/^Version: //p' "$m" | head -n1 || true)
    if [[ -n $v ]]; then echo "$v|$d"; return; fi
  done
  echo "|"
}
res=$(peano_version_from_metadata); PEANO_FOUND=${res%%|*}; PEANO_META=${res#*|}
if [[ -z $PEANO_FOUND ]]; then
  log "PEANO: no *.dist-info/METADATA found (looked in \$PEANO and its parent); version UNVERIFIED"
  if [[ $ENF -eq 1 ]]; then PIN_FAILS=$((PIN_FAILS+1)); fi
elif [[ $PEANO_FOUND != "$PEANO_VERSION" ]]; then
  log "PEANO: version $PEANO_FOUND (from $PEANO_META); expected $PEANO_VERSION"
  if [[ $ENF -eq 1 ]]; then PIN_FAILS=$((PIN_FAILS+1)); fi
else
  log "PEANO: version $PEANO_FOUND verified from $PEANO_META"
fi
if (( PIN_FAILS > 0 )); then
  log "Pin problems: $PIN_FAILS (full table: $DIAG/pins.tsv)."
  log "Fix the CHECKOUT (git submodule status / correct wheel), never the pin constants."
  die 10 "pins not satisfied"
fi

# ---------------------------------------------------------------- stage 2: tools
STAGE="tools"
MISSING=()
IREE_COMPILE="$IREE_INSTALL/bin/iree-compile"
[[ -x $IREE_COMPILE ]] || MISSING+=("$IREE_COMPILE")
for t in opt llc clang llvm-readelf; do [[ -x "$PEANO/bin/$t" ]] || MISSING+=("$PEANO/bin/$t"); done
for t in git python3 timeout sha256sum realpath awk grep find; do command -v "$t" >/dev/null 2>&1 || MISSING+=("$t (PATH)"); done
python3 -c 'import yaml' 2>/dev/null || MISSING+=("python3 module yaml (PyYAML) for the pinned MLIR generator")
if (( ${#MISSING[@]} )); then
  for m in "${MISSING[@]}"; do log "MISSING: $m"; done
  die 11 "required tools missing (${#MISSING[@]})"
fi
{
  echo "uname: $(uname -srvm)"; echo "python3: $(python3 --version 2>&1 || true)"
  echo "iree-compile: $( ("$IREE_COMPILE" --version 2>&1 || true) | head -n3 | tr '\n' ' ' || true)"
  echo "peano clang: $( ("$PEANO/bin/clang" --version 2>&1 || true) | head -n1 || true)"
  echo "git: $(git --version)"
} > "$DIAG/environment.txt"
log_cat "$DIAG/environment.txt"

# ---------------------------------------------------------------- stage 3: generator
STAGE="generator"
if [[ -n $GENERATOR_OVERRIDE ]]; then
  GENERATOR=$(realpath -m "$GENERATOR_OVERRIDE")
  case "$GENERATOR" in "$SRC"/*) ;; *) die 13 "--generator must live inside the pinned source tree";; esac
else
  GENERATOR="$SRC/build_tools/ci/generate_e2e_matmul_tests.py"
fi
if [[ ! -f $GENERATOR ]]; then
  find "$SRC" -maxdepth 7 -name 'generate_e2e_matmul_tests.py' -not -path '*/.git/*' > "$DIAG/generator-candidates.txt" 2>/dev/null || true
  log "Generator not found at: $GENERATOR"
  if [[ -s $DIAG/generator-candidates.txt ]]; then
    log "Candidates inside the pinned tree (re-run with --generator=<one of these>):"
    sed 's/^/  /' "$DIAG/generator-candidates.txt" | tee -a "$LOG"
  else
    log "No candidate named generate_e2e_matmul_tests.py exists in the pinned tree (is a submodule uninitialised?)."
  fi
  die 13 "pinned generator missing"
fi
python3 "$GENERATOR" --help > "$DIAG/generator-help.txt" 2>&1 || true
GEN_MISSING=()
for f in "${GEN_FLAGS[@]}"; do grep -Fq -- "$f" "$DIAG/generator-help.txt" || GEN_MISSING+=("$f"); done
if (( ${#GEN_MISSING[@]} )); then
  log "Generator does not list these flags: ${GEN_MISSING[*]}"
  log "Its help output is in $DIAG/generator-help.txt (an ImportError there means a missing Python module)."
  die 13 "generator interface differs from the script's expectation"
fi

# ---------------------------------------------------------------- stage 4: compiler flag probe
STAGE="flag-probe"
HELP="$DIAG/iree-compile-help-hidden.txt"
"$IREE_COMPILE" --help-hidden > "$HELP" 2>&1 || "$IREE_COMPILE" --help > "$HELP" 2>&1 || true
"$IREE_COMPILE" --iree-hal-list-target-backends > "$DIAG/target-backends.txt" 2>&1 || true
grep -oE -- '--iree-(amdaie|amd-aie)-[A-Za-z0-9_-]+' "$HELP" | sort -u > "$DIAG/plugin-flags.txt" || true
: > "$DIAG/flag-probe.txt"
FLAG_FAILS=0
block_of() { # help block belonging to a flag
  awk -v f="--$1" '
    $0 ~ "^[[:space:]]+" f "([=[:space:]]|$)" { p=1; print; next }
    p && /^[[:space:]]+--/ { exit }
    p { print }' "$HELP"
}
for spec in "${IREE_FLAGS[@]}"; do
  name=${spec%%=*}; value=""; if [[ $spec == *=* ]]; then value=${spec#*=}; fi
  if ! grep -Eq -- "^[[:space:]]+--${name}([=[:space:]]|\$)" "$HELP"; then
    last=${name##*-}
    { echo "MISSING FLAG --$name"
      echo "  similar plugin flags:"; (grep -i -- "$last" "$DIAG/plugin-flags.txt" || true) | head -n8 | sed 's/^/    /'
    } >> "$DIAG/flag-probe.txt"
    FLAG_FAILS=$((FLAG_FAILS+1)); continue
  fi
  for e in "${ENUM_FLAGS[@]}"; do
    if [[ $e == "$name" && -n $value ]]; then
      # Only enumerated options list "=value" lines; free-form string options cannot be value-checked.
      if ! block_of "$name" | grep -Eq -- '^[[:space:]]+='; then
        echo "NOTE --$name=$value: help lists no enumerated values; value not checkable" >> "$DIAG/flag-notes.txt"
      elif ! block_of "$name" | grep -Eq -- "(^|[[:space:]=])${value}([[:space:]]|\$)"; then
        { echo "VALUE NOT LISTED --$name=$value"
          echo "  help text for this flag:"; block_of "$name" | head -n20 | sed 's/^/    /'
        } >> "$DIAG/flag-probe.txt"
        FLAG_FAILS=$((FLAG_FAILS+1))
      fi
    fi
  done
done
grep -Fqx 'amd-aie' <(tr -s ' \t' '\n\n' < "$DIAG/target-backends.txt") \
  || { echo "BACKEND amd-aie NOT LISTED by --iree-hal-list-target-backends (see target-backends.txt)" >> "$DIAG/flag-probe.txt"; FLAG_FAILS=$((FLAG_FAILS+1)); }
if (( FLAG_FAILS > 0 )); then
  log "Compiler flag probe found $FLAG_FAILS problem(s):"; log_cat "$DIAG/flag-probe.txt"
  log "Use ONLY the names/values printed above and in $DIAG/plugin-flags.txt. Edit the IREE_FLAGS array once, re-run once."
  die 12 "compiler flags/values do not match the installed iree-compile"
fi
log "Flag probe: all ${#IREE_FLAGS[@]} flags and enumerated values present."

if (( PROBE_ONLY )); then
  FINAL_STATUS="PROBE_OK"; STAGE="probe-only"
  log "Probe-only run finished: nothing was generated or compiled."
  exit 0
fi

# ---------------------------------------------------------------- stage 5: generate MLIR
STAGE="generate-mlir"
run_logged generator timeout 120 python3 "$GENERATOR" \
  --lhs_rhs_type=bf16 --acc_type=f32 --m=64 --n=64 --k=64 \
  --dynamicity=static --accumulate=false \
  --output_matmuls_mlir="$OUT/phoenix_matmul.mlir" \
  --output_calls_mlir="$OUT/unused_calls.mlir"
(( RC == 0 )) || die 13 "MLIR generator failed (exit $RC)"
[[ -s $OUT/phoenix_matmul.mlir ]] || die 13 "generator produced no phoenix_matmul.mlir"

# ---------------------------------------------------------------- stage 6: compile
STAGE="compile"
COMPILE=("$IREE_COMPILE" "$OUT/phoenix_matmul.mlir")
for spec in "${IREE_FLAGS[@]}"; do
  spec=${spec//@PEANO@/$PEANO}; spec=${spec//@IREE_INSTALL@/$IREE_INSTALL}; spec=${spec//@OUT@/$OUT}
  COMPILE+=("--$spec")
done
COMPILE+=(-o "$OUT/phoenix_matmul.vmfb")
log "Compile-only command (no runtime/test runner follows):"
run_logged iree-compile timeout --signal=TERM --kill-after=30 "$TIMEOUT_S" "${COMPILE[@]}"
if (( RC == 124 )); then die 21 "iree-compile exceeded ${TIMEOUT_S}s"; fi
(( RC == 0 )) || die 20 "iree-compile failed (exit $RC); read the first error above, do not retry with other flags"

# ---------------------------------------------------------------- stage 7: manifest
STAGE="manifest"
log ""; log "Generated files and SHA-256:"
( cd "$OUT" && find . -type f ! -name compile-only.log ! -name RESULT.txt ! -name SHA256SUMS -print0 | sort -z | xargs -0 -r sha256sum ) | tee "$OUT/SHA256SUMS" | tee -a "$LOG"
log ""; log "Artifact candidates (xclbin / PDI / instruction streams):"
find "$OUT" -type f \( -iname '*.xclbin' -o -iname '*.pdi' -o -iname '*.bin' -o -iname '*.cdo' \
  -o -iname '*.elf' -o -iname '*insts*' -o -iname '*.npu*' -o -iname '*.vmfb' \) -printf '%p (%s bytes)\n' | sort | tee "$DIAG/artifact-candidates.txt" | tee -a "$LOG"
log ""; log "No runtime/device command was invoked. Inspect dumped-executables before treating any file as a raw PDI or xclbin."
FINAL_STATUS="OK"; STAGE="done"
exit 0