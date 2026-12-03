# AMD XDNA1 resource ownership and teardown model

Date: 2026-12-03  
Kernel baseline: Linux v6.18.66 / CachyOS 6.18.66-1-cachyos-lts  
Status: host-only lifecycle model; no accelerator operations

## 1. Ownership graph

The pinned amdxdna source implies this dependency graph for the first NPU1 path:

```text
DRM device session / file descriptor
├── device heap BO
│   └── heap mmap / HMM registration
│       ├── PDI DEV BO -> retained by configured CU in HWCTX
│       ├── ctrlcode/instruction DEV BO -> retained by submitted job
│       ├── tensor DEV BOs -> retained by submitted job
│       └── hardware context
│           ├── configured CU -> PDI DEV BO references
│           └── submitted jobs
│               ├── command BO (CMD)
│               └── argument BO references (ctrlcode + tensors)
├── command BOs (CMD / shmem)
└── argument BOs (SHMEM)
```

A DEV BO is allocated from the one per-client device heap. The heap's host user pointer becomes valid only after the userspace mmap/HMM path, and AIE2 context setup maps that heap buffer into the firmware context. Keep the two binary roles distinct: the overlay PDI is supplied through CU configuration and retained by the hardware context; the START_NPU instruction-buffer address identifies ctrlcode in the mapped heap, separate from the PDI. The job's argument BO list must retain the ctrlcode and tensor allocations until job cleanup.

## 2. Required release order

1. Stop accepting new submissions.
2. Wait for each submitted job's syncobj timeline point.
3. If a job times out or completion becomes uncertain, do not free its command/argument/PDI BOs. Begin context teardown and call DESTROY_HWCTX as the cleanup barrier.
4. Only after DESTROY_HWCTX returns successfully may the userspace ledger treat remaining in-flight jobs as drained/canceled. Release their leases.
5. Release the hardware context. Its configured PDI DEV BO dependencies may now be released.
6. Release remaining DEV BOs.
7. Unmap the heap VMA, then release the heap BO.
8. Release independent SHMEM/CMD BOs and close the DRM device session last.

The exact order between independent SHMEM/CMD BOs and heap teardown can vary after all jobs have completed. The strict dependency order is: jobs before context/command/argument/PDI buffers; context and DEV BOs before heap mapping; mapping before heap BO; all client resources before device-file close.

## 3. Failure handling

- Heap creation failure: no mapping or child BO exists; close the device session normally.
- Heap mmap failure: release the heap BO, then the device session.
- DEV BO allocation failure: release already-created DEV BOs, then unmap and release the heap.
- HWCTX creation failure: release PDI/device BOs, then heap mapping and heap.
- CU configuration failure: destroy the partially configured context before releasing its PDI BO.
- EXEC_CMD ioctl error: treat completion as uncertain; do not immediately free BOs. Quiesce/destroy the context and use the driver's completed teardown as the resource-drain boundary.
- Timeline timeout: retain all job resources until completion or confirmed context destruction.
- DESTROY_HWCTX failure: do not claim resources are safe to release. Surface a fatal teardown error and keep the worker/session in a fail-closed state until the device-file cleanup path is resolved.

## 4. Rust ownership model

The host-only crate `zero-amdxdna-lifecycle` models these edges and state transitions:

- DeviceSession -> verified AIE metadata + DeviceHeap -> HeapMapping.
- HeapMapping -> DeviceBuffer, InstructionBuffer and HardwareContext. HardwareContext creation is rejected until metadata has been queried; CreateHwctx.num_tiles must be a positive multiple of metadata.core.row_count and derive no more columns than metadata.cols.
- HardwareContext -> configured PDI DeviceBuffer(s), maximum 32.
- DeviceSession -> CommandBuffer and SHMEM ArgumentBuffer.
- SubmittedJob -> HardwareContext + one CommandBuffer + up to 4095 argument BOs, including the ctrlcode/instruction DEV BO and tensor BOs; submission is rejected until at least one CU/PDI has been configured.
- Job states: InFlight -> Completed, or InFlight -> Canceled only after confirmed context teardown.
- Context states: Active -> Quiescing -> Destroyed.
- A resource cannot be released while a dependent node exists. Context cannot be released before Destroyed; a job cannot be released while InFlight.
- Only one device heap per DRM client is modelled.

The model now distinguishes the logical InstructionBuffer DEV BO from the context-retained PDI DeviceBuffer. The packet validator separately checks that the START_NPU instruction address/size lies within a DEV BO range retained by the job. The model is pure in-memory Rust with no unsafe code, device access, ioctl, mmap or firmware operation. It is not the production runtime and does not prove kernel behaviour beyond the pinned source review. Its tests validate that ZERO's future RAII layer follows the recorded dependency and teardown rules. CI #313 passed 54 workspace tests; CI #314 passed 55 after adding the configured-CU precondition.

## 5. Next step

Use the model as a design constraint when implementing the real Rust RAII wrappers. Keep all actual ioctl/mmap code isolated in the Linux AMD XDNA backend, and retain separate hardware approval gates for BO/HWCTX/CU/EXEC_CMD.


## 6. Metadata and context geometry preconditions

The pinned v6.18.66 source makes valid AIE metadata a prerequisite for safe context geometry:

- `aie2_hwctx_col_list()` rejects context creation when `ndev->metadata.core.row_count` is zero.
- `aie2_mgmt_fw_query()` obtains and stores device-level AIE metadata during driver/device initialization; `GET_INFO / QUERY_AIE_METADATA` exposes that metadata to userspace.
- `aie2_hwctx_col_list()` uses the stored `metadata.core.row_count` and rejects context creation if it is zero.
- `CreateHwctx.num_tiles` is divided by `metadata.core.row_count` to derive `num_col`; zero columns or a result wider than `metadata.cols` is rejected.
- A third-party direct-runtime report observed GET_INFO before CREATE_HWCTX, but the pinned driver source also populates metadata during device initialization. Therefore do not claim the explicit GET_INFO call itself is always mandatory. ZERO must obtain and validate current metadata before calculating `num_tiles`, and may issue GET_INFO as an explicit startup revalidation.
- For a four-column overlay, if the queried core row count is four, `num_tiles` is 16. This is an example derived from geometry, not a hardcoded target value; use the actual metadata and PDI partition width.

The lifecycle model requires verified metadata to be recorded before context creation as a ZERO-side safety precondition and tests the tile-to-column calculation. This is not a claim that the kernel requires a separate GET_INFO call when its initialization metadata is already valid. The model does not perform GET_INFO or CREATE_HWCTX.
