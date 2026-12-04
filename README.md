# ZERO — Personal Cross-Platform Voice Assistant

ZERO is a local-first, direct voice-command assistant with a shared Rust application core. The first complete build targets CachyOS/Linux and AMD Phoenix XDNA1. Windows is reserved for future work; its adapter is not being implemented now.

## Development strategy

The first complete ZERO build uses an existing NPU compiler/runtime while keeping ZERO's own application logic in Rust.

**Primary toolchain candidate for Phoenix:**
- [IREE AMD-AIE](https://github.com/nod-ai/iree-amd-aie) compiler and runtime plugin.
- Peano / LLVM-AIE for AIE2 tile code generation.
- IREE's `amdxdna` HAL for the in-tree Linux `amdxdna` driver. The Phoenix target is `npu1_4col`.
- Rust application integration through IREE's documented C runtime API, subject to ABI and lifetime audit.

This is the leading route because the repository already has IREE AMD-AIE compile-only Phoenix artifacts and extensive source/ABI research. The existing HAL is separate from the XRT C API path previously found insufficient for the MLIR-AIE executor. Existing Phoenix hardware reports provide a useful compatibility lead, but they do not prove compatibility with this owner's exact CachyOS kernel and firmware.

**Alternative:** Xilinx MLIR-AIE / IRON + Peano. HRX / `libhrx` is an experimental alternate runtime candidate; its current runbook is XDNA2-oriented, so it is not assumed to support this Phoenix NPU.

The previous fully Rust-only compiler/runtime implementation is preserved on branch `rust-only`. After the hybrid ZERO is complete and validated on the NPU, the Rust-only toolchain can be resumed as a separate phase. See [ADR-0001](docs/decisions/ADR-0001-hybrid-npu-toolchain.md).

## Product and inference invariants

- ZERO v1 is a direct command assistant, not a conversational AI.
- Indian English first; Tamil is deferred.
- AMD Phoenix XDNA1 / NPU1 is the only active inference device.
- Every learned inference operation, including confidence/rejection and final class selection, must run on the NPU.
- CPU is limited to deterministic audio capture/DSP/features, routing, policy, IPC and OS actions.
- No CPU, NVIDIA GT 740, CUDA, ROCm, Vulkan or software-inference fallback. Missing NPU/runtime/model or failed dispatch must fail closed.
- Windows adapter and other NPU backends are future work.
- Do not change the host kernel, driver, firmware, boot, permissions, udev or desktop configuration without separate owner approval.

## Hardware baseline and evidence

Recorded owner hardware: Ryzen 7 8700F, PCI `1022:1502`, BDF `0000:14:00.1`, `RyzenAI-npu1`, in-tree `amdxdna`, `/dev/accel/accel0`, firmware `1.5.2.380`, CachyOS kernel family `6.18.66-*-cachyos-lts`.

A prior compile-only IREE AMD-AIE lab produced Phoenix PDI/PDIR artifacts, and a preserved PDI passed a narrow context-configuration smoke. That did not submit an ERT command, dispatch instructions, perform DMA or run inference. The existing IREE AMD-AIE `amdxdna` HAL must still be validated against the current host before model execution.

## v1 product scope

- Wake phrase: Hey Zero (separate NPU-only model).
- Indian-English direct command classification; no transcript required.
- Pre-recorded Nova voice confirmations, subject to asset provenance/licence checks.
- System, application, desktop, media, network, file and developer skills.
- Typed allowlisted operations, exact-action confirmation for destructive/power operations, and OS-managed administrator authentication.
- No LLM dependency in v1.

## Development

- [Current status](docs/STATUS.md)
- [Hybrid development plan](docs/development/PLAN.md)
- [Hybrid build checklist](docs/development/HYBRID-BUILD-CHECKLIST.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Owner decisions](docs/USER-DECISIONS.md)
- [ADR-0001: hybrid first build](docs/decisions/ADR-0001-hybrid-npu-toolchain.md)
- [Existing Phoenix toolchain research](docs/research/EXISTING-PHOENIX-TOOLCHAIN.md)
- [Phoenix IREE known-answer NPU smoke](docs/npu/PHOENIX-IREE-SMOKE.md)
- [Rust-only artifact research (preserved branch)](https://github.com/manivelx/zero/tree/rust-only)
- [Development checklist](docs/development/CHECKLIST.md)
- [P0 acceptance test plan](docs/P0-TEST-PLAN.md)
