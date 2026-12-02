# Phoenix / NPU1 Build Session Handoff — 2026-12-02

> Purpose: durable handoff for a new ZERO development chat. This records the evidence and exact stopping point so work can resume without repeating the investigation.
>
> Repository: https://github.com/manivelx/zero  
> Branch: `development`  
> Branch HEAD checked during handoff: `041b3b1bb8eaaa61fbf005d3f9d38b6d788410e3`  
> Host/lab: CachyOS, Ryzen 7 8700F / Phoenix XDNA1; lab root `~/Downloads/zero-npu-lab/phoenix`.

## 1. Current outcome

**Updated 2026-12-02 after owner-side build verification.** The isolated Phoenix compiler lab has advanced through successful CMake reconfiguration and an up-to-date IREE build-tree check. The existing build directory was preserved.

Verified owner-side evidence:
- The cached IREE source directory is `/home/mr/Downloads/zero-npu-lab/phoenix/source/third_party/iree`; its CMakeLists.txt was verified before reconfiguration.
- CMake configure/generate completed successfully with `IREE_BUILD_PYTHON_BINDINGS=OFF`.
- The cache reports `IREE_BUILD_COMPILER:BOOL=ON`, `IREE_BUILD_PYTHON_BINDINGS:BOOL=OFF`, and `CMAKE_BUILD_TYPE:STRING=Release`.
- `cmake --build "$BUILD" --parallel 6` returned `ninja: no work to do.`
- Executable native compiler found at `$BUILD/tools/iree-compile`. A second executable path exists under `compiler/bindings/python/iree/compiler/_mlir_libs/`; use the native `tools/iree-compile` binary for verification.
- Peano tools `opt`, `llc`, `clang` and `llvm-readelf` all exist and are executable under `$LAB/peano/llvm-aie/bin`. LLVM tools report LLVM 19.0.0; Clang identifies the pinned Xilinx/llvm-aie commit `31d2aa6e9f865e4e2a567252244e033a381a1ba1`.
- Peano package metadata reports `llvm-aie` version `19.0.0.2025052701+31d2aa6e`.

**Still pending:** invoke native `iree-compile --version`, inspect `--iree-hal-list-target-backends` for `amd-aie`, run the committed ZERO harness in `--probe-only` mode, then (only if all checks pass) perform the guarded CPU-only compile-only NPU1 artifact experiment.

This is not yet proof of successful AMD-AIE backend compilation or PDI generation. No NPU device operation, firmware interaction, BO/HWCTX creation, command submission, inference, or hardware test has been performed or authorised. ZERO production remains strict Rust-only; this external compiler stack is isolated research tooling.

## 2. Exact lab paths

```bash
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
BUILD="$LAB/source/iree-build"
```

Known paths:
- AMD-AIE superproject checkout: `$LAB/source`
- Existing IREE build directory: `$LAB/source/iree-build`
- LLVM install: `$LAB/source/llvm-install`
- Peano install root: `$LAB/peano`
- Peano executable prefix: `$LAB/peano/llvm-aie`
- Peano source: `$LAB/peano-source/llvm-aie`
- Peano packaging source: `$LAB/peano-source/package`
- Python 3.11 venv: `$LAB/venv`
- Locally built Peano wheelhouse: `$LAB/wheelhouse/peano-local`
- Logs: `$LAB/logs`
- Evidence: `$LAB/evidence`
- Compiler output root: `$LAB/output`

**Important source-directory correction:** `$LAB/source` is the AMD-AIE superproject and was rejected by CMake as a source directory. Do not assume it is the actual IREE CMake source. The authoritative path is the cached `CMAKE_HOME_DIRECTORY` value in `$BUILD/CMakeCache.txt`.

Recover and verify it with:
```bash
SRC="$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$BUILD/CMakeCache.txt")"
printf 'Cached CMake source: %s\\n' "$SRC"
test -f "$SRC/CMakeLists.txt" || { echo "CMake source path invalid; stop"; exit 1; }
```

