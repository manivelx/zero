# IREE Phoenix NPU1 command and ctrlcode ABI

Date: 2026-12-03  
Target artifact: IREE AMD-AIE npu1_4col / AMD Phoenix XDNA1  
Pinned producer/runtime source: nod-ai/iree-amd-aie commit fddfec1be6ceefbdb890079d957947dfa1fe0848  
Kernel baseline: Linux v6.18.66 / CachyOS 6.18.66-1-cachyos-lts  
Status: **source path identified; no command submitted and no firmware acceptance claimed**

## 1. Finding

The pinned IREE AMD-AIE runtime's default NPU1 dispatch path uses **ERT_START_CU (opcode 0)**, not ERT_START_NPU. The IREE runtime has an opt-in ERT_CMD_CHAIN path that uses ERT_START_NPU, but its source comment limits that path to npu4 / AIE2P_STRIX_B0; the default ERT_START_CU path remains unchanged.

This resolves the source-level command-path selection for the compile-only Phoenix npu1_4col artifact. It does not prove that the generated artifact is accepted by the owner's firmware or that the direct Rust ioctl path completes on Phoenix.

## 2. Pinned IREE source path

The source files below are pinned to commit fddfec1be6ceefbdb890079d957947dfa1fe0848:

- [Default NPU dispatch builder](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/direct_command_buffer.cc#L790-L857)
- [ERT packet construction and argument binding](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/kernel.cpp#L33-L123)
- [ERT packet layout](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/ert.h#L80-L145)
- [Optional command-chain path and target comment](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/direct_command_buffer.cc#L371-L535)
- [XAie transaction generation](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Transforms/AMDAIEControlCodeToTransaction.cpp#L90-L115)
- [Serialized transaction export and size](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Transforms/Utils/AMDAIETransactionBuilder.cpp#L102-L123)

### 2.1 Control-code format

The compiler's AMDAIEControlCodeToTransaction pass creates a TransactionBuilder, converts the AIE control-code operations, exports the serialized transaction through XAie_ExportSerializedTransaction, reads XAie_TxnHeader.TxnSize, and stores the transaction as a u32 instruction array in the executable.

The IREE runtime receives the executable's asm_instr_runlist. For the default dispatch path it:
1. Allocates a cacheable buffer object for asm_inst.size() * 4 bytes.
2. Copies the serialized XAie transaction words into that BO.
3. Applies the WRITE32 runtime-constant substitutions.
4. Synchronizes the control-code BO host-to-device.
5. Passes the BO's device address and its size in **32-bit words** to the ERT command.

The serialized transaction has a 16-byte XAie_TxnHeader; the IREE compiler reads NumOps at header byte offset 8 and uses TxnSize for the exported byte length. The transaction operation stream begins at byte offset 16. This identifies the container and header fields; it does not decode every firmware-side operation or establish semantic equivalence.

### 2.2 Default ERT_START_CU register map

After the mandatory CU-mask word, the IREE default path appends the following register-map values in order:

| Order | Width | Meaning |
|---|---:|---|
| 1 | u64 | AIE2 execute-buffer kernel opcode selector, value **3** (AIE2_EXEC_BUFFER_KERNEL_OP_TXN) |
| 2 | u64 | Ctrlcode DEV-BO device address |
| 3 | u32 | Ctrlcode size in 32-bit words (asm_inst.size()) |
| 4 onward | u64 each | Device/host address for each I/O binding, including the binding's effective subview offset |

The ctrlcode buffer is also registered as an EXEC_CMD argument BO through the command BO binding map. I/O binding BOs are added to the same residency/argument set. The ctrlcode's address in the packet and its BO handle in the argument list must refer to the same live allocation.

The pinned IREE shim allocates a **4096-byte CMD BO**, zeroes the complete BO, sets ERT state NEW, opcode ERT_START_CU and type ERT_CU, then starts the packet count with one mandatory CU-mask word. Its add_arg_64, add_arg_32 and add_arg_bo methods append the values above. The ctrlcode and I/O BO handles are retained through the EXEC_CMD argument binding map.

The separate overlay PDI is not this ctrlcode. The PDI is provided during hardware-context/CU configuration and retained by the context; the XAie transaction ctrlcode is a per-dispatch instruction buffer passed with the job.

### 2.3 Kernel fixed-copy contract

Pinned Linux v6.18.66 sources:

- [ERT payload extraction](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/amdxdna_ctx.c#L95-L135)
- [AIE2 ERT_START_CU handling](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_message.c#L460-L510)
- [AIE2 execute-buffer payload size](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_msg_priv.h#L130-L150)

The kernel's amdxdna_cmd_get_payload() removes the mandatory CU-mask word before returning the ERT payload pointer. For ERT_START_CU, the AIE2 message handler copies a fixed payload[19] array, **76 bytes**, into the firmware MSG_OP_EXECUTE_BUFFER_CF request. Its length check only logs if the declared payload is larger than the fixed array; it does not make a short payload safe before the fixed-size copy.

Consequently, a host-side ERT_START_CU validator must ensure:
- the complete 76-byte fixed-copy region exists after the CU mask;
- the declared register-map payload does not exceed 19 u32 words;
- every byte in the undeclared tail of that fixed region is zero;
- the CU mask is valid and selects a configured CU.

The existing generic ZERO ERT_START_CU validator enforces the fixed-copy and zero-tail conditions. The new IREE-specific parser additionally verifies the 4096-byte CMD BO size, selector value 3, ctrlcode address, word count and register-map word layout.

### 2.4 Why ERT_START_NPU is not selected for Phoenix NPU1

The pinned IREE source adds an opt-in amdxdna_cmd_chain mode. Its comments say each chain slot is ERT_START_NPU with the XAie TXN selector, but the path's AIE aperture/BD patch logic is validated for npu4 / AIE2P_STRIX_B0 only. The source explicitly says the default ERT_START_CU path is unchanged. ZERO must not use this optional chain path as the Phoenix NPU1 packet contract.

### 2.5 Pinned XAie transaction ABI submodule

The pinned parent IREE commit's Git tree records the aie-rt submodule at commit **a6196ebd905ceaf92cabc2e594017fa11b9e4323** (Xilinx/aie-rt). Relevant source:

- [Opcode enumeration](https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/common/xaie_txn.h#L23-L56)
- [Transaction header and operation record structures](https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/global/xaiegbl.h#L521-L605)
- [Header initialization and record serialization](https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/common/xaie_helper.c#L1023-L1175)
- [Serialized transaction allocation/export](https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/common/xaie_helper.c#L1452-L1615)

The 16-byte XAie_TxnHeader is laid out as:

| Offset | Field | Width |
|---:|---|---:|
| 0 | Major | u8 |
| 1 | Minor | u8 |
| 2 | DevGen | u8 |
| 3 | NumRows | u8 |
| 4 | NumCols | u8 |
| 5 | NumMemTileRows | u8 |
| 6 | padding | u16 |
| 8 | NumOps | u32 |
| 12 | TxnSize | u32 |

The pinned opcode enum includes WRITE (0), BLOCKWRITE (1), BLOCKSET (2), MASKWRITE (3), MASKPOLL (4), NOOP (5), PREEMPT (6), MASKPOLL_BUSY (7), additional PDI/power/state operations, and custom operations beginning at 128. TCT is 128 and DDR_PATCH is 129.

The serializer confirms these record forms:
- WRITE32: 24-byte fixed record; its RegOff field is u64.
- MASKWRITE32 and MASKPOLL32: 28-byte fixed records; RegOff is u64.
- BLOCKWRITE32: 16-byte header followed by u32 payload; RegOff is u32.
- Custom operation: 8-byte header followed by the declared byte payload.
- BLOCKSET is serialized using the BLOCKWRITE opcode and the same block-write header/payload layout.

The serializer allocates zero-initialized transaction and block-write buffers before populating records. The Rust reader currently accepts the five record encodings used by its bounded research contract (WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH) and rejects unsupported opcodes. This does not prove those are the only operations present in the actual compiled VMFB.

**Provenance limitation:** the parent repository's gitlink pins the aie-rt commit above. The local IREE build's actual aie-rt checkout/dirty state has not yet been confirmed from the full owner-side provenance report. The owner fixture parser result (112/112 records) is useful structural evidence, but it does not replace verification that the fixture was emitted by this exact clean submodule revision.

## 3. ZERO host-only implementation

Added zero-amdxdna-abi::iree with:
- a parser for the pinned IREE NPU1 ERT_START_CU register map;
- checks for the 4096-byte command BO, selector 3, non-zero ctrlcode address and word count, and valid fixed-copy payload layout;
- a ctrlcode range check against the DEV BO ranges supplied as EXEC_CMD arguments;
- extraction of every u64 operand address from the register map, rejecting zero addresses;
- a separate operand-backing validator that checks each address falls inside a caller-supplied live SHMEM BO range retained by the same EXEC_CMD argument list;
- synthetic positive and negative tests for packet layout, ctrlcode backing, operand backing, zero addresses and invalid/overflowing ranges.

The operand range check validates only the address point because the ERT register map does not carry tensor byte lengths. It does not prove the complete tensor extent, BO type metadata, target firmware address interpretation or memory visibility on the owner's host.

The parser is source-derived and host-only. It does not build a command BO, open /dev/accel, issue any ioctl, allocate device memory, configure a context, submit a command or execute firmware.

## 4. Remaining proof gaps

- Decode the complete XAie TXN operation set used by the actual compiled npu1_4col VMFB and verify operation semantics against pinned aie-rt source.
- Verify operand BO address conventions, memory visibility/cache requirements and the target firmware's interpretation of the transaction.
- Verify PDI/ctrlcode compatibility and the heap size/alignment/residency requirements from authoritative Phoenix sources.
- Complete the byte-for-byte Bootgen CDO replay and semantic equivalence audit.
- Implement a Rust-only TXN/ELF/CDO/PDI emitter and artifact manifest.
- Keep BO/HWCTX/CU/EXEC_CMD hardware submission blocked until the artifact gate is closed and separate explicit owner approval is obtained.

**Evidence boundary:** source inspection and synthetic host tests only. No NPU command has been submitted; no firmware acceptance, command completion or inference is claimed.

## 5. Pinned PDIR executable container and runlist schema

The pinned IREE AMD-AIE source at `fddfec1be6ceefbdb890079d957947dfa1fe0848` contains `runtime/src/iree-amd-aie/schemas/pdi_executable_def.fbs` (blob `6d6b787c0914ba19ffe8c9395d9f72b72672c097`).

Source-defined facts:

- FlatBuffer file identifier: `PDIR`; extension: `.pdir`; root table: `ExecutableDef`.
- `ExecutableDef.pdis` stores PDI payload strings separately from the instruction runlists.
- `asm_instr_runlist_indices` maps entry points to their runlist.
- `asm_instr_runlists` is a nested u32 structure: entry point → kernel runs → instruction words for one run.
- The schema documents one run for a normal entry point, or two runs per reconfiguration (configuration run and execution run).
- `patch_runlists` is a separate optional host patch table for the ERT_CMD_CHAIN path; it is not itself the XAie instruction stream.

The pinned AMD-XDNA executable loader in `runtime/src/iree-amd-aie/driver/amdxdna/executable.cc` verifies the FlatBuffer, checks the entry-point/runlist counts and indices, and obtains each instruction run from `asm_instr_runlists`. This confirms that the schema is the correct source-level extraction target for the transaction words consumed by the NPU1 runtime.

**Owner-artifact verification (2026-12-03):** the uploaded `phoenix_matmul.vmfb` is a ZIP container, not a raw PDIR FlatBuffer. Its member `matmul_64x64_64xbf16__dispatch_0_amdaie_pdi_fb.fb` is 45,112 bytes and has the `PDIR` identifier. A bounded host-only FlatBuffer walk found one entry point, one PDI, and one instruction runlist. The runlist contains 376 u32 words (1,504 bytes), and it matches the complete compiler-generated `.npu_inst.txt` word-for-word.

The PDIR's embedded PDI is 43,216 bytes and matches the separate `design.pdi` file byte-for-byte. Its SHA-256 is `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`. The VMFB SHA-256 is `5eddb8693df522ec77217af3b2128db0fb1c53a856ddae578b8e1fa393a51d31`; the compiler instruction text SHA-256 is `0a6cc487e1300dea8eaab8188b5a38d9118a72e9e6681083288bc05449efa35e`.

This is package-integrity and source/runlist consistency evidence only. It does not prove that the NPU firmware accepts the PDI or transaction, and no runtime executable, NPU device, ioctl or hardware command was used.

### 5.1 Exact compiler intermediate for the runlist

The pinned compiler target implementation provides a direct route to the transaction words without reverse-engineering the VMFB container:

- In `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/AIETarget.cpp` (blob `8502ac45f9d6ceee2adf53e531d0e0424761c490`), `serializeExecutable` creates an entry-point-specific `<entry-point>.npu_inst.txt` intermediate under the executable dump/work directory.
- The same function calls `loadUInt32ArrayFromFile` on that file. The loader reads one hexadecimal u32 per line into a `std::vector<uint32_t>`.
- The resulting vector is pushed into `asmInstrs2d`, added to `asmInstrConverter`, and serialized as the entry point's `asm_instr_runlists` in the PDIR FlatBuffer.
- For the AMDXDNA HAL, the corresponding raw PDI is written as `<entry-point>.pdi` and its bytes are embedded separately in the FlatBuffer's PDI field.
- The final `ExecutableBinaryOp` receives the serialized FlatBuffer bytes with MIME type `application/x-flatbuffers`.

Therefore the compiler-generated `.npu_inst.txt` is the exact word sequence supplied to the PDIR runlist builder for that entry point. It is the first artifact to validate with ZERO's host-only parser; PDIR/VMFB extraction can later cross-check that the packaged FlatBuffer preserves the same words.

The Rust example now accepts this format directly:

```bash
cargo run -p zero-aie-txn --example inspect-txn -- /path/to/<entry-point>.npu_inst.txt
```

It converts each hexadecimal u32 to little-endian bytes and then runs the same bounded TXN parser used for binary inputs. It performs no device or runtime operation. A successful structural parse is not a firmware-acceptance or hardware-execution result.

## 6. Owner hardware metadata baseline (2026-12-03)

The owner ran the Rust `zero-npu-probe` against the local Phoenix device after the read-only PCI discovery passed. The probe verified PCI BDF `0000:14:00.1`, PCI ID `1022:1502`, and driver `amdxdna`, then issued only the acknowledged `DRM_IOCTL_AMDXDNA_GET_INFO` AIE metadata query.

Reported live metadata:

| Field | Value |
|---|---:|
| AIE array columns | 5 |
| AIE array rows | 6 |
| Column size | 504 bytes |
| AIE version | 1.1 |
| Core tile rows | 4 |
| Core row start | 2 |
| Core DMA channels | 2 |
| Core locks | 16 |
| Core events | 4 |
| Memory tile rows | 1 |
| Memory row start | 1 |
| Memory DMA channels | 6 |
| Memory locks | 64 |
| Memory events | 6 |
| Shim tile rows | 1 |
| Shim row start | 0 |
| Shim DMA channels | 2 |
| Shim locks | 16 |
| Shim events | 4 |

The row partition is internally consistent: shim row 0, memory row 1, and four core rows beginning at row 2 account for all six reported rows. The physical metadata reports five columns. The previously compiled `npu1_4col` artifact is a four-column target; do not silently equate that artifact target width with the physical array width or assume all five columns are allocatable by the runtime.

**Hardware evidence boundary:** the GET_INFO query completed successfully. No BO was created, no hardware context or CU was configured, no PDI/firmware was loaded, and no EXEC_CMD was submitted. This validates device discovery and metadata retrieval only; it is not a firmware-acceptance or inference result.


## 7. Default NPU1 operand BO address and visibility trace (2026-12-04)

This section closes the **IREE producer-side source trace** for the default ERT_START_CU path. It does not claim that Phoenix firmware has accepted or executed these operands.

Pinned source: `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`.

### 7.1 Operand allocation class

The IREE HAL allocator normalizes allocations to HOST_LOCAL + DEVICE_VISIBLE and its `allocate_buffer` implementation requests a native `host_only` buffer. In the Linux KMQ shim, `XCL_BO_FLAGS_NONE` and `XCL_BO_FLAGS_HOST_ONLY` map to `AMDXDNA_BO_SHMEM`; `XCL_BO_FLAGS_CACHEABLE` maps to `AMDXDNA_BO_DEV`. Therefore the ordinary tensor/binding allocations on this path are SHMEM BOs, not the separate cacheable DEV BO used for ctrlcode.

Sources:
- [allocator allocation and memory capabilities](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/allocator.cc#L49-L69)
- [native host-only allocation](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/allocator.cc#L104-L121)
- [KMQ BO flag-to-type mapping](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/bo.cpp#L127-L140)

### 7.2 Address placed in the ERT register map

For each default-path binding, `direct_command_buffer.cc` obtains the native BO and appends it with the sum of the HAL buffer's root subview offset and the binding offset. The KMQ shim binds that BO range into the EXEC_CMD argument list and writes `bo.get_paddr() + offset` into the ERT register map.

The shim's `bo::get_paddr()` returns the XDNA address reported by GET_BO_INFO when that address is valid; otherwise it returns the BO's mapped host virtual address. This is the source-level address-selection rule. It is not safe to simplify all SHMEM operands to either a universal device-physical address or a universal host pointer without checking the returned BO metadata and target firmware contract.

Sources:
- [default ERT_START_CU binding offsets](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/direct_command_buffer.cc#L838-L853)
- [KMQ argument BO binding and address insertion](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/kernel.cpp#L111-L141)
- [BO address fallback rule](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/bo.cpp#L441-L445)

### 7.3 Cache visibility and lifetime

The source path maps SHMEM BOs into host address space. The KMQ shim performs SHMEM cache maintenance with a host/device cache flush, or uses the driver SYNC_BO ioctl when driver-sync mode is enabled. The HAL buffer map/unmap paths request device-to-host synchronization before host reads and host-to-device synchronization after host writes. The default dispatch path retains every binding BO in the EXEC_CMD argument list, waits synchronously for queue completion, then invalidates each binding range for host visibility.

Sources:
- [SHMEM/DEV synchronization behavior](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/shim/linux/kmq/bo.cpp#L486-L503)
- [HAL map/unmap synchronization](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/buffer.cc#L75-L90)
- [HAL write synchronization](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/buffer.cc#L150-L178)
- [dispatch completion and output invalidation](https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/direct_command_buffer.cc#L854-L866)

### 7.4 ZERO decision and remaining boundary

For the pinned IREE default Phoenix NPU1 path, ZERO's source-derived model is now:
- PDI: separate context-owned DEV BO configured through CONFIG_HWCTX(CU).
- Ctrlcode/TXN: cacheable DEV BO, passed as an ERT_START_CU register-map address and retained in the EXEC_CMD argument BO list.
- Tensor operands: ordinary host-mapped SHMEM BOs, retained in the EXEC_CMD argument BO list; the register-map address is the shim's `get_paddr()` result plus the effective binding offset.
- Visibility: explicit host/device synchronization and post-completion invalidation are part of the producer runtime's protocol.

**Still open:** the exact address returned by GET_BO_INFO for each SHMEM BO on the owner's Phoenix 6.18.66 host, the firmware's interpretation of that address for this NPU1 transaction path, and independent confirmation of cache/coherency behavior. Those require a read-only BO metadata inspection or a separately approved controlled hardware experiment; this source audit does not authorize either. ZERO must not copy RLX's host-virtual-address assumption or IREE's C++ runtime into production.

No BO was created, no ioctl was issued, no hardware context or command was submitted, and no inference was run during this source audit.
