# ZERO — Personal Cross-Platform Voice Assistant

ZERO is a local-first, direct voice-command assistant with a shared Rust application core. The first complete build targets CachyOS/Linux and AMD Phoenix XDNA1. Windows is reserved for future work; its adapter is not being implemented now.

## Development strategy

The first complete ZERO build uses a **hybrid NPU toolchain**:
- ZERO application, core, skills, safety policy, orchestration and Linux integration: Rust.
- Existing NPU compiler/toolchain candidate: Xilinx MLIR-AIE / IRON and Peano / LLVM-AIE.
- Existing NPU runtime candidate: HRX / `libhrx` (IREE-based `amdxdna` HAL), which upstream documents as an XRT-userspace-free path.
- A Rust FFI adapter to the native runtime is the intended product integration, subject to ABI, artifact and hardware validation. External Python may be used for build-time compilation and initial toolchain tests; it is not intended as ZERO's long-running application process.

The previous full Rust-only compiler/runtime implementation is preserved on branch `rust-only`. After the hybrid ZERO is complete and validated on the NPU, the Rust-only toolchain can be resumed as a separate project phase. See [ADR-0001](docs/decisions/ADR-0001-hybrid-npu-toolchain.md).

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

The previous host inventory found no XRT userspace installed. HRX is the leading XRT-free runtime candidate, but its compatibility with this exact kernel/firmware has not yet been demonstrated. A prior PDI context smoke accepted a compile-only fixture; it did not execute a command, DMA or inference.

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
- [Architecture](docs/ARCHITECTURE.md)
- [Owner decisions](docs/USER-DECISIONS.md)
- [ADR-0001: hybrid first build](docs/decisions/ADR-0001-hybrid-npu-toolchain.md)
- [Existing Phoenix toolchain research](docs/research/EXISTING-PHOENIX-TOOLCHAIN.md)
- [Rust-only artifact research (preserved branch)](https://github.com/manivelx/zero/tree/rust-only)
- [Development checklist](docs/development/CHECKLIST.md)
- [P0 acceptance test plan](docs/P0-TEST-PLAN.md)
