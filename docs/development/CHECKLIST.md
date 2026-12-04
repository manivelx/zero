# ZERO Development Checklist

Last updated: 2026-12-04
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
| Rust workspace foundation | VERIFIED HOST-INDEPENDENT CHECKS | Earlier user-local checks passed (8/8); GitHub Actions runs #133, #134, #135 and #136 passed formatting, workspace tests (13/13), Clippy, Rust-only policy and shell syntax; NPU inference remains unproven |
| Phoenix TXN reader / PDIR inspector | REAL PDIR OWNER-VERIFIED; CI #462/#469/#478/#486 VERIFIED | Owner validated the recovered compiler-produced Phoenix PDIR: 45,112-byte PDIR, 43,216-byte PDI, 39 TXN operations, 12 host-patch triples, 12/12 TCT queue-push candidates, and 12/12 exact preceding 32-byte/8-word BLOCKWRITE descriptor matches. PDIR SHA-256 remains `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`. AIE2 channel/BD-pool checks and raw little-endian descriptor-word output are implemented and CI-verified (CI #478/#486; 137 workspace tests each). Owner real-PDIR rerun passed: 12/12 valid shim pools and 12/12 raw eight-word descriptor dumps. Source-pinned shim field decoder and inferred d2 reporting are implemented; CI #517 passed 144 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. Owner real-PDIR rerun on 2026-12-04 passed 12/12 complete `BD_FIELDS` decodes, including inferred d2 extents/stride; remaining IREE final-link provenance and firmware execution remain unproven. |
| Host NPU identity | OWNER-REVERIFIED 2026-12-04 | XDNA1 PCI ID 1022:1502 at 0000:14:00.1, kernel 6.18.66-2-cachyos-lts, module vermagic matches, in-tree `amdxdna`; PDI context smoke reported AIE 1.1 and 4×4 core geometry |
| XRT userspace | NOT STARTED | No compatible XRT/XDNA userspace was installed in the recorded baseline |
| Rust XRT C API | NO-GO FOR CURRENT MLIR_AIE OVERLAY | No matching C API for modern context/kernel path; XRT native runtime/SHIM are C++-implemented and not approved in the strict production dependency chain |
| Direct Rust ioctl | HOST ABI + ERT VALIDATORS + LIFETIME MODEL VERIFIED; PHASE 5A PDI CONTEXT OWNER HARDWARE PASS | Added `zero-npu-pdi-smoke`: exact PDI SHA-256 guard, compatible CachyOS 6.18.66 LTS rebuild/PCI/driver checks, metadata geometry, 64 MiB aligned DEV_HEAP, one CREATE_HWCTX, one CONFIG_HWCTX(CU), and teardown. Owner report `zero-pdi-hardware-20261204-162836.log`: format, 7/7 tests, Clippy, build and dry-run passed; hardware configured one PDI in context 1 and returned `PDI_CONTEXT_CONFIGURED_AND_DESTROYED`. No command BO/EXEC_CMD/instruction dispatch/DMA/inference. |
| NPU passthrough | NOT STARTED | No hardware command proof |
| NPU neural operator | NOT STARTED | No hardware neural operator proof |
| NPU metadata probe | HARDWARE QUERY PASSED | Local Rust probe identified `0000:14:00.1` / `1022:1502` / `amdxdna`; one AIE metadata GET_INFO succeeded and returned 5×6, AIE 1.1; no BO/HWCTX/EXEC_CMD |
| Rust-only compiler/toolchain | AIE2 INTEGRATED ASSEMBLER PASS; 3/3 GOLDEN-BYTE MATCH; FIRST RUST ENCODER SLICE IMPLEMENTED | Owner report `zero-phoenix-aie2-clang-assembler-20261204-142540.log`: existing Peano Clang 19.0.0 assembled scalar ADD, vector VADD.16 and dense VMAC with `--target=aie2-none-unknown-elf`; matching LLVM-AIE objdump decoded all three. Bytes match pinned public LLVM-AIE `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64` fixtures exactly: ADD `99 20 ca 10` (`alu.mir`), VADD.16 `39 2b 00 1a` and VMAC `09 54 11 4b` (`vector-alu.mir`). Local checkout revision `31d2aa6e9f865e4e2a567252244e033a381a1ba1` remains dirty in two X86 files and full source/build provenance is still open. The dependency-free `zero-aie2-encode` crate now implements these three constrained single-slot forms with operand validation and golden tests; owner checks passed 7/7 crate tests, full workspace tests, Clippy, assembler regression and formatting. Full AIE2 compiler/emitter remains incomplete. External tools remain research-only; no C++/Python production dependency. |
| Phoenix CDO/PDI accounting | **OWNER REAL-FIXTURE BYTE-EXACT REPLAY PASS** | Owner report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`: 42,880-byte replay exactly matches extracted partition; 1,024 semantic commands equivalent; 6,848 DMA payload words match; all 35 generated NOP positions reproduced. CI #561 parser, #593 replay, #596 fixture checkpoint PASS. Host-only; no hardware access. |
| IREE/Bootgen provenance | EMBEDDED LIBRARY PROVENANCE VERIFIED; FINAL LINK RESPONSE-FILE CHAIN PENDING | Build-tree and installed `libIREECompiler.so` hashes/Build IDs match; Bootgen symbols and Ninja dependencies confirm embedded implementation. Owner report 2026-12-04 records archive/object hashes and BIF/fixture identity; first final-link extraction found no direct archive args. Enhanced collector now inspects response files, all nested source checkouts and compiler tool identities from the lab/PATH; CI #610/#622 synthetic regressions pass. Owner rerun pending; four zero-byte lock-file origins remain unknown. |
| Complete NPU classifier | NOT STARTED | No end-to-end model proof; NPU argmax/rejection unproven |
| ZERO voice pipeline | NOT STARTED | No production audio-to-intent path |
| Skills / release | NOT STARTED | No v1 release acceptance |



## 2026-12-04 — strict CDO parser, semantic comparator and bounded replay

- [x] Strict CDO v2 parser and semantic comparator: CI #561 / run `47289447603`, 156 workspace tests, formatting, Rust-only policy, Clippy and shell syntax.
- [x] Source-pinned bounded Bootgen replay: CI #593 / run `47295424133`; regression test covers non-NPI DMA payload-tail preservation.
- [x] Owner real-fixture validation: four compile-produced CDO inputs in BIF order; 1,024 semantic commands equivalent; 6,848 DMA payload words on both sides.
- [x] Byte-exact replay: 42,880 replay bytes equal 42,880 extracted partition bytes (`byte_exact=true`); all 35 generated NOP records and exact positions reproduced.
- [x] CI checkpoint #596 / run `47295515553` succeeded before documentation updates; later documentation commits also passed CI #598 and #599.
- **Evidence:** `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`; merged fixture SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`.
- **Boundary:** exact replay is established only for this preserved fixture and parser-admitted command subset. It is not general Bootgen support and does not establish firmware acceptance or NPU execution.

## Cross-platform architecture decision — 2026-12-03

- [x] Record the owner-confirmed shared Rust core / Linux-first / Windows-later product boundary in the architecture, product decisions, development plan, README and roadmap. **PASS 2026-12-03:** CachyOS/Linux is the only active OS implementation; Windows adapter is deliberately not being built now. Portable contracts, state/configuration formats and adapter boundaries are required to avoid a future ZERO Core rewrite. AMD Phoenix XDNA1 is the only active NPU target; other NPUs are deferred. Documentation-only change; implementation and Windows compatibility are not claimed.

## Phase 0 — Governance, baseline and repository audit

