#!/usr/bin/env bash
# ZERO NPU userspace build preflight.
# Read-only: does not install packages, clone sources, alter limits, or touch drivers.
set -Eeuo pipefail

EXPECTED_DEVICE="1022:1502"
SYSFS="/sys/bus/pci/devices/0000:14:00.1"
DOWNLOADS="${HOME}/Downloads"

section() { printf '\n========== %s ==========\n' "$1"; }
have() { command -v "$1" >/dev/null 2>&1; }
report_cmd() {
  local cmd="$1"
  if have "$cmd"; then
    printf '%-14s %s\n' "$cmd" "$(command -v "$cmd")"
    case "$cmd" in
      cmake) cmake --version | head -n1 ;;
      ninja) ninja --version ;;
      gcc) gcc --version | head -n1 ;;
      g++) g++ --version | head -n1 ;;
      clang) clang --version | head -n1 ;;
      python) python --version 2>&1 ;;
      git) git --version ;;
      git-lfs) git lfs version 2>&1 || true ;;
    esac
  else
    printf '%-14s MISSING\n' "$cmd"
  fi
}

if [[ "${EUID}" -eq 0 ]]; then
  echo "ERROR: Run as the normal user, not root." >&2
  exit 2
fi

section "HOST IDENTITY"
date --iso-8601=seconds
uname -a
printf 'User: %s\n' "$(id -un)"
printf 'Kernel: %s\n' "$(uname -r)"
printf 'Memlock soft limit: '
ulimit -Sl 2>/dev/null || ulimit -l
printf 'Memlock hard limit: '
ulimit -Hl 2>/dev/null || true

section "NPU PRESERVATION CHECK"
if [[ -e "$SYSFS" ]]; then
  printf 'PCI device: '
  cat "$SYSFS/vendor" "$SYSFS/device" 2>/dev/null | tr '\n' ':'; echo
  printf 'Driver: '
  readlink -f "$SYSFS/driver" 2>/dev/null || echo "NOT BOUND"
  printf 'Firmware: '
  cat "$SYSFS/fw_version" 2>/dev/null || echo "UNAVAILABLE"
  printf 'Device family: '
  cat "$SYSFS/vbnv" 2>/dev/null || echo "UNAVAILABLE"
else
  echo "Expected NPU sysfs path not found: $SYSFS"
fi
printf '/dev/accel/accel0: '
if [[ -c /dev/accel/accel0 && -r /dev/accel/accel0 && -w /dev/accel/accel0 ]]; then
  stat -c 'present; owner=%U group=%G mode=%a' /dev/accel/accel0
else
  echo "missing or not read/write accessible"
fi
printf 'amdxdna module: '
if grep -q '^amdxdna ' /proc/modules; then echo "loaded"; else echo "not loaded"; fi

section "BUILD TOOLCHAIN"
for c in git git-lfs cmake ninja make gcc g++ clang python pkg-config tar zstd; do
  report_cmd "$c"
done

section "BUILD DEPENDENCY PACKAGE SNAPSHOT"
if have pacman; then
  for p in base-devel cmake ninja gcc clang boost boost-libs protobuf abseil-cpp \
           libdrm libelf libidn11 rapidjson pybind11 jq git-lfs zstd; do
    if pacman -Q "$p" >/dev/null 2>&1; then
      pacman -Q "$p"
    else
      printf '%-18s NOT INSTALLED\n' "$p"
    fi
  done
else
  echo "pacman not found"
fi

section "XRT STATE"
for c in xrt-smi xbutil; do
  if have "$c"; then printf '%s: %s\n' "$c" "$(command -v "$c")"; else printf '%s: not found\n' "$c"; fi
done
if have ldconfig; then
  ldconfig -p 2>/dev/null | grep -Ei 'libxrt|libvxdna|libxrt_driver_xdna' || echo "No XRT/XDNA libraries in ldconfig cache"
fi
pacman -Q xrt xrt-plugin-amdxdna xrt-base xrt-npu 2>&1 || true

section "WORKSPACE CAPACITY"
if [[ -d "$DOWNLOADS" ]]; then
  df -h "$DOWNLOADS"
  du -sh "$DOWNLOADS" 2>/dev/null || true
else
  echo "$DOWNLOADS does not exist"
fi
free -h

section "SAFETY SUMMARY"
echo "This diagnostic made no system changes."
echo "Target source pin: AMD xdna-driver tag 2.21.75 with its pinned XRT submodule."
echo "Build mode: userspace SHIM only (-nokmod); no DKMS, module reload, or firmware sync."
echo "No package installation or memlock configuration is part of this preflight."
