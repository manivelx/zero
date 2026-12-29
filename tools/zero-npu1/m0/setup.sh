#!/usr/bin/env bash
# Stage M0 setup. Writes only inside ~/zero-m0 (about 1.5 GB), once.
set -Eeuo pipefail

root="$HOME/zero-m0"
lab_url="https://github.com/AbhiramJayasankar/ryzenai-npu-lab"
lab_commit=438f9259a542b64b6466ab7308b6dbf22561a965

mkdir -p "$root/model"

# Someone else's MIT-licensed NPU code, pinned to the commit that was read.
if [[ ! -d "$root/lab/.git" ]]; then
  git init -q "$root/lab"
  git -C "$root/lab" fetch -q --depth 1 "$lab_url" "$lab_commit"
  git -C "$root/lab" checkout -q FETCH_HEAD
fi
[[ "$(git -C "$root/lab" rev-parse HEAD)" == "$lab_commit" ]] || { echo "lab code is at the wrong commit"; exit 1; }
[[ -z "$(git -C "$root/lab" status --porcelain)" ]] || { echo "lab code has been modified"; exit 1; }

# pyxrt comes from the system xrt package, the rest from pinned wheels.
[[ -x "$root/venv/bin/python" ]] || python -m venv --system-site-packages "$root/venv"
"$root/venv/bin/python" -m pip install -q --only-binary=:all: \
  numpy==2.5.3 onnxruntime==1.30.0 ml_dtypes==0.6.0

cd "$root/model"
while read -r sum name; do
  if [[ -f "$name" ]] && echo "$sum  $name" | sha256sum -c --status; then
    echo "have $name"
    continue
  fi
  echo "downloading $name"
  curl -fL --progress-bar --retry 3 -C - -o "$name.part" "$lab_url/releases/download/model-v1/$name"
  echo "$sum  $name.part" | sha256sum -c --status || { rm -f "$name.part"; echo "checksum mismatch: $name"; exit 1; }
  mv "$name.part" "$name"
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
echo "M0 setup done."
