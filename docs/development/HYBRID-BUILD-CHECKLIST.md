# Hybrid First-Build Checklist

This checklist is active on `development`. The original Rust-only checklist remains on `rust-only`.

## H0 — Architecture preservation
- [x] Create `rust-only` snapshot branch from the pre-transition `development` head.
- [x] Record ADR-0001 and update README, architecture, plan and status.
- [x] Select IREE AMD-AIE + Peano + `amdxdna` HAL as the primary Phoenix candidate; qualify HRX as secondary.
- [x] Record the `rust-only` snapshot base commit: `eae47364fcf286dd7b925bf231d34c4feead5aa9`; original README, plan and status blobs were verified unchanged on that branch.

## H1 — Toolchain preflight and pinning
- [x] Add read-only consolidated host/toolchain preflight script.\n- [x] Add explicit IREE AMD-AIE / amdxdna known-answer NPU smoke script; shell syntax passed CI.
- [ ] Owner runs preflight and uploads the report.
- [ ] Locate and validate the existing IREE AMD-AIE source/build/install tree and compile-only artifacts.
- [ ] Pin IREE AMD-AIE and all IREE submodules by immutable commit.
- [ ] Pin Peano/LLVM-AIE revision, build identity and binary hashes.
- [ ] Pin IREE runtime/HAL build and its transitive dependencies.
- [ ] Audit licences, provenance, ABI and runtime dependencies.
- [ ] Confirm exact compatibility with CachyOS kernel 6.18.66 family and firmware 1.5.2.380.
- [ ] Verify `npu1_4col` is selected and no CPU backend is enabled.

## H2 — Known-answer NPU smoke
- [ ] Compile minimal deterministic workload with the pinned IREE AMD-AIE toolchain.
- [ ] Force the `amdxdna` HAL explicitly; reject CPU backend/fallback.
- [ ] Verify runtime identifies Phoenix NPU1 and opens the expected device.
- [ ] Dispatch known inputs and compare every output element with expected values.
- [ ] Capture cold/warm latency, transfer/dispatch timing, CPU usage and RSS.
- [ ] Preserve complete logs and generated artifacts under `~/Downloads/zero-npu-lab`.

## H3 — ZERO command model
- [ ] Audit repository and local lab for existing model/data assets and provenance.
- [ ] Define Indian-English command labels, unknown/reject class and audio feature contract.
- [ ] Select model architecture compatible with NPU1 compiler/operator support.
- [ ] Obtain/train the model and record dataset/licence provenance.
- [ ] Compile complete model and all learned post-processing to NPU artifacts.
- [ ] Validate golden vectors and final class selection on NPU.

## H4 — Rust product integration
- [ ] Audit IREE C runtime API and `amdxdna` HAL loading/buffer ownership.
- [ ] Implement Rust FFI wrapper with checked handles, buffers, synchronization and cleanup.
- [ ] Implement persistent NPU worker/context and reusable buffers.
- [ ] Enforce artifact hashes, device identity, timeouts and fail-closed behavior.
- [ ] Prove no compiler/helper process is needed for each product inference.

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