- [x] P0.1 Record current branch, HEAD SHA, working-tree state and repository remote. **PASS 2026-12-01:** user verified local branch `development`, clean working tree, and matching local/remote HEAD `c77f90fa25e7b7b9bf15170fc4533453de6d4534`; remote `https://github.com/manivelx/zero`.
- [x] P0.2 Inspect CI workflow and latest runs. **PASS 2026-12-01:** runs [#133](https://github.com/manivelx/zero/actions/runs/46694554457), [#134](https://github.com/manivelx/zero/actions/runs/46694725533), [#135](https://github.com/manivelx/zero/actions/runs/46694873546) and [#136](https://github.com/manivelx/zero/actions/runs/46695035350) passed policy, formatting, tests, Clippy and shell syntax.
- [x] P0.3 Run `cargo test --workspace --locked` locally. **PASS 2026-12-01:** 8 unit tests passed, 0 failed; doc tests 0.
- [ ] P0.4 Audit all tracked source files for C, C++, Python, generated bindings and shell-out build steps. **PARTIAL:** reviewed workspace manifest, both Rust crate manifests/sources, CI workflow, README, policy guard and diagnostic scripts; full tracked-tree inventory remains.
- [ ] P0.5 Audit Cargo dependencies, build scripts, native link dependencies, licences and transitive runtime requirements. **PARTIAL:** workspace manifests for all six crates inspected; `Cargo.lock` contains only ZERO workspace crates and no external Cargo packages; full dependency graph/system-library audit remains.
- [ ] P0.6 Separate ZERO-authored source from third-party binary/library internals in the dependency inventory. **PARTIAL:** no external Cargo dependencies in the six current workspace crates; `Cargo.lock` is committed and CI uses `--locked`; XRT/Peano/aiecc remain reference-only and unapproved; system-linked library audit remains.
- [x] P0.7 Align active architecture, ADR, P0 test plan, roadmap, README, NPU research, userspace lab notes, ABI research and user decisions with the strict Rust-only worker/compiler policy and NPU-resident final classification policy.
- [x] P0.8 Record the updated investigation order: XRT C API is no-go for the current MLIR_AIE overlay executor and its C++ runtime is not approved; direct Rust ioctl source audit is next; no C++/Python dependencies or shim.
- [x] P0.9 Static source review of `zero-npu-diagnose.sh` and `zero-npu-userspace-preflight.sh` found no system writes; both are diagnostic-only. No script was executed in this session.
- [x] P0.10 Change `zero-npu-contract` inference output from arbitrary `Vec<u8>` to typed `ClassId`, so logits/confidence cannot be returned to the CPU through the contract. **Verified 2026-12-01:** workspace tests passed, including contract tests.
- [x] P0.11 Add `scripts/check-rust-only-policy.sh`, a no-external-dependency `Cargo.lock`, and CI gates for forbidden source/dependencies, Rust formatting, locked workspace tests, Clippy and shell syntax. The script passed synthetic positive/negative tests; GitHub Actions runs #133, #134, #135 and #136 passed the complete configured workflow.
- [x] P0.12 Record the 2026-12-03 audit-owner resolutions in `docs/USER-DECISIONS.md`: NPU-only inference is a hard product requirement (CPU fallback rejected); `Play <song>` remains pending explicit owner confirmation; Nova is a local prerecorded-voice label with asset provenance/licensing unresolved; pinned Bootgen source is recorded while IREE-linked library/object provenance remains open. Add `docs/DEVELOPMENT-WORKFLOW.md` defining complete timestamped diagnostic logs, real exit-status preservation and concise terminal summaries. Read back and verify both documents and README links.
- [ ] P0.13 **PARTIAL — final-link response-file evidence pending:** owner ran the updated provenance collector on 2026-12-04 and supplied `phoenix-iree-bootgen-provenance-20261204-132223.log`. Archive/object hashes, BIF order, fixture hashes, Bootgen submodule identity/diff and lock-file metadata are recorded. The initial final-link token extraction returned no direct Bootgen arguments. The collector now inspects response files referenced by the final `libIREECompiler.so` link command, scans build-tree response files, inventories nested source checkouts and hashes/version-identifies compiler tools from the lab and `PATH`. CI #610 / run `47297280742` passed response-file discovery; CI #622 / run `47298157954` passed response-file plus PATH-tool identity regression; CI #636 / run `47299019352` passed both the response-file and AIE2 reference-probe synthetic tests. The owner can run `bash scripts/research/validate-phoenix-compiler-provenance-and-aie2-reference.sh` once to capture both provenance and reference bytes; this owner rerun is pending. Four lock-file origins remain unknown; no files were modified.

**Phase 0 gate:** PARTIAL. GitHub Actions runs #133, #134, #135 and #136 pass all configured CI steps; branch/working-tree confirmation, full tracked-source inventory and full dependency audit remain open.

## Phase 1 — Rust-to-XRT C API feasibility (PoC-0)

- [ ] P1.1 Obtain exact XRT 2.21.75 source/tag and verify provenance. **PARTIAL:** requested source files fetched at ref `2.21.75`; the XRT submodule commit pinned by `amd/xdna-driver@2.21.75` is not yet recorded.
- [x] P1.2 Inspect XRT 2.21.75 device, BO, kernel, graph, deprecated C API and hardware-context headers.
- [ ] P1.3 Header-level C API declarations/signatures reviewed; dynamic exported-symbol inventory and exact linked-library symbol verification remain.
- [x] P1.4 Trace the inspected MLIR_AIE overlay sequence (`register_xclbin`, `hw_context`, `kernel`, BOs, run/wait) and compare it with the available C API; document the C-API gap.
- [x] P1.5 Determine whether the C API exposes the modern hardware-context/MLIR_AIE kernel path: no matching C declarations were found; L0 is no-go for this executor.
- [x] P1.6 Inspect AMD XDNA SHIM 2.21.75 host platform source and its context/BO/submit/wait ioctl sequence.
- [x] P1.7 Verified the CachyOS package metadata at commit `d16eb41f38a434414c4c8e9bfdc5a1c3d7c81ed5` pins `CachyOS/linux@cachyos-6.18.65-1`; UAPI and relevant amdxdna driver file blob SHAs match upstream stable v6.18.65.
- [x] P1.8 Inspect RLX XRT C++ shim and direct Rust ioctl backend. The shim uses modern C++ context/kernel APIs; the direct Phoenix path is reported parked.
- [ ] P1.9 **PARTIAL:** RLX documents native `aiecc` + Peano invocation without Python, but its current AIE MLIR source still uses an IRON Python design step. ZERO's Rust emitter and complete Python-free dependency chain remain unverified.
- [x] P1.10 Write `docs/research/RUST-XRT-C-API-FEASIBILITY.md` with source links, API matrix, ABI risks, strict language-policy decision and L0 go/no-go.

**Phase 1 gate:** PARTIAL. L0 no-go for the current MLIR_AIE overlay and XRT C++ dependency are documented; exact XRT submodule provenance, exported-symbol verification and a fully Rust-only compiler path remain open. No C++/Python dependency was added.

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

## Phase 3 — Direct Rust ioctl feasibility (PoC-2 source gate)

- [x] P3.1 Identify the CachyOS LTS source tag `cachyos-6.18.65-1` and verify relevant amdxdna UAPI/driver blob SHAs against upstream stable v6.18.65. Local installed package confirmation remains.
- [x] P3.2 Map upstream/CachyOS context, BO, sync and EXEC_CMD structures and required sequence; see `docs/research/AMDXDNA-6.18.65-ABI-MAP.md`.
- [ ] P3.3 **PARTIAL:** inspected AMD XDNA SHIM 2.21.75 host context/BO/CU/submit/wait path against the 6.18.65 kernel handlers. Confirmed it is not a drop-in ABI: newer SHIM references `WAIT_CMD` and `AMDXDNA_BO_SHARE`, absent from 6.18.65; NPU1 is KMQ. A complete field-by-field RLX comparison remains.
- [x] P3.4 Inspect ERT_START_NPU packet, CU-mask parsing, instruction address/size and syncobj timeline completion path; recorded in the ABI map.
- [x] P3.5 Rust-only `crates/zero-npu-probe` compiled and ran locally. Default mode is sysfs-only; the explicitly approved `--allow-transient-npu-resume` mode issued exactly one AIE metadata GET_INFO query and returned valid metadata.
- [x] P3.6 Local verification on 2026-12-01: `cargo fmt --all -- --check` PASS after formatting; `cargo test --workspace --locked` PASS (8/8); `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` PASS; `bash scripts/check-rust-only-policy.sh` PASS; `cargo run -p zero-npu-probe` sysfs-only PASS; acknowledged metadata query PASS.
- [x] P3.7 **PASS 2026-12-01:** user confirmed running kernel 6.18.66-1-cachyos-lts, installed package linux-cachyos-lts 6.18.66-1, module vermagic 6.18.66-1-cachyos-lts, and binding to NPU PCI function 0000:14:00.1. Compared eight XDNA UAPI/driver files at CachyOS cachyos-6.18.66-1 and upstream v6.18.66; all eight blob SHAs match exactly.
- [x] P3.8 **SOURCE REVIEW COMPLETE 2026-12-01:** `docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md` now includes the exact 6.18.66-1 host/source revalidation. Conditional GO for host-independent Rust transport research; NO-GO for hardware command submission until the Rust-only artifact gate passes and separate owner approval is obtained. RLX Phoenix completion hang remains an unresolved risk.

- [x] P3.9 **HOST-ONLY ABI CONTRACT VERIFIED 2026-12-03:** `zero-amdxdna-abi` pins Linux 6.18.66 x86_64 UAPI layouts, compile-time size/alignment guards, ioctl request-number tests and source-private ERT constants. `zero-npu-probe` uses shared metadata structs. CI #304 PASS; no BO/HWCTX/CU/EXEC_CMD.
- [x] P3.10 **EXACT 6.18.66 LIFETIME REVIEW 2026-12-03:** reviewed GEM/HMM VMA permissions, mixed-map page insertion/fault/open/close, BO-owned unregistration and heap userptr invalidation; reviewed shared scheduler-pool allocation and teardown/job-drain order. See `docs/research/AMDXDNA-6.18.66-RUST-ABI-DESIGN.md`.
- [x] P3.11 **HOST-ONLY ERT_START_NPU VALIDATOR 2026-12-03:** validates header reserved bits/opcode/count, single CU mask, configured CU index, 32 KiB CMD BO bound, exact 156-byte payload, instruction address/size and property-count bound. Synthetic positive/negative tests pass in CI #308; 44 workspace tests passed. No hardware submit.

- [x] P3.12 **IREE NPU1 COMMAND CONTRACT SOURCE-TRACED 2026-12-03:** pinned IREE producer/runtime commit fddfec1 uses default ERT_START_CU for npu1_4col; register map is u64 selector 3, u64 ctrlcode address, u32 word count, then u64 binding addresses. The optional ERT_START_NPU command-chain path is documented for npu4 only. Linux v6.18.66 fixed-copy payload is 19 u32 / 76 bytes. Added zero-amdxdna-abi::iree host parser and DEV-BO range check. CI #327 PASS (70 workspace tests); no hardware submit.

**Phase 3 gate:** PARTIAL — host ABI model and exact source review pass; direct runtime/command execution remains untested and blocked. Exact v6.18.66 source-handler path, the metadata-only hardware query and default IREE NPU1 command packet are source-verified. Direct Rust transport is structurally plausible for continued research. BO/HWCTX/CU/EXEC_CMD and AIE compute remain untested; hardware submission is blocked pending the Rust-only artifact/compiler gate, local installed-package confirmation and separate owner approval.

## Phase 4 — Rust-only model and artifact compiler pipeline

- [ ] P4.1 Define the versioned model manifest: NPU generation, shapes, layout, precision, operator set, thresholds and feature-config hash.
- [ ] P4.2 Implement Rust artifact validation and SHA-256 verification.
- [ ] P4.3 Implement Rust-authored model description and AIE representation emission.
- [x] P4.4 **BLOCKER DOCUMENTED 2026-12-01:** no complete Rust-only Phoenix AIE2 compiler found. See `docs/research/RUST-ONLY-AIE-ARTIFACT-RESEARCH.md`: RLX emits MLIR but invokes native C++ aiecc/Peano; xdna-emu is an emulator and its build includes C++ decoder FFI; hipfire's direct Rust ISA emitter targets AIE2P/Strix Halo, not Phoenix AIE2. No candidate satisfies ZERO policy.
- [ ] P4.5 Verify that the complete compiler/emitter chain has no C++ or Python source, binary or runtime dependency.
- [ ] P4.6 Add deterministic artifact packaging and reproducibility tests.
- [ ] P4.7 Reject artifacts for the wrong NPU generation, precision, shape or feature configuration.
- [x] P4.8 **ARTIFACT CONTRACT RESEARCHED 2026-12-01:** AMD Linux NPU documentation establishes two outputs: XDNA array overlay (stream-switch config + compute-tile ELF) and ERT ctrlcode (`XAie_TxnOpcode` sequence). Phoenix topology reconciled as 5 columns × 4 compute rows + 1 memory row + 1 shim row. See `docs/research/RUST-ONLY-AIE-ARTIFACT-RESEARCH.md`.
- [x] P4.9 Specify the versioned ZERO workload-package manifest contract covering target identity, tile/partition allocation, per-tile ELF, overlay/configuration, ctrlcode/TXN, PDI/package, runtime ABI, tensor ABI, classification placement, integrity and provenance. **SPECIFIED 2026-12-01:** `docs/specs/ARTIFACT-MANIFEST-v0.1.md`; draft contract only, not parser or hardware validation.
- [ ] P4.10 Identify authoritative, license-safe Phoenix AIE2 ELF, CDO, TXN and ctrlcode format references and collect independently verifiable golden fixtures. **PARTIAL 2026-12-02:** ELF32/AIE2 identifiers and Phoenix TXN v0.1 references are pinned. Two independent Phoenix/NPU1 AIE2 ET_EXEC fixtures are now byte-inspected: MLIR-AIE `core_0_2.elf` (7,568 bytes; blob SHA `71a94363e86a26b7aaf26bba96ce4ad9999a47af`; owner SHA-256 `e3fbef981102068a4f2af43ffb5e984abda9350bc4d023c3b6fd7192203e8e66`) and IREE AMD-AIE `pi.elf` (8,436 bytes; blob SHA `58cd3d10e964f8bc29b0602c50fa01a6932b7652`). Both have 8 program headers, 13 sections and the same six custom program-header types plus the same vendor section name/type inventory. The IREE host-only test explicitly uses `npu1_4col` / `XAIE_DEV_GEN_AIE2IPU` and calls `XAie_LoadElf`; no physical NPU run is implied. The owner subsequently ran the ZERO inspector against both fixtures; see the owner-verification entry below. The pinned aie-codegen XAie loader handles `PT_LOAD` and `PT_FILLSEGMENTS` (`0x70123463`) and skips the six custom types; the independently pinned IREE aie-rt submodule (`a6196ebd905ceaf92cabc2e594017fa11b9e4323`) handles only `PT_LOAD`, so it also skips the six custom types. These are two host-loader implementations, not Phoenix firmware behavior. Linker scripts provide partial TCT/Chess section-retention context, not payload decoders. Vendor schemas, exact firmware/driver consumer behavior, CDO/PDI schemas and firmware-accepted golden bytes remain open.
- [x] P4.11 **ELF32 READER + SYMBOL INSPECTOR VERIFIED LOCALLY 2026-12-02:** dependency-free `crates/zero-aie-elf` parses ELF32 little-endian headers, program/section tables, section-name strings and standard symbol tables, while preserving unknown vendor types and validating AIE2 identity. Owner ran the inspector against the pinned Phoenix `core_0_2.elf`; all 38 symbols matched `readelf -sW`, and section metadata matched `readelf -SW`. Owner-local workspace tests: 22 passed (14 ELF, 4 contract, 4 probe); Clippy (`-D warnings`), Rust-only policy and shell syntax checks passed. `cargo fmt --all -- --check` subsequently passed on HEAD `4a49ec850d13db3e469fd14d4c33f4f3dc4c2766`. CI run #139 applies to an earlier code baseline, not these latest symbol-inspector commits. Relocation decoding and writer, CDO/PDI parsing, TXN opcodes outside the five implemented records, and firmware acceptance are not included.
- [ ] P4.12 Implement offline Rust overlay/ctrlcode artifact parsing and validation; do not emit unverified hardware artifacts. **PARTIAL 2026-12-02:** added dependency-free `zero-aie-txn` with bounded read-only parsing for the five observed/source-backed TXN v0.1 records, exact opcode-word matching, header count/size and exact EOF checks, fixed-size/reserved-field checks where source-grounded, opaque BLOCKWRITE payload retention, and fail-closed unsupported opcode/version handling. Ten synthetic tests and an offline inspector example are present. Owner run 2026-12-02: parser accepted the 4,208-byte fixture, 112/112 operations and exact EOF; histogram WRITE 32, BLOCKWRITE 32, MASKWRITE 8, TCT 8, DDR_PATCH 32. `cargo test --workspace --locked` passed 32 tests (14 ELF, 10 TXN, 4 contract, 4 probe); Clippy, Rust-only policy and shell syntax passed. `cargo fmt --all -- --check` initially reported formatting differences; source was reformatted and the check must be rerun. CI status not yet confirmed. No fixture binary committed; no firmware semantics claimed.

**Phase 4 gate:** BLOCKED until a fully Rust-only compiler/emitter produces a valid minimal NPU artifact. No C++/Python compiler shortcut is permitted.

## Phase 5 — Rust NPU transport proof (PoC-1 hardware)

- [ ] P5.1 Implement the safe Rust wrapper around the source-verified direct `amdxdna` ioctls; isolate unsafe FFI.
- [ ] P5.2 Validate PCI identity, driver binding and kernel ABI before opening the inference path.
- [ ] P5.3 Load a minimal artifact produced by the Phase 4 Rust-only compiler.
- [ ] P5.4 Create/map the device heap, then create the hardware context and allocate/map/sync BOs in the required order.
- [ ] P5.5 Configure the PDI/CU using the exact kernel UAPI.
- [ ] P5.6 Build the ERT_START_NPU command packet and bounded argument BO list in Rust.
- [ ] P5.7 Submit one command and wait for completion through the context syncobj timeline.
- [ ] P5.8 Verify exact output bytes against a deterministic expected result.
- [ ] P5.9 Capture kernel logs and command-dispatch evidence.
- [ ] P5.10 Add timeout, cancellation, device-loss, cleanup and no-fallback tests.

**Phase 5 gate:** NOT STARTED. Requires Phase 3 and Phase 4 gates plus separate explicit hardware-test approval. No command ioctl has been issued.

## Phase 6 — NPU operators and complete classifier (PoC-3/4)

- [ ] P6.1 Establish a deterministic CPU test oracle (test-only; never production inference).
- [ ] P6.2 Prove a matrix/GEMM operator on XDNA1.
- [ ] P6.3 Prove bias and activation on XDNA1.
- [ ] P6.4 Prove a multi-layer network with all intermediate learned operations on XDNA1.
- [ ] P6.5 Prove on-NPU reduction/max.
- [ ] P6.6 Prove on-NPU confidence calculation.
- [ ] P6.7 Prove on-NPU threshold comparison and reject/unknown decision.
- [ ] P6.8 Prove on-NPU argmax and final class selection.
- [ ] P6.9 Read back only the final small class/intent ID to Rust.
- [ ] P6.10 Audit and eliminate host pooling, im2col, quantization, requantization, activation, softmax, argmax and rejection.
- [ ] P6.11 Compare bf16 and INT8 only on supported, measured kernels.
- [ ] P6.12 Fuse the model to reduce dispatch/context overhead where possible.
- [ ] P6.13 Run repeated cold/warm latency measurements and stability tests.
- [ ] P6.14 Deny/remove NPU access and prove inference returns an error with no class result.
- [ ] P6.15 Publish the complete operator-placement and hardware evidence report.

**Phase 6 gate:** the full feature-to-class pipeline, including confidence, rejection and argmax, executes on NPU; CPU only reads the final class ID.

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
| 2026-12-02 | Independent IREE aie-rt ELF loader trace | Resolved `iree-amd-aie@fddfec1...` `third_party/aie-rt` gitlink to `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323`; inspected `_XAie_LoadElfFromMem` and `XAie_LoadElf` path | PARTIAL — SECOND HOST LOADER CONFIRMS PT_LOAD-ONLY; FIRMWARE UNKNOWN | `14e0c4eecece2b7ecc7b507df85830d3e89ab4d3` | aie-rt blob `f680dfe48a999aa2853a33bfc9ad7d091696c638`; custom p_types not handled; unlike aie-codegen revision, no PT_FILLSEGMENTS branch; preserve section payloads opaque |
| 2026-12-02 | Second independent Phoenix/NPU1 ELF fixture | Byte-inspected pinned IREE AMD-AIE `pi.elf` and traced adjacent host-only test to `npu1_4col`, `XAIE_DEV_GEN_AIE2IPU` and `XAie_LoadElf`; compared header, all 8 program-header types and 13 section name/type entries with MLIR-AIE `core_0_2.elf` | RESEARCH PASS — SECOND FIXTURE FOUND; ZERO LOCAL PARSER RUN PENDING | `33c50e85cbff21dbbd31313684ac888c9f1d8556` | 8,436 bytes; Git blob SHA `58cd3d10e964f8bc29b0602c50fa01a6932b7652`; same six custom p_types and vendor section inventory as first fixture; host-only CDO test, no hardware acceptance |
| 2026-12-02 | Cross-linker evidence for vendor metadata | Inspected pinned MLIR-AIE and IREE AMD-AIE linker-script generators plus Vitis AIE section-listing example; report addendum in `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md` | PARTIAL — SECTION RETENTION CONTEXT CONFIRMED; SCHEMAS UNKNOWN | `5c5c8f37bf10143037e2100816da09d233576475` | Multiple linkers assign output-section homes to subsets of TCT/Chess metadata; no payload decoding or Phoenix firmware semantics established |
|---|---|---|---|---|---|
| 2026-12-02 | Pinned XAie ELF loader consumer trace | Inspected `Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf` `src/core/xaie_elfloader.c`; traced `PT_LOAD`, `PT_FILLSEGMENTS=0x70123463`, fallback skip branch and MLIR-AIE call sites | PARTIAL — XAie LOADER BEHAVIOR CONFIRMED; FIRMWARE UNKNOWN | `ca4b645543e24a1a3e0cb0a4f44502ffd286f32d` | Six fixture vendor p_types are skipped by this pinned XAie loader; not evidence they are ignored by Phoenix firmware or every consumer; preserve opaque |
| 2026-12-02 | Phoenix ELF program-header inventory | Decoded all 8 program headers from the pinned fixture; mapped six processor-specific payload ranges to sections; checked public LLVM-AIE ELF constants and generic ELF PT_LOPROC range | PARTIAL — STRUCTURE MAPPED, SEMANTICS UNRESOLVED | `a94ddc51db6b44a80d510de8b4579191eca7d9f0` | All six custom entries have zero vaddr/paddr/memsz/flags/align and nonzero file payloads; no AIE-specific p_type names found in inspected public header; retain opaque; no loader/hardware claim |
| 2026-12-01 | Planning docs | Created `PLAN.md` and initial `CHECKLIST.md` on `development` | DONE | `3131d3a`, `d433820` | Initial plan/checklist committed separately |
| 2026-12-01 | Policy alignment | Updated ADR, architecture, P0 test plan and roadmap | DONE | `1a988ef`, `8fe57a9`, `23a4c41`, `1356655` | Supersedes Python worker; requires NPU final classification |
| 2026-12-01 | Strict language-policy alignment | Updated architecture, ADR, roadmap, README, research and lab docs: no C++/Python production dependencies; XRT reference-only; direct Rust ioctl next | DONE | `63d4507`, `8b0b3f6`, `0d51192`, `9257942`, `3d6e6f0`, `22fd64f`, `e5d1314`, `c565094` | No language exception approved; compiler path remains blocked until Rust-only implementation is found |
| 2026-12-01 | Repository entry point | Updated README links and removed stale Python-worker architecture text | DONE | `307a565` | Links to the active plan/checklist |
| 2026-12-01 | Baseline review | Existing repository docs and scripts inspected on `development`; Claude Rust-only review read | PARTIAL | — | No NPU inference evidence; CI and local Cargo tests not run in this session |
| 2026-12-01 | PoC-0 source audit | XRT 2.21.75 headers/source, AMD XDNA SHIM 2.21.75, Linux v6.18.65 UAPI and RLX reference commit inspected; report: `docs/research/RUST-XRT-C-API-FEASIBILITY.md` | PARTIAL | `b748f51` | L0 no-go for current MLIR_AIE overlay; direct Rust ioctl L2 becomes next source-research priority; no hardware changes |
| 2026-12-01 | Phase 3 kernel handler/ABI map | Identified CachyOS source tag `cachyos-6.18.65-1`; relevant UAPI/amdxdna files have identical blob SHAs to upstream v6.18.65; created `docs/research/AMDXDNA-6.18.65-ABI-MAP.md` | DONE (source review) | `93d268b` | NPU1 is KMQ; heap must be mapped before context; ERT_START_NPU and syncobj sequence documented |
| 2026-12-01 | Phase 3 Rust metadata probe | Added `zero-npu-probe` workspace crate with sysfs-only default and opt-in single GET_INFO AIE metadata query | PARTIAL | `8144f6d`, `c2e4fd1`, `7f733ba` | Not compiled or run; no hardware ioctl issued |
| 2026-12-01 | Rust-only CI guard | Added source/dependency denylist script, zero-external-dependency `Cargo.lock`, and locked CI format/test/Clippy/shell checks | SCRIPT CHECKED; CI UNVERIFIED | `3ce9792`, `68c8d17`, `2dc0624`, `df80418`, `0dae4e8`, `6e23f2d` | Actual script passed `bash -n` and synthetic pass/fail tests for forbidden source and dependency names; Cargo itself and GitHub workflow remain unverified |
| 2026-12-01 | Classification contract | Changed `NpuModelRunner` output from arbitrary `Vec<u8>` to typed `ClassId`, so only final class ID crosses to CPU | IMPLEMENTED, NOT TESTED | `f52f20b`, `61fb6d4`, `bbcb0a1` | Rust tests not run; fail-closed test fixture updated to ClassId; reinforces NPU-side logits/confidence/rejection/argmax policy |
| 2026-12-01 | Commit status check | Queried combined status for the documentation commit and available commit-associated workflow runs | UNVERIFIED | `2f21dad` | No status contexts and no PR-associated runs returned; push-run result not established |
| 2026-12-01 | Local ZERO verification | User ran fmt, locked workspace tests, Clippy, Rust-only policy script, and sysfs-only probe on CachyOS | PASS | local checkout; HEAD to confirm | 8 tests passed; fmt passed after `cargo fmt --all`; Clippy and policy passed; probe identified `0000:14:00.1`, `1022:1502`, `amdxdna` |
| 2026-12-01 | P0-B / P3.5 metadata hardware query | User ran `cargo run -p zero-npu-probe -- --allow-transient-npu-resume` after explicit approval | PASS — metadata query only | local checkout; HEAD to confirm | One GET_INFO AIE metadata query returned 5 columns × 6 rows, 504-byte column size, AIE 1.1; core/memory/shim metadata recorded; no BO/HWCTX/EXEC_CMD; no inference |

| 2026-12-01 | Phase 4 workload manifest contract | Added `docs/specs/ARTIFACT-MANIFEST-v0.1.md` covering Phoenix target identity, separate tile ELF/overlay/ctrlcode/PDI products, runtime and tensor ABI, NPU-side final classification, integrity, provenance and unresolved fields | SPECIFIED — NOT IMPLEMENTED | `bca7962b39ec3f91e2d61671f8d694ff97235560` | Draft contract only; no parser, compiler output, hardware artifact or command submission |
| 2026-12-01 | Phoenix AIE2 format research and ELF reader prototype | Added `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`; pinned LLVM-AIE and MLIR-AIE/aie-codegen source revisions; added dependency-free `zero-aie-elf` reader and synthetic structural tests | RESEARCHED; CODE ADDED, LOCAL TESTS PENDING | pending follow-up docs commit | ELF identifiers source-confirmed; Phoenix binary fixture located but not imported; TXN firmware acceptance and CDO/PDI formats remain unresolved; no hardware operations |
| 2026-12-01 | Phoenix ELF fixture inspection | Retrieved pinned `core_0_2.elf` bytes via GitHub base64 endpoint and inspected ELF header, all 8 program headers and 13 section headers | FORMAT FIXTURE INSPECTED; RUST PARSER RUN PENDING | `71a94363e86a26b7aaf26bba96ce4ad9999a47af` (upstream Git blob) | 7,568 bytes; ELF32 LE, ET_EXEC, EM_AIE 0x108, flags 0x2, e_entry 0; not hardware accepted and not checked into ZERO |
| 2026-12-01 | ZERO CI with final handoff update | GitHub Actions run [#136](https://github.com/manivelx/zero/actions/runs/46695035350) for commit `e9589429a926336b13e5111a67073f54bca038dc` | PASS | `e9589429a926336b13e5111a67073f54bca038dc` | Rust-only policy, fmt, 13/13 workspace tests, Clippy and shell syntax all passed |
| 2026-12-01 | ZERO CI with fixture research handoff | GitHub Actions run [#135](https://github.com/manivelx/zero/actions/runs/46694873546) for commit `559f8405fea7b73baadcb0c117a757ce871fd59a` | PASS | `559f8405fea7b73baadcb0c117a757ce871fd59a` | Rust-only policy, fmt, 13/13 workspace tests, Clippy and shell syntax all passed |
| 2026-12-01 | ZERO CI with ELF inspector | GitHub Actions run [#133](https://github.com/manivelx/zero/actions/runs/46694554457) for commit `b0ca12157d8d4f2f767d9701372b72c5600aed4b` | PASS | `b0ca12157d8d4f2f767d9701372b72c5600aed4b` | Rust-only policy, fmt, workspace tests (13/13), Clippy with warnings denied and shell syntax passed; example compiled |
| 2026-12-01 | ZERO CI with ELF reader | GitHub Actions run [#127](https://github.com/manivelx/zero/actions/runs/46693998851) for commit `58a80885a487030f5ccf0cfa24cb4b9cbbcf5afb` | PASS | `58a80885a487030f5ccf0cfa24cb4b9cbbcf5afb` | Rust-only policy, fmt, workspace tests (13/13), Clippy with warnings denied and shell syntax all passed; 5 tests belong to `zero-aie-elf` |
| 2026-12-01 | Phoenix AIE2 binary-format research | Added `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`; pinned LLVM-AIE target identifiers and MLIR-AIE/aie-codegen TXN v0.1 source; located Phoenix NPU1 ELF fixture candidate | RESEARCH COMPLETE FOR READER SCOPE; CDO/PDI AND FIRMWARE GAPS OPEN | `c5c0326`, `126420c`, `6819186` | ELF candidate blob SHA `71a94363e86a26b7aaf26bba96ce4ad9999a47af` (7,568 bytes); bytes not yet imported; no third-party code copied |
| 2026-12-01 | Rust ELF32 reader prototype | Added dependency-free `zero-aie-elf` workspace crate with ELF32 LE table parsing, AIE2 identity validation and 5 synthetic tests | CODE ADDED; LOCAL TESTS PENDING | `dd01ead`, `b4fc7da`, `d21fa3c`, `2097b98` | No ELF writer, symbols/relocations, real Phoenix fixture test or firmware-loader claim |
| 2026-12-01 | Phase 3 pinned kernel-handler review | Fetched and inspected exact `gregkh/linux@v6.18.65` UAPI, context, GEM, AIE2 context/message, ERT and NPU1 descriptor sources; inspected AMD XDNA SHIM `2.21.75` host path; report: `docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md` | CONDITIONAL GO FOR RESEARCH; HARDWARE SUBMISSION BLOCKED | pending documentation commit | Heap/mmap ordering, 32 KiB BO alignment, PDI BO type, CU config, ERT_START_NPU, 4095 arg limit, syncobj timeline and SHIM ABI mismatch documented; no BO/HWCTX/CU/EXEC_CMD issued |

| 2026-12-02 | Phoenix TXN read-only parser | Added dependency-free `zero-aie-txn` crate, five source-backed record variants, strict bounded framing, ten synthetic positive/negative tests and uniquely named `inspect-txn` example; added workspace/lock entries | LOCAL TESTS PASS; FORMAT RERUN PENDING | `f02a970ca5ee42f5136ac14d65d455f22c033507` | Owner fixture run: 112/112 records, 4,208/4,208 bytes, expected histogram. 32 workspace tests, Clippy, Rust-only policy and shell syntax pass. Rustfmt differences were corrected; rerun pending. CI not yet confirmed; no firmware validation or hardware action. |

## Blockers and decisions

| ID | Status | Blocker / decision | Next action |
|---|---|---|---|
| B-001 | CLOSED FOR CURRENT ARTIFACT | XRT C API has no matching C entry points for the current `register_xclbin + hw_context + kernel(MLIR_AIE)` flow; XRT's C++ runtime is not approved | L0 is not a production option under current policy; XRT remains source reference only |
| B-002 | HIGH — RESEARCHED, UNRESOLVED | No complete strict-Rust Phoenix AIE2 artifact compiler identified. Candidate assessment: `docs/research/RUST-ONLY-AIE-ARTIFACT-RESEARCH.md`. RLX's Rust MLIR emitter still requires C++ aiecc/Peano; xdna-emu is an emulator with C++ FFI build dependency; hipfire's raw ISA emitter is AIE2P-only | Work from the v0.1 manifest contract; identify authoritative ELF/CDO/TXN/PDI formats and golden fixtures, then begin offline Rust ELF32 parsing and AIE2 instruction-encoding feasibility |
| B-003 | RESOLVED FOR CURRENT HOST | User confirmed running/installed 6.18.66-1-cachyos-lts, module vermagic matches, and all eight relevant CachyOS cachyos-6.18.66-1 source files match upstream v6.18.66 blob SHAs | Revalidate when the host kernel package changes |
| B-004 | OPEN | Full NPU-resident confidence/rejection/argmax composition is unproven | Complete Phase 5 operator proofs |
| B-005 | HIGH RISK | RLX direct Rust ioctl path reports Phoenix commands accepted but never completed; its ABI is based on kernel 7.0, unlike ZERO's 6.18.66 | Keep as a risk signal only; do not port its newer ABI or attempt command submission before the artifact gate and separate approval |
| B-006 | OPEN | Local Rust tests/Clippy/format/policy checks now pass; full tracked-source/dependency inventory and push-triggered GitHub CI result remain unverified | Complete source/dependency inventory and inspect the actual GitHub Actions run for the pushed branch |
| B-007 | HIGH — RESEARCHED, UNRESOLVED | No complete Rust-only Phoenix AIE2 compiler/assembler found; partial candidates and their hard policy/target blockers are documented in `docs/research/RUST-ONLY-AIE-ARTIFACT-RESEARCH.md` | Define a minimal ZERO-owned Rust-only Phoenix AIE2 artifact pipeline and prove each binary-format/codegen layer offline |

## Current handoff — 2026-12-01

- **Branch:** development
- **Last user-confirmed local checkout:** `5ed4e4d7d008663e53465860232151ac31a461ff` (user pulled at 2026-12-01 16:29 UTC); all subsequent research, parser and documentation commits require another pull
- **Last CI-verified branch state before this checklist refresh:** `e9589429a926336b13e5111a67073f54bca038dc`; run #136 passed. The current checklist refresh is documentation-only; pull latest `development` before local work
- **Kernel:** running and installed 6.18.66-1-cachyos-lts; module vermagic matches; XDNA driver bound to 0000:14:00.1
- **Source:** CachyOS cachyos-6.18.66-1 tag exactly matches upstream v6.18.66 for all eight audited UAPI/driver files
- **Kernel delta:** amdxdna_gem.c mmap/HMM lifecycle and aie2_ctx.c scheduler-pool implementation changed; ioctl UAPI, context submit path, AIE2 message/PDI path, ERT definitions, NPU1 descriptor and PCI driver are byte-identical
- **Compiler research:** no complete strict-Rust Phoenix AIE2 compiler identified; RLX, xdna-emu and hipfire candidates fail policy or target requirements in different ways. Binary-format follow-up: `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`; no CDO/PDI emitter or firmware-validated ctrlcode
- **CI:** GitHub Actions run [#136](https://github.com/manivelx/zero/actions/runs/46695035350) passed on commit `e958942`; all configured steps green
- **Earlier user-local checks:** 8/8 original Rust tests, Clippy with warnings denied, Rust-only policy script, shell syntax and formatting passed. New parser/inspector verification is from CI only; user-local run remains pending
- **Hardware evidence:** one explicitly approved metadata-only GET_INFO query returned 5×6 AIE metadata, AIE 1.1; no BO/HWCTX/CU/EXEC_CMD or inference
- **Next exact action:** pull latest `development`; download the pinned Phoenix ELF fixture into `~/Downloads/zero-npu-lab/`, record `sha256sum`, then run `cargo run -p zero-aie-elf --example inspect -- <fixture-path>` and compare the Rust parser output with the recorded header. The ELF reader is a structural prototype; writer, CDO/PDI parser and firmware-compatible ctrlcode remain blocked. Do not add a C++/Python compiler dependency, create a BO/context or submit a command.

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


## 2026-12-02 ELF reader review addendum

The source review identified and addressed these parser-scope issues:
- Preserve the ELF32 program-header physical address field (p_paddr) rather than dropping it.
- Keep generic AIE2 identity validation separate from stricter Phoenix per-core ET_EXEC validation; ET_REL remains structurally parseable.
- Interpret sh_link only for standard symbol and relocation section types. Unknown/vendor section types and their sh_link values are preserved without imposing generic semantics.
- Extend tests for ET_REL versus ET_EXEC validation, unknown vendor section preservation, and known symbol-table link validation.
- Extend the inspection example to report program-header details and use the explicit ET_EXEC validation path.

Extended ELF numbering remains explicitly unsupported and must be reported as such; it is not silently parsed. No symbol/relocation interpretation, writer, CDO/PDI/TXN parser, firmware acceptance, or hardware execution is claimed.

Structural fixture and symbol-table verification are complete locally: 22 workspace tests passed and the 38 decoded Phoenix symbols match `readelf -sW`. A rustfmt-only failure was found and fixed in commits `b8b66c52cc99d9491cf499ee3a43d2ea8a391e9a` and `5a720d3f90dca3fe4bb28278b391617b0b528708`; the fresh `cargo fmt --check` remains pending.


**Formatting follow-up:** CI run #138 caught rustfmt-only differences in the inspector and new tests; these were corrected in commit `93879976fe45671755897873bae80254ab584349`. The follow-up CI result is pending.


## 2026-12-02 Phase 4 local fixture verification and vendor metadata research

**Owner-confirmed local verification**
- Branch: `development`; HEAD at verification: `f1124838f71b8a3983f926727ea98463c2d4e146`; working tree reported clean.
- Pinned fixture downloaded to `~/Downloads/zero-npu-lab/core_0_2.elf`; file size 7,568 bytes.
- SHA-256: `e3fbef981102068a4f2af43ffb5e984abda9350bc4d023c3b6fd7192203e8e66`.
- Inspector command: `cargo run -p zero-aie-elf --example inspect -- ~/Downloads/zero-npu-lab/core_0_2.elf`.
- Result: structural ELF32/AIE2 checks PASS; 8 program headers and 13 section headers parsed; firmware-loader acceptance explicitly NOT TESTED.
- Local `cargo fmt --all -- --check`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `bash scripts/check-rust-only-policy.sh` and all `bash -n scripts/*.sh` checks passed; 16 unit tests passed, 0 failed.
- CI run #139 passed configured checks for code commit `93879976fe45671755897873bae80254ab584349`. The verification HEAD `f1124838f71b8a3983f926727ea98463c2d4e146` adds only a documentation note after that tested code commit.

**Phase 4.10 research update**
- Vendor sections are inventoried in `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`. Upstream MLIR-AIE and Vitis sources provide partial context for TCT memory tables and Chess-oriented metadata, but do not define all Phoenix section schemas or vendor program-header types.
- ELF32 symbol-table layout is source-defined by the generic ELF ABI; actual Phoenix symbol entries have not yet been decoded by ZERO.
- No writer, relocation applier, CDO/PDI/TXN parser, firmware-loader acceptance or NPU execution is claimed.

**Next exact action:** extend `zero-aie-elf` to expose complete section-header metadata and implement bounded, read-only ELF32 symbol-table inspection. Keep custom vendor sections/program headers opaque until a pinned producer/consumer schema and golden bytes are found.


## 2026-12-02 ELF32 symbol-table inspector implementation

- Added a bounded, read-only ELF32 `.symtab`/`.dynsym` decoder to `crates/zero-aie-elf/src/lib.rs`.
- Added complete section-header output and symbol-table output to `crates/zero-aie-elf/examples/inspect.rs`.
- Added synthetic coverage for valid symbols, invalid entry size, out-of-range string offset, invalid/extended section indexes, local/global boundary, invalid table-size divisibility, invalid `sh_info` and missing string-table terminator.
- Unknown symbol binding/type values remain preserved; symbol values are not resolved and no relocation or loader behavior is implemented.
- Current code commits: symbol decoder `86bd526dfeb686207d39a187b14f50c0767c2b13`, inspector `1a6a344fc2707d38fd9d5da1c5e5cbe7efb6b43a`, fixture byte-string correction `2e55ceae29c670e915309b70d26685339113d575`, additional malformed-table tests `02ceffbc162a0a772958316e17292745fcb92bdb`.
- Verification: **PENDING**. The environment used for repository editing does not have Rust/rustfmt installed, and the latest commit has no reported status entries from the available GitHub status endpoint. Do not claim the new code compiles until local tests or CI confirm it.

**Next exact action:** owner pulls `development`, runs format/tests/Clippy/policy checks, then reruns the inspector on the pinned Phoenix ELF to verify actual `.symtab` metadata and decoded symbols. No hardware operations.


## 2026-12-02 owner verification of Phoenix ELF32 symbol decoding

- Owner pulled commit `cc9144417e9dac2d917116ed8d129e04656544fa`; pre-pull working tree was clean.
- `cargo test --workspace --locked`: PASS, 22 total tests (14 ELF parser, 4 NPU contract, 4 probe), 0 failures.
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: PASS.
- Rust-only source/dependency policy: PASS.
- All `bash -n scripts/*.sh` checks: PASS.
- `cargo fmt --all -- --check`: initially failed on rustfmt-only diffs in the inspector and ELF parser tests. Corrective commits: `b8b66c52cc99d9491cf499ee3a43d2ea8a391e9a` and `5a720d3f90dca3fe4bb28278b391617b0b528708`. Re-run format check after pulling current HEAD.
- Phoenix `.symtab`: 38 entries; section index 3; `.strtab` index 2; `sh_link=2`; `sh_info=20`; `sh_entsize=16`.
- `readelf -SW` and ZERO agree on all 13 section headers and vendor section types.
- `readelf -sW` and ZERO agree on all 38 symbol entries.
- This is structural/parser validation only; no firmware acceptance, NPU command submission or inference is claimed.


## 2026-12-02 current handoff — Phase 4

- **Branch:** development
- **Latest documented code HEAD at owner verification:** `4a49ec850d13db3e469fd14d4c33f4f3dc4c2766`
- **Owner-confirmed formatting:** `cargo fmt --all -- --check` passed with no output after pulling that commit.
- **Latest research/documentation commit:** this handoff follows the Phoenix program-header inventory documentation commit; pull latest `development` before further local work.
- **ELF evidence:** 22 workspace tests, Clippy, Rust-only policy, shell syntax and 38-symbol/readelf comparison were owner-confirmed on the earlier symbol-inspector baseline. The format-only commit was checked with rustfmt; the full test suite was not rerun on that formatting-only commit.
- **Program headers:** 2 PT_LOAD + 6 processor-specific opaque entries. Payload ranges map to `.tctmemstrtab`, `.tctmemtab`, `.stackinfo`, `.rtstab`, `.eoltab` and `.chesstypeannotationtab`. Numeric semantics and loader consumer remain unknown.
- **CI:** no confirmed CI result for the latest symbol-inspector commits.
- **Hardware:** no NPU command submission, inference or firmware-loader acceptance.
- **Next action:** identify whether any separate tool/runtime consumer reads the six custom sections, and obtain a second pinned Phoenix ELF fixture to compare segment/section patterns. The pinned XAie loader ignores the six custom p_types, but firmware behavior remains unproven. Keep all vendor records opaque.


## 2026-12-02 cross-linker research handoff

- User confirmed local `development` pull at `c46208664dbe94b12fab158b8fa57c872e3c90ed`; `git status --short` was empty.
- Added source-backed context from pinned MLIR-AIE and IREE AMD-AIE linker-script generators: several TCT/Chess metadata sections are explicitly given output-section homes. This is not a binary schema or runtime-load proof.
- Vitis AIE simulation documentation shows analogous metadata sections without `SHF_ALLOC` in an AIE example; it is not a Phoenix fixture.
- The pinned XAie loader still only establishes that its own host-side implementation skips the six custom program-header types. Phoenix firmware and other consumer behavior remain unproven.
- Documentation commit: `5c5c8f37bf10143037e2100816da09d233576475`; local checkout has not yet pulled it. No code changed, no CI result confirmed, and no hardware operations performed.
- **Next exact action:** locate and byte-verify a second independently pinned Phoenix/NPU1 core ELF, then compare its section/program-header inventory with `core_0_2.elf`. Keep vendor payloads opaque.


## 2026-12-02 second Phoenix ELF fixture handoff

- **Research report commit:** `33c50e85cbff21dbbd31313684ac888c9f1d8556`.
- **Second fixture:** `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`, `runtime/src/iree-amd-aie/aie_runtime/test/pi.elf`, 8,436 bytes, Git blob SHA `58cd3d10e964f8bc29b0602c50fa01a6932b7652`.
- **Independent target evidence:** adjacent IREE host-only test configures `AMDAIEDevice::npu1_4col` and `XAIE_DEV_GEN_AIE2IPU`, loads tile (0,2) through `XAie_LoadElf`, and checks CDO output. It is not a physical NPU test.
- **Cross-fixture result:** both pinned files are ELF32 LE ET_EXEC / EM_AIE / AIE2 flags; each has 8 program headers and 13 sections. Their program-header type sequences and section name/type sequences match exactly; their payload sizes and bytes differ.
- **Code changes:** none. No ZERO source or third-party binary was added.
- **Testing still required:** owner must run the existing ZERO ELF inspector against the second fixture and compare its output with the raw-byte inventory in the research report. No Rust compiler is available in the repository-editing environment, so this host test is the next stop point.
- **Remaining research:** firmware/driver consumer semantics, vendor metadata payload schemas, and Phoenix CDO/PDI/TXN/ctrlcode golden fixtures. Hardware command submission remains blocked and unauthorized.


## 2026-12-02 second fixture loader trace handoff

- **Research report commit:** `14e0c4eecece2b7ecc7b507df85830d3e89ab4d3`.
- **IREE parent pin:** `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- **Exact aie-rt submodule pin:** `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323`; loader source blob `f680dfe48a999aa2853a33bfc9ad7d091696c638`.
- **Loader result:** IREE's pinned `XAie_LoadElf` path reads the ELF and calls `_XAie_LoadElfFromMem`, whose only program-header dispatch is `PT_LOAD`. The six custom p_types are not processed by this loader. This differs from the aie-codegen implementation, which additionally handles `PT_FILLSEGMENTS`.
- **Research conclusion:** both independent Phoenix AIE2 fixtures and two pinned host-side XAie loader implementations now agree on the non-load treatment of the six custom program-header types. This does not prove Phoenix firmware behavior or that other consumers ignore vendor sections.
- **Code changes / tests:** no ZERO code changed; no local Rust test run yet against the second fixture. No hardware commands or inference.
- **Next exact action:** owner runs the existing Rust ELF inspector against both pinned fixture files and compares the 8 program headers / 13 section headers with the research report. Further source research should target firmware/driver consumers and CDO/PDI/TXN schemas.


## 2026-12-02 owner verification — second Phoenix ELF inspector

- **Branch / verified base HEAD:** `development` at `dbf040b60700d00f2a77e149f73d685d09fb533d`; user supplied a successful fast-forward pull and an empty pre-pull `git status --short`.
- **Working tree:** pre-pull status was clean; post-update status has not been re-read from the user's machine.
- **CI:** GitHub Actions runs #165, #166, #167 and #168 all completed successfully; run #168 tested documentation commit `dbf040b60700d00f2a77e149f73d685d09fb533d`.
- **Second fixture identity:** downloaded from the pinned IREE AMD-AIE source commit; `stat` returned 8,436 bytes and `git hash-object` returned the expected blob SHA `58cd3d10e964f8bc29b0602c50fa01a6932b7652`.
- **Inspector commands:** owner ran `cargo run -p zero-aie-elf --example inspect -- ~/Downloads/zero-npu-lab/core_0_2.elf` and the equivalent command for `pi.elf`.
- **First fixture result:** ELF32 little-endian, ET_EXEC, EM_AIE `0x0108`, AIE2 flags `0x00000002`, 8 program headers, 13 sections, 38 symbols; structural checks PASS.
- **Second fixture result:** same ELF identity and structural counts; 42 symbols; structural checks PASS. The output agrees with the independently decoded 8-header / 13-section inventory in the Phoenix research report.
- **Resulting confidence:** ZERO's existing inspector successfully parses both independent real Phoenix/NPU1 per-core fixtures and retains the custom program-header types/vendor section records as opaque metadata.
- **Evidence boundary:** both inspector outputs explicitly say `Firmware-loader acceptance: NOT TESTED`. This proves neither Phoenix firmware acceptance nor CDO/PDI/TXN/ctrlcode validity, command submission or inference.
- **Code changed:** none in this verification step. This is an owner-run structural fixture test.
- **Blockers:** complete strict Rust-only AIE2 compiler/emitter remains unavailable; vendor payload schemas and Phoenix firmware/driver consumer behavior remain unresolved.
- **Next exact action:** continue a source-pinned offline CDO/TXN/PDI format investigation, with byte fixtures and consumer tracing. Keep custom ELF metadata opaque; no NPU command operation is authorized by this verification.


## 2026-12-02 pinned Phoenix TXN reference research

- **AMD Linux contract:** the pinned Linux `amdxdna` documentation describes a workload as two separate outputs: (1) XDNA array overlay containing stream-switch configuration plus compute-tile ELF, and (2) ERT `ctrlcode`, a sequence of `XAie_TxnOpcode` operations executed by ERT on the NPU microcontroller. The documentation does not define a complete binary opcode schema in that file.
- **Version-pinned opcode/header sources:** MLIR-AIE `04e049f3e6e60fb77b9fe3a759e9315bab105610` `include/aie/Runtime/TxnEncoding.h` (blob SHA `81666e46aa78dc983409535a6ba38cb7301bc84f`, Apache-2.0 WITH LLVM-exception) explicitly states its enum agrees with its pinned `third_party/aie-codegen` `xaie_txn.h`. The exact submodule pin is `Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`; `src/common/xaie_txn.h` blob SHA `d4fc29a887576ab3eb9245bd8e4a5e65114d8914` (MIT).
- **Opcode assignments cross-check:** WRITE 0, BLOCKWRITE 1, BLOCKSET 2, MASKWRITE 3, MASKPOLL 4, NOOP 5, PREEMPT 6, MASKPOLL_BUSY 7, LOADPDI 8, LOAD_PM_START 9, CREATE_SCRATCHPAD 10, UPDATE_STATE_TABLE 11, UPDATE_REG 12, UPDATE_SCRATCH 13, CONFIG_SHIMDMA_BD 14, CONFIG_SHIMDMA_DMABUF_BD 15; custom opcode range begins at 128 (TCT 128, DDR_PATCH 129, READ_REGS 130, RECORD_TIMER 131, MERGE_SYNC 132, NEXT 133); internal LOAD_PM_END is 200. Assignments match between the two exact pinned sources.
- **Phoenix header defaults/packing:** `TxnDeviceInfo` defaults major 0, minor 1, devGen 3 (Phoenix/Hawk Point), numRows 6, numCols 5, numMemTileRows 1. The four 32-bit words are `(numRows<<24)|(devGen<<16)|(minor<<8)|major`, `(numMemTileRows<<8)|numCols`, operation count and total byte size. Derived Phoenix words 0 and 1 are `0x06030100` and `0x00000105`. This agrees with earlier documented default header values; it is a source-derived encoding, not a captured firmware-accepted binary.
- **Selected record layouts exposed by the same pinned header:** WRITE32 is 6 words / 24 bytes; MASKWRITE32 and MASKPOLL32 are 7 words / 28 bytes; TCT sync is 4 words / 16 bytes; LOADPDI is 4 words / 16 bytes; PREEMPT is one word; BLOCKWRITE has a 4-word header plus variable payload; DDR_PATCH is 12 words / 48 bytes. These layouts are only recorded as source-derived research. ZERO has not implemented a TXN decoder or writer and must not assume these are the only opcodes in a valid stream.
- **Independent consumer boundary:** IREE AMD-AIE at `fddfec1be6ceefbdb890079d957947dfa1fe0848`, `AMDAIEConvertDeviceToControlPackets.cpp` blob `a678710ce386e1847aa16a9640e284ee24961143`, converts only WRITE, BLOCKWRITE and MASKWRITE in that specific control-packet conversion pass; it rejects other opcodes there. That pass is a deliberately narrow lowering target, not a complete firmware TXN parser.
- **Decision:** continue source and fixture research before implementing a parser. The TXN stream's record count/size fields, per-op framing variants, extended opcodes, endianness, record-specific reserved/padding semantics, PDI address references, alignment and malformed-stream behavior must be reconciled against the exact target runtime/firmware revision and preferably captured golden bytes. Do not infer a fully valid stream from the header default alone.
- **No code or binary fixture changes:** no ZERO production code was changed; no external C/C++/Python dependency was introduced; no third-party binaries were copied to ZERO. No hardware command, firmware loading or inference was attempted.



## 2026-12-02 runtime loader and executable-container research

- **Pinned IREE aie-rt ELF loader:** Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323, driver/src/core/xaie_elfloader.c, blob f680dfe48a999aa2853a33bfc9ad7d091696c638. The source loops over e_phnum, derives each header pointer as ElfMem + sizeof(*Ehdr) + phnum * sizeof(*Phdr), and dispatches only when p_type == PT_LOAD. It does not use e_phoff or e_phentsize in that loop. This is an implementation-specific assumption, not general ELF semantics.
- **Compatibility with inspected fixtures:** both Phoenix fixtures have e_phoff = 0x34 (52-byte ELF32 header) and standard 32-byte program-header entries, so their observed layout matches the pinned loader's fixed-offset assumption. The ZERO parser must remain standards-based and must not adopt this legacy loader limitation.
- **Loader behavior boundary:** the exact pinned IREE dependency uses this loader when its host test calls XAie_LoadElf. The only tile-memory dispatch is for PT_LOAD; custom program headers are skipped by this function. This remains host-loader evidence, not a statement about Phoenix firmware or other loader versions.
- **IREE executable container:** pinned iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848, runtime/src/iree-amd-aie/schemas/pdi_executable_def.fbs, blob 6d6b787c0914ba19ffe8c9395d9f72b72672c097, defines FlatBuffer file identifier PDIR and extension .pdir. It stores PDI strings, entry-point maps, LX6 assembly-instruction runlists, device reconfiguration control-packet runlists and host patch runlists.
- **Important container distinction:** the schema's patch-runlist comments define triples (offset, arg_idx, arg_plus) used by the AMD XDNA HAL to patch a 48-bit shim-DMA address. The schema explicitly keeps transaction-format knowledge in the compiler; the HAL applies patches without parsing the instruction stream. Therefore IREE .pdir is a runtime executable container, not the raw PDI, not raw ctrlcode/TXN, and not a tile ELF.
- **Artifact search result:** a public compile-only Phoenix npu1 evidence log reports CDO/ELF/XCLBIN/PDI sizes and SHA-256 values, but the actual generated .bin, .elf, .xclbin and .pdi files are not checked into that pinned repository tree. They are not a downloadable golden binary fixture. No hash-only manifest entry is treated as bytes.
- **Decision:** keep ELF, raw CDO/overlay, raw PDI, ERT ctrlcode/TXN and IREE .pdir as separate types. Do not implement a TXN parser/writer or infer firmware acceptance until a byte-available Phoenix/NPU1 ctrlcode fixture is found and matched to a versioned producer/consumer. No production code changes or hardware operations.




## 2026-12-02 IREE NPU1 overlay packaging trace and golden-artifact search

- **Pinned source:** nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848, `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`, blob `5bea25e0ec8562d100e190c603784ed822dd41b6`.
- **Target selection:** source maps `npu1` to `target_aie_ml` and AIE architecture version 20; `npu4` maps to a separate `target_aie2p` path. This supports using the pinned IREE build path as NPU1 compiler-side research, not as proof about firmware.
- **Normal overlay packaging:** the generated BIF lists CDO files in a fixed order: `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`. The source explicitly says ordering is critical.
- **Control-packet packaging mode:** when enabled, the BIF references only `aie_cdo_switches.bin`; the CDO path comment says all other binaries are skipped because reconfiguration is carried as control packets. The compiler separately emits the control-packet instruction stream and sequence files through its `generateControlPackets` path.
- **PDI/XCLBIN stage:** after ELF and CDO generation, the same pipeline calls PDI and XCLBIN generation. These are packaging outputs, not the same byte format as tile ELF or raw transaction/control-packet data.
- **Search completion:** the Phoenix compile-only evidence repository has no release binary assets; inspected GitHub Actions runs #46366574658, #45124121726, #43816536420, #42572693108, #40279323457 and #34012707263 report zero downloadable workflow artifacts. The pinned IREE tree contains only the existing `pi.elf` among raw .pdi/.pdir/.cdo/.bin/.txn/.elf candidates. No Phoenix ctrlcode/transaction or raw CDO/PDI golden fixture was found in those distribution channels.
- **Next exact task:** find a public, pinned Phoenix/NPU1 producer repository or owner-supplied output containing the actual raw `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`, `design.pdi` or ERT ctrlcode bytes. Obtain hashes and target/compiler provenance; no implementation until the record format and consumer path are grounded.
- **No implementation or hardware change:** ZERO production code remains untouched; no binary added; no hardware operation or inference.




## 2026-12-02 byte-available Phoenix NPU1 instruction artifact discovered

- **Independent producer repository:** `MirakSalama/phoenix-xdna1-runtime@bf71e2bf237920f4c17167c4478fbb56c73f65f7` (commit message `Release Phoenix XDNA 1 0.5.0`, 2026-11-23). Public repository contains actual generated binary bytes, unlike the previously examined compile-only evidence log.
- **Artifact:** `runtime/programs/bonsai-q1-3072x5120.bin`, 4,208 bytes, Git blob SHA `7226dcb19fd67b723780a17b7acb6d1730d3872f`; its adjacent pinned `runtime/programs/source/provenance.json` records SHA-256 `86408450a3c80307a73a690f89a048eeab20761e7e6217df6f0839d4edfc1925`.
- **Producer provenance recorded by that project:** variant `paired16`; target `NPU1 (XDNA 1, Ryzen 5 8645HS)`; 16 cores; shape 3072x5120; MLIR-AIE 1.4.3; LLVM AIE `22.0.0.2026090701+3e93bf7b`. The exact source tree includes `bonsai_q1.py`, `bonsai_q1.cc`, `bonsai_q1_vec.cc`, and `build-programs.ps1`, with SHA-256 values recorded in provenance.
- **Producer path:** `bonsai_q1.py` sets `aie.iron` current device to `NPU1()`, compiles `Program(...).resolve_program()`, and copies the compiler-returned `instructions` bytes to `bonsai-q1-3072x5120.bin`. This is a real compiler-produced NPU1 instruction artifact.
- **Consumer path:** `runtime/src/ggml-phoenix.cpp` reads the file, verifies 4-byte alignment, places it in a cacheable XRT BO, syncs it to the device, and passes the BO and byte length as kernel arguments 1 and 2. `runtime/src/phoenix_matvec.cpp` does the same for the Q1 kernel, with XRT execution. The repository's README describes XDNA 1 operation on a Ryzen 5 8645HS.
- **Release identity:** v0.5.0 release asset `Phoenix-XDNA1-0.5.0.zip`, 253,069 bytes, release SHA-256 `9aa3af6a78e7684db4ee6bd36d94e126e1cfa6323bcb22fe1f1d4702a3cc6b31`; binary is also a direct Git blob at the immutable commit above.
- **Classification caution:** this artifact is proven by its source to be an IRON/MLIR-AIE compiler-produced NPU1 instruction stream passed to XRT. The project does not call this file `ctrlcode` or explicitly state that the file is a raw generic `XAie_TxnOpcode` stream. It must therefore be labelled an **NPU1 instruction-stream fixture candidate**, not yet a validated generic ctrlcode/TXN golden fixture.
- **Independent validation status:** the project-provided provenance gives the expected SHA-256 and the Git tree proves the byte object exists, but ZERO has not yet downloaded the bytes or run its own hash/byte inspection. The project's performance and hardware-test claims are third-party claims, not independently reproduced by ZERO.
- **Owner result 2026-12-02:** download, SHA-256, Git blob SHA, first 128 bytes and first four words are now verified locally. The header matches the pinned TXN encoder exactly; the first BLOCKWRITE at offset `0x10` and DDR_PATCH at `0x40` match source-defined records. The full 112-operation walk remains unverified; see the latest handoff below.


## 2026-12-02 owner byte verification — Phoenix NPU1 instruction/TXN candidate

- **Branch pull:** owner fast-forwarded `development` from `dbf040b` to `63338b1` before downloading the fixture.
- **Artifact:** `MirakSalama/phoenix-xdna1-runtime@bf71e2bf237920f4c17167c4478fbb56c73f65f7/runtime/programs/bonsai-q1-3072x5120.bin`.
- **Identity:** 4,208 bytes; SHA-256 `86408450a3c80307a73a690f89a048eeab20761e7e6217df6f0839d4edfc1925`; Git blob SHA-1 `7226dcb19fd67b723780a17b7acb6d1730d3872f`. Both hashes match the pinned upstream artifact.
- **Header:** little-endian words `06030100 00000104 00000070 00001070`; decodes to Phoenix devGen 3, TXN v0.1, 6 rows, 1 memory row, 4 columns, 112 operations and 4,208 bytes. The four-column value is an artifact target/partition property; do not replace the pinned encoder's five-column default or infer full physical topology from it.
- **First records:** BLOCKWRITE opcode 1 at `0x10`, 48-byte record, address `0x1d000`, 8 payload words; DDR_PATCH opcode `0x81` at `0x40`, 48-byte / 12-word record. Both match the pinned MLIR-AIE `TxnEncoding.h` append routines.
- **Interpretation:** byte-confirmed NPU1 TXN-format fixture candidate, stronger than header-only evidence. It is not yet a fully walked 112-operation stream, a firmware-accepted ctrlcode golden fixture, or proof of execution by ZERO.
- **Owner diagnostic walk 2026-12-02:** one-off read-only Python diagnostic walked all 112 declared records to exactly 4,208/4,208 bytes. Histogram: WRITE 32, BLOCKWRITE 32, MASKWRITE 8, TCT 8, DDR_PATCH 32; no unknown opcode, truncation or size/bounds error. This is source-framed diagnostic evidence, not a Rust parser or semantic/firmware validation. See section 10.17 of `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`.
- **No production code or binary added:** no Rust source changes, no third-party binary copied into ZERO, no C/C++/Python dependency, and no hardware operation/inference.
- **CI:** commit `63338b1` had no status check at the time of the prior query; the new documentation commit's CI must be checked separately.


- **Updated next step after owner walk:** implement a bounded Rust-only read-only decoder for only the observed WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH encodings. Reject unsupported opcodes and ambiguous fields; validate exact header count/size, record boundaries, and source-grounded reserved fields. The real 4,208-byte fixture still needs to be available to the Rust test environment before claiming Rust-parser fixture validation. No hardware test is required or authorized for this step.



## 2026-12-02 — Phoenix TXN reader verification closed

- **Branch / code under test:** `development`, TXN reader at `668119e03159f9f3e792a5ee30c10fba0814c504`; owner pulled the commit successfully.
- **Formatting:** `cargo fmt --all -- --check` PASS.
- **Real fixture:** `cargo run -p zero-aie-txn --example inspect-txn -- ~/Downloads/zero-npu-lab/bonsai-q1-3072x5120.bin` PASS; 112/112 operations, exact 4,208/4,208-byte EOF, histogram WRITE 32 / BLOCKWRITE 32 / MASKWRITE 8 / TCT 8 / DDR_PATCH 32.
- **Earlier owner suite:** workspace tests 32/32, Clippy (`-D warnings`), Rust-only policy and all shell `bash -n` checks PASS.
- **Evidence boundary:** structural subset only; no semantic/firmware acceptance, hardware command, BO/HWCTX, firmware load, dispatch or inference.
- **CI:** GitHub combined status query for `668119e` returned no status entries; CI remains unconfirmed.
- **Stage:** bounded read-only TXN v0.1 parser closed. Next research task is the unresolved NPU1 overlay CDO/PDI/container producer-to-kernel-consumer contract and byte-fixture discovery. No parser implementation until immutable byte fixtures and source-grounded schemas are available.


## 2026-12-02 — PDI consumer source trace (research only)

- Pinned CachyOS kernel tag `cachyos-6.18.66-1`; recorded UAPI and three AIE2 driver source blob identities in `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md` §10.20.
- Confirmed the AIE2 CU-config UAPI carries a device BO handle plus CU function; kernel resolves the BO, requires `AMDXDNA_BO_DEV`, packs its device address into a firmware `MSG_OP_CONFIG_CU` request, and does not parse PDI bytes in this host path.
- This narrows the consumer boundary only. PDI byte grammar, firmware validation, signature/authentication and actual acceptance remain unknown. No BO/context/config ioctl or hardware action was performed.
- Next: trace exact pinned NPU1 BIF/Bootgen producer inputs and locate a byte-available PDI with matching metadata before any parser implementation.


## 2026-12-02 — NPU1 PDI producer trace and fixture search

- Pinned IREE NPU1 `XCLBinGen.cpp`: source-traced BIF identity (`id_code 0x14ca8093`, extended ID `0x01`, AIE image ID `0x1c000000`), exact normal CDO input order, control-packet variant, Bootgen `-arch versal` invocation, `design.pdi` output and AIE partition metadata/XCLBIN packaging.
- Pinned Xilinx Bootgen Versal headers and CDO sources. Header tables are variable/security-capable structures; no fixed-offset generic parser accepted. CDO stream and outer PDI container remain separate formats.
- Confirmed current Bootgen packaging chain is mixed C/C++, uses OpenSSL/Threads; vendor chain is reference-only and not approved for ZERO's Rust-only production chain.
- Public Phoenix candidate `midhatn/phoenix-npu-pqc@54db01cd4d9b7eef1673ae2cc9040942f172f408`: tree contains no `.pdi`/`.xclbin`; releases have no binary assets. Hash/size-only PDI reports are explicitly self-reported/unverified and are not fixtures.
- Excluded `warpfront/hipfire` PDI implementation as wrong target: its `peacemaker-npu` crate is explicitly AIE2P/XDNA2/Strix Halo, not Phoenix NPU1.
- **Decision:** no PDI parser/writer until actual Phoenix/NPU1 PDI bytes and matching producer/partition provenance are available. No hardware actions performed.
- **Next owner input/test gate:** acquire a real PDI (or XCLBIN from which exact PDI can be extracted) plus source hash, extracted PDI hash, matching BIF and partition metadata; run read-only SHA-256/size/hex inspection only. Do not configure a CU or submit commands.

- Additional public PDI candidate checked: `joshmorgan1000/xdna-npu@6483d0a80c11fd0bdde10399f3561b22cd8abd78`, `kernels/dense_bf16_f32/main.pdi` (70,560 bytes, blob `945c93fe213eb3e542044b42ce1fbb2acae248d0`). Its source explicitly targets NPU2/Strix, so excluded as Phoenix fixture. Header confirms generic Versal PDI framing only; no ZERO code copied.

## Phoenix / NPU1 external compiler research — owner evidence update (2026-12-02)

Status: **PARTIAL — IREE build tree and Peano tool inventory verified; backend and harness preflight pending.**

Owner-side evidence:
- Correct cached IREE source path recovered from CMakeCache.txt and validated by the presence of CMakeLists.txt.
- CMake configure/generate succeeded with `IREE_BUILD_PYTHON_BINDINGS=OFF`.
- Cache confirms `IREE_BUILD_COMPILER=ON`, `IREE_BUILD_PYTHON_BINDINGS=OFF`, `CMAKE_BUILD_TYPE=Release`.
- Resumed `cmake --build ... --parallel 6` returned `ninja: no work to do.`
- Native executable found: `source/iree-build/tools/iree-compile`.
- Peano `opt`, `llc`, `clang`, `llvm-readelf` all found executable; LLVM reports 19.0.0; Clang reports pinned commit `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; package metadata is `19.0.0.2025052701+31d2aa6e`.

Not yet verified:
- Native `iree-compile --version`.
- AMD-AIE backend registration in `--iree-hal-list-target-backends`.
- ZERO compile-only harness `--probe-only`.
- Successful NPU1 compile-only output or raw PDI generation.

Next action: verify the native compiler version and backend list, resolve the harness's expected IREE prefix, then run `--probe-only`. This external C/C++/Python toolchain remains isolated research-only and is not approved for ZERO production. No device or firmware operation is authorized by this progress update.

## Phoenix NPU1 external compiler research — 2026-12-02

- [x] Native IREE compiler installed in isolated lab; `--version` executed successfully and backend list includes `amd-aie`. **Owner evidence:** compiler reports LLVM 23.0.0git; IREE version string is unknown.
- [x] Peano toolchain and metadata verified: `19.0.0.2025052701+31d2aa6e`.
- [x] ZERO Phoenix harness v2 preflight passed with enforced pins; all 16 compiler flags/enumerated values present.
- [x] CPU-only Phoenix NPU1 compile-only experiment passed: static BF16 64x64x64, target `npu1_4col`, AMDXDNA HAL, Peano, Chess/uKernels disabled; `iree-compile` exit 0.
- [x] Compiler emitted 16 AIE2 core ELF files, CDO data, BIF, PDI and VMFB; output bundle and SHA-256 manifest retained under `~/Downloads/zero-npu-lab/phoenix/output-compile/`.
- [ ] **PDI artifact inspection pending:** independently inspect PDI/BIF/CDO relationship, ELF headers/architecture, hashes and artifact classification.
- [ ] Firmware/driver acceptance and hardware execution remain untested and are not implied by compilation.

**Evidence boundary:** no runtime/device command, ioctl, BO/HWCTX, firmware load, command submission or inference was invoked. Third-party compiler stack remains research-only; ZERO production remains Rust-only.


## Phoenix NPU1 PDI / CDO inspection — owner evidence 2026-12-02

- [x] Build isolated standalone Bootgen v2024.1 from exact pinned commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c` using existing lab OpenSSL headers/static libraries.
- [x] Read-only parse of `design.pdi`: PPDI identifier; no boot header; one `aie_image` image (ID `0x1c000000`); one CDO partition.
- [x] Read-only extraction: one 42,880-byte CDO payload, SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`; prefix `04 00 00 00 43 44 4f 00`.
- [ ] Confirm Bootgen partition length-field units from pinned source.
- [ ] Trace how the four ordered BIF CDO input files (46,032 bytes total) are merged into the 42,880-byte extracted CDO payload; explain the 3,152-byte difference from source-level evidence.
- [ ] Inspect CDO v4 command framing and compare source inputs/output offsets.
- [ ] Firmware/driver acceptance, NPU execution and inference remain untested and are not implied by the compiler or Bootgen results.

**Boundary:** offline host-only analysis. No device open/ioctl, BO/HWCTX, firmware load, CU configuration, command submission or inference. ZERO production remains Rust-only; Bootgen/IREE/Peano remain isolated research tooling. Do not commit generated binary artifacts.


## Phoenix NPU1 CDO merge / PDI length source trace — 2026-12-02

- [x] Correct CDO classification: extracted payload is CDO v2.0; first word 4 is `remaining_words`, not a version.
- [x] Confirm Versal PHT length fields are 32-bit word counts; `total_length=0x29e0` corresponds to 42,880 bytes.
- [x] Trace pinned Bootgen `ImportCdo -> ParseCdos`: decode each BIF input into a command sequence, re-serialize it, merge command bodies in BIF order, and emit one merged CDO v2.0 header. **Historical correction superseded 2026-12-03:** the pinned ordinary `ParseCdos()` path does call `cdocmd_post_process_cdo()` for each input; this sets `auto_align=1`. The exact call path and source evidence are recorded below and in `PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md`.
- [x] Record CDO v2 command-header framing (16-bit opcode, 8-bit argument count, extended count when 255) and nested command handling.
- [ ] Reconcile exact 3,152-byte difference between 46,032-byte sum of four source CDOs and 42,880-byte extracted partition using per-file physical sizes and declared header lengths.
- [ ] Inspect CDO v2 command inventory/semantics for the generated Phoenix overlay before defining any Rust parser scope.
- [ ] Firmware/driver acceptance and hardware execution remain untested.

**Boundary:** offline host-side source and artifact analysis only. No NPU device operations. ZERO production remains Rust-only; no C/C++/Python production dependency and no generated binary committed.


## 2026-12-02 — Phoenix CDO merge / Bootgen re-encoding reconciliation

Research report: [PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md](../research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md).

Current status: **PARTIAL — arithmetic and decode/re-encode stage verified; the 773-word payload delta is still unexplained.**

- [x] Record all four ordered BIF CDO inputs, file sizes, 20-byte headers, payload word counts and SHA-256 values.
- [x] Verify extracted AIE partition is 42,880 bytes with CDO v2.0 header and 10,715 payload words.
- [x] Correct the accounting: four inputs = 46,032 bytes / 11,488 payload words; output = 42,880 bytes / 10,715 payload words; complete-file delta = 3,152 bytes; 60 bytes are header consolidation; **773 payload words = 3,092 bytes remain to be explained**.
- [x] Trace ordinary `ImportCdo -> ParseCdos` decode/re-encode path and single merged header construction.
- [x] Confirm encoder comment omission and command-specific encoding branches exist.
- [x] Correct prior overstatement: ordinary `ParseCdos()` has not been proven to call the separate auto-align `cdocmd_post_process_cdo()` path. Keep SLR/NoC-marker special handling separate.
- [ ] Build byte-accurate per-command inventories for all four inputs and the merged output, including source offsets and output offsets.
- [ ] Attribute all 773 payload words to proven transformations (comments, compaction, rewrite, alignment/padding, dropped/inserted commands or other causes); total must reconcile exactly.
- [ ] Verify semantic preservation command-by-command, not merely opcode equality.
- [ ] Audit malformed-input, overflow, length, checksum and allocation edge cases in the relevant decoder/encoder.
- [ ] Reverify extracted payload SHA-256 from the retained local fixture before using it as a golden fixture.
- [ ] Keep all work offline/read-only; no device ioctl, BO/HWCTX/CU configuration, firmware load, command submission or inference.

**Evidence boundary:** generated compile-only artefact and Bootgen source analysis do not prove firmware acceptance or physical NPU execution. ZERO production remains Rust-only; Bootgen/IREE/Peano remain research-only.


## 2026-12-03 Phoenix CDO and Bootgen provenance update

- [x] Aggregate CDO word accounting. **PASS (owner read-only inventory):** 11,488 input payload words → 10,715 output payload words; 540 WRITE64 conversions (−540), 300 MASK_WRITE64 conversions (−300), 35 additional NOP commands (+67); net −773, residual 0.
- [x] Verify pinned Bootgen ParseCdos post-process call. **PASS (owner local source inspection):** pinned commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c`; `ParseCdos` line 2176 → `cdoseq_to_binary` line 2268 → `cdocmd_post_process_cdo` line 2279; auto_align enabled by the post-process pass.
- [ ] Map each of the 35 added NOP commands / 67 words to its exact alignment cause. **OPEN:** the 2026-12-04 pinned-source audit identified the four possible NOP insertion sites (DMA_WRITE, DMA_WRITE_KEYHOLE, CFRAME_READ and enclosing PROC alignment), plus the exact placement predicates. Per-record attribution still requires the original CDO inputs and merged output.
- [ ] Replay the pinned Bootgen decode/re-encode path and compare output bytes. **OPEN:** source call path and encoder rules are pinned; no byte-for-byte replay supplied.
- [x] Record IREE executable and standalone Bootgen binary hashes. **PASS:** see cross-compilation report §15.
- [ ] Hash the resolved build-tree `libIREECompiler.so`, inspect Bootgen symbols and recover linked static archive/object inputs. **OPEN:** current `ldd` shows the shared-library path; it has not yet been hashed or inspected.
- [x] Record current Bootgen submodule state hash. **PASS:** tracked diff SHA-256 `95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`; current tracked-file contents still require review before semantic classification.
- [ ] Review current modified files `cdo-alloc.c`, `cdo-driver/cdo_driver.c`, `cdo-npi.c`, `main.cpp` and lock-file creation provenance. **OPEN:** do not reuse the earlier audit's different modified-file list as evidence for this state.

**Evidence boundary:** all work remains offline and read-only. PDI firmware acceptance, NPU command submission and inference are not established. ZERO's production Rust-only and NPU-only decisions are unchanged.


## 2026-12-03 — IREE / Bootgen linked provenance result

Report: [PHOENIX-IREE-BOOTGEN-PROVENANCE-RESULTS-2026-12-03.md](../research/PHOENIX-IREE-BOOTGEN-PROVENANCE-RESULTS-2026-12-03.md).

- [x] Hash build-tree and installed `libIREECompiler.so`; both are byte-identical by SHA-256 `398238bd9b05319d5d7032b67eb2048fab2cd82886867255b8c7ce486b8823af`, Build ID `a0273bc35b02844c33502706b98daf343d46a8b2`.
- [x] Confirm embedded Bootgen symbols in both libraries: `iree_aie_bootgen_main`, BootGenApp, CDO encoder/post-process functions, VersalImageHeader and `cdo_driver.c` local file marker.
- [x] Confirm Ninja graph contains `libiree-aie-bootgen.a` target and AMD-AIE compiler shared implementation dependency; resulting `libIREECompiler.so` contains matching Bootgen symbols.
- [x] Read and classify the current four-file Bootgen patch. It contains include portability changes, debug-output changes, and the expected IREE library entry-point adaptation; it is not a pristine upstream checkout.
- [x] Record standalone Bootgen v2024.1 hash/build ID separately from the embedded implementation.
- [x] Record four zero-byte untracked lock files and their hashes; creation provenance remains unknown. Do not remove them blindly.
- [ ] Hash the exact Bootgen static archive and relevant object files in the IREE build tree, and retain compact exact linker-argument evidence. **OPEN:** updated collector is ready on development; owner must run it against the current lab build tree.
- [ ] Establish the origin of the four zero-byte lock files. **OPEN:** retain the recorded names/hashes; collect inode/owner/timestamp and live open-file/process evidence where available; do not remove them without process provenance.
- [ ] Map each inserted NOP to its following command's alignment requirement; replay the pinned Bootgen path byte-for-byte. **OPEN:** aggregate counts do not establish per-record causality or byte-identical replay.
- [ ] Verify full CDO command semantic equivalence. **OPEN:** record-by-record order and argument comparison has not been supplied.
- [ ] Firmware acceptance, NPU execution and inference remain untested.

**Evidence boundary:** owner-supplied offline file/ELF/Ninja inspection only. No hardware action, build or inference was performed by the collector. ZERO remains Rust-only in production and NPU-only for final inference.

## 2026-12-03 — automated Phoenix NPU inventory collector

- [x] Add a consolidated read-only NPU feasibility collector and operator documentation. **Committed:** `scripts/diagnostics/zero-npu-feasibility.sh`; `docs/diagnostics/PHOENIX-NPU-FEASIBILITY-COLLECTOR.md`.
- [ ] Run collector on the owner host and review the complete timestamped report. **PENDING OWNER RUN.**
- [ ] Classify installed runtime and compiler options from actual host evidence; do not install packages or download toolchains as part of inventory.
- [ ] Keep P0-C hardware command submission and all inference tests behind separate explicit owner approval.

## 2026-12-03 — owner Phoenix feasibility inventory reviewed

- [x] Run consolidated read-only P0-A collector and review complete report. **PASS for discovery, report:** `zero-npu-feasibility-20261203-175127.log`; Phoenix `0000:14:00.1` / `1022:1502`, `amdxdna` bound, firmware `1.5.2.380`, `RyzenAI-npu1`, device node present.
- [x] Record installed XRT/XDNA userspace absence. **NOT PRESENT:** no XRT packages, utilities or matching libraries. This does not invalidate the separately researched direct Rust ioctl approach; do not install XRT as an assumed fix.
- [x] Record device-node access policy observation. **REVIEW REQUIRED:** `/dev/accel/accel0` is `root:render 0666`; current user is not in `render`, but world read/write bits grant access. No permission changes made.
- [x] Correct collector kernel-log matching so generic `input` lines do not appear as NPU matches.
- [x] Complete direct Rust execution-path source review against exact running CachyOS kernel `6.18.66-1-cachyos-lts`, including GEM mmap and scheduler lifecycle differences from 6.18.65. Hardware command execution remains untested.
- [ ] Establish minimal Rust-only command/PDI artifact readiness before any hardware submission.
- [ ] Obtain separate explicit owner approval before BO/HWCTX/CU setup, command submission or inference.

## 2026-12-03 — Rust-only Phoenix artifact pipeline research

- [x] Audit the RLX reference emitter/compiler and direct ioctl path as external research only. **PASS:** pure Rust AIE-MLIR emission is followed by a native C++ Peano/aiecc executable; direct ioctl path is reported parked on Phoenix NPU1. Not adopted due to the strict production compiler policy and unresolved completion behavior.
- [x] Record official 6.18.66 distinction between ERT_START_CU and ERT_START_NPU, PDI overlay versus ctrlcode/instruction buffer, metadata-derived context geometry and QUERY_HW_CONTEXTS telemetry.
- [x] Determine the default IREE Phoenix NPU1 ERT_START_CU packet and XAie transaction ctrlcode ABI from pinned producer/runtime source; add host-only parser and ctrlcode DEV-BO range tests. CI #327: 70 workspace tests and all configured checks pass. Firmware semantics and actual hardware completion remain open.
- [ ] Complete byte-for-byte Bootgen CDO replay and command semantic equivalence before defining a Rust CDO writer. **OPEN:** no replay output or semantic comparison evidence is present in this session.
- [ ] Establish source-grounded AIE2 instruction subset and Rust ELF/CDO/PDI emitter design.


## 2026-12-03 — ZERO development continuation review (current remote evidence)

- Verified repository `manivelx/zero`, active branch `development`, latest HEAD `cdc0df8a2181a758d79a010d7ea89f4849e66f76` (pin XAie transaction format source).
- Verified latest push workflow run: CI #329 / run `47135574263`, completed successfully. The only configured `rust-policy` job passed Rust-only source/dependency policy, formatting, fail-closed NPU policy tests, Clippy and diagnostic shell syntax. CI does not establish device execution.
- Current remote collector: `scripts/research/phoenix-iree-bootgen-provenance.sh`, blob `f8ccca7347ea5bb84eb6476d452200be73297e9c`; includes archive/object hashing and compact shared-library link-reference sections 3b/3c, and uses Bootgen `-help`. No output from this updated collector was supplied.
- XAie source pin: IREE parent `fddfec1be6ceefbdb890079d957947dfa1fe0848` records `Xilinx/aie-rt` gitlink `a6196ebd905ceaf92cabc2e594017fa11b9e4323`. The pinned source describes the 16-byte transaction header and record layouts; the owner's local checkout and dirty state remain unverified.
- **Next exact task:** review the complete updated IREE/Bootgen collector output and compile-only `npu1_4col` VMFB; extract the VMFB transaction runlist; compare each record (including substitutions and opaque payloads) with the pinned aie-rt source; verify the local submodule is exactly at the gitlink and clean. Extend the bounded Rust TXN reader only where the source and actual fixture support it.
- **Further open:** exact Bootgen archive/object/link hashes, lock-file origin, per-NOP alignment attribution, byte-for-byte Bootgen replay and CDO semantic equivalence. A Rust-only Phoenix AIE2 emitter/compiler remains unproven.
- **Safety:** no device open, BO/HWCTX/CU/EXEC_CMD, firmware operation or NPU inference was performed or authorized. No kernel, driver, firmware, permissions, boot or desktop settings were changed. IREE/Bootgen/Peano remain isolated research tooling and are not ZERO production dependencies.

**Session source scope:** the uploaded continuation note contains the project rules, not the provenance log, VMFB or extracted TXN runlist. Source pins and synthetic parser fixtures are not proof of local compiler provenance or the actual compiled VMFB stream.

 
## 2026-12-03 — XAie TXN register-offset audit and correction

- [x] Audit WRITE32/MASKWRITE32 field widths against pinned `aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323`.
- [x] Correct parser address fields from `u32` to `u64`; combine both little-endian words of `RegOff`; remove the invalid high-word zero assumptions.
- [x] Extend synthetic tests so WRITE32 and MASKWRITE32 each carry a non-zero upper register-offset word and assert the exact 64-bit value.
- [x] Preserve the distinct BLOCKWRITE32 32-bit register-offset format.
- [x] CI #332 / run `47148157591` passed Rust-only policy, formatting, workspace tests, Clippy and shell syntax.
- [ ] Validate the corrected parser against the actual owner compile-only Phoenix VMFB transaction runlist and confirm local `aie-rt` submodule revision/clean worktree. Synthetic tests are not a substitute for the actual compiled artifact.

**Source basis:** pinned `xaiegbl.h` defines `XAie_Write32Hdr.RegOff` and `XAie_MaskWrite32Hdr.RegOff` as `uint64_t`; pinned `xaie_helper.c` assigns `Cmd->RegOff` directly into each field. This correction fixes parser fidelity only; it does not establish firmware semantics or NPU execution.

## 2026-12-03 — TXN serializer reconciliation and parser hardening

- [x] Reconcile WRITE32/MASKWRITE32 natural structure padding and 64-bit `RegOff` against pinned compiler/runtime sources. **PASS:** MLIR-AIE vector growth zero-fills records; pinned aie-codegen serializer explicitly `memset`s headers; pinned aie-rt allocates the transaction buffer with `calloc` and zeroes its reallocated tail.
- [x] Verify BLOCKWRITE coordinate-word reserved bits against the pinned compiler encoder. **PASS:** the upper 16 bits are zero-filled and not assigned by the encoder.
- [x] Reject non-zero BLOCKWRITE reserved upper bits and add a negative regression test. **CI #340 PASS:** TXN crate 11 tests; workspace 71 tests; formatting, Rust-only policy, Clippy and shell syntax all pass.
- [x] Record producer-specific serialization differences and parser scope in `docs/research/PHOENIX-TXN-SERIALIZER-RECONCILIATION.md`. The bounded reader is not a generic decoder for arbitrary XAie serializer variants.
- [x] Trace the IREE `PDIR` FlatBuffer schema and confirm that `asm_instr_runlists` stores nested u32 arrays separately from PDI data.
- [ ] Run the read-only owner evidence-bundle script and inspect the actual VMFB/PDIR/PDI artifacts, their hashes, and local IREE/aie-rt/Bootgen revision/dirty state.
- [ ] Re-run the latest Rust TXN parser against the exact owner-generated runlist and compare every record against the pinned producer source. Do not infer this from the previous 112/112 owner run performed before the latest parser hardening.

**Evidence boundary:** source inspection and CI are host-only. No device open, BO/HWCTX/CU, EXEC_CMD, firmware action or inference occurred.

## 2026-12-04 — Recovered Phoenix PDIR and TCT-to-BD configuration

- [x] Owner reran the `development` branch at `126b0e3963c89d5593a7bd8925c6d7d75fa1e952` against the recovered `phoenix_matmul.pdir`. **LOCAL PASS:** SHA-256 `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`; PDIR 45,112 bytes; PDI 43,216 bytes; run 0 is 1,504 bytes / 39 operations; 12 DDR patch triples validated.
- [x] Real-artifact ranged TCT analysis verified all 12 queue-push candidates over three 4×1 waits. **LOCAL PASS:** each wait has four candidates; `missing_tiles=0`; `no_token_pushes=0`. This is static correlation only.
- [x] Owner's local validation: `cargo fmt --all -- --check`, `cargo test --workspace --locked` (129 passed, zero failed), Clippy with warnings denied, and the real PDIR inspector all passed.
- [x] GitHub Actions CI #462 passed for `126b0e3963c89d5593a7bd8925c6d7d75fa1e952`.
- [x] **TCT → BD configuration association — IMPLEMENTED; CI VERIFIED, OWNER ARTIFACT RERUN PENDING:** each candidate now searches backward for the latest earlier BLOCKWRITE at the exact tile/BD register address. Expected descriptor sizes are source-pinned as 8 words (shim/memtile) and 6 words (core). The inspector reports matched BLOCKWRITE operation, payload length and descriptor words, or a missing/incorrect-size status. Regression tests cover exact match, wrong tile/BD, invalid size, memtile/core sizes and rejecting later BLOCKWRITEs. CI #469 passed on `7f7207aa16664f9ae9551f32edd7fc43b6360b85`: 134 workspace tests, Rust-only policy, formatting, Clippy and shell syntax all passed. Implementation commits: `743bc87c9298fead39e729306cee8689baf8e8be`, `ca4cea36863398edaaf74a5fc5ed96b9775c01c9`, `77f8b6ecbe394dd77db56f35490039d0c17216b3`, `a74f52f9386083fd7aef1c41d60957291beebf62`, `7f7207aa16664f9ae9551f32edd7fc43b6360b85`.
- [x] Owner reran the updated inspector against the preserved real PDIR. **REAL-ARTIFACT PASS:** 12/12 queue pushes resolve to their exact earlier BLOCKWRITE records; all 12 payloads are 32 bytes / 8 words; zero missing or invalid configurations. The PDIR SHA-256 is unchanged (`224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`).
- [x] **AIE2 channel/BD-pool validation — IMPLEMENTED; CI #478 VERIFIED:** pinned MLIR-AIE AIE2 model says shim/core expose two DMA channels per direction with BD IDs 0–15; memtiles expose six channels per direction, with even-channel IDs 0–23 and odd-channel IDs 24–47. Analyzer now reports `BD_POOL` valid/invalid status and has regression tests for shim/core limits and memtile even/odd pools. CI #478 passed 137 workspace tests, formatting, Rust-only policy, Clippy and shell syntax on `d7e126de991836d77c281afc75b99bf042a84eb4`.

**Safety:** this work is offline/read-only. No BO, hardware context, firmware command, `EXEC_CMD`, or NPU inference was performed.

## 2026-12-04 — Owner verification of real TCT-to-BD configuration

- [x] Owner ran the updated inspector against the original PDIR at `14c66f011838f5856d27f541e22f9a17aa61c4e8`.
- [x] Real PDIR SHA-256 remained `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`; PDIR 45,112 bytes, PDI 43,216 bytes, TXN run 0 39 operations.
- [x] All 12 queue-push candidates resolve to the exact preceding BLOCKWRITE at the candidate tile/BD address. Every descriptor payload is 32 bytes (8 words); zero missing or invalid configuration matches.
- [x] TCT ranges remain clean: three 4×1 waits, 12 candidates, zero missing tiles and zero missing token-bit pushes.
- [x] Owner's local validation passed format, 134 workspace tests, Clippy, Rust-only policy and read-only PDIR inspection. Existing untracked `run-phoenix-npu1-lab.sh` was preserved (SHA-256 `8ef4db6e8b0f8f2cf41f20c1d9000175a17ba26ba346983c717d032a04ffdd70`).
- [x] Owner reran the AIE2 BD-pool and raw-word inspector against the original PDIR: 12/12 valid `BD_POOL: valid ids=0..16`, 12/12 eight-word `BD_WORDS`, 12/12 exact prior BLOCKWRITEs, 3/3 clean TCT ranges. Report: `zero-tct-bd-pool-words-validation-20261204-114929.txt`; PDIR hash unchanged.
- [x] Print raw descriptor words and decode only source-pinned AIE2 shim fields; owner validation is recorded below.

**Safety:** host-only static inspection. No BO, hardware context, firmware command, command submission or NPU inference was performed.

## 2026-12-03 — direct compiler TXN intermediate

- [x] Trace the pinned IREE `AIETarget.cpp` runlist input. **PASS:** `<entry-point>.npu_inst.txt` is read one hexadecimal u32 per line, inserted into `asmInstrs2d`, and serialized into PDIR `asm_instr_runlists`; raw PDI bytes are a separate FlatBuffer field.
- [x] Add Rust-only `decode_hex_words` and direct `inspect-txn` support for `.npu_inst.txt`. **CI #353 PASS:** TXN crate 14 tests; workspace 74 tests; formatting, policy, Clippy and shell syntax all pass, including a full compiler-text-to-parser round-trip regression.
- [x] Document the exact producer path and safe host-only inspector command in `docs/research/IREE-PHOENIX-NPU1-COMMAND-ABI.md`. **CI #349 PASS.**
- [ ] Owner to pull latest `development`, run the supplied evidence-bundle script and upload the archive containing the actual `.npu_inst.txt`, PDI/VMFB/PDIR artifacts, hashes and exact submodule states.
- [ ] Inspect every actual runlist record using the latest Rust parser; expand opcode support only when the artifact and pinned source both require it.

**Safety:** all work above is host-side. No NPU command or firmware operation was performed.



## 2026-12-04 — Source-pinned AIE2 shim BD field decoder

- [x] Pin the eight-word shim layout to MLIR-AIE `04e049f3e6e60fb77b9fe3a759e9315bab105610`: exact word/bit/width assignments for buffer, packet, dimensions, strides, burst, AXI cache, iteration, next-BD, validity and lock fields.
- [x] Confirm stride encoding from the same source: step fields encode (stride in address-generation granules minus stepBias); the shim layout uses the default bias of 1. Shim burst encodings 0/1/2 map to 64/128/256 bytes.
- [x] Add a Rust-only decoder that accepts exactly eight words, preserves encoded fields, reports d1 stride granules only when d1 size exceeds one, and leaves unknown burst encoding 3 unmapped.
- [x] Add regression tests from all three descriptor patterns in the recovered real PDIR.
- [x] CI #517 passed with 144 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. Owner real-PDIR rerun at HEAD `bd29018cf7095cd59f64fa57f6360a471d4c25fd` passed all 12 complete `BD_FIELDS` records, all 12 pool/config/raw-word checks and all three clean TCT ranges.

**Evidence boundary:** static field decoding only. No proof of descriptor acceptance, buffer mapping, firmware token delivery, DMA execution or inference. No device operation was performed.


## 2026-12-04 — Implicit shim d2 extent

- [x] Trace the pinned MLIR-AIE `BdLowering.cpp::encodeBdCommon` formula: `buffer_length = hwS[0] * inputSize[1] * inputSize[2]`.
- [x] Add a clearly labelled inferred d2 extent (`buffer_length / (d0_size * d1_size)`) only for nonzero, exactly divisible values; no d2-size register is claimed.
- [x] Decode d2 stride to granules only when the inferred d2 extent exceeds one.
- [x] Add real-artifact fixture assertions: S2MM ch0 d2 extent 1; MM2S ch0 extent 2 and d2 stride 16 granules; MM2S ch1 extent 1.
- [x] CI #508 passed on `d8ad0319a62d3e2fe81989d66e5848125f0a0752`: 143 workspace tests, formatting, Rust-only policy, Clippy and shell syntax.
- [x] CI #517 passed on `3cebc4159a7029a312ee4fbef9322de6553ac50e`: 144 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. A synthetic test now exercises every packet, AXI-cache, iteration and lock field.
- [x] Owner real-PDIR validation of complete `BD_FIELDS`, including inferred d2 extent/stride. **PASS 2026-12-04:** 4 S2MM ch0 descriptors imply d2 extent 1; 4 MM2S ch0 descriptors imply extent 2 and d2 stride 16 granules; 4 MM2S ch1 descriptors imply extent 1. All 12 have 256-byte burst mapping, valid BD, no next-BD chaining and zeroed packet/iteration/lock fields in this artifact. The d2 extent remains a lowering-derived inference, not an encoded register.


## 2026-12-04 — Owner verification of complete shim BD fields

- [x] Owner fast-forwarded development to `bd29018cf7095cd59f64fa57f6360a471d4c25fd`; format, locked workspace tests, all-features Clippy, Rust-only policy and diagnostic shell syntax passed.
- [x] All 12 shim queue-push candidates have valid pool membership, exact preceding 32-byte/8-word BLOCKWRITE configuration, raw descriptor words and complete decoded `BD_FIELDS`.
- [x] The three DMA groups report inferred d2 extents `1`, `2`, and `1` for S2MM ch0, MM2S ch0 and MM2S ch1 respectively; only MM2S ch0 reports a d2 stride of 16 address-generation granules.
- [x] All three TCT ranges have zero missing tiles and zero missing token pushes. PDIR SHA-256 remains `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`.
- [x] Existing untracked `run-phoenix-npu1-lab.sh` remained untouched; before/after SHA-256 `8ef4db6e8b0f8f2cf41f20c1d9000175a17ba26ba346983c717d032a04ffdd70`.
- [x] Owner report: `zero-aie2-shim-bd-fields-validation-20261204-120311.txt`.

**Evidence boundary:** static host-side artifact validation only. No BO/HWCTX creation, firmware command, command submission, DMA execution or NPU inference. Structural validation does not prove firmware acceptance or execution safety.

## 2026-12-04 — pinned Bootgen alignment-source audit

- [x] Re-read the exact pinned `cdo-binary.c` at Bootgen commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c`; enumerate all direct generated-NOP insertion sites in `encode_v2_cmd`.
- [x] Record exact alignment predicates for DMA_WRITE, DMA_WRITE_KEYHOLE, CFRAME_READ and enclosing PROC, including the 0–3-word NOP encoding and NPI-window scalarization rule.
- [x] Reconcile WRITE64/MASK_WRITE64 decode into shared internal commands and re-encoding to compact 32-bit opcodes when the upper address word is zero.
- [ ] Attribute the 35 extra NOP commands / 67 words in the real output to the exact insertion sites and following commands.
- [x] Implement the Rust-only semantic comparator and source-pinned Bootgen CDO replay for the admitted WRITE/MASK_WRITE/DMA_WRITE/NOP subset.
- [ ] Execute the updated replay against the owner's exact original CDO inputs, BIF and extracted merged partition; require byte-for-byte equality before closing this gate.

Research details: `docs/research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md`, section 6A. No hardware or device operation.


## Owner rerun required — updated combined provenance collector

- [ ] Pull latest `development` and run `bash scripts/research/phoenix-iree-bootgen-provenance.sh` once. Upload the complete timestamped report under `~/zero-diagnostics/`.
- [ ] Review archive/object hashes and exact final-link references; confirm whether the current library build tree actually contains the expected archive/object paths.
- [ ] Review lock metadata and live holders. Do not delete or touch the four zero-byte lock files; absence of a current holder is not historical provenance.
- [ ] Review every CDO/PDI hash and the exact BIF order. Preserve the four inputs and extracted merged partition for the next Rust-only record-level comparator/replay gate.


## 2026-12-04 — fixture-specific Bootgen alignment narrowing

- [x] Pinned-source audit identifies the only direct NOP insertion sites and their exact predicates; see CDO investigation section 6A.
- [x] Recorded histogram totals account for every reported input/output command. Conditional on complete histogram coverage, this fixture has no DMA_WRITE_KEYHOLE, CFRAME_READ or PROC records, so the only relevant generated-NOP site is the DMA_WRITE path.
- [x] Record that Bootgen post-processes each BIF CDO independently, strips its five-word header, then concatenates the processed bodies in BIF order; a replay must preserve per-input alignment reset.
- [ ] Verify histogram completeness and map all 35 extra NOPs / 67 words to preceding DMA_WRITE commands using the actual source/output bytes.
- [x] Implement the Rust-only semantic comparator and bounded source-pinned Bootgen replay.
- [ ] Run replay against the exact owner fixture and verify every generated NOP event plus byte-for-byte output equality.


## 2026-12-04 — owner provenance received; compile-produced CDO comparison staged

- [x] Receive and review latest provenance collector report phoenix-iree-bootgen-provenance-20261204-132223.log; collector exit 0.
- [x] Receive corrected parser validation report zero-phoenix-cdo-parser-validation-20261204-132222.log; 156 workspace tests, formatting, all-feature Clippy and Rust-only policy pass at owner HEAD ebd0d441147c9b2c2a480097109cf5f3744e841c.
- [x] Identify the exact compile-produced BIF order: aie_cdo_elfs.bin, aie_cdo_init.bin, aie_cdo_switches.bin, aie_cdo_enable.bin from output-compile/dumped-executables/design.bif.
- [x] Record compile-produced merged partition identity: 42,880 bytes; SHA-256 1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f. Parent PDI: 43,216 bytes; SHA-256 22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c.
- [x] Distinguish the smaller runtime test executable CDO/BIF/PDI fixture set; do not combine its inputs with the compile-produced output.
- [x] Record Bootgen archive SHA-256 adaa4414f52cf6727d96cda2d9cc8a069fdea13abb49aaf08cbe5ee1d461a444 (177,054 bytes) and object inventory. **OPEN:** compact final shared-library link argument extraction produced empty Bootgen argument lists; exact final inclusion is not yet proven.
- [x] Record pinned Bootgen checkout 92e09bf37ea17d7b1f0e102a2548f27fb768651c, four tracked source modifications, and four zero-byte lock files. No live holder was found at collection; historical lock-file origin remains unknown. Do not delete or modify the locks.
- [x] Add host-only zero-cdo-inspect binary and scripts/research/compare-phoenix-cdo-fixture.sh for the exact compile-produced four inputs and extracted merged partition.
- [x] CI #586 / run 47294504399 passed formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax at `ced0f0fd0da31a4cd7bef0f75965b8c16e42f521`.
- [ ] Owner runs bash scripts/research/compare-phoenix-cdo-fixture.sh and uploads the complete report.
- [x] Real compile-produced fixture parser found no unsupported opcodes; 1,024 input semantic commands equal 1,024 output semantic commands.
- [x] Add per-input auto-align replay and per-command generated-NOP event reporting.
- [ ] Validate all replay events and byte equality against the real extracted partition.
- [ ] Prove byte-for-byte equality with the extracted merged partition before claiming Bootgen replay. Hardware execution remains separately gated.


## 2026-12-04 — CDO fixture inspector CI verification

- [x] Fix the initial inspector compile error (borrow semantic difference instead of partially moving it).
- [x] Fix Clippy ptr_arg warning by accepting &Path.
- [x] Apply rustfmt import layout.
- [x] CI #574 / run 47293501686 passed at 6c1a9cf4a23f7c0676a658cb859ae905df153cc0: Rust-only policy, formatting, locked workspace tests, all-target/all-feature Clippy and diagnostic shell syntax.
- [x] Owner ran the comparator on 2026-12-04: 1,024 semantic commands on each side, `equivalent=true`; NOPs intentionally excluded.
- [ ] Owner reruns the updated comparator/replayer from current `development`; require `byte_exact=true`.


## 2026-12-04 — owner CDO semantic comparison and Bootgen replay implementation

- [x] Owner parser validation at HEAD `b77935e6e7fe206041ce3d604b3a4780313d8950`: 156 workspace tests, formatting, all-target/all-feature Clippy and Rust-only policy passed.
- [x] Owner ran the real compile-produced fixture comparison using the exact BIF order and extracted partition. Input and output each contain 1,024 non-NOP semantic commands; comparator reports `equivalent=true`. DMA payload words total 6,848 on both sides.
- [x] Record the NOP inventory: inputs contain 188 NOP records; merged output contains 223. The extra 35 records / 67 words remain to be attributed by the exact replay trace.
- [x] Implement bounded Rust replay of pinned Bootgen 2024.1 auto-align behavior, per-input header reset/body merge, write compaction, original NOP preservation, DMA alignment, NPI scalarization and generated-NOP event reporting.
- [x] Add synthetic tests for alignment padding, NPI head/tail scalarization, per-input position reset and replay idempotence.
- [x] CI #586 / run 47294504399 passed at `ced0f0fd0da31a4cd7bef0f75965b8c16e42f521`: Rust-only policy, formatting, workspace tests, all-target/all-feature Clippy and diagnostic shell syntax.
- [ ] Owner pulls latest `development` and reruns `bash scripts/research/compare-phoenix-cdo-fixture.sh`. Upload the updated `zero-phoenix-cdo-fixture-comparison-*.log`.
- [ ] Require replay output length/hash and `byte_exact=true`; inspect all generated NOP event rows and close the per-NOP attribution gate only after exact equality.

**Safety:** all parser/replay work is host-only. No NPU device node, ioctl, firmware, BO/HWCTX, command submission, DMA execution or inference was used.


## 2026-12-04 — Bootgen replay correction from real fixture failure

- [x] Analyze owner replay failure: semantic stream still matches (1,024/1,024), but replay was 1,536 bytes / 384 words too large.
- [x] Trace the size delta to an implementation mismatch: the first replay version scalarized the 1–3-word DMA tail for every DMA_WRITE. Pinned Bootgen only splits the tail inside the NPI address window `[0xf6000000, 0xf8000000)`; non-NPI DMA_WRITE retains its full payload.
- [x] Restrict trailing-word scalarization to the NPI window and add a regression test proving a non-NPI five-word DMA payload remains one DMA_WRITE.
- [x] CI #593 / run 47295424133 passed formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax at `53f12b6442babcc5b9c398b2f3fa98cd23cd1ef0`.
- [ ] Owner reruns the compile-produced fixture comparison on current `development`; confirm replay length 42,880 bytes, NOP histogram, first differing byte none, and `byte_exact=true`.
- [ ] Only after byte-exact equality, close the generated-NOP attribution and exact Bootgen replay gates.


## 2026-12-04 — owner compiler provenance and AIE2 reference probe

- [x] Owner ran `bash scripts/research/validate-phoenix-compiler-provenance-and-aie2-reference.sh` at HEAD `07edcacc8b41ad290c0e5be49e60fc3ec45c5dcf`.
- [x] Provenance collector returned exit 0 and saved `phoenix-iree-bootgen-provenance-20261204-141023.log`; the report is available for review. Exit 0 means collector completion, not automatic closure of each provenance subcheck.
- [x] Inspect the AIE2 probe result. **BLOCKED, not failed encoding:** `/usr/bin/llvm-mc` is LLVM 23.1.5 with only AArch64 registered; it rejects the `aie2` target before assembling the fixture. No local encoded bytes were produced.
- [ ] Inspect full provenance report's final-link response-file chain and exact nested LLVM/Peano checkout revisions/dirty states, then identify an already-built AIE-target-enabled `llvm-mc` and matching `llvm-objdump` by hash/Build ID/version. Read-only selection only; no package installation or lab rebuild.
- [ ] If a matching AIE-enabled assembler exists, rerun only the AIE2 golden-byte probe with explicit `ZERO_AIE2_LLVM_MC` and `ZERO_AIE2_LLVM_OBJDUMP` paths and record the exact versions/hashes. If none exists, keep local tool confirmation BLOCKED and proceed with public pinned-source golden tests for the Rust encoder without claiming local-toolchain parity.
- [x] Keep the three researched operations scoped to scalar ADD, vector VADD.16 and dense integer VMAC. The tool rejection does not falsify their public-source bit layouts or golden encodings.
- [x] Preserve strict Rust-only production policy and no-hardware boundary; no device, ioctl, firmware, BO/HWCTX, command submission or inference was used.

**Next exact action:** inspect the report's complete local tool inventory, map the actual Peano LLVM source/build checkout to its executable output, and determine whether an AIE-enabled MC assembler is already available without changing the lab.


## 2026-12-04 — Peano AIE2 toolchain audit and next owner probe

- [x] Read-only audit found existing Peano LLVM-AIE 19.0 `llc` and `llvm-objdump` with registered `aie2` target; binary hashes and Build IDs are recorded in `zero-aie2-toolchain-audit-20261204-142252.log`.
- [x] Identify no `llvm-mc` executable. Generic LLVM 23.0.0git `llvm-objdump` candidates register only x86/x86-64 and must not be used for AIE2.
- [x] Record Peano LLVM-AIE source checkout `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; it is dirty in two X86 files. Do not modify or rebuild it.
- [ ] Probe existing Peano clang integrated assembler using `--target=aie2-none-unknown-elf`; disassemble with the AIE-enabled LLVM 19 `llvm-objdump`.
- [ ] Compare raw bytes for scalar ADD, vector VADD.16 and dense VMAC against the pinned public LLVM-AIE BinaryOutput golden fixtures. Assembly success alone does not close this gate.
- [x] Add owner-side probe and synthetic CI regression test; CI now invokes `scripts/tests/test-phoenix-aie2-clang-integrated-assembler.sh`.

**Safety:** read-only compiler-reference use only; no install, rebuild, source edit, device node, ioctl, firmware, BO/HWCTX, command submission or inference.


## 2026-12-04 — owner AIE2 integrated assembler and golden-byte verification

- [x] Owner ran `bash scripts/research/probe-phoenix-aie2-clang-integrated-assembler.sh` at local HEAD `192ea84a66fb77eb85d325b1f9f8e8d83a30d85d`; report `zero-phoenix-aie2-clang-assembler-20261204-142540.log`.
- [x] Peano Clang 19.0.0 integrated assembler accepted target `aie2-none-unknown-elf`; all three fixture instructions assembled successfully.
- [x] LLVM-AIE 19.0.0 objdump decoded the ELF32-AIE object and reported:
  - scalar `add r5, r3, r2` — `99 20 ca 10`;
  - vector `vadd.16 x4, x5, x6` — `39 2b 00 1a`;
  - dense `vmac cm5, cm6, x4, x5, r9` — `09 54 11 4b`.
- [x] Independently compare the exact bytes with public LLVM-AIE BinaryOutput fixtures at `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64`: ADD in `aie2/BinaryOutput/alu.mir`; VADD.16 and VMAC in `aie2/BinaryOutput/vector-alu.mir`. All three match exactly.
- [ ] Review the complete enhanced compiler/Bootgen provenance report and establish whether local source/build/tool identities can be tied to the pinned public source snapshot. Preserve the dirty two-file X86 checkout unchanged.
- [x] Harden the owner probe to fail closed unless all three disassembly lines match the pinned golden bytes; extend its synthetic regression to assert all three PASS markers. Commits `91550a55751033c5fa99bfe076a4f22905ab76b9` and `44e3e8a2f5e7ead546eeb0ee6442a1833472f9d3`; owner rerun of the hardened script remains pending.
- [ ] Implement the first dependency-free Rust encoder for exactly these three 32-bit single-slot forms; add golden-byte tests, invalid-register/operand tests and explicit no-composite/no-relocation constraints.
- [ ] Keep multi-slot packet generation, scheduling, memory instructions, relocations, ELF/CDO/PDI generation and hardware execution separately gated.

**Safety:** host-only assembler/disassembler and public-source fixture comparison. No device node, ioctl, firmware, BO/HWCTX, command submission or inference occurred.


## 2026-12-04 — bounded Rust AIE2 encoder slice

- [x] Add dependency-free `zero-aie2-encode` workspace crate.
- [x] Implement scalar `add rD, rS0, rS1` with r0..r31 validation.
- [x] Implement `vadd.16 xD, xS0, xS1` with x0..x15 validation.
- [x] Implement dense integer `vmac cmD, cmA, xS0, xS1, rC` with cm0..cm8, x0..x15 and r0..r31 validation.
- [x] Add exact golden-byte tests for ADD `99 20 ca 10`, VADD.16 `39 2b 00 1a`, VMAC `09 54 11 4b`, plus invalid-register tests.
- [x] Add crate to workspace and lockfile; no production dependencies introduced.
- [x] Repair synthetic integrated-assembler regression script after owner output exposed literal escaped newlines joining multiple grep commands. Each golden assertion is now a separate fail-fast command; disassembly fixture emits actual line breaks.
- [ ] Owner run: `cargo fmt --all -- --check`, `cargo test -p zero-aie2-encode`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `bash scripts/tests/test-phoenix-aie2-clang-integrated-assembler.sh`.
- [ ] Review complete compiler/Bootgen provenance report; retain the local dirty source checkout unchanged.
- [ ] Expand encoder only after the initial implementation passes owner-side tests and operand/register mappings are independently verified.

The crate is a narrow instruction encoder only. It does not form multi-slot packets, schedule, emit relocations/ELF/CDO/PDI, access the device, or run inference.


## Phase 5A — Phoenix PDI context acceptance smoke

- [x] Add a guarded, dependency-free Rust binary that uses the preserved compile-only PDI fixture only as a lab test input. It verifies the exact 43,216-byte PDI SHA-256, compatible CachyOS 6.18.66 LTS rebuild/PCI/driver identity, metadata geometry and caller-provided memlock limit before hardware operations. CI #688 passed Rust-only policy, formatting, 174 workspace tests, Clippy and shell/synthetic regressions.
- [x] Implement source-matched 64 MiB DEV_HEAP mapping, one KMQ hardware-context creation, one PDI CU configuration (function 0), and explicit context teardown. No command BO or EXEC_CMD is issued.
- [x] Owner hardware run PASS 2026-12-04: report `zero-pdi-hardware-20261204-162836.log`; format, 7/7 crate tests, Clippy, build, fixture SHA and dry-run passed. With temporary per-process 64 MiB memlock, owner hardware returned AIE 1.1, 16 core tiles, created context 1, configured one PDI/CU function 0, and destroyed the context. Final marker `PDI_CONTEXT_CONFIGURED_AND_DESTROYED`.
- **Boundary:** this fixture-only test proves PDI context/CU configuration acceptance on this host. It does not prove AIE instruction execution, DMA, ERT completion or inference. Phase 5 command submission remains separately gated by the Rust-only Phase 4 artifact prerequisite and explicit owner approval.
- **Evidence/guide:** `docs/research/PHOENIX-NPU1-PDI-CONTEXT-SMOKE.md`; owner report `zero-pdi-hardware-20261204-162836.log`.

## 2026-12-04 — owner-side AIE2 ELF32 writer validation

- [x] Owner ran `bash scripts/research/validate-aie2-elf-writer.sh` on 2026-12-04 at repository `development` HEAD `211ee40b5f38c9a4551d01a09a947ba7eb5176bd`.
- [x] Focused tests: `zero-aie-elf` 18/18 and `zero-aie2-encode` 14/14 passed (32 total); Clippy passed.
- [x] Generated ELF32 little-endian ET_EXEC: 248 bytes; SHA-256 `8c0e7d9ae2cc0e646b3e80deb65e8238b8238b9073fc66d8758b3f2f0c739483`; EM_AIE `0x108`; EF_AIE_AIE2 `0x02`; one PT_LOAD at `0x2000`; .text size 24 bytes.
- [x] Existing Peano LLVM-AIE objdump recognized `elf32-aie` and decoded all six typed instruction encodings: ADD, VADD.16, dense VMAC, VLDA.128, indexed VLDB.128 and indexed VST.128. All six disassembled byte sequences matched the writer's golden-byte checks.
- [x] Owner supplied the ELF, disassembly and complete timestamped report `zero-aie2-elf-writer-20261204-180209.log`; the uploaded ELF hash was independently recomputed and matched the report.
- **Evidence boundary:** host-side artifact and toolchain validation only. This does not establish Phoenix firmware/tile-loader acceptance, a legal scheduled kernel, overlay generation, ERT execution, DMA or inference. The ELF entry field remains zero and loader entry semantics are not asserted.
- [ ] Next: source-trace Phoenix per-tile ELF loader/entry semantics and compare against a license-safe reference ELF before expanding the writer. Keep hardware command submission gated on a complete Rust-generated overlay/package + ctrlcode/TXN artifact set and separate explicit approval.

**Safety:** no NPU device node, ioctl, BO/HWCTX, firmware action, command submission, DMA or inference was performed by this validation.
