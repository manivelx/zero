# ZERO — Current Project Status

**Updated:** 2026-12-04  
**Active branch:** `development` (hybrid first build)  
**Preserved branch:** `rust-only` (snapshot of the previous Rust-only compiler/runtime research)  
**Target:** CachyOS/Linux, AMD Phoenix XDNA1 / NPU1 only.

## Current decision

The owner has changed the development sequence. The first complete ZERO will use existing compatible Phoenix NPU compiler/runtime components while keeping ZERO's application, core, skills, policy and orchestration in Rust. The fully Rust-only compiler/runtime will be resumed later from `rust-only`. See [ADR-0001](decisions/ADR-0001-hybrid-npu-toolchain.md).

## Candidate stack — not yet hardware-proven on this host

- Xilinx MLIR-AIE / IRON for NPU1/AIE2 compilation.
- Peano / LLVM-AIE for AIE2 code generation.
- HRX / `libhrx` as the first runtime candidate; upstream documentation describes an IREE-based `amdxdna` HAL path that does not require XRT userspace.
- Rust application and a future Rust FFI adapter to the native runtime ABI, after ABI and ownership review.

The owner's earlier read-only host inventory found Phoenix PCI `0000:14:00.1` / `1022:1502`, `RyzenAI-npu1`, `amdxdna`, `/dev/accel/accel0`, firmware `1.5.2.380`, and a CachyOS `6.18.66-*-cachyos-lts` kernel. It found no installed XRT userspace packages/tools/shared libraries. HRX compatibility with this exact host/firmware remains unverified. No packages or host configuration have been changed by this decision.

## Hardware evidence boundary

A preserved compile-only PDI fixture passed the owner's narrow PDI context/configuration smoke test: CREATE_HWCTX, CONFIG_HWCTX(CU), then teardown. This did **not** submit an ERT command, dispatch tile instructions, perform DMA, or run inference. It was not a production model artifact.

## Product requirements retained

- ZERO v1 is a local-first direct voice-command assistant, not conversational AI.
- Shared Rust core; CachyOS/Linux adapter first. Windows adapter remains future work.
- Phoenix XDNA1 is the only active NPU target.
- All learned inference and final classification execute on the NPU. No CPU/GPU/software inference fallback.
- CPU is allowed for deterministic audio capture/DSP/features, policy, routing, IPC and OS operations.
- NPU/runtime/model failure returns a structured error and no inference result.
- Preserve kernel, driver, firmware, boot, permissions, udev and desktop configuration unless separately approved.

## Current implementation status

| Area | Status |
|---|---|
| Rust workspace / ABI research | Existing; preserved on `rust-only` |
| Phoenix device discovery | Owner-side discovery evidence exists |
| PDI context acceptance | Narrow owner hardware PASS; not inference |
| Existing compiler/runtime selection | HRX + MLIR-AIE is the leading candidate; exact host compatibility open |
| Known-answer NPU execution | Not yet demonstrated |
| ZERO trained command model | No verified model artifact found in the current repository inventory |
| Rust native runtime adapter | Not yet implemented |
| Voice capture / wake word / command flow | Not end-to-end implemented |
| Linux skills / safety orchestration | Not end-to-end implemented |
| Complete ZERO build | Not complete |

## Immediate next gates

1. Add a read-only toolchain/device preflight and capture installed tool/library versions.
2. Pin MLIR-AIE/Peano/HRX versions, source revisions, licences and hashes.
3. Prove explicit NPU1 HRX runtime discovery with CPU fallback disabled.
4. Compile and execute a minimal known-answer workload on the actual Phoenix NPU.
5. Define, train/obtain and compile the ZERO command model; validate the full inference graph on NPU.
6. Implement the Rust native-runtime adapter and integrate voice, policy and skills.
7. Produce a clean reproducible build and owner NPU-test bundle.

No NPU inference has been demonstrated by the hybrid path yet. Do not describe ZERO as complete or NPU-ready until the gates above pass.
