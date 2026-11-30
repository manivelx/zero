#!/usr/bin/env bash
# ZERO P0 read-only XDNA1/XRT diagnostic.
# Does not install packages, change permissions, reload modules, or modify firmware.
# Usage: bash scripts/zero-npu-diagnose.sh [--validate]
# --validate additionally runs xrt-smi validate when xrt-smi is available.

set -u

RUN_VALIDATE=0
if [[ ${1:-} == --validate && $# -eq 1 ]]; then
  RUN_VALIDATE=1
elif [[ $# -gt 0 ]]; then
  printf 'Usage: %s [--validate]\n' "$0" >&2
  exit 2
fi

section() { printf '\n========== %s ==========\n' "$1"; }
have() { command -v "$1" >/dev/null 2>&1; }

section 'TIME AND HOST'
date --iso-8601=seconds 2>/dev/null || date
uname -a
printf 'User: '; id -un
printf 'Groups: '; id -nG
printf 'Memlock limit: '; ulimit -l

section 'CPU AND MEMORY'
if have lscpu; then lscpu | grep -E 'Architecture|Model name|CPU\(s\)|Thread|Core|Socket' || true; fi
if have free; then free -h; fi

section 'NPU PCI DEVICE'
if have lspci; then
  lspci -nnk -d 1022:1502 || true
else
  echo 'lspci is not installed'
fi

section 'KERNEL DRIVER'
if [[ -d /sys/module/amdxdna ]]; then echo 'amdxdna module: LOADED'; else echo 'amdxdna module: NOT LOADED'; fi
if have lsmod; then lsmod | grep -E '^amdxdna|^gpu_sched' || true; fi
if have modinfo; then
  echo '-- module metadata --'
  modinfo amdxdna 2>&1 | grep -E '^(filename|version|srcversion|vermagic|firmware|parm):' || true
  echo '-- firmware names requested by module --'
  modinfo -F firmware amdxdna 2>/dev/null || true
fi
if [[ -r /sys/module/amdxdna/srcversion ]]; then printf 'Loaded module srcversion: '; cat /sys/module/amdxdna/srcversion; fi

section 'ACCELERATOR DEVICE AND ACCESS'
if [[ -e /dev/accel/accel0 ]]; then
  stat -c '%n owner=%U group=%G mode=%A major:minor=%t:%T' /dev/accel/accel0
  if [[ -r /dev/accel/accel0 && -w /dev/accel/accel0 ]]; then echo 'Current user access: READ/WRITE'; else echo 'Current user access: NO READ/WRITE'; fi
else
  echo '/dev/accel/accel0: MISSING'
fi
printf 'render group membership: '
if id -nG | tr ' ' '\n' | grep -Fxq render; then echo YES; else echo NO; fi

section 'INSTALLED XRT AND XDNA PACKAGES'
if have pacman; then
  for package in xrt xrt-base xrt-npu xrt-plugin-amdxdna amdxdna-driver python-xrt python-pyxrt; do
    pacman -Q "$package" 2>/dev/null || true
  done
else
  echo 'pacman not found'
fi

section 'XRT COMMANDS AND LIBRARIES'
if have xrt-smi; then
  printf 'xrt-smi: '; command -v xrt-smi
else
  echo 'xrt-smi: NOT FOUND in PATH'
fi
if have ldconfig; then
  ldconfig -p 2>/dev/null | grep -Ei 'libxrt|libvxdna|libxrt_driver_xdna|pyxrt' || true
fi
for libdir in /usr/lib /usr/lib64 /opt/xilinx/xrt/lib /opt/xilinx/xrt/lib64; do
  if [[ -d $libdir ]]; then
    find "$libdir" -maxdepth 1 \( -name 'libxrt*.so*' -o -name 'libvxdna*.so*' \) -print 2>/dev/null
  fi
done
if [[ -r /opt/xilinx/xrt/setup.sh ]]; then echo 'XRT setup script: /opt/xilinx/xrt/setup.sh exists (not sourced by this diagnostic)'; fi

section 'FIRMWARE FILES FOR PCI 1502'
for fwdir in /usr/lib/firmware/amdnpu/1502_00 /lib/firmware/amdnpu/1502_00; do
  if [[ -d $fwdir ]]; then
    echo "-- $fwdir --"
    find "$fwdir" -maxdepth 1 \( -type f -o -type l \) -printf '%f -> %l (%s bytes)\n' 2>/dev/null || ls -lah "$fwdir"
  fi
done

section 'XRT DEVICE EXAMINATION'
if have xrt-smi; then
  xrt-smi examine 2>&1
  EXAMINE_RC=$?
  echo "xrt-smi examine exit code: $EXAMINE_RC"
  if [[ $RUN_VALIDATE -eq 1 ]]; then
    section 'XRT VALIDATION (EXPLICITLY REQUESTED)'
    xrt-smi validate 2>&1
    echo "xrt-smi validate exit code: $?"
  fi
else
  echo 'Skipped: install/verify a compatible XRT userspace before attempting NPU enumeration.'
fi

section 'NPU KERNEL LOGS'
if have journalctl; then
  journalctl -k -b --no-pager 2>/dev/null | grep -Ei 'amdxdna|xdna|accel|npu' | tail -100 || true
fi

section 'ZERO P0 DIAGNOSTIC COMPLETE'
echo 'This script is read-only. No inference has been executed.'
echo 'Do not install or replace the kernel driver/firmware based only on this report.'