# Public multi-speaker ASR feasibility for Phoenix XDNA1

**Research date:** 2026-12-07  
**Purpose:** identify a path for a public ZERO model that does not depend on the owner's voice recordings.  
**Decision:** no candidate is approved for product integration yet.

## Product constraints

The public model must work for different speakers and accents, run locally, have a compatible redistribution licence, preserve ZERO's Rust application boundary, and satisfy the project's current rule that every learned inference operation runs on the Phoenix XDNA1 NPU. The owner has opted out of further recording. The personal voice model and its private corpus remain a separate track.

## Candidate A — Moonshine English streaming

The current Moonshine model catalogue lists an English Tiny Streaming model with 34 million parameters and an MIT licence. It also lists 26M/58M older English Tiny/Base models and a 123M/245M streaming family. This is a useful compact, pretrained multi-speaker ASR candidate for a deterministic text-to-intent architecture.

**Advantages**
- Pretrained speech recognition avoids requiring ZERO-specific recordings for every speaker or command paraphrase.
- The current English streaming Tiny model is comparatively small (34M parameters).
- The catalogue identifies the current streaming model as MIT licensed.

**Unresolved gates**
- No evidence found that this model has been compiled for Phoenix XDNA1 or IREE AMD-AIE.
- The model catalogue does not establish the training speaker count or demographic/accent composition; do not assume speaker diversity from the model name alone.
- No verified Indian-English-specific evaluation result was found in the catalogue.
- The model/runtime integration path must be reviewed; the upstream implementation is ONNX Runtime-oriented, not a Rust/IREE Phoenix implementation.
- The complete learned graph, including any decoding-related learned operations, must execute on the NPU under ZERO's current inference invariant.

**Decision:** shortlist for an isolated compiler/operator feasibility investigation only. Do not integrate an ONNX Runtime CPU fallback or claim Indian-English support from generic English results.

Source: https://github.com/moonshine-ai/moonshine/blob/main/docs/models/available-models.md

## Candidate B — Whisper encoder on Phoenix XDNA1 (community reference)

The public `drakosha/whisper-xdna` project reports running Whisper's encoder on an XDNA1 Phoenix/Hawk Point NPU under Linux. It documents a whisper-tiny golden/transcription comparison and a larger encoder path.

**What it proves**
- There is a community-reported Linux/XDNA1 route for substantial transformer encoder workloads.
- The work provides valuable AIE2 kernel, dataflow, numerical-accuracy and performance research for Phoenix.

**Why it is not a ZERO drop-in**
- Its runtime is Python-driven and uses XRT + MLIR-AIE/IRON + Peano, not ZERO's pinned IREE C-API runtime.
- It uses C++ AIE2 kernels.
- Its Whisper decoder remains on the CPU. The repository explicitly describes the decoder as CPU-resident and autoregressive.
- It has fallback behavior to host execution in some paths.
- The reported accuracy evidence is limited; its own known-limits section says large-v3 transcription was checked on three clips and that a larger corpus with CER/WER would be stronger evidence.

These differences conflict with ZERO's current requirements for a Rust application/runtime integration, no learned CPU fallback, and complete learned inference on the NPU.

**Decision:** research reference only. Do not copy its Python/C++ product stack, adopt its XRT runtime, or weaken ZERO's fail-closed NPU-only rule without a separate architecture decision.

Source: https://github.com/drakosha/whisper-xdna

## Candidate C — AMD Ryzen AI Whisper example

AMD publishes a Whisper ASR example using the Ryzen AI SDK, ONNX export and the Vitis AI execution provider. The cited AMD performance article describes its benchmark platform as a Ryzen AI 9 HX 370 running Windows 11. That is not evidence of compatibility with the owner's CachyOS Phoenix XDNA1 + IREE environment.

**Decision:** useful reference for model export/evaluation, but not the selected Linux/Phoenix product path.

Sources:
- https://www.amd.com/en/developer/resources/technical-articles/2025/unlocking-on-device-asr-with-whisper-on-ryzen-ai-npus.html
- https://github.com/amd/RyzenAI-SW/tree/main/Demos/ASR/Whisper

## Architecture recommendation

Keep the two tracks separate:

1. **Personal track:** retain the current nine-class model, corpus, validation results and local artifacts. No more owner recording. The current candidate is not accurate enough for live actions.
2. **Public track:** evaluate a pretrained multi-speaker ASR model (Moonshine Tiny Streaming is a compact candidate) followed by a Rust deterministic intent parser. This is preferable to training a public nine-class acoustic classifier from the owner's private voice samples.

The ASR route is only acceptable if the entire learned model path, including learned decoder operations, can run on Phoenix. If the compiler cannot support the complete model, do not silently move the decoder to CPU or call a CPU/remote model instead. Either research an NPU-resident decoder, select another fully NPU-compatible model, or record a no-go decision.

## Next engineering gates

1. Pin the exact model revision and licence, including all model-weight and tokenizer assets.
2. Inspect its graph, operators, dynamic-shape behavior, attention/cache requirements and quantization needs.
3. Build a compiler-only minimal graph for Phoenix using the already pinned toolchain. Do not load the model on hardware until compile-only evidence exists.
4. Verify full graph placement; explicitly reject any host-side learned inference.
5. Measure Indian-English recognition on a legally reusable, speaker-disjoint evaluation corpus. Do not claim regional accuracy without this evidence.
6. Add a Rust text-to-intent parser with adversarial/ambiguous phrase tests and strict confirmation for destructive actions.
7. Only after the compiler and quality gates pass, integrate the model into the existing bounded worker and run physical NPU acceptance.

No model is accepted by this research note. No user audio, new recordings, or private corpus files were uploaded or added to the repository.
