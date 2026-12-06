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
- **Product integration:** feature-gated native Rust FFI adapter against the pinned IREE C runtime API; shared-runtime linking and actual device dispatch remain acceptance gates.

The owner's IREE AMD-AIE lab built Phoenix artifacts and has now passed a real BF16 256×256×256 matmul through the explicit `amdxdna` HAL on Phoenix `npu1_4col`. The pinned IREE test utility defines `--max_elements_to_check=0` as checking every tensor element, so the owner's run passed full element-by-element numerical comparison against the generated reference. This validates a known-answer NPU workload on the owner's firmware 1.5.2.380; it does not yet validate a ZERO command model or the Rust C-API adapter.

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
- **Runtime adapter:** fail-closed Rust runtime/model contract and Phoenix backend bridge are implemented; the feature-gated IREE C-API adapter creates the explicit driver/device, loads a VMFB, allocates one typed input buffer per loaded model, verifies its byte length and refreshes it through the pinned IREE H2D transfer API for each inference. It reuses the runtime call and reads a scalar NPU-selected class ID. Pinned-header compilation, assistant/evaluator/worker type-checks and bounded worker IPC tests passed CI #1415. Current-source shared-runtime linking, model loading, VMFB dispatch and Phoenix command inference remain unvalidated.
- **Audio engine:** deterministic mono/resampling/log-Mel preprocessing, streaming energy VAD/endpointing and fixed-shape packing are implemented; The PipeWire capture transport now uses a persistent pw-cat process and bounded Rust channel; owner-side capture validation, VAD integration and frozen feature-contract versioning remain pending.
- **Skills:** fixed-allowlist Linux process executor is implemented for time, media, volume, terminal, lock and confirmed power actions; capability declarations, full preconditions and verified postconditions remain pending.
- **Platform adapters:** Linux D-Bus, MPRIS, Polkit, systemd/logind, XDG and X11/Wayland specifics stay behind platform-neutral Rust contracts. Do not implement Windows now.

## Toolchain boundary

External compiler/runtime dependencies are third-party components, not ZERO-authored code. They require immutable version pins, hashes, licence/provenance review and exact-host compatibility validation. External Python/C++ build tools may be used where required by the selected toolchain. The final application should call a native C API from Rust rather than launching a process for each inference.

No third-party source is copied into ZERO without review. Do not use unpinned moving dependencies. Do not auto-select a backend that can fall back to CPU inference.

## Model pipeline

Push-to-talk audio → deterministic VAD/framing → deterministic log-Mel features → NPU-only command classifier → NPU-side confidence/rejection/final class selection → final class ID → typed intent mapping → parameter validation → safety/confirmation policy → skill → state verification → local audio confirmation.

Wake phrase “Hey Zero” is deferred as a separate future model. V1 starts with push-to-talk and fixed test clips; the release command-inference path remains NPU-only.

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
