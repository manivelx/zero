# Phoenix NPU1 PDI-to-CU mapping contract

Date: 2026-12-03  
Target: AMD Phoenix XDNA1 / IREE AMD-XDNA NPU1  
Pinned producer/runtime: `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`  
Kernel baseline: Linux v6.18.66  
Status: **source-derived host-only artifact planning; no CU configuration or firmware message sent**

## 1. Source-derived mapping

The pinned IREE AMD-XDNA executable loader resolves the selected PDIR entry-point ordinal into:

- the entry-point name;
- the PDI index from `pdi_indices`;
- the PDI bytes from `pdis`;
- the instruction runlist index and its TXN words.

The pinned KMQ hardware-context constructor currently builds one CU record for its context. Its `cu_info` is initialized with the supplied CU name and PDI bytes, and `m_func` is explicitly initialized to `0`. During context initialization it:

1. allocates a cacheable PDI DEV BO;
2. maps it for host writes;
3. copies the selected PDI bytes;
4. synchronizes the PDI BO host-to-device;
5. places the BO handle in `cu_bo`;
6. places `m_func` in `cu_func`;
7. sends the CU configuration through CONFIG_HWCTX.

The pinned `open_cu_context` implementation later matches the requested kernel name against the stored CU name and returns its vector index. With the current single-entry context, the index is zero.

Relevant pinned files:

- `runtime/src/iree-amd-aie/driver/amdxdna/executable.cc`
- `runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/hwctx.cpp`
- `runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/hwctx.h`

## 2. ZERO planner

`zero-phoenix-artifact` now exposes:

- `IREE_NPU1_DEFAULT_CU_FUNCTION = 0`
- `CuArtifactPlan`
- `plan_npu1_cu_artifact(executable, entry_point_index)`

The planner resolves the entry-point name and PDI index, verifies that the referenced PDI payload exists, and reports its byte length and the source-derived CU function index. It does not allocate a DEV BO, copy PDI bytes, sync caches, create a context, or issue CONFIG_HWCTX.

The planner is intentionally limited to the pinned IREE NPU1 one-PDI/one-CU context construction path. It must not be generalized into a claim that every Phoenix firmware image uses CU function zero or that multi-PDI contexts are supported. The pinned IREE source itself comments that its flatbuffer executable path supplies one PDI/CU entry per hardware context today.

## 3. Separation of indices

These indices must remain distinct in the Rust runtime:

| Value | Meaning |
|---|---|
| PDIR entry-point ordinal | Selects a name and per-entry-point index fields |
| PDI index | Selects a byte payload in the PDIR PDI vector |
| CU vector index | Selects a configured CU in the hardware context |
| CU function | Firmware function selector stored in the CONFIG_CU record |
| CU BO handle | DRM handle identifying the PDI DEV BO |
| PDI device address | Device address encoded into the AIE2 CU configuration message |

For the current pinned IREE path with one entry point and one PDI, the PDIR entry ordinal, CU vector index and PDI vector index happen to be zero. This coincidence is not an ABI rule. ZERO must resolve and validate each field independently.

## 4. Validation boundary

The host-side planner validates the PDIR entry-to-PDI relationship and the expected IREE NPU1 function selector. It does not establish that:

- the PDI is accepted by firmware;
- the selected PDI contains the expected CU implementation;
- the function selector is valid for every PDI;
- the PDI device address is known before BO allocation and GET_BO_INFO;
- the kernel CONFIG_CU request succeeds;
- the firmware has loaded or activated the CU.

Those are later integration and hardware-validation gates. No BO, HWCTX, CONFIG_HWCTX, firmware or execution operation was performed while implementing this planner.
