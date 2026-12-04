# ZERO v1 Command Model — Training and Acceptance Plan

**Status:** specification in progress; no trained ZERO model is present yet.  
**Active target:** AMD Phoenix XDNA1, IREE AMD-AIE, `npu1_4col`.

## Product behavior

The first model is a direct command classifier, not a speech-to-text system or conversational model. Start with explicit push-to-talk and a bounded command vocabulary. A separate “Hey Zero” wake-word model is later work; it must also run entirely on the Phoenix NPU.

The current `zero-core` class-to-intent mapping is a development fixture only. It must not be treated as the production model label map or enabled for real OS actions until a versioned trained model manifest and golden vectors are committed.

## Initial command vocabulary

Candidate intents:
- `unknown` / reject
- `show_time`
- `media_play_pause`
- `volume_up`
- `volume_down`
- `open_terminal`
- `lock_screen`
- `shutdown`
- `restart`

This list is a starting scope, not a frozen label index. IDs will be assigned only in the versioned model manifest. Shutdown and restart require a fresh confirmation tied to the exact pending intent; recognition must never become arbitrary shell text.

## Data and evaluation

- Use only locally stored datasets and user-approved recordings; no external inference API.
- Review dataset licence, provenance and redistribution conditions before inclusion.
- Public command-speech datasets may provide an initial base, but must not be assumed to represent Indian-English pronunciation.
- Include locally collected Indian-English examples with explicit consent, multiple speakers where available, normal speaking rates, microphone distances and realistic background noise.
- Include silence, non-command speech, near-miss phrases and environmental noise as negative/rejection examples.
- Split training, validation and test data by speaker/session to prevent leakage.
- Report per-class precision/recall, confusion matrix, false-accept and false-reject rates, rejection behavior and latency. Overall accuracy alone is insufficient.

## Audio feature contract

The feature pipeline must be deterministic, versioned and shared by training and inference. Freeze sample rate, channel conversion, framing/window/hop, normalization, feature dimensions, numeric type and quantization only after measuring the available PipeWire capture path and validating the chosen model frontend. The CPU may capture/resample and compute deterministic features; it may not perform learned inference.

## Model architecture and compiler gate

Do not freeze a CNN/MLP architecture before confirming the exact IREE AMD-AIE lowering/operator support. Prototype small candidate graphs and check:
- convolution/dense/matmul and activation lowering,
- normalization and reduction support,
- static shapes and memory requirements,
- BF16/FP16/quantized precision behavior,
- complete compilation to `amd-aie` / `npu1_4col` / `amdxdna`.

Prefer a compact architecture with bounded static input/output shapes. If a graph operation is unsupported, redesign the model or lower it explicitly; never move a learned operation to CPU.

## Mandatory NPU-side post-processing

The compiled model graph must perform all learned layers and activations, plus confidence/rejection calculation and final class selection. The host receives only a bounded class ID. It must not read logits, compute softmax, calculate confidence, apply a threshold or run argmax.

## Artifact and validation requirements

Every model release must include:
- immutable model version and SHA-256,
- training-data provenance/licence record,
- feature-contract version,
- ordered class-label manifest,
- compiler/toolchain and target pins,
- representative golden feature inputs and expected class IDs,
- per-class evaluation report,
- proof that the full graph compiles and dispatches through `amdxdna`,
- element-by-element or class-by-class output agreement against the golden set.

A model is not accepted merely because a VMFB compiles or a device buffer is allocated. It must execute on Phoenix and return correct final class IDs with no CPU/GPU fallback.

## Work sequence

1. Freeze the label vocabulary and versioned audio feature contract.
2. Audit compatible public data and prepare a consented Indian-English recording set.
3. Build small static-shape graph candidates and validate IREE operator support.
4. Train and evaluate locally; retain speaker-independent test splits.
5. Export/translate into the supported IREE input dialect and compile the complete graph.
6. Prove NPU-side confidence/rejection/argmax and validate golden vectors on hardware.
7. Integrate the accepted model into the persistent Rust IREE runtime worker.
