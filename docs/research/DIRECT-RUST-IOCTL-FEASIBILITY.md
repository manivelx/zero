# Direct Rust XDNA1 ioctl feasibility — ZERO

Date: 2026-12-01
Status: **conditional GO for continued Rust-only source/prototype work; NO-GO for hardware command submission at this time**
Target: AMD Ryzen 7 8700F, Phoenix XDNA1/NPU1, PCI ID `1022:1502`, expected BDF `0000:14:00.1`
Kernel source baseline: upstream stable `gregkh/linux@v6.18.65`; matching CachyOS source tag `CachyOS/linux@cachyos-6.18.65-1`
Related map: `docs/research/AMDXDNA-6.18.65-ABI-MAP.md`

## 1. Decision

The exact v6.18.65 kernel source exposes a coherent set of userspace interfaces from which a Rust program could, in principle, construct a direct NPU1 execution path:

- DRM accelerator open and per-client SVA setup;
- device-heap and device-buffer allocation;
- hardware-context creation and CU/PDI configuration;
- command-buffer and argument-BO submission;
- KMQ ERT command conversion to the firmware DPU execution request;
- completion through the context's DRM syncobj timeline.

This is a **structural feasibility finding**, not a working executor. ZERO has not created a BO or hardware context, configured a CU, submitted `EXEC_CMD`, or executed an AIE instruction. No command-submission experiment is approved by this report.

The path is therefore:
- **GO:** continue Rust-only ABI modelling, safe wrappers, host-independent tests and artifact/compiler research.
- **NO-GO:** hardware BO/HWCTX/CU/EXEC_CMD experiments until the Rust-only artifact/emitter gate is met, the installed host kernel package is confirmed, the full source/ABI review is signed off, and the owner separately approves the exact hardware test.

No C++ shim, XRT runtime, Python worker, Python IRON, Peano/aiecc binary, or inference fallback is approved.

## 2. Source baseline and target-specific facts

The ABI map records the relevant CachyOS source tag and matching blob SHAs against upstream stable v6.18.65. The installed local package version still needs to be confirmed before any hardware use.

The v6.18.65 NPU1 descriptor in `drivers/accel/amdxdna/npu1_regs.c` establishes:
- VBNV `RyzenAI-npu1`;
- `AMDXDNA_DEV_TYPE_KMQ` (kernel-managed queue);
- first usable column index 1;
- device-memory allocation alignment shift 15, i.e. 32 KiB;
- column alignment policy `COL_ALIGN_NONE`;
- hardware-context limit 6;
- the AIE2 operation table.

The user's approved metadata-only query independently returned a 5-column × 6-row array with 4 core rows per column and AIE version 1.1. This is runtime metadata evidence, not proof of command execution.

**KMQ consequence:** do not implement an UMQ/doorbell submission path for this NPU1 target. The 6.18.65 UAPI still contains UMQ-related fields in the common context structure, but the NPU1 descriptor is KMQ. Do not infer that a field's presence in a shared structure means NPU1 uses it.

## 3. Required v6.18.65 lifecycle

### 3.1 Open the expected accelerator

Open only the verified accelerator node after checking the PCI identity and driver. The DRM open path establishes per-client SVA state; opening the device is not merely a passive file open. A future Rust wrapper must fail closed if the identity, driver, or ABI does not match.

### 3.2 Create and map the device heap before allocating device BOs or creating a context

The source requires a per-client device heap:
1. Issue `CREATE_BO` with type `AMDXDNA_BO_DEV_HEAP`, zero flags and zero `vaddr`; the requested size must not exceed the device's reported device-memory size.
2. Call `GET_BO_INFO` to obtain the GEM mmap offset.
3. Map that BO using the returned offset and a bounded, validated length.
4. Keep the mapping alive for every device BO and context that depends on it.

