# ZERO Development Plan

Last structured review: 2026-12-01
Status: active; hardware inference is not yet proven
Target branch: `development`

## 1. Mission

Build ZERO as a local-first, modular Linux voice assistant whose production implementation is Rust-only and whose every learned neural-network operation executes exclusively on the AMD Ryzen 7 8700F's XDNA1 NPU.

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

### 2.3 Host and safety protection

- Target hardware: Ryzen 7 8700F, XDNA1/NPU1, PCI ID `1022:1502`, expected BDF `0000:14:00.1`, CachyOS, in-tree `amdxdna`.
- Preserve the existing kernel, `amdxdna` driver, firmware, bootloader, GRUB/initramfs, Secure Boot state, udev rules and desktop configuration.
- No driver reload/replacement, DKMS install, firmware change, module parameter, boot change, global memlock change or permission change without separate explicit approval.
- Initial bring-up is read-only or isolated user-space work under `~/Downloads/zero-npu-lab`; never build as root or install into system paths.
- Never collect spoken passwords. Use OS-managed Polkit/terminal authentication.
- Destructive operations and power actions require fresh spoken confirmation bound to the exact pending action.
- Report success only after checking the real postcondition.

## 3. Architecture target

```text
PipeWire microphone
        |
Rust audio capture / deterministic DSP
        |
Rust ZERO Core <----> versioned Unix-domain IPC <----> Rust NPU Worker
        |                                                   |
typed intent / skill router                         Rust XDNA backend
        |                                                   |
Linux capability adapters                         Rust direct amdxdna ioctl candidate (unproven)
        |                                                   |
verified OS action                                  AMD XDNA1 NPU
        |
Nova prerecorded response
```

### Components

- **ZERO Core (Rust):** lifecycle, typed events/intents, skill registry, authorization, confirmation state machine, capability discovery and response orchestration.
- **NPU Worker (Rust):** device identity checks, runtime initialization, artifact verification, buffer management, dispatch, timeout/error handling and inference telemetry. It exposes no fallback provider.
- **NPU contract crate (Rust):** versioned request/response types, model metadata, device identity, error taxonomy and bounded message framing. The inference return type is `ClassId`, never logits or confidence data; the CPU receives only the final NPU-selected class.
- **XDNA backend (Rust):** direct `amdxdna` ioctl implementation is the current Rust-native candidate, subject to exact ABI and hardware proof. Keep all unsafe ioctl/mmap code isolated in one Rust crate/module. XRT is reference-only and not an approved production dependency.
- **Model toolchain:** Rust-authored model description, AIE emitter, compiler and deterministic artifact manifest. No C++- or Python-implemented compiler binary is approved; if no Rust-only compiler exists, record the blocker and continue Rust-native research.
- **Audio engine (Rust):** PipeWire capture, bounded ring buffers, deterministic preprocessing, feature configuration/version hash and golden-vector tests.
- **Skills (Rust):** typed capability contracts, parameter schemas, authorization class, preconditions, execution and postcondition verification.
- **Platform adapters (Rust):** standard Linux interfaces first (D-Bus, MPRIS, PipeWire, Polkit, systemd/logind, XDG); X11/Wayland-specific code isolated behind adapters.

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

### Phase 3 — Rust NPU transport proof (PoC-1 hardware)

**Goal:** execute one minimal deterministic command on the actual NPU from a Rust program.

Work:
- Implement the smallest Rust-only direct `amdxdna` ioctl transport layer after the exact CachyOS ABI, BO lifetime and ERT packet requirements are verified.
- Keep raw FFI and unsafe code isolated; expose safe Rust `Result`-based APIs.
- Compile/use a minimal passthrough or buffer kernel artifact only after a fully Rust-only compiler/emitter path exists; a Python-free C++ toolchain is not acceptable.
- Open device, load artifact, allocate/map/sync buffers, dispatch, wait, validate completion and read back a small known result.
- Add timeout, cancellation, device-loss and structured error handling.
- Capture kernel logs and runtime dispatch evidence.

