# ZERO — Current Project Status

**Updated:** 2026-12-04  
**Active branch:** `development` (hybrid first build)  
**Preserved branch:** `rust-only` (snapshot of previous Rust-only compiler/runtime research at `eae47364fcf286dd7b925bf231d34c4feead5aa9`)  
**Target:** CachyOS/Linux, AMD Phoenix XDNA1 / NPU1 only.

## Current decision

The owner changed the development sequence. The first complete ZERO will use existing compatible compiler/runtime components while keeping ZERO's application, core, skills, policy and orchestration in Rust. The fully Rust-only compiler/runtime will be resumed later from `rust-only`. See [ADR-0001](decisions/ADR-0001-hybrid-npu-toolchain.md).

## Primary toolchain candidate

- IREE AMD-AIE compiler/runtime plugin: `nod-ai/iree-amd-aie`.
- Peano / LLVM-AIE for AIE2 tile code generation.
- IREE `amdxdna` HAL targeting Phoenix `npu1_4col`.
- Rust FFI to IREE's native C runtime API, after ABI/lifecycle audit.

This is distinct from the XRT C API path previously assessed as insufficient for the inspected MLIR-AIE executor. Existing community evidence reports Phoenix execution through IREE's `amdxdna` HAL, but it used different host kernel/firmware versions. Exact compatibility with this owner's CachyOS kernel and firmware is not yet proven.

MLIR-AIE/IRON + HRX remains a secondary route only; the current HRX runbook is XDNA2-oriented and cannot be assumed to support Phoenix.

## Host baseline and prior hardware evidence

Owner host inventory recorded PCI `0000:14:00.1` / `1022:1502`, `RyzenAI-npu1`, in-tree `amdxdna`, `/dev/accel/accel0`, firmware `1.5.2.380`, and CachyOS kernel family `6.18.66-*-cachyos-lts`.

A prior IREE AMD-AIE lab produced compile-only Phoenix PDI/PDIR artifacts. A preserved PDI passed a narrow context-configuration smoke through CREATE_HWCTX and CONFIG_HWCTX(CU), then teardown. No ERT command, instruction dispatch, DMA or inference was performed.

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
| Rust workspace / ABI / ELF / CDO / TXN research | Existing; preserved on `rust-only` |
| Phoenix device discovery | Owner-side discovery evidence exists |
| PDI context acceptance | Narrow owner hardware PASS; not inference |
| IREE AMD-AIE compile-only artifacts | Previously produced in owner's lab |
| IREE `amdxdna` runtime execution | Not yet demonstrated on this exact host |
| Known-answer NPU workload | IREE AMD-AIE smoke script added; actual NPU dispatch not yet demonstrated |
| ZERO trained command model | No verified model artifact found in repository inventory |
| Rust native runtime adapter | Not yet implemented |
| Voice capture / wake word / command flow | Not end-to-end implemented |
| Linux skills / safety orchestration | Not end-to-end implemented |
| Complete ZERO build | Not complete |

## Repository validation\n\n- GitHub Actions run for the hybrid documentation/script update completed successfully: Rust-only source/dependency policy, formatting, fail-closed NPU policy tests, Clippy, shell syntax for all scripts, and existing research regression tests passed. This is repository CI evidence only; it does not execute the Phoenix NPU.\n\n## Immediate next gates

1. Run the read-only preflight and inventory the existing IREE/Peano build and lab artifacts.
2. Pin the IREE AMD-AIE source commit, IREE submodules, Peano compiler, tool versions and hashes.
3. Validate the `amdxdna` HAL against the exact host kernel/firmware without host configuration changes.
4. Compile and execute a minimal known-answer workload on the actual Phoenix NPU.
5. Define/train/obtain and compile the ZERO command model; validate the full learned graph on NPU.
6. Implement the Rust C-API runtime adapter and integrate voice, policy and skills.
7. Produce a clean reproducible build and owner NPU-test bundle.

No hybrid-path NPU inference has yet been demonstrated. Do not describe ZERO as complete or NPU-ready until the gates above pass.
