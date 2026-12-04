#!/usr/bin/env bash
# ZERO one-shot Phoenix build inventory. Read-only: no install/build/NPU execution/host changes.
set -uo pipefail
STAMP="$(date +%Y%m%d-%H%M%S)"
OUT="$HOME/Downloads/zero-complete-build-inventory-$STAMP.log"
mkdir -p "$HOME/Downloads"
exec > >(tee "$OUT") 2>&1
section(){ printf '\n===== %s =====\n' "$1"; }
have(){ command -v "$1" 2>/dev/null || true; }
run(){ printf '\n$'; printf ' %q' "$@"; printf '\n'; "$@" 2>&1 | head -n 80; }
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
SRC="${IREE_AMD_AIE_ROOT:-$LAB/source}"
REPO="$HOME/Projects/zero"

section "Identity"
printf 'report=%s\nhost=%s\nkernel=%s\narch=%s\n' "$OUT" "$(hostname)" "$(uname -r)" "$(uname -m)"
grep -E '^(NAME|PRETTY_NAME|ID|BUILD_ID)=' /etc/os-release 2>/dev/null || true
printf 'memlock_kib=%s\n' "$(ulimit -l 2>/dev/null || true)"

section "ZERO repository"
if git -C "$REPO" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  run git -C "$REPO" branch --show-current
  run git -C "$REPO" log -1 --format='%H%n%cI%n%s'
  run git -C "$REPO" status --short --branch
else echo "Missing checkout: $REPO"; fi

section "IREE source provenance"
if git -C "$SRC" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  printf 'source_root=%s\n' "$SRC"
  run git -C "$SRC" rev-parse HEAD
  run git -C "$SRC" status --short --branch
  run git -C "$SRC" submodule status --recursive
else echo "IREE checkout not found: $SRC"; fi

section "Toolchain versions"
for c in cargo rustc rustup python3 uv cmake ninja clang clang++ llc llvm-ar llvm-objdump llvm-config lit ccache git pkg-config ldconfig ldd arecord pactl wpctl; do
  p="$(have "$c")"; printf '%-16s %s\n' "$c" "${p:-NOT FOUND}"
done
for c in cargo rustc python3 uv cmake ninja clang clang++ llvm-config; do
  command -v "$c" >/dev/null 2>&1 && "$c" --version 2>&1 | head -n 3
done
rustup show 2>&1 | head -n 50 || true

section "Phoenix NPU (sysfs only)"
found=0
for d in /sys/bus/pci/devices/*; do
  [[ -r "$d/vendor" && -r "$d/device" ]] || continue
  v="$(cat "$d/vendor" 2>/dev/null)"; x="$(cat "$d/device" 2>/dev/null)"
  if [[ "$v" == 0x1022 && "$x" == 0x1502 ]]; then
    found=1; printf 'bdf=%s vendor=%s device=%s\n' "${d##*/}" "$v" "$x"
    printf 'driver=%s module=%s\n' "$(basename "$(readlink -f "$d/driver" 2>/dev/null || echo none)")" "$(basename "$(readlink -f "$d/driver/module" 2>/dev/null || echo none)")"
    for a in firmware_version fw_version npu_fw_version; do [[ -r "$d/$a" ]] && printf '%s=%s\n' "$a" "$(cat "$d/$a")"; done
  fi
