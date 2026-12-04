# ZERO Hybrid Build Plan

## Verified foundation
- [x] Phoenix XDNA1 device and amdxdna driver identified.
- [x] IREE AMD-AIE / Peano toolchain pinned.
- [x] Real BF16 256×256×256 Phoenix NPU matmul passed full element-by-element numerical validation.
- [x] Rust NPU identity and no-fallback policy contract.
- [x] Typed intent boundary and exact-action confirmation gate.
- [x] Optional generated IREE binding scaffold and C-API lifecycle audit.
- [x] Deterministic CPU-side audio/log-Mel preprocessing candidate with unit tests.

## Remaining release gates
- [ ] Verify local IREE headers, runtime libraries and AMD XDNA HAL registration are from the same pinned build.
- [ ] Implement and compile the native Rust IREE C-API adapter; persistent instance/session/device/call and validated buffer ownership.
- [ ] Execute a deterministic ZERO VMFB through the Rust adapter on the physical Phoenix NPU.
- [ ] Implement NPU-side confidence/rejection and final class selection; verify no host-side logits or argmax.
- [ ] Freeze the audio feature contract using golden waveform/feature vectors and the training pipeline.
- [ ] Review public dataset licences and collect/approve real Indian-English recordings; no synthetic dataset masquerading as real recordings.
- [ ] Train, evaluate and version the first command classifier with speaker/session-separated metrics.
- [ ] Implement PipeWire microphone capture and bounded push-to-talk/endpointing.
- [ ] Implement typed Linux skills with parameter allowlists, authorization, postcondition checks and exact destructive-action confirmation.
- [ ] Add local audio confirmations with provenance/licence review.
- [ ] Run complete owner-side acceptance, clean install/update/uninstall/rollback and hardware-in-loop fault tests.

## Non-negotiable
No CPU/GPU/software inference fallback. If the Phoenix NPU, IREE runtime, model artifact or dispatch is unavailable or invalid, inference fails closed. No host-side class selection. No kernel, driver, firmware, boot, permissions, udev or desktop changes without separate owner approval. Windows and other NPUs remain future work.
