# Phoenix / NPU1 Cross-Compilation Research

Date: 2026-12-02
Status: owner compile-only NPU1 build and PDI generation completed; CDO aggregate delta reconciled; linked-library provenance and semantic replay remain open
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
3. For the first fixture, run only the compiler and packaging steps required to emit the NPU1 CDOs and raw PDI through the AMDXDNA HAL. XCLBIN is a separate optional XRT packaging experiment and is not part of the first fixture.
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

Next task: prepare and run the isolated CPU compiler build plus first no-uKernel NPU1 PDI compile. The source/dependency audit is sufficiently complete to move to owner-side testing; no hardware operation is part of that test.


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


## 10. Exact pinned dependency lock recovered from the producer commit

The Git tree for IREE AMD-AIE commit `fddfec1be6ceefbdb890079d957947dfa1fe0848` resolves the following submodule gitlinks. These are immutable commit IDs, not branch names:

| Submodule | Repository | Pinned commit |
|---|---|---|
| XRT | `nod-ai/XRT` | `a9fdf618ceba32d28bbf6715a5ee627a51a74b24` |
| AIE runtime | `Xilinx/aie-rt` | `a6196ebd905ceaf92cabc2e594017fa11b9e4323` |
| Bootgen | `Xilinx/bootgen` | `92e09bf37ea17d7b1f0e102a2548f27fb768651c` |
| IREE | `iree-org/iree` | `26083307b8753a11870b8caf590afea15c9429fa` |
| MLIR-AIR | `nod-ai/mlir-air` | `ca2448548d66d7e8e05bacb9e81e7df48a9ef729` |
| OpenSSL CMake helper | `viaduck/openssl-cmake` | `0e04e101507df752500093ff4b04cce5a898abaa` |

Nested IREE gitlinks at the pinned IREE commit include:
- LLVM project: `8be29edc20dfb19245ab8cf49669c80125ece4f5` (built by the pinned Linux CI build script).
- flatcc: `9362cd00f0007d8cbee7bff86e90fb4b6b227ff3`.
- Other gitlinks include googletest, benchmark, hip-build-deps, HSA runtime headers, musl, SPIRV-Cross, StableHLO, torch-mlir, Tracy, Vulkan headers and WebGPU headers. The CI checkout explicitly skips StableHLO and torch-mlir, and configures IREE with missing unused submodules allowed.

Nested XRT gitlinks exist, but the pinned Linux CPU build workflow explicitly skips the XRT submodule. The raw-PDI AMDXDNA HAL route is the candidate path; the XRT HAL/XCLBIN path is not needed for the first PDI fixture.

## 11. Pinned Linux CPU-build recipe evidence

The pinned repository's `.github/workflows/ci-linux.yml` separates:
- `build_and_ctest` on `azure-cpubuilder-linux-scale` (CPU build runner).
- `test_linux_phoenix` on a dedicated `linux-phoenix` hardware runner.
- `test_linux_strix` on a dedicated `linux-strix` hardware runner.

The CPU job checks out the pinned submodules, installs Python 3.11, creates a venv, installs IREE runtime build requirements plus `pyyaml`, `pybind11[global]==2.13.6`, and `nanobind==2.9.0`; installs Ninja, Clang, LLD, libudev and uuid development headers; downloads Peano; builds LLVM and IREE; and runs software compiler tests. Its CTest invocation explicitly excludes `/cts/` and tests labelled `requires-npu`. NPU metadata queries, runtime dispatch and execution occur only in the separate hardware jobs.

Pinned build inputs visible in these scripts:
- Python: 3.11.
- CMake installer: 3.28.1.
- Ninja, Clang, LLD, ccache, `build-essential`, `libudev-dev`, `uuid-dev`.
- IREE Python runtime build requirements from the pinned IREE submodule: pip >=21.3, setuptools >=62.4.0, numpy >=2.0.0b1, requests >=2.28.0, wheel >=0.36.2, sympy >=1.14.0, ml_dtypes >=0.5.4.
- Additional CI Python packages: pyyaml, pybind11 2.13.6, nanobind 2.9.0.
- Peano package version: `llvm_aie==19.0.0.2025052701+31d2aa6e`, as pinned in `build_tools/peano_commit_linux.txt`.
- Peano wheel found in the corresponding Xilinx LLVM-AIE nightly release: `llvm_aie-19.0.0.2025052701+31d2aa6e-py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl`, 136,087,766 bytes. GitHub release metadata did not publish a SHA-256 digest; compute and record it on download before using the wheel.
- The CI builds LLVM from the pinned IREE `llvm-project` submodule with MLIR, Clang and LLD enabled and X86-only targets; it then builds IREE with the AMD-AIE plugin and `IREE_EXTERNAL_HAL_DRIVERS=amdxdna`.

