# Phoenix / NPU1 Owner-Side Compile-Only Test

Date: 2026-12-02
Status: COMPILE_OK — pinned CPU-only Phoenix NPU1 compile-only run passed; PDI inspection pending
Purpose: build the pinned CPU-side compiler and emit one Phoenix/NPU1 PDI fixture without an attached NPU

This is an isolated research experiment, not a ZERO production build. Keep all third-party sources, build trees, Python environments and generated artifacts under `~/Downloads/zero-npu-lab/`, not inside the ZERO repository.

## 1. Safety boundary

The test:
- Builds the pinned IREE AMD-AIE compiler and its compiler-side dependencies.
- Compiles a deterministic BF16 64x64x64 matmul for explicit Phoenix `npu1_4col`.
- Uses Peano for main AIE core compilation.
- Explicitly disables Chess and AIE microkernels.
- Selects the AMDXDNA artifact-generation HAL path.
- Stops after compiler output and SHA-256 inventory.

It must not run:
- `iree-e2e-matmul-test`, `iree-run-module`, or any runtime executable.
- XRT runtime, NPU discovery/query, ioctl, BO/HWCTX/CU configuration.
- Firmware loading, EXEC_CMD, command submission, inference or hardware tests.

The upstream CPU CI job does run compiler/software CTest, but excludes `/cts/` and `requires-npu` tests. The dedicated Phoenix/Strix hardware jobs are separate. The commands below preserve that separation.

## 2. Prepare pinned source

Run in a user-owned terminal:

```bash
mkdir -p ~/Downloads/zero-npu-lab/phoenix
cd ~/Downloads/zero-npu-lab/phoenix

git clone https://github.com/nod-ai/iree-amd-aie.git source
cd source
git checkout fddfec1be6ceefbdb890079d957947dfa1fe0848

git -c submodule."third_party/torch-mlir".update=none \
    -c submodule."third_party/stablehlo".update=none \
    -c submodule."third_party/XRT".update=none \
    submodule update --init --recursive --depth 1 --single-branch -j 6
```

The exact expected gitlink SHAs are recorded in [PHOENIX-NPU1-CROSS-COMPILATION.md](PHOENIX-NPU1-CROSS-COMPILATION.md), section 10. The first-stage PDI route does not require the XRT submodule, StableHLO or torch-mlir.

## 3. Build environment prerequisites

The pinned Linux CI uses:
- Python 3.11 and a virtual environment.
- CMake 3.28.1, Ninja, Clang, LLD, ccache.
- `build-essential`, `libudev-dev`, `uuid-dev`.
- IREE runtime Python build requirements, plus PyYAML, pybind11 2.13.6 and nanobind 2.9.0.

The upstream CI installs these on an apt-based Linux runner. It does not pin the exact Clang package build or all apt package revisions, so this is a source-pinned reproduction, not a bit-for-bit hermetic toolchain. Do not assume the host CachyOS package names are identical to Ubuntu's. Use a disposable Linux build environment if needed; do not alter the host's boot, driver or NPU configuration for this task.

Create and populate the Python environment from the pinned IREE source:

```bash
cd ~/Downloads/zero-npu-lab/phoenix/source
python3.11 -m venv .venv
source .venv/bin/activate
python -m pip install -r third_party/iree/runtime/bindings/python/iree/runtime/build_requirements.txt
python -m pip install pyyaml 'pybind11[global]==2.13.6' 'nanobind==2.9.0'
```

If the required compiler/build tools or development headers are absent, stop and report the missing names rather than improvising system changes.

## 4. Install the pinned Peano compiler in the lab directory

The source pin is `llvm_aie==19.0.0.2025052701+31d2aa6e`. Download the exact wheel first so its hash is retained, then install it into a dedicated directory rather than the global Python environment:

```bash
LAB=~/Downloads/zero-npu-lab/phoenix
mkdir -p "$LAB/wheelhouse" "$LAB/peano"

python -m pip download --no-deps \
  --dest "$LAB/wheelhouse" \
  'llvm_aie==19.0.0.2025052701+31d2aa6e' \
  -f https://github.com/Xilinx/llvm-aie/releases/expanded_assets/nightly

sha256sum "$LAB"/wheelhouse/llvm_aie-19.0.0.2025052701+31d2aa6e-py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl

python -m pip install --no-deps --target "$LAB/peano" \
  "$LAB"/wheelhouse/llvm_aie-19.0.0.2025052701+31d2aa6e-py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl
```

The matching Linux wheel is 136,087,766 bytes. GitHub release metadata did not provide a SHA-256 digest; retain the locally computed hash with the build logs. The compile harness checks the installed package metadata version and required Peano executables.

## 5. Build LLVM and IREE compiler

Run from the pinned source checkout with the venv active:

```bash
cd ~/Downloads/zero-npu-lab/phoenix/source
source .venv/bin/activate

CMAKE_BUILD_PARALLEL_LEVEL=6 bash build_tools/build_llvm.sh ON

CMAKE_BUILD_PARALLEL_LEVEL=6 \
PEANO_INSTALL_DIR=~/Downloads/zero-npu-lab/phoenix/peano \
llvm_install_dir="$PWD/llvm-install" \
ENABLE_AMDXDNA_CTS_TESTS=ON \
ENABLE_AMDXDNA_AIE_EXECUTABLE_TESTS=ON \
bash build_tools/build_test_cpp.sh ON
```

The upstream scripts build and install under this source checkout's `llvm-install/` and `iree-install/` directories. They do not install a kernel driver. The IREE build script runs the software compiler CTest subset; it does not run the copied device test executables. If the build fails, preserve the full log and stop before attempting any runtime test.

## 6. Run the guarded compile-only harness

First update the ZERO checkout so it contains `scripts/research/phoenix-npu1-compile-only.sh`, then run:

```bash
bash ~/Projects/zero/scripts/research/phoenix-npu1-compile-only.sh \
  ~/Downloads/zero-npu-lab/phoenix/source \
  ~/Downloads/zero-npu-lab/phoenix/source/iree-install \
  ~/Downloads/zero-npu-lab/phoenix/peano \
  ~/Downloads/zero-npu-lab/phoenix/output
```

The harness verifies the pinned source and submodule revisions, Peano version, compiler and Peano tools. It generates fixed-shape MLIR and invokes `iree-compile` only. It never invokes a runtime or device command.

## 7. Return evidence for review

Provide:
- The complete `compile-only.log`.
- The generated file list and SHA-256 values printed by the harness.
- Any `.pdi`, `.bin`, `.cdo`, `.elf` candidate paths and sizes.
- The Peano wheel SHA-256.
- If compilation fails, the first complete error and surrounding log context.

Do not upload the binary into the ZERO repository. A candidate file is not accepted as a Phoenix PDI fixture until its exact artifact role, BIF/CDO provenance and producer command are confirmed. A successful compile does not establish firmware acceptance.

## 8. Acceptance criteria

The owner-side stage passes only if:
1. All pinned revision checks pass.
2. Peano version and required executables match.
3. The IREE compiler exits successfully for explicit NPU1.
4. Logs show the Peano path and no Chess invocation.
5. The generated outputs are preserved and hashed.
6. No runtime/device command was run.

The PDI parser gate remains separate: inspect the emitted artifact, prove whether it is raw PDI rather than VMFB/XCLBIN/`.pdir`, and validate its provenance before implementing any parser.

## 9. Owner-side progress — 2026-12-02

The owner completed the first compiler-build recovery gate:
- Correct cached IREE source path was used and validated.
- CMake configure/generate succeeded with Python bindings OFF.
- Existing build directory was preserved; resumed Ninja build returned `no work to do`.
- Cache confirms Release build, compiler ON and Python bindings OFF.
- Native executable exists at `~/Downloads/zero-npu-lab/phoenix/source/iree-build/tools/iree-compile`.
- Peano tools `opt`, `llc`, `clang`, `llvm-readelf` are all executable; package metadata and source commit match the pinned Peano version.

