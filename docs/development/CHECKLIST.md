# ZERO Development Checklist

Last updated: 2026-12-01
Target branch: `development`
Status convention: unchecked until verified; never infer completion from intent or third-party claims.

## How to maintain this file

- Read this file and `PLAN.md` before every work session.
- Mark an item `[x]` only after its acceptance evidence exists.
- For each completed item, record the test/command, result, date and commit SHA in the Evidence Log.
- Use **PARTIAL**, **BLOCKED**, or **UNVERIFIED** in notes where appropriate.
- Do not mark hardware tasks complete from compilation, driver binding, device-node presence or runtime enumeration alone.
- Update this checklist whenever work is genuinely completed. Do not rewrite history to make the project look further along than it is.

## Current project status

| Area | Status | Evidence / note |
|---|---|---|
| Rust workspace foundation | PARTIAL | Workspace and `zero-npu-contract` exist; current branch/commit and full workspace test state must be rechecked |
| Host NPU identity | RECORDED, REVERIFY | Prior host diagnostics recorded XDNA1 PCI ID 1022:1502 at 0000:14:00.1, firmware 1.5.2.380, kernel 6.18.65-1-cachyos-lts and in-tree amdxdna |
| XRT userspace | NOT STARTED | No compatible XRT/XDNA userspace was installed in the recorded baseline |
| Rust XRT C API | NOT STARTED | No Rust FFI runtime proof |
| Direct Rust ioctl | NOT STARTED | Phoenix direct path remains research only |
| NPU passthrough | NOT STARTED | No hardware command proof |
| NPU neural operator | NOT STARTED | No hardware neural operator proof |
| Complete NPU classifier | NOT STARTED | No end-to-end model proof; NPU argmax/rejection unproven |
| ZERO voice pipeline | NOT STARTED | No production audio-to-intent path |
| Skills / release | NOT STARTED | No v1 release acceptance |

## Phase 0 — Governance, baseline and repository audit

- [ ] P0.1 Record current branch, HEAD SHA, working-tree state and repository remote.
- [ ] P0.2 Inspect all current CI workflows and latest runs; record actual result and run URL/SHA.
- [ ] P0.3 Run `cargo test --workspace` and record exact output.
- [ ] P0.4 Audit all tracked source files for C, C++, Python, generated bindings and shell-out build steps.
- [ ] P0.5 Audit Cargo dependencies, build scripts, native link dependencies, licences and transitive runtime requirements.
- [ ] P0.6 Separate ZERO-authored source from third-party binary/library internals in the dependency inventory.
- [ ] [x] P0.7 Align active architecture, ADR, P0 test plan, roadmap and README with the Rust-only worker and NPU-resident final classification policy.
- [ ] [x] P0.8 Record the approved investigation order: Rust FFI to XRT C API first; no automatic C++ shim; direct Rust ioctl research if the C API is insufficient.
- [ ] P0.9 Confirm scripts are read-only where documented and use user-owned paths only.

**Phase 0 gate:** policy/docs agree; branch/CI baseline is recorded; dependency and source audit is complete.

## Phase 1 — Rust-to-XRT C API feasibility (PoC-0)

- [ ] P1.1 Obtain exact XRT 2.21.75 source/tag and verify provenance.
- [ ] P1.2 Inspect pinned XRT `xrt_device.h`, `xrt_bo.h`, `xrt_xclbin.h` and `xrt_kernel.h`.
- [ ] P1.3 Enumerate exported C symbols and confirm exact signatures/types/error semantics.
- [ ] P1.4 Trace device open, xclbin load, hardware-context creation, BO allocation/map/sync, run submission, wait and completion status.
- [ ] P1.5 Determine whether the C API exposes the Phoenix/XDNA hardware-context path needed by the plugin.
- [ ] P1.6 Inspect exact AMD XDNA plugin/SHIM source at the matching version.
- [ ] P1.7 Inspect exact kernel 6.18.65 `amdxdna` UAPI and compare structures with the pinned userspace.
- [ ] P1.8 Inspect RLX shim and backend source to identify why its authors use a C++ shim and which operations run on host.
- [ ] P1.9 Audit the complete compiler/build invocation for Python runtime use and ZERO-authored non-Rust source.
- [ ] P1.10 Write `docs/research/RUST-XRT-C-API-FEASIBILITY.md` with source citations, API matrix, unresolved gaps and go/no-go.

