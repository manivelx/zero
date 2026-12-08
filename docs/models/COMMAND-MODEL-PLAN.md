# ZERO v1 Command Model — Training and Acceptance Plan

**Status:** experimental personal command model trained; no model is accepted. The latest 2026-12-08 train-only augmentation validation reached 40.00% macro accuracy but still severely overfits. Test evaluation, export and NPU inference were skipped. Public multi-speaker ASR is not integrated.  
**Active target:** AMD Phoenix XDNA1, IREE AMD-AIE, `npu1_4col`.

## Product behavior

The first model is a direct command classifier, not a speech-to-text system or conversational model. Start with explicit push-to-talk and a bounded command vocabulary. The live assistant currently uses a terminal Enter-to-speak trigger and captures only one utterance per trigger. A separate “Hey Zero” wake-word model is later work; it must also run entirely on the Phoenix NPU.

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
- Prefer legally reusable, already-existing multi-speaker Indian-English or accent-diverse speech resources where available. The owner has opted out of further recordings; do not request or collect additional owner samples. Keep public-model data independent of the private personal corpus.
- Include silence, non-command speech, near-miss phrases and environmental noise as negative/rejection examples.
- Split training, validation and test data by speaker/session to prevent leakage.
- Report per-class precision/recall, confusion matrix, false-accept and false-reject rates, rejection behavior and latency. Overall accuracy alone is insufficient.

## Audio feature contract

The feature pipeline must be deterministic, versioned and shared by training and inference. Freeze sample rate, channel conversion, framing/window/hop, normalization, feature dimensions, numeric type and quantization only after measuring the available PipeWire capture path and validating the chosen model frontend. The CPU may capture/resample and compute deterministic features; it may not perform learned inference.

## Model architecture and compiler gate

An MLP is the first low-risk candidate to prototype because the pinned IREE AMD-AIE source contains an experimental MLP example using `linalg.matmul`, bias addition and ReLU via `linalg.generic` (`experimental/delegate/mlp.mlir`). The source also contains convolution lowering/e2e samples, so a compact CNN remains an option if it offers better measured accuracy. These source examples establish compiler work in this area, not a successful execution of a ZERO model on this owner's NPU. Do not freeze the architecture before confirming the exact IREE AMD-AIE lowering/operator support. Prototype small candidate graphs and check:
- dense/matmul, bias, ReLU, optional convolution and activation lowering,
- normalization, softmax and reduction support; the pinned source has a Phoenix/NPU1 softmax microkernel, but the complete class-selection/rejection path still needs an explicit NPU test,
- static shapes and memory requirements,
- BF16/FP16/quantized precision behavior,
- complete compilation to `amd-aie` / `npu1_4col` / `amdxdna`.

Prefer a compact architecture with bounded static input/output shapes. If a graph operation is unsupported, redesign the model or lower it explicitly; never move a learned operation to CPU.

### Additional pinned compiler evidence — 2026-12-05

The pinned AMD-AIE source also contains f32 elementwise `linalg.generic` samples with `arith.cmpf` and `arith.select`, including `compiler/plugins/target/AMD-AIE/iree-amd-aie/Test/samples/matmul_elementwise_pack_peel_air_e2e.mlir`. This supports prototyping an input-dependent dispatch. It does not prove that the exact one-element i32 output fixture compiles or executes on this Phoenix host; that is the purpose of the separate dispatch smoke gate. The smoke fixture is not a learned model and does not satisfy the production post-processing requirement.

## Mandatory NPU-side post-processing

The pinned backend source includes an NPU1 softmax microkernel and compiler lowering support for softmax, but the source search did not establish a ready-made `argmax` operator path. Treat NPU-side top-class selection as a separate compiler gate: prototype a supported reduction or a dedicated NPU kernel and verify its placement and output on Phoenix. Do not use host-side argmax as a temporary fallback.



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
2. Audit legally reusable multi-speaker public datasets and pretrained speech models. Do not make additional owner recordings a prerequisite or mix the private personal corpus into the public model.
3. Build small static-shape graph candidates and validate IREE operator support.
4. Train and evaluate locally; retain speaker-independent test splits.
5. Export/translate into the supported IREE input dialect and compile the complete graph.
6. Prove NPU-side confidence/rejection/argmax and validate golden vectors on hardware.
7. Integrate the accepted model into the persistent Rust IREE runtime worker.

## Current hardware gate update — 2026-12-05

The owner has now compiled and dispatched an embedded-bias fused BF16 matmul + F32 bias operation through the Rust IREE adapter on the physical Phoenix NPU. The hardware report confirms 1,024 output elements, zero mismatches and zero maximum absolute error. This validates a useful dense-layer compiler/runtime primitive; it does not validate a trained command model, activation stack, confidence/rejection or final class selection.

The production runtime contract has also been corrected to expect exactly one i32 class ID from the model graph. The deterministic dispatch-smoke path retains its historical vector-output contract. This avoids making a production classifier replicate its selected class across an input-sized output tensor.

## Initial graph candidate — not frozen

Prototype a compact MLP with a deterministic fixed-shape feature frontend:

- 40 log-Mel bands and a bounded utterance window.
- Candidate temporal pooling to 32 ordered bins, yielding 1,280 input features.
- Dense 1,280 → 32, embedded bias and ReLU.
- Dense 32 → 9 class scores with embedded bias.
- NPU-side confidence/rejection and top-class selection.
- Exactly one i32 class ID returned to the host.

This is a compiler-oriented candidate only. The pooling window, input normalization, hidden width, numeric precision and even the MLP choice must be measured against genuine command recordings and checked against the pinned backend. No model weights or production label IDs are claimed by this plan.

Dataset provenance, licence decisions and the Rust-only training/export workflow are tracked in [DATASET-AND-TRAINING-PIPELINE.md](DATASET-AND-TRAINING-PIPELINE.md). The licence audit found that general open speech sources do not supply all required Indian-English ZERO command labels. Research-only/non-commercial command datasets are excluded unless their licensors grant appropriate additional rights. Real, consented command recordings remain necessary; generated speech will not be used.

## Pinned compiler evidence consulted

- MLP/matmul+bias+ReLU example: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/experimental/delegate/mlp.mlir
- NPU1 softmax microkernel: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/uKernels/npu1/chess/softmax.cc
- Softmax compiler lowering: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Transforms/AMDAIELowerToUKernels.cpp
- Convolution lowering sample: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Transforms/test/lowering_strategy_conv.mlir


## Temporal-moment frontend candidate — 2026-12-06

The current experimental frontend implementation is now `zero-logmel-temporal-moments-v1`, superseding the earlier 1,280-input feature proposal for the next validation experiment:

- Extract 40-band log-Mel frames using the same deterministic Rust DSP frontend.
- Divide each accepted utterance into eight ordered bins relative to its observed duration.
- Emit 40 per-band means and 40 population standard deviations per bin.
- Flatten [8, 80] to 640 F32 inputs; normalization, dense layers, rejection and class selection remain inside the Phoenix graph.
- Training, WAV evaluation, audio preparation and live microphone capture share the same extractor.

This is an experiment, not a frozen contract or an accuracy claim. Old `zero-logmel-experimental-v0` artifacts are incompatible. Validation-only comparison must use the original 180-train / 90-validation sessions, keep held-out test audio unread, and skip export/NPU dispatch. The new versioned contract is documented in [AUDIO-FEATURE-CONTRACT.md](AUDIO-FEATURE-CONTRACT.md).
