#!/usr/bin/env bash
# Read-only inventory for the first hybrid Phoenix XDNA1 toolchain.
# Does not install packages, open /dev/accel, issue ioctls, or change host settings.
set -uo pipefail

STAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="${HOME}/Downloads"
REPORT="${OUT_DIR}/zero-hybrid-npu-preflight-${STAMP}.log"
mkdir -p "$OUT_DIR"
exec > >(tee "$REPORT") 2>&1

section() { printf '\n===== %s =====\n' "$1"; }
have() { command -v "$1" 2>/dev/null || true; }

section "ZERO hybrid Phoenix NPU preflight"
printf 'timestamp=%s\n' "$STAMP"
printf 'report=%s\n' "$REPORT"
printf 'user=%s\n' "${USER:-unknown}"
printf 'kernel=%s\n' "$(uname -r)"
printf 'architecture=%s\n' "$(uname -m)"
grep -E '^(NAME|PRETTY_NAME|ID|BUILD_ID)=' /etc/os-release 2>/dev/null || true
printf 'memlock_kib=%s\n' "$(ulimit -l 2>/dev/null || echo unknown)"
LAB="${HOME}/Downloads/zero-npu-lab/phoenix"
if [[ -z "${IREE_AMD_AIE_ROOT:-}" && -d "$LAB/source/.git" ]]; then
  IREE_AMD_AIE_ROOT="$LAB/source"
fi
printf 'IREE_AMD_AIE_ROOT=%s\n' "${IREE_AMD_AIE_ROOT:-unset}"
printf 'IREE_INSTALL=%s\n' "${IREE_INSTALL:-unset}"
printf 'IREE_INSTALL_DIR=%s\n' "${IREE_INSTALL_DIR:-unset}"
printf 'IREE_BUILD_DIR=%s\n' "${IREE_BUILD_DIR:-unset}"
printf 'PEANO_INSTALL_DIR=%s\n' "${PEANO_INSTALL_DIR:-unset}"

section "Existing IREE AMD-AIE source provenance"
if [[ -n "${IREE_AMD_AIE_ROOT:-}" && -d "$IREE_AMD_AIE_ROOT/.git" ]]; then
  printf 'source_root=%s\n' "$IREE_AMD_AIE_ROOT"
  printf 'source_commit=%s\n' "$(git -C "$IREE_AMD_AIE_ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
  printf 'source_dirty_files=\n'
  git -C "$IREE_AMD_AIE_ROOT" status --short 2>&1 || true
  printf 'submodule_status=\n'
  git -C "$IREE_AMD_AIE_ROOT" submodule status --recursive 2>&1 || true
else
  echo "IREE_AMD_AIE_ROOT unset or not a git checkout"
fi

section "Required development and IREE commands"
for cmd in cargo rustc python3 uv cmake ninja clang clang++ llc llvm-objdump iree-compile iree-benchmark-module iree-run-module iree-e2e-matmul-test iree-import-onnx iree-dump-module xrt-smi xclbinutil; do
  path="$(have "$cmd")"
  if [[ -n "$path" ]]; then
    printf '%-24s %s\n' "$cmd" "$path"
  else
    printf '%-24s %s\n' "$cmd" "NOT FOUND"
  fi
done
for cmd in iree-compile iree-benchmark-module iree-run-module iree-e2e-matmul-test; do
  if command -v "$cmd" >/dev/null 2>&1; then
    "$cmd" --version 2>&1 | head -n 3 || true
  fi
done
python3 --version 2>&1 || true
uv --version 2>&1 || true
cargo --version 2>&1 || true
rustc --version 2>&1 || true

section "Phoenix PCI device and driver (sysfs only)"
found=0
for dev in /sys/bus/pci/devices/*; do
  [[ -r "$dev/vendor" && -r "$dev/device" ]] || continue
  vendor="$(cat "$dev/vendor" 2>/dev/null || true)"
  device="$(cat "$dev/device" 2>/dev/null || true)"
  if [[ "$vendor" == "0x1022" && "$device" == "0x1502" ]]; then
    found=1
    bdf="${dev##*/}"
    printf 'bdf=%s\n' "$bdf"
    printf 'vendor=%s device=%s\n' "$vendor" "$device"
    printf 'driver=%s\n' "$(basename "$(readlink -f "$dev/driver" 2>/dev/null || echo none)")"
    printf 'driver_module=%s\n' "$(basename "$(readlink -f "$dev/driver/module" 2>/dev/null || echo none)")"
    for attr in firmware_version fw_version npu_fw_version; do
      if [[ -r "$dev/$attr" ]]; then
        printf '%s=%s\n' "$attr" "$(cat "$dev/$attr" 2>/dev/null)"
      fi
    done
    printf 'sysfs_version_attributes='
    find "$dev" -maxdepth 3 -type f \( -iname '*firmware*' -o -iname '*version*' \) -printf '%P ' 2>/dev/null | head -c 1200
    printf '\n'
  fi
