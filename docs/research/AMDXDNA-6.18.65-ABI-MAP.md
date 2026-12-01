# amdxdna Linux 6.18.65 ABI Map — ZERO Direct Rust Research

Date: 2026-12-01
Status: source research plus one successful metadata-only GET_INFO hardware query; no command-submission ioctl has been issued by ZERO
Reference kernel: upstream stable `gregkh/linux@v6.18.65`
Host kernel recorded for ZERO: `6.18.65-1-cachyos-lts`
CachyOS source verification: the `linux-cachyos-lts` package metadata at `CachyOS/linux-cachyos@d16eb41f38a434414c4c8e9bfdc5a1c3d7c81ed5` pins source tag `CachyOS/linux@cachyos-6.18.65-1`. The fetched UAPI and relevant amdxdna driver files at that CachyOS tag have the same blob SHAs as the upstream stable v6.18.65 files listed below. This verifies the source baseline for the relevant driver files; the installed package version should still be confirmed locally before hardware use.

## 1. Device identity and open semantics

The v6.18.65 driver registers PCI device ID `0x1502` and selects `dev_npu1_info` for NPU1. The NPU1 descriptor reports:
- VBNV: `RyzenAI-npu1`;
- device type: `AMDXDNA_DEV_TYPE_KMQ`;
- first column: 1;
- device-memory buffer alignment shift: 15 (32 KiB);
- device memory base/size from the NPU1 device constants.

The normal DRM open handler binds an IOMMU SVA context to the process address space and obtains a PASID. Therefore opening `/dev/accel/accel0` is not just a plain file open internally; the driver establishes per-process SVA state. No global configuration change is implied, but open failure may expose IOMMU/SVA compatibility issues.

NPU1 is KMQ. Do not design an UMQ/doorbell fast path for this target based on newer NPU2/NPU4 documentation. The NPU1 device descriptor's KMQ type is the relevant source fact.

## 2. v6.18.65 UAPI structures

Source: `include/uapi/drm/amdxdna_accel.h`, upstream stable v6.18.65, blob `a1fb9785db777155210eadee618ce07cbf75c645`.

The following 64-bit ABI sizes are calculated from the field declarations and natural C alignment. They must still be checked by Rust compile-time size/alignment assertions before use.

| Structure | Expected size | Notes |
|---|---:|---|
| `amdxdna_qos_info` | 24 bytes | Six `u32` fields: gops, fps, dma_bandwidth, latency, frame_exec_time, priority |
| `amdxdna_drm_create_hwctx` | 56 bytes | Three leading `u64`, then eight `u32` fields |
| `amdxdna_drm_destroy_hwctx` | 8 bytes | handle + pad |
| `amdxdna_drm_config_hwctx` | 24 bytes | handle, param_type, pointer/value, size, pad |
| `amdxdna_drm_create_bo` | 32 bytes | flags, vaddr, size, type, handle |
| `amdxdna_drm_get_bo_info` | 48 bytes | extension fields, handle/pad, map_offset, vaddr, xdna_addr |
| `amdxdna_drm_sync_bo` | 24 bytes | handle, direction, offset, size |
| `amdxdna_drm_exec_cmd` | 56 bytes | extension fields, context/type, command/argument pointers, counts, sequence |
| `amdxdna_drm_get_info` | 16 bytes | param, buffer_size, buffer pointer |
| `amdxdna_drm_query_aie_version` | 8 bytes | major + minor |
| `amdxdna_drm_query_aie_tile_metadata` | 16 bytes | Five `u16` values + three `u16` padding values |
| `amdxdna_drm_query_aie_metadata` | 64 bytes | Array geometry, AIE version and core/memory/shim tile metadata |
| `amdxdna_drm_query_firmware_version` | 16 bytes | Four `u32` values |
| `amdxdna_drm_get_array` | 24 bytes | param, element size/count, pad, buffer pointer |

Do not hardcode request numbers from another kernel release. Derive each `DRM_IOWR` request from the exact UAPI enum, `DRM_COMMAND_BASE`, and the exact structure size used by the installed kernel.

