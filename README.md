<p align="center"><img src="./logo.svg" width="76" alt="ZERO voice and signal mark" /></p>

<h1 align="center">ZERO</h1>
<p align="center"><strong>A local voice-command assistant for Linux.</strong></p>

ZERO is a local-first personal assistant built around direct voice-command recognition. Version 1 is deliberately **not a conversational AI**: it should recognise an intent, route it to an approved Linux skill, perform the action and provide an audio confirmation.

## Product boundary

- Direct command classification; a transcript is not required.
- Indian English is the initial spoken language.
- Wake phrase: “Hey Zero”.
- Pre-recorded Nova voice confirmations.
- System, application, desktop, media, network, file and developer skills.
- Allowlisted operations, explicit confirmation for destructive or power actions, and OS-managed administrator authentication.
- No LLM dependency in v1.

## Hardware and inference policy

The initial target is CachyOS on AMD Phoenix XDNA1 (PCI ID `1022:1502`), with the `amdxdna` driver and `/dev/accel/accel0`.

Neural-network inference must execute on the AMD XDNA NPU. ZERO must not silently fall back to CPU, NVIDIA CUDA, another GPU or another execution provider. CPU use is permitted for deterministic work such as audio capture, VAD, DSP, buffering, intent routing and Linux operations.

If the supported NPU runtime or model is unavailable, inference must fail closed with a clear diagnostic.

The hardware diagnostic confirmed the PCI device, loaded driver and accelerator node. It did not find `xrt-smi` or XRT libraries, and actual NPU inference has not yet been demonstrated.

## Architecture direction

- Rust for ZERO Core and Linux integration.
- An isolated NPU worker for the experimental AMD Python toolchain.
- AMD XRT/XDNA userspace runtime with AMD IRON / MLIR-AIE / Peano as the leading research path, subject to local validation.
- Desktop and distribution adapters behind stable interfaces.
- PipeWire for audio integration.

## Current milestone: P0 — NPU feasibility

The immediate work is reproducible diagnostics, runtime compatibility research and a minimal inference proof. No driver, firmware, kernel, bootloader or desktop-system changes are authorised by this project stage.

Development is tracked on the [development branch](https://github.com/manivelx/zero/tree/development).

## Engineering documents

- [Architecture](docs/ARCHITECTURE.md)
- [NPU research ledger](docs/NPU-RESEARCH.md)
- [P0 acceptance test plan](docs/P0-TEST-PLAN.md)
- [Roadmap](docs/ROADMAP.md)
- [Confirmed product decisions](docs/USER-DECISIONS.md)