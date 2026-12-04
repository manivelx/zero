# ZERO Development Plan — Hybrid First Build

Last reviewed: 2026-12-04  
Active branch: `development`  
Preserved Rust-only branch: `rust-only`  
Status: hybrid architecture accepted; Phoenix runtime bring-up and inference still unproven.

## 1. Mission

Complete ZERO as a local-first, direct voice-command assistant with a shared Rust application core. First use compatible existing compiler/runtime infrastructure to get a real model running on the owner's AMD Phoenix XDNA1 NPU. After the hybrid product is complete and validated, resume the fully Rust-only compiler/runtime project from branch `rust-only`.

## 2. Current owner decisions

- ZERO application, core, skills, safety policy, orchestration and Linux integration are Rust.
- Third-party compiler/runtime tools are permitted for the first hybrid build, subject to version, licence, provenance, security and compatibility review.
- Build-time Python tooling is permitted for the external compiler/test harness; it must not silently become a long-running ZERO application process.
- Prefer a native runtime C ABI called from Rust for the product path, if the ABI and artifact path are proven.
- CachyOS/Linux only now; Windows adapter is reserved, not implemented.
- AMD Phoenix XDNA1 / NPU1 only. No CPU, GT 740, CUDA, ROCm, Vulkan or software inference fallback.
- All learned inference and final class selection remain on the NPU. CPU may capture audio and perform deterministic DSP/features, policy, routing and OS actions.
- Never change kernel, driver, firmware, boot, permissions, udev, desktop or persistent host configuration without separate explicit approval.
- The former Rust-only compiler/runtime requirement is deferred, not deleted. See ADR-0001 and branch `rust-only`.

## 3. Candidate existing toolchain

Primary candidate for first bring-up:
- `Xilinx/mlir-aie` / IRON, targeting `npu1` (Phoenix/Hawk Point, AIE2).
- Peano / LLVM-AIE for AIE2 tile compilation.
- HRX / `libhrx`, an IREE-based `amdxdna` HAL runtime, because current upstream docs describe an XRT-userspace-free backend and an explicit `NPU_RUNTIME=hrx` selection.
- Rust FFI to a documented native HRX C ABI for ZERO's long-running runtime, subject to source/API audit. Python IRON may be used for compilation and initial validation, not as an unexamined production service.

The user's previous inventory found no installed XRT userspace/runtime. Do not assume XRT exists. HRX's support on the exact host (CachyOS, kernel 6.18.66 family, firmware 1.5.2.380) is not yet proven. If HRX fails, stop at the compatibility gate and report evidence before proposing another runtime. Never let IRON's default mode silently use CPU tensors.

## 4. Phases

### H0 — Preserve and switch architecture
- Preserve the prior development snapshot on `rust-only`.
- Record ADR-0001 and update README, architecture, plan and status.
- Keep all historical Rust-only source research available without treating it as a prerequisite for the hybrid build.

### H1 — Toolchain and host compatibility
- Pin MLIR-AIE/IRON, Peano, HRX/libhrx, Python build environment and all transitive dependencies by immutable revision/version and hash.
- Audit licences and provenance; do not copy third-party source into ZERO without review.
- Inventory actual device, kernel, firmware, permissions, memory limits and available shared libraries using a read-only collector.
- Verify NPU1 target mapping and HRX library discovery without opening the device.
- Force the intended backend explicitly. CPU tensor fallback is a test failure.
- Do not install packages or modify host settings automatically. Provide an isolated user-space setup path and request owner execution for local/hardware steps.

### H2 — Minimal NPU proof
- Build the smallest known-answer AIE2 workload supported by the pinned toolchain.
- Use a small deterministic input and verify every output element against an independently computed expected result.
- Record compile time, first dispatch, warm dispatch, host CPU time, peak resident memory, buffer copies and NPU completion evidence separately.
- Prove that the result came from NPU dispatch, not a CPU tensor or fallback.
- This gate must pass on the owner's actual Phoenix NPU before model integration.

