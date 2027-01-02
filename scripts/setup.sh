#!/usr/bin/env bash
# Builds and installs ZERO, and fetches what it needs once.
#   scripts/setup.sh            everything
#   scripts/setup.sh voice N    only redo the reply clips with voice N
set -Eeuo pipefail

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
data="$HOME/.local/share/zero"
sherpa="https://github.com/k2-fsa/sherpa-onnx/releases/download"
model_url="https://github.com/AbhiramJayasankar/ryzenai-npu-lab/releases/download/model-v1"
ort=onnxruntime-linux-x64-1.30.0
# Kokoro voice numbers: 2 bella, 3 heart, 7 nova.
voice=2
[[ -f "$data/voice/number" ]] && voice="$(<"$data/voice/number")"

fail() { echo "$*" >&2; exit 1; }

# download URL FILE SHA256
download() {
  [[ -f "$2" ]] && echo "$3  $2" | sha256sum -c --status && return
  curl -fL --progress-bar --retry 3 -o "$2.part" "$1"
  echo "$3  $2.part" | sha256sum -c --status || { rm -f -- "$2.part"; fail "checksum mismatch: $1"; }
  mv -- "$2.part" "$2"
}

# The reply clips are generated once; the voice model is then thrown away.
make_voice() {
  local work name text model
  work="$(mktemp -d "${TMPDIR:-/tmp}/zero-voice.XXXXXX")"
  trap 'rm -rf -- "${work:?}"' RETURN
  echo "Generating reply clips with voice $voice (downloads about 350 MB into RAM)"
  download "$sherpa/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared.tar.bz2" "$work/tool.tar.bz2" 941e4d2617bd6cc7a57c0b5db13d1066cecaf1972c500e885bbfd754d441f4d0
  download "$sherpa/tts-models/kokoro-multi-lang-v1_0.tar.bz2" "$work/voice.tar.bz2" 554078e536e7f426be00f3bda601307dbc26b3baa3607af962abe61fe167c25c
  tar -xjf "$work/tool.tar.bz2" -C "$work"
  tar -xjf "$work/voice.tar.bz2" -C "$work"
  tool="$work/sherpa-onnx-v2.0.4-linux-x64-shared"
  model="$work/kokoro-multi-lang-v1_0"
  mkdir -p "$data/voice"
  while IFS=$'\t' read -r name text; do
    LD_LIBRARY_PATH="$tool/lib" "$tool/bin/sherpa-onnx-offline-tts" \
      --kokoro-model="$model/model.onnx" --kokoro-voices="$model/voices.bin" \
      --kokoro-tokens="$model/tokens.txt" --kokoro-lexicon="$model/lexicon-us-en.txt" \
      --sid="$voice" --num-threads=4 --output-filename="$data/voice/$name.wav" "$text" \
      </dev/null >/dev/null 2>"$work/log" || { cat "$work/log" >&2; fail "voice generation failed"; }
  done < <("$HOME/.local/bin/zero" phrases)
  echo "$voice" >"$data/voice/number"
}

if [[ "${1:-}" == voice ]]; then
  [[ "${2:-}" =~ ^[0-9]+$ ]] || fail "usage: setup.sh voice NUMBER"
  voice="$2"
  make_voice
  exit
fi

# "Hey Zero": a small detector that runs on the CPU.
make_wake() {
  local work tool model name part
  work="$(mktemp -d "${TMPDIR:-/tmp}/zero-wake.XXXXXX")"
  trap 'rm -rf -- "${work:?}"' RETURN
  name=sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01
  download "$sherpa/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared.tar.bz2" "$work/tool.tar.bz2" 941e4d2617bd6cc7a57c0b5db13d1066cecaf1972c500e885bbfd754d441f4d0
  download "$sherpa/kws-models/$name.tar.bz2" "$work/model.tar.bz2" f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a
  tar -xjf "$work/tool.tar.bz2" -C "$work"
  tar -xjf "$work/model.tar.bz2" -C "$work"
  tool="$work/sherpa-onnx-v2.0.4-linux-x64-shared"
  model="$work/$name"
  mkdir -p "$data/wake"
  part=epoch-12-avg-2-chunk-16-left-64
  install -m644 "$model/encoder-$part.int8.onnx" "$data/wake/encoder.onnx"
  install -m644 "$model/decoder-$part.onnx" "$data/wake/decoder.onnx"
  install -m644 "$model/joiner-$part.int8.onnx" "$data/wake/joiner.onnx"
  install -m644 "$model/tokens.txt" "$repo/helpers/keywords.txt" "$data/wake/"
  install -m644 "$tool/lib/libsherpa-onnx-c-api.so" "$tool/lib/libonnxruntime.so" "$data/wake/"
  # shellcheck disable=SC2016  # $ORIGIN is for the loader, not the shell
  g++ -O2 -std=c++17 -I"$tool/include" "$repo/helpers/wake.cpp" -L"$data/wake" \
    -lsherpa-onnx-c-api -lonnxruntime -Wl,--disable-new-dtags,-rpath,'$ORIGIN' -o "$data/wake/zero-wake"
}

