# Phoenix / NPU1 Cross-Compilation Research

Date: 2026-12-02
Status: compile-only feasibility supported by upstream documentation; pinned end-to-end build not yet reproduced
Scope: host-independent Phoenix/NPU1 artifact generation research
Production policy: strict Rust-only; external compiler toolchains remain research-only

## 1. Decision summary

A physical Phoenix NPU is not inherently required to compile a design for NPU1. Current upstream IRON documentation explicitly describes cross-compiling for a different NPU generation by selecting the target device before compilation. It states that this supports building Strix binaries on Phoenix-only CI hosts or shipping binaries for multiple NPU generations without each target being attached.

This is an upstream capability statement, not proof that every historical IREE/MLIR-AIE revision or every target pipeline behaves identically. The exact pinned IREE AMD-AIE producer path still needs a reproducible compile-only run.

The route is **not eligible as a ZERO production compiler**. IRON is a Python API; MLIR-AIE/Peano and IREE AMD-AIE include C/C++-implemented components; Bootgen is a mixed C/C++ toolchain. Use only as an isolated external reference/fixture producer if a separate owner decision permits the temporary research environment. Do not add it to ZERO's dependency graph, build scripts, runtime, or production artifacts as an implicit dependency.

## 2. Source-pinned Phoenix target facts

Pinned producer:
- `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`
- `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`
- Blob: `5bea25e0ec8562d100e190c603784ed822dd41b6`

Source-backed target mapping:
- IREE target `npu1` maps to `target_aie_ml`.
- The AIE architecture version is 20 (AIE2 / Phoenix).
- `npu4` is a separate `target_aie2p` path and must not be substituted.
- Normal packaging order is `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`; the source says order is critical.
- The BIF identifies a Versal CDO image and the producer invokes Bootgen to write `design.pdi`, then packages PDI plus AIE partition/kernel/memory metadata into XCLBIN.
- Control-packet mode is a separate build variant and includes only the switches CDO because other configuration is represented as control packets.

This pins the correct Phoenix target and packaging path. It does not prove that a random XCLBIN or PDI is Phoenix-compatible.

## 3. Cross-compilation evidence

Current upstream MLIR-AIE IRON configuration documentation states:
- Select `iron.device.NPU1()` before compiling to select the AIE2/Phoenix architecture.
- The architecture (`aie2` / `aie2p`) is part of the per-design compilation cache key.
- The documentation explicitly describes cross-compiling for a different NPU and building binaries without that target attached.

Source: `Xilinx/mlir-aie` current documentation, `programming_guide/iron_configuration.md`, section “Cross-compiling for a different NPU”. This documentation is moving/current documentation, not pinned to the historical IREE producer revision above. Its API and behavior must be checked against the exact toolchain commit selected for the experiment.

The current `aiecc` driver documentation describes compile outputs:
- `--get-pdi --pdi-name=design.pdi --device-name=main design.mlir` for a selected device PDI.
- `--get-xclbin --xclbin-name=design.xclbin design.mlir` for the XCLBIN flow.
- `--get-npu-insts --get-xclbin design.mlir` for an XCLBIN plus per-sequence instruction streams.

The `aiecc` documentation describes artifact compilation, not dispatch. Do not add runtime, host program, signing, firmware installation, or hardware steps to this research path.

## 4. Historical IREE AMD-AIE build recipe — reference only

The IREE AMD-AIE Getting Started guide (last modified 2024-03-19) describes a Linux source-build route with:
- CMake, Ninja, Clang/LLD.
- IREE and IREE AMD-AIE source trees plus submodules and `python3 sync_deps.py`.
- MLIR-AIE and its LLVM/Peano toolchain.
- Vitis 2023.2 on PATH for AI Engine binary generation.
- A generated `aie.mlir` passed to `aiecc.py` with `--no-aiesim --aie-generate-cdo --aie-generate-ipu --no-compile-host --xclbin-name=final.xclbin`.