## 3. Pinned source and dependency versions

Pinned AMD-AIE producer:
- `nod-ai/iree-amd-aie`: `fddfec1be6ceefbdb890079d957947dfa1fe0848`
- IREE: `26083307b8753a11870b8caf590afea15c9429fa`
- LLVM project: `8be29edc20dfb19245ab8cf49669c80125ece4f5`
- AIE runtime: `a6196ebd905ceaf92cabc2e594017fa11b9e4323`
- Bootgen: `92e09bf37ea17d7b1f0e102a2548f27fb768651c`
- MLIR-AIR: `ca2448548d66d7e8e05bacb9e81e7df48a9ef729`
- OpenSSL helper: `0e04e101507df752500093ff4b04cce5a898abaa`
- flatcc: `9362cd00f0007d8cbee7bff86e90fb4b6b227ff3`
- Peano/LLVM-AIE expected version: `19.0.0.2025052701+31d2aa6e`
- Peano source commit: `31d2aa6e9f865e4e2a567252244e033a381a1ba1`

Phoenix target facts from the pinned producer:
- NPU1 maps to `target_aie_ml`, AIE architecture 20.
- NPU4 / architecture 21 is a different target and must not be substituted.
- First PDI fixture must keep AIE microkernels disabled (`--iree-amdaie-enable-ukernels=none`) and Chess disabled for core and uKernel compilation. NPU1 Peano uKernel sources are not available in this pinned producer revision.
- The candidate first artifact route is raw PDI through the AMDXDNA HAL; XRT/XCLBIN is a separate optional path.

## 4. Peano build — completed successfully

The exact historical Peano wheel was unavailable from the current nightly index, so it was built locally from the pinned source. Two local-only source compatibility patches were needed:
1. Add `#include <cstdint>` to `llvm/include/llvm/ADT/SmallVector.h` after `<cstddef>`.
2. Add `#include <cstdint>` to `llvm/lib/Target/X86/MCTargetDesc/X86MCTargetDesc.h` after `<string>`.

These patches are in the external lab source only, not in the ZERO repository.

Successfully built wheel:
- File: `llvm_aie-19.0.0.2025052701+31d2aa6e-cp311-cp311-linux_x86_64.whl`
- Size: `146660980` bytes
- SHA-256: `9d1c2abdc03009fcd3b3fdd3c075c2b59a3179f7d3fccedb50ffbf7f82d2fbbb`
- Installed under `$LAB/peano`.
- Expected tools under `$LAB/peano/llvm-aie/bin/`: `opt`, `llc`, `clang`, `llvm-readelf`.
- Distribution metadata expected under `$LAB/peano/llvm_aie-19.0.0.2025052701+31d2aa6e.dist-info/METADATA`.

The user installed `ccache` (4.14.1) with pacman. It was observed in compiler invocations, so it is active. No further installation is needed.

Before relying on the Peano install, verify all four executables and the metadata version; the last confirmed successful wheel build/install is recorded above, but the most recent executable check output is not in this handoff.

## 5. Existing ZERO repository work

Already committed on `development`:
- Commit `041b3b1bb8eaaa61fbf005d3f9d38b6d788410e3`: `Improve Phoenix NPU1 compile-only diagnostics and preflight`.
- Script: `scripts/research/phoenix-npu1-compile-only.sh`.
- Earlier recorded script SHA-256: `12e32efe33b02f37a0c92fd72d84c81c55c7eabda34a7c6d8e1b6760390e110a`. Recompute if its contents have since changed.
- Script verifies source pins, Peano metadata/tools, IREE compiler presence, pinned generator interface and compiler flags. `--probe-only` does not compile.
- It has a Peano metadata lookup that checks both the Peano prefix and its parent, matching the installed wheel layout.
- The repo also contains `docs/research/PHOENIX-NPU1-CROSS-COMPILATION.md`, `docs/research/PHOENIX-NPU1-OWNER-TEST.md`, and `docs/development/PLAN.md`.

