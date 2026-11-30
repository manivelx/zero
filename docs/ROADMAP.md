# ZERO Roadmap

## P0 — NPU feasibility and proof

Status: in progress; no inference proof yet.

Acceptance gates:
1. Read-only inventory of kernel, PCI identity, driver, firmware, permissions, memlock, XRT packages and libraries.
2. A mutually compatible userspace XRT + XDNA plugin/SHIM is available without replacing the current kernel module or firmware.
3. XRT identifies the correct NPU1/Phoenix device.
4. A passthrough test executes and returns correct data.
5. A small neural model executes with all learned operations on the NPU; outputs match a deterministic host reference within a documented tolerance.
6. Runtime is configured to fail closed; no CPU/GPU execution provider is available as a fallback.
7. Repeat-run stability and latency are measured on the user's actual machine.

Deliverables: NPU research ledger, read-only diagnostic tool, version/compatibility lock, minimal NPU kernel test, NPU-only model proof and evidence report.

## P1 — Direct voice recognition

- PipeWire capture and deterministic audio preprocessing.
- Indian English initial vocabulary.
- Train/validate compact command classifier with negative/unknown samples and varied speakers/noise.
- Test INT8 support; choose the smallest validated precision/operator combination.
- All neural operations on NPU.
- Bounded intent IDs, confidence/rejection policy and deterministic parameter extraction.

## P2 — ZERO Core

- Rust workspace and service lifecycle.
- Versioned Unix-domain IPC to NPU worker.
- Typed intent, event and skill contracts.
- Fail-closed inference policy.
- Capability discovery, permission classes and pending-confirmation state machine.

## P3 — Skills

- System information and health checks.
- pacman, yay and paru update operations with explicit semantics and duplicate-upgrade avoidance.
- Applications, desktop adapters, media/MPRIS, PipeWire, networking, file management and developer tools.
- OS-managed admin authentication; no voice password capture.
- Verify postconditions before reporting success.

## P4 — Nova

- Pre-recorded concise confirmations.
- Success, failure, unknown-command and confirmation prompts.
- Voice asset format, sample rate and loudness normalization documented.

## P5 — Wake phrase and background service

- Hey Zero detector is a separate NPU-only model.
- PipeWire background capture with bounded buffering and privacy controls.
- Start/stop controls, service restart handling and resource monitoring.

## P6 — v1.0 release

- Hardware-in-loop tests, fault injection and false-accept/false-reject evaluation.
- CPU/RAM/NPU power and latency benchmarks, reported only from measurements.
- Installer, updater, uninstall and rollback.
- Security audit, package manifest, reproducible build notes and user documentation.

## Release blockers

- No NPU proof means no voice-model release.
- No CPU/GPU fallback is allowed to bypass a failed NPU test.
- No kernel, firmware, bootloader, GRUB, SDDM, or desktop changes without separate explicit approval.
- No destructive skill is enabled without a tested confirmation and authorization policy.