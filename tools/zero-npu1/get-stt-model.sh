#!/usr/bin/env bash
# One-time download of the speech model (about 480 MB, 630 MB unpacked).
set -Eeuo pipefail
name=sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8
dir="$HOME/.local/share/zero/stt"
[[ -f "$dir/$name/encoder.int8.onnx" ]] && { echo "Already downloaded."; exit 0; }
mkdir -p "$dir"
cd "$dir"
curl -fL -C - -o "$name.tar.bz2" \
  "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/$name.tar.bz2"
echo "32138e576b4f074155bb3c51f3a7c242c741948b5fce2c6e670cfbf43ccd4775  $name.tar.bz2" | sha256sum -c -
tar xjf "$name.tar.bz2"
rm "$name.tar.bz2"
echo "Speech model ready."
