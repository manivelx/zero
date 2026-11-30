# ZERO Architecture

## Product boundary

ZERO v1 is a local-first, direct voice-command assistant. It is not an LLM chat assistant. New capabilities are added as independent skills. Conversational intelligence, if ever added, is a separate optional subsystem and cannot become a dependency of the v1 core.

## Hard inference boundary

- Every learned/neural model operation executes on the AMD XDNA NPU and nowhere else.
- CPU use is allowed for deterministic audio capture, buffering, resampling, VAD, FFT/log-Mel feature extraction, parameter parsing, routing, IPC, and Linux system calls.
- No CPU, CUDA, Vulkan, ROCm, or other execution-provider fallback is permitted for neural model execution.
- The NPU worker must fail closed if it cannot identify and initialize the expected XDNA1 device/runtime.
- A model artifact is accepted only when its manifest, checksum, expected device generation, supported precision, and operator set match the installed worker.

## Process boundaries

### ZERO Core (Rust)

Owns lifecycle, typed command/event contracts, skill registry, authorization, confirmations, system capability discovery, and audio playback orchestration. It does not embed the experimental XDNA compiler/runtime in-process.

### NPU Worker (initially Python, isolated environment)

Owns NPU runtime initialization, model loading, inference, device identity checks, and inference profiling. It communicates with ZERO Core over a permission-restricted Unix-domain socket using versioned typed messages. It has no API for selecting CPU/GPU providers.

Rust/Python is a deliberate boundary: the current AMD IRON programming interface is Python-based, while the long-lived assistant core benefits from Rust. The IPC contract keeps the experimental toolchain replaceable.

### Voice Engine

PipeWire capture, audio ring buffers, deterministic VAD, sample-rate conversion and feature extraction are host-side signal processing. Neural wake-word and command classifiers are separate model invocations on the NPU. No speech transcript is required.

### Intent and parameters

The neural classifier emits a bounded intent ID and confidence information. Deterministic parsers may extract constrained parameters such as a volume percentage or a known application identifier. They must not turn speech into shell text or executable commands.

## NPU execution stack

Leading candidate: AMD XRT + XDNA SHIM + AMD IRON (built on Xilinx MLIR-AIE) + Peano/LLVM-AIE. This is a candidate stack, not yet validated on this host.

- XRT/XDNA SHIM: host runtime, device buffers, command submission.
- MLIR-AIE/IRON: graph and AIE2 tile/dataflow construction.
- Peano: LLVM-based compiler backend for AIE2 kernels.
- amdxdna: Linux kernel driver.
- NPU1/Phoenix: expected device family for PCI ID 1022:1502; runtime discovery must still verify the actual target/geometry.

Open-XDNA is a valuable bring-up and implementation reference, not a dependency to copy blindly. IREE's AMD AIE backend remains an alternative for imported ONNX graphs, but its wake-word example is explicitly hybrid (CPU ReLU/requantization), which does not satisfy ZERO's strict inference boundary without redesign.

## Model pipeline

Microphone -> deterministic VAD/framing -> deterministic log-Mel features -> NPU command classifier -> bounded intent ID -> parameter validation -> safety/confirmation policy -> skill -> state verification -> Nova confirmation.

Wake phrase 'Hey Zero' is a separate model and is also NPU-only. During development, push-to-talk or explicit test clips can exercise command classification without weakening the final wake-phrase requirement.

## Skill architecture

Skills expose typed capability declarations, parameter schemas, preconditions, authorization class, execution, and postcondition verification. Skills never receive arbitrary shell commands from recognition. Platform-specific implementations are selected through adapters.

Initial domains: system maintenance, package management, applications, desktop/window management, media, audio, connectivity, files, developer tools, and power management.

## Portability

Desktop and distribution are runtime capabilities, not core assumptions. The first adapter targets the current CachyOS/BSPWM/X11 machine. Future adapters may target Wayland compositors and other desktop environments without changing voice, intent, permission, or skill contracts.

Prefer standard interfaces where possible: D-Bus, MPRIS, PipeWire, Polkit, systemd/logind, XDG desktop entries, and NetworkManager. Use X11/Wayland-specific adapters only for functions without a portable interface.

## Safety and authorization

- Destructive operations require a spoken confirmation tied to a short-lived pending action.
- Restart and shutdown also require a spoken confirmation.
- Administrator authentication is handled by the operating system (Polkit or a trusted terminal prompt); ZERO never records or accepts spoken passwords.
- Package operations are explicit typed operations with separate pacman, yay, and paru commands.
- 'Update system' coordinates pacman, yay and paru as requested by the user, but must avoid duplicate repository upgrades and detect conflicts before executing.
- Verify actual system state before speaking success.
- Unknown, low-confidence, ambiguous, or unsupported commands are rejected.

## Observability

Logs record intent IDs, model/runtime versions, timings, action outcomes and error codes. They must not record raw audio by default, passwords, secrets, or unrestricted speech transcripts.

## Open questions deliberately deferred

- Exact XRT/plugin/driver/firmware version set for the current CachyOS kernel.
- Exact supported precision and operator set for the chosen NPU1 CNN.
- Final audio frame/window sizes, command vocabulary and model architecture after measured experiments.
- Exact package update sequencing after checking the user's installed pacman/yay/paru versions and configuration.