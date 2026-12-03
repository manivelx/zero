# AMD XDNA1 Research Ledger for ZERO

Research snapshot: 2026-11-30. Hardware target: Ryzen 7 8700F, PCI device 1022:1502, CachyOS, kernel 6.18.65-1-cachyos-lts.

## Host evidence supplied by the user

- PCI device 14:00.1 is AMD IPU Device [1022:1502].
- Kernel driver in use: amdxdna; module loaded from the in-tree kernel path.
- /dev/accel/accel0 exists, group render, mode 0666.
- Kernel log says amdxdna_accel_driver initialized.
- xrt-smi was not found in PATH.
- ldconfig showed no XRT/XDNA shared libraries.
- No inference has been run. Driver binding is not proof of model execution.

## Project comparison

### AMD/IRON

Repository: https://github.com/amd/IRON
License: Apache-2.0.

AMD describes IRON as a Python programming API for Ryzen AI NPUs built on MLIR-AIE. Its documented hardware support includes NPU1 (Phoenix/Hawk Point, AIE2) and NPU2. It provides operators, graphs, model applications and per-device tuning. This is research reference only; ZERO does not use IRON or Python. The repository's model table lists Llama 3.2 1B/3B, Granite and EmbeddingGemma on NPU1; Gemma 4's NPU1 audio/vision towers are not listed as tested, while the text decoder is.

Source inspection found a Conv2d graph in iron/common/feature_map.py and a Gemma 4 audio tower in iron/applications/gemma4/audio.py. The inspected Conv2d implementation converts weights to bfloat16 and composes GEMM/copy operations. IRON identifies bfloat16 as its main data type. This is strong evidence for convolutional/audio graph building blocks, but does not prove an INT8 end-to-end command classifier on this machine.

IRON documentation says NPU1 dispatches model steps separately, unlike NPU2 full-device loop execution. This is relevant to latency and host dispatch overhead.

### Xilinx/mlir-aie and Peano

Repository: https://github.com/Xilinx/mlir-aie
License: Apache-2.0 with LLVM exception for relevant toolchain components.

MLIR-AIE provides MLIR dialects, dataflow/tile abstractions, DMA/ObjectFifo support, AIE kernel libraries, and the aiecc compilation pipeline. Peano is the LLVM-based AIE compiler backend. IRON exposes a higher-level Python API over this stack. These are source research references only; C++-implemented compiler binaries and Python APIs are not approved for ZERO.

Official documentation describes compilation from an IRON design to MLIR, lowering, Peano compilation, xclbin/instruction artifacts, then XRT runtime binding.

### AMD XDNA driver and XRT

Repository: https://github.com/amd/xdna-driver

The conventional AMD userspace stack pairs the kernel driver with the XRT base runtime and XDNA plugin/SHIM. However, XRT and the SHIM are C++-implemented and are not approved in ZERO's production dependency chain under the strict Rust-only policy. AMD's repository remains useful as a source reference for the kernel ioctl sequence.

Version matching matters. AMD's driver repository warns that mismatched XRT SHIM, kernel driver and NPU firmware can cause missing ioctl support, enumeration failures or command aborts. Firmware must never be replaced speculatively.

### Open-XDNA

Repository: https://github.com/Scottcjn/open-xdna
License: AGPL-3.0 for the project's original work, with commercial licensing noted by its authors.

Useful findings from source inspection:
- It builds XRT and the XDNA SHIM from amd/xdna-driver.
- It installs the XDNA device-discovery library libxrt_driver_xdna.so as well as libvxdna.so.
- It uses a matched staging amdxdna driver and firmware for the XRT version it tested.
- It uses MLIR-AIE/IRON and Peano to compile AIE2 kernels.
- It demonstrates an int16 matrix multiplication and an MLP composition; in its tiny MLP example, ReLU and requantization run on the host. That example therefore does NOT satisfy ZERO's strict rule that all neural inference operations run on the NPU.
- Its vision examples demonstrate NPU convolution primitives.

ZERO will use this project as a bring-up and troubleshooting reference, not copy its AGPL code into ZERO.

### IREE / iree-amd-aie

Reference project: https://github.com/nod-ai/iree-amd-aie
Reproducible integration example: https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux

