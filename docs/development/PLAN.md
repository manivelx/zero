# ZERO Development Plan — Hybrid First Build

Last reviewed: 2026-12-04  
Active branch: `development`  
Preserved Rust-only branch: `rust-only`  
Status: hybrid architecture accepted; IREE AMD-AIE runtime bring-up and inference remain unproven.

## 1. Mission

Complete ZERO as a local-first, direct voice-command assistant with a shared Rust application core. First use an existing compiler/runtime to get a real model running on the owner's AMD Phoenix XDNA1 NPU. After the hybrid product is complete and validated, resume the fully Rust-only compiler/runtime project from branch `rust-only`.

## 2. Current owner decisions

- ZERO application, core, typed contracts, skills, safety policy, orchestration and Linux integration are Rust.
- Existing third-party compiler/runtime components are permitted for the first hybrid build, subject to version, licence, provenance, security and compatibility review.
- External Python/C++ build tools may be used where required by the toolchain; they are not automatically part of the ZERO application.
- Prefer a native runtime C API called from Rust for the product path, if its ABI and lifecycle are proven.
- CachyOS/Linux only now; Windows adapter is reserved, not implemented.
- AMD Phoenix XDNA1 only. No CPU, GT 740, CUDA, ROCm, Vulkan or software inference fallback.
- All learned inference and final class selection remain on the NPU. CPU may capture audio and perform deterministic DSP/features, policy, routing and OS actions.
- If NPU/runtime/model validation or dispatch fails, return an explicit error; never silently select CPU/GPU inference.
- Never change kernel, driver, firmware, boot, permissions, udev, desktop or persistent host configuration without separate explicit approval.
- The former Rust-only compiler/runtime requirement is deferred, not deleted. See ADR-0001 and branch `rust-only`.

## 3. Existing Phoenix toolchain

**Primary candidate:** `nod-ai/iree-amd-aie` + Peano / LLVM-AIE + IREE's `amdxdna` HAL, targeting `npu1_4col`.

Why this route:
- It is a whole-graph compiler/runtime plugin, better suited to compiling a model than writing every kernel manually.
- Its HAL uses the existing in-tree `amdxdna` driver; it is not the XRT C API executor previously audited as insufficient.
- ZERO already has compile-only Phoenix PDI/PDIR artifacts and source research from this toolchain.
- Existing Phoenix community hardware evidence exists, but the tested firmware/kernel differ from the owner's host. Exact host compatibility remains a gate.

**Secondary candidate:** Xilinx MLIR-AIE / IRON + Peano. HRX/`libhrx` is not primary because its current HRX runbook is explicitly XDNA2-oriented; use it only if NPU1 compatibility is verified.

## 4. Phases

### H0 — Preserve and switch architecture
- [x] Preserve prior Rust-only work on `rust-only`.
- [x] Record ADR-0001 and update README, architecture, plan and status.
- [x] Record primary IREE AMD-AIE route and runtime compatibility caveats.

### H1 — Toolchain and host compatibility
- Pin IREE AMD-AIE, its IREE source/submodules, Peano/LLVM-AIE, model compiler and runtime revisions by immutable commit/version and hash.
- Reuse the existing Phoenix lab build/artifacts where valid; do not rebuild blindly.
- Audit licences and provenance; do not copy third-party source into ZERO without review.
- Run the read-only host/toolchain preflight and collect installed commands, libraries, kernel, firmware and device identity.
- Confirm the exact IREE `amdxdna` HAL target and runtime support for the owner's 6.18.66 kernel family and firmware 1.5.2.380.
- Verify the `npu1_4col` target; do not confuse 5 metadata columns with 5 compute columns.
- Force the `amdxdna` HAL explicitly. CPU backend or CPU tensor fallback is a test failure.
- Do not install packages or modify host settings automatically.

