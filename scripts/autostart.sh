#!/usr/bin/env bash
# Starts ZERO with your session. Run once; "remove" undoes it.
set -Eeuo pipefail

unit="$HOME/.config/systemd/user/zero.service"
limit=/etc/systemd/system/user@.service.d/zero-memlock.conf

if [[ "${1:-}" == remove ]]; then
  systemctl --user disable --now zero.service || true
  rm -f -- "$unit"
  sudo rm -f -- "$limit"
  systemctl --user daemon-reload
  exit
fi

[[ -x "$HOME/.local/bin/zero" ]] || { echo "Run scripts/setup.sh first." >&2; exit 1; }

# The NPU buffers need locked memory.
sudo install -d "$(dirname "$limit")"
printf '[Service]\nLimitMEMLOCK=infinity\n' | sudo tee "$limit" >/dev/null

mkdir -p "$(dirname "$unit")"
[[ ! -f "$unit" ]] || cp -- "$unit" "$unit.bak"
# Output is dropped, so nothing is written to the disk while ZERO runs.
cat >"$unit" <<'UNIT'
[Unit]
Description=ZERO voice assistant
StartLimitIntervalSec=120
StartLimitBurst=10

[Service]
Environment=LD_LIBRARY_PATH=%h/.local/lib/xrt-compat
ExecStart=%h/.local/bin/zero daemon
Restart=on-failure
RestartSec=3
LimitMEMLOCK=infinity
StandardOutput=null
StandardError=null
# Apps that ZERO opened stay open when it stops.
KillMode=process

[Install]
WantedBy=default.target
UNIT

sudo systemctl daemon-reload
systemctl --user daemon-reload
systemctl --user enable zero.service
systemctl --user show-environment | grep -q '^DISPLAY=' ||
  echo "WARNING: systemd does not know DISPLAY; ZERO may not start. Tell Claude."
echo "Done. Log out and in (or reboot), then hold F8 for 2 seconds."