IREE provides an alternative graph/model compilation path, including ONNX-oriented workflows and a persistent runtime. The inspected wake-word example in ryzen-npu-linux dispatches dense layers to the NPU but performs ReLU and fixed-point requantization on the CPU. It is useful as an integration example, but must be redesigned before it can meet ZERO's NPU-only neural inference rule.

## Important kernel/XRT compatibility finding

The user's running kernel is 6.18.65. Inspection of the upstream Linux v6.18 source shows DRM_IOCTL_AMDXDNA_GET_ARRAY support in the in-tree driver, but the inspected v6.18 aie2_pci.c does not contain the newer telemetry implementation. Linux 6.19 changelog material lists further amdxdna telemetry/resource ioctl work. Therefore we must not assume XRT 2.25.0 is fully compatible with the user's 6.18.65 in-tree driver merely because /dev/accel/accel0 exists.

Arch/CachyOS package research also found a potentially dangerous version mismatch reported in November 2026: xrt 2.25.0 paired with xrt-plugin-amdxdna 2.21.75. Do not install or update one without verifying a matching package set. The currently published CachyOS package pages showed xrt-plugin-amdxdna 2.21.75; Arch testing showed XRT 2.25.0. Exact repository state must be checked on the host before installation.

A community CachyOS guide demonstrates a userspace-only XDNA plugin build that avoids replacing the in-tree driver on a different, XDNA2 machine. This is a useful packaging pattern, not proof of XDNA1/Phoenix compatibility.

## ZERO Rust-only runtime source audit (2026-12-01)

A source-level PoC-0 report is maintained at [Rust/XRT C API feasibility](research/RUST-XRT-C-API-FEASIBILITY.md). The follow-on upstream kernel handler map is [amdxdna 6.18.65 ABI map](research/AMDXDNA-6.18.65-ABI-MAP.md).

Key result:
- XRT 2.21.75's C API includes device, buffer, PL-kernel and legacy AIE-graph entry points.
- The current MLIR_AIE overlay executor examined in RLX uses `register_xclbin + xrt::hw_context + xrt::kernel`; the inspected XRT headers expose those modern context/kernel interfaces as C++ classes without matching C entry points.
- RLX's source comments report that the plain C `load_axlf` route returns “Operation not supported” on `amdxdna`. This is third-party evidence, not a reproduction on the ZERO host.
- Therefore L0 is a no-go for the current MLIR_AIE overlay executor. This does not prove all XRT C APIs are unusable; a separate graph-style artifact path would need its own proof.
- The next Rust-native execution candidate is direct `amdxdna` ioctls. RLX's direct Phoenix path is reported parked due to a command that never completed, but it uses a kernel 7.0 header while ZERO runs 6.18.65. Do not port its ABI blindly.
- The exact Linux 6.18.65 UAPI was compared with the AMD XDNA 2.21.75 UAPI mirror. There are ioctl, QoS, KMQ/UMQ and BO-semantics differences that require an exact source-level ABI map.
- The AMD XDNA 2.21.75 build script writes to global Git config unless isolated/patched and defaults its install prefix to `/opt/xilinx/xrt`. Do not run it unmodified. `-nokmod` is not a blanket no-side-effect guarantee.

No XRT packages were installed and no build, ioctl submission, driver, firmware, boot or system change was performed during this source audit. XRT and its C++ runtime are reference-only, not approved production dependencies.

## Follow-on ABI and contract progress (2026-12-01)

- The CachyOS LTS package metadata pins `CachyOS/linux@cachyos-6.18.65-1`; the amdxdna UAPI and relevant driver source files fetched from that tag have identical blob SHAs to upstream stable v6.18.65. The source map is in [AMDXDNA-6.18.65-ABI-MAP.md](research/AMDXDNA-6.18.65-ABI-MAP.md).
- A Rust-only `zero-npu-probe` crate has been added. Default mode reads PCI sysfs only. Its explicit `--allow-transient-npu-resume` mode issues one AIE metadata GET_INFO query; the kernel may temporarily resume the NPU. It does not allocate buffers/contexts or submit commands. The code is not yet compiled or run on the target host.
- `zero-npu-contract` now returns a typed `ClassId` rather than an arbitrary byte vector. This makes the process boundary carry only the final NPU-selected class ID, not logits or confidence values. Tests remain unrun.