Acceptance gate:
- A Rust executable submits work through the explicitly selected Rust-native backend and obtains the correct deterministic output from the user's XDNA1 NPU.
- No C++ or Python source/runtime/compiler dependency is involved.
- No unexplained driver errors, device hangs or host modifications.
- If direct Rust ioctl or the Rust-only compiler path is blocked, document the exact gap and continue Rust-native research; do not add a C++ bridge or vendor C++ compiler.

### Phase 4 — Direct Rust ioctl feasibility (active Rust-native research, PoC-2)

**Goal:** determine whether the exact CachyOS `amdxdna` ABI can execute the Phoenix overlay using Rust only, without XRT, C++ or Python.

Work:
- The `linux-cachyos-lts` package metadata pins source tag `CachyOS/linux@cachyos-6.18.65-1`; the relevant UAPI/driver files have matching blob SHAs with upstream stable v6.18.65. Confirm the installed package locally before hardware use.
- Use `docs/research/AMDXDNA-6.18.65-ABI-MAP.md` as the verified source map; do not copy RLX's kernel 7.0 structures blindly.
- Identify context, BO, sync and command submission structures, their exact semantics and required sequencing.
- Compare the upstream ABI against AMD XDNA SHIM 2.21.75 and the RLX direct backend; document every field/enum/ioctl mismatch.
- Treat the reported Phoenix direct-command hang as a high-risk third-party result to explain, not as a reproduced ZERO result.
- Inspect the ERT_START_NPU packet, CU mask, PDI/insts layout and syncobj timeline completion path.
- A Rust-only `zero-npu-probe` crate now exists. Default mode reads PCI sysfs only; the explicit `--allow-transient-npu-resume` flag issues one AIE metadata GET_INFO query, which may transiently resume the NPU. Build/test it before use.
- Do not create a heap/context or submit a command until a separate hardware-test approval.
- Verify the probe's compile-time UAPI size assertions and ioctl request number through `cargo test`; no hardware access is needed for these tests.
- Keep the backend experimental and separate from the production default.

Acceptance gate:
- Either a minimal direct Rust ioctl command runs correctly on Phoenix, or a precise, source-backed blocker is recorded.
- No speculative ioctl replay, unsafe driver manipulation or kernel changes.
- This phase does not weaken the Rust-only or NPU-only policy and introduces no XRT/C++/Python runtime dependency.

### Phase 5 — NPU operator proof and complete classifier (PoC-3/4)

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
- CI must compile and test the Rust workspace and check scripts/docs; CI success does not substitute for physical NPU evidence.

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

## 8. Current known baseline (2026-12-01)

- Repository: `manivelx/zero`; target branch: `development`.
- Rust workspace contains `zero-npu-contract` and the diagnostic-only `zero-npu-probe` crate; neither has external Cargo dependencies at this baseline.
- Existing read-only scripts: `scripts/zero-npu-diagnose.sh` and `scripts/zero-npu-userspace-preflight.sh`.
- Existing research and test docs record the Ryzen 7 8700F XDNA1 target and userspace-only investigation path.
- Host evidence previously recorded: PCI ID `1022:1502`, BDF `0000:14:00.1`, `RyzenAI-npu1`, firmware `1.5.2.380`, kernel `6.18.65-1-cachyos-lts`, in-tree `amdxdna`, `/dev/accel/accel0`.
- `zero-npu-probe` defaults to sysfs-only; its opt-in GET_INFO mode may transiently resume the NPU and has not been run.
- `zero-npu-contract` exposes only a typed `ClassId` from inference; tests have not been run.
- CI now declares formatting, workspace tests, Clippy, shell syntax and Rust-only policy checks; no successful workflow run has been verified.
- No actual NPU inference has been demonstrated.
- XRT C API source audit: no-go for the current MLIR_AIE overlay executor; see `docs/research/RUST-XRT-C-API-FEASIBILITY.md`.
- Direct ioctl Phoenix support remains unproven; RLX reports a command-completion hang using a kernel 7.0 ABI, while ZERO targets kernel 6.18.65.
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
