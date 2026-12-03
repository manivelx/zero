#!/usr/bin/env bash
# ZERO Phoenix XDNA1 feasibility inventory.
# Default/--once: read-only collection. No package installs, downloads, builds,
# device opens/ioctls, runtime probes, firmware changes, or inference.
# --install-timer / --uninstall-timer explicitly manage a weekly user timer.

set -u

SCRIPT_PATH="$(readlink -f -- "${BASH_SOURCE[0]}")"
REPO_ROOT="$(cd -- "$(dirname -- "$SCRIPT_PATH")/../.." && pwd -P)"
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/zero-diagnostics}"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
SERVICE_NAME="zero-npu-diagnostics.service"
TIMER_NAME="zero-npu-diagnostics.timer"

usage() {
  cat <<'USAGE'
Usage:
  bash scripts/diagnostics/zero-npu-feasibility.sh [--once]
  bash scripts/diagnostics/zero-npu-feasibility.sh --install-timer
  bash scripts/diagnostics/zero-npu-feasibility.sh --uninstall-timer

Default/--once collects a read-only report.
The optional systemd user timer runs the same collector weekly.
USAGE
}

have() { command -v "$1" >/dev/null 2>&1; }
section() { printf '\n========== %s ==========\n' "$1"; }
read_file() {
  local file="$1"
  if [[ -r "$file" ]]; then
    printf '%s: ' "$file"
    tr '\n' ' ' < "$file"
    printf '\n'
  else
    printf '%s: UNAVAILABLE\n' "$file"
  fi
}
run_readonly() {
  local label="$1"
  shift
  printf '\n--- %s ---\n' "$label"
  printf 'Command:'
  printf ' %q' "$@"
  printf '\n'
  "$@"
  local rc=$?
  printf '[exit=%s]\n' "$rc"
  return 0
}

install_timer() {
  if ! have systemctl || ! systemctl --user show-environment >/dev/null 2>&1; then
    echo "ERROR: a working systemd user manager is unavailable."
    echo "No timer was installed."
    return 2
  fi
  mkdir -p "$UNIT_DIR" || return 2
  local bash_bin
  bash_bin="$(command -v bash)" || return 2
  cat > "$UNIT_DIR/$SERVICE_NAME" <<UNIT
[Unit]
Description=ZERO read-only AMD Phoenix XDNA1 diagnostics

[Service]
Type=oneshot
ExecStart=$bash_bin "$SCRIPT_PATH" --once
UNIT
  cat > "$UNIT_DIR/$TIMER_NAME" <<'UNIT'
[Unit]
Description=Weekly ZERO AMD Phoenix XDNA1 diagnostics

[Timer]
OnCalendar=weekly
Persistent=true
RandomizedDelaySec=15m
Unit=zero-npu-diagnostics.service

[Install]
WantedBy=timers.target
UNIT
  if systemctl --user daemon-reload &&
     systemctl --user enable --now "$TIMER_NAME"; then
    echo "Installed weekly user timer: $TIMER_NAME"
    echo "Next run:"
    systemctl --user list-timers "$TIMER_NAME" --no-pager
    echo "Reports: $OUT_DIR"
    echo "The timer runs while your user systemd manager is active; no linger setting is changed."
    echo "Running the first inventory now:"
    "$bash_bin" "$SCRIPT_PATH" --once
    return $?
  fi
  echo "ERROR: timer files were written but systemd could not enable the timer."
  echo "Inspect: $UNIT_DIR/$SERVICE_NAME and $UNIT_DIR/$TIMER_NAME"
  return 1
}

uninstall_timer() {
  if have systemctl; then
    systemctl --user disable --now "$TIMER_NAME" >/dev/null 2>&1 || true
  fi
  rm -f -- "$UNIT_DIR/$TIMER_NAME" "$UNIT_DIR/$SERVICE_NAME"
  if have systemctl; then systemctl --user daemon-reload >/dev/null 2>&1 || true; fi
  echo "Removed ZERO diagnostic user timer and its unit files."
  echo "Existing diagnostic reports were not deleted."
}