## Recommended path

1. Keep the existing kernel driver, firmware, boot configuration and desktop untouched.
2. Read-only inspect installed kernel/package version, firmware files, PCI identity, render permissions and memlock. Do not install XRT.
3. Continue the direct Rust ioctl source audit against the exact CachyOS kernel implementation. Use XRT 2.21.75 only as a source reference; do not build or install it under the current strict language policy.
4. Resolve the Rust-only AIE emitter/compiler path. Python-free C++ binaries are not approved.
5. Verify device identity and ABI before any command submission. Enumeration alone is not execution proof.
6. Run a minimal neural model with every learned operation (including activation) on the NPU. Host-side audio DSP is permitted; host-side neural layers/activations are not.
7. Test INT8 specifically. If the exact NPU1 toolchain does not support the needed INT8 operator set reliably, evaluate a supported precision such as int16 or bfloat16. Do not silently relax the NPU-only requirement.

## Model direction

Candidate: a compact audio command classifier using deterministic log-Mel features and one or more convolutional layers plus a classifier head. The input feature extraction may run on CPU. All learned convolution, activation, pooling/normalization and classifier operations must execute on XDNA1. INT8 remains a candidate precision, not a proven requirement. A small, fully NPU-resident graph is preferred over a larger architecture with CPU neural fallback.

## Primary sources

- AMD XDNA driver: https://github.com/amd/xdna-driver
- AMD IRON: https://github.com/amd/IRON
- MLIR-AIE build guide: https://xilinx.github.io/mlir-aie/dev/Building/
- MLIR-AIE compilation stages: https://xilinx.github.io/mlir-aie/dev/programming_guide/compilation_stages/
- Open-XDNA bring-up guide: https://github.com/Scottcjn/open-xdna/blob/main/docs/BRINGUP.md
- Open-XDNA results: https://github.com/Scottcjn/open-xdna/blob/main/RESULTS.md
- IREE/MLIR-AIE comparison: https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux/blob/main/docs/MLIR-AIE.md
- Linux v6.18 amdxdna source: https://github.com/torvalds/linux/tree/v6.18/drivers/accel/amdxdna
- CachyOS XRT plugin package: https://packages.cachyos.org/package/extra/x86_64/xrt-plugin-amdxdna

## Historical host-specific follow-up: XRT userspace candidate (2026-11-30; superseded by Rust-only policy)

The user supplied a second diagnostic confirming:
- `/sys/bus/pci/devices/0000:14:00.1/fw_version` = `1.5.2.380`.
- `vbnv` = `RyzenAI-npu1`.
- Kernel config has `CONFIG_FW_LOADER_COMPRESS=y` and `CONFIG_FW_LOADER_COMPRESS_ZSTD=y`; the compressed firmware symlinks are not evidence of a missing firmware blob.
- `amdxdna` initialized without an AMD XDNA firmware error in the supplied boot log.
- The NPU exposes an accelerator sysfs node.
- User memlock soft limit is 8192 KB.
- Repository packages currently offer XRT 2.25.0 and XDNA plugin 2.21.75; neither is installed. There are no cached XRT packages.

### Superseded XRT proposal — not authorized

The earlier research considered matching XRT 2.21.75 + amd/xdna-driver 2.21.75 source and a userspace-only `-nokmod` build. That proposal is superseded by the owner's strict Rust-only policy and the PoC-0 source audit:
- XRT's C API does not expose the modern `register_xclbin + hw_context + kernel(MLIR_AIE)` executor flow examined in RLX.
- XRT and its AMD XDNA SHIM are C++-implemented dependencies and are not approved for ZERO production.
- The AMD 2.21.75 build script also writes to global Git config unless isolated/patched and defaults to `/opt/xilinx/xrt`.
- `-nokmod` is not a blanket no-side-effect guarantee.
- Do not build, install, link or execute XRT unless the owner explicitly grants a third-party C++ exception.

The current runtime research direction is direct Rust `amdxdna` ioctls against the verified CachyOS `cachyos-6.18.65-1` kernel source. No ioctl submission has been made. See [the ABI map](research/AMDXDNA-6.18.65-ABI-MAP.md).

### Existing lab preparation

