# ZERO Development Plan

Last structured review: 2026-12-04
Status: active; hardware inference is not yet proven
Target branch: `development`

## 1. Mission

Build ZERO as a local-first, cross-platform voice assistant with a shared Rust core, initially implemented only for CachyOS/Linux, whose every learned neural-network operation executes exclusively on the owner's AMD Phoenix XDNA1 NPU. Windows is an explicitly reserved future platform; its adapter is not part of current implementation.

The plan prioritizes proof over feature count. ZERO must not claim NPU support, voice-model readiness, or production readiness until the corresponding hardware acceptance gates pass on the owner's actual machine.

## 2. Non-negotiable project rules

### 2.1 Language and implementation

1. All ZERO-authored production code is Rust: core, NPU worker, runtime bindings, IPC, audio pipeline, model/artifact loader, skills, adapters, tools and tests that ship with the product.
2. No C, C++ or Python in ZERO-authored source, generated code, build scripts, model-emission pipeline or production runtime. No Python worker, inference process, model server or runtime dependency.
3. L0 (Rust FFI to XRT's C API) has been source-audited and is a no-go for the current `register_xclbin + hw_context + kernel(MLIR_AIE)` overlay flow because the inspected C API has no matching entry points. In addition, XRT's native runtime is a C++-implemented third-party dependency and is not approved for ZERO's production dependency chain under the strict language policy. Keep XRT as a source/reference comparison only; do not install or link it into ZERO without a separate explicit owner exception. See `docs/research/RUST-XRT-C-API-FEASIBILITY.md`.
5. A third-party C++ shim (L1) is not an automatic fallback. Do not add it without a separate explicit owner decision.
6. The next Rust-native execution candidate is a direct `amdxdna` ioctl backend (L2), researched against the exact running kernel UAPI. A third-party RLX direct implementation reports a Phoenix completion hang and uses a newer kernel ABI; treat that as a high-risk signal, not proof about this host. If L2 is not viable, stop and report the blocker; do not silently switch to a C++ shim.
7. The model compiler/emitter must be Rust-only. No Python IRON workflow and no C++-implemented Peano/aiecc compiler binaries are approved under the current strict policy. A Python-free invocation alone is not enough: the implementation language and full dependency chain must also satisfy the Rust-only rule. If no compliant compiler path exists, record the blocker and research a Rust-native implementation rather than silently using vendor C++.
8. Third-party compiler/runtime binaries are not automatically exempt from the language policy. Audit implementation language, transitive runtime requirements, versions, hashes, licences and provenance. A C++ or Python dependency requires a separate explicit owner exception; none is currently approved.

### 2.2 Inference placement

1. All learned neural operations run only on the AMD XDNA1 NPU.
2. This includes learned layers, activations, normalization, reductions used by the model, logits processing, confidence calculation, threshold/rejection, argmax and final class selection.
3. CPU may perform deterministic microphone capture, buffering, resampling, VAD/endpointing, FFT/log-Mel feature extraction, bounded parameter validation, routing, IPC, logging and OS actions.
4. CPU may read back the final small class/intent ID from the NPU and map that ID to a typed ZERO intent. It must not calculate the class, confidence, rejection or argmax.
5. No CPU, NVIDIA GPU, CUDA, ROCm, Vulkan, generic execution-provider or software-inference fallback.
6. If the expected NPU is absent, inaccessible, incompatible, busy beyond policy, or fails dispatch, inference returns a structured error and stops. It never returns a CPU/GPU-produced answer.
7. GT 740 is never an inference device.

### 2.3 Cross-platform scope

- Shared Rust core and platform-neutral contracts are required from the beginning.
- Implement CachyOS/Linux only in the current phase. Windows adapter implementation, packaging and Windows-specific integrations are explicitly deferred until the owner asks for them.
- Keep Linux-only APIs and assumptions inside Linux adapter crates/modules; use versioned, portable configuration, schemas and state formats.
- The future Windows port must reuse the shared core and implement the same contracts. Do not promise that the Phoenix NPU is usable on Windows until its Windows driver/runtime path is independently validated.
- AMD Phoenix XDNA1 is the only active NPU backend. Other NPU vendors/generations are future work.

### 2.4 Host and safety protection

- Target hardware: Ryzen 7 8700F, XDNA1/NPU1, PCI ID `1022:1502`, expected BDF `0000:14:00.1`, CachyOS, in-tree `amdxdna`.
- Preserve the existing kernel, `amdxdna` driver, firmware, bootloader, GRUB/initramfs, Secure Boot state, udev rules and desktop configuration.
- No driver reload/replacement, DKMS install, firmware change, module parameter, boot change, global memlock change or permission change without separate explicit approval.
- Initial bring-up is read-only or isolated user-space work under `~/Downloads/zero-npu-lab`; never build as root or install into system paths.
- Never collect spoken passwords. Use OS-managed Polkit/terminal authentication.
- Destructive operations and power actions require fresh spoken confirmation bound to the exact pending action.
- Report success only after checking the real postcondition.

## 3. Architecture target

```text
Platform audio adapter (Linux now; Windows reserved)
        |
Platform-neutral audio contract
        |
Rust ZERO Core — typed intents / skills / policy / orchestration
        |                                      |
Platform capability contracts           Versioned worker-transport contract
        |                                      |
Linux adapter (now)                    Rust NPU Worker (shared protocol)
        |                                      |
Verified Linux OS action              AMD Phoenix XDNA1 backend (only active NPU)
                                               |
                                          AMD XDNA1 NPU

Future only: Windows platform adapter implementing the same contracts.
```

### Components

- **ZERO Core (Rust):** lifecycle, typed events/intents, skill registry, authorization, confirmation state machine, capability discovery and response orchestration.
- **NPU Worker (Rust):** device identity checks, runtime initialization, artifact verification, buffer management, dispatch, timeout/error handling and inference telemetry. It exposes no fallback provider.
- **NPU contract crate (Rust):** versioned request/response types, model metadata, device identity, error taxonomy and bounded message framing. The inference return type is `ClassId`, never logits or confidence data; the CPU receives only the final NPU-selected class.
- **XDNA backend (Rust):** direct `amdxdna` ioctl implementation is the current Rust-native candidate, subject to exact ABI and hardware proof. Keep all unsafe ioctl/mmap code isolated in one Rust crate/module. XRT is reference-only and not an approved production dependency.
- **Model toolchain:** Rust-authored model description, AIE emitter, compiler and deterministic artifact manifest. No C++- or Python-implemented compiler binary is approved; if no Rust-only compiler exists, record the blocker and continue Rust-native research.
- **Audio engine (Rust):** PipeWire capture, bounded ring buffers, deterministic preprocessing, feature configuration/version hash and golden-vector tests.
- **Skills (Rust):** typed capability contracts, parameter schemas, authorization class, preconditions, execution and postcondition verification.
- **Platform contracts and adapters (Rust):** define OS-neutral contracts for audio, IPC, service lifecycle, permissions, application/media integration, filesystem/configuration and desktop capabilities. Implement Linux adapters only in the current phase (D-Bus, MPRIS, PipeWire, Polkit, systemd/logind, XDG; X11/Wayland-specific code isolated). Reserve Windows adapter modules/contracts for later; do not implement the Windows adapter until the owner explicitly requests it.
- **Portable state and data:** version configuration, skill/intent schemas, model manifests and persisted state; avoid Linux-specific paths and OS semantics in shared data contracts.
- **NPU backend boundary:** AMD Phoenix XDNA1 is the only active NPU target. Other NPU backends are future work. Windows NPU access must be separately proven against its driver/runtime when Windows implementation is approved.

### Process and trust boundaries

- Core and NPU worker remain separate processes.
- IPC uses a versioned protocol, bounded frames, explicit message types, timeouts and peer-credential validation.
- The worker accepts only signed/hashed or otherwise integrity-verified artifacts matching the expected NPU generation, tensor contract, precision, operator set and feature-config hash.
- Runtime/backend selection is a compile-time capability or explicit build configuration, never an environment-variable switch that can silently enable fallback.
- No raw audio or unrestricted transcript logging by default.

## 4. Phased execution plan

Phases are sequential at their acceptance gates. Documentation, host-independent Rust contracts and test scaffolding may progress in parallel, but product inference claims remain blocked until the hardware gates pass.

### Phase 0 — Governance, baseline and repository audit

**Goal:** make the project rules unambiguous and establish a reproducible starting point.

Work:
- Align architecture, ADR, roadmap and P0 test plan with this Rust-only/NPU-only policy.
- Audit the current workspace, scripts, dependencies, licences and CI.
- Identify existing Python/C/C++ source, generated code, build scripts and transitive runtime requirements; classify third-party dependencies separately.
- Verify branch, commit, working tree and CI before each implementation session.
- Keep a decision log for every runtime/compiler choice.

Acceptance gate:
- No contradictory Python-worker instructions remain in active architecture decisions.
- Strict source, compiler and third-party dependency language policy is explicit.
- Baseline branch/commit and CI evidence are recorded.
- No unapproved host changes.

### Phase 1 — Rust-to-XRT C API feasibility (paper/source PoC-0)

**Goal:** determine whether the XRT C API can drive ZERO's intended MLIR_AIE overlay flow without a C++ shim. The first source audit found a C-API gap for the modern `register_xclbin + hw_context + kernel` path; this phase remains open for provenance, symbol and compiler-chain closure.

Work:
- Inspect the exact XRT 2.21.75 headers and source, not only moving `master`.
- Inspect `xrt_device.h`, `xrt_bo.h`, `xrt_xclbin.h`, `xrt_kernel.h`, exported symbols and link requirements.
- Inspect the exact AMD XDNA plugin/SHIM source paired with the pinned XRT release.
- Compare the legacy C API with the exact modern overlay path (`register_xclbin`, `hw_context`, `kernel`, BOs and `run`). Do not treat the separate C AIE-graph API as proof that MLIR_AIE ELF-kernel overlays are supported.
- Inspect the exact `amdxdna` UAPI shipped with the running kernel 6.18.65.
- Inspect RLX source only as a reference; its C++ shim uses `register_xclbin + hw_context + kernel`, and its direct Phoenix ioctl path is reported parked. Do not adopt its C++ code or copy its newer kernel ABI.
- Audit the proposed compiler chain for any Python interpreter or ZERO-authored non-Rust code.
- Produce a written C-API sufficiency report with source paths, symbols, unresolved questions and a go/no-go decision.

Acceptance gate:
- A source-backed decision is recorded for the current MLIR_AIE overlay format. The current result is **L0 no-go for that executor** because the required modern context/kernel calls have no matching C API entry points in the inspected headers.
- The legacy C graph API is not substituted without its own artifact-flow proof.
- The exact XRT submodule provenance, exported-symbol check and Python-free compiler route are either verified or recorded as open blockers.
- No C++ shim is introduced and no hardware changes are made.

### Phase 2 — Safe userspace runtime compatibility (PoC-1 preparation)

**Goal:** establish the Rust-native userspace prerequisites and exact kernel ABI without touching the kernel driver or firmware. XRT/XDNA userspace is reference material only, not an approved production dependency under the current language policy.

Work:
- Re-run and archive the read-only NPU preflight.
- Verify exact kernel/source tag, PCI identity, firmware, device permissions and memlock. XRT is not an approved production runtime and is not required for this phase.
- Identify the exact CachyOS kernel source/header package matching `6.18.65-1-cachyos-lts` and compare it with upstream stable v6.18.65.
- Do not install or build XRT/XDNA userspace for production. A diagnostic XRT comparison build requires a separate explicit owner exception because XRT and its SHIM are C++-implemented.
- Audit the direct Rust syscall/FFI requirements, including libc ABI and device permissions, without changing the host.
- Record all dependency versions, source commits, hashes, licences and build logs.
- Do not raise global memlock; test current limits first and only propose per-service limits if measured necessary.

Acceptance gate:
- Userspace runtime and XDNA plugin are version-pinned and isolated.
- The existing in-tree `amdxdna` driver and firmware remain unchanged.
- Runtime enumerates the exact NPU at the expected BDF and identifies NPU1/Phoenix correctly.
- Enumeration is not reported as proof of inference.

### Phase 3 — Direct Rust ioctl feasibility (PoC-2 source gate)

**Goal:** establish a source-backed, Rust-only implementation path for the exact CachyOS XDNA1 KMQ ABI before any command submission.

Work:
- The `linux-cachyos-lts` package metadata pins source tag `CachyOS/linux@cachyos-6.18.65-1`; the relevant UAPI/driver files have matching blob SHAs with upstream stable v6.18.65. Confirm the installed package locally before hardware use.
- Use `docs/research/AMDXDNA-6.18.65-ABI-MAP.md` as the verified source map; do not copy RLX's kernel 7.0 structures blindly.
- Identify context, BO, sync and command submission structures, exact semantics and required sequencing.
- Compare the upstream ABI against AMD XDNA SHIM 2.21.75 and the RLX direct backend as source references only; do not include XRT's C++ runtime.
- Treat the reported Phoenix direct-command hang as a high-risk third-party result to explain, not as a reproduced ZERO result.
- Inspect the ERT_START_NPU packet, CU mask, PDI/insts layout and syncobj timeline completion path.
- Build/test the Rust-only `zero-npu-probe`; default mode reads PCI sysfs only, while explicit `--allow-transient-npu-resume` issues one AIE metadata GET_INFO query that may transiently resume the NPU.
- Verify the probe's compile-time UAPI size assertions and ioctl request number through `cargo test`; no command hardware access is needed for these tests.
- Do not create a heap/context or submit a command until the source gate passes and a separate hardware-test approval is given.

Acceptance gate:
- The exact CachyOS UAPI and relevant driver handlers are mapped and source-versioned.
- The metadata probe compiles and its ABI/argument tests pass.
- The command packet, BO lifetimes, context setup and syncobj completion sequence are documented.
- The remaining direct-command risks are explicitly recorded.
- No command ioctl, C++/Python dependency or host modification is introduced. Passing this phase does not claim NPU command execution.

### Phase 4 — Rust-only model and artifact compiler pipeline

**Goal:** produce reproducible XDNA1 artifacts without C++ or Python source, compiler binaries or runtime dependencies.

Work:
- Define a versioned model manifest: device generation, shapes, layout, precision, operators, thresholds, feature-config hash, compiler/runtime versions and artifact hashes.
- Keep the model manifest distinct from the workload-package manifest. The package contract is specified in `docs/specs/ARTIFACT-MANIFEST-v0.1.md`; it binds tile ELF, overlay, ctrlcode/TXN, PDI/package, runtime ABI, tensor ABI and provenance. The document is a draft contract, not an implemented parser or validated binary format.
- Implement Rust-side artifact validation and deterministic packaging.
- Define the exact Rust-owned representation for AIE partition/PDI data, instruction streams, BO layouts and ERT command packets.
- Treat the compiled workload as separate products: Phoenix XDNA array overlay (stream-switch configuration plus compute-tile ELF) and ERT `ctrlcode` (a sequence of `XAie_TxnOpcode` operations); include a versioned runtime manifest and package contract.
- Use `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md` as the pinned source map: LLVM-AIE confirms ELF32/AIE2 identifiers; MLIR-AIE/aie-codegen provides a pinned Phoenix TXN v0.1 reference; CDO/PDI packaging and target-firmware acceptance remain unresolved.
- Start the offline, dependency-free `zero-aie-elf` Rust reader. Its initial scope is bounded ELF32 little-endian structural parsing and AIE2 identity rejection; it is not a writer, linker, loader or hardware-acceptance test.
- Reconcile Phoenix geometry as 5 columns × 4 compute rows + 1 memory row + 1 shim row (metadata reports 5×6 total rows); do not call it a 5×6 compute array.
- Implement AIE representation emission and the required compiler/assembler path in Rust.
- **2026-12-04 owner-side ELF32 validation:** the bounded Rust ELF32/AIE2 ET_EXEC writer was built and inspected with the existing Peano LLVM-AIE objdump. The 248-byte artifact was independently hash-checked; six typed instruction forms disassembled and all six golden-byte checks passed; focused ELF/encoder tests passed 18/18 and 14/14, and Clippy passed. This closes the owner-side serialization/disassembly check only. Phoenix loader acceptance, entry semantics, overlay/package generation, ctrlcode execution and inference remain open.
- Do not invoke C++-implemented Peano/aiecc, Python IRON, Python wrappers or vendor C++ binaries.
- Record source provenance, toolchain hashes and licences for all Rust dependencies.
- **2026-12-04 real-artifact progress (host-only):** the owner recovered and inspected the original compiler-produced Phoenix PDIR (45,112 bytes; embedded PDI 43,216 bytes; 39 TXN operations; 12 host-patch triples validated). The ranged TCT analyzer correlated 12/12 per-tile queue-push candidates. A follow-up statically associates each candidate with the latest earlier BLOCKWRITE at its exact tile/BD register address and checks the source-pinned descriptor payload size (shim/memtile 8 words; core 6 words). CI #469 passed 134 workspace tests plus formatting, Rust-only policy, Clippy and shell syntax. The owner reran the inspector at `14c66f0`; 12/12 real descriptor associations passed with unchanged PDIR SHA-256. The owner has rerun the updated inspector against that same PDIR: all 12 queue pushes matched their exact preceding BLOCKWRITE records, with 32-byte/8-word descriptors and no missing/invalid matches. AIE2 channel/BD-pool validation is implemented and CI #478 passed 137 workspace tests plus formatting, Rust-only policy, Clippy and shell syntax. The owner-side real-PDIR rerun for the new `BD_POOL` and `BD_WORDS` output passed: all 12 candidates have valid shim pools and eight raw words; all 3 TCT ranges remain clean. The inspector now retains and prints each matched descriptor's little-endian words; CI #486 passed 137 workspace tests plus formatting, Rust-only policy, Clippy and shell syntax. Semantic field decoding, firmware acceptance, command submission and inference remain unproven.
- Keep training/data preparation offline and outside the production runtime; no C++ or Python tool/runtime is permitted in the ZERO pipeline.

Acceptance gate:
- The v0.1 workload-package manifest contract is versioned and reviewed; parser/schema validation and all binary format encoders remain separate incomplete tasks.
- A clean build can reproduce or verify a minimal NPU artifact and its manifest.
- The validated artifact set includes tile ELF, overlay/configuration, ctrlcode/TXN and the runtime manifest/package contract; ELF alone is insufficient.
- The complete compiler/emitter path is Rust-only and introduces no C++/Python dependency.
- Artifact hashes, NPU generation, precision, shapes and feature configuration are verified.
- The ELF reader rejects malformed/out-of-bounds structures, non-ELF32/non-little-endian inputs, wrong machine IDs and non-AIE2 architecture flags; structural parsing is not described as firmware-loader acceptance.
- If a Rust-only compiler path is not yet achievable, the phase remains BLOCKED; do not use a C++/Python compiler as a shortcut.

### Phase 5 — Rust NPU transport proof (PoC-1 hardware)

**Goal:** execute one minimal deterministic command on the actual NPU from a Rust program, using the source-verified direct `amdxdna` ioctl path and a Phase-4 Rust-generated artifact.

Preconditions:
- Phase 3 source/ABI gate passes.
- Phase 4 produces a valid minimal Rust-generated artifact.
- The owner explicitly approves the hardware command test. Metadata queries alone do not authorize context creation or command submission.

**Earlier hardware sub-gate (Phase 5A) — OWNER HARDWARE PASS 2026-12-04:** a narrowly scoped PDI context smoke used the preserved compile-only PDI as a lab-only fixture, without treating it as a production artifact. Owner report `zero-pdi-hardware-20261204-162836.log` confirms exact fixture SHA, 7/7 crate tests, formatting, Clippy, build and dry-run; hardware returned AIE 1.1 / 16 core tiles, created one context, configured one CU/PDI and tore the context down (`PDI_CONTEXT_CONFIGURED_AND_DESTROYED`). This proves PDI context/CU configuration acceptance on this host only. It does not submit a command, execute an instruction, prove DMA/inference, or waive the Phase-4 Rust-only artifact gate. The temporary 64 MiB memlock limit applied only to this process. See `docs/research/PHOENIX-NPU1-PDI-CONTEXT-SMOKE.md`.

Work:
- Implement the smallest Rust-only direct `amdxdna` ioctl transport layer.
- Keep raw FFI and unsafe code isolated; expose safe Rust `Result`-based APIs.
- Create/map the device heap, create the hardware context, configure the PDI/CU, allocate/map/sync BOs, build the ERT command packet, submit, wait on the syncobj timeline and validate completion.
- Open only the expected NPU1 device; reject wrong PCI identity or kernel ABI.
- Add timeout, cancellation, device-loss, cleanup and structured error handling.
- Capture kernel logs and command-dispatch evidence.

Acceptance gate:
- A Rust executable submits work through direct `amdxdna` ioctls and obtains the correct deterministic output from the user's physical XDNA1 NPU.
- No XRT runtime, C++ shim, C++ compiler or Python process/dependency is involved.
- No unexplained driver errors, device hangs or host modifications.
- If direct Rust ioctl or the Rust-only compiler path is blocked, document the exact gap and continue Rust-native research; do not add a C++ bridge or vendor C++ compiler.

### Phase 6 — NPU operator proof and complete classifier (PoC-3/4)

**Goal:** prove a complete classifier with final classification wholly on the NPU.

Operator progression:
1. Deterministic GEMM/matmul.
2. Bias and activation.
3. Multi-layer network.
4. On-NPU reduction/max.
5. On-NPU confidence calculation and threshold comparison.
6. On-NPU rejection/unknown decision.
7. On-NPU argmax and final class selection.
8. One small class/intent ID read back by Rust.

Model direction:
- Start with a tiny operator-first classifier: log-Mel feature tensor → GEMM/conv-equivalent layers → bias/activation → logits → max/confidence/reject/argmax → class ID.
- Avoid host pooling, host im2col, host quantization/requantization, host activation, host softmax, host argmax or host rejection.
- Any required tensor re-layout after the input feature boundary must be performed on NPU or eliminated by model layout/design.
- Test bf16 and INT8 as measured alternatives; do not assume either is supported or faster until validated.
- Fuse operations where possible to reduce dispatch/context overhead.
- CPU reference implementation is permitted only as a test oracle and must not be linked into production inference.

Acceptance gate:
- Every learned operation and all final classification operations execute on the NPU.
- Dispatch evidence and a code/operator audit support the claim.
- CPU reference outputs match within a documented tolerance.
- A negative test with NPU unavailable or inaccessible returns an error and no class result.
- No host arithmetic is used to compute confidence, reject, argmax or class selection.
- Latency is reported as cold/warm distributions over repeated runs, not a single sample.

### Phase 6 — Rust model/artifact pipeline

**Goal:** make model builds reproducible with a fully Rust-only compiler/emitter pipeline and no C++/Python dependency.

Work:
- Define versioned model manifest: device generation, shapes, layout, precision, operators, thresholds, feature config hash, compiler/runtime versions and artifact hashes.
- Implement Rust-side artifact validation and deterministic packaging.
- Emit the selected AIE representation from Rust.
- Implement/maintain the compiler and AIE emitter in Rust; do not invoke C++-implemented Peano/aiecc or Python IRON.
- Record source provenance, toolchain hashes and licences for all Rust dependencies.
- Keep training/data preparation offline and outside the production runtime; no C++ or Python tool/runtime is permitted in the ZERO pipeline.

Acceptance gate:
- A clean build can reproduce or verify the model artifact and manifest.
- Production runtime and build pipeline have no C++ or Python interpreter/compiler/runtime dependency.
- Artifacts for a different NPU generation or feature configuration are rejected.

### Phase 7 — Rust Core, IPC and audio engine

**Goal:** connect reliable audio input to a fail-closed NPU worker.

Work:
- Complete Rust workspace and crate boundaries.
- Versioned Unix-domain socket protocol with bounded framing, peer credentials, timeouts and error taxonomy.
- PipeWire capture and deterministic DSP in Rust.
- Golden-vector tests for resampling, framing, VAD and log-Mel features.
- Model input contract and feature-config hash.
- Typed intent IDs and deterministic allowlisted parameter handling.
- Fresh audio after confirmation prompts; suppress listening during Nova playback or implement measured echo handling.

Acceptance gate:
- Core and worker can start, stop, restart and recover without protocol corruption.
- NPU failure produces a visible unavailable/error state; no fallback.
- Feature vectors match the documented reference.
- No raw audio or secret data is logged by default.

### Phase 8 — Skills and Linux platform adapters

**Goal:** implement useful commands without allowing speech to become shell execution.

Initial skill order:
1. Read-only system information and status.
2. Application launch through XDG desktop entries.
3. Media through Spotify Web Player in Firefox and MPRIS.
4. Audio controls through supported Linux interfaces.
5. Package management: pacman, yay and paru with explicit spoken selection and deduplicated combined update semantics.
6. Connectivity and selected system settings.
7. File operations with constrained paths and confirmation.
8. Restart/shutdown with fresh spoken confirmation.

Acceptance gate:
- Every skill declares typed parameters, preconditions, authorization class and postcondition.
- No arbitrary shell command is generated from model output.
- Destructive operations require fresh action-bound confirmation.
- Admin credentials are never captured by ZERO.
- Success responses follow verified postconditions.

### Phase 9 — Wake phrase, Nova and background service

**Goal:** complete the always-available voice experience.

Work:
- NPU-only “Hey Zero” wake model, separate from command classifier.
- Indian English v1; Tamil remains deferred.
- Nova prerecorded response assets, normalized and pre-decoded where appropriate.
- Prevent self-trigger during playback; confirmation always uses fresh post-prompt audio.
- Background service lifecycle, privacy controls, resource monitoring and bounded buffering.
- Measure false accepts, false rejects and latency across speakers/noise conditions.

Acceptance gate:
- Wake model and command model both run exclusively on XDNA1.
- NPU outage disables neural voice interaction safely.
- Measured wake/command quality meets targets set from collected test data.
- No unsupported accuracy or latency claims.

### Phase 10 — Security, reliability and v1 release

**Goal:** demonstrate production behavior on the actual target machine.

Work:
- Fault injection: NPU absent, worker crash, timeout, malformed IPC, corrupt artifact, incompatible manifest, dispatch failure and device reset.
- Long-running soak tests and repeated wake/command cycles.
- Security review of socket permissions, peer credentials, artifact integrity, logs and skill authorization.
- CPU/RAM/NPU utilization and power measurements.
- Installer, updater, uninstall and rollback.
- User documentation, dependency manifest, licence notices and reproducible build instructions.

Acceptance gate:
- All critical tests pass on the target CachyOS system.
- No fallback inference path exists in the release build.
- All neural operations including final classification are NPU-only.
- Installer/uninstaller and rollback are tested.
- Release notes distinguish measured facts from estimates and unverified claims.

## 5. Required test strategy

- CI runs `cargo fmt --all -- --check`, `cargo test --workspace`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, shell syntax checks, and `scripts/check-rust-only-policy.sh`.
- The policy script rejects non-Rust native/Python source/build files and a denylist of common C/C++/Python Cargo dependencies. It is a guardrail, not a substitute for auditing system-linked libraries and prebuilt binaries.

- Unit tests for Rust contracts, state machines, manifests, parsers and skill authorization.
- Integration tests with a fake NPU transport for host-independent behavior.
- Hardware-in-loop tests for every NPU execution gate.
- Negative tests proving there is no CPU/GPU fallback.
- Golden-vector tests for deterministic audio preprocessing.
- Repeated-run latency histograms and stability/soak tests.
- CI runs `cargo fmt --all -- --check`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, shell syntax checks and `scripts/check-rust-only-policy.sh`; CI success does not substitute for physical NPU evidence.

## 6. Evidence and status rules

A task may be marked complete only when:
- The implementation exists on the intended branch.
- Relevant tests actually ran and their result is recorded.
- Hardware claims include actual device/dispatch evidence from the target host.
- Any commit SHA and CI run/status are recorded.
- No acceptance criterion remains silently untested.

Use these labels in notes:
- **DONE:** implemented and verified against its stated acceptance criteria.
- **PARTIAL:** some work exists, but acceptance criteria are incomplete.
- **BLOCKED:** cannot proceed; record the exact blocker and evidence.
- **NOT STARTED:** no implementation/evidence yet.
- **UNVERIFIED:** claim or external report not reproduced on the target host.

Never mark “NPU inference works” based only on driver binding, device-node presence, XRT enumeration, successful compilation, or a third-party report.

## 7. Session continuation protocol

At the beginning of every ZERO work session:

1. Read `docs/development/PLAN.md` and `docs/development/CHECKLIST.md`.
2. Inspect `git status`, current branch and latest commit.
3. Confirm the active branch is `development`; do not rewrite or force-push protected history.
4. Inspect recent CI/workflow results; do not assume they passed.
5. Select the first unblocked incomplete checklist item.
6. Read the relevant source/docs and verify current assumptions before changing code.
7. Implement the smallest testable unit.
8. Run the relevant tests and record exact commands/results.
9. Update the checklist with evidence, blockers, changed files and commit SHA.
10. Commit coherent work. Update the plan only when scope or architecture changes.
11. End the session with the next exact action and explicit unverified items.

## 8. Current known baseline (updated 2026-12-02)

- Repository: `manivelx/zero`; target branch: `development`.
- Rust workspace includes `zero-npu-contract`, diagnostic-only `zero-npu-probe`, research-only `zero-aie-elf`, and research-only `zero-aie-txn`; both binary readers are dependency-free and read-only. The TXN reader currently covers only five source-backed Phoenix TXN v0.1 record encodings and awaits CI plus owner fixture validation.
- Existing read-only scripts: `scripts/zero-npu-diagnose.sh` and `scripts/zero-npu-userspace-preflight.sh`.
- Existing research and test docs record the Ryzen 7 8700F XDNA1 target and userspace-only investigation path.
- Host evidence previously recorded: PCI ID `1022:1502`, BDF `0000:14:00.1`, `RyzenAI-npu1`, firmware `1.5.2.380`, kernel `6.18.66-1-cachyos-lts`, in-tree `amdxdna`, `/dev/accel/accel0`.
- `zero-npu-probe` defaults to sysfs-only; on 2026-12-01 the user ran its opt-in mode after approval and one AIE metadata GET_INFO succeeded (5×6 array, AIE 1.1). No BO/HWCTX/EXEC_CMD or inference has been performed.
- `zero-npu-contract` exposes only a typed `ClassId` from inference; tests have not been run.
- GitHub Actions run #137 on commit `b8588073eb147c118d1a9f49b242429232968203` passed configured formatting, workspace tests, Clippy, shell syntax and Rust-only policy checks; local execution against the real Phoenix ELF remains pending.
- One real metadata-only GET_INFO ioctl succeeded on the target NPU; no actual NPU command execution or inference has been demonstrated.
- XRT C API source audit: no-go for the current MLIR_AIE overlay executor; see `docs/research/RUST-XRT-C-API-FEASIBILITY.md`.
- Direct ioctl Phoenix support remains unproven; RLX reports a command-completion hang using a kernel 7.0 ABI, while ZERO's recorded host baseline is kernel 6.18.66.
- No C++ or Python source/runtime/compiler dependency is approved in ZERO's production chain.
- Current CI state and latest branch head must be checked at the start of the next implementation session.

## 9. Explicit non-goals / prohibited shortcuts

- No Python NPU worker or Python runtime in production.
- No ZERO-authored C/C++ adapter or shim.
- No automatic adoption of a third-party C++ shim.
- No host-side argmax, confidence, rejection or final class selection.
- No CPU/GPU inference fallback, including “temporary” fallback in a release path.
- No use of GT 740 for inference.
- No unreviewed AGPL code copied into ZERO.
- No speculative kernel, firmware, boot, driver, udev or desktop modifications.
- No “complete” or “production-ready” claims without the relevant evidence gate.


## 2026-12-01 Phase 3 source-handler review addendum

The exact upstream stable v6.18.65 handler paths have now been inspected in addition to the UAPI map. See `docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md` for the full sequence and pinned source links.

Current engineering decision:
- Direct Rust ioctl transport is **structurally plausible** for continued host-independent research.
- Heap creation and HMM/SVA mmap must precede DEV-BO allocation and HWCTX creation; the heap mapping must remain valid.
- NPU1 is KMQ, DEV-BO alignment is 32 KiB, CU configuration requires a DEV-BO PDI, and ERT_START_NPU is translated to the firmware DPU request.
- v6.18.65 completion uses the context syncobj timeline; the XDNA-specific WAIT_CMD ioctl from newer SHIM/UAPI is absent.
- The AMD XDNA SHIM 2.21.75 is reference-only and not a binary-compatible template for the host kernel UAPI.
- The Rust-only AIE artifact/compiler path remains blocked, and the exact installed local kernel package still needs confirmation.

This is not authorization for a hardware command. No BO, HWCTX, CU config or EXEC_CMD has been issued. Hardware submission remains blocked until the Rust-only artifact gate passes and the owner separately approves the specific experiment.


## 2026-12-01 installed kernel revalidation: CachyOS 6.18.66-1

The user's read-only host output confirms running kernel/package 6.18.66-1-cachyos-lts, matching module vermagic, and the amdxdna driver bound to 0000:14:00.1.

Eight relevant XDNA UAPI/driver files from CachyOS cachyos-6.18.66-1 have exact blob SHA matches with upstream gregkh/linux v6.18.66. The UAPI, context ioctl/submit, AIE2 firmware message/CU/PDI, ERT definitions, NPU1 descriptor and PCI registration files are unchanged from v6.18.65. Two driver implementation files changed:
- amdxdna_gem.c: BO-owned HMM unregistration, non-zero mmap-offset rejection, vm_insert_pages(), VM_MIXEDMAP and custom VMA fault/open/close behavior.
- aie2_ctx.c: device-managed scheduler pool and per-context scheduler slot allocation/free.

The Rust backend's mmap and VMA lifetime model must now target 6.18.66. The exact report is docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md. This revalidation does not establish successful NPU command execution. No BO/HWCTX/CU/EXEC_CMD or inference was attempted. Continue Rust-only artifact/emitter research; hardware submission remains blocked pending that gate and separate owner approval.


## 2026-12-01 strict Rust-only Phoenix AIE2 compiler research

Research report: docs/research/RUST-ONLY-AIE-ARTIFACT-RESEARCH.md.

No complete strict-Rust Phoenix AIE2 artifact compiler has been identified:
- MIT-RLX emits AIE MLIR in Rust, but compiles it with native C++ aiecc and Peano; its direct Phoenix path is parked due to command completion failure on its kernel 7.0 baseline.
- FIM43-Redeye/xdna-emu is an AIE2 emulator/parser/architecture reference, not a complete compiler; its workspace build also includes a C++ decoder FFI.
- warpfront/hipfire has a Rust raw-ISA emitter, but the inspected kernel targets AIE2P/Strix Halo, not Phoenix AIE2.
- Xilinx mlir-aie/llvm-aie are mature references but prohibited as ZERO build/compiler dependencies under the strict language policy.

Phase 4.4 now records the precise blocker; no candidate is accepted. Recommended next work is a ZERO-owned offline Rust pipeline, starting with ELF32 and CDO/TXN/PDI format research, then a minimal Phoenix AIE2 instruction-encoding slice with independently validated golden fixtures. Do not begin hardware execution or weaken the Rust-only policy.


## 2026-12-02 PDI producer research handoff

The Phoenix TXN v0.1 reader is closed at the owner verification gate. The next overlay/PDI research pass has traced the pinned IREE NPU1 producer: four ordered CDO inputs (ELF transfer, init, switches, enable) are wrapped by a Versal `type=cdo` BIF and Bootgen into `design.pdi`, then packaged with AIE partition/kernel/memory metadata into XCLBIN. The direct kernel CU-config path passes the device BO address to firmware and leaves PDI bytes opaque in host kernel code.

The outer Bootgen Versal header definitions are available, but no actual Phoenix/NPU1 PDI byte fixture was found in the checked public repositories. A public PDI fixture in `joshmorgan1000/xdna-npu` is explicitly NPU2/Strix and is excluded from Phoenix validation. A separate Rust PDI implementation in `warpfront/hipfire` is AIE2P/XDNA2 and is not reused. Hash/size-only Phoenix PDI claims are not fixtures.

**Current blocker / next owner gate:** obtain one actual Phoenix/NPU1 raw PDI, or an XCLBIN plus the matching AIE partition metadata from a known NPU1 build. Record immutable producer revision, BIF, CDO inputs or build provenance, PDI size and SHA-256. Then implement a bounded read-only Rust parser for the source-confirmed Bootgen subset and validate it against those bytes. No C/C++/Python toolchain dependency, hardware BO/context/CU configuration, firmware load, command submission or inference is authorized by this research step.


## 2026-12-02 Phoenix/NPU1 cross-compilation research

Research report: `docs/research/PHOENIX-NPU1-CROSS-COMPILATION.md`.

Current upstream MLIR-AIE IRON documentation explicitly supports selecting NPU1/AIE2 as a cross-compilation target without requiring that target to be physically attached. The pinned IREE AMD-AIE producer maps `npu1` to `target_aie_ml` (AIE architecture 20), then packages ordered CDO inputs through Versal Bootgen into PDI and XCLBIN. This makes a compile-only fixture-generation route plausible on the owner's non-NPU desktop.

The exact historical pinned build dependency matrix has not yet been closed. The 2024 IREE AMD-AIE guide references Vitis 2023.2, Python dependency synchronization, CMake/Clang, MLIR-AIE and LLVM-AIE/Peano; it is not accepted as a reproducible recipe for the pinned IREE producer until all submodule/tool versions are verified.

**Policy:** any such toolchain is isolated research-only and is not a ZERO production dependency. The strict Rust-only compiler rule remains unchanged. No physical NPU, XRT runtime, signing, firmware installation, BO/HWCTX/CU configuration, command submission or inference is required or authorized for compile-only research.

**Next gate:** resolve the exact pinned dependency matrix and statically audit the compile path for device access before asking the owner to run a compile-only experiment. Generated PDI/XCLBIN bytes, BIF, ordered CDO inputs, partition metadata and complete provenance must be retained outside the repository and hashed before they can serve as parser fixtures.


### Cross-compilation source refinement

Pinned `XCLBinGen.cpp` inspection confirms a Peano compilation branch and a separate Chess/Vitis branch. The pinned source can therefore avoid Vitis/Chess when configured for Peano; the old Vitis 2023.2 guide is not a universal requirement. The same source shows that the AMDXDNA HAL path outputs raw PDI, while the XRT HAL path adds partition/kernel/memory metadata and invokes `iree-aie-xclbinutil` to create XCLBIN. The build still uses C++ compiler code and C/C++ Bootgen/AIE runtime components, so it remains research-only.

The pinned `.gitmodules` inventory is now recorded (XRT, mlir-air, aie-rt, Bootgen, OpenSSL helper, IREE), but the exact gitlink commit IDs and complete tool-version matrix remain open. See section 8 of the cross-compilation report. Do not request an owner build until this dependency and no-device-access audit is complete.


### 2026-12-02: pinned Phoenix compile toolchain audit

The cross-compilation report now records all six top-level IREE AMD-AIE submodule gitlinks, the pinned IREE LLVM/flatcc gitlinks, the Linux CPU-builder CI dependency set, CMake 3.28.1, Python 3.11, and Peano `19.0.0.2025052701+31d2aa6e`. The pinned CI clearly separates CPU compilation/software CTest from dedicated Phoenix/Strix hardware jobs; its software CTest excludes `/cts/` and `requires-npu` tests.

Important correction: Peano is the default main-core compiler, but Chess is the default microkernel compiler. The pinned revision embeds NPU1 microkernel source under `npu1/chess`, while the Peano microkernel sources listed are NPU4. However, the default enabled microkernel set is `none`, so a first no-uKernel NPU1 compile may avoid Vitis/Chess. The experiment will explicitly disable Chess and microkernels and fail closed if the design unexpectedly requires a missing NPU1 Peano microkernel.

Candidate first output route: IREE AMD-AIE backend + explicit `npu1_4col` + Peano + `amdxdna` HAL, then stop after compiler artifact generation and read-only hashing. Do not run the runtime/test runner. The exact PDI dump path must be discovered from compiler logs, not guessed.

Research report: `docs/research/PHOENIX-NPU1-CROSS-COMPILATION.md`, sections 10–15. Remaining owner gate: run a disposable isolated CPU compiler build and first no-uKernel NPU1 compile, then provide the resulting logs and artifact hashes for review. No firmware, ioctl, BO/HWCTX/CU configuration, command submission, inference, or ZERO production dependency is involved.


### Owner-side compile test prepared

Added `scripts/research/phoenix-npu1-compile-only.sh`, a guarded compiler-only harness. It verifies the pinned IREE AMD-AIE and relevant submodule SHAs, checks the pinned Peano version and binaries, generates a fixed BF16 matmul input, compiles explicitly for `npu1_4col` with AMDXDNA HAL and microkernels/Chess disabled, then hashes the generated files. It never invokes a runtime or device command. Local `bash -n` passed for the harness; the compiler itself has not been built or run.

Added `docs/research/PHOENIX-NPU1-OWNER-TEST.md` with the pinned source checkout, Linux build prerequisites, isolated build steps, compile-only invocation and evidence required. The wheel's SHA-256 and exact host compiler package versions remain to be recorded during acquisition; the upstream workflow does not pin all apt package revisions. Owner-side build and compile is now the next required test gate.


## 2026-12-03 Phoenix CDO merge and Bootgen provenance handoff

Research reports:
- [Phoenix CDO/PDI/Bootgen investigation](../research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md)
- [Phoenix/NPU1 cross-compilation research](../research/PHOENIX-NPU1-CROSS-COMPILATION.md)

**Status: CDO FIXTURE REPLAY BYTE-EXACT PASS; BOOTGEN FINAL-LINK PROVENANCE PARTIAL; NPU EXECUTION NOT PROVEN.**

- The four ordered CDO inputs contain 11,488 payload words across 1,212 commands; the extracted merged CDO contains 10,715 payload words across 1,247 commands.
- The 773-word reduction is reconciled at aggregate count level: 540 `WRITE64` → 32-bit writes (−540 words), 300 `MASK_WRITE64` → 32-bit masked writes (−300 words), and 35 additional NOP commands (+67 words). Net −773, residual 0.
- The output uses opcode `0x103` for the 32-bit plain write and `0x102` for the 32-bit masked write. The uploaded inventory script's `NAMES` table is stale and must be corrected before reuse.
- Pinned Bootgen `92e09bf37ea17d7b1f0e102a2548f27fb768651c` was inspected locally: `ParseCdos()` at line 2176 calls `cdoseq_to_binary()` at 2268 and `cdocmd_post_process_cdo()` at 2279. The post-process pass enables `auto_align=1`. This withdraws the earlier incorrect statement that the ordinary path had no proven post-process call.
- The +67 NOP words are now fully accounted for in the preserved fixture: 35 generated NOP records and exact positions reproduced by the bounded Rust replay; semantic comparison and byte-exact replay passed in owner report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`.
- The standalone Bootgen binary hash is recorded separately from the IREE compiler executable. Build-tree and installed `libIREECompiler.so` hashes/Build IDs match; local Bootgen symbols and Ninja target/dependency metadata confirm embedded Bootgen provenance. Archive/object hashes are now recorded; the exact final-link response-file chain remains open.
- Current dirty Bootgen submodule HEAD is the pinned commit, but the working tree contains four modified tracked files and four zero-byte `.lock` files. Tracked diff SHA-256: `95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`. The current diff's semantic status is pending review; do not infer it from an earlier, different diff snapshot.
- All CDO/PDI/Bootgen/IREE/Peano work remains isolated research tooling. ZERO production remains Rust-only and NPU-only. No firmware load, device command submission, NPU inference or hardware acceptance is claimed.

**Next work, in order:**
1. Inspect the enhanced final-link response-file report and determine the exact Bootgen archive/object link path.
2. Continue investigating the four zero-byte lock-file origins without modifying them.
3. Continue source-grounded Rust-only Phoenix AIE2 emitter/compiler research; the fixture-specific CDO replay and NOP attribution gate is closed.
4. Only after the host-only evidence is closed, decide the next Rust-only research slice. Do not start hardware execution without a separate explicit approval.


## 2026-12-03 — Phoenix NPU1 IREE command contract

The pinned IREE AMD-AIE producer/runtime source identifies the default npu1_4col dispatch as ERT_START_CU with XAie transaction ctrlcode, selector 3, a DEV-BO address and word count, then I/O binding addresses. The optional ERT_START_NPU command-chain path is documented for NPU4/AIE2P Strix only. ZERO now has a host-only parser for the IREE NPU1 packet contract; CI #327 passed 70 workspace tests and all configured checks. This does not authorize or prove hardware execution. See docs/research/IREE-PHOENIX-NPU1-COMMAND-ABI.md.


## 2026-12-03 continuation evidence update

The current remote `development` head reviewed for this session is `cdc0df8a2181a758d79a010d7ea89f4849e66f76`. Its latest push workflow run is CI #329 (`47135574263`), completed successfully with its configured Rust policy job passing. The latest XAie source-pin commit records IREE parent `fddfec1be6ceefbdb890079d957947dfa1fe0848` and the `Xilinx/aie-rt` submodule gitlink `a6196ebd905ceaf92cabc2e594017fa11b9e4323`.

The next evidence gate is owner-local, read-only inspection of (1) the updated IREE/Bootgen provenance collector output, including archive/object hashes and compact linker inputs, and (2) the actual compile-only Phoenix `npu1_4col` VMFB transaction runlist plus local IREE/aie-rt submodule revision and dirty state. Source pins and synthetic parser tests are insufficient to establish the local compiled artifact's provenance or complete transaction operation set.

Until those inputs are reviewed, keep the bounded Rust TXN reader fail-closed for unsupported opcodes and opaque payloads; do not start an emitter based on inferred records. The fixture-specific Bootgen replay, per-NOP alignment attribution and CDO semantic equivalence are now closed by the 2026-12-04 owner report. The final-link provenance and Rust-only complete AIE2 emitter/compiler remain open. Hardware submission and inference remain blocked; no host/system changes are authorized by this documentation update.

 
## 2026-12-03 — XAie transaction parser field-width correction

A source audit of the pinned aie-rt revision identified a parser mismatch: WRITE32 and MASKWRITE32 store `RegOff` as a 64-bit field, not a 32-bit address followed by a reserved word. The Rust reader has been corrected to preserve all 64 bits and its synthetic fixtures now exercise non-zero high words. BLOCKWRITE32 retains its separate 32-bit offset layout.

The correction is committed as `0037cdb287d27c3519888cd13af3bbdcde3c9cb5`; CI #332 / run `47148157591` passed the complete configured host-only suite. Actual VMFB runlist validation and local aie-rt checkout verification remain pending. No hardware operation is part of this step.

## 2026-12-03 — current continuation checkpoint after TXN serializer audit

- Current implementation commit before this documentation update: `09d1ad43408fe96035ab0b111da5e1f2274847d6`; CI #340 / run `47150509832` passed the complete configured workflow.
- The bounded `zero-aie-txn` reader now has 11 synthetic tests. It preserves 64-bit WRITE32/MASKWRITE32 register offsets, validates zero-filled padding for the supported compiler-emitted layouts, and rejects non-zero upper 16 bits in the BLOCKWRITE coordinate word.
- Source reconciliation is recorded in `docs/research/PHOENIX-TXN-SERIALIZER-RECONCILIATION.md`. The MLIR-AIE compiler encoder and its pinned aie-codegen serializer are the producer references for this artifact path; the separately pinned aie-rt serializer can populate coordinate bytes differently. Do not describe the current bounded parser as a generic decoder for all XAie producers.
- The pinned IREE `pdi_executable_def.fbs` schema uses file identifier `PDIR`; `asm_instr_runlists` is a nested array of u32 instruction runs, while PDI payloads are stored separately. This gives the next host-only artifact extraction target.
- The existing owner evidence documents a compile-only NPU1 PDI and VMFB, but the actual files and current full provenance output are not present in this conversation. Do not treat stored hashes or the previous 112-record parser walk as validation of the latest parser against the exact current artifact.

**Next exact action:** collect the owner's current `output-compile` artifact directory, including any dumped `PDIR` executable, the VMFB, PDI/CDO/ELF outputs, updated IREE/Bootgen provenance report, and local submodule HEAD/dirty-state evidence in one read-only archive. Inspect the PDIR FlatBuffer and extract the exact `asm_instr_runlists`; then rerun the Rust parser against that real runlist and reconcile every record with the pinned producer.

**Further work after the artifact gate:** resolve the final-link response-file chain; investigate lock-file origin without modifying the files; then continue source-grounded Rust-only Phoenix AIE2 emitter research. The preserved CDO fixture's byte-exact replay and semantic-equivalence gate is closed. Hardware command submission and inference remain blocked and require separate explicit owner approval.

## 2026-12-03 — current owner-artifact validation route

The pinned compiler source audit now resolves the first owner-side extraction step. In `AIETarget.cpp`, the compiler writes an entry-point `.npu_inst.txt` file, reads one hexadecimal u32 per line into a `std::vector<uint32_t>`, inserts that exact vector into the executable's `asm_instr_runlists`, and serializes the runlist into the PDIR FlatBuffer. The raw `.pdi` is loaded separately into the PDI field.

ZERO's `zero-aie-txn` crate now decodes this compiler text format with a strict Rust-only helper and the `inspect-txn` example accepts `.npu_inst.txt` directly. The parser's 14 TXN tests and 74 workspace tests passed in CI #353 (run `47152223164`), including a full compiler-text-to-parser round-trip regression. The command-ABI documentation and subsequent plan/checklist/status updates also passed their respective CI runs. No IREE runtime or NPU device operation is needed to inspect the text intermediate.

**Next exact action:** the owner pulls the latest `development` branch and runs the attached evidence-bundle script. It captures the compiler dump directory (including `.npu_inst.txt`), VMFB/PDIR/PDI/CDO/ELF files, hashes, local IREE/aie-rt/Bootgen submodule state and the updated Bootgen provenance report. It also runs the host-only ZERO inspector against every collected `.npu_inst.txt` with Cargo offline and an isolated temporary target directory. The owner uploads the resulting archive; then validate the actual runlist record-by-record and compare the packaged PDIR contents.

Do not restart the IREE compiler build or regenerate artifacts unless the evidence bundle shows they are missing or inconsistent. Do not submit any NPU command. After actual TXN artifact validation, resume the remaining Bootgen final-link response-file evidence and Rust-only AIE2 emitter research. The CDO replay/alignment gate is closed for the preserved fixture. Hardware submission remains a separate explicit approval gate.



## 2026-12-04 — AIE2 shim BD decode

A Rust-only decoder now extracts the exact eight-word AIE2 shim BD fields from the source-pinned MLIR-AIE layout. It retains encoded values, converts d1 stride only where size > 1, maps only the three source-defined shim burst encodings, and rejects non-eight-word layouts. Regression fixtures are based on the three descriptor patterns in the recovered PDIR. CI #502 passed 143 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. Owner-side real-PDIR rerun passed on 2026-12-04: all 12 descriptors produced complete `BD_FIELDS`, with valid pools and exact preceding BLOCKWRITEs; all three TCT ranges remained clean. Runtime acceptance and hardware execution remain separate gates.


## 2026-12-04 — Implicit shim d2 extent

The next offline refinement derives the shim's implicit d2 extent from the pinned shared lowering equation, not from a nonexistent d2-size register. `implied_d2_size` is emitted only when d0/d1 sizes are nonzero and `buffer_length` divides exactly by their product. d2 stride is interpreted only when that extent exceeds one. This inference must remain clearly distinguished from directly encoded fields. CI #508 passed with 143 workspace tests; subsequent CI #517 passed with 144 workspace tests, formatting, Rust-only policy, Clippy and shell syntax after adding complete packet/iteration/lock field reporting and regression coverage. Owner-side real-PDIR validation passed on 2026-12-04: 12/12 complete `BD_FIELDS` records matched expected descriptor patterns; inferred d2 extents are 1/2/1 across S2MM ch0, MM2S ch0 and MM2S ch1, and only MM2S ch0 uses a 16-granule d2 stride. Structural decoding is not firmware acceptance or execution proof.


### Owner validation — 2026-12-04

The complete source-pinned shim descriptor decoder and lowering-derived d2 inference were validated against the recovered compiler-produced PDIR at development HEAD `bd29018cf7095cd59f64fa57f6360a471d4c25fd`. Owner checks passed formatting, locked workspace tests, all-features Clippy, Rust-only policy and diagnostic shell syntax. The inspector matched 12/12 queue pushes to exact prior BLOCKWRITEs, decoded 12/12 eight-word shim descriptors, validated all 12 shim BD pools, and reported three clean TCT ranges. Inferred d2 extents were 1/2/1 across S2MM ch0, MM2S ch0 and MM2S ch1; only MM2S ch0 has a non-unit d2 stride (16 address-generation granules). The original PDIR and local lab script hashes remained unchanged. See owner report `zero-aie2-shim-bd-fields-validation-20261204-120311.txt`.

This closes the owner-side static shim-field validation gate. It does not establish firmware acceptance, DMA execution, NPU inference, or permission to submit hardware commands.


### 2026-12-04 — exact pinned Bootgen alignment rules

Re-read `Xilinx/bootgen@92e09bf37ea17d7b1f0e102a2548f27fb768651c` `cdo-binary.c`. The encoder's direct generated-NOP insertion sites are DMA_WRITE, DMA_WRITE_KEYHOLE, CFRAME_READ and enclosing PROC alignment. DMA_WRITE and DMA_WRITE_KEYHOLE require `(pos & 3) == ((dstaddr >> 2) & 3)` after their fixed header/address fields; CFRAME_READ requires `(pos & 3) == 0`; PROC alignment is applied only when a nested command reports an alignment requirement. Each generated NOP is 1–3 total words (header plus zero payload words). The DMA_WRITE path also scalarizes leading/trailing words for 16-byte alignment when the destination is in the NPI address window `[0xf6000000, 0xf8000000)`.

The same pinned source decodes WRITE64/MASK_WRITE64 into the same internal command representations as their 32-bit variants and re-encodes them with 32-bit opcodes when the upper destination-address word is zero. This source-confirms the one-word-per-command compaction rule. It does not establish the exact per-record equivalence of this artifact.

**Still required:** match every one of the 35 extra NOP records / 67 words in the actual merged CDO to its source command and alignment predicate; compare every input/output command field in original BIF order; replay the pinned Bootgen transformation and compare bytes. The four original CDO inputs, exact BIF and extracted merged partition are required. Archive/object linker evidence and lock-file origin remain separate open gates. No hardware operation is involved.


### Next owner evidence gate — combined Bootgen/CDO collector

The updated read-only collector now gathers exact archive/object hashes, compact final-link references, lock-file metadata and live holders, CDO/PDI hashes/file metadata, and BIF contents. Current script blob: `cde400b793db01e4652fd411eda87e66f09fcedd` (commit `ff9c12520b98ad442967e9c0ae2ea9e739a49488`); default report directory is `~/Downloads/zero-diagnostics/`. The owner must pull current `development` and run `bash scripts/research/phoenix-iree-bootgen-provenance.sh`, then upload the complete report. Preserve all lock files and source artifacts; no cleanup or regeneration is authorized.

After reviewing the report, build the Rust-only read-only CDO record comparator/replay harness against the actual four ordered inputs and extracted output. The comparator must preserve nested command boundaries and raw argument words, distinguish original NOPs from generated alignment NOPs, verify the pinned source's alignment predicates, compare WRITE64/MASK_WRITE64 address/value semantics and BIF order, and fail closed on unsupported command types. Do not infer semantics from command counts alone. No device access or hardware command submission.


## 2026-12-04 — actual CDO semantic match; bounded Bootgen replay implemented

The owner executed the real fixture parser/comparator against the compile-produced BIF's four inputs in exact order and the extracted 42,880-byte merged partition. The four inputs contain 1,024 semantic commands; the output contains 1,024; the Rust comparator reports `equivalent=true`. DMA payload words total 6,848 on each side. The comparison deliberately excludes NOP records, so this is semantic-stream evidence, not proof of alignment or byte-exact output.

The remaining NOP delta is 35 records / 67 words (188 input NOPs versus 223 output NOPs). Added a bounded Rust replay of the pinned Bootgen v2024.1 CDO v2 auto-align path. It models each BIF input from its own five-word header position, strips the per-input header, concatenates bodies in BIF order, compacts wide writes, preserves original NOP records, handles DMA_WRITE alignment and the source-confirmed NPI-window scalarization, and reports each generated NOP with its source command offset and alignment positions.

CI #586 / run 47294504399 passed at `ced0f0fd0da31a4cd7bef0f75965b8c16e42f521`: formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax. Synthetic tests cover padding, NPI head/tail handling, per-input position reset and replay idempotence.

**Next exact owner gate:** pull current `development` and rerun `bash scripts/research/compare-phoenix-cdo-fixture.sh`. The inspector now performs the replay and prints every generated padding event, then compares the complete replay bytes with the extracted merged partition. Require `byte_exact=true` before claiming exact Bootgen reproduction or closing NOP attribution.

No NPU device, ioctl, firmware, BO/HWCTX, command submission, DMA execution or inference is part of this stage.


### 2026-12-04 — replay mismatch traced to non-NPI DMA tail handling

The first owner replay failed at byte 12 and produced 44,416 bytes instead of the 42,880-byte merged partition, a 384-word excess. Inspection of pinned `cdo-binary.c::encode_v2_cmd` exposed the replay defect: Bootgen calculates `count2 = count & 3` and scalarizes the trailing 1–3 words only inside the NPI address-window branch (`0xf6000000 <= dstaddr < 0xf8000000`). The initial Rust implementation incorrectly applied that tail split to every DMA_WRITE, creating extra scalar WRITE records for non-NPI destinations.

Corrected the implementation so non-NPI DMA_WRITE commands retain their entire payload. Added a regression test for a five-word non-NPI DMA payload. CI #593 / run 47295424133 passed at `53f12b6442babcc5b9c398b2f3fa98cd23cd1ef0`: formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax.

**Next:** owner reruns `bash scripts/research/compare-phoenix-cdo-fixture.sh` against the unchanged compile-produced inputs and extracted partition. Expected replay size is 42,880 bytes; require `byte_exact=true` and exact NOP histogram match before closing replay.


## 2026-12-04 — owner compiler provenance and AIE2 probe result

The owner reran the combined read-only validation at HEAD `07edcacc8b41ad290c0e5be49e60fc3ec45c5dcf`.

- **Provenance collector:** exit 0; report `phoenix-iree-bootgen-provenance-20261204-141023.log`. It completed and recorded available compiler/tool identity evidence. Final-link response-file evidence and historical lock-file creator attribution must be assessed from the complete report; collector exit 0 alone does not close every provenance subcheck.
- **AIE2 reference probe:** BLOCKED, exit 1. The selected `/usr/bin/llvm-mc` is LLVM 23.1.5 but registers only the AArch64 target. It rejects `-triple=aie2` with “unable to get target”. The matching `/usr/bin/llvm-objdump` is likewise a generic LLVM build and has not produced AIE2 object bytes.
- **Interpretation:** this is a target-unavailable/tool-selection result, not an instruction-encoding mismatch and not evidence that ADD, VADD.16 or VMAC encodings are invalid. The public LLVM-AIE golden-byte calculations remain source/reference evidence only; the owner's local toolchain has not yet independently confirmed them.
- **Next research action:** inspect the exact local Peano/LLVM-AIE source checkout and compiler binary candidates already inventoried by the provenance report. Identify a matching `llvm-mc`/`llvm-objdump` built with the AIE target, and cross-check their source revision, build IDs, hashes and version output against the local Peano/LLVM build provenance. Do not install, rebuild, or modify the lab toolchain as part of this first read-only selection pass. If no AIE-enabled tool is present, retain the blocker and continue only with independently source-pinned Rust encoder tests against public golden fixtures; do not describe such tests as local-toolchain-verified.
- **Production boundary:** no LLVM/Peano dependency or non-Rust compiler was added to ZERO. No NPU access or host/system modification occurred.


## 2026-12-04 — existing AIE2-capable Peano tools discovered

The owner's read-only audit `zero-aie2-toolchain-audit-20261204-142252.log` changes the previous tool-selection finding:

- Existing Peano LLVM-AIE `llc` reports LLVM 19.0.0 and registered `aie`, `aie2`, and `aie2p` targets. SHA-256 `ef4d258df8eb1f2ef8b2dd68d7baed47990c16e4eb0f2a9223706e489e09a815`; Build ID `9a298cfd8993e42832794d4b26b19b5ed0169788`.
- Existing matching LLVM-AIE `llvm-objdump` reports LLVM 19.0.0 and the same AIE target family. SHA-256 `9887d6fde07b9ab524351a8db83be94e6e10cf14e986d6f0445c46d50f16f860`; Build ID `234e3594d176cb4650ced51b272cd2e85267c71f`.
- The LLVM-AIE `clang` reports source revision `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; its binary SHA-256 is `31805882eac7039e013cb9cf687b2be274a68be55b3dd62c0786e5b9d7146ed5`, Build ID `f3d90cfb80e278b8b72f0c489a31a60e30bb8143`. The audit did not show a registered-target list for clang, so integrated-assembler support is not yet established.
- The matching LLVM-AIE source checkout is at `31d2aa6e9f865e4e2a567252244e033a381a1ba1` but dirty in two X86 files. Preserve it unchanged; do not claim a pristine reproducible compiler build.
- No `llvm-mc` executable was found. Generic LLVM 23.0.0git tools under `source/llvm-build` and `source/llvm-install` register only x86/x86-64 and are not AIE reference tools.

Next: use the already-existing Peano `clang` integrated assembler with target triple `aie2-none-unknown-elf`, then disassemble using the AIE-enabled LLVM 19 `llvm-objdump`. This is a bounded, read-only research probe. Assembly success alone is not a golden-byte pass; compare all three raw instruction words against pinned LLVM-AIE BinaryOutput fixtures. No external tool is added to ZERO production and no NPU/hardware operation is allowed.


## 2026-12-04 — first Rust-native AIE2 encoding slice

The owner's local Peano integrated assembler and AIE-enabled disassembler now pass exact byte comparisons for three pinned LLVM-AIE BinaryOutput fixtures. Begin a minimal in-tree Rust encoder in a new dependency-free `zero-aie2-encode` crate.

**Initial supported forms only**
1. Scalar `add rD, rS0, rS1`, GPR indices 0..31.
2. Vector `vadd.16 xD, xS0, xS1`, X register indices 0..15.
3. Dense integer `vmac cmD, cmA, xS0, xS1, rC`, CM indices 0..8, X indices 0..15, GPR indices 0..31.

Encoding layouts are transcribed from the pinned LLVM-AIE TableGen source at `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64`; output is exactly one little-endian 32-bit word per call. Every operand is range-checked. No dependencies are added.

**Validation gate:** owner must run formatting, crate tests, locked workspace tests, Clippy and the synthetic probe regression. If any golden test fails, stop expansion and reconcile the encoding formula against TableGen and the local assembler.

**Not included:** generic assembler/parser, arbitrary instruction set, multi-slot VLIW packet construction, scheduler, memory operations, relocations, object/ELF writer, CDO/PDI generation, runtime integration, device operations or inference. These are separate future gates and cannot be inferred from three successful instruction encodings.
