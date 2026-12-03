# ZERO Roadmap

Status: active; all NPU execution gates remain unproven.
The detailed source of truth for execution order and task state is:
- `docs/development/PLAN.md`
- `docs/development/CHECKLIST.md`

## Cross-platform architecture commitment

- Shared Rust core and OS-neutral contracts are part of the architecture now.
- CachyOS/Linux is the only active OS implementation target.
- Windows is reserved future work: keep adapter boundaries and portable state/configuration formats, but do not implement or package a Windows adapter until the owner explicitly requests it.
- Future Windows work must reuse the shared core and independently validate AMD Phoenix XDNA1 driver/runtime support.
- AMD Phoenix XDNA1 is the only active NPU target. Other NPU vendors/generations are deferred future work.

## P0 — Rust/XDNA feasibility and proof

- Rust-only production implementation; Rust NPU worker.
- XRT C API source audit: no-go for the current MLIR_AIE overlay executor; XRT's C++ runtime is not approved for production.
- Exact CachyOS `amdxdna` UAPI/kernel implementation audit for direct Rust ioctl execution.
- Rust-only AIE model emitter/compiler research; no Python IRON or C++-implemented Peano/aiecc dependency.
- Preserve the in-tree driver and firmware.
- Rust-native passthrough command on the physical NPU using a backend that passes the source/ABI gates.
- NPU neural operator and complete classifier proof.
- Final confidence, rejection, argmax and class selection on NPU.
- Negative tests proving no CPU/GPU fallback.

No NPU proof means no voice-model release.

## P1 — Rust audio and direct voice recognition

- PipeWire capture and deterministic audio preprocessing in Rust.
- Indian English initial vocabulary.
- Compact command classifier with unknown/background/near-miss rejection.
- NPU-only learned operations and final classification.
- Bounded intent IDs and deterministic allowlisted parameter validation.

## P2 — ZERO Core and NPU Worker

- Rust workspace and service lifecycle.
- Separate Rust NPU worker over versioned Unix-domain IPC.
- Typed intent, event and skill contracts.
- Artifact/device validation and fail-closed inference policy.
- No C++ or Python source, compiler/runtime dependency or worker in ZERO's production chain.

## P3 — Skills

- System information and health checks.
- pacman, yay and paru operations with explicit semantics and duplicate-upgrade avoidance.
- Applications, desktop adapters, media/MPRIS, PipeWire, networking, file management and developer tools.
- OS-managed administrator authentication; no voice password capture.
- Verify postconditions before reporting success.

## P4 — Nova and wake phrase

- Prerecorded concise confirmations.
- Success, failure, unknown-command and confirmation prompts.
- Separate NPU-only “Hey Zero” detector.
- Fresh post-prompt audio for destructive confirmations; prevent self-trigger.

## P5 — v1 release

- Hardware-in-loop tests, fault injection and false-accept/false-reject evaluation.
- CPU/RAM/NPU power and latency benchmarks based on measurements.
- Installer, updater, uninstall and rollback.
- Security audit, package manifest, reproducible build notes and user documentation.

## Release blockers

- No NPU proof means no voice-model release.
- No CPU/GPU inference fallback is allowed.
- Final confidence/rejection/argmax/class selection must execute on NPU.
- No C++ or Python source/runtime/compiler dependency in ZERO's production chain.
- No kernel, firmware, bootloader, GRUB, SDDM or desktop changes without separate explicit approval.
