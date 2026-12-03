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

## 3. ZERO host-only implementation

Added zero-amdxdna-abi::iree with:
- a parser for the pinned IREE NPU1 ERT_START_CU register map;
- checks for the 4096-byte command BO, selector 3, non-zero ctrlcode address and word count, and valid fixed-copy payload layout;
- a ctrlcode range check against the DEV BO ranges supplied as EXEC_CMD arguments;
- synthetic positive and negative tests.

The parser is source-derived and host-only. It does not build a command BO, open /dev/accel, issue any ioctl, allocate device memory, configure a context, submit a command or execute firmware.

## 4. Remaining proof gaps

- Decode the complete XAie TXN operation set used by the actual compiled npu1_4col VMFB and verify operation semantics against pinned aie-rt source.
- Verify operand BO address conventions, memory visibility/cache requirements and the target firmware's interpretation of the transaction.
- Verify PDI/ctrlcode compatibility and the heap size/alignment/residency requirements from authoritative Phoenix sources.
- Complete the byte-for-byte Bootgen CDO replay and semantic equivalence audit.
- Implement a Rust-only TXN/ELF/CDO/PDI emitter and artifact manifest.
- Keep BO/HWCTX/CU/EXEC_CMD hardware submission blocked until the artifact gate is closed and separate explicit owner approval is obtained.

**Evidence boundary:** source inspection and synthetic host tests only. No NPU command has been submitted; no firmware acceptance, command completion or inference is claimed.