- `scripts/zero-npu-userspace-preflight.sh` remains a read-only diagnostic.
- `docs/NPU-USERSPACE-LAB.md` is retained as historical source/build research and explicitly marks the XRT build procedure unauthorized.

### Sources for this follow-up

- AMD driver build script and `-nokmod`: https://github.com/amd/xdna-driver/blob/main/build/build.sh
- AMD driver README and package behavior: https://github.com/amd/xdna-driver
- AMD XDNA plugin install hook (DKMS/module reload): https://github.com/amd/xdna-driver/blob/main/build/arch/xrt-plugin-amdxdna.install
- XRT 2.21.75 release provenance: https://github.com/Xilinx/XRT/releases/tag/2.21.75
- MLIR-AIE non-Ubuntu / in-tree-driver build notes: https://github.com/Xilinx/mlir-aie/blob/main/docs/buildHostLinNonUbuntu.md
- XDNA1 example using XRT 2.21.75: https://github.com/drakosha/whisper-xdna
- CachyOS userspace-only build reference (XDNA2): https://github.com/craigchandler/ryzen-ai-arch


## Phoenix NPU1 CDO merge and Bootgen re-encoding — 2026-12-02

Detailed evidence ledger: [Phoenix CDO/PDI/Bootgen investigation](research/PHOENIX-CDO-PDI-BOOTGEN-INVESTIGATION.md).

A read-only investigation of the generated Phoenix AIE partition established:

- BIF input order: `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`.
- Four inputs total 46,032 bytes, with four 20-byte headers and 11,488 payload words.
- Extracted AIE CDO partition is 42,880 bytes, with one 20-byte CDO v2.0 header and 10,715 payload words.
- Complete-file size delta: 3,152 bytes. Header consolidation explains 60 bytes; the payload delta is **773 words / 3,092 bytes**.
- Ordinary Bootgen `ImportCdo -> ParseCdos` decodes the source CDOs into command sequences and re-serializes them before constructing one merged CDO header.
- The inspected encoder omits comments and has command-specific serializers, including compact/write and specialised command encodings.

**Unresolved:** exact command-level attribution of all 773 payload words and proof that every command's semantics are preserved. Comment omission is confirmed but has not been quantified. Do not claim the delta is explained.

**Call-graph correction:** auto-alignment is enabled in the separate `cdocmd_post_process_cdo()` path. The ordinary AIE `ParseCdos()` path has not been shown to call it. The special SLR/NoC-marker merge path and AIE ELF import path must not be conflated with ordinary `type=cdo` merging.

No PDI firmware acceptance, NPU command execution or inference is implied. This is offline source/artifact analysis only; ZERO production remains Rust-only and vendor Bootgen/IREE/Peano remain research-only.


## 2026-12-03 Phoenix CDO reconciliation and compiler provenance

- Owner inventory reconciles the four ordered CDO inputs (11,488 payload words) to the extracted AIE CDO partition (10,715 payload words): 540 WRITE64 → WRITE conversions (−540 words), 300 MASK_WRITE64 → MASK_WRITE conversions (−300 words), and 35 additional NOP commands (+67 words), net −773 with zero aggregate residual.
- Pinned Bootgen source `92e09bf37ea17d7b1f0e102a2548f27fb768651c` was checked locally: `ParseCdos` calls `cdoseq_to_binary` then `cdocmd_post_process_cdo`; the latter enables `auto_align=1`. The earlier statement that this post-process call was not established on the ordinary path is withdrawn.
- The +67 NOP words are consistent with auto-alignment, but individual NOP-to-command alignment causes have not been checked. Byte-for-byte replay and semantic equivalence remain open.
- Owner recorded hashes for three IREE compiler executables and the separately built standalone Bootgen binary. The compiler dynamically loads `libIREECompiler.so`; its exact hash and Bootgen object/link provenance remain open. See [Phoenix/NPU1 cross-compilation report](research/PHOENIX-NPU1-CROSS-COMPILATION.md) §15.
- Current Bootgen submodule HEAD is pinned, but the current worktree is dirty: four modified tracked files, four zero-byte lock files, diff SHA-256 `95dcde671c20411290ad1af9bd55da75c3d52d54eac2e0d996feb86298c40ea7`. Current diff semantic review is pending.
- Research remains host-only and quarantined. No firmware load, BO/HWCTX/CU configuration, command submission or inference has occurred.