This is a historical build recipe, not a validated recipe for the pinned IREE commit `fddfec1...`. Before using it, resolve the exact compatible versions of IREE, IREE AMD-AIE, MLIR-AIE, LLVM-AIE/Peano, Vitis and Bootgen from the pinned submodules, CMake files, and release metadata. Do not install Vitis or system packages as part of this research note.

## 5. Proposed isolated compile-only experiment

The next experiment should run in a disposable user-owned workspace outside the ZERO repository, for example `~/Downloads/zero-npu-lab/phoenix-cross-compile/`. It must not require a physical NPU.

### Stage A — toolchain lock

1. Check out the pinned IREE AMD-AIE revision and all recorded submodule commits.
2. Resolve and record the exact IREE base revision, MLIR-AIE revision, LLVM-AIE/Peano revision, Bootgen version, Vitis version, host compiler and Python environment required by that source tree.
3. Record each source URL, immutable commit, licence, binary version and SHA-256.
4. Audit the compiler invocation and dependencies to ensure no command opens an NPU device, issues an ioctl, loads firmware, signs/installs an image, or submits a command.
5. If the source requires an unpinned dependency, unavailable licensed component, or host/device discovery, stop and record the precise blocker.

### Stage B — NPU1 compile-only target

1. Select the explicit NPU1 / `target_aie_ml` / AIE2 target. Never infer target from the host CPU or attached device.
2. Use a minimal, deterministic AIE design with a stable input source and known partition metadata.
3. Run only the compiler and packaging steps required to emit the NPU1 CDOs, PDI and XCLBIN.
4. Do not run the generated design, simulation that invokes device services, signing scripts, firmware setup, XRT runtime, or any hardware test.
5. Preserve the exact generated BIF, ordered CDO inputs, PDI, XCLBIN, partition JSON, compiler logs and command line in the lab directory.

### Stage C — provenance and read-only checks

For every output, record:
- Artifact role and format (tile ELF, each CDO, raw PDI, XCLBIN, partition metadata, instruction/TXN stream).
- Byte size, SHA-256 and Git blob SHA-1 where applicable.
- Producer commit, submodule commits, tool versions, target name, architecture version and exact command line.
- Whether the PDI is the direct Bootgen output or extracted from XCLBIN; if extracted, record both XCLBIN and extracted-PDI hashes and the exact extraction tool/version.
- The matching BIF and ordered CDO input hashes.

Only after provenance is complete should ZERO use the raw PDI bytes as a read-only parser fixture. XCLBIN remains a separate container and must not be treated as raw PDI.

## 6. Non-goals and safety boundary

This experiment does not:
- Establish that a generated PDI is accepted by Phoenix firmware.
- Establish that the XCLBIN is signed, installable, loadable or runnable.
- Validate the kernel CU-config ioctl, BO contents, firmware messages or execution.
- Authorize BO creation, hardware-context creation, CU configuration, firmware loading, EXEC_CMD, command submission or inference.
- Make IREE, MLIR-AIE, LLVM-AIE/Peano, Vitis, Bootgen, Python, C or C++ dependencies acceptable in ZERO production.

No production code, third-party binary or external compiler dependency is added to ZERO by this research plan.

## 7. Current status and next gate

- **Cross-compile feasibility:** supported by current upstream IRON documentation.
- **Pinned Phoenix producer:** source-traced to IREE AMD-AIE `fddfec1...`, NPU1 -> `target_aie_ml`, AIE architecture 20.
- **Exact pinned build recipe:** not yet closed; historical documentation is not sufficient to pin every dependency.
- **Artifact generation:** not yet run or independently verified.
- **PDI fixture:** still blocked pending an actual compile-only NPU1 output or owner-supplied PDI/XCLBIN.
- **ZERO production compiler:** remains blocked under the strict Rust-only policy.

Next task: resolve the exact pinned dependency matrix and determine whether the compile-only producer can be built in an isolated user workspace without hardware access. Do not ask the owner to install or execute anything until this source/dependency audit is complete.
