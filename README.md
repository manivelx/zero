# ZERO — Personal Cross-Platform Voice Assistant

ZERO is a local-first, direct voice-command assistant with a shared Rust application core. The first product build targets CachyOS/Linux and AMD Phoenix XDNA1. Windows remains reserved future work; its adapter is not being implemented now.

## Development strategy

The first complete ZERO build uses the existing IREE AMD-AIE compiler/runtime and Peano / LLVM-AIE while keeping ZERO's application, core, typed intents, safety policy, skills and orchestration in Rust.

- IREE AMD-AIE source pin: `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- IREE submodule pin: `26083307b8753a11870b8caf590afea15c9429fa`.
- Phoenix target: `npu1_4col`.
- Runtime HAL: explicit `amdxdna`.
- Product integration: Rust FFI to IREE's native C runtime API; the adapter is implemented behind opt-in features. An earlier adapter revision was linked against the owner's local shared runtime and opened/cleaned up the Phoenix device. Subsequent persistent input-buffer/H2D and input-view validation changes have passed pinned-header CI compilation, but must be re-linked and exercised against the installed runtime on the owner PC. Full command-model VMFB loading and learned inference remain pending.

The previous fully Rust-only compiler/runtime research is preserved on branch `rust-only`. After the hybrid ZERO is complete and validated, the Rust-only toolchain can be resumed as a separate phase. See [ADR-0001](docs/decisions/ADR-0001-hybrid-npu-toolchain.md).

## Product and inference invariants

- ZERO v1 is a direct command assistant, not a conversational AI.
- Indian English first; Tamil is deferred.
- AMD Phoenix XDNA1 / NPU1 is the only active inference device.
- Every learned operation must run on the NPU: this includes speech recognition and token decoding, any command or wake-word model, and learned confidence/rejection or class selection.
- CPU is limited to deterministic host work such as microphone capture, audio framing/DSP, typed Rust parsing, routing, policy, IPC and OS actions. It must not run learned inference.
- No CPU, NVIDIA GT 740, CUDA, ROCm, Vulkan or software-inference fallback. Missing NPU/runtime/model or failed dispatch must fail closed.
- Windows adapter and other NPU backends are future work.
- Do not change the host kernel, driver, firmware, boot, permissions, udev or desktop configuration without separate owner approval.

## Hardware evidence — 2026-12-04

The owner successfully executed a deterministic BF16 256×256×256 matrix multiplication through IREE's explicit `amdxdna` HAL on the actual Phoenix NPU (`1022:1502`, BDF `0000:14:00.1`, driver `amdxdna`). The e2e runner returned `RESULT=PASS`, `NPU_EXECUTION=SUCCESS`, exit code 0, targeting `npu1_4col` with a 4×4 grid.

**Numerical validation:** at the pinned IREE revision, `iree_test_utils_max_elements_to_check()` explicitly documents that a value of `0` checks all elements. Therefore the owner's `--max_elements_to_check=0` run performed full element-by-element comparison against the generated reference and passed. This proves the matmul workload's NPU execution and numerical correctness. It is not a ZERO command-model inference or end-to-end voice assistant test.

A second owner-run hardware milestone on 2026-12-05 compiled and dispatched a deterministic fused BF16 matmul + embedded F32 bias fixture through the Rust IREE adapter on the physical Phoenix NPU. The 1×1-core fixture returned 1,024 outputs with `MAX_ABS_ERROR=0`, `MISMATCH_COUNT=0`, and `NPU_EXECUTION=SUCCESS`. This validates that fused fixture only; it does not prove the learned command graph, normalization, rejection, or final class selection.

Recorded owner host: Ryzen 7 8700F, firmware 1.5.2.380, CachyOS kernel family 6.18.66-*-cachyos-lts.

## v1 product scope

- Push-to-talk command flow first; wake phrase “Hey Zero” is a separate later NPU-only model.
- Indian-English direct command classification; no transcript is required.
- Typed allowlisted operations, exact-action confirmation for destructive/power operations, and OS-managed administrator authentication.
- Local generated beep feedback; no external TTS or unverified prerecorded voice assets are used in v1.
- No LLM dependency or external API in v1.

## Current implementation

- Rust NPU identity/fail-closed contract.
- Rust Phoenix backend bridge into the fail-closed NPU engine, with explicit `amdxdna`, `npu1_4col`, 4×4 geometry, model-contract checks, input-shape/class-range validation, and NPU-side final class selection.
- Rust typed intent mapping, command router, a conservative English transcript-to-intent parser for a future ASR frontend, exact-action confirmation, plus an allowlisted Linux skill executor using fixed commands/arguments without a shell. LockScreen now verifies logind `LockedHint=yes`; the owner's Quickshell/X11 session integration still needs host validation. Transcript routing is not yet connected to a speech-recognition model.
- Deterministic Rust audio preprocessing (mono downmix, resampling, log-Mel, streaming energy VAD/endpointing and fixed-shape feature packing); PipeWire raw capture uses a persistent `pw-cat` process with bounded buffering and fail-closed overflow/truncated-stream handling. Owner-side device validation and end-to-end integration remain pending.
- Native Rust-to-IREE C API adapter is implemented; local host build/link and physical Phoenix device initialization/cleanup have passed.
- Rust command-model trainer, PipeWire/VAD recording collector, provenance metadata, SHA-256 artifact manifest, held-out evaluator and live push-to-talk assistant/isolated NPU worker are implemented. The trainer also has an opt-in deterministic feature-augmentation path applied only to training samples; it is disabled by default. The owner ran one validation-only experiment on 2026-12-08: best validation accuracy was 40.00%, with severe overfitting; test evaluation, export and NPU inference were skipped. The assistant binary and launcher both default to dry-run; explicit live execution requires a verified acceptance record and a launcher-set process marker. CI #1622 passed both jobs for this safety gate. CI #1627 passed both jobs for the PipeWire overflow/EOF hardening. CI #1647 passed both jobs for the train-only augmentation implementation and its deterministic tests.
- The Rust trainer emits an MLP graph with NPU-embedded normalization, learned dense layers, top-two margin rejection and final class selection. The 2026-12-08 owner acceptance passed generic Phoenix NPU smoke and native IREE adapter link checks, but the complete ZERO command graph has not yet passed the pinned Phoenix compiler or physical NPU dispatch.
- A private owner-voice corpus has been collected; no further owner recording is required. Its experimental command model is preserved for the personal-only track. It is not yet accurate enough for production and has not passed full Phoenix command-model inference. A separate multi-speaker model is required for the public release; the owner's recordings are not a dependency. Microphone, full VMFB inference, dry-run voice loop and end-to-end Linux skill validation require the owner's CachyOS PC.

## Licensing

ZERO-authored project source is licensed under [Apache-2.0](LICENSE). This permissive licence includes an explicit patent grant and requires preservation of applicable notices and licence terms. Third-party dependencies, datasets, pretrained models, tokenizers and audio assets retain their own licences. The owner's private personal voice corpus and personal model artifacts are excluded from the public repository. See [licensing status](docs/LICENSING-STATUS.md).


## Development

- [Current status](docs/STATUS.md)
- [Hybrid development plan](docs/development/PLAN.md)
- [Hybrid build checklist](docs/development/HYBRID-BUILD-CHECKLIST.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Owner decisions](docs/USER-DECISIONS.md)
- [ADR-0001: hybrid first build](docs/decisions/ADR-0001-hybrid-npu-toolchain.md)
- [IREE C API integration audit](docs/research/IREE-C-API-RUST-INTEGRATION.md)
- [Command model plan](docs/models/COMMAND-MODEL-PLAN.md)
- [Personal and open-speaker model strategy](docs/models/OPEN-SPEAKER-GENERALIZATION-PLAN.md)
- [Public ASR feasibility on Phoenix XDNA1](docs/research/2026-12-07-public-asr-phoenix-feasibility.md)
- [Experimental audio feature contract](docs/models/AUDIO-FEATURE-CONTRACT.md)
- [Linux skill adapter](docs/development/LINUX-SKILLS.md)
- [Phoenix IREE NPU smoke](docs/npu/PHOENIX-IREE-SMOKE.md)
- [Integrity-bound ZERO command-model compile gate](scripts/npu/phoenix-compile-zero-command-model.sh)
- [One-shot owner acceptance script](scripts/build/zero-owner-acceptance.sh)
- [Read-only native IREE runtime audit](scripts/diagnostics/zero-iree-runtime-prerequisites.sh)
- [Build the linkable shared IREE runtime](scripts/build/zero-build-iree-runtime-shared.sh)
- [Rust-only artifact research (preserved branch)](https://github.com/manivelx/zero/tree/rust-only)
- [P0 acceptance test plan](docs/P0-TEST-PLAN.md)