**Phase 1 gate:** a source-backed L0 API sufficiency decision; no C++ shim added.

## Phase 2 — Safe userspace runtime compatibility

- [ ] P2.1 Re-run `bash scripts/zero-npu-diagnose.sh` and archive output.
- [ ] P2.2 Re-run `bash scripts/zero-npu-userspace-preflight.sh` and archive output.
- [ ] P2.3 Confirm exact PCI BDF, device ID, VBNV, firmware, kernel, driver, permissions and memlock.
- [ ] P2.4 Select a version-matched XRT/XDNA userspace pair from exact source evidence.
- [ ] P2.5 Inspect all build/install scripts for DKMS, module reload, firmware sync, udev and system install behavior.
- [ ] P2.6 Build in a non-root isolated directory under `~/Downloads/zero-npu-lab`.
- [ ] P2.7 Record source commits, dependency versions, hashes, licences and build logs.
- [ ] P2.8 Verify the existing kernel module and firmware are unchanged.
- [ ] P2.9 Run runtime enumeration and verify it identifies the expected NPU1 device/BDF.

**Phase 2 gate:** isolated userspace runtime enumerates the correct NPU; enumeration is not counted as inference proof.

## Phase 3 — Rust NPU transport proof (PoC-1)

- [ ] P3.1 Create a minimal Rust FFI crate for the proven XRT C API.
- [ ] P3.2 Keep all unsafe FFI in one module and expose safe Rust handles/results.
- [ ] P3.3 Add device identity validation before artifact load.
- [ ] P3.4 Load a minimal audited passthrough artifact.
- [ ] P3.5 Allocate/map/sync input and output buffers from Rust.
- [ ] P3.6 Submit command, wait with timeout and retrieve completion state.
- [ ] P3.7 Verify exact output bytes against expected values.
- [ ] P3.8 Capture dispatch/runtime logs and kernel logs.
- [ ] P3.9 Add device-unavailable, timeout and malformed-artifact tests.
- [ ] P3.10 Record the first successful Rust-to-XDNA1 execution report.

**Phase 3 gate:** a Rust program has executed a deterministic command on the user's physical XDNA1 NPU with no C++ shim or Python process.

## Phase 4 — Direct Rust ioctl research (PoC-2)

- [ ] P4.1 Read exact kernel 6.18.65 UAPI definitions and ioctl implementation.
- [ ] P4.2 Map context/BO/sync/exec ioctl structures and required sequencing.
- [ ] P4.3 Capture ioctl sequence from a known-good XRT run if available.
- [ ] P4.4 Implement a read-only Rust device-info probe.
- [ ] P4.5 Document whether Phoenix firmware/kernel permits a direct Rust command path.
- [ ] P4.6 Attempt isolated direct submission only after ABI and memory lifetime review.
- [ ] P4.7 Record a go/no-go report; keep direct backend experimental until proven.

**Phase 4 gate:** direct path has a real Phoenix result or a precise source-backed blocker. No speculative driver changes.

## Phase 5 — NPU operators and complete classifier (PoC-3/4)

