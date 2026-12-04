# ZERO — Current Project Status

**Updated:** 2026-12-04  
**Repository:** `manivelx/zero`  
**Active branch:** `development`  
**Product policy:** shared cross-platform Rust core; CachyOS/Linux adapter only for now; AMD Phoenix XDNA1 only; final neural classification remains on the NPU with no CPU/GPU fallback.

## 2026-12-04 — Phoenix PDI context smoke owner hardware acceptance PASS

Owner report: `zero-pdi-hardware-20261204-162836.log` (owner-local path `~/Downloads/zero-pdi-hardware-20261204-162836.log`).

- **PASS:** `cargo fmt --all -- --check`, all 7 `zero-npu-pdi-smoke` unit tests, Clippy, build, PDI SHA-256 verification and dry-run.
- **PASS:** owner host accepted the exact 43,216-byte PDI fixture (SHA-256 `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`).
- **PASS:** device identity `0000:14:00.1` / `1022:1502`, AIE 1.1, 4 core rows, 5 total columns, 16 core tiles.
- **PASS:** 64 MiB aligned DEV_HEAP mapping, `CREATE_HWCTX` context 1, `CONFIG_HWCTX(CU)` with one PDI and function index 0, and context teardown.
- **Final marker:** `PDI_CONTEXT_CONFIGURED_AND_DESTROYED`.
- The initial exact kernel package revision guard was corrected to accept numeric rebuild revisions within the pinned `6.18.66-*-cachyos-lts` family. The host's 8 MiB shell memlock was handled with a temporary 64 MiB limit on this one test process only. No persistent host configuration changed.
- **Strict boundary:** no command BO, `EXEC_CMD`, instruction dispatch, DMA or inference was performed. Phase 5A (PDI context/configuration) is closed; Phase 5 command execution and Phase 4 Rust-only artifact generation remain open.

## 2026-12-04 — Phoenix NPU1 operand BO source trace and host validator

- Source-traced the pinned IREE default ERT_START_CU producer path: tensor bindings are allocated as SHMEM BOs, each effective address includes root-subview and binding offsets, and the KMQ shim binds the BO range into the EXEC_CMD argument list.
- Confirmed the shim's address-selection rule: use GET_BO_INFO's XDNA address when valid, otherwise the mapped host virtual address. SHMEM cache maintenance and HAL host/device synchronization are explicit in the pinned producer source.
- Extended `zero-amdxdna-abi::iree` to retain parsed operand addresses, reject zero addresses, and validate each address against a caller-supplied live SHMEM BO range. Ctrlcode DEV-BO range validation remains separate.
- **CI #710 PASS** on commit `3992d5e3e606a280369941b88d554e1c3fb78343`: Rust-only policy, formatting, workspace tests (178 passed), Clippy, shell checks, provenance response-file regression and AIE2 reference-encoding regressions.
- **Remaining boundary:** this closes the pinned producer-side source trace and adds host-only structural validation. The actual SHMEM GET_BO_INFO address on the owner's Phoenix host and firmware interpretation remain unverified. No BO was created and no NPU command was submitted.


## 2026-12-04 — owner-side AIE2 ELF32 writer validation

Owner ran `scripts/research/validate-aie2-elf-writer.sh` at `211ee40b5f38c9a4551d01a09a947ba7eb5176bd`. The 248-byte ELF32 little-endian ET_EXEC has EM_AIE `0x108`, EF_AIE_AIE2 `0x02`, one PT_LOAD at `0x2000`, and a 24-byte `.text`. The uploaded ELF SHA-256 independently recomputes to `8c0e7d9ae2cc0e646b3e80deb65e8238b8238b9073fc66d8758b3f2f0c739483`. Peano LLVM-AIE objdump recognized `elf32-aie` and decoded six instructions; all six golden-byte checks passed. Focused Rust tests: 18/18 ELF + 14/14 encoder; Clippy passed.

**Boundary:** this is host-side ELF serialization/disassembly evidence only. It does not prove Phoenix tile-loader acceptance, overlay/package completeness, ERT command execution, DMA or inference. The raw ELF entry field is zero; loader start semantics remain unasserted. No hardware access occurred.

## Executive status

ZERO remains a research-stage project, not a usable voice assistant. The existing Rust workspace contains NPU diagnostics and bounded ELF/TXN research readers. Audio capture, VAD, command recognition, intent mapping, policy, skills, IPC runtime and response playback are not yet implemented as an end-to-end product.

The preserved compile-only Phoenix PDI has now passed a narrowly scoped owner hardware configuration test: the host accepted it through CREATE_HWCTX and CONFIG_HWCTX(CU), and the context was destroyed successfully. This does not prove AIE instruction execution, ERT command completion, DMA, or inference; the fixture is not a Rust-generated production artifact.

## Work completed / evidence recorded

