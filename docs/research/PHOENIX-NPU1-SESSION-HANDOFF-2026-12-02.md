# Phoenix / NPU1 Build Session Handoff — 2026-12-02

> Purpose: durable handoff for a new ZERO development chat. This records the evidence and exact stopping point so work can resume without repeating the investigation.
>
> Repository: https://github.com/manivelx/zero  
> Branch: `development`  
> Branch HEAD checked during handoff: `041b3b1bb8eaaa61fbf005d3f9d38b6d788410e3`  
> Host/lab: CachyOS, Ryzen 7 8700F / Phoenix XDNA1; lab root `~/Downloads/zero-npu-lab/phoenix`.

## 1. Current outcome

**The pinned Phoenix/NPU1 compiler has not yet completed a successful build or generated a PDI.** The work is still CPU-only compiler/artifact research. No NPU device operation, firmware interaction, BO/HWCTX creation, command submission, inference, or hardware test has been performed or authorised.

The captured IREE build log shows progress through at least 3,405/3,691 Ninja actions; the failing compilation area was optional Python runtime bindings. The exact final completed-action count is not treated as established. The reported diagnostics involved CPython 3.11 `pyconfig.h` redefining `_POSIX_C_SOURCE` and `_XOPEN_SOURCE` against the newer CachyOS/glibc headers, with warnings promoted to errors. This is a host-header / optional Python-binding build issue, not evidence of an AMD-AIE target compiler failure. Do not patch system headers or alter the pinned CPython headers to hide it.

The attempted workaround used the CMake option `IREE_BUILD_PYTHON_BINDINGS=OFF`, but the command was run with the wrong source directory:
```text
cmake -S "$LAB/source" -B "$LAB/source/iree-build" -DIREE_BUILD_PYTHON_BINDINGS=OFF
CMake Error: The source directory ".../phoenix/source" does not appear to contain CMakeLists.txt.
```
The cache still reports:
```text
IREE_BUILD_PYTHON_BINDINGS:BOOL=ON
```
Therefore the option has **not** been applied successfully. The immediate next step is to read the original source path from the existing cache, verify its CMakeLists.txt, then reconfigure the existing build directory (do not delete/recreate it).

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

### Step 1: Apply the Python-binding option using the cached source directory

Run:
```bash
LAB="$HOME/Downloads/zero-npu-lab/phoenix"
BUILD="$LAB/source/iree-build"
SRC="$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$BUILD/CMakeCache.txt")"

printf 'Cached CMake source: %s\\n' "$SRC"
test -f "$SRC/CMakeLists.txt" || {
  echo "ERROR: cached source directory has no CMakeLists.txt; stop and inspect CMakeCache.txt"
  exit 1
}

cmake -S "$SRC" -B "$BUILD" -DIREE_BUILD_PYTHON_BINDINGS=OFF
grep '^IREE_BUILD_PYTHON_BINDINGS:' "$BUILD/CMakeCache.txt"
```
Only proceed if CMake succeeds and the cache reports `OFF`. Preserve the existing build directory and all completed object files.

### Step 2: Resume the existing build

```bash
cmake --build "$BUILD" --parallel 6
```
Capture the complete output to a new timestamped log. Do not run CTest or hardware tests as part of this step.

### Step 3: Verify compiler install

After a successful build, locate the configured install prefix from CMakeCache/build configuration and install only the compiler artifacts needed by the compile-only harness. Verify:
- `iree-compile --version`
- `iree-compile --iree-hal-list-target-backends` includes `amd-aie`
- Peano tool executables and exact version metadata
- pinned generator script and its required Python module

### Step 4: Run harness preflight only

Use the repository harness with `--probe-only`. Check every pin, tool and flag report. Do not generate/compile until the probe passes without pin mismatches.

### Step 5: Compile-only artifact experiment

Run the already-reviewed no-uKernel NPU1 compile-only path. Keep the exact NPU1 target, AMDXDNA raw-PDI route, Chess disabled and uKernels set to none. Preserve all logs/intermediates and SHA-256 manifests. Do not execute the resulting module.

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
Continue the ZERO Phoenix/NPU1 compiler research from the repository handoff:
docs/research/PHOENIX-NPU1-SESSION-HANDOFF-2026-12-02.md

First read that handoff, then inspect the current development branch and the existing docs/scripts before giving commands. Do not repeat completed research. Current immediate task: recover CMAKE_HOME_DIRECTORY from $HOME/Downloads/zero-npu-lab/phoenix/source/iree-build/CMakeCache.txt, verify the real CMakeLists.txt path, and apply IREE_BUILD_PYTHON_BINDINGS=OFF to the existing build directory. The previous command failed because it incorrectly used $LAB/source as the CMake source. Preserve the build cache and resume the existing build. Keep all compiler work CPU-only and isolated. Do not perform any NPU hardware/device/firmware/runtime operations. ZERO production stays Rust-only. Continue autonomously and stop only when owner-side testing or approval is required.
```
