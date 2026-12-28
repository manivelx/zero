# ZERO v1 on Phoenix XDNA1

Typed commands work without the NPU. Voice commands run one 256x256x256 bf16
matmul on the NPU; the CPU only extracts audio features, picks the top score and
applies the confidence threshold.

```fish
bash tools/zero-npu1/install.sh
zero do volume up
zero do open firefox
zero tune             # picks a recipe, then trains; never reads test rows
zero listen           # dry run
zero listen --run
```

New voice commands need samples, then another `zero tune`:

```fish
zero record brightness_up 20
zero record open:firefox 20
zero tune
```

## Speech-to-text test (CPU)

Checks a pretrained model (Parakeet TDT 0.6B v2, int8, CC-BY-4.0) on the
validation clips. It runs nothing and does not change `zero listen`.

```fish
bash tools/zero-npu1/install.sh
bash tools/zero-npu1/get-stt-model.sh
zero stt-eval
```

Parakeet runs on the CPU, so this is outside the NPU-only rule. The engine
(sherpa-onnx, ONNX Runtime) is C++ that Cargo downloads prebuilt; ZERO's own code
stays Rust.

Voice never shuts down or restarts. Scratch files stay in `$XDG_RUNTIME_DIR` (RAM).

For MRX or any desktop, bind a key to `~/.local/bin/zero listen --run`.

## Status

Tested in the cloud with a CPU standing in for `amdxdna`. The NPU run, microphone
and recognition accuracy are not yet verified on the owner's PC. This tool has no
acceptance gate, so check `zero listen` in dry run before using `--run`.