## 3. Context creation order and prerequisites

### 3.1 Create and map the device heap first

The v6.18.65 `aie2_hwctx_init` handler requires `client->dev_heap` to exist before `CREATE_HWCTX`. It also checks that the heap has a valid mapped user pointer.

The corresponding kernel path:
1. `CREATE_BO` with type `AMDXDNA_BO_DEV_HEAP`, zero flags, `vaddr=0`, and a size no larger than the device's reported `dev_mem_size`.
2. `GET_BO_INFO` to obtain the GEM `map_offset`.
3. `mmap` the heap BO. The driver's HMM/SVA mapping path establishes the user pointer that later context initialization requires.
4. Keep the mapping alive for the lifetime of every device BO/context that depends on the heap.

Only one device heap is permitted per DRM client. The exact heap size must come from the target's supported memory range; do not copy a size from another device.

### 3.2 Create the hardware context

The v6.18.65 `CREATE_HWCTX` handler:
- requires `ext=0` and `ext_flags=0`;
- copies an `amdxdna_qos_info` from the user pointer `qos_p` (so this must be a valid pointer to a correctly laid out structure);
- reads `num_tiles`, `mem_size` and `max_opc`;
- returns a context handle and sync-object handle.

NPU1's context initialization uses the already-mapped device heap, pins it, allocates internal device command buffers, creates a DRM scheduler, derives a column allocation from AIE core-row metadata and the requested tile count, allocates the AIE resource, maps the host heap to firmware and creates a timeline sync object.

The column calculation requires nonzero `num_tiles` and nonzero queried core-row metadata. It computes `num_col = num_tiles / core.row_count`; use runtime metadata and the actual compiler artifact's partition requirements, not an assumed value.

### 3.3 Configure the compute unit

The supported v6.18.65 context configuration path is `DRM_AMDXDNA_HWCTX_CONFIG_CU`.

The pointed-to payload is:
- `u16 num_cus`;
- three `u16` padding values (must be zero);
- `num_cus` entries of `{ u32 cu_bo; u8 cu_func; u8 pad[3]; }`.

The handler requires:
- parameter buffer size no greater than PAGE_SIZE;
- nonzero `num_cus`;
- calculated structure size no greater than `param_val_size`;
- zero padding;
- context still in INIT state.

It copies the CU configuration and sends the configuration to firmware. A PDI/compute-unit BO handle and correct function index must be established from the exact artifact/compiler format. This is not yet implemented in ZERO.

## 4. Buffer object behavior

The 6.18.65 `CREATE_BO` handler rejects nonzero `flags` and dispatches by BO type:
- `AMDXDNA_BO_SHMEM`: shared-memory GEM BO;
- `AMDXDNA_BO_DEV_HEAP`: per-client device heap;
- `AMDXDNA_BO_DEV`: suballocation from the device heap;
- `AMDXDNA_BO_CMD`: command BO.

Important implementation details:
- `DEV` BOs are allocated from the client's device heap and receive an XDNA device address. Their `GET_BO_INFO.map_offset` is `AMDXDNA_INVALID_ADDR`; host access is through the mapped device heap plus the allocation offset.
- `CMD` BOs are host-backed command buffers. The kernel rejects a command BO smaller than `sizeof(struct amdxdna_cmd)`; the command lookup path also has a 32 KiB upper bound.
- `GET_BO_INFO` requires zero extension/pad fields and returns the host virtual address, device virtual address and mapping offset.
- `SYNC_BO` performs cache maintenance because the NPU is not cache coherent. In the inspected 6.18.65 handler, the implementation does not branch on the `direction` field; do not infer directional behavior from the UAPI comment alone.
- The UAPI comment labels `create_bo.vaddr` MBZ, while the implementation's generic GEM object helper has a nonzero-`vaddr` user-buffer import path. Do not use this undocumented/contradictory path in the first ZERO probe. Prefer the zero-`vaddr` shmem/heap path until the exact intended user-buffer ABI is resolved.

