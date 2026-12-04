# Hybrid First-Build Checklist

This checklist is active on `development`. The original Rust-only checklist remains on `rust-only`.

## H0 — Architecture preservation
- [x] Create `rust-only` snapshot branch from the pre-transition `development` head.
- [x] Record ADR-0001 and update README, architecture, plan, status and owner decisions.
- [x] Record existing MLIR-AIE/Peano/HRX candidate and compatibility caveats.
- [ ] Verify the `rust-only` and `development` branch heads and preserve the snapshot commit SHA in the release notes.

## H1 — Toolchain preflight and pinning
- [x] Add read-only consolidated host/toolchain preflight script.
- [ ] Owner runs preflight and uploads the report.
- [ ] Pin MLIR-AIE/IRON release and immutable source revision.
- [ ] Pin Peano/LLVM-AIE compiler release/revision and hash.
- [ ] Pin HRX/libhrx release/revision and hash; verify NPU1 support.
- [ ] Audit all licences, provenance, ABI and transitive runtime dependencies.
- [ ] Confirm exact compatibility with CachyOS kernel 6.18.66 family and firmware 1.5.2.380.

## H2 — Known-answer NPU smoke
- [ ] Compile minimal NPU1 workload with the pinned toolchain.
- [ ] Force HRX explicitly; reject CPU-only tensor fallback.
- [ ] Verify runtime identifies Phoenix NPU1 and opens the expected device.
- [ ] Dispatch known inputs and compare every output element with expected values.
- [ ] Capture cold/warm latency, transfer/dispatch timing, CPU usage and RSS.
- [ ] Preserve complete logs and generated artifacts under `~/Downloads/zero-npu-lab`.

## H3 — ZERO command model
- [ ] Audit repository for existing model/data assets and provenance.
- [ ] Define Indian-English command labels, unknown/reject class and audio feature contract.
- [ ] Select model architecture compatible with NPU1 compiler/operator support.
- [ ] Obtain/train the model and record dataset/licence provenance.
- [ ] Compile complete model and all learned post-processing to NPU artifacts.
- [ ] Validate golden vectors and final class selection on NPU.

## H4 — Rust product integration
- [ ] Audit HRX C ABI and document ownership/lifetime rules.
- [ ] Implement Rust FFI wrapper with checked handles, buffers, synchronization and cleanup.
- [ ] Implement persistent NPU worker/context and reusable buffers.
- [ ] Enforce artifact hashes, device identity, timeouts and fail-closed behavior.
- [ ] Prove no Python process is needed for each product inference.

## H5 — ZERO application
- [ ] Rust core, typed intents, IPC and skill registry.
- [ ] PipeWire audio capture, deterministic preprocessing and push-to-talk test mode.
- [ ] NPU-only wake phrase and command-classifier integration.
- [ ] Safety confirmations, Polkit boundary and postcondition checks.
- [ ] Initial Linux system/application/desktop/media/network/file/developer skills.
- [ ] Local audio confirmations with asset provenance/licence validation.

## H6 — Ready for owner NPU acceptance
- [ ] Clean reproducible build.
- [ ] Unit/integration/model golden-vector tests pass.
- [ ] No CPU/GPU inference fallback can be selected.
- [ ] One consolidated NPU test script and report.
- [ ] Owner hardware report proves model dispatch and correct outputs.
- [ ] Update status only with evidence-backed acceptance claims.