done
printf 'phoenix_found=%s\n' "$found"
ls -ld /dev/accel /dev/accel/* 2>&1 || true
id

section "IREE CMake build configuration"
mapfile -t CACHES < <(find "$SRC" "$LAB" -maxdepth 8 -name CMakeCache.txt -type f -print 2>/dev/null | sort -u | head -n 40)
printf 'cmake_cache_count=%s\n' "${#CACHES[@]}"
for c in "${CACHES[@]}"; do
  b="${c%/CMakeCache.txt}"; echo "--- build=$b"
  grep -E '^(CMAKE_BUILD_TYPE|CMAKE_C_COMPILER:|CMAKE_CXX_COMPILER:|CMAKE_MAKE_PROGRAM:|CMAKE_INSTALL_PREFIX:|IREE_BUILD_COMPILER|IREE_BUILD_TESTS|IREE_BUILD_PYTHON_BINDINGS|IREE_TARGET_BACKEND|IREE_HAL_DRIVER|MLIR_AIE|Peano|PEANO|LLVM_DIR|MLIR_DIR|CMAKE_PREFIX_PATH)' "$c" | head -n 100 || true
  [[ -f "$b/build.ninja" ]] && ninja -C "$b" -t targets all 2>/dev/null | grep -Ei 'iree-compile|e2e-matmul|amd-aie|amdxdna|peano|aie-opt|aie-translate|bootgen' | head -n 100 || true
done

section "Built IREE tools and dependency checks"
declare -A SEEN=()
for n in iree-compile iree-e2e-matmul-test iree-run-module iree-benchmark-module iree-import-onnx iree-dump-module; do
  while IFS= read -r p; do
    [[ -x "$p" && -z "${SEEN[$p]:-}" ]] || continue; SEEN[$p]=1
    echo "--- $p"
    run "$p" --version
    if [[ "$n" == iree-e2e-matmul-test ]]; then "$p" --help 2>&1 | head -n 100 || true; fi
    if [[ "$n" == iree-compile ]]; then "$p" --help 2>&1 | grep -Ei -m 40 'amd-aie|amdxdna|npu1_4col|target-backend|hal-target-device' || true; fi
    ldd "$p" 2>&1 | grep -E 'not found|libIREE|iree|amd|xrt|hsa|stdc\+\+' | head -n 80 || true
  done < <(find "$SRC" "$LAB" -maxdepth 9 -type f -name "$n" -print 2>/dev/null | head -n 20)
  p="$(have "$n")"; if [[ -n "$p" && -z "${SEEN[$p]:-}" ]]; then SEEN[$p]=1; echo "--- $p"; run "$p" --version; ldd "$p" 2>&1 | grep -E 'not found|libIREE|iree|amd|xrt|hsa' | head -n 80 || true; fi
done

section "Peano / AIE / XRT binaries and libraries"
for n in clang llc llvm-ar llvm-objdump aie-opt aie-translate bootgen xrt-smi xclbinutil; do p="$(have "$n")"; [[ -n "$p" ]] && printf '%s=%s\n' "$n" "$p"; done
find "$SRC" "$LAB" -maxdepth 9 -type f \( -name aie-opt -o -name aie-translate -o -name bootgen -o -name clang -o -name llc -o -name 'libIREE*.so*' -o -name 'libiree*.so*' -o -name 'libxrt*.so*' -o -name 'libhsa-runtime*.so*' \) -print 2>/dev/null | head -n 250
ldconfig -p 2>/dev/null | grep -Ei 'IREE|amdxdna|libhrx|libxrt|hsa-runtime|Peano' | head -n 100 || true

section "Python environments"
for p in "$LAB/venv/bin/python" "$LAB/.venv/bin/python" "$SRC/.venv/bin/python"; do
  if [[ -x "$p" ]]; then echo "--- $p"; "$p" --version; "$p" -m pip list --format=columns 2>&1 | head -n 120; fi
done
python3 - <<'PY' 2>&1 || true
import importlib.util
for n in ("iree","iree.compiler","torch","onnx","yaml","aie","mlir_aie","numpy"):
 try: print(n, "present" if importlib.util.find_spec(n) else "absent")
 except Exception as e: print(n, type(e).__name__, str(e))
PY

section "Phoenix artifacts (names, sizes, hashes)"
if [[ -d "$LAB" ]]; then
  find "$LAB" -maxdepth 8 -type f \( -iname '*.pdi' -o -iname '*.pdir' -o -iname '*.vmfb' -o -iname '*.xclbin' -o -iname '*.elf' -o -iname 'insts.bin' -o -iname '*.onnx' -o -iname '*.pt' -o -iname '*.pth' -o -iname '*.safetensors' -o -iname '*.tflite' -o -iname '*.mlir' -o -iname '*.npz' -o -iname '*.npy' \) -print 2>/dev/null | sort | head -n 200 | while IFS= read -r f; do stat -c 'size=%s path=%n' "$f"; sha256sum "$f"; done
fi

section "Relevant installed packages"
pacman -Q 2>/dev/null | grep -Ei 'amdxdna|xrt|iree|mlir|llvm|peano|python|cmake|ninja|clang|rocm|hsa|alsa|pipewire|pulseaudio|cpal' | head -n 200 || true

section "Audio devices (metadata only)"
arecord -l 2>&1 | head -n 80 || true
pactl info 2>&1 | head -n 50 || true
pactl list short sources 2>&1 | head -n 50 || true
wpctl status 2>&1 | head -n 100 || true

section "ZERO manifest and project docs"
for f in Cargo.toml Cargo.lock rust-toolchain.toml rust-toolchain README.md docs/ARCHITECTURE.md docs/STATUS.md docs/development/PLAN.md docs/development/HYBRID-BUILD-CHECKLIST.md docs/research/IREE-C-API-RUST-INTEGRATION.md; do [[ -f "$REPO/$f" ]] && echo "present=$f"; done
[[ -f "$REPO/Cargo.toml" ]] && sed -n '1,220p' "$REPO/Cargo.toml"

section "Safety boundary"
cat <<'EOF'
READ-ONLY ONLY. No package installation, compilation, NPU test, /dev/accel open/ioctl,
BO/HW context creation, firmware load, permission/kernel/driver changes, file edits,
or CPU/GPU/software inference fallback. Does not print arbitrary environment variables.
EOF
echo "REPORT=$OUT"
echo "Upload this single report to ChatGPT; no other output is required."
