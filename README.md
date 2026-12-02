<p align="center">
  <img src="./readme-banner.svg" alt="ZERO · Personal Linux Assistant — LOCAL VOICE COMMANDS · RUST CORE · AMD XDNA RESEARCH" width="100%" />
</p>

<p align="center"><strong>ZERO is a local-first, modular voice assistant. The first release is a direct voice-command assistant for Linux, not a conversational AI.</strong></p>

<p align="center">
  <img src="https://img.shields.io/badge/CORE-RUST___PLANNED-F59E0B?style=for-the-badge&labelColor=171717" alt="CORE: RUST · PLANNED" />
  <img src="https://img.shields.io/badge/V1_MODE-DIRECT_VOICE_COMMANDS-38BDF8?style=for-the-badge&labelColor=171717" alt="V1 MODE: DIRECT VOICE COMMANDS" />
  <img src="https://img.shields.io/badge/INFERENCE-AMD_XDNA___STRICT_POLICY-A78BFA?style=for-the-badge&labelColor=171717" alt="INFERENCE: AMD XDNA · STRICT POLICY" />
</p>

<p align="center">
  <a href="https://github.com/manivelx/zero"><img src="https://img.shields.io/badge/GITHUB-SOURCE-181717?style=for-the-badge&logo=github&logoColor=white" alt="GitHub repository" /></a> &nbsp; <a href="https://manivelx.github.io"><img src="https://img.shields.io/badge/PORTFOLIO-MANIVELX.GITHUB.IO-EC4899?style=for-the-badge" alt="Portfolio website" /></a> &nbsp; <a href="https://www.linkedin.com/in/mr-manivel-r/"><img src="https://img.shields.io/badge/LINKEDIN-PROFILE-0A66C2?style=for-the-badge&logo=linkedin&logoColor=white" alt="LinkedIn profile" /></a>
</p>

---

<h2 align="center">• non-negotiable inference policy •</h2>
<hr />

All neural-network inference must execute exclusively on the AMD XDNA NPU. ZERO must never silently fall back to CPU, NVIDIA CUDA, another GPU, or another execution provider. CPU execution is permitted for ordinary deterministic work such as audio capture, VAD, DSP, buffering, parameter parsing, routing, and Linux system operations.

If the supported NPU runtime or model is unavailable, inference fails closed with a clear diagnostic.

<h2 align="center">• initial target •</h2>
<hr />

- CachyOS Linux
- AMD Ryzen 7 8700F, Phoenix XDNA1 NPU (PCI ID 1022:1502)
- amdxdna kernel driver and /dev/accel/accel0
- 32 GB RAM
- NVIDIA GT 740 (never an inference target)
- BSPWM/X11 as the first desktop adapter, not a permanent dependency
- PipeWire audio integration

The initial hardware diagnostic confirmed the NPU PCI device, loaded amdxdna module, and accelerator node. It did not find xrt-smi or XRT libraries; actual NPU inference is not yet proven.

<h2 align="center">• v1 voice scope •</h2>
<hr />

- Indian English command recognition
- Direct command classification; no transcript requirement
- Wake phrase: Hey Zero
- Pre-recorded Nova voice confirmations
- System, application, desktop, media, network, file, and developer skills
- Allowlisted operations, explicit confirmation for destructive/power actions, and OS-managed administrator authentication

<h2 align="center">• architecture direction •</h2>
<hr />

- Rust for ZERO Core and system integration
- An isolated NPU worker process for the experimental AMD Python toolchain
- AMD XRT/XDNA userspace runtime + AMD IRON / MLIR-AIE / Peano as the leading NPU path, subject to local validation
- Desktop and distribution adapters behind stable interfaces
- No LLM dependency in v1

<h2 align="center">• development status •</h2>
<hr />

P0 — NPU feasibility is in progress. The repository is being established around reproducible diagnostics, documented hardware/runtime compatibility, and a minimal NPU inference proof. No system-level driver, firmware, kernel, bootloader, or desktop changes are authorized by this project stage.

Active engineering work is on the [development branch](https://github.com/manivelx/zero/tree/development).

- [Architecture](https://github.com/manivelx/zero/blob/development/docs/ARCHITECTURE.md)
- [NPU research ledger](https://github.com/manivelx/zero/blob/development/docs/NPU-RESEARCH.md)
- [P0 acceptance test plan](https://github.com/manivelx/zero/blob/development/docs/P0-TEST-PLAN.md)
- [Roadmap](https://github.com/manivelx/zero/blob/development/docs/ROADMAP.md)
- [Confirmed product decisions](https://github.com/manivelx/zero/blob/development/docs/USER-DECISIONS.md)