This advances the build setup, but the AMD-AIE backend has not yet been confirmed from the compiler's backend list. The harness has not yet been run, and no NPU1 PDI or other compile artifact has been generated.

**Next owner command gate:** verify `iree-compile --version` and `--iree-hal-list-target-backends`; then run the ZERO harness in `--probe-only` mode using the correct compiler prefix. Do not run a runtime or device command.

## 10. Owner compile-only result — 2026-12-02

The owner ran the committed harness v2 with pins enforced and a 900-second timeout.

- Preflight: `PROBE_OK`; AMD-AIE backend registered; all 16 compiler flags/enumerated values present; Peano version matched.
- Compile: `status=OK`, exit 0. Generated static BF16 64x64x64 matmul for `npu1_4col` through the AMDXDNA HAL.
- Peano produced 16 AIE2 core ELF files; compiler emitted four AIE CDO files, `design.bif`, `design.pdi` (43,216 bytes), dispatch PDI (43,216 bytes), instruction-stream text and `phoenix_matmul.vmfb` (50,264 bytes).
- PDI SHA-256: `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`. VMFB SHA-256: `5eddb8693df522ec77217af3b2128db0fb1c53a856ddae578b8e1fa393a51d31`.
- Full log and hash manifest are preserved under `~/Downloads/zero-npu-lab/phoenix/output-compile/`.

**Acceptance boundary:** compiler-side generation only. The PDI has not yet been independently structurally inspected; no claim of firmware/driver acceptance or hardware execution. No runtime/device command was invoked. Next: read-only PDI/BIF/CDO/ELF inspection and independent hash verification.


## 11. Owner read-only artifact inspection — 2026-12-02 14:47 UTC

The owner ran the read-only PDI/BIF/CDO/ELF inventory against `output-compile/`. No runtime or device command was invoked.

- Found `design.pdi` and `matmul_64x64_64xbf16__dispatch_0_matmul_64_0.pdi`, each 43,216 bytes. Both SHA-256 values are `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`; the files are byte-identical.
- PDI header contains the BIF's `id_code=0x14ca8093` at byte offset `0x28`; bytes at offset `0x38` are `IDPP`, corresponding to the documented `PPDI` partial/subsystem PDI marker. This is structural/source-correlated evidence, not a full PDI table parse or firmware-acceptance result.
- BIF image `aie_image`, ID `0x1c000000`, references four ordered CDO inputs. Their sizes are 23,568 / 16,480 / 5,640 / 344 bytes; hashes are recorded in the session handoff.
- All 16 core ELF files identify as ELF32, little-endian, ET_EXEC, AMD/Xilinx AIEngine architecture, flags `0x2`.
- The instruction stream text is a 3,383-byte sequence of 32-bit hexadecimal words. Its relationship to the generic TXN/ERT ctrlcode format remains unverified.
- The two PDI paths being byte-identical is confirmed. The four CDO input files total 46,032 bytes, larger than the 43,216-byte PDI; partition accounting must be inspected before explaining this difference.

**Next acceptance gate:** read-only Bootgen PDI inspection / partition-table accounting using the pinned toolchain, or a source-grounded parser. No hardware/device/runtime operation. Do not commit the generated binary artifacts to ZERO. A generated PPDI is not proof of Phoenix firmware acceptance, driver acceptance or execution.


### Correction to the Bootgen inspection attempt — 2026-12-02

The suggested `sed` extraction of a Bootgen executable from `compile-only.log` returned no path. This is expected and is not a compile failure. In the pinned producer, Bootgen is embedded into `iree-compile`: `iree_aie_bootgen.cmake` renames Bootgen's main entry point and builds a static library; `XCLBinGen.cpp` calls `iree_aie_bootgen_main()` directly with `-arch versal -image design.bif -o design.pdi -w`. Thus the log contains no external Bootgen process line.

