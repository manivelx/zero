# ADR 0001: Isolated NPU worker and fail-closed XDNA1 inference

Status: accepted as the development direction; hardware stack remains provisional until P0 passes.

## Context

ZERO requires all neural inference to execute only on the AMD Phoenix XDNA1 NPU. The most promising open tooling is currently Python-oriented (AMD IRON / MLIR-AIE / Peano) and has moving runtime/compiler dependencies. ZERO's core must remain stable and must never gain an implicit CPU/GPU inference fallback.

## Decision

1. Keep the assistant core in Rust.
2. Run NPU inference in a separate, isolated worker process initially implemented in Python.
3. Use a versioned, permission-restricted Unix-domain socket with typed request/response messages.
4. The worker only supports the explicit AMD XDNA NPU backend and verifies PCI/device identity and runtime target before accepting model requests.
5. Model metadata pins architecture, tensor shapes, precision, operator set, runtime/compiler versions, model hash and expected NPU generation.
6. Any missing device, incompatible runtime, unsupported operator, failed compilation or dispatch error returns an explicit error. No fallback provider is registered.
7. Prefer AMD IRON + MLIR-AIE + Peano for custom AIE2 graph/kernel work. Evaluate IREE/iree-amd-aie separately if ONNX import provides a material benefit without violating the all-operations-on-NPU rule.
8. Do not vendor Open-XDNA source into ZERO; use its public documentation and tests as a bring-up reference. Its original project is AGPL-3.0.

## Consequences

Positive:
- Experimental runtime upgrades do not force a Rust core rewrite.
- A worker crash cannot trigger a fallback inference provider.
- IPC contracts can be tested without physical NPU hardware.
- Desktop and Linux skill modules remain independent of model implementation.

Trade-offs:
- One additional process and IPC boundary.
- Python environment and compiler/runtime versions must be pinned.
- NPU1 graph dispatch overhead must be measured.
- The initial INT8 CNN is not considered validated until the complete model's learned operations execute on NPU1.

## Revisit when

- AMD provides a stable supported C/C++ API suitable for direct integration.
- A production-ready Rust binding becomes available and is verified on Phoenix.
- P0 measurements show the worker/IPC boundary materially harms latency.