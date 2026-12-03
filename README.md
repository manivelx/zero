# ZERO — Personal Cross-Platform Assistant

ZERO is a local-first, modular, cross-platform voice assistant built around one shared Rust core. The current implementation target is CachyOS/Linux; Windows is reserved as a future platform and its adapter will not be built until the owner requests it. ZERO v1 is a direct voice-command assistant, not a conversational AI.

## Non-negotiable implementation and inference policy

- ZERO's application, NPU worker, model compiler and production build/runtime code are Rust only.
- No C++ or Python source, compiler, runtime or third-party dependency is approved in the production chain; exceptions require explicit owner approval.
- Every learned neural operation executes exclusively on the AMD XDNA NPU, including confidence, rejection, argmax and final class selection.
- CPU is limited to deterministic audio DSP, capture, feature extraction, routing, IPC and Linux system operations. It may read back the final small class/intent ID.
- No CPU, NVIDIA GPU, CUDA, ROCm, Vulkan or other inference fallback is permitted.
- If the expected NPU runtime or model is unavailable, inference fails closed with a clear diagnostic.
- XRT C API source audit is complete and is a no-go for the current MLIR_AIE overlay executor; XRT's C++ runtime is not approved for production.
- Direct Rust `amdxdna` ioctl submission is the next runtime research candidate. No C++ shim or vendor C++ compiler is an automatic fallback.

## Initial target

- CachyOS Linux
- AMD Ryzen 7 8700F, Phoenix XDNA1 NPU (PCI ID 1022:1502)
- amdxdna kernel driver and /dev/accel/accel0
- 32 GB RAM
- NVIDIA GT 740 (never an inference target)
- BSPWM/X11 as the first desktop adapter, not a permanent dependency
- PipeWire audio integration

The recorded hardware diagnostics confirmed the NPU PCI device, loaded amdxdna module and accelerator node. They did not prove NPU command execution or inference.

## v1 voice scope

- Indian English command recognition
- Direct command classification; no transcript requirement
- Wake phrase: Hey Zero
- Pre-recorded Nova voice confirmations
- System, application, desktop, media, network, file and developer skills
- Allowlisted operations, explicit confirmation for destructive/power actions, and OS-managed administrator authentication
- No LLM dependency in v1

## Architecture direction

- One shared Rust ZERO Core with OS-neutral intent, skill, authorization, audio, IPC and capability contracts
- Implement CachyOS/Linux only for now; keep the Windows adapter boundary ready, but do not implement Windows until the owner requests it
- Keep Linux APIs (PipeWire, D-Bus, Polkit, systemd/logind, Unix sockets, X11/Wayland) inside Linux-specific adapters
- Use portable, versioned configuration, model manifests, skill schemas and persisted state so the core and user data are not tied to Linux
- Versioned worker-transport contract and typed skill contracts; Linux may use Unix-domain sockets, while a future Windows adapter may use named pipes or another appropriate transport
- AMD Phoenix XDNA1 is the only active NPU target; other NPU backends are future work
- A future Windows port must separately verify Windows AMD NPU driver/runtime support; the cross-platform core does not guarantee NPU access on Windows
- XRT C API source audit completed: no-go for the current MLIR_AIE overlay executor; XRT's C++ runtime is not approved for production
- Host-only `zero-amdxdna-abi` crate models the exact 6.18.66 x86_64 UAPI, validates separate ERT_START_CU and ERT_START_NPU packet structures, and checks instruction-buffer range coverage; `zero-amdxdna-lifecycle` models metadata-derived context geometry and resource teardown. The direct Rust `amdxdna` runtime remains unimplemented and Phoenix execution remains unproven
- Rust-only model emitter/compiler required; no C++ or Python runtime/compiler dependency is approved
- All final neural classification remains on the NPU, with no CPU/GPU fallback

## Read-only NPU metadata probe

A Rust-only diagnostic binary is available in the workspace:

```bash
cargo run -p zero-npu-probe
```

CI also runs `scripts/check-rust-only-policy.sh`, Rust formatting, workspace tests and Clippy to guard the language policy. The dependency guard is a denylist and still requires manual auditing of external system libraries.

The default mode reads PCI sysfs and performs no ioctl. To query AIE metadata:

```bash
cargo run -p zero-npu-probe -- --allow-transient-npu-resume
```

The opt-in query may temporarily resume the NPU through the kernel power-management path. It does not create buffers or hardware contexts, submit commands, change power policy, or prove inference. The Rust probe was compiled and run on the target machine (2026-12-01). Its sysfs-only mode passed, and the explicitly opted-in AIE metadata GET_INFO query returned NPU1 metadata. This query may transiently resume the NPU; it did not create buffers or contexts, submit commands, or prove inference.

## Development status

P0 — Rust/XDNA feasibility remains in progress. The default IREE Phoenix NPU1 ERT_START_CU packet and XAie transaction ctrlcode ABI are source-traced and have a host-only parser; no NPU command execution or inference has been demonstrated. The Phoenix CDO payload delta is reconciled at aggregate command-count level (−773 words, zero unexplained residual); per-NOP alignment attribution, byte-for-byte Bootgen replay and semantic equivalence remain open. IREE/Bootgen provenance is partial: build-tree and installed `libIREECompiler.so` hashes/Build IDs match, and embedded Bootgen symbols/Ninja dependency metadata are verified; exact archive/object hashes and compact linker arguments remain open. See the dedicated research reports. Driver binding, device-node presence, metadata query and compile-only PDI generation are not acceptance proof.

The active engineering branch is `development`.

- [Current project status](docs/STATUS.md)
- [Development plan](docs/development/PLAN.md)
- [Live development checklist](docs/development/CHECKLIST.md)
- [Architecture](docs/ARCHITECTURE.md)
- [NPU research ledger](docs/NPU-RESEARCH.md)
- [Phoenix CDO/PDI/Bootgen investigation](docs/research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md)
- [XRT C API feasibility report](docs/research/RUST-XRT-C-API-FEASIBILITY.md)
- [amdxdna 6.18.65 ABI map](docs/research/AMDXDNA-6.18.65-ABI-MAP.md)
- [AMD XDNA1 6.18.66 Rust ABI and memory-lifetime design](docs/research/AMDXDNA-6.18.66-RUST-ABI-DESIGN.md)
- [AMD XDNA1 resource ownership and teardown model](docs/research/AMDXDNA-RESOURCE-LIFETIME-MODEL.md)
- [Rust-only Phoenix artifact pipeline feasibility](docs/research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md)
- [IREE Phoenix NPU1 command and ctrlcode ABI](docs/research/IREE-PHOENIX-NPU1-COMMAND-ABI.md)
- [P0 acceptance test plan](docs/P0-TEST-PLAN.md)
- [Roadmap](docs/ROADMAP.md)
- [Confirmed product decisions](docs/USER-DECISIONS.md)
- [Development and diagnostic-output workflow](docs/DEVELOPMENT-WORKFLOW.md)
- [Phoenix NPU feasibility collector and weekly timer](docs/diagnostics/PHOENIX-NPU-FEASIBILITY-COLLECTOR.md)