# The floating pill and the settings app (Qt 6, as MRX Desktop uses).
make_ui() {
  local work tools qmake
  qmake="$(command -v qmake6 || true)"
  if [[ -z "$qmake" ]] || ! pkg-config --exists Qt6Quick; then
    echo "Note: Qt 6 is not installed (qt6-base qt6-declarative); ZERO will use notifications."
    return
  fi
  work="$(mktemp -d)"
  trap 'rm -rf -- "${work:?}"' RETURN
  tools="$("$qmake" -query QT_HOST_LIBEXECS)"
  "$tools/moc" "$repo/helpers/ui.cpp" -o "$work/ui.moc"
  # shellcheck disable=SC2046  # the flags are separate words
  g++ -O2 -std=c++17 -fPIC -I"$work" "$repo/helpers/ui.cpp" -o "$work/zero-ui" $(pkg-config --cflags --libs Qt6Quick Qt6Qml Qt6Gui)
  install -Dm755 "$work/zero-ui" "$data/ui/zero-ui"
  install -m644 "$repo"/helpers/ui/*.qml "$data/ui/"
  mkdir -p "$HOME/.local/share/applications"
  cat >"$HOME/.local/share/applications/zero.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=ZERO
Comment=Voice assistant settings
Exec=$HOME/.local/bin/zero settings
Categories=Utility;Settings;
Terminal=false
DESKTOP
}

for program in g++ pw-cli cargo curl sha256sum tar bzip2 pw-cat pw-play notify-send xdotool; do
  command -v "$program" >/dev/null || fail "missing program: $program"
done
[[ -f /usr/include/xrt/xrt_hw_context.h ]] || fail "XRT is missing: install xrt and xrt-plugin-amdxdna"

mkdir -p "$data/lib" "$data/model"

if [[ ! -f "$data/lib/libonnxruntime.so" ]]; then
  work="$(mktemp -d)"
  download "https://github.com/microsoft/onnxruntime/releases/download/v1.30.0/$ort.tgz" "$work/ort.tgz" a5ed5a3cac51fbb2e90da632ae43d19212faaa20e76484e62bcb7c23ddb3b3fd
  tar -xzf "$work/ort.tgz" -C "$work"
  install -m755 "$work/$ort/lib/libonnxruntime.so.1.30.0" "$data/lib/libonnxruntime.so"
  rm -rf -- "${work:?}"
fi

while read -r sum name; do
  # Reuse the copy from the NPU test if it is there (no extra space on Btrfs).
  old="$HOME/zero-m0/model/$name"
  [[ -f "$data/model/$name" || ! -f "$old" ]] || cp --reflink=auto -- "$old" "$data/model/$name"
  download "$model_url/$name" "$data/model/$name" "$sum"
done <<'SUMS'
4a6c6e24101b5ecbdc21c8b40629772b60b5e24f754d82ab0897bdf17d842781 encoder.xclbin
6944b8aac78222c72f220b8dbc8fde2dfef150fd8bf476362806ff848a108cc0 insts_0.bin
159e9b5cfe1baaa8a20dad021c39ca7fe6b495327a0df38bed1dfadacacdcbe1 insts_1.bin
b436e7918ce5d08ed45a5d81a3b0e538bcde909a5e3bb23e7ced0d242718cbac ctrl.bin
b318812aa4f862e8af5e17ee12c574f5b37fa5250f53e8ceac59bf2535cd3aeb pos.bin
8e8ca1cd05cee7991de3e90de62a378427df440e19b6de923740f565325dcea9 weights.bin
1fabcab0b0c6a71b2521a9a970bb1d291a44d046eae34bcdbbdeb89330907e4e encoder_prefix.onnx
a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f nemo128.onnx
cbb52a07bd70ab5b67f8439d4b3cd8704b18467b4430bcacb5adabe154b8d191 decoder_joint-model.onnx
ec182b70dd42113aff6c5372c75cac58c952443eb22322f57bbd7f53977d497d vocab.txt
0b816029ec9e865de75bbd4c8046f0b93ab07a06233294f21d69f60da8c2716d manifest.json
SUMS

cargo build --release --locked --manifest-path "$repo/Cargo.toml"
install -Dm755 "$repo/target/release/zero" "$HOME/.local/bin/zero"

make_wake
make_ui
make_voice
# A running ZERO is still the old one.
systemctl --user try-restart zero.service 2>/dev/null || true
echo "ZERO is installed. Start it with: zero daemon"
[[ "$(ulimit -l)" == unlimited ]] || echo "Note: the NPU needs an unlimited memlock limit; see README.md."