## 5. Command submission and completion

The 6.18.65 `EXEC_CMD` ioctl path is stricter than a generic command-list interface:
- `ext=0`, `ext_flags=0`;
- only `AMDXDNA_CMD_SUBMIT_EXEC_BUF` is accepted;
- `cmd_count` must equal 1;
- `arg_count` is bounded by the driver's `MAX_ARG_COUNT`;
- a valid command BO handle is mandatory;
- the command BO must be of type `AMDXDNA_BO_CMD`;
- argument BO handles are copied from the user pointer and looked up/pinned by the driver;
- the context handle must refer to a live context;
- the kernel scheduler submits the job and returns a sequence number.

The 6.18.65 UAPI does not define the newer `DRM_AMDXDNA_WAIT_CMD` ioctl found in later AMD headers. The context creation path returns a syncobj handle and command submission returns a sequence. Completion should therefore be investigated through the generic DRM syncobj timeline wait interface, as used by the inspected XRT path.

### 5.1 ERT command packet format

The internal driver header `amdxdna_ctx.h` defines:
- `struct amdxdna_cmd { u32 header; u32 data[]; }`;
- ERT opcodes including `ERT_START_NPU = 20`;
- header bit fields: state bits 0–3, extra CU-mask count bits 10–11, payload word count bits 12–22, opcode bits 23–27.

For a non-chain command, the payload starts after one or more CU-mask words. The driver finds the first set bit in the CU mask to derive the CU index. A malformed/empty mask yields an invalid CU index.

For `ERT_START_NPU`, the payload begins with:
- `u64 buffer`: device address of the instruction buffer;
- `u32 buffer_size`: instruction stream size in bytes;
- `u32 prop_count`: number of instruction properties;
- `u32 prop_args[]`: properties and regular kernel arguments.

The NPU1 mailbox path translates this packet to the firmware's DPU execution request. This means a Rust executor must correctly generate the ERT header, CU mask, instruction address/size, property count and arguments, and keep all referenced BOs alive and pinned until completion. The precise compiler/overlay contract is still open.

## 6. Read-only query caveat

The UAPI exposes `GET_INFO` parameters for AIE status, AIE metadata, AIE version, clock metadata, sensors, hardware contexts, firmware version and power mode. The inspected `aie2_get_info` implementation calls `amdxdna_pm_resume_get` before serving the query and then suspends the device again. Thus it is a query but can temporarily wake/resume the NPU.

`GET_ARRAY` supports querying all hardware contexts. `SET_STATE` is mutating (for example, setting power mode) and must not be used in a read-only diagnostic.

The `GET_INFO` ioctl request for x86_64 is `0xC0106447` (`DRM_COMMAND_BASE + GET_INFO`, 16-byte request structure). AIE metadata query parameter is 1 and firmware version is 8. The kernel copies a 64-byte AIE metadata structure for parameter 1.

A Rust probe should use only the AIE metadata query initially, report that the device may be resumed transiently, and must not create a heap/context or submit a command. Repeated `GET_INFO` calls can repeat the runtime-PM resume/suspend path, so query only the minimum required data.

## 7. Target-host metadata-query evidence (2026-12-01)

The user ran the Rust-only `zero-npu-probe` on the target CachyOS host after explicitly approving one transient-resume-capable metadata query:

```text
Device node: /dev/accel/accel0
PCI BDF: 0000:14:00.1
PCI ID: 1022:1502
Driver: amdxdna
array: 5 columns × 6 rows
column size: 504 bytes
AIE version: 1.1
core: rows=4 start=2 DMA=2 locks=16 events=4
memory: rows=1 start=1 DMA=6 locks=64 events=6
shim: rows=1 start=0 DMA=2 locks=16 events=4
Completed metadata queries only; no BO, HWCTX, or EXEC_CMD ioctl was issued.
```

This is direct evidence that the Rust probe opened the expected accelerator node, issued the single `DRM_IOCTL_AMDXDNA_GET_INFO` request with `DRM_AMDXDNA_QUERY_AIE_METADATA`, and received a structurally valid metadata response. The returned 5×6 array and AIE 1.1 geometry are runtime observations from this host, not values inferred from the CPU model.