This is sufficient to define a pinned Linux CPU build environment. The workflow itself uses Ubuntu runners and apt package names; a CachyOS-native package translation or disposable Ubuntu container has not been tested. Do not run the upstream CI script unchanged: it builds runtime/device-test binaries too, and the full script's test stage must be kept separate from the hardware jobs.

## 12. Microkernel / Vitis dependency boundary

The pinned `AIETarget.h` establishes:
- `useChess` defaults to false (main AIE core compilation uses Peano by default).
- `useChessForUKernel` defaults to true.
- `enableAMDAIEUkernels` defaults to `none`.
- The command-line options are `--iree-amd-aie-enable-chess`, `--iree-amd-aie-enable-chess-for-ukernel`, and `--iree-amdaie-enable-ukernels`.

The pinned `Target/CMakeLists.txt` embeds NPU1 microkernel sources under `uKernels/npu1/chess/`; the Peano microkernel source files shown there are NPU4-only. Therefore:
- A design with no enabled AIE microkernels can use the default Peano main-core route without invoking Vitis/Chess.
- If a design enables NPU1 microkernels, the default Chess microkernel route requires Vitis AIE tools and its licensed Chess compiler.
- Disabling Chess for microkernels does not establish that an NPU1 Peano microkernel implementation exists in this revision. The embedded NPU1 Peano sources are not present in the pinned target CMake list.
- The first fixture experiment must explicitly keep microkernels disabled (`--iree-amdaie-enable-ukernels=none`) and Chess disabled for both core and microkernel compilation. It must fail closed if the chosen design unexpectedly requests an unavailable NPU1 Peano microkernel.

This corrects the earlier broad statement that Vitis/Chess is simply optional: it is optional for a no-uKernel compile-only design, but may be required for NPU1 workloads that depend on the embedded microkernels.

## 13. Compile-only command boundary for the first experiment

The pinned `build_tools/ci/run_matmul_test.sh` demonstrates the compiler invocation separately from the later test-runner invocation. Its generation and `iree-compile` stages are before the “Running” section. The first experiment should reuse the deterministic MLIR generator and compiler flags, but **must not execute** `iree-e2e-matmul-test`, `iree-run-module`, a runtime driver, or any device test.

For the first NPU1 PDI fixture:
1. Generate the MLIR source using the pinned `build_tools/ci/generate_e2e_matmul_tests.py` with fixed scalar types and dimensions; save the exact generator command and generated source.
2. Invoke the pinned `iree-compile` with `--iree-hal-target-backends=amd-aie`, `--iree-amdaie-target-device=npu1_4col`, `--iree-amd-aie-peano-install-dir=<locked-peano-dir>`, `--iree-amd-aie-install-dir=<iree-install-dir>`, `--iree-amdaie-device-hal=amdxdna`, `--iree-amdaie-enable-ukernels=none`, `--iree-amd-aie-enable-chess=false`, `--iree-amd-aie-enable-chess-for-ukernel=false`, and `--iree-amd-aie-show-invoked-commands`.
3. Preserve the `iree-hal-dump-executable-files-to` output directory and all intermediate files. Record whether the compiler emitted a raw PDI file there and its hash; do not assume the VMFB is itself a raw PDI.
4. Stop after compiler success and read-only file inspection. No runtime command, device discovery, ioctl, firmware load, BO/HWCTX/CU config, command submission or inference.

The exact `iree-compile` output naming and raw PDI dump location must be confirmed from the first run's logs; this report does not invent an output path or assert a fixture exists before the command succeeds.

## 14. Updated readiness decision