The v6.18.65 GEM mmap path registers the user mapping through the HMM/SVA path. On the first mapping, the driver records the VMA start as the heap's `mem.userptr`. Context initialization later passes this host address and heap size to firmware through `aie2_map_host_buf`. Device-BO allocation rejects the heap if this user pointer is still invalid.

The mapping's access permissions are fixed at mmap time; the driver source warns that changing them later with `mprotect()` is unsupported. A future implementation must choose the required read/write permissions at map time and retain the mapping until all dependent contexts and BOs are destroyed.

### 3.3 Allocate device-memory BOs from the mapped heap

The driver computes device-BO alignment as:

`1 << max(PAGE_SHIFT, dev_mem_buf_shift)`

For this NPU1 descriptor that is 32 KiB. A device BO receives:
- a device address allocated from the heap;
- a host user pointer derived from the heap mapping plus allocation offset;
- a kernel virtual pointer derived from the heap's kernel mapping plus offset.

For `AMDXDNA_BO_DEV`, `GET_BO_INFO` returns `AMDXDNA_INVALID_ADDR` as `map_offset`; it is not separately mmap'ed. The returned `vaddr`/device address and the retained heap mapping describe its CPU/device access.

The CU configuration handler specifically looks up each `cu_bo` and rejects it unless its type is `AMDXDNA_BO_DEV`. It converts the PDI BO device address to the firmware field using the device's buffer-alignment shift, and includes the supplied `cu_func`. Thus a valid PDI/ELF image must be placed in a device BO and the function index must come from the artifact/compiler contract. ZERO has not established that artifact contract yet.

### 3.4 Create the hardware context only after the heap is mapped

The v6.18.65 `CREATE_HWCTX` handler:
- requires `ext` and `ext_flags` to be zero;
- copies a valid `amdxdna_qos_info` from the userspace pointer `qos_p`;
- passes `num_tiles`, `mem_size` and `max_opc` into the device-specific context initialization;
- returns a context handle and syncobj handle.

The NPU1 AIE2 initialization path requires the device heap to exist, pins it, creates internal scheduler command buffers, initializes the DRM scheduler, computes a column allocation, allocates the AIE resource, maps the heap's host address into firmware, and creates a DRM syncobj timeline.

The column count is computed as `num_tiles / metadata.core.row_count`. The observed core-row count is 4. The driver checks that the result is nonzero and within the device's column limit, but the code does not explicitly reject a non-multiple before integer division. ZERO must validate divisibility itself and derive tile/column requirements from the actual artifact; it must not guess `num_tiles` or `mem_size`.

Context creation can resume the NPU through runtime PM. It is not a read-only operation.

### 3.5 Configure the CU/PDI before submitting commands

`CONFIG_HWCTX` with `DRM_AMDXDNA_HWCTX_CONFIG_CU`:
- accepts a pointer to a variable-length CU configuration;
- limits the copied parameter buffer to `PAGE_SIZE`;
- requires nonzero `num_cus`;
- requires zero padding;
- only accepts configuration while the context is in INIT state;
- sends the CU configuration to firmware and transitions the context to READY on success.

Each CU entry contains a BO handle and function index. The kernel verifies that the BO is `AMDXDNA_BO_DEV`, converts its device address to the PDI address unit, and includes `cu_func`. This is an active firmware configuration operation and can resume the NPU.

The exact PDI binary layout, CU function numbering, partition metadata and emitter output are not yet established for ZERO. This is a hard dependency, not a detail to fill with guessed values.

### 3.6 Build the command BO and ERT_START_NPU packet

For a user submission:
- the command BO handle is mandatory and must identify an `AMDXDNA_BO_CMD`;
- the command BO must be at least large enough for `struct amdxdna_cmd`;
- the command lookup path rejects command BOs larger than 32 KiB;
- the v6.18.65 driver accepts exactly one command BO per `EXEC_CMD` request (`cmd_count == 1`);
- the kernel's `MAX_ARG_COUNT` is 4095; ZERO should initially use a much smaller, fixed, validated argument list;
- `cmd_handles` is the scalar command BO handle carried in the 64-bit field, not a pointer to an array;
- `args` is a userspace pointer to an array of 32-bit argument BO handles.

