# Phoenix IREE / Bootgen provenance results — 2026-12-03

**Evidence source:** owner-supplied read-only collector log  
`phoenix-iree-bootgen-provenance-20261203-170658.log`  
**Lab:** `~/Downloads/zero-npu-lab/phoenix`  
**Host recorded:** CachyOS, kernel `6.18.66-1-cachyos-lts`  
**Scope:** offline file, ELF and Ninja-metadata inspection only.

## Executive conclusion

**Bootgen is embedded in the IREE compiler shared library.** The build-tree and installed `libIREECompiler.so` files have identical SHA-256 hashes and ELF Build IDs. Their full ELF symbol tables contain the renamed Bootgen entry point, Bootgen classes, CDO encoder/post-processing functions and a local object-file marker for `cdo_driver.c`.

The Ninja build graph independently records the Bootgen static-library target and the AMD-AIE compiler target's dependency on it. The compiler shared library contains the corresponding local Bootgen symbols. Together these establish that the IREE compiler library includes the Bootgen implementation built from the locally modified pinned Bootgen checkout.

This does **not** make the separate standalone Bootgen executable the embedded binary. The standalone executable was built independently.

## 1. Compiler executables and shared library identity

| Artifact | SHA-256 | ELF Build ID |
|---|---|---|
| `source/iree-build/tools/iree-compile` | `7447578502c708d9989f82e4553a3dcef79f8e4ad2fa83c4248291ff8252ea35` | `c029c23aeecc983f98eed9c48bae3db95a78309c` |
| `iree-install/bin/iree-compile` | `3c8b5da55cff63058b9d3a9a9d12b83b79ed5f2e88331eaee8ce9f4bd255efcf` | `c029c23aeecc983f98eed9c48bae3db95a78309c` |
| Build-tree `lib/libIREECompiler.so` | `398238bd9b05319d5d7032b67eb2048fab2cd82886867255b8c7ce486b8823af` | `a0273bc35b02844c33502706b98daf343d46a8b2` |
| Installed `lib/libIREECompiler.so` | `398238bd9b05319d5d7032b67eb2048fab2cd82886867255b8c7ce486b8823af` | `a0273bc35b02844c33502706b98daf343d46a8b2` |

Both shared libraries are 329,184,464 bytes. The build-tree executable resolves the build-tree library; the installed executable resolves the installed library. The two library copies are byte-identical according to SHA-256 and have matching Build IDs.

The Python-bindings executable path checked by the collector was not present.

## 2. Embedded Bootgen evidence

The non-dynamic/full symbol table of each `libIREECompiler.so` contains local symbols including:

- `iree_aie_bootgen_main(int, char const**)`
- `BootGenApp::Run(int, char const**)`
- `cdoseq_to_binary`
- `cdocmd_post_process_cdo_seq`
- `cdocmd_post_process_cdo`
- `VersalImageHeader` methods, including `ParseCdos` and CDO processing functions
- ELF local FILE entry `cdo_driver.c`

The dynamic symbol query found no matching exported Bootgen symbols. This is consistent with the implementation being linked with local/hidden symbols; absence from the dynamic symbol table does not mean the code is absent.

The Ninja metadata records:
- a static target `lib/libiree-aie-bootgen.a`, compiled from the Bootgen source files under `source/third_party/bootgen`;
- the AMD-AIE compiler shared implementation's build dependency graph includes `iree-aie-bootgen`;
- a separate `libcdo_driver.a` target built from `cdo-driver/cdo_driver.c`;
- the resulting `libIREECompiler.so` contains Bootgen and CDO symbols.

**Provenance confidence:** high that Bootgen code from this source checkout is embedded in the compiler library. The collector did not hash the individual object files or archive, and did not retain a compact exact linker command with every archive argument. Those hashes/command details remain a useful reproducibility enhancement, not a reason to treat the library as unproven.

## 3. Bootgen source revision and local modifications

Submodule HEAD:

`92e09bf37ea17d7b1f0e102a2548f27fb768651c`

Tracked diff SHA-256:

`95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`

Modified tracked files:
- `cdo-alloc.c`
- `cdo-driver/cdo_driver.c`
- `cdo-npi.c`
- `main.cpp`

### Diff classification

| File | Observed change | Assessment |
|---|---|---|
| `cdo-alloc.c` | Replaces `#include <malloc.h>` with `#include <stdlib.h>`; `stdlib.h` is already included earlier in the file | Portability/build integration; no allocator algorithm change visible in this diff |
| `cdo-npi.c` | Same `malloc.h` to `stdlib.h` replacement; `stdlib.h` is already included earlier | Portability/build integration; no NPI algorithm change visible in this diff |
| `cdo-driver/cdo_driver.c` | Removes a “Generating” progress print, prefixes debug messages, and changes the debug-only BlockWrite pointer/address display | Diagnostic-output changes; CDO write construction statements shown in the diff are unchanged |
| `main.cpp` | Removes Windows-only OpenSSL applink include, removes success/banner logging, renames `main` to `iree_aie_bootgen_main` | Required library integration/entry-point adaptation plus removal of standalone CLI output; Windows applink effect is platform-specific and should remain documented |

