# Phoenix / NPU1 Cross-Compilation Research

Date: 2026-12-02
Status: compile-only feasibility supported by upstream documentation; pinned end-to-end build not yet reproduced
Scope: host-independent Phoenix/NPU1 artifact generation research
Production policy: strict Rust-only; external compiler toolchains remain research-only

## 1. Decision summary

A physical Phoenix NPU is not inherently required to compile a design for NPU1. Current upstream IRON documentation explicitly describes cross-compiling for a different NPU generation by selecting the target device before compilation. It states that this supports building Strix binaries on Phoenix-only CI hosts or shipping binaries for multiple NPU generations without each target being attached.

This is an upstream capability statement, not proof that every historical IREE/MLIR-AIE revision or every target pipeline behaves identically. The exact pinned IREE AMD-AIE producer path still needs a reproducible compile-only run.

The route is **not eligible as a ZERO production compiler**. The pinned IREE AMD-AIE compiler plugin is C++; its pinned build integrates C/C++ AIE runtime and Bootgen components. Peano/LLVM-AIE is also a native compiler toolchain. IRON is a Python authoring API, but a Python frontend is not necessarily required if a suitable MLIR input is already available. Use only as an isolated external reference/fixture producer if a separate owner decision permits the temporary research environment. Do not add it to ZERO's dependency graph, build scripts, runtime, or production artifacts as an implicit dependency.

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

The pinned IREE producer source gives a more precise implementation trace:
- `XCLBinGen.cpp` has separate Peano and Chess compilation branches. The Peano branch invokes `opt`, `llc`, `clang` and `llvm-readelf` from the configured Peano directory. The Chess branch invokes Vitis AIE tools.
- Vitis discovery and a Xilinx license-file environment variable are checked by `findVitis()`; this is used by the Chess branch and Chess-compiled microkernels. Therefore the old Vitis 2023.2 recipe must not be interpreted as proof that Vitis is mandatory when the pinned producer is configured for Peano.
- The same source calls `generateCDO()`, writes the BIF, invokes Bootgen in-process through `iree_aie_bootgen_main`, and writes `design.pdi`.
- For the `AMDXDNA` device HAL, the generated raw PDI is copied to the requested artifact output. For the XRT HAL, the producer additionally creates `aie_partition.json`, kernel and memory-topology metadata, and invokes `iree-aie-xclbinutil` to package the PDI into XCLBIN.

The `aiecc` documentation describes artifact compilation, not dispatch. Do not add runtime, host program, signing, firmware installation, or hardware steps to this research path.

## 4. Historical IREE AMD-AIE build recipe — reference only

The IREE AMD-AIE Getting Started guide (last modified 2024-03-19) describes a Linux source-build route with CMake, Ninja, Clang/LLD, IREE and IREE AMD-AIE submodules, MLIR-AIE/LLVM, Python dependency synchronization, Vitis 2023.2, and an `aiecc.py` invocation that emits CDO/XCLBIN outputs. This guide is useful historical context, but it does not describe all the options exposed by the later pinned IREE producer source.

The pinned producer's `.gitmodules` lists XRT, mlir-air, aie-rt, Bootgen, OpenSSL helper and IREE submodules. Its `cmake/iree_aie_rt.cmake` compiles Bootgen's `cdo_driver.c` as a static C library, builds the AIE runtime, and links them into the compiler build. `XCLBinGen.cpp` is itself C++ and calls the Bootgen entry point in-process. The exact gitlink commit IDs and full transitive build versions still need to be recorded before a reproducible build can be claimed.

For the pinned source, the compiler path can use Peano instead of Chess; Vitis/Chess is an alternate compiler path and must be treated as an optional licensed dependency unless the selected build configuration proves otherwise. XCLBIN output additionally requires the matching `iree-aie-xclbinutil` tool. Do not infer that any of these external components is acceptable in ZERO production.

## 5. Proposed isolated compile-only experiment

