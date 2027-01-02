#!/usr/bin/env bash
# Makes a long press on a Bluetooth headset wake ZERO.
#   scripts/headset.sh          turn it on (asks for sudo)
#   scripts/headset.sh remove   undo
set -Eeuo pipefail

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
program=/usr/local/lib/zero/zero-headset
unit=/etc/systemd/system/zero-headset.service

fail() { echo "$*" >&2; exit 1; }
[[ $EUID -ne 0 ]] || fail "run this as yourself, not with sudo"

if [[ "${1:-}" == remove ]]; then
  sudo systemctl disable --now zero-headset.service || true
  sudo rm -f -- "$unit" "$program"
  sudo systemctl daemon-reload
  echo "The headset button no longer wakes ZERO."
  exit
fi

command -v g++ >/dev/null || fail "missing program: g++"
work="$(mktemp -d)"
trap 'rm -rf -- "${work:?}"' EXIT
g++ -O2 -std=c++17 -Wall "$repo/helpers/headset.cpp" -o "$work/zero-headset"
# Root-owned: a program allowed to read Bluetooth must not be changeable by others.
sudo install -Dm755 "$work/zero-headset" "$program"

sudo tee "$unit" >/dev/null <<UNIT
[Unit]
Description=ZERO headset button
After=bluetooth.service

[Service]
ExecStart=$program /run/user/$(id -u)/zero.sock
User=$(id -un)
AmbientCapabilities=CAP_NET_RAW
CapabilityBoundingSet=CAP_NET_RAW
NoNewPrivileges=yes
ProtectSystem=strict
RestrictAddressFamilies=AF_BLUETOOTH AF_UNIX
Restart=on-failure
RestartSec=5
StandardOutput=null

[Install]
WantedBy=multi-user.target
UNIT
sudo systemctl daemon-reload
sudo systemctl enable zero-headset.service
sudo systemctl restart zero-headset.service
sleep 1
systemctl is-active --quiet zero-headset.service || fail "it did not start: journalctl -u zero-headset"
echo "Long-press the headset button to wake ZERO."