- [ ] P5.1 Establish a deterministic CPU test oracle (test-only; never production inference).
- [ ] P5.2 Prove a matrix/GEMM operator on XDNA1.
- [ ] P5.3 Prove bias and activation on XDNA1.
- [ ] P5.4 Prove a multi-layer network with all intermediate learned operations on XDNA1.
- [ ] P5.5 Prove on-NPU reduction/max.
- [ ] P5.6 Prove on-NPU confidence calculation.
- [ ] P5.7 Prove on-NPU threshold comparison and reject/unknown decision.
- [ ] P5.8 Prove on-NPU argmax and final class selection.
- [ ] P5.9 Read back only the final small class/intent ID to Rust.
- [ ] P5.10 Audit and eliminate host pooling, im2col, quantization, requantization, activation, softmax, argmax and rejection.
- [ ] P5.11 Compare bf16 and INT8 only on supported, measured kernels.
- [ ] P5.12 Fuse the model to reduce dispatch/context overhead where possible.
- [ ] P5.13 Run repeated cold/warm latency measurements and stability tests.
- [ ] P5.14 Deny/remove NPU access and prove inference returns an error with no class result.
- [ ] P5.15 Publish the complete operator-placement and hardware evidence report.

**Phase 5 gate:** the full feature-to-class pipeline, including confidence, rejection and argmax, executes on NPU; CPU only reads the final class ID.

## Phase 6 — Rust model/artifact pipeline

- [ ] P6.1 Define versioned model manifest and feature configuration hash.
- [ ] P6.2 Implement Rust artifact validation and SHA-256 verification.
- [ ] P6.3 Implement Rust-authored model description/emission.
- [ ] P6.4 Verify native compiler toolchain does not require Python or ZERO-authored C/C++.
- [ ] P6.5 Pin compiler/runtime versions, hashes, licences and source provenance.
- [ ] P6.6 Add deterministic packaging and artifact compatibility tests.
- [ ] P6.7 Reject artifacts for wrong NPU generation, precision, shape or feature config.

**Phase 6 gate:** reproducible, validated artifacts with no Python production runtime dependency.

## Phase 7 — Rust Core, IPC and audio

- [ ] P7.1 Finalize workspace crate boundaries and public contracts.
- [ ] P7.2 Implement versioned bounded Unix-domain IPC.
- [ ] P7.3 Add peer-credential validation, timeouts and structured errors.
- [ ] P7.4 Implement Rust PipeWire capture and bounded ring buffers.
- [ ] P7.5 Implement deterministic VAD, framing, resampling and log-Mel features.
- [ ] P7.6 Add golden-vector tests and feature-config hashing.
- [ ] P7.7 Connect core to Rust NPU worker with no fallback path.
- [ ] P7.8 Add worker restart, crash and device-loss behavior.
- [ ] P7.9 Ensure fresh post-prompt audio for confirmations and prevent Nova self-trigger.

**Phase 7 gate:** end-to-end audio input reaches the NPU worker; failures fail closed; feature vectors are reproducible.

## Phase 8 — Skills and platform adapters

- [ ] P8.1 Add typed skill interface with parameters, preconditions and authorization class.
- [ ] P8.2 Add read-only system information skill.
- [ ] P8.3 Add XDG application-launch skill.
- [ ] P8.4 Add Spotify Web Player / Firefox and MPRIS controls.
- [ ] P8.5 Add audio controls through supported Linux interfaces.
- [ ] P8.6 Audit installed pacman/yay/paru versions and exact AUR-only flags.
- [ ] P8.7 Implement explicit package-manager selection and deduplicated update workflow.
- [ ] P8.8 Add constrained connectivity/settings skills.
- [ ] P8.9 Add safe file operations with action-bound confirmation.
- [ ] P8.10 Add restart/shutdown with fresh spoken confirmation.
- [ ] P8.11 Verify postconditions before success response.
- [ ] P8.12 Verify ZERO never captures passwords or executes model-generated shell strings.

**Phase 8 gate:** each enabled skill has typed inputs, authorization, postcondition tests and safe failure behavior.

## Phase 9 — Wake phrase, Nova and service

