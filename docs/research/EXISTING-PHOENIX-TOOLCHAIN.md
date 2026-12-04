# Existing Phoenix XDNA1 toolchain assessment

**Date:** 2026-12-04  
**Target:** AMD Phoenix XDNA1 / NPU1, CachyOS, `amdxdna`, kernel family 6.18.66, firmware 1.5.2.380.

## Findings from upstream documentation

1. Xilinx MLIR-AIE documents `npu1` as the Phoenix/Hawk Point AIE2 device family, with four usable compute columns and the memory/shim rows. The target is not XDNA2/`npu2`.
2. Peano / LLVM-AIE is the compiler backend used by the MLIR-AIE toolchain for AIE2 tile code.
3. Current MLIR-AIE documentation describes HRX as an opt-in runtime using `libhrx`, an IREE-based runtime with an `amdxdna` HAL. It consumes the same `final.xclbin` + `insts.bin` artifacts as the XRT backend and documents an XRT-userspace-free build/run route.
4. HRX exposes a C ABI used by the IRON Python binding. Its documented implementation includes a process-wide context, persistent host-mapped/device-visible tensors, executable caching and dispatch chaining.
5. HRX must be selected explicitly. MLIR-AIE's default `auto` mode can fall back to CPU-only tensors when XRT is absent; that behavior is forbidden for ZERO. Any smoke harness must force HRX and fail if HRX is unavailable.
6. A community Phoenix XDNA1 workload has demonstrated MLIR-AIE/Peano/XRT execution on real hardware. Its hardware/firmware/software versions differ from the owner's system and it is not evidence that this host will work.
7. The MLIR-AIE non-Ubuntu build guide describes Arch and other non-Ubuntu distributions as experimental/community-contributed. It documents building only the XRT userspace shim for the in-tree driver route; this is not automatically required for HRX and must not be blindly followed.

## Candidate decision

Use MLIR-AIE/IRON + Peano + HRX as the first stack to test because it maps to Phoenix NPU1 and offers an XRT-userspace-free runtime option. First perform a read-only inventory, pin a compatible release/commit and inspect the HRX C ABI. Then compile and execute a minimal known-answer workload with HRX explicitly forced.

## Unresolved compatibility questions

- Does the selected HRX release support NPU1/Phoenix with the owner's firmware 1.5.2.380?
- Does the amdxdna HAL in that release match the owner's CachyOS 6.18.66 kernel UAPI and KMQ path?
- Can the external compiler produce a package accepted by that runtime on this device?
- Can ZERO call the required HRX API through a stable, documented C ABI with safe Rust ownership/lifetime rules?
- What is the exact model operator/precision support for the intended command classifier?
- Does the toolchain work on CachyOS without replacing the in-tree driver or changing persistent host configuration?

## Explicit non-claims

No HRX package/library has been installed or loaded by this repository update. No model was compiled or dispatched. No hardware command, DMA or inference was executed. The previous owner PDI context smoke is a separate narrow acceptance result and does not prove HRX compatibility.

## Upstream references

- [MLIR-AIE HRX runtime](https://xilinx.github.io/mlir-aie/dev/programming_guide/hrx_runtime/)
- [MLIR-AIE non-Ubuntu build guide](https://github.com/Xilinx/mlir-aie/blob/main/docs/buildHostLinNonUbuntu.md)
- [MLIR-AIE device support](https://github.com/Xilinx/mlir-aie/blob/main/docs/Devices.md)
- [Phoenix XDNA1 community workload evidence](https://github.com/drakosha/whisper-xdna)
- [IREE AMD-AIE compiler project](https://github.com/nod-ai/iree-amd-aie)