The driver pins/retains the referenced argument BOs for the submitted job. The command BO is parsed as an ERT packet. For `ERT_START_NPU` (opcode 20), the payload begins with:
- instruction-buffer device address (`u64`);
- instruction-stream byte size (`u32`);
- instruction-property count (`u32`);
- property and regular argument words.

For a non-chain command, the CU index is derived from the first set bit in the CU mask. The NPU1 AIE2 path converts the packet to the firmware DPU request (`MSG_OP_EXEC_DPU`), including instruction address, size, property count, CU index and payload.

This proves the kernel's expected transport shape. It does **not** prove that ZERO can produce a valid PDI, instruction stream, CU mask, argument layout or firmware-compatible artifact. That remains blocked on the Rust-only emitter/compiler and artifact specification.

### 3.7 Cache synchronization

The v6.18.65 `SYNC_BO` handler validates the handle and range, pins the BO as needed, and performs CPU cache flushing for the mapped memory. The inspected handler does not branch on `direction`, despite the direction field and UAPI comments. ZERO must not assume that the kernel implements distinct directional behavior based on that field.

A future implementation must use explicit, range-checked synchronization around host/NPU ownership transitions and verify the actual behavior on the target. It must not skip synchronization based only on the parameter name.

### 3.8 Completion and timeline wait

The driver creates a syncobj for each context. On submission it assigns a monotonically increasing sequence number, attaches the job's finished fence to the context syncobj timeline at that sequence point, and returns the sequence in `EXEC_CMD`. The response handler marks the command complete/error/abort/timeout and signals the fence.

The corresponding wait path for this kernel is the generic DRM `DRM_IOCTL_SYNCOBJ_TIMELINE_WAIT` against the returned context syncobj handle and returned sequence point. The v6.18.65 XDNA UAPI does **not** define the newer `DRM_IOCTL_AMDXDNA_WAIT_CMD`.

ZERO must use a finite deadline, cancellation policy and structured error handling. Do not copy a wait-forever policy from a reference runtime.

### 3.9 Teardown and failure handling

The driver context teardown waits for pending work, stops the DRM scheduler, releases firmware resources, destroys the internal syncobj reference, releases internal command BOs, unpins the heap and frees context state. The syncobj handle returned to userspace is separately owned by userspace and must also be destroyed after it is no longer needed. GEM handles and the heap mapping must be released only after all dependent jobs and contexts are finished.

The scheduler has timeout recovery logic that stops/restarts the context. This is not proof that every firmware hang is recoverable or that a caller will receive a successful result. ZERO must treat timeout/device-loss as inference failure and return no class ID.

## 4. Reference-runtime comparison: AMD XDNA SHIM 2.21.75

The pinned AMD SHIM source is useful for understanding the broad lifecycle and generic syncobj timeline wait. It is **not** a drop-in implementation guide for the host's 6.18.65 UAPI.

The inspected `amd/xdna-driver@2.21.75` host source:
- uses a context create/configure/destroy sequence;
- creates BOs and obtains BO info;
- submits one command BO with an array of argument BO handles;
- supports a syncobj timeline wait at the returned sequence point;
- also references `DRM_IOCTL_AMDXDNA_WAIT_CMD`.

The newer SHIM/UAPI baseline includes interfaces and enum naming not present in the 6.18.65 kernel UAPI, including `WAIT_CMD` and newer BO naming such as `AMDXDNA_BO_SHARE`; the 6.18.65 target uses `AMDXDNA_BO_SHMEM` and does not expose `WAIT_CMD`. Shared structure names or similar layouts do not establish binary compatibility. The SHIM's common context code also carries UMQ-related fields even though this target's NPU1 descriptor is KMQ.

