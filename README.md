<h1 align="center">ZERO · Personal Linux Assistant</h1>

<p align="center">
  <img src="https://readme-typing-svg.demolab.com?font=JetBrains+Mono&weight=600&size=18&duration=2800&pause=900&color=E53935&center=true&vCenter=true&width=900&lines=RUST%20%20%C2%B7%20%20LINUX%20%20%C2%B7%20%20VOICE-ASSISTANT%20%20%C2%B7%20%20AMD-XDNA" alt="rust, linux, voice-assistant, amd-xdna" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/RUST-171717?style=for-the-badge&labelColor=E53935" alt="rust" />
  <img src="https://img.shields.io/badge/LINUX-171717?style=for-the-badge&labelColor=E53935" alt="linux" />
  <img src="https://img.shields.io/badge/VOICE-ASSISTANT-171717?style=for-the-badge&labelColor=E53935" alt="voice-assistant" />
  <img src="https://img.shields.io/badge/AMD-XDNA-171717?style=for-the-badge&labelColor=E53935" alt="amd-xdna" />
</p>

<p align="center">
  <a href="https://github.com/manivelx">GITHUB</a> · <a href="https://manivelx.github.io">PORTFOLIO</a>
</p>

---

ERO is a local-first, modular voice assistant. The first release is a direct voice-command assistant for Linux, not a conversational AI.

## Non-negotiable inference policy

All neural-network inference must execute exclusively on the AMD XDNA NPU. ZERO must never silently fall back to CPU, NVIDIA CUDA, another GPU, or another execution provider. CPU execution is permitted for ordinary deterministic work such as audio capture, VAD, DSP, buffering, parameter parsing, routing, and Linux system operations.

If the supported NPU runtime or model is unavailable, inference fails closed with a clear diagnostic.

## Initial target

- CachyOS Linux
- AMD Ryzen 7 8700F, Phoenix XDNA1 NPU (PCI ID 1022:1502)
- amdxdna kernel driver and /dev/accel/accel0
- 32 GB RAM
- NVIDIA GT 740 (never an inference target)
- BSPWM/X11 as the first desktop adapter, not a permanent dependency
- PipeWire audio integration

The initial hardware diagnostic confirmed the NPU PCI device, loaded amdxdna module, and accelerator node. It did not find xrt-smi or XRT libraries; actual NPU inference is not yet proven.

## v1 voice scope

- Indian English command recognition
- Direct command classification; no transcript requirement
- Wake phrase: Hey Zero
- Pre-recorded Nova voice confirmations
- System, application, desktop, media, network, file, and developer skills
- Allowlisted operations, explicit confirmation for destructive/power actions, and OS-managed administrator authentication

## Architecture direction

- Rust for ZERO Core and system integration
- An isolated NPU worker process for the experimental AMD Python toolchain
- AMD XRT/XDNA userspace runtime + AMD IRON / MLIR-AIE / Peano as the leading NPU path, subject to local validation
- Desktop and distribution adapters behind stable interfaces
- No LLM dependency in v1

## Development status

P0 — NPU feasibility is in progress. The repository is being established around reproducible diagnostics, documented hardware/runtime compatibility, and a minimal NPU inference proof. No system-level driver, firmware, kernel, bootloader, or desktop changes are authorized by this project stage.

Active engineering work is on the [development branch](https://github.com/manivelx/zero/tree/development).

- [Architecture](https://github.com/manivelx/zero/blob/development/docs/ARCHITECTURE.md)
- [NPU research ledger](https://github.com/manivelx/zero/blob/development/docs/NPU-RESEARCH.md)
- [P0 acceptance test plan](https://github.com/manivelx/zero/blob/development/docs/P0-TEST-PLAN.md)
- [Roadmap](https://github.com/manivelx/zero/blob/development/docs/ROADMAP.md)
- [Confirmed product decisions](https://github.com/manivelx/zero/blob/development/docs/USER-DECISIONS.md)
