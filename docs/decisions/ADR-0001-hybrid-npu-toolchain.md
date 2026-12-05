# ADR-0001: Use an existing Phoenix NPU toolchain for the first complete ZERO build

- **Date:** 2026-12-04
- **Status:** Accepted by project owner
- **Applies to:** `development`
- **Preserved alternative:** `rust-only`

## Decision

The first complete ZERO implementation keeps ZERO's application and product logic in Rust while using compatible existing compiler/runtime components for AMD Phoenix XDNA1. The previous requirement to recreate the entire compiler, artifact packager and hardware runtime in Rust is deferred to a later dedicated Rust-only rebuild.

Owner-directed sequence:
1. Preserve the current Rust-only research and implementation on branch `rust-only`.
2. Complete the first ZERO build on `development` using existing compatible Phoenix NPU tools.
3. Compile and test the intended model on the owner's Phoenix XDNA1 NPU.
4. Complete the Rust application and make the integrated build ready for owner-side NPU testing.
5. Revisit and build a fully Rust-only toolchain later, without discarding the hybrid implementation or its evidence.

## Product boundaries that remain unchanged

- ZERO's application/core, typed intents, authorization, skills, platform adapters and orchestration are Rust.
- CachyOS/Linux is the only implementation target now. Windows adapter is reserved; do not implement it now.
- AMD Phoenix XDNA1 / NPU1 is the only active accelerator target.
- All learned inference operations, including final confidence/rejection and class selection, must execute on the NPU. CPU/GPU/software inference fallback is forbidden.
- CPU may do deterministic audio capture, VAD, framing, resampling, feature extraction, routing, policy and OS actions.
- If NPU/runtime/model validation or dispatch fails, return an explicit error; never silently select CPU/GPU inference.
- No host kernel, driver, firmware, boot, permission, udev, desktop or persistent system configuration changes without separate owner approval.

## Primary existing toolchain candidate

- `nod-ai/iree-amd-aie`: IREE compiler/runtime plugin for AMD AI Engine.
- Peano / LLVM-AIE: AIE2 tile compiler backend.
- IREE `amdxdna` HAL: uses the in-tree Linux `amdxdna` driver and targets Phoenix as `npu1_4col`.
- Rust product integration through IREE's native C runtime API, after ABI and lifecycle review.

This is the primary candidate because ZERO already has compile-only Phoenix PDI/PDIR artifacts from the IREE AMD-AIE lab and source/ABI research around that path. Existing community evidence reports real Phoenix execution through the IREE `amdxdna` HAL. That evidence uses different kernel/firmware versions and does not prove compatibility with this owner's current firmware 1.5.2.380.

The previous XRT C API no-go applies to the inspected XRT executor path; it does not establish a no-go for IREE's own `amdxdna` HAL.

## Secondary candidate

Xilinx MLIR-AIE / IRON + Peano may be used for direct kernel authoring. HRX / `libhrx` is not the primary runtime because the current HRX runbook is XDNA2-oriented. Do not assume it supports Phoenix until that is demonstrated.

## Why

Reimplementing the AIE2 compiler, scheduler, overlay/transaction generation and runtime is a separate compiler project. Reusing an existing compiler/runtime should shorten development without inherently slowing NPU execution. Runtime latency, CPU/RAM use and Rust/native call overhead must be measured on the actual host; no performance guarantee is assumed.

## Branch policy

- `development`: hybrid first-build and product integration.
- `rust-only`: snapshot of the previous Rust-only work as of the decision date; preserve it and do not force-merge its compiler research into the hybrid path.
- Rust-only work may later be resumed on a dedicated branch after the hybrid ZERO has completed NPU validation.

## Acceptance gates

1. Toolchain inventory and immutable version/licence/provenance lock.
2. Explicit IREE `amdxdna` HAL runtime discovery with CPU fallback disabled.
3. Minimal known-answer workload compiles, dispatches and returns verified output on actual Phoenix NPU.
4. Intended ZERO model compiles and passes numerical/functional validation on NPU.
5. Rust C-API adapter passes ABI, lifecycle, buffer, timeout and error tests.
6. ZERO voice-command flow, safety policy and Linux skills are integrated.
7. Clean reproducible build/test procedure and owner-side NPU test bundle are published.

No stage may claim hardware inference until the owner supplies a successful hardware execution report with verified NPU dispatch and output checks.


## Runtime process boundary — 2026-12-05

The hybrid implementation retains a Rust-only process boundary:

- The user-facing Rust assistant owns terminal push-to-talk, PipeWire/VAD, deterministic audio features, typed intent routing and Linux skills.
- A separate sibling Rust binary, `zero-npu-worker`, owns one persistent IREE runtime/device/session and the compiled Phoenix model.
- The processes communicate over a versioned, bounded Unix-domain protocol. The socket directory is mode 0700 and socket mode 0600; both ends verify Linux `SO_PEERCRED` PID/UID.
- Inference requests have a five-second read/write deadline. Timeout, malformed protocol, worker crash or NPU error terminates the worker and returns a failure; there is no CPU/GPU fallback.
- Only the final NPU-selected class ID crosses back to the assistant. No logits, confidence or model intermediate values are exposed to host-side policy.
- The 30-second startup allowance is separate from the five-second per-inference timeout.

This is source/CI implementation evidence. Shared-library linking and physical worker inference remain owner-PC acceptance tests.
