# ZERO Architecture

## Product boundary

ZERO v1 is a local-first, direct voice-command assistant. It is not an LLM chat assistant. New capabilities are added as independent skills. Conversational intelligence, if ever added, is a separate optional subsystem and cannot become a dependency of the v1 core.

## Hard inference boundary

- Every learned/neural model operation executes on the AMD XDNA1 NPU and nowhere else.
- This includes learned layers, activations, normalization, reductions that belong to the model, logits processing, confidence calculation, threshold/rejection, argmax and final class selection.
- CPU use is allowed for deterministic audio capture, buffering, resampling, VAD/endpointing, FFT/log-Mel feature extraction, bounded parameter validation, routing, IPC and Linux system calls.
- CPU may read back the final small class/intent ID and map it to a typed intent. It must not calculate confidence, rejection, argmax or the selected class.
- No CPU, CUDA, Vulkan, ROCm, NVIDIA GPU or other execution-provider fallback is permitted for neural model execution.
- The NPU worker fails closed if it cannot identify and initialize the expected XDNA1 device/runtime.
- A model artifact is accepted only when its manifest, checksum, expected device generation, supported precision, feature configuration and operator set match the installed worker.

## Process boundaries

### ZERO Core (Rust)

Owns lifecycle, typed command/event contracts, skill registry, authorization, confirmations, system capability discovery and audio playback orchestration. It does not embed experimental XDNA runtime details in the core.

### NPU Worker (Rust)

Owns NPU runtime initialization, device identity checks, model/artifact loading, buffer management, dispatch, completion handling, profiling and inference errors. It communicates with ZERO Core over a versioned, permission-restricted Unix-domain socket using typed messages.

The worker has no API for selecting CPU/GPU providers. If the NPU is unavailable or dispatch fails, it returns a structured error and no inference result.

### XDNA host backend (Rust)

The XRT C API (L0) has been source-audited and has no matching C entry points for the modern `register_xclbin + hw_context + kernel(MLIR_AIE)` overlay flow used by the inspected Phoenix executor. XRT's native runtime and the AMD SHIM are C++-implemented dependencies, so they are not approved in ZERO's production dependency chain under the strict language policy. Keep XRT as a source/reference comparison only; do not install or link it without a separate explicit owner exception.

The next Rust-native execution candidate is direct `amdxdna` ioctl submission (L2), audited against the exact CachyOS kernel UAPI. A third-party RLX direct path reports a Phoenix command-completion hang and uses a newer kernel ABI; this is a risk signal, not a reproduced ZERO result. No C++ shim or C++ compiler/runtime dependency is an automatic fallback.

### Compiler and artifact pipeline

ZERO-authored model descriptions, artifact manifests, AIE emission and compiler tooling are Rust. Python-based IRON design scripts, C++-implemented Peano/aiecc binaries and Python/C++ inference runtimes are not approved in the production path. A Rust-only compiler route is a hard prerequisite; if none is available, compiler integration remains blocked rather than relaxing the language policy.

### Voice Engine

PipeWire capture, audio ring buffers, deterministic VAD, sample-rate conversion and feature extraction are host-side signal processing. Neural wake-word and command classifiers are separate NPU-only models. No speech transcript is required.

### Intent and parameters

The neural classifier emits a typed `ClassId` selected on the NPU. The `zero-npu-contract` API exposes only this class ID; logits, confidence values and intermediate tensors do not cross the NPU boundary. CPU maps that ID to a typed intent and validates constrained parameters. It must not derive the class through host-side neural arithmetic. Speech must never become arbitrary shell text or executable commands.

## NPU execution stack

Current host-runtime research direction: direct Rust `amdxdna` ioctl submission, subject to exact CachyOS kernel ABI review and a hardware proof. XRT 2.21.75 remains a source reference only; it is not an approved production dependency.

Compiler path: Rust-authored AIE representation/emission and a Rust-only compiler/toolchain. Python-based IRON and C++-implemented Peano/aiecc binaries are not approved under the current policy. Compiler integration remains blocked until a compliant route is proven.

- `amdxdna`: existing Linux kernel driver and UAPI; ZERO's Rust ioctl backend is an unproven candidate.
- XRT/XDNA SHIM: C++-implemented reference only; not an approved production dependency.
- MLIR-AIE/Peano: research references only; C++/Python compiler binaries are not approved under the current policy.
- NPU1/Phoenix: expected device family for PCI ID 1022:1502; runtime metadata must verify actual target/geometry.

Open-XDNA and other third-party implementations are references, not code to copy blindly. Review licences and host-side operations before adopting any component.

## Model pipeline

Microphone → deterministic VAD/framing → deterministic log-Mel features → NPU command classifier → NPU confidence/rejection/argmax → final class ID → typed intent mapping → parameter validation → safety/confirmation policy → skill → state verification → Nova confirmation.

Wake phrase “Hey Zero” is a separate model and is also NPU-only. During development, push-to-talk or explicit test clips can exercise command classification without weakening the final wake-phrase requirement.

## Skill architecture

Skills expose typed capability declarations, parameter schemas, preconditions, authorization class, execution and postcondition verification. Skills never receive arbitrary shell commands from recognition. Platform-specific implementations are selected through adapters.

Initial domains: system maintenance, package management, applications, desktop/window management, media, audio, connectivity, files, developer tools and power management.

## Portability

Desktop and distribution are runtime capabilities, not core assumptions. The first adapter targets the current CachyOS/BSPWM/X11 machine. Future adapters may target Wayland compositors and other desktop environments without changing voice, intent, permission or skill contracts.

Prefer standard interfaces where possible: D-Bus, MPRIS, PipeWire, Polkit, systemd/logind, XDG desktop entries and NetworkManager. Use X11/Wayland-specific adapters only for functions without a portable interface.

## Safety and authorization

- Destructive operations require a spoken confirmation tied to a short-lived pending action.
- Restart and shutdown require a spoken confirmation.
- Administrator authentication is handled by the operating system (Polkit or a trusted terminal prompt); ZERO never records or accepts spoken passwords.
- Package operations are explicit typed operations with separate pacman, yay and paru commands.
- “Update system” coordinates pacman, yay and paru as requested by the owner, but must avoid duplicate repository upgrades and detect conflicts before executing.
- Verify actual system state before speaking success.
- Unknown, low-confidence, ambiguous or unsupported commands are rejected.
- Confirmations must use fresh audio captured after the prompt; buffered pre-prompt audio cannot authorize an action.

## Observability

Logs record intent IDs, model/runtime versions, timings, action outcomes and error codes. They must not record raw audio by default, passwords, secrets or unrestricted speech transcripts.

## Open questions deliberately deferred

- Whether a Rust implementation of the exact kernel 6.18.65 ioctl flow can execute an MLIR_AIE overlay on Phoenix; a third-party direct implementation reports a hang on a different kernel ABI.
- Direct Rust ioctl execution on the verified CachyOS 6.18.65 NPU1 KMQ path.
- A fully Rust-only AIE model compiler/emitter and artifact format.
- Exact supported precision and operator set for the chosen NPU1 classifier.
- Whether the complete confidence/rejection/argmax composition can be fused into one or two NPU submissions.
- Final audio frame/window sizes, command vocabulary and model architecture after measured experiments.
