# Phoenix NPU1 BO and hardware-context constraints

**Source baseline:** Linux v6.18.66, `drivers/accel/amdxdna`  
**Owner hardware evidence:** 2026-12-03, PCI `1022:1502`, AIE metadata GET_INFO successful  
**Status:** source-derived host-side constraints; no BO or HWCTX ioctl has been issued by ZERO

## 1. NPU1 device profile

Pinned Linux v6.18.66 source:

- [NPU1 device profile](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/npu1_regs.c)
- [AIE2 device-memory definitions](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_pci.h)
- [AIE2 context placement](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_ctx.c)
- [AIE2 metadata-to-total-column setup](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_pci.c)
- [XRS column solver interface](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_solver.h)

The NPU1 profile declares:

| Driver field | Value | Meaning |
|---|---:|---|
| `first_col` | 1 | First normal resource-placement column |
| `col_align` | `COL_ALIGN_NONE` | No additional width alignment |
| `dev_mem_buf_shift` | 15 | DEV BO address alignment is 32 KiB |
| `dev_mem_base` | `0x04000000` | AIE2 device-memory base |
| `dev_mem_size` | 64 MiB | AIE2 device-memory size |
| `hwctx_limit` | 6 | Driver scheduler/context limit |
| `hwctx_max_cmds` | 4 | Maximum pending commands per context |

The live GET_INFO response reports 5 columns and 4 core rows. The driver computes:

`num_col = num_tiles / core.row_count`

For the current `npu1_4col` artifact, 16 tiles produce 4 columns. With 5 total columns, `first_col = 1`, and no column-width alignment, the source placement calculation produces one normal 4-column placement beginning at column 1. This is consistent with the artifact's four-column target: the driver starts normal placement at column 1, while column 0 is outside the normal placement range. The physical metadata still reports all 5 columns; the distinction comes from the driver's placement policy, not from subtracting a column from the GET_INFO result.

The driver has a special case for a full-width request that resets the starting column to zero when `end == 0`. ZERO should continue using the known four-column artifact geometry; it must not infer that a five-column artifact or a full-width placement is interchangeable.

## 2. Device heap and DEV BO allocation

Pinned Linux v6.18.66 source:

- [GEM device heap and DEV BO allocation](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/amdxdna_gem.c)
- [AIE2 device-memory constants](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_pci.h)

The `AMDXDNA_BO_DEV_HEAP` path:

- Rejects a requested heap larger than the device's `dev_mem_size` (64 MiB on NPU1).
- Allows one device heap per DRM client.
- Page-aligns the underlying shared-memory object.
- Initializes the device-memory allocator over the heap at the device-memory base.
- Maps the heap into the kernel virtual address space.

A `AMDXDNA_BO_DEV` allocation:

- Requires an existing device heap.
- Rejects zero-sized allocations and allocations larger than the heap.
- Page-aligns the requested size.
- Places the allocation using alignment `1 << max(PAGE_SHIFT, dev_mem_buf_shift)`; on this NPU1 profile that is 32 KiB.
- Derives its device address and host mapping from the selected heap offset.

The heap's requested size is a capacity decision. It is not the same as the size of any individual DEV BO. ZERO must account for PDI, instruction/control-code, model/operand and driver-internal allocations in one heap budget.

## 3. Hidden allocations during HWCTX creation

Pinned source: [`aie2_hwctx_init`](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_ctx.c) and [`MAX_CHAIN_CMDBUF_SIZE`](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_msg_priv.h).

Before a context is usable, the driver:

1. Requires the client device heap to exist.
2. Takes a reference to and pins the heap.
3. Allocates four internal `AMDXDNA_BO_DEV` command buffers, each 4 KiB.
4. Computes legal AIE column placements.
5. Resumes the device and allocates AIE resources through the XRS resource manager.
6. Maps the complete heap's host buffer into the firmware context.
7. Creates a timeline sync object.

The four internal buffers are additional to the application's PDI, instruction buffers, operand buffers and userspace ERT command BO. Each is a 4 KiB DEV BO, but every DEV BO placement is 32 KiB aligned. The host-side heap plan therefore exposes both the 16 KiB internal payload total (count × BO size) and a conservative 128 KiB alignment-quantized capacity budget (four 32 KiB slots). This is a budgeting aid, not a claim that the kernel reserves the gaps as BO payload or that the complete heap requirement is known; PDI, ctrlcode, operands and fragmentation must still be included.

The driver's NPU1 context limit is six. The lifecycle model's resource ownership rules do not yet represent every internal kernel allocation or firmware-side resource reservation; they must not be treated as proof that a real HWCTX creation will succeed.

## 4. CU configuration is a separate firmware operation

Pinned source: [`aie2_hwctx_cu_config`](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_ctx.c), [`aie2_config_cu`](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_message.c), and [UAPI config structure](https://github.com/gregkh/linux/blob/v6.18.66/include/uapi/drm/amdxdna_accel.h).

The driver accepts CU configuration only while the context is in its initial state, requires at least one CU, validates the variable-length config payload, then resumes the NPU and sends the CU configuration to firmware. This is not a passive metadata operation. ZERO must keep `CONFIG_HWCTX` / CU configuration behind its own explicit test gate.

## 5. ZERO implementation boundary

The host-only lifecycle crate may validate:

- Heap request is non-zero and no larger than 64 MiB.
- Page-rounded heap and BO sizes do not overflow or exceed capacity.
- DEV BO offsets satisfy 32 KiB alignment.
- Heap planning reports the four 4 KiB driver-internal context command buffers and their 32 KiB placement alignment, so callers can budget for them.
- The 16-tile / four-column artifact geometry is the selected NPU1 profile.

It must not claim that these checks allocate memory, pin/map the heap, reserve AIE columns, configure a CU, load the PDI, or prove firmware acceptance.

**Hardware gate:** no `CREATE_BO`, mmap, `CREATE_HWCTX`, `CONFIG_HWCTX`, firmware CU configuration or `EXEC_CMD` operation has been performed as part of this research. Any next live test must be explicitly scoped and approved separately.

## 6. PDI-to-CU firmware address encoding

Pinned Linux v6.18.66 sources:

- [UAPI CU config entry](https://github.com/gregkh/linux/blob/v6.18.66/include/uapi/drm/amdxdna_accel.h)
- [AIE2 CU config message and encoder](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_message.c)
- [AIE2 firmware request fields](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_msg_priv.h)

The userspace CU config entry contains a DEV BO handle, an 8-bit function index, and three reserved zero bytes. The kernel:

1. Looks up the supplied BO handle.
2. Requires the BO type to be `AMDXDNA_BO_DEV`.
3. Reads its device address.
4. Shifts the address right by `dev_mem_buf_shift` (15 on NPU1).
5. Places the shifted value in firmware bits 0–16.
6. Places the function index in bits 17–24.
7. Sends a fixed AIE2 `config_cu_req` containing the CU count and up to 32 encoded entries.

Thus the PDI address is represented in 32 KiB units, not as a raw byte address. The 32 KiB DEV BO allocation alignment is essential: silently shifting an unaligned address would lose low bits. The source also caps one CU configuration request at 32 entries. The outer UAPI config structure is variable-length and its kernel-side input buffer is limited to one page.

ZERO's new host-only `zero_amdxdna_abi::aie2` module mirrors only this source-backed word encoding and rejects misaligned addresses, values that do not fit the 17-bit address field, empty CU lists, and lists longer than 32. It does not look up BO handles, configure a context, or contact firmware. The PDI bytes' semantic validity and firmware acceptance remain separate proof obligations.
