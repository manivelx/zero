# AMD XDNA1 6.18.66 Rust ABI and memory-lifetime design

Date: 2026-12-03  
Target: AMD Phoenix XDNA1 / NPU1, PCI ID 1022:1502, BDF 0000:14:00.1  
Host kernel: 6.18.66-1-cachyos-lts  
Source baseline: CachyOS/linux cachyos-6.18.66-1, compared with gregkh/linux v6.18.66  
Status: host-only source review and ABI declarations; no BO/HWCTX/CU/EXEC_CMD or inference

## 1. Purpose and safety boundary

This document records the exact 6.18.66 source facts that a future Rust direct-ioctl backend must preserve. It separates stable UAPI layouts from driver-private ERT packet definitions.

The new crate `crates/zero-amdxdna-abi` contains only `repr(C)` declarations, constants, compile-time size guards and host tests. It has `#![forbid(unsafe_code)]`, uses no external dependencies, and does not open the device or issue any ioctl. The existing metadata probe now imports the shared `GetInfo` and `AieMetadata` structures.

No device permission, kernel, driver, firmware, power policy, boot configuration or desktop setting was changed. This work does not authorize a hardware command test.

## 2. Exact source identity

The owner confirmed the installed/running kernel and module identity as 6.18.66-1-cachyos-lts. The eight relevant CachyOS source files were compared against upstream stable v6.18.66 and matched byte-for-byte:

- include/uapi/drm/amdxdna_accel.h
- drivers/accel/amdxdna/amdxdna_ctx.c
- drivers/accel/amdxdna/amdxdna_gem.c
- drivers/accel/amdxdna/aie2_ctx.c
- drivers/accel/amdxdna/aie2_message.c
- drivers/accel/amdxdna/amdxdna_ctx.h
- drivers/accel/amdxdna/npu1_regs.c
- drivers/accel/amdxdna/amdxdna_pci_drv.c

The UAPI, context ioctl/submit path, AIE2 firmware message/CU/PDI path, ERT definitions and NPU1 descriptor are unchanged between 6.18.65 and 6.18.66 in the compared files. GEM/HMM mapping and AIE2 scheduler lifecycle implementations changed and are detailed below.

## 3. 6.18.66 GEM/HMM mapping invariants

Pinned source: `drivers/accel/amdxdna/amdxdna_gem.c` at `gregkh/linux@v6.18.66`.

- HMM invalidation marks the mapping invalid and records the notifier sequence. On `MMU_NOTIFY_UNMAP`, it marks the mapping unmapped and queues a BO-owned `hmm_unreg_work` item on the driver's notifier workqueue.
- The BO-owned worker removes eligible mappings from that BO's mapping list. When the list becomes empty, the driver's heap `mem.userptr` is reset to `AMDXDNA_INVALID_ADDR`. The heap mapping is therefore a live prerequisite, not a one-time address discovery.
- HMM permissions are captured at `mmap()` time: the driver always requests faulting and adds write permission only when the VMA was writable. The source explicitly warns that changing permissions later with `mprotect()` is unsupported and can lead to faults or IOMMU faults.
- The ordinary GEM shmem mmap path rejects non-zero BO offsets. It maps shmem pages, changes the VMA to `VM_MIXEDMAP`, and inserts pages with `vm_insert_pages()`.
- The custom mixed-map fault handler uses `vmf_insert_page()` for ordinary struct pages. It returns `VM_FAULT_SIGBUS` if the page array is absent, the shmem object has been marked unusable, or the computed page offset is outside the BO.
- The VMA open callback increments the shmem page-use count and GEM VMA reference for fork-created mappings; the close callback drops the page-use count and GEM VMA reference.
- The imported dma-buf path is separate and invalidates the corresponding mapping state; it is not part of ZERO's first heap path.

### Required Rust wrapper invariants

1. Create the heap with zero BO offset and map exactly the validated BO range.
2. Choose the required read/write permissions before mmap; do not call mprotect afterward.
3. Retain the heap mapping for the full lifetime of every dependent DEV BO and hardware context.
4. Release resources in reverse dependency order only after submitted jobs are known complete.
5. Do not partially unmap the heap VMA or apply memory-advice operations that can discard backing pages.
6. Avoid forking the NPU worker while a heap mapping is active until the forked-VMA/process-specific HMM-notifier interaction is separately validated.

These are conservative userspace constraints derived from pinned source, not a claim that a kernel bug has been reproduced.

## 4. 6.18.66 AIE2 scheduler and teardown

Pinned source: `drivers/accel/amdxdna/aie2_ctx.c` at `gregkh/linux@v6.18.66`.

- The driver initializes a device-level scheduler array sized by the hardware-context limit and an IDA allocator.
- Each context allocates one scheduler slot from the shared pool and creates its scheduler entity against that slot.
- Context teardown waits for idle, stops the selected scheduler, releases the firmware resource, marks the context stopped, restarts the scheduler, destroys the entity, waits until submitted-job and freed-job counters match, then returns the scheduler slot and releases syncobj/command-buffer/heap resources.
- This is an internal kernel lifecycle change; it does not change UAPI structure layouts or userspace ioctl request numbers. It reinforces the need for a single-context, single-in-flight-command first proof and strict userspace ownership/cleanup.