- Source/submodule revision lock: **closed** for the six top-level gitlinks and relevant IREE LLVM/flatcc gitlinks.
- CPU-only compiler build strategy: **source-supported**, with a dedicated CI CPU build job and separate hardware test jobs.
- Peano version: **pinned** to the repository's exact version string and release wheel filename; downloaded wheel SHA-256 still needs recording.
- NPU1 no-uKernel compile route: **plausible and source-backed**, not yet reproduced.
- NPU1 workload requiring embedded microkernels: **Vitis/Chess dependency remains**.
- Raw Phoenix PDI output: **not generated yet**.
- ZERO production compiler policy: unchanged; the external producer remains isolated research tooling only.

Next owner gate is now a reproducible build/compile test, not more broad source discovery. Before asking the owner to run it, prepare a minimal disposable-workspace script that checks all pinned hashes and tool versions, builds only the CPU compiler prerequisites, emits a PDI with microkernels disabled, hashes the outputs, and never invokes runtime/device commands.


## 15. Corrected scope for the first owner test

The first test is **not** a general IREE/XRT/XCLBIN build. It is:
- CPU-only build of the pinned IREE AMD-AIE compiler with its AMDXDNA HAL plugin support.
- Explicit Phoenix `npu1_4col` compile target.
- Peano main-core compiler.
- No enabled microkernels and Chess disabled.
- AMDXDNA HAL so the producer's raw PDI output branch is selected.
- Compiler-only invocation, retaining generated CDOs, BIF, raw PDI, dumped executable artifacts and logs.
- No runtime runner, XRT device, device query, ioctl, firmware load, or inference.

XCLBIN packaging via the XRT HAL and `iree-aie-xclbinutil` is deferred until the raw-PDI path has produced a real, provenance-complete Phoenix fixture. It is not required to validate the raw PDI parser input.

## 16. Owner-side compiler build progress — 2026-12-02

The owner has now completed the isolated IREE build-tree recovery and Peano executable verification:
- The CMake source directory was recovered from the existing cache as `source/third_party/iree`, validated, and configured in place.
- CMake configure/generate succeeded with `IREE_BUILD_COMPILER=ON`, `IREE_BUILD_PYTHON_BINDINGS=OFF` and `CMAKE_BUILD_TYPE=Release`.
- Resuming the existing Ninja build returned `ninja: no work to do.`
- Native IREE compiler executable found at `source/iree-build/tools/iree-compile`.
- Peano `opt`, `llc`, `clang` and `llvm-readelf` all exist and are executable. LLVM tools report 19.0.0; Clang reports source commit `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; package metadata reports `19.0.0.2025052701+31d2aa6e`.

**Readiness update:** the compiler build tree and Peano tool inventory are verified. The native compiler version and AMD-AIE backend registration have not yet been checked; the ZERO harness `--probe-only` has not yet run; no NPU1 artifact or PDI has been generated. The next gate is compiler version/backend verification followed by the harness preflight. The existing Rust-only production restriction and CPU-only research boundary are unchanged.

## 2026-12-02 owner-side Phoenix NPU1 compile-only evidence

The pinned external IREE AMD-AIE compiler was successfully installed in the isolated lab and its registered target list included `amd-aie`. The ZERO compile-only harness v2 passed both preflight and full compile with source pins enforced.

- Workload: static BF16 64x64x64 matmul, accumulate=false.
- Target: Phoenix `npu1_4col`, AMDXDNA HAL, Peano main-core compiler, Chess disabled and AIE microkernels disabled.
- Result: `status=OK`, exit 0.
- Outputs: 16 AIE2 core ELF files, AIE CDO files, BIF, 43,216-byte PDI, instruction-stream text and 50,264-byte VMFB.
- PDI SHA-256: `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`.
- VMFB SHA-256: `5eddb8693df522ec77217af3b2128db0fb1c53a856ddae578b8e1fa393a51d31`.
- Evidence bundle: `~/Downloads/zero-npu-lab/phoenix/output-compile/`.

This proves compiler-side artifact generation only. The PDI/BIF/CDO bundle still requires read-only structural/provenance inspection; firmware acceptance, driver acceptance and execution are untested. No runtime/device operation occurred. The third-party C/C++/Python compiler remains isolated research-only and is not a ZERO production dependency.


## 2026-12-02 — Bootgen PDI partition evidence

The owner built standalone Bootgen v2024.1 from the exact pinned source commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c` in a separate pristine lab copy. The build reused the existing isolated OpenSSL headers and static libraries; it did not modify the IREE source/build.

