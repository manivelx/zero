# ZERO Architecture

## Product boundary

ZERO v1 is a local-first direct voice-command assistant, not a conversational AI. It uses one shared Rust application core. The current platform adapter is CachyOS/Linux; Windows remains reserved future work.

## Active development strategy

The first complete build uses existing NPU compiler/runtime infrastructure. ZERO's application logic remains Rust. The former all-Rust compiler/runtime requirement is deferred to branch `rust-only` and will be revisited after the hybrid product is complete and hardware-validated.

Leading NPU toolchain candidate:
- Xilinx MLIR-AIE / IRON for Phoenix NPU1 / AIE2 workload compilation.
- Peano / LLVM-AIE as the AIE2 compiler backend.
- HRX / `libhrx`, an IREE-based `amdxdna` HAL, as an XRT-userspace-free runtime candidate.
- Rust FFI to the native runtime C ABI for the final application path, only after ABI, memory ownership, artifact compatibility and hardware execution are proven.

This stack is a candidate, not yet validated on the owner's exact CachyOS kernel 6.18.66 family and firmware 1.5.2.380. No CPU tensor fallback is allowed. The initial NPU smoke must force the selected backend explicitly and verify NPU execution.

## Process architecture

```text
PipeWire microphone / explicit test audio
                 |
        Rust Linux audio adapter
                 |
     deterministic VAD / framing / features
                 |
       Rust ZERO Core + typed intent API
                 |
         Rust NPU worker / IPC
                 |
       Rust FFI adapter (candidate)
                 |
       native HRX / libhrx runtime
                 |
       Phoenix XDNA1 NPU (NPU1)
                 |
        final class/intent ID only
                 |
      Rust safety policy / skill router
                 |
     Linux skills + verified postconditions
                 |
         local audio confirmation
```

## Inference boundary

- All learned layers, activations, normalization, reductions, confidence/rejection, argmax and final class selection execute on Phoenix XDNA1.
- CPU may capture audio, buffer, resample, run deterministic VAD/endpointing, compute deterministic log-Mel features, validate bounded parameters, route intents and execute OS actions.
- CPU receives only the final small class/intent ID; it must not derive the selected class or confidence.
- No CPU, NVIDIA GPU, CUDA, ROCm, Vulkan, generic execution-provider or software-inference fallback.
- Missing/incompatible NPU, model or runtime, or failed dispatch, produces a structured error and no inference result.

## ZERO application components (Rust)

- **Core:** lifecycle, typed events/intents, skill registry, authorization, confirmation state machine and orchestration.
- **NPU worker:** device identity, artifact verification, runtime/context lifecycle, reusable buffers, dispatch, completion, timeouts and telemetry.
- **Runtime adapter:** safe wrapper around the audited native C ABI; unsafe FFI and memory mapping isolated in one crate.
- **Audio engine:** PipeWire capture, bounded ring buffers, deterministic preprocessing and feature-contract versioning.
- **Skills:** typed capability declarations, parameter schemas, authorization class, preconditions, execution and postcondition verification.
- **Platform adapters:** Linux D-Bus, MPRIS, Polkit, systemd/logind, XDG and X11/Wayland specifics stay behind platform-neutral Rust contracts. Do not implement Windows now.

## Toolchain boundary

External compiler and runtime dependencies are third-party components, not ZERO-authored code. They require immutable version pins, hashes, licence/provenance review and host compatibility validation. Build-time Python tooling may be used to drive an external compiler and initial test harness. It must not silently become a persistent ZERO product process. The preferred final product path is Rust calling a documented native runtime ABI directly.

No third-party source is copied into ZERO without review. Do not use unpinned moving dependencies for reproducible builds. Do not auto-select a backend that can fall back to CPU tensors.

## Model pipeline

Microphone → deterministic VAD/framing → deterministic log-Mel features → NPU-only wake-word model → NPU-only command classifier → NPU-side confidence/rejection/final class selection → final class ID → typed intent mapping → parameter validation → safety/confirmation policy → skill → state verification → local audio confirmation.

Wake phrase “Hey Zero” is a separate model. During development, push-to-talk and fixed test clips may exercise the command classifier, but the release inference path remains NPU-only.

## Safety and authorization

- Destructive operations require a fresh confirmation tied to the exact pending action.
- Restart/shutdown require fresh spoken confirmation.
- Admin authentication uses Polkit or a trusted terminal prompt; ZERO never captures spoken passwords.
- Recognition is never arbitrary shell text.
- Verify postconditions before speaking success.
- Raw audio and unrestricted transcripts are not logged by default.

## Portability

The shared Rust core and contracts remain OS-neutral. Linux-only APIs, paths, service semantics and desktop integrations stay in Linux adapters. A future Windows adapter must separately prove access to the AMD NPU; shared-core portability does not guarantee Windows NPU support.

## Deferred Rust-only rebuild

The complete Rust-only compiler/emitter/runtime research remains preserved on branch `rust-only`. It is not a prerequisite for the first hybrid product. No existing Rust research is discarded; after hybrid completion, the owner may resume the custom compiler/runtime using the hardware-validated workload as a golden reference.
