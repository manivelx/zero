#!/usr/bin/env bash
# Builds ZERO and installs it to ~/.local/bin. Changes nothing else.
set -Eeuo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
cargo build --release --locked
install -Dm755 target/release/zero "$HOME/.local/bin/zero"
"$HOME/.local/bin/zero" doctor