The script's normal positional arguments are:
1. pinned AMD-AIE source checkout
2. IREE install prefix containing `bin/iree-compile`
3. Peano prefix containing `bin/opt`, `bin/llc`, `bin/clang`, `bin/llvm-readelf`
4. output directory

Do not run the compile-only harness until the IREE compiler and all required Peano tools have been verified. Its probe-only mode is the first gate after the build.

## 6. Next steps — resume in this order

### Step 1: Verify the native IREE compiler

The correct CMake source has already been recovered and configured. Python bindings are OFF, IREE compiler is ON, and the existing build tree reports no pending Ninja actions. Do not repeat the configure/build steps unless a later check reveals a real issue.

Run:
```bash
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
BUILD="$LAB/source/iree-build"
COMPILER="$BUILD/tools/iree-compile"

test -x "$COMPILER" || { echo "Missing native iree-compile"; exit 1; }
"$COMPILER" --version
echo
"$COMPILER" --iree-hal-list-target-backends
```

Confirm `amd-aie` appears in the backend list. Do not use the Python bindings copy under `compiler/bindings/python/...` as the selected compiler.

### Step 2: Resolve harness prefix and run preflight only

The committed harness expects an IREE prefix containing `bin/iree-compile`. The currently verified executable is in the build tree at `tools/iree-compile`, so inspect the script's path handling and the build's install configuration before choosing a prefix. Do not invent an install path or copy/rename the executable merely to satisfy the harness.

Run the committed harness with `--probe-only` only after its expected IREE prefix is resolved. Verify source pins, Peano metadata/tools, backend and generator prerequisites.

### Step 3: Compile-only NPU1 artifact experiment

Only after the preflight passes, run the reviewed no-uKernel NPU1 compile-only path: explicit `npu1_4col`, AMDXDNA HAL, Peano main-core compilation, Chess disabled for core and uKernel compilation, and `--iree-amdaie-enable-ukernels=none`. Preserve full logs/intermediates and SHA-256 manifests. Do not run runtime/device commands.

### Step 4: Review artifacts and update evidence

Inspect the compiler logs and dumped files to identify whether a raw PDI was actually emitted. Distinguish VMFB, `.pdir`, tile ELF, CDO, raw PDI, TXN/ERT ctrlcode and XCLBIN. Record producer provenance, sizes and hashes. Do not claim firmware acceptance or runtime success.

## 7. Safety and project policy

- ZERO production remains strict Rust-only. IREE/MLIR-AIE, Peano/LLVM-AIE, Bootgen and Python/C/C++ build tooling are isolated research-only, not ZERO production dependencies.
- No kernel, driver, firmware, boot, desktop, or system configuration changes.
- No NPU device open/ioctl, BO/HWCTX, firmware load, EXEC_CMD, command submission, inference or hardware tests without explicit user approval and the relevant safety gates.
- Never commit the user-provided `bonsai-q1-3072x5120.bin` or other private binary fixtures.
- Do not conflate tile ELF, CDO, PDI, TXN/ERT ctrlcode, XCLBIN or IREE `.pdir`.
- A compile-produced PDI is not proof that Phoenix firmware accepts it or that the design executes.

## 8. Important existing Rust TXN parser result

The Rust crate `crates/zero-aie-txn/` was committed and its owner-side structural test passed:
- `cargo fmt --all -- --check` passed.
- `cargo run -p zero-aie-txn --example inspect-txn -- ~/Downloads/zero-npu-lab/bonsai-q1-3072x5120.bin` passed.
- Fixture: 4,208 bytes, TXN 0.1, devGen 3, 6 rows, 4 columns, 1 memtile row, 112 operations; exact input consumption 4,208/4,208.
- Structural subset: PASS. Firmware semantics / device acceptance: NOT TESTED.
- Fixture SHA-256: `86408450a3c80307a73a690f89a048eeab20761e7e6217df6f0839d4edfc1925`.
- Do not commit the binary fixture.

