# Phoenix BO cache synchronisation and residency notes

Date: 2026-12-03  
Target: AMD Phoenix XDNA1 / Linux v6.18.66  
Pinned producer/runtime: nod-ai/iree-amd-aie `fddfec1be6ceefbdb890079d957947dfa1fe0848`  
Status: **host-side source analysis and request planning only; no SYNC_BO ioctl or device BO operation performed**

## 1. Core finding: CPU/NPU cache coherence is not implicit

The pinned Linux `amdxdna_gem.c` describes the NPU as non-cache-coherent and says the SYNC_BO ioctl exists to flush/invalidate CPU cache state outside the command-submission critical path.

Consequences for ZERO:

- A successful host memcpy into a mapped BO is not, by itself, proof that the NPU sees the new contents.
- A successful NPU job is not, by itself, proof that the CPU sees fresh output bytes.
- Host mapping, device address lookup, BO residency and cache maintenance are separate concerns.
- The runtime must make cache maintenance an explicit part of buffer ownership and dispatch sequencing.

Pinned kernel source: `drivers/accel/amdxdna/amdxdna_gem.c`, Linux `v6.18.66`.

## 2. SYNC_BO UAPI and exact range behaviour

Linux v6.18.66 defines `struct amdxdna_drm_sync_bo` as four fields:

| Field | Type | Meaning |
|---|---:|---|
| `handle` | u32 | DRM BO handle |
| `direction` | u32 | UAPI direction value |
| `offset` | u64 | Byte offset in the BO |
| `size` | u64 | Requested byte count |

Direction values are `SYNC_DIRECT_TO_DEVICE = 0` and `SYNC_DIRECT_FROM_DEVICE = 1`.

The pinned kernel handler applies these range rules:

1. Reject when `offset >= BO size`.
2. Reject when `offset + size` overflows u64.
3. Clamp the effective range to the end of the BO:
   `effective_size = min(BO_size, offset + requested_size) - offset`.
4. A zero-size request is accepted as a no-op after the offset check.
5. The BO is pinned while cache maintenance is performed, then unpinned.

**Important source detail:** the v6.18.66 handler does not branch on `direction`; it performs the same cache-flush operation for either UAPI value. The direction field remains part of the ABI and should be populated correctly, but ZERO must not claim the kernel provides different direction-specific operations on this version.

The new `zero-amdxdna-abi::sync::plan_sync_bo` helper mirrors these checked range rules and produces a `SyncBo` request value. It is a pure planner: it does not issue an ioctl, pin a BO, or flush a cache.

## 3. IREE runtime behaviour at the pinned producer revision

The pinned IREE AMD-XDNA shim maps its internal directions to the two UAPI values and can issue `DRM_IOCTL_AMDXDNA_SYNC_BO`. Its BO sync implementation has a compatibility split:

- SHMEM and CMD BOs use an x86 cache-line flush in userspace.
- DEV BOs without a context owner use the userspace cache-line flush path.
- DEV BOs associated with a context use the SYNC_BO ioctl.
- An environment override, `Debug.force_driver_sync`, forces the ioctl path.

The userspace flush path uses `_mm_clflush` over the requested cache-line range. That is producer-specific x86 implementation detail, not a suitable cross-platform abstraction for ZERO's Rust runtime.

The IREE buffer mapping path invalidates the mapped range before exposing host contents. Its flush/unmap path synchronises the written range back toward the device. The direct command-buffer update/fill/copy operations likewise perform explicit range synchronisation around host writes and copies.

Pinned IREE source files:

- `runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/bo.cpp`
- `runtime/src/iree-amd-aie/driver/amdxdna/native_linux_kmq.cc`
- `runtime/src/iree-amd-aie/driver/amdxdna/buffer.cc`
- `runtime/src/iree-amd-aie/driver/amdxdna/direct_command_buffer.cc`

## 4. Mapping and device-address distinction

The pinned kernel's DEV BO allocator obtains a device-memory range from the per-client DEV_HEAP allocator. It aligns each DEV BO allocation to:

`1 << max(PAGE_SHIFT, dev_mem_buf_shift)`

For Phoenix NPU1, `dev_mem_buf_shift = 15`, so the alignment is 32 KiB. The DEV BO's device address is the allocator's device-memory address; its host pointer is derived from the heap's host mapping plus the device-address offset.

The pinned IREE shim obtains the device address from GET_BO_INFO and maps the BO through the shim's BO mapping path. For a BO with an invalid DRM mmap offset, the shim uses the returned virtual address instead of issuing a new mmap for that BO. This is consistent with DEV BOs being suballocations of the mapped heap, not independent standalone device-memory mappings.

Do not conflate these values:

- DRM handle: identifies the BO to ioctl interfaces.
- Host virtual pointer: used by CPU code to read/write mapped contents.
- Device address: used by firmware/ERT register-map entries.
- BO-relative byte offset: used by SYNC_BO and host mapping range operations.

## 5. ZERO implementation implications

The current host-only ABI layer now has a checked SYNC_BO request planner. The next runtime layer should preserve these invariants:

1. Track BO identity, type, allocation size and device identity alongside every mapping.
2. Validate all host ranges with checked arithmetic before pointer calculation or ioctl construction.
3. Track host-dirty and device-dirty ranges, or use a conservative whole-buffer policy until range tracking is proven correct.
4. Synchronise host writes before device consumption.
5. Wait for the relevant job completion fence before synchronising device-produced output for host reads.
6. Keep BO handles and backing allocations alive until all submitted jobs referencing them have completed.
7. Never use a raw host virtual pointer as a device address.
8. Keep command BOs, DEV BOs and the heap mapping as distinct resource kinds.
9. Do not copy the IREE userspace `_mm_clflush` path into the Rust core as an assumed portable mechanism. Prefer an explicit Linux backend operation with documented semantics and tests.

The planner intentionally allows the kernel's range clamping behaviour. A higher-level safe buffer API may choose a stricter policy and reject requests extending beyond the BO, but it must do so deliberately and document the difference.

## 6. Proof boundary and outstanding questions

Established by pinned source inspection:

- Phoenix is treated as non-cache-coherent by the driver.
- SYNC_BO range validation, overflow rejection, clamping and pin/unpin lifetime.
- The direction field is not used to select different cache operations in the pinned kernel handler.
- IREE's userspace-vs-driver cache-maintenance split and its explicit buffer range synchronisation calls.
- DEV BO host/device address distinction and 32 KiB allocation alignment.

Not established:

- Whether every intended ZERO workload can safely use one coarse whole-buffer sync policy without performance loss.
- The minimum cache-maintenance granularity required by every future Phoenix artifact or memory path.
- Whether an eventual Rust implementation should use SYNC_BO for all BO types or retain a carefully audited fast path for specific BO classes.
- Firmware-side operand visibility and transaction semantics for the current matmul artifact.

No BO was created, no SYNC_BO ioctl was issued, no hardware context or CU was configured, no command was submitted, and no inference was run during this work.