The query traverses the kernel's `amdxdna_pm_resume_get()` / `pm_runtime_resume_and_get()` path and may resume the device before copying cached metadata. It then calls `amdxdna_pm_suspend_put()` / `pm_runtime_put_autosuspend()`. The operation did not create a BO or HWCTX and did not submit an `EXEC_CMD` workload.

This proves metadata-query communication only. It does not prove KMQ command submission, completion, AIE compute, neural operator execution or inference.

## 8. Source references

The relevant CachyOS package source tag is `cachyos-6.18.65-1`. The following amdxdna source files at that tag were fetched and their blob SHAs match upstream stable v6.18.65 exactly: UAPI `a1fb9785db777155210eadee618ce07cbf75c645`; PCI driver `7d98a84b74cde787cf8e82ab7df8ac95583247a3`; NPU1 descriptor `8edee15076b02266dfcecd75787b0f2799c61e5f`; context `feac65f2cab766ae7449b5272b74602d563a9e63`; GEM `412b48f49fa20c69a23824b25219cc0920c332b4`; AIE2 context `a87b24654c36729f688c99a4d102ad84fc358f0e`; AIE2 message `9b3a0706a786cf58c1ddea9a437180f7aef6d5d8`; AIE2 PCI `4a7d1feac6a5e6ee21d7f45cf787242c4869fbd8`; internal context header `d54ccf1a3b6f266965771e11b2002c4a28d5126c`. The installed package version should still be confirmed locally.

- UAPI: https://github.com/gregkh/linux/blob/v6.18.65/include/uapi/drm/amdxdna_accel.h
- Device registration and ioctl table: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_pci_drv.c
- NPU1 descriptor: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/npu1_regs.c
- Context ioctls and command submission: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_ctx.c
- Buffer object ioctls and mmap/heap behavior: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_gem.c
- NPU1 context, resource and scheduler behavior: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/aie2_ctx.c
- NPU command packet and mailbox conversion: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/aie2_message.c
- Internal ERT packet definitions: https://github.com/gregkh/linux/blob/v6.18.65/drivers/accel/amdxdna/amdxdna_ctx.h

## 9. Conclusions and remaining blockers

- Direct Rust ioctl execution is structurally possible in principle: the driver exposes the required context, BO, configuration and command-submit interfaces.
- This does not prove that a user-authored command packet or MLIR_AIE overlay will execute successfully on Phoenix.
- The XRT shim does significant setup work; direct Rust must reproduce its artifact parsing, heap mapping, context configuration, PDI/ELF placement, command packet and synchronization behavior.
- The exact CachyOS kernel source/header must be checked against upstream stable v6.18.65.
- The direct RLX implementation is not a drop-in reference: it reports a Phoenix completion hang and documents a kernel 7.0 ABI.
- No ioctl should be submitted until the host ABI, compiler artifact format, buffer lifetimes, timeout/cleanup path and command packet have been reviewed.

## 10. Next exact actions

1. Confirm the installed local kernel package version and its source package/tag match; the source tag mapping has been verified, but the user's current package metadata was not captured in this test output.
2. Inspect the XRT 2.21.75 XDNA SHIM's exact heap, CU/PDI, ERT command and syncobj sequence as source reference only; do not install/link XRT.
3. Audit the compiler's emitted xclbin/PDI/insts format and decide whether ZERO can emit/parse it from Rust without Python or C++.
4. Complete the direct command path source review, including heap/context/BO/CU configuration/ERT packet/timeline syncobj and error/cleanup behavior.
5. Keep hardware command submission blocked until the Rust-only artifact/compiler gate is met and the user separately approves a minimal command test.


## 11. Direct Rust source-handler review addendum (2026-12-01)

A pinned-source handler review was completed against `gregkh/linux@v6.18.65`. The detailed decision and sequence are in `docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md`. Important implementation-level confirmations:

- The heap's first HMM/SVA mapping records its VMA start as `mem.userptr`; `aie2_hwctx_init` later maps that host address and heap size into firmware. Device-BO allocation rejects a heap whose user pointer is still invalid. Therefore: create heap → GET_BO_INFO → mmap and retain the mapping → allocate DEV BOs/create context.
- NPU1's `dev_mem_buf_shift=15` makes DEV-BO alignment 32 KiB. `GET_BO_INFO` returns `AMDXDNA_INVALID_ADDR` as the mmap offset for `AMDXDNA_BO_DEV`; the BO is accessed through the mapped heap.
- CU configuration requires `AMDXDNA_BO_DEV` for each PDI BO, converts its device address by shifting by `dev_mem_buf_shift`, and passes the CU function index. CU configuration is accepted only in INIT state and moves the context to READY on success.
- `MAX_ARG_COUNT` is 4095 in this kernel. User submission requires one command BO (`cmd_count == 1)); `cmd_handles` carries the scalar command BO handle, while `args` points to the array of argument BO handles. The command BO must be `AMDXDNA_BO_CMD`; the lookup path rejects sizes above 32 KiB.
- The command BO's ERT header uses opcode 20 for `ERT_START_NPU`. Its payload contains instruction device address, instruction byte size, property count and property/argument words. The CU index is derived from the CU mask; the AIE2 handler converts it to the firmware DPU request.
- The context sequence number is attached to the context syncobj timeline as a fence point. The v6.18.65 XDNA UAPI has no `WAIT_CMD`; use generic DRM syncobj timeline wait with a finite ZERO-owned deadline.
- The inspected `SYNC_BO` implementation validates and cache-flushes the requested range but does not branch on the `direction` field. Do not assume directional behavior from the UAPI comment.
- AMD XDNA SHIM 2.21.75 remains reference-only: its UAPI includes `WAIT_CMD` and newer BO naming/fields absent from 6.18.65. Do not port its structures or request numbers blindly.

This makes the direct ioctl path structurally plausible for further Rust-only research, but it does not establish a usable artifact/compiler path or a successful command. No BO, HWCTX, CU config or EXEC_CMD ioctl was issued. Hardware submission remains blocked pending the Rust-only artifact gate, local installed-kernel confirmation and separate owner approval.


## 12. Installed host kernel revalidation — CachyOS 6.18.66-1 (2026-12-01)

User-supplied read-only host evidence confirms:
- Running kernel: 6.18.66-1-cachyos-lts
- Installed package: linux-cachyos-lts 6.18.66-1
- AMD XDNA module path: /lib/modules/6.18.66-1-cachyos-lts/kernel/drivers/accel/amdxdna/amdxdna.ko.zst
- Module vermagic: 6.18.66-1-cachyos-lts SMP preempt mod_unload
- Driver binding: /sys/bus/pci/drivers/amdxdna for 0000:14:00.1

Compared eight relevant files at upstream v6.18.65, upstream v6.18.66, and CachyOS cachyos-6.18.66-1. All eight CachyOS file blobs exactly match upstream v6.18.66. The UAPI header, context ioctl path, AIE2 message/CU/PDI implementation, ERT definitions, NPU1 descriptor and PCI driver are byte-identical between 6.18.65 and 6.18.66.

Two implementation files changed between 6.18.65 and 6.18.66:
- amdxdna_gem.c: HMM unregistration moved to BO-owned work; normal GEM mmap rejects non-zero BO offsets, uses vm_insert_pages() and VM_MIXEDMAP, and adds custom VMA fault/open/close operations. Rust mmap/lifetime handling must target 6.18.66.
- aie2_ctx.c: AIE2 schedulers are now a device-managed pool with per-context scheduler slot allocation/free, rather than a scheduler initialized/finalized independently for each context.

Thus the userspace ioctl layouts and command-submission structures audited previously remain unchanged in the compared source files, but internal memory mapping and scheduler lifecycle changed. Full details are recorded in docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md. No BO/HWCTX/CU/EXEC_CMD or inference was tested.