done
printf 'phoenix_1022_1502_found=%s\n' "$found"

section "Accelerator device nodes (metadata only)"
if [[ -e /dev/accel ]]; then
  ls -ld /dev/accel /dev/accel/* 2>&1 || true
else
  echo "/dev/accel: NOT FOUND"
fi

section "Runtime shared libraries"
if command -v ldconfig >/dev/null 2>&1; then
  ldconfig -p 2>/dev/null | grep -Ei 'libIREE|amdxdna|libhrx|libxrt|libhsa-runtime' || echo "No matching libraries in ldconfig cache"
else
  echo "ldconfig unavailable"
fi

section "Python package discovery (no imports/device initialization)"
python3 - <<'PY' 2>&1 || true
import importlib.util
for name in ("iree", "iree.compiler", "torch", "onnx", "yaml", "aie", "mlir_aie"):
    try:
        print(f"{name}: {'present' if importlib.util.find_spec(name) else 'absent'}")
    except Exception as exc:
        print(f"{name}: probe-error: {type(exc).__name__}: {exc}")
PY

section "Existing lab virtual environments and build directories"
for d in "$LAB/venv" "$LAB/.venv" "$LAB/source/.venv" "$LAB/build" "$LAB/build-release" "$LAB/build-debug" "$LAB/output-compile"; do
  [[ -d "$d" ]] && printf 'directory=%s\n' "$d"
done
if [[ -x "$LAB/venv/bin/python" ]]; then
  "$LAB/venv/bin/python" --version 2>&1 || true
  "$LAB/venv/bin/python" -m pip list --format=columns 2>&1 | head -n 100 || true
fi
if [[ -n "${IREE_AMD_AIE_ROOT:-}" ]]; then
  find "$IREE_AMD_AIE_ROOT" -maxdepth 5 -type f \( -name iree-compile -o -name iree-e2e-matmul-test -o -name 'libiree*.so*' -o -name 'libIREE*.so*' \) -print 2>/dev/null | head -n 100
fi
if [[ -n "${IREE_BUILD_DIR:-}" && -d "$IREE_BUILD_DIR" ]]; then
  find "$IREE_BUILD_DIR" -maxdepth 5 -type f \( -name iree-compile -o -name iree-e2e-matmul-test -o -name 'libiree*.so*' -o -name 'libIREE*.so*' \) -print 2>/dev/null | head -n 100
fi

section "Existing Phoenix lab artifacts (hashes only)"
LAB="${HOME}/Downloads/zero-npu-lab/phoenix"
if [[ -d "$LAB" ]]; then
  printf 'lab_dir=%s\n' "$LAB"
  find "$LAB" -maxdepth 5 -type f \( -iname '*.pdi' -o -iname '*.pdir' -o -iname '*.vmfb' -o -iname '*.xclbin' -o -iname '*.elf' -o -iname 'insts.bin' -o -iname '*.onnx' -o -iname '*.pt' -o -iname '*.pth' -o -iname '*.safetensors' -o -iname '*.tflite' -o -iname '*.mlir' -o -iname '*.npz' -o -iname '*.npy' \) -print 2>/dev/null | sort | head -n 100 | while IFS= read -r f; do
    stat -c 'size=%s path=%n' "$f" 2>/dev/null || true
    sha256sum "$f" 2>/dev/null || true
  done
else
  echo "Known lab path not found: $LAB"
fi

section "Relevant installed Arch packages"
if command -v pacman >/dev/null 2>&1; then
  pacman -Q 2>/dev/null | grep -Ei 'amdxdna|xrt|iree|mlir|llvm|peano|python|cmake|ninja|clang|rocm|hsa' || true
else
  echo "pacman unavailable"
fi

section "Host-change boundary"
cat <<'EOF'
This report is read-only. It does not open /dev/accel, issue an ioctl, create a BO/HW context,
submit an NPU command, load firmware, install packages, modify permissions, change kernel/driver
settings, or select a CPU inference fallback.
EOF

section "Result"
echo "Preflight report written to: $REPORT"
echo "Upload this report for IREE/Peano pinning and the next safe build step."