## 9. New-chat continuation prompt

Paste this into a new chat:

```text
Continue the ZERO Phoenix/NPU1 compiler research from:
docs/research/PHOENIX-NPU1-SESSION-HANDOFF-2026-12-02.md

Read the handoff, current development checklist, cross-compilation report and owner-test document before proceeding. The IREE CMake source path has already been recovered and configured successfully with IREE_BUILD_PYTHON_BINDINGS=OFF; the existing build directory is preserved and Ninja reports no work to do. The native executable exists at ~/Downloads/zero-npu-lab/phoenix/source/iree-build/tools/iree-compile. Peano opt, llc, clang and llvm-readelf are present and match 19.0.0.2025052701+31d2aa6e.

Immediate task: verify native iree-compile --version and --iree-hal-list-target-backends, confirm amd-aie, resolve the harness's expected IREE prefix without guessing or copying binaries, then run scripts/research/phoenix-npu1-compile-only.sh in --probe-only mode. If the probe passes, continue to the guarded CPU-only NPU1 compile-only experiment.

Do not repeat completed build recovery. Keep all compiler work isolated and CPU-only. Do not perform NPU hardware/device/firmware/runtime operations. ZERO production remains Rust-only. Continue autonomously and stop only when owner-side testing or approval is required.
```


## 10. Owner-side build verification record — 2026-12-02

The IREE build-tree and Peano checks are recorded in section 1 above. The native compiler backend query and ZERO harness preflight remain pending; no NPU1 PDI has been generated. This section is a compact evidence pointer, not a claim of backend or artifact success.


## 11. Owner-side Phoenix compile-only result — 2026-12-02 14:38 UTC

**Status: COMPILE_OK (compiler-side only).** This section supersedes the earlier pending backend/preflight/compile statements above; those statements remain as historical checkpoints.

Verified from the owner's terminal output:
- Native compiler: `IREE compiler version (unknown)`, LLVM `23.0.0git`; installed compiler ran successfully.
- `--iree-hal-list-target-backends` includes `amd-aie`.
- Isolated install prefix: `~/Downloads/zero-npu-lab/phoenix/iree-install`.
- Harness v2 preflight: `PROBE_OK`, exit 0; all 16 compiler flags/enumerated values present; Peano metadata matched `19.0.0.2025052701+31d2aa6e`.
- Full harness: `status=OK`, `stage=done`, exit 0, pins enforced, timeout 900 seconds.
- Input generated by the pinned generator: static BF16 matmul, M=N=K=64, accumulate=false.
- Compiler target: `amd-aie`, `npu1_4col`, AMDXDNA HAL, Peano main-core compiler; Chess disabled for core/uKernel and uKernels disabled.
- Peano successfully generated and linked 16 AIE2 core ELF files (cores 1/16 through 16/16). The compiler generated CDO files, `design.bif`, `design.pdi`, an instruction-stream text dump and a VMFB.
- `iree-compile` exited 0. Harness result file records `status=OK`.
- `design.pdi` and dispatch PDI are each 43,216 bytes and share SHA-256 `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`. VMFB is 50,264 bytes, SHA-256 `5eddb8693df522ec77217af3b2128db0fb1c53a856ddae578b8e1fa393a51d31`.
- The owner output explicitly confirms no runtime/device command was invoked.

**Evidence location:** `~/Downloads/zero-npu-lab/phoenix/output-compile/`; preserve this directory. Key files: `RESULT.txt`, `compile-only.log`, `SHA256SUMS`, `diagnostics/`, and `dumped-executables/`.