Read-only Bootgen inspection of the 43,216-byte `design.pdi` (SHA-256 `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`) reported:
- No boot header; Versal image header table version `0x00040000`.
- One image `aie_image`, ID `0x1c000000`; `id_code=0x14ca8093`, extended ID `0x01`, ID string `PPDI`.
- One partition `aie_image.0.0`, type CDO; section count 1; partition offset `0x54`; encrypted/unencrypted/total length fields each `0x29e0`.
- Read-only `-dump` extracted one 42,880-byte partition `aie_image.0.0.bin`, SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`. Its first eight bytes are `04 00 00 00 43 44 4f 00`, indicating CDO version 4 and `CDO\0` framing.

The length field `0x29e0` multiplied by four equals the extracted 42,880 bytes. Its units still need to be confirmed against pinned Bootgen source. The four BIF CDO inputs total 46,032 bytes, 3,152 bytes more than the extracted partition; no explanation is asserted until the Bootgen merge path is traced. This establishes parser readability and one CDO partition extraction, not firmware/driver acceptance or execution. All work remained offline; no NPU device operation occurred.


## 2026-12-02 — pinned Bootgen CDO merge / PHT length trace

Pinned Bootgen `Xilinx/bootgen@92e09bf37ea17d7b1f0e102a2548f27fb768651c` source establishes:
- The extracted partition is CDO v2.0 (`version=0x00000200`); the leading word 4 is the header's `remaining_words` field.
- Versal PHT encrypted/unencrypted/total partition lengths are stored in 32-bit words. Bootgen's setters divide byte lengths by four and the total-length getter multiplies by four. Thus `total_length=0x29e0` means 42,880 bytes, matching the extracted partition exactly.
- `ImportCdo -> ParseCdos` decodes each BIF CDO, serializes and post-processes it with auto-alignment, strips each source header, concatenates command bodies in BIF order, then writes one replacement CDO v2.0 header.
- CDO v2 command framing uses a 32-bit header (command ID in low 16 bits, argument-word count in bits 16–23; 255 introduces an extended count word). Command-specific validation and nested PROC/block commands mean the stream is not a flat fixed-record sequence.

The four source CDO files total 46,032 bytes; the extracted merged partition is 42,880 bytes. Bootgen's merge/re-encode path explains why verbatim concatenation is not expected, but the exact 3,152-byte delta is not yet accounted for. Owner-side input header/physical-size evidence is the next gate. No firmware or hardware acceptance is implied.


## 15. Owner build and Bootgen provenance evidence — 2026-12-03

The owner supplied read-only hashes and ELF metadata from the isolated lab at `~/Downloads/zero-npu-lab/phoenix`.

### Compiler and standalone Bootgen binaries

| Artifact | SHA-256 | ELF Build ID |
|---|---|---|
| `source/iree-build/tools/iree-compile` | `7447578502c708d9989f82e4553a3dcef79f8e4ad2fa83c4248291ff8252ea35` | `c029c23aeecc983f98eed9c48bae3db95a78309c` |
| `iree-install/bin/iree-compile` | `3c8b5da55cff63058b9d3a9a9d12b83b79ed5f2e88331eaee8ce9f4bd255efcf` | `c029c23aeecc983f98eed9c48bae3db95a78309c` |
| Python-bindings copy of `iree-compile` | `f405b9d54bdbccb23ed258930c4fd3dca52a27c90f08a6640065233d2fa047df` | `3d0204a3df8c68e8df84a6e5e216b40e76160e8d` |
| Standalone Bootgen executable | `87ba042056bc3ae7296a6167116826f756417df53973e6fcae42b66f41fa619c` | `3d806cf8024f07bda6a3fa2dfd9db4c9e9ed3b7e` |

The build-tree `iree-compile` dynamically resolves `source/iree-build/lib/libIREECompiler.so`; the installed copy resolves its corresponding installed `libIREECompiler.so`. The executable hashes and Build IDs are recorded, but **the resolved `libIREECompiler.so` hashes and its Bootgen symbol/object provenance have not yet been captured**. The `nm` and `ldd` commands in the owner's output were run against the executable, not the compiler shared library. Therefore these results do not yet prove which Bootgen objects were linked into the IREE compiler library.

The standalone Bootgen binary was built separately from the pinned Bootgen source commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c`; it is not the executable embedded in IREE. Its hash must not be presented as the hash of IREE's linked Bootgen implementation.