The diff is not a pristine upstream checkout. It is an integration-patched working tree at the pinned commit. The changes shown do not alter the CDO command serialization algorithms, but the `cdo_driver.c` diagnostic output is observably different and the entry-point/platform integration changes are material to how Bootgen is hosted.

Do not describe the complete patch as “no changes” or as a byte-identical upstream Bootgen build.

## 4. Standalone Bootgen is separate

Standalone executable:

- Version banner: Bootgen v2024.1
- SHA-256: `87ba042056bc3ae7296a6167116826f756417df53973e6fcae42b66f41fa619c`
- ELF Build ID: `3d806cf8024f07bda6a3fa2dfd9db4c9e9ed3b7e`

It is a separate executable built from the pinned Bootgen source in a separate lab directory. Its hash is **not** the hash of the embedded implementation in `libIREECompiler.so`.

The collector invoked `bootgen -version`, which Bootgen rejected as a syntax error after printing its v2024.1 banner. The version is supported by the banner, but the collector's version-probe command must be corrected (use the supported help invocation or simply parse the banner).

## 5. Lock files

Four untracked files were found in the Bootgen submodule:

- `cdo-alloc.c.lock`
- `cdo-driver/cdo_driver.c.lock`
- `cdo-npi.c.lock`
- `main.cpp.lock`

All were zero bytes and had SHA-256:

`e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`

Their creation mechanism is not established by this report. Do not delete them as part of the forensic workflow without separately identifying their owner/process.

## 6. What is now closed and what remains open

**Closed by this evidence**
- Exact hashes and Build IDs for the IREE compiler shared library copies.
- Bootgen implementation presence inside `libIREECompiler.so`.
- Bootgen static-library target and AMD-AIE compiler dependency in the Ninja graph.
- Current four-file Bootgen diff has been read and classified at the source-diff level.
- Separate identity of the standalone Bootgen executable is recorded.

**Still open**
- Prove the exact final shared-library link response-file chain and identify whether/how the hashed Bootgen archive/object files were passed to the linker.
- Historical provenance of the four zero-byte lock files; current metadata cannot establish their creator.
- Firmware acceptance, NPU command execution and inference.

## 7. Safety and product boundary

This was an offline host-side inspection. No build, install, source edit, driver operation, ioctl, firmware action, command submission or inference was performed by the collector.

IREE, Bootgen and Peano remain isolated research tooling. ZERO production remains Rust-only. Final neural classification remains NPU-only; no CPU/GPU inference fallback is approved. Compiler artifact generation and Bootgen parsing do not establish firmware acceptance or physical NPU execution.


## 8. Updated owner collector — 2026-12-04

The read-only collector has been extended on `development` to close the remaining owner-evidence gaps in one report. In addition to sections 3b/3c (archive/object hashes and compact final-link references), it now records:

- lock-file inode, owner, permissions, mtime/ctime/birth-time metadata, extended attributes and current `lsof`/`fuser` holders when those tools are available;
- hashes, sizes, timestamps and file-type identification for the original `aie_cdo_*.bin` inputs, `design.pdi` and extracted `aie_image.0.0.bin` files found under the lab directory;
- the contents and SHA-256 of every `.bif` found under the lab directory, preserving the exact input file order as recorded by the BIF.

Owner rerun reviewed: `phoenix-iree-bootgen-provenance-20261204-132223.log`. It records the compile-produced fixture hashes and BIF order, Bootgen submodule HEAD/diff, archive/object inventory and lock-file metadata. The archive `libiree-aie-bootgen.a` is present (177,054 bytes; SHA-256 `adaa4414f52cf6727d96cda2d9cc8a069fdea13abb49aaf08cbe5ee1d461a444`). The first compact final-link extraction returned an empty Bootgen-argument list. This does not prove the archive was absent: the final link may pass arguments through a response file or via a different object-library route. The four zero-byte lock files had no live `lsof`/`fuser` holders at collection time, but their historical creator remains unknown.

The collector has since been extended (latest script blob `99bb82c631fdb561ef6d3ddc2e1c667b77d7f515`) so section 3c hashes the final shared-library link command, resolves response-file tokens, records response-file hashes and extracts Bootgen references, then cross-checks build-tree `.rsp`/`.response` files. Section 4d inventories the source checkout root, recursive submodule gitlinks and every nested Git checkout (including `.git` files and directories); section 5b hashes and records build IDs for compiler tools in the lab and on `PATH`, plus version output for LLVM tools. Synthetic tests supply a fake Ninja link command/response file and fake `llvm-mc`, asserting that the archive/object arguments and PATH tool identity are captured. CI #610 / run `47297280742` and CI #622 / run `47298157954` passed the collector regressions; CI #636 / run `47299019352` passed both synthetic response-file discovery and the AIE2 reference-encoding probe. The collector remains read-only; it does not modify source, lab artifacts or lock files. The owner can now run the combined workflow with `bash scripts/research/validate-phoenix-compiler-provenance-and-aie2-reference.sh`; this executes the collector and then the small AIE2 reference-encoding probe, producing separate timestamped reports under `~/Downloads/zero-diagnostics/`. It performs no hardware operation. The owner rerun remains required before closing the final-link evidence gap or pinning the local compiler.

The separate CDO fixture replay gate is now closed: see `PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md` §6C and the owner report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`.