**Not established:** PDI format conformance, firmware acceptance, driver acceptance, execution, inference, or hardware compatibility. Do not label this a validated firmware-ready PDI. The next gate is read-only artifact inspection: identify the PDI header/container and BIF/CDO relationship, inspect ELF headers/architecture and validate the manifest. No NPU hardware interaction is part of that gate.

Safety and architecture remain unchanged: ZERO production remains Rust-only; this IREE/Peano stack is isolated external research tooling. No device open/ioctl, BO/HWCTX, firmware load, command submission or inference was performed.


## 12. Owner-side read-only PDI / CDO / ELF inspection — 2026-12-02 14:47 UTC

**Status: PDI files and producer inputs identified; format interpretation is source-correlated, not firmware validation.**

Owner inspection of `~/Downloads/zero-npu-lab/phoenix/output-compile/` established:

- Exactly two `.pdi` files were found:
  - `dumped-executables/design.pdi`, 43,216 bytes.
  - `dumped-executables/matmul_64x64_64xbf16__dispatch_0_matmul_64_0.pdi`, 43,216 bytes.
- Both files have the same SHA-256, `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`, and identical first 256 bytes / embedded strings. This proves the two emitted paths currently contain identical bytes; it does not prove a separate dispatch-specific image was generated.
- The PDI header dump contains byte sequence `93 80 ca 14` at offset `0x28`, little-endian `0x14ca8093`, matching `id_code = 0x14ca8093` in the generated BIF. At offset `0x38`, bytes are `49 44 50 50` (ASCII `IDPP`, the little-endian representation of `PPDI`). AMD Bootgen documentation identifies `PPDI` as the partial/subsystem PDI identification string. This is strong structural evidence that the compiler emitted a Versal partial/subsystem PDI, rather than a VMFB or IREE `.pdir`; a complete header/table/partition parse has not yet been performed.
- The BIF contains one image named `aie_image`, image ID `0x1c000000`, with four ordered CDO inputs: `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`.
- CDO file sizes and SHA-256:
  - `aie_cdo_elfs.bin`: 23,568 bytes; `05ddd3fd8307bcabcc73bbdee11c6d2dbd227a7cd12dadc40cf939f5b750c0c4`.
  - `aie_cdo_init.bin`: 16,480 bytes; `e91841ae7ae834784f112b0c8916fba44ce6238e64c4acd6de8b979eb20372c5`.
  - `aie_cdo_switches.bin`: 5,640 bytes; `d2721d0c6d8d72d4d6d7f3f5c5f6d6764827154f0cd152708465698ff247c403`.
  - `aie_cdo_enable.bin`: 344 bytes; `31e218bbfeb2a1943db68b7919ea3b82082e919a3be369703b97f8c0ac02290d`.
- All 16 generated core files are ELF32, little-endian, ET_EXEC, machine `AMD/Xilinx AIEngine architecture`, flags `0x2`. This confirms AIE-target ELF outputs at the ELF header level; it does not prove that every segment is valid for the target firmware.
- The instruction-stream text dump is 3,383 bytes and consists of 32-bit hexadecimal words. It is a compiler-emitted instruction-stream representation, not yet classified as the generic Phoenix TXN fixture format or as firmware-accepted ctrlcode.
- The output inventory shows `design.pdi` and the dispatch PDI are identical; `phoenix_matmul.vmfb` remains a separate 50,264-byte IREE VMFB.

**Important open question:** the four CDO input sizes sum to 46,032 bytes, greater than the 43,216-byte PDI file. This needs an offline Bootgen/header/partition accounting check; do not infer compression, omission or corruption without inspecting the partition table and Bootgen behavior.

**Next gate:** use the pinned Bootgen's read/inspect mode or a source-grounded read-only PDI table decoder to report header, image and partition offsets/sizes and reconcile all four BIF inputs. Keep this CPU-only and offline. No PDI load, NPU query, driver operation, runtime, BO/HWCTX, CU configuration, command submission or inference. No binary fixture is to be committed to ZERO.