- [ ] P9.1 Build/validate separate NPU-only “Hey Zero” model.
- [ ] P9.2 Keep v1 language scope to Indian English.
- [ ] P9.3 Integrate prerecorded Nova responses and normalize assets.
- [ ] P9.4 Suppress listening during playback or implement verified echo handling.
- [ ] P9.5 Implement background service lifecycle and privacy controls.
- [ ] P9.6 Measure false accepts, false rejects and wake-to-response latency.
- [ ] P9.7 Run multi-speaker/noise evaluation and document dataset provenance.

**Phase 9 gate:** wake and command models both run exclusively on XDNA1 and meet measured targets.

## Phase 10 — Reliability, security and release

- [ ] P10.1 Fault-inject NPU absence, worker crash, timeout, corrupt artifact and dispatch failure.
- [ ] P10.2 Test malformed IPC, unauthorized peer and replayed/expired confirmation.
- [ ] P10.3 Run long-duration soak and repeated command cycles.
- [ ] P10.4 Audit logs, socket permissions, artifact integrity and skill authorization.
- [ ] P10.5 Measure CPU/RAM/NPU utilization, latency and power.
- [ ] P10.6 Build installer, updater, uninstaller and rollback.
- [ ] P10.7 Produce dependency and licence manifest.
- [ ] P10.8 Write reproducible build and user documentation.
- [ ] P10.9 Run final hardware acceptance suite on the target CachyOS machine.
- [ ] P10.10 Publish v1 only after all release gates pass.

**Phase 10 gate:** production release passes hardware, safety, reliability and installation acceptance.

## Evidence log

Append entries; do not replace earlier evidence.

| Date | Phase / item | Evidence (command, test, report) | Result | Commit SHA | Notes |
|---|---|---|---|---|---|
| 2026-12-01 | Planning docs | Created `PLAN.md` and initial `CHECKLIST.md` on `development` | DONE | `3131d3a`, `d433820` | Initial plan/checklist committed separately |
| 2026-12-01 | Policy alignment | Updated ADR, architecture, P0 test plan and roadmap | DONE | `1a988ef`, `8fe57a9`, `23a4c41`, `1356655` | Supersedes Python worker; requires NPU final classification |
| 2026-12-01 | Repository entry point | Updated README links and removed stale Python-worker architecture text | DONE | `307a565` | Links to the active plan/checklist |
| 2026-12-01 | Baseline review | Existing repository docs and scripts inspected on `development`; Claude Rust-only review read | PARTIAL | — | No NPU inference evidence; CI and local Cargo tests not run in this session |
| 2026-12-01 | Commit status check | Queried combined status for README documentation commit | UNVERIFIED | `307a565` | No status contexts were returned; do not call CI green |

## Blockers and decisions

| ID | Status | Blocker / decision | Next action |
|---|---|---|---|
| B-001 | OPEN | Exact XRT 2.21.75 C API sufficiency for Phoenix hardware-context execution is unverified | Complete Phase 1 source audit |
| B-002 | OPEN | Compiler invocation must be proven Python-free | Audit full compiler process/dependency chain in Phase 1 |
| B-003 | OPEN | XRT/SHIM 2.21.75 compatibility with kernel 6.18.65 and firmware 1.5.2.380 is unverified | Complete Phase 2 isolated userspace compatibility test |
| B-004 | OPEN | Full NPU-resident confidence/rejection/argmax composition is unproven | Complete Phase 5 operator proofs |
| B-005 | OPEN | Direct Rust ioctl execution on Phoenix is unproven and reported parked by one third-party project | Complete Phase 4 source/evidence investigation |

## Session handoff template

At the end of each session, append:

- **Date:**
- **Branch / HEAD:**
- **Working tree:**
- **CI status and run link:**
- **Checklist items completed:**
- **Tests actually run and results:**
- **Files changed:**
- **Commit SHA(s):**
- **Hardware evidence:**
- **Unverified claims:**
- **Blockers:**
- **Next exact action:**