## 5. Rust ABI declarations

The dependency-free `zero-amdxdna-abi` crate pins the Linux 6.18.66 x86_64 ABI and declares:

- QoS, HWCTX create/destroy/config, CU config header/entry, BO create/info/sync, EXEC_CMD, GET_INFO and AIE metadata structures.
- Compile-time size/alignment guards and tests for the expected layouts.
- DRM ioctl request numbers derived from command base, direction, command ID and structure size, with exact numeric tests.
- Source-private ERT opcodes, header masks and the 16-byte START_NPU prefix layout.

The ERT constants are driver-private, not stable UAPI. The crate intentionally has no packet builder or hardware submission path. The mutating SET_STATE request is deliberately not exposed here.

## 6. ABI layout and request expectations

| Structure | x86_64 size |
|---|---:|
| QoS info | 24 |
| Create HWCTX | 56 |
| Destroy HWCTX | 8 |
| CU config entry | 8 |
| CU config header | 8 |
| Configure HWCTX | 24 |
| Create BO | 32 |
| Get BO info | 48 |
| Sync BO | 24 |
| EXEC_CMD | 56 |
| GET_INFO | 16 |
| AIE version | 8 |
| AIE tile metadata | 16 |
| AIE metadata | 64 |

| Request | Numeric value |
|---|---:|
| CREATE_HWCTX | 0xC0386440 |
| DESTROY_HWCTX | 0xC0086441 |
| CONFIG_HWCTX | 0xC0186442 |
| CREATE_BO | 0xC0206443 |
| GET_BO_INFO | 0xC0306444 |
| SYNC_BO | 0xC0186445 |
| EXEC_CMD | 0xC0386446 |
| GET_INFO | 0xC0106447 |

These are x86_64 Linux ioctl request values for the pinned UAPI only.

## 7. ERT_START_NPU source-private packet prefix

Pinned source: `drivers/accel/amdxdna/amdxdna_ctx.h` at `gregkh/linux@v6.18.66`.

- ERT command-chain opcode: 19.
- ERT_START_NPU opcode: 20.
- Header fields: state bits 0–3; extra CU-mask count bits 10–11; payload word count bits 12–22; opcode bits 23–27.
- START_NPU payload prefix: instruction buffer device address (u64), instruction byte size (u32), property count (u32), followed by property/regular argument words.
- Prefix size: 16 bytes.

The packet builder remains intentionally unimplemented until the instruction/PDI/argument artifact contract is source-backed. The host must not guess CU masks, property words, function indexes, tile counts or memory sizes.

## 8. Remaining blockers and decision

- The Rust-only Phoenix AIE emitter/compiler and a valid minimal artifact remain blocked / not demonstrated.
- PDI/ELF acceptance by firmware has not been established.
- No BO, HWCTX, CU configuration, EXEC_CMD, command completion or neural inference has been tested by ZERO.
- Hardware command submission remains NO-GO until the artifact/emitter gate is met and the owner separately approves the exact test.

Next host-only work: review the new crate and CI results, then design a resource-ownership/state-machine layer that can be tested without opening the accelerator. Do not run a hardware command or change host configuration as part of that work.


## 8. BO, CU configuration and EXEC_CMD source constraints

Pinned sources are the v6.18.66 files `amdxdna_gem.c`, `amdxdna_ctx.c`, `aie2_message.c` and `aie2_msg_priv.h`.

### 8.1 Buffer-object creation and mapping

- CREATE_BO rejects non-zero flags. A client can have only one device heap; its size cannot exceed the NPU descriptor's device-memory size.
- The device heap establishes the device-memory allocator and kernel mapping, but its host user pointer remains invalid until the userspace heap mmap/HMM registration succeeds.
- DEV BO creation rounds size to PAGE_SIZE, requires a mapped heap, rejects zero or over-heap allocations, and allocates from the heap with alignment 1 << max(PAGE_SHIFT, dev_mem_buf_shift). Phoenix NPU1 uses shift 15, so this is 32 KiB.
- GET_BO_INFO requires ext, ext_flags and pad to be zero. For DEV BOs, map_offset is AMDXDNA_INVALID_ADDR; DEV BOs are not separately mmap'ed. Other BO types return a GEM mmap offset.
- A CMD BO must be at least one command header. On first command-BO lookup, the driver maps it and rejects sizes above 32 KiB. ZERO's first executor should enforce this limit before allocation.

### 8.2 Cache synchronization is not command completion

The pinned SYNC_BO handler validates offset and overflow, clamps the requested range to the BO, pins the object, and flushes CPU cache lines. In the inspected implementation the direction field is not used to select a different path. A zero-size request pins/unpins but does not flush. This ioctl is cache synchronization only; it is not a fence wait and must not be mistaken for command completion.

### 8.3 CU configuration