AMD reference: Bootgen User Guide UG1283, Versal Image Header Table / identification string; AMD Versal System Software Developers Guide UG1304, PDI composition and CDO partitions. These describe the PDI format and role of CDOs, not acceptance of this generated image by Phoenix firmware.


## 13. Next owner-side command — Bootgen read-only table inspection

AMD UG1283 documents `bootgen -arch versal -read <pdi>` as the read-only operation for displaying the boot header, image header table and partition headers. Use the exact Bootgen executable that the compile log invoked; do not select a different host/system version by guess.

From the lab:
```bash
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
OUT="$LAB/output-compile"
cd "$OUT"

grep -E 'Running command .*bootgen|Bootgen v' compile-only.log

BOOTGEN="$(sed -n 's/^Running command : \(.*\/bootgen\) -arch versal .*/\1/p' compile-only.log | tail -1)"
PDI="$OUT/dumped-executables/design.pdi"

test -x "$BOOTGEN" || { echo "Could not recover executable Bootgen path from compile log"; exit 1; }
test -s "$PDI" || { echo "PDI missing"; exit 1; }

"$BOOTGEN" -arch versal -read "$PDI"
```

This reads the existing PDI and prints metadata; do not add `-dump`, `-verify`, or any runtime/device operation. Return the complete output, especially image and partition headers, sizes, offsets and IDs. Use that evidence to reconcile the four CDO source sizes against the PDI partition layout. The source artifact must remain unchanged.


## 14. Correction — Bootgen is embedded in iree-compile (2026-12-02)

The attempted extraction of an external `bootgen` executable from `compile-only.log` returned no path. This is expected for the pinned IREE AMD-AIE implementation; the previous section 13 command assumed an external Bootgen process and must not be retried.

Pinned source evidence:
- `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`, `cmake/iree_aie_bootgen.cmake`, blob `244a4be18a9aa057176e9d153791d605d0e37295`: modifies Bootgen's `main.cpp` entry point to `iree_aie_bootgen_main`, compiles the Bootgen C/C++ sources into static library target `iree-aie-bootgen`, and links it into the compiler plugin.
- Same pinned source, `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`, blob `5bea25e0ec8562d100e190c603784ed822dd41b6`: declares `extern int iree_aie_bootgen_main(...)`; `generatePDI()` constructs argv equivalent to `-arch versal -image <design.bif> -o <design.pdi> -w` and calls the embedded function directly.
- The compile log therefore records the IREE compiler invocation, not a separate Bootgen executable invocation. PDI generation is performed in-process by the statically linked Bootgen code.

