# ZERO Development Plan — Hybrid First Build

Last reviewed: 2026-12-05  
Active branch: `development`  
Preserved Rust-only branch: `rust-only`  
Status: Phoenix IREE matmul dispatch proven on owner hardware; native Rust adapter has a CI-compiled explicit `amdxdna` path, while local shared-runtime linking and ZERO model inference remain unverified.

## Mission and fixed decisions

Build ZERO as a local-first, direct voice-command assistant, not conversational AI. ZERO's application, core, typed contracts, skills, safety policy, orchestration and Linux integration remain Rust. The first build uses IREE AMD-AIE/Peano and IREE's `amdxdna` HAL for the owner's AMD Phoenix XDNA1 NPU. The former all-Rust compiler/runtime research remains preserved on `rust-only`.

- CachyOS/Linux now; Windows adapter is future work only.
- Phoenix XDNA1 `npu1_4col` only.
- All learned operations, confidence/rejection and final class selection execute on the NPU.
- CPU is allowed for deterministic capture/DSP/features, policy, routing and OS actions.
- No CPU/GPU/software inference fallback.
- Do not change host kernel, driver, firmware, boot, permissions, udev or desktop settings without separate approval.

## Evidence and current gates

### Completed
- [x] Preserve Rust-only research on `rust-only`.
- [x] Accept hybrid-first architecture and record ADR-0001.
- [x] Build IREE AMD-AIE Phoenix artifacts with Peano.
- [x] Owner ran a BF16 256×256×256 matmul through explicit IREE `amdxdna` HAL on Phoenix `npu1_4col`; runner returned `RESULT=PASS` and `NPU_EXECUTION=SUCCESS` (exit 0).
- [x] Add fail-closed Rust NPU identity contract.
- [x] Add Rust Phoenix backend bridge into the fail-closed NPU engine, with input-shape and class-ID bounds checks.
- [x] Add typed command routing, exact-action confirmation and authorization-token skill executor interface.
- [x] Add deterministic CPU-side audio/log-Mel preprocessing candidate with unit tests.
- [x] Add allowlisted Rust Linux skill executor with exact power-action confirmation and unit tests.


### 2026-12-05 development evidence
- [x] Remove the native adapter's broad `use_all_available_drivers` registration; the adapter retains explicit `amdxdna` driver/device creation. Source commit: `4d19fda6b1ffd28bc7adff8003d0f0096197f55a`.
- [ ] Verify this adapter configuration in completed CI and inspect local shared-runtime linking.
- [ ] Verify exact Peano source/patch and binary hashes, IREE runtime build configuration, and required shared-library symbol exports using the new read-only owner preflight.
- [ ] Do not infer ZERO model inference from the existing Phoenix matmul acceptance.

### Important limits
The pinned IREE test utility explicitly defines `--max_elements_to_check=0` as checking all elements. The owner's run therefore validated every output element against the generated reference. This proves numerical correctness for the matmul workload, but does not prove the native Rust C-API adapter, trained model, voice pipeline, or assistant is complete.

### Remaining work
1. Verify the configured IREE/Peano build, external amdxdna registration, and exact installed headers/runtime libraries.
2. Build and link the shared IREE runtime, compile the native adapter against pinned headers, and validate VMFB dispatch plus class-ID readback on Phoenix.
3. Build deterministic model fixtures; compile a complete graph with learned operations, confidence/rejection and argmax on NPU.
4. Train the first Indian-English command model; version labels, data provenance, feature contract and golden vectors.
5. Validate the new PipeWire capture transport on the owner PC, connect it to VAD/log-Mel/fixed-shape processing, then freeze the feature contract with golden vectors and real microphone recordings.
6. Connect the tested Linux skill adapter only to real NPU-selected class IDs.
7. Add speech confirmation and safe postcondition checks.
8. Deliver one consolidated build/test script and pass repository plus actual Phoenix hardware acceptance.

## Resource and performance rules

Load one runtime instance/session and reuse it. Measure cold start, warm inference, transfer, dispatch, CPU/RSS separately. No speedup or latency claim without same-host measurements. Keep raw audio/transcripts out of logs by default.

## Completion criteria

"Build complete" means reproducible source/toolchain/model packaging and all repository tests pass. "NPU validated" additionally requires owner-side logs proving the trained ZERO model's complete graph executes on Phoenix with verified output. "Assistant complete" additionally requires end-to-end microphone-to-safe-skill-to-audio-confirmation testing.
