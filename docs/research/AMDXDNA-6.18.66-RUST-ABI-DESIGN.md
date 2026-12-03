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