**Corrected next step:** check whether a separate standalone Bootgen executable is already available without assuming its path:
```bash
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
printf 'PATH bootgen: '
command -v bootgen || true
find "$LAB" -type f -name bootgen -perm /111 -printf '%p\n' 2>/dev/null
``
If no standalone executable is found, stop there and report that result. Do not try to invoke `iree-compile` with undocumented read flags, modify the pinned source tree, or build an unreviewed helper. The next research step will be to identify a reproducible, isolated way to build the pinned Bootgen CLI from a separate clean source copy, or implement a bounded read-only PDI table inspector from the pinned Bootgen source. No device/runtime action is permitted.


## 15. Owner-side Bootgen PDI extraction — 2026-12-02 15:04 UTC

**Status: PASS — pinned Bootgen CLI built and read-only PDI extraction completed.** This is offline host-side format inspection only.

Owner evidence:
- A standalone Bootgen executable was built in a separate pristine source copy extracted from the exact pinned Bootgen commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c`.
- The build reused the already-existing isolated OpenSSL headers and static `libssl.a` / `libcrypto.a` under the Phoenix lab. No source was changed in the IREE build tree.
- Build output produced an x86-64 Linux executable at `~/Downloads/zero-npu-lab/phoenix/bootgen-cli.Lkc94V/bootgen-src/bootgen`. Compiler warnings were emitted, including multiple existing vendor-source allocation/deallocation mismatch warnings in `imageheadertable-versal.cpp`; linking succeeded. This CLI is research tooling, not a ZERO production dependency.
- Bootgen version reported `v2024.1`. `bootgen -arch versal -read design.pdi` parsed the file successfully.
- PDI SHA-256 remains `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`; size 43,216 bytes.
- Bootgen reported **NO BOOT HEADER**, image header table version `0x00040000`, one image `aie_image` with ID `0x1c000000`, `id_code=0x14ca8093`, `extended_id_code=0x01`, `id_string=PPDI`, and exactly one partition `aie_image.0.0` of type CDO.
- Partition header values: `encrypted_length=0x29e0`, `unencrypted_length=0x29e0`, `total_length=0x29e0`, `partition_offset=0x54`, `section_count=1`, `load_addr=0xffffffff_ffffffff`, attributes `0x02000006`. Bootgen decoded partition type as `cdo`.
- The Bootgen `-dump <pdi> -dump_dir <dir>` read-only extraction completed and wrote exactly one file: `pdi-partition-dump/aie_image.0.0.bin`, 42,880 bytes, SHA-256 `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`.
- Extracted payload begins `04 00 00 00 43 44 4f 00` (little-endian version word 4 followed by ASCII `CDO\0`). This is direct byte evidence of a CDO-framed payload; detailed CDO command decoding and semantic validation have not been performed.
- The header's `total_length=0x29e0` equals 10,720; the extracted partition file is 42,880 bytes, exactly four times that value. Treat the displayed header field as a Bootgen-defined encoded length value pending source-level confirmation of its units; do not call this a discrepancy or assume bytes without confirming the Bootgen implementation.
- The four BIF input CDO files previously summed to 46,032 bytes. The extracted partition is 42,880 bytes, leaving a 3,152-byte difference. The precise reason for this difference is still unresolved; do not infer stripping, alignment, compression, padding or omission without tracing Bootgen's `ImportAieEngineElfCdo` / CDO merge implementation and comparing source/output byte ranges.
- All commands were offline host-side operations. No PDI load, NPU query, device open/ioctl, BO/HWCTX, firmware load, CU configuration, command submission or inference was performed.

**Next research gate:** inspect the pinned Bootgen implementation that imports and merges the four AIE CDO inputs, determine the units of the Versal partition length fields, and compare the four source CDOs against the extracted 42,880-byte payload using read-only hashes/offsets. Then inspect CDO v4 command framing from pinned source. Do not implement a Rust CDO parser until framing and record semantics are grounded. No generated PDI/CDO/ELF binary is to be committed to ZERO.


## 16. Pinned Bootgen CDO merge and PDI length-field trace — 2026-12-02

**Source-traced result:** the extracted payload is CDO v2.0, and the Versal PDI partition length fields are measured in 32-bit words. The earlier note in section 15 describing the payload as "CDO v4" was incorrect; the leading word `0x00000004` is the CDO header's `remaining_words` field, not a version number.

Exact pinned Bootgen source identities:
- Repository commit: `92e09bf37ea17d7b1f0e102a2548f27fb768651c`.
- `imageheadertable-versal.cpp`: blob `664cb736d379c2570491a90853f91a73f8f2eb3e`.
- `partitionheadertable-versal.cpp`: blob `5ed9bd7163f04fc90b9ca97d09c0fdd7efc66b95`.
- `partitionheadertable-versal.h`: blob `78c642cf3afad3a6b7acabcf56d67f14bd61a95c`.
- `cdo-binary.c`: blob `1f5586200dff8527ca9137777ad4e814cd9dde1f`.
- `cdo-load.c`: blob `707ab4cea0e77e5b7b53732a0e5cb949e6a984e9`.
- `cdo-npi.c`: blob `d3577245f29f890e39acad03ffd3a6e9b846134e`.
- `cdo-command.h`: blob `fd5a50a83edefa38d4283879e3423eeb385a9825`.

