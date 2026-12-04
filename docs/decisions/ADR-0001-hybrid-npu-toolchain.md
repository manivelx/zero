# ADR-0001: Use an existing Phoenix NPU toolchain for the first complete ZERO build

- **Date:** 2026-12-04
- **Status:** Accepted by project owner
- **Applies to:** `development`
- **Preserved alternative:** `rust-only`

## Decision

The first complete ZERO implementation will keep ZERO's application and product logic in Rust while using compatible existing compiler and runtime components for AMD Phoenix XDNA1. The previous requirement to recreate the entire compiler, artifact packager and hardware runtime in Rust is deferred to a later dedicated Rust-only rebuild.

The owner explicitly directed this sequence:
1. Preserve the current Rust-only research and implementation on branch `rust-only`.
2. Continue the first complete ZERO build on `development` using existing compatible NPU tools.
3. Compile and test the intended model on the owner's Phoenix XDNA1 NPU.
4. Complete the Rust application and make the integrated build ready for owner-side NPU testing.
5. Revisit and build a fully Rust-only toolchain later, without discarding the hybrid implementation or its evidence.

## Product boundaries that remain unchanged

- ZERO's application/core, typed intents, authorization, skills, platform adapters and orchestration are Rust.
- CachyOS/Linux is the only implementation target now. Windows remains a reserved future adapter; do not implement it now.
- AMD Phoenix XDNA1 / NPU1 is the only active accelerator target.
- All learned inference operations, including final confidence/rejection and class selection, must execute on the NPU. CPU/GPU/software inference fallback is forbidden.
- CPU may do deterministic audio capture, VAD, framing, resampling, feature extraction, routing, policy and OS actions.
- If NPU/runtime/model validation or dispatch fails, return an explicit error; never silently select CPU/GPU inference.
- No host kernel, driver, firmware, boot, permission, udev, desktop or persistent system configuration changes without a separate owner approval.

## Existing toolchain candidate

The current leading candidate is:
- Xilinx `mlir-aie` / IRON for the AIE2/NPU1 compilation and workload-description path.
- Peano / LLVM-AIE as the existing AIE2 compiler backend.
- HRX / `libhrx` (IREE-based `amdxdna` HAL) as the first runtime candidate because upstream documentation describes an XRT-userspace-free path and an explicit NPU1/NPU2 device selector.
- A Rust application/runtime adapter using the documented native C ABI, if the ABI and artifact-loading path are validated. A Python IRON invocation may be used as a build-time/test harness; it is not to become ZERO's long-running product process.

This is a candidate, not yet a claim of compatibility with this exact CachyOS kernel, firmware 1.5.2.380, or user's NPU. The first gate is a minimal known-answer NPU workload. If HRX is not compatible, evaluate the existing supported XRT route only after an explicit decision about its C++ runtime dependency. Do not silently fall back to CPU tensors.

## Why

Reimplementing the AIE2 compiler, scheduler, overlay/transaction generation and runtime is a separate compiler project. Reusing a proven toolchain should shorten development substantially without inherently slowing NPU execution. Runtime latency, CPU/RAM use and Rust/native call overhead must be measured on the actual host; no percentage or performance guarantee is assumed.

## Branch policy

- `development`: hybrid first-build and product integration.
- `rust-only`: snapshot of the previous Rust-only work as of the decision date; preserve it and do not force-merge its compiler research into the hybrid path.
- Rust-only work may later be resumed on a dedicated branch after the hybrid ZERO has completed NPU validation.

## Acceptance gates

1. Toolchain inventory and version/licence/provenance lock.
2. NPU1 runtime discovery with CPU fallback explicitly disabled.
3. Minimal known-answer kernel compiles, dispatches and returns verified output on the actual Phoenix NPU.
4. Intended ZERO model compiles and passes numerical/functional validation on NPU.
5. Rust FFI/runtime adapter passes ABI, lifecycle, buffer, timeout and error tests.
6. ZERO voice-command flow, safety policy and Linux skills are integrated.
7. A clean, reproducible build/test procedure and owner-side NPU test bundle are published.

No stage may claim hardware inference until the owner supplies a successful hardware execution report with verified NPU dispatch and output checks.