### Current dirty Bootgen submodule evidence

The owner's current working-tree status for `source/third_party/bootgen` reports:

- HEAD: `92e09bf37ea17d7b1f0e102a2548f27fb768651c`.
- Modified tracked files: `cdo-alloc.c`, `cdo-driver/cdo_driver.c`, `cdo-npi.c`, `main.cpp`.
- Untracked files: `cdo-alloc.c.lock`, `cdo-driver/cdo_driver.c.lock`, `cdo-npi.c.lock`, `main.cpp.lock`.
- Tracked diff SHA-256 from `git diff HEAD --binary`: `95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`.
- Each of the four working-tree `.lock` files has the empty-file SHA-256 `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`.

This file list differs from the earlier audit snapshot, which listed `malloc.h`, `main.cpp` and debug/banner edits. The current tracked diff has **not yet been re-read in this evidence update**, so its semantic status is unclassified. Do not claim the current diff is harmless until its contents are inspected. The earlier `.git/modules/third_party/bootgen` search result is Git metadata, not the worktree; its attempted untracked-file path hashes failed and are not evidence.

### Current provenance conclusion

- Pinned Bootgen source commit: known.
- Standalone Bootgen binary hash: known, separately built.
- IREE compiler executable hashes/Build IDs: known.
- Current Bootgen submodule tracked diff hash and dirty-file list: known; semantic review pending.
- Exact `libIREECompiler.so` hash, Bootgen-related symbols/link inputs and exact linked-object hash: **open**.
- No claim of firmware acceptance, NPU command execution or inference is made.

Next read-only gate: hash and inspect the exact `libIREECompiler.so` resolved by the build-tree compiler, inspect Bootgen-related symbols in that library, inspect the CMake/Ninja link inputs for the Bootgen static archive/object, and read the current four-file submodule diff. Keep the work isolated and do not modify the source tree or run hardware commands.


## 17. 2026-12-03 — resolved IREE shared-library / Bootgen provenance

The owner supplied a complete read-only provenance collector log. The earlier §15 statement that the compiler shared library had not been hashed or inspected is superseded here.

- Build-tree and installed `libIREECompiler.so` are both 329,184,464 bytes and have SHA-256 `398238bd9b05319d5d7032b67eb2048fab2cd82886867255b8c7ce486b8823af`, ELF Build ID `a0273bc35b02844c33502706b98daf343d46a8b2`.
- Both full symbol tables contain local symbols for `iree_aie_bootgen_main`, BootGenApp, `cdoseq_to_binary`, `cdocmd_post_process_cdo`, VersalImageHeader and `cdo_driver.c`. No matching dynamic/exported Bootgen symbols were found; these are local ELF symbols.
- Ninja metadata records the `libiree-aie-bootgen.a` static target and the AMD-AIE compiler shared implementation's dependency graph includes `iree-aie-bootgen`. The resulting compiler shared library contains the corresponding Bootgen symbols. Embedded Bootgen provenance is therefore **confirmed** for this local build.
- The Bootgen submodule is at pinned HEAD `92e09bf37ea17d7b1f0e102a2548f27fb768651c`, with tracked diff SHA-256 `95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`. The four modified files and patch are classified in [the dedicated provenance report](PHOENIX-IREE-BOOTGEN-PROVENANCE-RESULTS-2026-12-03.md).
- Standalone Bootgen v2024.1 remains a separate executable (SHA-256 `87ba042056bc3ae7296a6167116826f756417df53973e6fcae42b66f41fa619c`, Build ID `3d806cf8024f07bda6a3fa2dfd9db4c9e9ed3b7e)); it is not the embedded implementation's binary hash.
- Four zero-byte untracked lock files are recorded, but their creation origin remains unknown.

Still open: hash the exact embedded Bootgen archive and relevant object files, preserve compact exact linker-argument evidence, establish lock-file origin, and complete CDO replay/alignment/semantic-equivalence checks. This evidence is not firmware acceptance or NPU execution. No hardware operation was performed.