### Partition length units — resolved

- `VersalPartitionHeader::SetEncryptedPartitionLength`, `SetUnencryptedPartitionLength`, and `SetTotalPartitionLength` divide byte lengths by `sizeof(uint32_t)` before storing them in the PHT.
- `GetTotalPartitionLength` multiplies the stored word count by `sizeof(uint32_t)`; `ReadData` uses this returned byte count to read/dump the partition.
- Therefore PHT `total_length=0x29e0` means `0x29e0 * 4 = 42,880 bytes`. This exactly matches the extracted partition size. The PHT length is not a byte count.
- Extracted CDO header fields at offsets 0x00–0x10 decode as: `remaining_words=4`, identifier `CDO\0`, version `0x00000200` (2.0), body length `0x29db` words, checksum `0xffb08fdd`. The header length plus its five 32-bit header words gives `5 + 0x29db = 0x29e0` total words, or 42,880 bytes.

### Four-input merge path — source traced

For a normal Versal CDO partition, `VersalImageHeader::ImportCdo` calls `ParseCdos` with the ordered BIF file list. The pinned implementation:
1. Loads each input with `cdoseq_load_cdo`.
2. Re-serializes its decoded command sequence with `cdoseq_to_binary`.
3. Calls `cdocmd_post_process_cdo`, which decodes the serialized CDO and re-encodes it with CDO auto-alignment enabled.
4. Removes each processed CDO's `sizeof(VersalCdoHeader)` header and appends only its command-body bytes to the combined partition buffer.
5. Writes one replacement CDO v2.0 header at the start of the merged buffer, with a body length in 32-bit words and the complement-sum header checksum.

Thus the four BIF CDO inputs are not byte-concatenated verbatim: Bootgen decodes, re-encodes/post-processes, strips each individual CDO header, concatenates the resulting command bodies in file-list order, and creates one merged header.

### CDO v2 framing — source traced, parser scope still open

- CDO v2 header is five 32-bit words in this implementation: header-word count (4), identifier `0x004f4443` (`CDO`), version, payload word count, and checksum.
- `decode_cdo_binary` validates the header count/checksum and selects v2 for versions `>=1.50` and `<3.00`.
- `decode_v2` computes total words as `header_word_count + 1 + payload_word_count`; if the physical input contains more words than the declared total, it limits decoding to the declared total. This is a possible source of input-size reduction, but the owner's four CDO header declarations and physical sizes must be checked before attributing the observed delta.
- Each v2 command begins with a 32-bit word: low 16 bits are command ID; bits 16–23 encode argument-word count. A count value of 255 means the next word contains the extended argument count. The decoder has command-specific argument validation and nested PROC / block handling; this is not a flat fixed-record format.
- The post-process path enables `auto_align`; for certain DMA writes, keyhole writes, CFrame reads and PROC blocks, the encoder can insert NOP words to satisfy alignment constraints. This can change serialized size. Command-specific transformations and ignored trailing input words also need to be accounted for.

### Remaining exact size reconciliation

- Four original BIF CDO inputs: 46,032 bytes total (owner's earlier inventory).
- Extracted merged CDO partition: 42,880 bytes.
- Difference: 3,152 bytes.
- Source confirms that input headers are removed and every input is decoded/re-encoded before merging. It does **not** yet establish how much of the 3,152-byte difference comes from ignored trailing words, command re-encoding, marker removal, or other transformations.
- **Next owner-side evidence:** for each of the four input files, report physical size and the first five little-endian 32-bit header words. Compare physical size with the declared CDO word count `(header_words + 1 + payload_words) * 4`. Do not claim the delta is explained until this comparison and, if needed, per-file post-processed lengths are available.

No ZERO code was changed. No hardware/device/runtime operation occurred. The pinned Bootgen source is a reference for research only; ZERO production remains Rust-only.