### H3 — ZERO model
- Audit model assets, datasets, labels, licences and preprocessing contract. Do not invent or claim an existing trained model if none is present.
- Establish the Indian-English command vocabulary, unknown/reject class and deterministic audio feature contract.
- Select a model whose operators, precision, tensor shapes and memory use fit the NPU1 toolchain.
- Train/fine-tune offline as a development activity where needed; inference remains NPU-only.
- Convert/compile the model with the pinned external toolchain and validate numerical agreement against golden inputs.
- Ensure confidence/rejection and final class selection are also on the NPU. CPU receives only a bounded class/intent ID.

### H4 — Rust application and native runtime integration
- Build the Rust ZERO Core, typed intent/skill registry, authorization/confirmation state machine, versioned IPC and NPU worker.
- Audit HRX's exported C ABI and Rust FFI layout/ownership before calling it.
- Keep a persistent NPU context and reusable buffers; no process-per-inference or Python inference server in the final product unless a later explicit decision changes the architecture.
- Add strict device identity checks, artifact hashes, timeout/error handling, lifecycle cleanup and telemetry.
- Fail closed when the NPU is absent or a dispatch fails.

### H5 — Voice and Linux skills
- Implement PipeWire capture, bounded audio buffering, VAD/endpointing, deterministic preprocessing and push-to-talk test mode.
- Integrate wake phrase and command classifier as separate NPU-only models when available.
- Implement safe typed skills for system, application, desktop, media, network, files and developer workflows.
- Never interpret recognition as arbitrary shell text. Destructive/power actions require fresh exact-action confirmation; admin authentication stays with Polkit/terminal.
- Verify postconditions before speaking success. Keep raw audio/transcripts out of logs by default.

### H6 — Release candidate / ready for owner NPU testing
- Clean build from a pinned environment.
- Unit, integration, contract, model golden-vector and static-policy tests.
- Package model and runtime metadata with checksums and provenance.
- Provide one consolidated preflight/build/test script and a short report under `~/Downloads`.
- Explicitly report what is host-only, simulated, and hardware-proven.
- Do not mark complete until the required NPU tests have been run and passed on the owner's machine.

## 5. Performance and resource rules

- Rust is used for ZERO application logic; external compiler/runtime language does not determine NPU kernel execution speed.
- Avoid per-inference process startup, Python calls and unnecessary tensor copies.
- Compile ahead of time where possible; load artifacts and initialize context once; reuse buffers and cache executable handles.
- Measure cold-start, warm latency, transfer, dispatch, compute, CPU utilization and RSS independently.
- Never claim a speedup or memory reduction without a same-host measurement.

## 6. Current evidence and blockers

- Host inventory previously confirmed Phoenix PCI ID `1022:1502`, `RyzenAI-npu1`, `amdxdna`, `/dev/accel/accel0`, firmware `1.5.2.380`, kernel family `6.18.66-*-cachyos-lts`.
- Previous inventory found no XRT userspace packages, XRT tools or matching XRT shared libraries.
- PDI context smoke passed for a preserved compile-only fixture, but no command BO, EXEC_CMD, instruction dispatch, DMA or inference occurred.
- Existing Rust research (ELF, CDO, TXN, ABI and PDI analysis) remains preserved on `rust-only`; it is not the first-build compiler path.
- There is no verified trained ZERO command model in the repository inventory yet. Model/data discovery and model definition are explicit H3 work.

## 7. Completion definition

ZERO is "ready for NPU testing" only when the repo contains a pinned setup/build procedure, an explicit NPU1 backend with no fallback, a known-answer NPU smoke workload, the intended model artifact and validation vectors, the Rust application/runtime integration, and consolidated tests. It is "NPU validated" only after owner-side hardware logs prove the complete model and ZERO voice-command path execute successfully on the actual device.
