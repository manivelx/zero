<p align="center">
  <img src="https://capsule-render.vercel.app/api?type=rect&color=0:101010,100:351010&height=170&section=header&text=ZERO%20%C2%B7%20Personal%20Linux%20Assistant&fontSize=40&fontColor=ffffff&fontAlignY=42&desc=RUST%20%C2%B7%20LOCAL-FIRST%20VOICE%20ASSISTANT%20%C2%B7%20AMD%20XDNA&descAlignY=70&descSize=14" alt="ZERO · Personal Linux Assistant — RUST · LOCAL-FIRST VOICE ASSISTANT · AMD XDNA" width="100%" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/BUILT%20BY-MANIVELX-E53935?style=for-the-badge&labelColor=171717" alt="Built by manivelx" />
  <a href="https://github.com/manivelx"><img src="https://img.shields.io/badge/GITHUB-%40manivelx-ffffff?style=for-the-badge&logo=github&logoColor=white&labelColor=171717" alt="GitHub profile" /></a>
  <a href="https://manivelx.github.io"><img src="https://img.shields.io/badge/PORTFOLIO-VISIT-E53935?style=for-the-badge&labelColor=171717" alt="Portfolio" /></a>
</p>

---

ZERO is a local-first, modular voice assistant. The first release is a direct voice-command assistant for Linux, not a conversational AI.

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