| Workstream | Current status |
|---|---|
| Rust workspace and read-only NPU probe | Shared 6.18.66 ABI declarations and metadata probe; CI #327 passed 70 workspace tests plus policy, format, Clippy and shell checks; no NPU inference |
| Phoenix direct Rust ABI | Host-only UAPI, separate ERT validators, IREE NPU1 packet parser with operand-address extraction and SHMEM-range validation, separate ctrlcode DEV-BO range check, bounded source-backed TXN v0.1 writer (WRITE/BLOCKWRITE/MASKWRITE/TCT/DDR_PATCH; synthetic all-five-record byte-exact round-trip; CI #751 passed 189 workspace tests), metadata geometry and lifecycle model; guarded Rust PDI context-smoke binary owner hardware PASS: exact fixture accepted through CREATE_HWCTX and CONFIG_HWCTX(CU), then context teardown; no ERT command/EXEC_CMD/inference |
| Phoenix AIE2 ELF32 | Strict ELF32/AIE2 parser plus bounded one-PT_LOAD ET_EXEC writer; consumes typed AIE2 instruction IR to build `.text`; owner-side Peano LLVM-AIE objdump validation is pending via `scripts/research/validate-aie2-elf-writer.sh`; no symbols, relocations, BSS or proven Phoenix loader acceptance; CI #775 passed 196 workspace tests |
| Phoenix AIE2 DMA descriptors | Source-pinned Rust decoders for shim (8 words), memtile (8 words) and core (6 words); TCT queue-push analyzer attaches decoded descriptor variant and CLI reports encoded fields; ZERO CI #727 passed 182 workspace tests; subsequent ZERO CI #734 passed 184 tests with VLDA.128; ZERO CI #737 passed 186 tests with indexed VLDB.128; Clippy, policy and research regressions pass; no hardware access |
| Phoenix NPU1 cross-compile | Compile-only NPU1 artifact generation completed in isolated research lab |
| CDO payload accounting | 11,488 input words → 10,715 output words; −773 reconciled at aggregate command-count level with zero residual |
| Pinned Bootgen call path | Verified locally at pinned commit `92e09bf`: ParseCdos → cdoseq_to_binary → cdocmd_post_process_cdo; post-process enables auto_align |
| Write compaction | 540 WRITE64 and 300 MASK_WRITE64 conversions account for −840 words |
| Bootgen CDO replay | **BYTE-EXACT PASS** on preserved compile-produced fixture: 42,880-byte replay matches extracted partition; 1,024 semantic commands equivalent; all 35 generated NOPs and placements reproduced; host-only, no hardware access |
| Compiler/standalone binary hashes | IREE compiler executable/shared-library hashes and standalone Bootgen hash recorded separately |
| Embedded Bootgen provenance | Confirmed in both identical `libIREECompiler.so` copies by local ELF symbols and Ninja target/dependency metadata |
| Bootgen source worktree | Pinned HEAD but dirty; four-file diff read and classified; four zero-byte lock-file origins remain unknown |

## Open gates

1. **Embedded Bootgen link chain:** archive/object hashes are now recorded, but the final shared-library link command did not expose archive/object arguments in the initial collector output. The collector now inspects link response files, nested source checkouts and compiler tool identities from both the lab and `PATH`; CI #610 and #622 passed the collector regressions; CI #636 passed both response-file discovery and the synthetic AIE2 reference-encoding probe. The enhanced owner rerun is pending.
2. **Lock-file origin:** four zero-byte `.lock` files remain unexplained. Current metadata and no-live-holder observations cannot identify their historical creator. Preserve them unchanged.
3. **Rust-only compiler:** the owner's existing Peano Clang integrated assembler successfully assembled scalar ADD, vector VADD.16 and dense VMAC, and the matching LLVM-AIE 19 disassembler decoded them. All three emitted byte sequences match the pinned public LLVM-AIE BinaryOutput golden fixtures exactly. The installed toolchain's full source/build provenance is still not matched to the pinned public source snapshot; the local LLVM-AIE checkout is dirty in two X86 files. A bounded Rust encoder now exists for scalar ADD, VADD.16, dense VMAC, VLDA.128 and indexed VLDB.128 (eight vector-load golden fixtures), exposed through a typed `Aie2Instruction::encode_standalone()` entry point. CI #755 passed 190 workspace tests; register-range validation and pinned golden-byte tests pass. It remains limited to six single-slot instruction forms; scheduling, packet composition, broader memory operations, relocations and complete compiler/emitter support remain open. The new one-segment ELF writer still needs owner-side disassembly validation against the existing Peano LLVM-AIE objdump. Local toolchain provenance remains open. No IREE, Bootgen, Peano, Python or C/C++ production dependency is approved.
4. **Operand BO convention:** the pinned IREE default NPU1 ERT_START_CU producer path is now source-traced: tensor bindings are SHMEM BOs, retained in the EXEC_CMD argument list, and passed as the KMQ shim's `get_paddr()` plus effective subview offsets; host/device cache synchronization is explicit. The shim selects GET_BO_INFO's XDNA address when valid and otherwise the mapped host virtual address. The exact SHMEM address returned on the owner's Phoenix host and firmware interpretation remain OPEN; see `research/IREE-PHOENIX-NPU1-COMMAND-ABI.md` §7.
5. **Hardware acceptance:** Phase 5A PDI context/configuration is **OWNER HARDWARE PASS** on 2026-12-04: exact 43,216-byte fixture accepted through CREATE_HWCTX and CONFIG_HWCTX(CU), with successful teardown. Phase 5 command submission/completion, DMA and inference remain unproven; Phase 4 Rust-only artifact generation remains an explicit prerequisite for the production execution path.

## 2026-12-03 — collector revision mismatch and latest owner rerun

The owner verified local repository HEAD `15e899343290c2285cd2a0a2e762f36f2c2b41b7` and reran `bash scripts/research/phoenix-iree-bootgen-provenance.sh`. The collector exited 0 and wrote:

`~/zero-diagnostics/phoenix-iree-bootgen-provenance-20261203-172320.log`

The rerun does **not** close the remaining archive/object/linker-evidence gate. The checked-out script is 4,872 bytes and still invokes the standalone Bootgen executable with `-version` (line 110). It does not contain the newer archive/object inventory or compact final-link-reference sections (3b/3c). The log therefore repeats the earlier syntax error for `-version` and its tail does not establish that the revised collector ran. Exit code 0 reflects the collector's error-tolerant wrapper, not successful completion of every probe.

Owner working tree also contains an unrelated untracked `run-phoenix-npu1-lab.sh`; it was not inspected, modified, staged or removed.

**Revision discrepancy resolved:** the owner's local HEAD was `15e899343290c2285cd2a0a2e762f36f2c2b41b7`, whose collector blob is `fb71e4497416623c5f86d9dc3f825bc7c42e80bc` (4,872 bytes; `-version`; no 3b/3c). The current remote `development` HEAD is now `7068bbab8d111552700bb0236bf325224b125f0a`; its collector blob is `f8ccca7347ea5bb84eb6476d452200be73297e9c` (6,134 bytes) and contains the archive/object inventory, compact link-reference section, and `-help` probe. The owner ran before the later commits were available locally.

**Current decision:** retain the already established IREE shared-library identity, local Bootgen symbols and Ninja dependency evidence recorded in §17. Keep exact `libiree-aie-bootgen.a` / object hashes and compact linker-argument evidence **OPEN** until the owner pulls `7068bbab8d111552700bb0236bf325224b125f0a` and runs the updated collector. No hardware command, firmware action or inference occurred.

## 2026-12-04 — provenance collector rerun reviewed

The owner supplied `phoenix-iree-bootgen-provenance-20261204-132223.log`. The report records the exact compile-produced fixture identities and BIF order, Bootgen submodule HEAD `92e09bf37ea17d7b1f0e102a2548f27fb768651c`, the four tracked source modifications, archive/object hashes, and lock-file metadata. The final-link argument extraction in the first response was empty; this is an evidence gap, not proof that the archive was absent from the final link. No live `lsof`/`fuser` holder was observed for the four zero-byte lock files at collection time, which does not establish historical origin.

The collector's section 3c has since been extended to inspect response-file references from the final shared-library link command and cross-check build-tree response files containing Bootgen symbols or archive names. The enhanced collector is read-only and CI validation plus a fresh owner rerun are pending. Do not alter the lock files or lab artifacts.

## 2026-12-04 — compile-produced Phoenix CDO replay verified byte-exact

Owner reran `scripts/research/compare-phoenix-cdo-fixture.sh` at local HEAD `c126bc529ed137ee8434a1e9d29ee57587fb25f1` against the preserved compile-produced CDO inputs in exact BIF order and extracted `aie_image.0.0.bin`.

- **PASS:** bounded Rust replay produced 42,880 bytes, exactly matching the extracted 42,880-byte merged CDO (`byte_exact=true`).
- **PASS:** semantic comparator matched 1,024 input and 1,024 output commands; DMA payload total was 6,848 words on both sides.
- **PASS:** all 35 generated NOP padding records were reproduced at their exact positions (16 one-word pads in input 0; 16 three-word and 3 one-word pads in input 1). Existing source NOPs remain preserved.
- **Fixture identity:** merged CDO SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`; report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`.
- **CI:** push workflow #596 / run `47295515553` completed successfully for this documentation/replay checkpoint.
- **Scope:** this proves the bounded Rust replay for this exact fixture and admitted command subset, not a general Bootgen implementation or complete CDO specification. It does not prove firmware acceptance, command execution or inference. No device node, ioctl, firmware, BO/HWCTX, command submission or inference was used.

## Safety and product invariants

- Do not change the kernel, amdxdna driver, firmware, boot configuration, system permissions or desktop configuration as part of this research.
- No firmware, driver, kernel, boot, or persistent permission/configuration changes. A single fixture-bound PDI context smoke (DEV_HEAP + CREATE_HWCTX + CONFIG_HWCTX(CU) + teardown) is separately authorized for this host; no command submission, tile execution, DMA or inference is authorized by that smoke.
- Do not weaken the owner's NPU-only/no-fallback requirement based on the audit's alternative CPU-baseline recommendation.
- Keep generated CDO/PDI/ELF binaries and external compiler outputs outside the repository.
- Treat compile success, device enumeration and metadata GET_INFO as distinct from inference proof.

## Canonical detail

- [Development plan](development/PLAN.md)
- [Development checklist](development/CHECKLIST.md)
- [Owner decisions](USER-DECISIONS.md)
- [Phoenix CDO/PDI/Bootgen investigation](research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md)
- [Phoenix IREE/Bootgen linked provenance results](research/PHOENIX-IREE-BOOTGEN-PROVENANCE-RESULTS-2026-12-03.md)
- [Phoenix/NPU1 cross-compilation and binary provenance](research/PHOENIX-NPU1-CROSS-COMPILATION.md)
- [NPU research ledger](NPU-RESEARCH.md)
- [AMD XDNA1 6.18.66 Rust ABI and memory-lifetime design](research/AMDXDNA-6.18.66-RUST-ABI-DESIGN.md)
- [AMD XDNA1 resource ownership and teardown model](research/AMDXDNA-RESOURCE-LIFETIME-MODEL.md)
- [Rust-only Phoenix artifact pipeline feasibility](research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md)
- [IREE Phoenix NPU1 command and ctrlcode ABI](research/IREE-PHOENIX-NPU1-COMMAND-ABI.md)

## 2026-12-03 — automated Phoenix NPU inventory collector

Added `scripts/diagnostics/zero-npu-feasibility.sh` and `docs/diagnostics/PHOENIX-NPU-FEASIBILITY-COLLECTOR.md`. The collector gathers host, PCI/sysfs, driver, firmware, device-node permissions, installed runtime/package, Rust probe and kernel-log evidence into one timestamped report under `~/zero-diagnostics/`. It can optionally install a weekly systemd **user** timer; no timer is installed automatically.

**Current status:** implementation committed; owner-side execution and report review are pending. The collector is designed to be read-only and does not open `/dev/accel`, issue ioctls, run XRT device enumeration, build/download/install anything, or execute inference. Its output is inventory evidence only and cannot close P0-C or prove NPU command execution.

## 2026-12-03 — owner Phoenix feasibility inventory reviewed

Owner ran the one-shot collector from local branch `development`; report: `~/zero-diagnostics/zero-npu-feasibility-20261203-175127.log`. Local checkout HEAD at collection: `7202b8d75707110c15e8a914602f1b98a0abfe68`. The untracked `run-phoenix-npu1-lab.sh` remains untouched.

**P0-A inventory: PASS for device discovery; runtime path still incomplete.** Report confirms Ryzen 7 8700F, running kernel `6.18.66-1-cachyos-lts`, Phoenix PCI `0000:14:00.1` / `1022:1502`, VBNV `RyzenAI-npu1`, sysfs firmware `1.5.2.380`, loaded/bound `amdxdna`, accelerator node `/dev/accel/accel0`, and runtime status `suspended` at collection time. The existing Rust probe ran only in its default sysfs-only mode. The report performed no ioctl or inference.

**Runtime inventory:** no XRT/XDNA userspace packages, `xrt-smi`, `xbutil`, `xrt-info`, or matching shared libraries were found. This rules out using an already-installed XRT runtime on this host; it does not rule out the researched direct Rust ioctl path. Do not install XRT or introduce its C++ runtime as a workaround under the current production policy.

**Permissions observation:** `/dev/accel/accel0` is `root:render` mode `0666`; the owner is not in the `render` group, but world read/write bits currently grant access. This is broader than group-only access. Record for security review; do not chmod/chown or add groups as part of this phase.

**Other observations:** `lspci` reports a libkmod resource warning but still identifies the device and `amdxdna` binding. The kernel-log filter in the first collector version also matched unrelated `input` messages because the substring `npu` occurs inside `input`; a boundary-aware filter has now been committed. The firmware directory contains both 1.5.2.380 and 1.5.5.391, but sysfs reports 1.5.2.380 as the running firmware. No firmware change is proposed.

**Next gate:** classify the direct Rust execution path against the exact 6.18.66 host ABI and inspect device permission policy. The prior ABI research already compared eight relevant CachyOS source files to upstream v6.18.66; the GEM mmap and AIE2 scheduler changes relative to 6.18.65 must be reflected in any implementation. No NPU command submission or inference is authorized by this inventory.

## 2026-12-03 — Phoenix 6.18.66 Rust ABI model verified

- Added dependency-free crate `zero-amdxdna-abi` with x86_64 Linux `repr(C)` declarations, compile-time size/alignment guards, exact ioctl request-number tests, and source-private ERT opcode/header declarations.
- Refactored `zero-npu-probe` to use the shared `GetInfo`, `AieMetadata` and `AieTileMetadata` types; the probe's only hardware operation remains the previously approved metadata GET_INFO query.
- CI run [#304](https://github.com/manivelx/zero/actions/runs/47124778293) passed Rust-only policy, formatting, workspace tests, fail-closed NPU policy tests, Clippy and diagnostic shell syntax. Commit: `5804f1bd6e236edd000db63b06e37e8bfe797bef`.
- Exact 6.18.66 GEM/HMM VMA behavior and AIE2 scheduler teardown are recorded in `research/AMDXDNA-6.18.66-RUST-ABI-DESIGN.md`.
- **Evidence boundary:** this validates host-side ABI declarations only. No BO, hardware context, CU configuration, EXEC_CMD, firmware acceptance or inference was tested.

**Next engineering gate:** design and test a host-only resource ownership/teardown state model, then continue Rust-only Phoenix artifact/compiler research. Hardware command submission remains blocked by the missing Rust-only emitter/artifact and separate owner-approval gates.

## 2026-12-03 — ERT_START_NPU structural validation

- Added a pure Rust host-side validator for the single-CU ERT_START_NPU packet shape consumed by the pinned 6.18.66 driver.
- It checks command-BO bounds (32 KiB), header reserved bits/opcode/count, single CU-mask shape, configured-CU index, exact 156-byte payload, non-zero instruction address/size and property-count bounds.
- The exact 156-byte requirement is derived from the 16-byte START_NPU prefix plus the 35 u32 words copied into the fixed firmware payload by the kernel. The validator is deliberately stricter than the kernel's diagnostic-only short/oversize check, which still performs the fixed-size copy.
- Synthetic malformed/valid packet tests are host-only. No packet was submitted and no firmware behavior is claimed.
- CI run [#308](https://github.com/manivelx/zero/actions/runs/47126413603) passed Rust-only policy, formatting, workspace tests (44 passed), fail-closed NPU policy tests, Clippy and shell syntax.

**Next engineering gate:** a host-only resource ownership/teardown state model and the still-blocked Rust-only Phoenix artifact/emitter path. Hardware submission remains NO-GO pending artifact readiness and separate owner approval.

## 2026-12-03 — host-only resource lifetime model verified

- Added dependency-free-in-production-source Rust crate `zero-amdxdna-lifecycle`, using the pinned ABI limits, to model device-session, one-per-client heap, HMM mapping, DEV BO, configured PDI, hardware-context, command/argument BO and submitted-job dependencies.
- The model blocks release while dependents exist; jobs remain leased until completion or confirmed successful context teardown; context cannot be released before Destroyed; submissions require a configured CU/PDI.
- Failure-path tests cover in-flight release rejection, context quiesce/cancel, reverse teardown, cross-device resources, heap uniqueness, argument/CU limits and wrong resource kinds.
- CI run [#313](https://github.com/manivelx/zero/actions/runs/47128239812) passed 54 workspace tests; follow-up [#314](https://github.com/manivelx/zero/actions/runs/47128555388) passed 55 workspace tests plus Rust-only policy, formatting, Clippy and shell checks.
- This is an in-memory design model only. It does not open the NPU, issue ioctls, mmap memory or submit commands.

**Next engineering gate:** continue the Rust-only Phoenix model/artifact compiler investigation. Hardware command submission remains blocked until a compliant artifact/emitter path is proven and separately approved.

## 2026-12-03 — ERT command paths and Rust-only compiler feasibility

- Added separate host-only structural validators for `ERT_START_CU` (AIE2 execute-buffer path; fixed 76-byte driver copy with zero-filled undeclared tail) and `ERT_START_NPU` (DPU-style path; fixed 156-byte payload). They are not interchangeable and do not prove firmware acceptance.
- Added a DEV BO range check for the START_NPU instruction address and modeled the logical ctrlcode/instruction BO separately from the context-retained PDI overlay BO.
- Added the read-only `QUERY_HW_CONTEXTS` UAPI structure for future submission/completion/error telemetry; no query was executed.
- Added metadata-backed CreateHwctx geometry validation. ZERO's model requires verified metadata before deriving `num_tiles`; the pinned driver itself also populates metadata during device initialization, so a separate GET_INFO call is not asserted to be universally mandatory.
- Reviewed the MIT/Apache-licensed RLX reference. Its Rust AIE-MLIR emitter still invokes a native C++ Peano/aiecc compiler; its direct ioctl path is reported parked on Phoenix NPU1 due to accepted-but-uncompleted commands. This is a third-party report on a different kernel baseline, not a reproduced ZERO result. No code or dependency was adopted.
- CI [#322](https://github.com/manivelx/zero/actions/runs/47132113167) passed Rust-only policy, formatting, fail-closed NPU tests, Clippy, shell syntax and 64 workspace tests.
- Full analysis: [RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md](research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md).

**Next gate:** decode the complete XAie TXN operation semantics in the compiled VMFB and continue Rust-only AIE2 instruction/ELF/CDO/PDI emitter research. The default IREE Phoenix NPU1 ERT_START_CU packet path is now source-traced; hardware command submission is not authorized or implied.

## 2026-12-03 — IREE Phoenix NPU1 command and ctrlcode ABI source-traced

- Pinned the IREE AMD-AIE producer/runtime source to fddfec1be6ceefbdb890079d957947dfa1fe0848, matching the producer commit recorded for the compile-only Phoenix artifact investigation.
- Identified the default npu1_4col runtime dispatch as ERT_START_CU (opcode 0), with selector 3, ctrlcode DEV-BO address, ctrlcode size in u32 words and u64 I/O binding addresses. The XAie serialized transaction is the ctrlcode; the overlay PDI is a separate context/CU resource.
- Distinguished the optional ERT_CMD_CHAIN / ERT_START_NPU path: pinned IREE source comments limit its AIE aperture/BD patch implementation to npu4 / AIE2P_STRIX_B0; it is not the Phoenix NPU1 default path.
- Reconciled IREE's 4096-byte zero-initialized CMD BO with the pinned Linux v6.18.66 driver's fixed 19-u32 / 76-byte ERT_START_CU payload copy after the CU-mask word.
- Added host-only zero-amdxdna-abi::iree parser and ctrlcode DEV-BO range validator. The parser checks selector, address, word count, packet layout, command BO size and fixed-copy padding. Synthetic tests are host-only.
- CI #327 passed all 70 workspace tests, Rust-only policy, formatting, Clippy and shell checks. No device open, BO allocation, HWCTX/CU configuration, EXEC_CMD, firmware interaction or inference occurred.
- Full evidence: [IREE-PHOENIX-NPU1-COMMAND-ABI.md](research/IREE-PHOENIX-NPU1-COMMAND-ABI.md).

**Next gate:** decode the full XAie TXN operation semantics used by the compiled VMFB and complete the Rust-only TXN/ELF/CDO/PDI emitter research. Hardware submission remains blocked.

## 2026-12-03 — XAie TXN source revision pinned

- The IREE parent source commit fddfec1 records the aie-rt submodule gitlink at a6196ebd905ceaf92cabc2e594017fa11b9e4323.
- The pinned aie-rt source confirms the 16-byte XAie_TxnHeader field layout, the opcode family, and WRITE32/MASKWRITE32/BLOCKWRITE32/custom record headers. BLOCKSET is serialized as BLOCKWRITE.
- ZERO's bounded reader currently supports WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH; unsupported opcodes remain rejected. The source pin does not prove that the local build used a clean copy of this submodule.
- Remaining evidence: verify the local aie-rt submodule checkout/dirty state and inspect the actual compiled VMFB transaction runlist. The owner-side full provenance report has not yet been reviewed in this conversation.


## 2026-12-03 — current remote continuation checkpoint

- Reviewed branch: `development`; HEAD at review time: `cdc0df8a2181a758d79a010d7ea89f4849e66f76`.
- Latest push CI: #329 / run `47135574263`, completed successfully; configured Rust policy job passed.
- XAie transaction producer provenance: IREE parent `fddfec1be6ceefbdb890079d957947dfa1fe0848` pins `Xilinx/aie-rt` at `a6196ebd905ceaf92cabc2e594017fa11b9e4323`. This is a source pin, not proof of the local compiler's submodule checkout or worktree state.
- The uploaded continuation note did not contain the complete updated provenance collector log, compile-only VMFB or extracted transaction runlist. These artifacts remain required before claiming local artifact provenance or full TXN stream coverage.
- **Next exact task:** inspect the owner-supplied updated collector output and `npu1_4col` VMFB runlist; compare all TXN records against the pinned aie-rt source and confirm the actual local submodule revision/cleanliness.
- **Other open work:** hash exact embedded Bootgen archive/object inputs and link evidence; establish lock-file origin; map every Bootgen-added NOP to following-command alignment; replay the pinned CDO transformation byte-for-byte and compare command semantics; research a fully Rust-only Phoenix AIE2 emitter/compiler.
- **Evidence boundary:** no device open, BO/HWCTX/CU/EXEC_CMD, firmware operation or inference. No host configuration or system files changed. IREE/Bootgen/Peano are isolated research tooling only; ZERO production remains Rust-only and inference remains Phoenix NPU-only with no fallback.
 

## 2026-12-03 — XAie TXN 64-bit register-offset correction

A source audit of the pinned `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323` found that `XAie_Write32Hdr` and `XAie_MaskWrite32Hdr` both declare `RegOff` as `uint64_t`. Their serializer functions assign the complete `Cmd->RegOff` value directly. ZERO's earlier read-only parser had incorrectly treated the upper 32 bits as a reserved-zero word and exposed the address as `u32`.

Corrected `crates/zero-aie-txn/src/lib.rs`:
- WRITE32 and MASKWRITE32 now decode and preserve the full 64-bit `RegOff`.
- Removed the invalid upper-half zero checks; the record-size and actual padding checks remain.
- Synthetic fixture tests now use non-zero upper 32-bit register offsets for both record types and assert exact 64-bit values.
- BLOCKWRITE remains a distinct source-defined layout with a 32-bit `RegOff`; it was not changed.

Commit `c6de6b382f6ca1021f14365eb982b861d3bce75b` contained an intermediate malformed edit and its CI #331 attempt failed at formatting/parsing. This was corrected in `0037cdb287d27c3519888cd13af3bbdcde3c9cb5`. CI #332 / run `47148157591` passed all configured checks: Rust-only policy, `cargo fmt`, `cargo test --workspace --locked`, Clippy with warnings denied, and shell syntax. This verifies host code only, not the owner's actual VMFB stream or firmware behavior.

The correction is grounded in the pinned aie-rt struct definitions and serializer assignment. The actual compile-only VMFB and local submodule cleanliness are still required before claiming the local emitted transaction stream has been fully validated.

## 2026-12-03 — Phoenix TXN serializer audit and BLOCKWRITE hardening

A source-only audit reconciled the bounded Rust TXN reader against the pinned MLIR-AIE compiler encoder, its pinned aie-codegen serializer, and the IREE parent-recorded aie-rt submodule.

- Confirmed WRITE32/MASKWRITE32 zero-padding assumptions against the compiler encoder's zero-filled vector growth and aie-codegen's explicit structure `memset`; confirmed the aie-rt transaction buffer allocation/growth path also zero-initializes padding.
- Confirmed the compiler's BLOCKWRITE coordinate word uses only its low 16 bits. The reader previously retained non-zero upper reserved bits; it now rejects them and has a dedicated regression test.
- Preserved the prior 64-bit WRITE32/MASKWRITE32 register-offset correction.
- Added `docs/research/PHOENIX-TXN-SERIALIZER-RECONCILIATION.md`, which records the producer-specific scope. The reader is not advertised as a generic decoder for arbitrary XAie serializer variants.
- Pushed code at `09d1ad43408fe96035ab0b111da5e1f2274847d6`. CI #340 / run `47150509832` passed Rust-only policy, formatting, fail-closed NPU policy tests, Clippy and diagnostic shell syntax.
- Source-traced the pinned IREE `PDIR` FlatBuffer schema: `asm_instr_runlists` contains nested u32 runlists, while PDI blobs are separate fields. This is the concrete host-only extraction path for the compiled transaction stream.

**Next exact owner gate:** run the generated read-only Phoenix evidence-bundle script and upload its archive. It gathers the actual VMFB/PDIR/PDI/CDO/ELF outputs, hashes, ZERO/IREE/aie-rt/Bootgen revisions and dirty states, plus the updated Bootgen provenance report. Then inspect the real PDIR/VMFB runlist and validate the corrected parser against that exact artifact.

**Evidence boundary:** CI and source audits validate host code and producer layouts only. No NPU command, firmware operation or inference was performed. Hardware submission remains blocked and separately approval-gated.

## 2026-12-03 — direct compiler runlist ingestion

A deeper trace of pinned `AIETarget.cpp` established the exact intermediate used to build the PDIR runlist:

- The compiler writes `<entry-point>.npu_inst.txt` under the executable dump/work directory.
- `loadUInt32ArrayFromFile` reads one hexadecimal u32 per line; that exact vector is inserted into `asmInstrs2d`, then `asmInstrConverter`, and serialized into `asm_instr_runlists`.
- The corresponding raw `.pdi` is loaded separately into the PDIR FlatBuffer's PDI field. The PDIR/VMFB is not the same thing as the raw PDI or TXN stream.
- Added Rust-only `decode_hex_words` and updated `inspect-txn` to accept `.npu_inst.txt` directly. It converts the words to little-endian bytes and invokes the existing bounded parser. Invalid/blank lines and u32 overflow are rejected.
- Added regression tests for little-endian conversion, malformed text and full compiler-text-to-parser integration. CI #353 / run `47152223164` passed; the TXN crate has 14 tests and the workspace has 74 passing tests. CI #350–#352 passed the status, checklist and plan documentation updates.
- Updated `docs/research/IREE-PHOENIX-NPU1-COMMAND-ABI.md` with the pinned compiler source path and the direct `.npu_inst.txt` validation route.

**Next exact owner gate:** run the attached `ZERO_Phoenix_Owner_Evidence_Bundle.zip` script after pulling the latest `development` branch. It collects `.npu_inst.txt`, VMFB/PDIR/PDI/CDO/ELF artifacts, hashes, local source/submodule states and the updated provenance report; it also runs ZERO's host-only Rust TXN inspector on each collected `.npu_inst.txt` using offline Cargo in an isolated temporary target directory. Upload the resulting timestamped archive.

**Evidence boundary:** the compiler source proves how the intermediate feeds the PDIR builder; CI proves the Rust decoder and inspector build/test. The real owner artifact still needs reinspection against the latest parser. No IREE runtime, NPU device, ioctl, BO/HWCTX/CU, command submission, firmware action or inference is performed by this work.



## 2026-12-04 — owner verification of complete AIE2 shim BD fields

The owner validated the complete source-pinned shim BD decoder and inferred d2 extent against the recovered compiler-produced PDIR at development HEAD `bd29018cf7095cd59f64fa57f6360a471d4c25fd`. All 12 shim queue-push candidates had valid BD-pool membership, exact preceding 32-byte/eight-word BLOCKWRITE configuration, raw descriptor words and complete decoded `BD_FIELDS`. The three TCT ranges had zero missing tiles and zero missing token pushes.

The inferred d2 extents are 1 for S2MM channel 0, 2 for MM2S channel 0 and 1 for MM2S channel 1; only MM2S channel 0 has a d2 stride of 16 address-generation granules. This remains a lowering-derived inference, not an explicit BD field. Formatting, locked workspace tests, all-features Clippy, Rust-only policy and diagnostic shell syntax passed. The recovered PDIR SHA-256 and the existing untracked local lab script SHA-256 were unchanged.

Owner report: `zero-aie2-shim-bd-fields-validation-20261204-120311.txt`. This closes static owner-side descriptor-field validation only. No BO/HWCTX, firmware command, command submission, DMA execution or NPU inference occurred; firmware acceptance and execution safety remain unproven.


## 2026-12-04 — strict Rust CDO v2 parser foundation

Added `zero-phoenix-artifact::parse_cdo_v2`, a dependency-free, host-only parser for the fixture's observed WRITE, MASK_WRITE, DMA_WRITE and NOP command subset. It validates the CDO v2.0 header, length/checksum, command bounds and write-family arities; retains source offsets/opcodes/raw arguments; and normalises 32-/64-bit write variants for later semantic comparison. Unknown opcodes fail closed.

**Status: IMPLEMENTED; CI VALIDATION PENDING.** The parser is not a general CDO implementation and does not yet replay Bootgen's per-input auto-alignment or classify generated NOPs. The owner-supplied collector report from 2026-12-04 is still required to verify the exact fixture hashes, BIF order and output identity before running the parser against the real artifacts. No PDI/CDO binary was added to the repository and no hardware operation was performed.

Parser CI-verified commit: `2cd9d0fd7a7b804717edd4bf14c6b9776e18c3e4` (CI #561). One-shot validation helper: `scripts/research/validate-phoenix-cdo-parser.sh`; the owner's earlier run exposed the export-line defect and test fixture issue, now fixed. Owner-side rerun against corrected HEAD and full provenance report review remain pending.


## 2026-12-04 — owner IREE/Bootgen provenance received; real CDO comparison staged

The owner supplied the latest provenance collector report (phoenix-iree-bootgen-provenance-20261204-132223.log) and corrected parser validation report (zero-phoenix-cdo-parser-validation-20261204-132222.log). Both owner commands exited 0. The parser report confirms 156 workspace tests, formatting, all-feature Clippy and Rust-only policy pass at local HEAD ebd0d441147c9b2c2a480097109cf5f3744e841c. This is host-only validation, not real CDO fixture parsing.

**Important fixture identity distinction:** the compile-produced BIF under output-compile/dumped-executables/design.bif names the authoritative four input files in this exact order: aie_cdo_elfs.bin, aie_cdo_init.bin, aie_cdo_switches.bin, aie_cdo_enable.bin. Their sizes are 23,568 / 16,480 / 5,640 / 344 bytes and hashes are recorded in the collector. The associated design.pdi is 43,216 bytes (SHA-256 22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c); extracted aie_image.0.0.bin is 42,880 bytes (SHA-256 1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f). This partition is the merged CDO candidate for the next comparator.

The report also contains a second, smaller four-file set under IREE's runtime test executable directory, with its own BIF and 8,624-byte PDI. These are distinct test fixtures and must not be mixed with the compile-produced output-compile files. The new comparison runner deliberately selects the compile-produced set and its extracted partition.

**Bootgen provenance:** the embedded Bootgen source checkout is at pinned commit 92e09bf37ea17d7b1f0e102a2548f27fb768651c, but has four tracked source modifications and four zero-byte .lock files. All four lock files had no live lsof/fuser holder at collection; that does not establish their historical creator. The collector recorded the Bootgen static archive libiree-aie-bootgen.a (177,054 bytes; SHA-256 adaa4414f52cf6727d96cda2d9cc8a069fdea13abb49aaf08cbe5ee1d461a444) and the object inventory/hashes. The compact final shared-library linker-argument extraction emitted empty Bootgen-argument lists, so exact final link inclusion still needs direct confirmation. Standalone Bootgen is a separate v2024.1 executable (SHA-256 87ba042056bc3ae7296a6167116826f756417df53973e6fcae42b66f41fa619c); it is not evidence that this executable produced the embedded compiler output.

**New implementation:** added zero-cdo-inspect and scripts/research/compare-phoenix-cdo-fixture.sh. The tool parses the four BIF-ordered inputs and extracted merged partition, prints opcode/NOP/DMA payload inventories, then compares non-NOP semantic command streams. It intentionally does not claim NOP attribution or byte-exact Bootgen replay. CI and owner execution of this new fixture runner remain pending.

**Next gate:** owner pulls latest development and runs bash scripts/research/compare-phoenix-cdo-fixture.sh; review the complete report. If the bounded parser encounters unsupported opcodes, expand it only from the exact artifact and pinned Bootgen source. Then implement per-input auto-align replay and prove each generated NOP's following-command alignment; only after that attempt byte-for-byte output reproduction.

**Safety:** no NPU device, driver, firmware, ioctl, BO/HWCTX, command submission or inference was accessed or performed. Existing local lab script and external artifacts remain untouched.


## 2026-12-04 — CDO fixture inspector CI verified

The new host-only inspector and comparison runner are now CI-verified at development HEAD 6c1a9cf4a23f7c0676a658cb859ae905df153cc0. GitHub Actions run #574 (47293501686) passed Rust-only policy, formatting, the full locked workspace test suite, all-target/all-feature Clippy and diagnostic shell syntax. The earlier transient failures exposed and fixed a partial-move error, a Clippy ptr_arg warning and a rustfmt import layout; no failed state remains at this HEAD.

The actual owner-side compile-produced CDO fixture comparison is still pending. CI compiles/tests the inspector but cannot access the preserved lab artifacts. No hardware access or inference occurred.


## 2026-12-04 — real CDO semantic comparison passed; exact replay ready for owner rerun

The owner ran the host-only Rust parser/comparator against the exact compile-produced four-file BIF input set and extracted merged CDO partition. The BIF order was `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`. The four inputs and merged output each contain 1,024 semantic commands; the comparator reports `equivalent=true`. DMA payload words match at 6,848. The comparison excludes NOP records, so it does not yet prove their placement or alignment cause.

The actual NOP inventory is 188 input records versus 223 output records: 35 additional records / 67 words. Added a source-pinned Rust replay for Bootgen 2024.1's CDO v2 auto-align path. It processes each input from its own five-word header position, compacts 64-bit write forms where possible, preserves source NOPs, models DMA_WRITE alignment and NPI scalarization, merges processed bodies in BIF order, and emits an event trace for every generated padding NOP. The fixture inspector now compares replayed bytes directly with the extracted partition.

**CI: PASS.** GitHub Actions #586 / run 47294504399 passed formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax at `ced0f0fd0da31a4cd7bef0f75965b8c16e42f521`. Synthetic tests include per-input position reset and auto-align replay idempotence.

**Next owner action:** pull latest `development` and rerun `bash scripts/research/compare-phoenix-cdo-fixture.sh`. Upload the newest `zero-phoenix-cdo-fixture-comparison-*.log`. The remaining acceptance criterion is `byte_exact=true` with the replay event trace accounting for the generated NOPs. Until then, do not claim byte-exact Bootgen reproduction.

All work remains host-only. No NPU device node, ioctl, firmware operation, BO/HWCTX creation, command submission, DMA execution or inference was performed. The existing untracked `run-phoenix-npu1-lab.sh` and preserved lab artifacts were not modified.


## 2026-12-04 — first real replay failure analyzed; non-NPI DMA tail bug corrected

The owner's first replay run at HEAD `0d9967a98c44625214260c6d662c38dce4ade61c` retained a successful semantic comparison (1,024 input and output commands; `equivalent=true`) but failed byte equality: replay 44,416 bytes, expected 42,880 bytes, first difference at byte 12. The generated NOP count matched the 35-record increase, but the one-word/three-word NOP distribution did not.

Pinned-source inspection of `cdo-binary.c::encode_v2_cmd` found a concrete replay bug: Bootgen's trailing 1–3 word scalarization (`count2 = count & 3`) occurs only inside the NPI address-window branch. The Rust replay had applied it to non-NPI DMA_WRITE commands too, emitting extra scalar WRITE records and shifting later alignment positions. Corrected the tail handling to be NPI-only and added a regression test that preserves a five-word non-NPI DMA payload as one DMA_WRITE.

**CI PASS:** GitHub Actions #593 / run 47295424133 passed formatting, locked workspace tests, all-target/all-feature Clippy, Rust-only policy and diagnostic shell syntax at `53f12b6442babcc5b9c398b2f3fa98cd23cd1ef0`.

**Next owner gate:** pull current `development` and rerun `bash scripts/research/compare-phoenix-cdo-fixture.sh`. Check the 42,880-byte target, NOP histogram, and `byte_exact=true`. Do not claim exact replay until the real output matches byte-for-byte.

No device, ioctl, firmware, BO/HWCTX, command submission, DMA execution or inference was performed.


## 2026-12-04 — latest owner compiler provenance and AIE2 reference probe

Owner ran the combined validation at `07edcacc8b41ad290c0e5be49e60fc3ec45c5dcf`.

- **Provenance collector:** exit 0; report `phoenix-iree-bootgen-provenance-20261204-141023.log`. Review individual sections before considering final-link provenance fully closed.
- **AIE2 reference probe:** BLOCKED, not an encoding mismatch. The selected `/usr/bin/llvm-mc` is LLVM 23.1.5 and lists only AArch64 as a registered target. It rejects `aie2` before assembling any instruction. No ADD/VADD/VMAC local object bytes or disassembly were generated.
- **Next:** inspect the full provenance report's local LLVM/Peano checkout inventory and locate an already-built AIE-enabled `llvm-mc` plus matching `llvm-objdump`. Verify revision, hashes, build IDs and version; do not install or rebuild. If no such tools exist, retain the local-reference gate as blocked and develop the bounded Rust encoder against immutable public LLVM-AIE golden fixtures, clearly labelled as source-verified rather than local-toolchain-verified.
- **Safety:** no system/lab changes, device access, ioctl, firmware action, BO/HWCTX, command submission or inference.

The existing CDO fixture gate remains closed for the preserved 42,880-byte compile-produced fixture at report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`; this new probe does not reopen it.


## 2026-12-04 — Peano LLVM-AIE toolchain discovery

The owner's read-only audit `zero-aie2-toolchain-audit-20261204-142252.log` found an existing target-enabled reference toolchain under `phoenix/peano/llvm-aie/bin`:

- `llc` 19.0.0: registered targets include `aie2`; SHA-256 `ef4d258df8eb1f2ef8b2dd68d7baed47990c16e4eb0f2a9223706e489e09a815`.
- `llvm-objdump` 19.0.0: registered targets include `aie2`; SHA-256 `9887d6fde07b9ab524351a8db83be94e6e10cf14e986d6f0445c46d50f16f860`.
- `clang` 19.0.0 is present from LLVM-AIE revision `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; integrated assembler AIE2 support is not yet verified.
- No `llvm-mc` exists. The separate LLVM 23.0.0git `llvm-objdump` candidates register only x86/x86-64 and are unsuitable for AIE2.
- LLVM-AIE source checkout is dirty in two X86 files. Preserve its state; no rebuild or cleanup is authorized by this research step.

**Next gate:** run the new offline clang integrated-assembler probe with target triple `aie2-none-unknown-elf`, then inspect AIE2 disassembly and compare raw bytes against pinned public BinaryOutput fixtures. Until those bytes match, local reference encoding remains unverified. This does not change ZERO's Rust-only production policy. No hardware operation occurred.


## 2026-12-04 — owner AIE2 integrated-assembler and golden-byte comparison

The owner ran `scripts/research/probe-phoenix-aie2-clang-integrated-assembler.sh` after pulling development to `192ea84a66fb77eb85d325b1f9f8e8d83a30d85d`. Report: `zero-phoenix-aie2-clang-assembler-20261204-142540.log`.

- **PASS — integrated assembler:** existing Peano Clang 19.0.0 accepted `--target=aie2-none-unknown-elf` and assembled all three instructions; exit 0.
- **PASS — matching disassembler:** the LLVM-AIE 19.0.0 `llvm-objdump` recognizes the object as `elf32-aie` and decodes all three instructions, plus the assembler-emitted trailing `nopx`.
- **PASS — scalar ADD golden bytes:** `add r5, r3, r2` emitted `99 20 ca 10`, exactly matching `llvm/test/CodeGen/AIE/aie2/BinaryOutput/alu.mir` at public reference commit `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64`.
- **PASS — vector VADD.16 golden bytes:** `vadd.16 x4, x5, x6` emitted `39 2b 00 1a`, exactly matching `BinaryOutput/vector-alu.mir` at that same pinned reference commit.
- **PASS — dense VMAC golden bytes:** `vmac cm5, cm6, x4, x5, r9` emitted `09 54 11 4b`, exactly matching `BinaryOutput/vector-alu.mir` at that same pinned reference commit.
- Tool identities remain recorded: Clang SHA-256 `31805882eac7039e013cb9cf687b2be274a68be55b3dd62c0786e5b9d7146ed5`, Build ID `f3d90cfb80e278b8b72f0c489a31a60e30bb8143`; objdump SHA-256 `9887d6fde07b9ab524351a8db83be94e6e10cf14e986d6f0445c46d50f16f860`, Build ID `234e3594d176cb4650ced51b272cd2e85267c71f`.
- **Still open:** local LLVM-AIE source checkout is revision `31d2aa6e9f865e4e2a567252244e033a381a1ba1`, dirty in two X86 files; the enhanced compiler/Bootgen provenance report still needs review to establish the full final-link/source/tool chain. Exact byte agreement does not prove source-revision identity or full compiler reproducibility.
- **Next engineering step:** implement a small dependency-free Rust encoder for only these three single-slot 32-bit instruction forms, with exhaustive operand-range validation and golden-byte unit tests. Keep VLIW composite packet generation, scheduling, memory operations, relocations, ELF/CDO/PDI generation and hardware execution as separate gates.

**Safety boundary:** host-only assembly/disassembly. No device node, ioctl, firmware, BO/HWCTX, command submission or inference was used. No lab artifact, source checkout, compiler installation or system configuration was modified.


## 2026-12-04 — first Rust-native AIE2 single-slot encoder implementation

Added workspace crate `zero-aie2-encode` (no external dependencies; `#![forbid(unsafe_code)]`) with three bounded encoders:

- `encode_add(dst, src0, src1)`: scalar GPR r0..r31, AIE2 scalar ALU slot.
- `encode_vadd_16(dst, src0, src1)`: vector x0..x15, AIE2 move slot, fixed VADD.16 operation/size fields.
- `encode_vmac_dense(dst_cm, acc_cm, src0_x, src1_x, control_r)`: dense integer CM accumulators cm0..cm8, X registers x0..x15, scalar control GPR r0..r31.

The crate has golden-byte unit tests for the exact three owner-verified instructions, operand-range rejection tests, and fixed four-byte little-endian output tests. Its encoding field layouts were transcribed from the pinned LLVM-AIE TableGen definitions at `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64` and checked against the owner's local Clang/objdump golden-byte report.

**Explicitly out of scope:** arbitrary opcode decoding, instruction scheduling, multi-slot VLIW packet construction, memory/load/store operations, relocations, ELF/CDO/PDI generation, compiler/runtime integration, device access and inference. This is the first bounded encoder slice, not a complete AIE2 compiler.

Workspace membership and `Cargo.lock` were updated. Owner-side validation is now required: `cargo fmt --all -- --check`, `cargo test -p zero-aie2-encode`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and the repaired synthetic AIE2 probe regression. No hardware access is involved.


## 2026-12-04 — guarded Phoenix PDI context smoke implementation

Added the dependency-free Rust binary crate `zero-npu-pdi-smoke`. It verifies the exact preserved PDI fixture by size and SHA-256, then (only with `--confirm-pdi-load`) checks the expected 6.18.66 kernel/device/driver, queries AIE geometry, requires the npu1_4col 4×4 core grid, checks the existing memlock limit, maps the 64 MiB DEV_HEAP at 64 MiB alignment, creates one hardware context, configures one CU with the PDI and function index 0, and destroys the context.

The runtime parameters are source-matched to the pinned IREE AMD-XDNA KMQ reference at `fddfec1be6ceefbdb890079d957947dfa1fe0848`; the C++ reference is not included or linked. CI #688 passed the Rust-only policy, formatting, all 174 workspace tests (including 5 PDI-smoke unit tests), Clippy, diagnostic shell checks and all synthetic compiler/provenance regressions. The PDI is used strictly as an isolated one-time test fixture and does not waive the Rust-only production compiler requirement.

**Owner run pending.** The binary has not been run against the physical NPU in this session. A successful PDI context smoke will prove only that CREATE_HWCTX and CONFIG_HWCTX(CU) succeed and teardown completes. It does not submit an ERT command, execute a tile instruction, perform DMA, or run inference. See [Phoenix NPU1 PDI context smoke test](research/PHOENIX-NPU1-PDI-CONTEXT-SMOKE.md).