The SHIM's timeline wait helper is useful evidence that the returned sequence is waited as a syncobj timeline point. Its helper requests an unbounded wait; ZERO must instead implement a bounded wait. No XRT or AMD SHIM code is being compiled, linked or added to ZERO.

## 5. Remaining blockers and risk

1. **Installed package confirmation:** the source package metadata and relevant blob SHAs match the upstream v6.18.65 source baseline, but the exact installed `linux-cachyos-lts` package/version on the target host has not yet been captured in this phase.
2. **Rust-only artifact compiler:** no complete Rust-only AIE emitter/compiler has been demonstrated. Python IRON and C++ Peano/aiecc remain prohibited.
3. **PDI/instruction format:** ZERO has not defined or emitted the PDI image, instruction stream, CU function index, partition, instruction properties or exact tensor/argument BO layout.
4. **Runtime details:** `mem_size`, `max_opc`, QoS policy, heap sizing and artifact-driven tile/column requirements need source-backed values, not guessed defaults.
5. **Phoenix completion risk:** the third-party RLX direct path reports a Phoenix command-completion hang on a different/newer kernel ABI. It is not reproduced on ZERO's host, but it makes timeout, recovery and no-hang safeguards mandatory.
6. **No hardware execution evidence:** no BO, HWCTX, CU config, EXEC_CMD, ERT packet or AIE compute has been tested by ZERO.

## 6. Acceptance decision

The kernel ABI is sufficiently mapped to continue a host-independent Rust transport design and Rust-only artifact/compiler research. It is not sufficient to authorize hardware command submission.

Before a hardware test can be proposed:
- confirm the installed kernel package and running kernel match the audited source baseline;
- finish the Rust-only artifact/emitter gate and produce a valid minimal PDI/instruction artifact;
- finish field-by-field ABI/layout tests and a bounded completion/cleanup design;
- document the exact BO sizes, CU config, ERT packet, argument handles, syncobj point and timeout;
- obtain separate explicit owner approval for the specific BO/HWCTX/EXEC_CMD experiment.

## 7. Pinned source references