- CONFIG_HWCTX accepts a CU parameter buffer no larger than PAGE_SIZE.
- The pinned AIE2 message header defines MAX_NUM_CUS as 32.
- Every CU entry must have zero padding and reference a DEV BO. The kernel converts the BO device address by shifting right by the device-memory buffer shift (15 for Phoenix NPU1), then packs the supplied CU function index.
- The PDI BO and function index must come from a validated artifact manifest; do not guess them.

### 8.4 EXEC_CMD and job lifetime

- The ioctl currently supports exactly one command BO per submission and rejects arg_count above 4095.
- cmd_handles is treated as a scalar command-BO handle (the kernel narrows it to u32); args is a userspace pointer to an array of u32 BO handles.
- The command BO must resolve to AMDXDNA_BO_CMD. The first lookup maps it and enforces the 32 KiB upper bound.
- Argument BOs are looked up, pinned and held by GEM references in the scheduler job. The driver releases those references during job cleanup. ZERO must retain the associated user-level handles and backing allocations until the returned timeline point is complete.
- The driver derives a CU index from the command's CU mask and rejects a command with no selected CU. For the first proof, use one mask word with exactly one configured CU selected.

### 8.5 Fixed ERT_START_NPU payload requirement

The pinned AIE2 message structure defines the firmware EXEC_DPU payload as 35 u32 words. The ERT_START_NPU prefix is 16 bytes (instruction-buffer device address, instruction byte size, property count). The kernel then copies all 35 words immediately after that prefix into the fixed firmware payload.

Therefore the host-side validator requires exactly 16 + (35 × 4) = **156 bytes** of START_NPU payload after the CU-mask word. This is stricter than the kernel's diagnostic-only length check: the inspected code logs when the payload is short or oversized but still performs the fixed-size copy. ZERO must not rely on that check. The structural validator rejects truncated, undersized, oversized, multi-mask and invalid-CU packets before any future submit call.

Pinned limits recorded in the host ABI crate:
- MAX_ARG_COUNT: 4095.
- Maximum configured CUs: 32.
- Maximum user CMD BO size accepted by the first submission lookup: 32 KiB.
- EXEC_CMD command BO count: exactly one.
- START_NPU firmware argument payload: 35 words / 140 bytes, plus the 16-byte prefix.

This is a source-derived host-side validation rule. No firmware command has been submitted, and no PDI has been accepted by the device.


## 9. Overlay PDI versus START_NPU ctrlcode buffer

The pinned Linux v6.18.66 AMD NPU documentation and driver source distinguish two different binary objects that must not be conflated:

- **Overlay/PDI:** supplied through CU configuration (CONFIG_HWCTX_CU). The CU configuration entry references a DEV BO and a function index. This PDI is retained by the hardware context for as long as the configured CU exists.
- **Ctrlcode/instruction buffer:** the ERT_START_NPU prefix contains an instruction-buffer device address and byte size. The firmware EXEC_DPU request forwards this address/size. It is not the PDI address.
- **Heap mapping:** AIE2 context setup calls a host-buffer mapping operation with the device heap's user pointer and size. DEV BOs are suballocations from that mapped heap. The workload's ctrlcode and tensor buffers therefore live in the heap address space; their exact BO ranges must be retained while a job is active.
- **Command and argument BOs:** EXEC_CMD receives one CMD BO and an array of argument BO handles. The kernel pins those argument BOs for the scheduler job. ZERO's host-side validator now has a separate range-check helper that verifies the START_NPU instruction address/size is covered by one of the DEV BO ranges retained by that job. The caller must construct that range list from the same DEV BO handles supplied to EXEC_CMD.

The ABI crate's range check is structural only. It does not prove that the BO contains valid ctrlcode, that the PDI matches the CU function, or that firmware accepts the workload. Those remain artifact/compiler and hardware gates.

Pinned documentation reference: `https://github.com/gregkh/linux/blob/v6.18.66/Documentation/accel/amdxdna/amdnpu.rst`.


## 10. ERT_START_CU versus ERT_START_NPU

The pinned `amdxdna_ctx.h` defines distinct opcodes:

- `ERT_START_CU = 0`: AIE2 execute-buffer path. `aie2_message.c` copies a fixed `execute_buffer_req.payload[19]` (76 bytes) from the command payload after the CU mask. The kernel's length check is diagnostic-only; it logs an oversized payload but still performs the fixed copy. For shorter declared payloads, the source bytes still need to exist in the mapped CMD BO. ZERO's structural validator requires the full 76-byte copy area to be present and any bytes beyond the declared ERT count to be zero-filled.
- `ERT_START_NPU = 20`: separate DPU-style path. Its prefix is 16 bytes and the kernel copies 35 u32 words (140 bytes) following it into the fixed firmware payload. ZERO's DPU validator requires exactly 156 bytes after the CU mask.

These validators cover different driver paths and are not interchangeable. The current IREE/MLIR-AIE compile-only artifact does not by itself prove which command packet the eventual Rust executor must use. The exact command ABI must be matched to the selected compiler/runtime artifact path before hardware submission.