MODE="${1:---once}"
case "$MODE" in
  --once) [[ $# -le 1 ]] || { usage >&2; exit 2; } ;;
  --install-timer) [[ $# -eq 1 ]] || { usage >&2; exit 2; }; install_timer; exit $? ;;
  --uninstall-timer) [[ $# -eq 1 ]] || { usage >&2; exit 2; }; uninstall_timer; exit 0 ;;
  -h|--help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac

if [[ "$EUID" -eq 0 ]]; then
  echo "ERROR: run as your normal user, not root." >&2
  exit 2
fi

mkdir -p "$OUT_DIR" || exit 2
STAMP="$(date +%Y%m%d-%H%M%S)"
LOG="$OUT_DIR/zero-npu-feasibility-$STAMP.log"

{
  echo "ZERO — AMD Phoenix XDNA1 feasibility inventory"
  echo "Started: $(date --iso-8601=seconds 2>/dev/null || date)"
  echo "Host: $(hostname 2>/dev/null || echo unknown)"
  echo "Kernel: $(uname -a 2>&1)"
  echo "Repository: $REPO_ROOT"
  echo "Report: $LOG"
  echo "Mode: read-only inventory; no device open/ioctl or inference"
  echo

  section "1. HOST AND RESOURCE BASELINE"
  id
  printf 'Memlock soft/hard: '
  ulimit -Sl 2>/dev/null || true
  ulimit -Hl 2>/dev/null || true
  if have lscpu; then lscpu | grep -E 'Architecture|Model name|CPU\(s\)|Thread|Core|Socket' || true; fi
  if have free; then free -h; fi
  if have df; then df -h "$HOME" 2>&1; fi

  section "2. EXPECTED PHOENIX PCI DEVICE"
  PCI_ROOT=/sys/bus/pci/devices
  FOUND=0
  if [[ -d "$PCI_ROOT" ]]; then
    for dev in "$PCI_ROOT"/*; do
      [[ -r "$dev/vendor" && -r "$dev/device" ]] || continue
      vendor="$(<"$dev/vendor")"
      device="$(<"$dev/device")"
      if [[ "$vendor" == "0x1022" && "$device" == "0x1502" ]]; then
        FOUND=1
        echo "PCI device: ${dev##*/}"
        read_file "$dev/vendor"
        read_file "$dev/device"
        read_file "$dev/class"
        read_file "$dev/revision"
        read_file "$dev/uevent"
        read_file "$dev/fw_version"
        read_file "$dev/vbnv"
        read_file "$dev/power/control"
        read_file "$dev/power/runtime_status"
        printf 'Driver link: '
        readlink -f "$dev/driver" 2>&1 || true
      fi
    done
  fi
  [[ "$FOUND" -eq 1 ]] || echo "Phoenix PCI ID 1022:1502 NOT FOUND in sysfs."
  if have lspci; then run_readonly "lspci Phoenix device" lspci -nnk -d 1022:1502; else echo "lspci: not installed"; fi

  section "3. ACCELERATOR NODE AND SYSFS"
  for path in /dev/accel/accel0 /sys/class/accel/accel0 /sys/class/accel/accel0/device; do
    if [[ -e "$path" ]]; then
      ls -ld "$path"
      if [[ -c "$path" ]]; then stat -c '%n type=char owner=%U group=%G mode=%a major:minor=%t:%T' "$path"; fi
    else
      echo "MISSING: $path"
    fi
  done
  if [[ -e /dev/accel/accel0 ]]; then
    [[ -r /dev/accel/accel0 ]] && echo "Device read permission: yes" || echo "Device read permission: no"
    [[ -w /dev/accel/accel0 ]] && echo "Device write permission: yes" || echo "Device write permission: no"
  fi
  printf 'Groups: '; id -nG

  section "4. DRIVER AND KERNEL"
  if [[ -d /sys/module/amdxdna ]]; then echo "amdxdna module: LOADED"; else echo "amdxdna module: NOT LOADED"; fi
  if have lsmod; then lsmod | grep -E '^amdxdna|^gpu_sched' || true; fi
  if have modinfo; then
    modinfo amdxdna 2>&1 | grep -E '^(filename|version|srcversion|vermagic|firmware|parm):' || true
    echo "Firmware requested by module:"
    modinfo -F firmware amdxdna 2>/dev/null || true
  else
    echo "modinfo: not installed"
  fi
  read_file /sys/module/amdxdna/srcversion
  read_file /proc/cmdline

  section "5. FIRMWARE INVENTORY"
  for fwdir in /usr/lib/firmware/amdnpu/1502_00 /lib/firmware/amdnpu/1502_00; do
    if [[ -d "$fwdir" ]]; then
      echo "-- $fwdir --"
      find "$fwdir" -maxdepth 1 \( -type f -o -type l \) -printf '%f -> %l (%s bytes)\n' 2>&1 | sort
    fi
  done

  section "6. INSTALLED NPU/XRT RUNTIME PACKAGES"
  if have pacman; then
    for pkg in xrt xrt-base xrt-npu xrt-plugin-amdxdna amdxdna-driver python-xrt python-pyxrt; do
      pacman -Q "$pkg" 2>&1 || true
    done
  else
    echo "pacman: not found"
  fi
  for cmd in xrt-smi xbutil xrt-info; do
    if have "$cmd"; then printf '%s: %s\n' "$cmd" "$(command -v "$cmd")"; else printf '%s: NOT FOUND\n' "$cmd"; fi
  done
  if have ldconfig; then
    ldconfig -p 2>/dev/null | grep -Ei 'libxrt|libvxdna|libxrt_driver_xdna|libamdxdna' || echo "No matching XRT/XDNA libraries in ldconfig cache."
  fi
  for libdir in /usr/lib /usr/lib64 /opt/xilinx/xrt/lib /opt/xilinx/xrt/lib64; do
    [[ -d "$libdir" ]] || continue
    find "$libdir" -maxdepth 1 \( -name 'libxrt*.so*' -o -name 'libvxdna*.so*' -o -name 'libamdxdna*.so*' \) -print 2>/dev/null
  done

  section "7. RUST TOOLCHAIN AND ZERO PROBE"
  for cmd in rustc cargo; do
    if have "$cmd"; then "$cmd" --version; else echo "$cmd: NOT FOUND"; fi
  done
  for probe in "$REPO_ROOT/target/debug/zero-npu-probe" "$REPO_ROOT/target/release/zero-npu-probe"; do
    if [[ -x "$probe" ]]; then
      echo "Existing probe binary: $probe"
      sha256sum "$probe"
      echo "Running existing probe in default sysfs-only mode (no ioctl):"
      "$probe" 2>&1
      echo "Probe exit code: $?"
      break
    fi
  done
  if [[ ! -x "$REPO_ROOT/target/debug/zero-npu-probe" && ! -x "$REPO_ROOT/target/release/zero-npu-probe" ]]; then
    echo "ZERO probe binary not built; skipped. This collector will not build it or download dependencies."
  fi

  section "8. RECENT NPU KERNEL MESSAGES"
  if have journalctl; then
    journalctl -k -b --no-pager 2>&1 | grep -Ei '(^|[^[:alpha:]])(amdxdna|xdna|accel|npu|aie)([^[:alpha:]]|$)' | tail -n 120 || true
  else
    echo "journalctl: not found"
  fi

  section "9. REPOSITORY REVISION (NO FETCH)"
  if have git && [[ -d "$REPO_ROOT/.git" ]]; then
    git -C "$REPO_ROOT" rev-parse --abbrev-ref HEAD 2>&1
    git -C "$REPO_ROOT" rev-parse HEAD 2>&1
    git -C "$REPO_ROOT" status --short 2>&1
  else
    echo "Git worktree metadata unavailable."
  fi

  section "10. INTERPRETATION AND SAFETY"
  cat <<'NOTES'
This report is an inventory, not an NPU execution test.
It does not open /dev/accel, issue ioctls, resume the NPU, create BO/HWCTX,
configure a CU, submit commands, load firmware, build code, install packages,
download files, or run inference.
Missing optional tools are recorded as unavailable; they are not installed.
The Rust probe, if already built, is run only in its default sysfs-only mode.
A successful collector exit does not mean every individual probe passed.
NOTES
  echo
  echo "Finished: $(date --iso-8601=seconds 2>/dev/null || date)"
} >"$LOG" 2>&1
STATUS=$?

echo "ZERO NPU inventory exit code: $STATUS"
echo "Full report: $LOG"
echo "----- summary -----"
grep -E 'Phoenix PCI ID|PCI device:|amdxdna module:|/dev/accel/accel0|Firmware|XRT|probe binary|Probe exit code|collector exit|MISSING|NOT FOUND' "$LOG" | tail -n 35 || true
exit "$STATUS"
