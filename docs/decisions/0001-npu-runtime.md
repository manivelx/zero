# ADR 0001: Rust-only ZERO implementation and fail-closed XDNA1 inference

Status: accepted development direction; runtime path and hardware execution remain unverified.
Supersedes: the initial Python NPU worker decision recorded in the original version of this ADR.
Decision date: 2026-12-01

## Context

ZERO requires every learned neural-network operation to execute exclusively on the AMD Phoenix XDNA1 NPU. The owner has made Rust-only implementation a hard project requirement: ZERO-authored production source must not contain C, C++, or Python. This includes the assistant core, NPU worker, runtime integration, model/artifact handling, audio pipeline, skills and adapters.

The first hardware target is Ryzen 7 8700F, PCI ID 1022:1502, BDF 0000:14:00.1, NPU1/Phoenix, firmware 1.5.2.380, kernel 6.18.65-1-cachyos-lts and the existing in-tree amdxdna driver.

No NPU inference has yet been demonstrated on this host.

## Decision

1. All ZERO-authored production code is Rust.
2. The NPU worker is a separate Rust process, not Python.
3. Core/worker communication uses a versioned, bounded Unix-domain socket protocol with typed messages, timeouts and peer-credential validation.
4. L0 (Rust FFI to XRT's C API) was the first source investigation. It exposes device, buffer, PL-kernel and legacy AIE-graph APIs, but no matching C entry points for the modern `register_xclbin + hw_context + kernel(MLIR_AIE)` overlay flow. Do not implement L0 as the current MLIR_AIE executor. XRT remains a third-party source/diagnostic reference; ZERO does not author or build a C++ shim.
5. A third-party C++ shim (L1) is not an approved fallback. It must not be added without a separate explicit owner decision.
6. The next Rust-native execution candidate is direct Rust `amdxdna` ioctl submission (L2), researched against the exact running kernel UAPI. A third-party RLX direct path reports a Phoenix command-completion hang using a newer kernel ABI; this is a risk signal, not a reproduced result on ZERO's host. If L2 is not viable, stop and report the precise blocker. Do not silently relax the language rule.
7. No Python worker, Python inference server, Python runtime dependency or Python-authored IRON design is permitted in the production path. Proposed build/compiler tooling must be audited for Python execution. Native third-party compiler binaries may be used only if their complete invocation path satisfies the no-Python requirement.
8. Every learned operation runs on XDNA1, including layers, activations, model reductions, confidence calculation, threshold/rejection, argmax and final class selection.
9. CPU performs deterministic signal processing and orchestration only. It may read back the final small class/intent ID and map it to a typed ZERO intent; it may not calculate that class or confidence.
10. There is no CPU, NVIDIA GPU, CUDA, ROCm, Vulkan or other inference fallback. NPU absence or failure returns a structured error and no inference result.
11. Backend selection is explicit and cannot silently switch providers at runtime.
12. Artifacts are checked against device generation, shapes, precision, operator set, feature configuration, compiler/runtime versions and cryptographic hashes.
13. No kernel, driver, firmware, bootloader, initramfs, udev, global limit or desktop changes without separate explicit approval.

## Why retain a separate worker

- Isolates runtime/device faults from the core.
- Keeps the XRT and device lifecycle out of the core process.
- Allows protocol and core tests without physical NPU hardware.
- Makes NPU failure explicit and prevents it from triggering a fallback provider.
- Allows the host backend to evolve without changing skill contracts.

## Backend decision ladder

| Level | Path | Status |
|---|---|---|
| L0 | Rust FFI → XRT C API → AMD XDNA userspace plugin | No-go for the current MLIR_AIE overlay executor; legacy device/graph APIs remain separately unproven |
| L1 | Rust plus third-party C++ shim | Not approved; requires separate owner decision |
| L2 | Rust direct amdxdna ioctls | Next Rust-native research candidate; Phoenix completion remains unproven and exact 6.18.65 ABI audit is required |
| L3 | Writing a complete vendor compiler/toolchain | Out of scope unless future evidence makes it necessary |

No runtime path is considered proven until a Rust executable submits a deterministic command and reads back the correct result from the user's physical XDNA1 NPU. The current L0 source report is recorded in `docs/research/RUST-XRT-C-API-FEASIBILITY.md`.

## Model direction

Start with a small operator-first classifier. CPU may produce deterministic log-Mel features. NPU executes all learned layers and the complete final classification path: logits processing, confidence, rejection, argmax and class selection. Host-side pooling, im2col, quantization/requantization or activation is not permitted where it is part of the model.

Test bf16 and INT8 based on actual operator support and measurements. Fuse operations where practical to limit dispatch overhead. A CPU reference is allowed only as a test oracle and must not be linked into production inference.

## Consequences

Positive:
- One implementation language for ZERO-owned production source.
- No Python inference worker or runtime lifecycle.
- Clear isolation between deterministic host processing and NPU inference.
- Strict failure behavior when the NPU is unavailable.
- Architecture remains modular for future models, skills and platform adapters.

Trade-offs:
- Direct Rust ioctl submission must reproduce the exact XRT setup against the 6.18.65 UAPI; a third-party Phoenix implementation reports a completion hang.
- Direct ioctl support may be difficult on Phoenix.
- The compiler path must be audited to exclude Python.
- Full NPU-resident confidence/rejection/argmax needs custom implementation and hardware proof.
- Hardware execution remains unproven until the PoC gates pass.

## Revisit only when

- A source-backed or hardware test changes the current conclusion that the XRT C API cannot express the required MLIR_AIE overlay flow.
- A direct Rust ioctl path is shown to be infeasible with the current kernel/firmware.
- The compiler toolchain cannot be operated without Python.
- The owner explicitly changes the Rust-only or NPU-only policy.

Any proposed relaxation must be recorded as a new ADR; it is never an implicit engineering shortcut.
