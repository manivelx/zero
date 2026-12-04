# Existing Phoenix XDNA1 toolchain assessment

**Date:** 2026-12-04  
**Target:** AMD Phoenix XDNA1 / NPU1, CachyOS, `amdxdna`, kernel family 6.18.66, firmware 1.5.2.380.

## Primary candidate: IREE AMD-AIE

The leading route is `nod-ai/iree-amd-aie`, using the IREE `amdxdna` HAL and Peano / LLVM-AIE:
- It is a whole-graph compiler/runtime plugin for AMD AI Engine workloads, rather than only a hand-authored single-kernel framework.
- Its compiler exposes the Phoenix target `npu1_4col`.
- The `amdxdna` HAL uses the in-tree Linux driver path; it is not the XRT C API executor that was previously source-audited as insufficient.
- ZERO's previous Phoenix lab already produced compile-only PDI/PDIR artifacts through IREE AMD-AIE. A preserved PDI passed a narrow context configuration smoke; no command or inference was executed.
- Community evidence reports Phoenix NPU1 workloads executing through IREE's `amdxdna` HAL. The cited machine used different kernel and firmware versions, so it is a compatibility lead, not proof for this host.

Useful source references:
- IREE AMD-AIE repository: https://github.com/nod-ai/iree-amd-aie
- Phoenix/XDNA1 community integration and benchmark notes: https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux
- Reported Phoenix `amdxdna` HAL issue: use the exact HAL selection and 4×4 usable compute geometry; the raw metadata's 5 columns must not be mistaken for 5 compute columns.

## Secondary candidate: MLIR-AIE / IRON + HRX

- Xilinx MLIR-AIE documents `npu1` as Phoenix/Hawk Point AIE2 with four usable compute columns.
- Peano / LLVM-AIE is the AIE2 compiler backend.
- HRX is an IREE-based `amdxdna` HAL runtime that consumes `final.xclbin` + `insts.bin` and can avoid XRT userspace.
- However, the current HRX runbook explicitly lists an XDNA2 NPU as its prerequisite. Generic docs expose an `npu1` selector, but that is not enough to assume end-to-end Phoenix support. HRX is therefore secondary until an NPU1 run is proven.

## Compatibility gates

- Pin IREE AMD-AIE commit, IREE submodules, Peano build, compiler flags, runtime and all dependency versions/hashes.
- Confirm the exact `amdxdna` HAL support for the owner's CachyOS 6.18.66 kernel family and firmware 1.5.2.380.
- Confirm the correct Phoenix geometry: `npu1_4col` (four usable compute columns, four compute rows); metadata's 5 total columns is not a 5-column compute target.
- Force `amdxdna` explicitly and reject any CPU backend/fallback.
- Audit the IREE C runtime API and HAL device/buffer lifetime before Rust FFI.
- Reuse existing compile artifacts only after their source/toolchain provenance and compatibility are confirmed.

## Explicit non-claims

No new IREE runtime was installed or executed by this repository update. No NPU command, DMA or inference was run. The existing PDI context smoke is a separate narrow acceptance result and does not prove command execution. No performance percentage is promised.

## Upstream references

- [IREE AMD-AIE](https://github.com/nod-ai/iree-amd-aie)
- [Phoenix XDNA1 community integration](https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux)
- [MLIR-AIE device support](https://github.com/Xilinx/mlir-aie/blob/main/docs/Devices.md)
- [MLIR-AIE HRX runtime](https://xilinx.github.io/mlir-aie/dev/programming_guide/hrx_runtime/)