Pinned source references:
- `cmake/iree_aie_bootgen.cmake`, blob `244a4be18a9aa057176e9d153791d605d0e37295`.
- `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`, blob `5bea25e0ec8562d100e190c603784ed822dd41b6`.
- Repository commit: `fddfec1be6ceefbdb890079d957947dfa1fe0848`.

Safe next check: `command -v bootgen` and a read-only search for executable files named `bootgen` inside the isolated Phoenix lab. If no standalone CLI exists, stop and report; do not assume a path or pass undocumented flags to `iree-compile`. A separate pinned Bootgen CLI build or a source-grounded read-only PDI inspector must be reviewed before use.


### Owner-side Bootgen read and partition extraction — 2026-12-02

**PASS — offline structural extraction only.**

- Built standalone Bootgen v2024.1 from pristine source at pinned commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c`, in a separate lab directory, reusing existing isolated OpenSSL headers and static libraries. The existing IREE build/source was not modified.
- `bootgen -arch versal -read design.pdi` succeeded. PDI SHA-256: `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`; 43,216 bytes.
- Parsed: no boot header; image header table v`0x00040000`; one image `aie_image`, ID `0x1c000000`; `id_code=0x14ca8093`; extended ID `0x01`; ID string `PPDI`; one CDO partition `aie_image.0.0`.
- Partition header: encrypted/unencrypted/total length `0x29e0`; partition offset `0x54`; section count 1; load address `0xffffffffffffffff`; attributes `0x02000006`.
- `bootgen -arch versal -dump design.pdi -dump_dir pdi-partition-dump` extracted one file, `aie_image.0.0.bin`, 42,880 bytes, SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`.
- Extracted payload starts `04 00 00 00 43 44 4f 00`, consistent with CDO version 4 and `CDO\0` identifier.
- `0x29e0 * 4 = 42,880`; verify Bootgen field units in source before interpreting `total_length`.
- Four BIF input CDO files total 46,032 bytes, 3,152 bytes larger than extracted partition. Cause not yet established; inspect Bootgen merge/import implementation and compare byte streams before explaining it.
- Build emitted vendor-source warnings (including mismatched allocation/deallocation diagnostics); executable linked and read/dumped the PDI. Keep this CLI isolated research tooling.
- No device/runtime/hardware operation or ZERO production change.

Next: source-trace Bootgen's AIE CDO merge/import path and length units; then inspect CDO v4 framing. No binary fixtures are to be committed.


### Correction and pinned Bootgen source trace — 2026-12-02

**Correction:** the extracted partition is CDO **version 2.0**, not version 4. The first word `0x00000004` is `remaining_words`; version is the third 32-bit header word at offset 0x08 (`0x00000200`).

Pinned Bootgen commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c` source confirms:
- Versal PHT encrypted, unencrypted and total partition lengths are stored as 32-bit word counts (`bytes / sizeof(uint32_t)`). The total-length getter multiplies by four for file reads. Therefore `0x29e0` represents exactly 42,880 bytes.
- Extracted CDO header: remaining words 4; ID `CDO\0`; version `0x00000200`; body length `0x29db` words; checksum `0xffb08fdd`. Header plus payload is `5 + 0x29db = 0x29e0` words.
- `ImportCdo -> ParseCdos` loads each BIF CDO, decodes and reserializes its command sequence, runs the CDO post-process pass with auto-alignment enabled, strips each input CDO header, concatenates processed command bodies in input order, and writes one replacement CDO v2.0 header.
- CDO v2 command word: low 16 bits command ID; bits 16–23 argument count; count 255 means a following extended count word. The parser validates command-specific argument counts and supports nested command blocks; CDO is not a flat record stream.
- `decode_v2` uses the declared header and payload word counts and bounds parsing to that declared length if physical input is longer. Auto-alignment can add NOP words for selected commands.

The 3,152-byte difference between the four source CDO files (46,032 bytes total) and extracted partition (42,880 bytes) is **not yet fully reconciled**. Need owner output of each input's physical size and first five little-endian 32-bit header words; compare declared CDO byte length against physical file length before assigning the difference to trailing bytes or re-encoding.

No ZERO implementation or hardware operation.
