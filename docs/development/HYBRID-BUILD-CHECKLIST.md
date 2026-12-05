# Hybrid First-Build Checklist

This checklist is active on `development`. The original Rust-only checklist remains on `rust-only`.

## H0 — Architecture preservation
- [x] Create `rust-only` snapshot branch from the pre-transition `development` head.
- [x] Record ADR-0001 and update README, architecture, plan and status.
- [x] Select IREE AMD-AIE + Peano + `amdxdna` HAL as the primary Phoenix candidate; qualify HRX as secondary.
- [x] Record the `rust-only` snapshot base commit: `eae47364fcf286dd7b925bf231d34c4feead5aa9`; original README, plan and status blobs were verified unchanged on that branch.

## Session update — 2026-12-05 (GitHub review)

- Current checked head before this note: `c0b44c86a25aee798dc5615a0969e32748f4f98f` on `development`.
- CI #1114 for `8392822a7fc2bfb8664191b7bcf4e8f997350bc9` completed successfully. CI #1120 exposed a trainer rustfmt failure; its native IREE API job later passed. CI #1125 showed the first prompt-format correction passed the main formatting gate but failed the trainer formatter at a second line; that second formatter correction is now committed in `c0b44c86`. CI #1131 is running for that commit; do not mark the head CI-verified until it completes.
- Compiler helper default geometry corrected from 1x1 to 4x4 in commit `0d868c8ee920d5f3766b87e5d9e75826fe88f419`; explicit 1..=4 overrides remain available. This is a source correction only; no generated command-model compile was run.
- Dataset/trainer source audit confirms no real command corpus is available in repository evidence. No command model is trained, compiled or accepted.
- The collector stores the displayed prompt as the transcript. This is prompted-label metadata, not independent speech transcription; a human review/quality audit of the captured utterance remains necessary before treating each label as verified.
- Trainer and runtime currently apply training-derived mean/inverse-standard-deviation normalization on CPU before NPU dispatch. This conflicts with the inference-boundary statement that normalization is NPU-resident. Resolve by moving learned normalization into the exported NPU graph (with golden parity tests) or make an explicitly justified architecture decision; do not treat the current graph as satisfying the blanket NPU-resident normalization requirement.
- Architecture governance conflict: this active hybrid checklist/PLAN/ARCHITECTURE selects IREE AMD-AIE + Peano + IREE amdxdna C-API integration, but accepted ADR-0001 currently prohibits third-party C++/Python compiler/runtime dependencies in ZERO's production chain and sets Rust direct-ioctl as the next route. This is an unresolved owner architecture decision; no production release claim can bypass it.
- The root `Cargo.lock` was not modified by this session. Its GitHub blob SHA at the checked head remained `8ddd88510ba68c79c0d487f9f80d25a36ceaf4c4`.

## Next exact actions
1. Wait for and inspect CI #1131 on `c0b44c86`; fix every failure and rerun against the resulting head.
2. Reconcile ADR-0001 with the hybrid plan before promoting IREE/Peano into the production chain.
3. Move training-derived normalization into the generated NPU graph and add compiled graph / CPU-oracle parity checks, or document the explicit architecture decision if it is truly deterministic DSP.
4. Obtain real, consented, correctly reviewed command recordings; validate corpus quality and provenance, then train. Do not fabricate data or claim a trained model.
5. Compile the actual generated MLIR with the pinned toolchain, inspect final lowered IR and generated artifact hashes; no physical NPU dispatch without the owner-side acceptance action.
6. Complete reusable runtime buffers/lifecycle cleanup, NPU golden-vector dispatch, spoken confirmations and the full microphone-to-skill loop.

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