- [Linux v6.18.65 XDNA UAPI](https://github.com/gregkh/linux/blob/v6.18.65/include/uapi/drm/amdxdna_accel.h)
- [Linux v6.18.65 context ioctls and submit path](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_ctx.c)
- [Linux v6.18.65 GEM/BO/mmap/sync path](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_gem.c)
- [Linux v6.18.65 AIE2 context/scheduler path](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/aie2_ctx.c)
- [Linux v6.18.65 AIE2 message and CU/PDI path](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/aie2_message.c)
- [Linux v6.18.65 ERT command definitions](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_ctx.h)
- [Linux v6.18.65 NPU1 descriptor](https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/npu1_regs.c)
- [AMD XDNA SHIM 2.21.75 host platform reference](https://github.com/amd/xdna-driver/blob/2.21.75/src/shim/host/platform_host.cpp)

## 8. Installed kernel revalidation: CachyOS 6.18.66-1 (2026-12-01)

### 8.1 Host evidence

The user ran read-only checks and supplied:
- Running kernel: 6.18.66-1-cachyos-lts
- Installed package: linux-cachyos-lts 6.18.66-1
- Installed module: /lib/modules/6.18.66-1-cachyos-lts/kernel/drivers/accel/amdxdna/amdxdna.ko.zst
- Module vermagic: 6.18.66-1-cachyos-lts SMP preempt mod_unload
- PCI driver binding: /sys/bus/pci/drivers/amdxdna for 0000:14:00.1

This confirms the running kernel, installed package and module vermagic agree on 6.18.66. The driver is bound to the expected NPU PCI function.

### 8.2 Exact source comparison

Fetched eight files from upstream gregkh/linux v6.18.65, upstream gregkh/linux v6.18.66, and CachyOS/linux cachyos-6.18.66-1:
- include/uapi/drm/amdxdna_accel.h
- drivers/accel/amdxdna/amdxdna_ctx.c
- drivers/accel/amdxdna/amdxdna_gem.c
- drivers/accel/amdxdna/aie2_ctx.c
- drivers/accel/amdxdna/aie2_message.c
- drivers/accel/amdxdna/amdxdna_ctx.h
- drivers/accel/amdxdna/npu1_regs.c
- drivers/accel/amdxdna/amdxdna_pci_drv.c

All eight CachyOS 6.18.66 file blob SHAs exactly match their upstream v6.18.66 counterparts. The UAPI header, context ioctl implementation, AIE2 message/CU/PDI implementation, ERT definitions, NPU1 descriptor and PCI driver are byte-identical between v6.18.65 and v6.18.66 except for the two changed implementation files below.

### 8.3 Changes that matter to ZERO

**GEM and HMM/SVA mapping (amdxdna_gem.c) changed materially:**

- HMM invalidation/unregistration work is now queued against the GEM BO rather than an individual mapping object.
- The unregistration worker drains eligible mappings from the BO's mapping list and resets the heap user pointer when the list becomes empty.
- The normal GEM shmem mmap path now explicitly rejects non-zero BO mmap offsets.
- Instead of eagerly faulting every page with repeated handle_mm_fault(), the new path uses vm_insert_pages() and marks the VMA VM_MIXEDMAP.
- New custom mixed-map VMA fault/open/close operations use vmf_insert_page() for ordinary struct pages and maintain shmem page references across VMA lifetime/fork.
- The imported dma-buf mapping path has separate handling and invalidates the relevant mapping state.

**ZERO impact:** implement and test the actual 6.18.66 mapping behavior. Do not copy the old 6.18.65 eager-fault assumption into Rust wrappers or tests. The heap VMA's lifetime, page references, fork behavior, mapping offsets, and teardown ordering need explicit treatment. Keep the heap mapping alive throughout every dependent BO/context use.

**AIE2 scheduler internals (aie2_ctx.c) changed:**

- Scheduler instances are initialized and managed as a device-level pool sized by the hardware-context limit.
- Each context allocates a scheduler slot from an IDA and initializes its entity against that scheduler.
- Context teardown returns the slot to the pool instead of finalizing a private scheduler instance.
- The scheduling call sites now use the scheduler pointer stored in the context private structure.

**ZERO impact:** this is a kernel-internal scheduling/lifecycle change, not a change to the userspace context/submit structures. Context concurrency, resource limits and scheduler behavior must be considered against the 6.18.66 implementation.

### 8.4 What did not change

Across the compared versions, these relevant source files are byte-identical:
- UAPI header amdxdna_accel.h
- Context ioctl/EXEC_CMD path amdxdna_ctx.c
- AIE2 firmware message and CU/PDI configuration aie2_message.c
- ERT packet definitions amdxdna_ctx.h
- NPU1 device descriptor npu1_regs.c
- PCI/driver registration amdxdna_pci_drv.c

Therefore the previously documented ioctl field layouts, one-command-BO submission model, ERT_START_NPU packet structure, NPU1 KMQ descriptor, PDI BO type and syncobj timeline completion path remain supported by the 6.18.66 source comparison. This is source-level compatibility evidence, not a successful runtime execution test.

### 8.5 Revised decision

- Installed kernel/package/module identity: CONFIRMED 6.18.66-1 from user-supplied read-only command output.
- CachyOS source tag vs upstream relevant source: EXACT MATCH for all eight audited files.
- UAPI and command-submission structure compatibility with 6.18.65: UNCHANGED in compared files.
- GEM/HMM mmap and AIE2 scheduler implementation: CHANGED; Rust design must target 6.18.66.
- Hardware BO/HWCTX/CU/EXEC_CMD and inference: NOT TESTED.

The direct Rust ioctl path remains conditionally plausible for host-independent work. Hardware command submission remains blocked by the missing strict-Rust AIE artifact/compiler path and requires separate explicit owner approval. No NPU ioctl beyond the previously approved metadata GET_INFO query was performed during this revalidation.
