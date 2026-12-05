# Hybrid First-Build Checklist

This checklist is active on `development`. The original Rust-only checklist remains on `rust-only`.

## H0 — Architecture preservation
- [x] Create `rust-only` snapshot branch from the pre-transition `development` head.
- [x] Record ADR-0001 and update README, architecture, plan and status.
- [x] Select IREE AMD-AIE + Peano + `amdxdna` HAL as the primary Phoenix candidate; qualify HRX as secondary.
- [x] Record the `rust-only` snapshot base commit: `eae47364fcf286dd7b925bf231d34c4feead5aa9`; original README, plan and status blobs were verified unchanged on that branch.

## H1 — Toolchain preflight and pinning
- [x] Add read-only consolidated host/toolchain preflight script.
- [x] Add explicit IREE AMD-AIE / amdxdna known-answer NPU smoke script; shell syntax passed CI.
- [x] Owner ran the preflight/inventory and uploaded the report.
- [x] Locate and validate the existing IREE AMD-AIE source/build/install tree and compile-only artifacts.
- [x] Pin IREE AMD-AIE source commit `fddfec1be6ceefbdb890079d957947dfa1fe0848` and IREE submodule commit `26083307b8753a11870b8caf590afea15c9429fa`.
- [ ] Pin Peano/LLVM-AIE revision, build identity and binary hashes (prior evidence records commit `31d2aa6e9f865e4e2a567252244e033a381a1ba1` plus a local `SmallVector.h` patch; clean provenance/hash audit pending).
- [ ] Pin IREE runtime/HAL build and its transitive dependencies.
- [ ] Audit licences, provenance, ABI and runtime dependencies.
- [ ] Confirm exact compatibility with CachyOS kernel 6.18.66 family and firmware 1.5.2.380.
- [ ] Verify `npu1_4col` is selected and no CPU backend is enabled.

## H2 — Known-answer NPU smoke
- [x] Compile deterministic BF16 256×256×256 matmul with the owner's pinned IREE AMD-AIE toolchain.
- [x] Force the `amdxdna` HAL explicitly; no CPU HAL was selected.
- [x] Verify the e2e runner executed on Phoenix NPU1 (`1022:1502`, `0000:14:00.1`, `amdxdna`).
- [x] Dispatch known inputs and compare every output element with the generated reference (`--max_elements_to_check=0` means all elements at the pinned IREE revision).
- [ ] Capture cold/warm latency, transfer/dispatch timing, CPU usage and RSS.
- [x] Preserve complete owner log and generated artifacts under `~/Downloads/zero-npu-real-inference-20261204-201230`.

## H3 — ZERO command model
- [ ] Audit repository and local lab for existing model/data assets and provenance.
- [ ] Define Indian-English command labels, unknown/reject class and audio feature contract.
- [ ] Select model architecture compatible with NPU1 compiler/operator support.
- [ ] Obtain/train the model and record dataset/licence provenance.
- [ ] Compile complete model and all learned post-processing to NPU artifacts.
- [ ] Validate golden vectors and final class selection on NPU.

## H4 — Rust product integration
- [x] Audit the pinned IREE C runtime API surface and `amdxdna` device-creation parameters.
- [x] Implement the native Rust IREE C-API adapter and Phoenix inference harness; pinned-header compilation passed in the preceding CI run.
- [x] Build/link the installed shared IREE runtime after the proactor-pool additions; all required exports, Rust example compilation and `ldd` runtime resolution passed in owner report `zero-iree-rust-link-20261205-131049/rust-link.log`.
- [x] Open the actual Phoenix device through the Rust adapter and cleanly release it after the latest source changes; owner hardware report: `zero-phoenix-device-20261205-131050/device-init.log`.
- [x] Re-run host link/build preflight after the latest proactor-pool and formatting commits.
- [ ] Load a deterministic VMFB fixture, dispatch it on Phoenix and verify the returned class ID.
- [ ] Harden partial-initialization cleanup, persistent input-buffer reuse, artifact hashing and lifecycle stress tests.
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
- [x] Add one consolidated owner acceptance script and a read-only native IREE prerequisite audit.
- [ ] Owner hardware report proves model dispatch and correct outputs.
- [ ] Update status only with evidence-backed acceptance claims.