### H2 — Minimal known-answer NPU proof
- Use the existing IREE AMD-AIE toolchain to compile a minimal deterministic workload for `npu1_4col`.
- Run through IREE's `amdxdna` HAL, not XRT and not a CPU backend.
- Verify every output element against an independent reference.
- Capture compiler time, first dispatch, warm dispatch, transfer, CPU time, peak RSS and NPU completion evidence separately.
- Preserve complete logs and generated artifacts under `~/Downloads/zero-npu-lab`.
- Do not claim inference until real device dispatch and correct output are demonstrated.

### H3 — ZERO command model
- Audit repository and local lab for model/data assets and provenance. Do not invent or claim a trained model if none exists.
- Define Indian-English command labels, unknown/reject class and deterministic audio feature contract.
- Select a model whose operators, precision, shapes and memory fit the NPU1 compiler/runtime.
- Train/fine-tune offline where needed; inference remains NPU-only.
- Compile the complete learned graph, including confidence/rejection and final class selection, for the NPU.
- Validate numerical/functional agreement against golden inputs. CPU receives only the final bounded class/intent ID.

### H4 — Rust product integration
- Build the Rust ZERO Core, typed intent/skill registry, authorization/confirmation state machine, versioned IPC and NPU worker.
- Audit IREE's C runtime API, `amdxdna` HAL loading and memory/buffer ownership.
- Implement a Rust FFI wrapper only after the C API contract is pinned and verified.
- Keep one persistent runtime/context and reusable buffers; no process-per-inference.
- Add strict device identity checks, artifact hashes, timeouts, cleanup and telemetry.
- Fail closed when the NPU is absent or a dispatch fails.

### H5 — Voice and Linux skills
- Implement PipeWire capture, bounded audio buffering, VAD/endpointing, deterministic preprocessing and push-to-talk test mode.
- Integrate wake phrase and command classifier as separate NPU-only models when available.
- Implement safe typed skills for system, application, desktop, media, network, files and developer workflows.
- Never interpret recognition as arbitrary shell text. Destructive/power actions require fresh exact-action confirmation; admin authentication stays with Polkit/terminal.
- Verify postconditions before speaking success. Keep raw audio/transcripts out of logs by default.

### H6 — Ready for owner NPU acceptance
- Clean reproducible build from pinned environment.
- Unit, integration, contract, model golden-vector and static-policy tests.
- Package model and runtime metadata with checksums and provenance.
- Provide one consolidated preflight/build/test script and a short report under `~/Downloads`.
- Explicitly report what is host-only, simulated, and hardware-proven.
- Do not mark complete until owner-side NPU tests pass.

## 5. Performance and resource rules

- ZERO application logic is Rust; external compiler/runtime language does not determine NPU kernel execution speed.
- Avoid per-inference process startup, unnecessary copies and repeated context creation.
- Compile ahead of time where possible; load artifacts and initialize context once; reuse buffers.
- Measure cold-start, warm latency, transfer, dispatch, compute, CPU utilization and RSS independently.
- Never claim a speedup or memory reduction without same-host measurements.

## 6. Current evidence and blockers

- Owner host: Phoenix PCI `1022:1502`, `RyzenAI-npu1`, `amdxdna`, `/dev/accel/accel0`, firmware `1.5.2.380`, CachyOS kernel family `6.18.66-*-cachyos-lts`.
- Previous lab: IREE AMD-AIE compile-only Phoenix artifacts exist; preserved PDI passed a narrow context-configuration smoke. No ERT command, instruction dispatch, DMA or inference occurred.
- Previous inventory found no XRT userspace. The IREE `amdxdna` HAL is the intended route; do not assume XRT is required.
- No verified trained ZERO command model has been found in the current repository inventory. Model/data discovery is H3 work.
- Rust ABI/ELF/CDO/TXN research remains preserved on `rust-only`; it is not a prerequisite for the hybrid compiler path.

## 7. Completion definition

ZERO is "ready for NPU testing" only when the repo contains a pinned IREE/Peano build procedure, explicit `amdxdna` HAL with no fallback, a known-answer NPU smoke workload, the intended model artifact and validation vectors, Rust application/runtime integration, and consolidated tests. It is "NPU validated" only after owner-side hardware logs prove the complete model and ZERO voice-command path execute successfully on the actual device.
