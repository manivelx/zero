# ZERO Architecture

## Product boundary

ZERO v1 is a local-first direct voice-command assistant, not a conversational AI. It uses one shared Rust application core. The current platform adapter is CachyOS/Linux; Windows remains reserved future work.

## Active development strategy

The first complete build uses an existing Phoenix NPU compiler/runtime. ZERO's application, core, skills, safety policy, orchestration and Linux integration remain Rust. The former all-Rust compiler/runtime requirement is deferred to branch `rust-only`.

### Primary toolchain candidate

- **IREE AMD-AIE:** model compiler and runtime plugin.
- **Peano / LLVM-AIE:** AIE2 tile compiler backend.
- **IREE `amdxdna` HAL:** native runtime path to the in-tree Linux `amdxdna` driver.
- **Target:** `npu1_4col` for Phoenix XDNA1, not XDNA2 `npu2`.
- **Product integration:** Rust FFI to IREE's C runtime API after its ABI, model loading, buffer ownership and async/sync lifetime contracts are audited.

The user's previous lab already built compile-only Phoenix artifacts through IREE AMD-AIE. A separate PDI context smoke passed, but no ERT command or inference was run. Existing community evidence reports Phoenix execution through IREE's `amdxdna` HAL; that evidence used different kernel/firmware versions and does not establish compatibility with the owner's current firmware 1.5.2.380.

The XRT C API no-go finding applies to the previously inspected XRT executor API, not to IREE's own `amdxdna` HAL. Do not add XRT merely because the compiler or other projects use it. HRX/MLIR-AIE remains an alternative only after its XDNA1 compatibility is established; its current HRX runbook is XDNA2-oriented.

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
       Rust FFI adapter (IREE C API)
                 |
          IREE amdxdna HAL
                 |
       Phoenix XDNA1 NPU (npu1_4col)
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
- **Runtime adapter:** safe wrapper around the audited IREE C runtime API; unsafe FFI and memory mapping isolated in one crate.
- **Audio engine:** PipeWire capture, bounded ring buffers, deterministic preprocessing and feature-contract versioning.
- **Skills:** typed capability declarations, parameter schemas, authorization class, preconditions, execution and postcondition verification.
- **Platform adapters:** Linux D-Bus, MPRIS, Polkit, systemd/logind, XDG and X11/Wayland specifics stay behind platform-neutral Rust contracts. Do not implement Windows now.

## Toolchain boundary

External compiler/runtime dependencies are third-party components, not ZERO-authored code. They require immutable version pins, hashes, licence/provenance review and exact-host compatibility validation. External Python/C++ build tools may be used where required by the selected toolchain. The final application should call a native C API from Rust rather than launching a process for each inference.

No third-party source is copied into ZERO without review. Do not use unpinned moving dependencies. Do not auto-select a backend that can fall back to CPU inference.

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