The next experiment should run in a disposable user-owned workspace outside the ZERO repository, for example `~/Downloads/zero-npu-lab/phoenix-cross-compile/`. It must not require a physical NPU.

### Stage A — toolchain lock

1. Check out the pinned IREE AMD-AIE revision and all recorded submodule commits.
2. Resolve and record the exact IREE base revision and all submodule gitlink commits (XRT, mlir-air, aie-rt, Bootgen, OpenSSL helper and IREE), plus MLIR-AIE/LLVM-AIE/Peano, xclbinutil, host compiler and Python environment versions. Record Vitis/Chess only if that optional branch is selected.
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
- **Exact pinned build recipe:** not yet closed; source confirms a Peano route and an optional Vitis/Chess route, but exact gitlink commits and tool versions remain to be resolved.
- **Artifact generation:** not yet run or independently verified.
- **PDI fixture:** still blocked pending an actual compile-only NPU1 output or owner-supplied PDI/XCLBIN.
- **ZERO production compiler:** remains blocked under the strict Rust-only policy.

Next task: resolve the exact pinned dependency matrix and determine whether the compile-only producer can be built in an isolated user workspace without hardware access. Do not ask the owner to install or execute anything until this source/dependency audit is complete.


## 8. 2026-12-02 pinned producer build-path refinement

Additional pinned source inspection:
- `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`, `XCLBinGen.cpp` blob `5bea25e0ec8562d100e190c603784ed822dd41b6`.
- `cmake/iree_aie_rt.cmake` blob `7762c650881958569699ba24bc8dc238665d89b3`.
- `.gitmodules` blob `8b32a3134185d2f9555a72176a748240cbe841ef`.

Findings:
1. The producer supports a Peano path for object/ELF generation and a separate Chess path. The Peano branch invokes Peano `opt`, `llc`, `clang` and `llvm-readelf`; the Chess branch uses Vitis AIE tools and checks for a license file.
2. The exact NPU1 target uses AIE architecture `20`, Vitis model directory `aie_ml`, and Chess compiler directory `target_aie_ml`.
3. `generateCDO()` emits the CDO inputs; `generatePDI()` writes `design.bif` and invokes Bootgen in-process via `iree_aie_bootgen_main`.
4. The AMDXDNA HAL branch copies raw `design.pdi` to the requested artifact path. The XRT HAL branch creates AIE partition/kernel/memory metadata and calls `iree-aie-xclbinutil` to package XCLBIN.
5. The IREE build's CMake helper compiles Bootgen's C `cdo_driver.c` and the AIE runtime; this confirms the external producer is not a Rust-only compiler dependency.
6. The pinned `.gitmodules` lists XRT, mlir-air, aie-rt, Bootgen, OpenSSL helper and IREE. The exact gitlink commit IDs have not yet been recorded.

The source path inspected here is a compiler/packaging path and contains no NPU dispatch operation in the examined functions. A full call-graph and invoked-tool audit is still required before an owner compile-only test. No claim is made that firmware accepts the generated PDI or XCLBIN.


## 9. Source references

- Pinned IREE AMD-AIE Phoenix/NPU1 producer: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp
- Pinned IREE AMD-AIE submodule inventory: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/.gitmodules
- Pinned IREE AMD-AIE CDO/AIE runtime build integration: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/cmake/iree_aie_rt.cmake
- Current MLIR-AIE cross-compilation documentation: https://github.com/Xilinx/mlir-aie/blob/main/programming_guide/iron_configuration.md
- Current MLIR-AIE `aiecc` artifact output documentation: https://xilinx.github.io/mlir-aie/dev/aiecc/
- Historical IREE AMD-AIE Getting Started guide (2024-03-19): https://github.com/nod-ai/iree-amd-aie/wiki/Getting-Started

Moving documentation and the 2024 guide are references, not substitutes for the immutable source pins and dependency lock required for the eventual experiment.
