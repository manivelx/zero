# Rust-only Phoenix XDNA1 artifact pipeline feasibility

Date: 2026-12-03  
Target: AMD Phoenix XDNA1 / NPU1, PCI ID 1022:1502  
Host baseline: CachyOS kernel 6.18.66-1-cachyos-lts  
Status: **NO complete Rust-only compiler/runtime path proven**

## 1. Non-negotiable constraints

- ZERO production source, model emitter/compiler, runtime, worker and build pipeline remain Rust-only.
- No C++ Peano/aiecc compiler executable, Python IRON workflow, XRT C++ runtime or C++ shim is approved.
- AMD Phoenix XDNA1 is the only active NPU backend.
- Every learned operation and final classification operation must execute on the NPU. No CPU/GPU inference fallback.
- External toolchains may be inspected as research references only; no generated binary or third-party source is copied into production.

## 2. Pinned 6.18.66 driver facts

Primary source references:

- [AMD NPU Linux documentation, v6.18.66](https://github.com/gregkh/linux/blob/v6.18.66/Documentation/accel/amdxdna/amdnpu.rst)
- [AIE2 context implementation](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_ctx.c)
- [AIE2 command/message implementation](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_message.c)
- [AIE2 device/metadata implementation](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/aie2_pci.c)
- [amdxdna context ioctl implementation](https://github.com/gregkh/linux/blob/v6.18.66/drivers/accel/amdxdna/amdxdna_ctx.c)
- [amdxdna UAPI header](https://github.com/gregkh/linux/blob/v6.18.66/include/uapi/drm/amdxdna_accel.h)

### 2.1 Overlay PDI and ctrlcode are separate

- The **overlay PDI** is supplied through CU configuration. The configured CU retains the PDI DEV BO for the lifetime of the hardware context.
- The **ctrlcode/instruction buffer** is a separate buffer in the mapped device heap. The ERT_START_CU/ERT_START_NPU command carries its address and size/word count.
- The AIE2 context maps the device heap's host user pointer and size into the firmware context. DEV BOs are suballocations from this heap.
- The job's EXEC_CMD argument BO list retains the instruction buffer and data buffers while the command is in flight. The context retains the PDI. These are different ownership edges.
- ZERO's host-side helper checks that the START_NPU instruction address/size is covered by a DEV BO range supplied from the same argument list. It is a structural range check, not proof of valid ctrlcode.

### 2.2 Two distinct ERT command paths

The pinned driver handles different opcodes and firmware message structures:

| Command | Opcode | Driver path | Fixed payload copied |
|---|---:|---|---:|
| ERT_START_CU | 0 | AIE2 execute-buffer / `MSG_OP_EXECUTE_BUFFER_CF` | 19 u32 = 76 bytes |
| ERT_START_NPU | 20 | DPU-style / `MSG_OP_EXEC_DPU` | 35 u32 = 140 bytes after a 16-byte prefix (156 bytes total) |

The ERT_START_CU handler's payload-length check is diagnostic-only and it still copies the fixed 76-byte payload. ZERO's validator therefore requires the full copy region to exist in the mapped CMD BO and requires any bytes beyond the declared count to be zero. This is a safety bound, not semantic validation of the MLIR-AIE packet.

The ERT_START_NPU validator requires the fixed 156-byte structure and checks the prefix and property count. It is a separate validator and cannot be used as evidence for ERT_START_CU.

The exact packet type and payload semantics used by the IREE Phoenix artifact path remain **OPEN**. A compile-only PDI/VMFB does not identify the exact EXEC_CMD packet. Do not submit either command until the packet is matched to the actual artifact/runtime path.

### 2.3 Context metadata and geometry

- The driver obtains AIE metadata during device management initialization (`aie2_mgmt_fw_query()`); `GET_INFO / QUERY_AIE_METADATA` exposes the metadata to userspace.
- `aie2_hwctx_col_list()` uses `metadata.core.row_count` and rejects missing/zero geometry. It derives `num_col = num_tiles / core.row_count` and checks the resulting width against `metadata.cols`.
- A third-party direct-runtime report observed GET_INFO before CREATE_HWCTX. The pinned source also populates metadata during device initialization, so the separate GET_INFO call is not asserted to be universally mandatory. ZERO must obtain and validate current metadata before deriving `num_tiles`; an explicit GET_INFO revalidation is appropriate.
- For a four-column overlay with four core rows per column, `num_tiles=16`. This is an example only; derive the value from actual metadata and PDI partition width.
- The pinned context initialization pins the heap, allocates internal command BOs, creates the firmware resource context, maps the host heap into firmware and creates a syncobj. Context teardown waits for idle/drains scheduler jobs before returning.
- `QUERY_HW_CONTEXTS` is available as read-only telemetry for context ID, placement, submission/completion counters and errors. ZERO now models the 64-byte UAPI record; no query has been executed.

### 2.4 Exact IREE Phoenix NPU1 command and ctrlcode contract

Source-traced the pinned producer/runtime commit nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848 against the Linux v6.18.66 kernel:

- The default npu1_4col IREE dispatch uses **ERT_START_CU (opcode 0)**. It passes a u64 selector AIE2_EXEC_BUFFER_KERNEL_OP_TXN=3, a u64 ctrlcode DEV-BO address, a u32 ctrlcode size in words, then one u64 address per I/O binding.
- The ctrlcode is an XAie serialized transaction generated by XAie_ExportSerializedTransaction, stored in the executable's asm_instr_runlist, copied into a cacheable DEV BO and synchronized host-to-device before dispatch. Its transaction header is 16 bytes; NumOps is at byte offset 8 and TxnSize supplies the exported byte length.
- IREE allocates a 4096-byte CMD BO and zero-initializes it. The Linux v6.18.66 driver strips the CU-mask word and copies a fixed 19-u32 / 76-byte ERT_START_CU payload to MSG_OP_EXECUTE_BUFFER_CF; the host validator must cover the full fixed-copy region and require zero-filled undeclared tail bytes.
- The overlay PDI remains separate: CU configuration retains the PDI DEV BO in the hardware context; the XAie transaction ctrlcode is the per-dispatch instruction buffer and is also retained in the job's argument BO list.
- The optional IREE amdxdna_cmd_chain path uses ERT_START_NPU but is documented as validated only for npu4 / AIE2P_STRIX_B0; it is not the Phoenix NPU1 default path.

Added zero-amdxdna-abi::iree, a host-only parser for this source-derived packet layout and a ctrlcode DEV-BO range check. CI #327 passed all 70 workspace tests, Rust-only policy, formatting, Clippy and shell checks. No hardware operation occurred. Full source analysis: [IREE-PHOENIX-NPU1-COMMAND-ABI.md](IREE-PHOENIX-NPU1-COMMAND-ABI.md).

## 3. External RLX reference audit — not adopted

Reviewed the public [MIT-RLX/rlx](https://github.com/MIT-RLX/rlx) repository, including:

- [Rust AIE emitter](https://github.com/MIT-RLX/rlx/blob/main/crates/backends/rlx-xdna/src/aie.rs)
- [Compiler invocation](https://github.com/MIT-RLX/rlx/blob/main/crates/backends/rlx-xdna/src/compile.rs)
- [Direct ioctl backend](https://github.com/MIT-RLX/rlx/blob/main/crates/backends/rlx-xdna/src/direct.rs)
- [Backend Cargo manifest](https://github.com/MIT-RLX/rlx/blob/main/crates/backends/rlx-xdna/Cargo.toml)

The reviewed package is MIT OR Apache-2.0 licensed. No code was copied and no dependency was added.

### 3.1 Compiler path

- `aie.rs` is a Rust implementation that emits AIE-MLIR text for its supported kernels. It does not emit final AIE2 machine code, ELF, CDO or PDI by itself.
- `compile.rs` locates and invokes a native `mlir_aie/bin/aiecc` executable bundled with the MLIR-AIE/Peano toolchain.
- The downstream compiler is a C++-implemented LLVM/Peano toolchain. Even if the wrapper and MLIR emitter are Rust, this is not a fully Rust-only compiler chain and is therefore **not approved for ZERO production**.

### 3.2 Direct ioctl path and Phoenix risk

- `direct.rs` implements the host ioctl path in Rust and uses the direct sequence CREATE_HWCTX → CONFIG_HWCTX(CU) → BO setup → EXEC_CMD → syncobj timeline wait. Its source comments pin the ABI to Linux kernel 7.0, not ZERO's 6.18.66 host.
- The project reports that on Phoenix NPU1 the firmware accepts a submission but the command remains uncompleted, while its XRT path reportedly runs the same packet. It also reports a zero UMQ doorbell on Phoenix NPU1. These are **third-party observations**, not reproduced ZERO results and not proof of the cause.
- The same source includes a TURBO power-mode ioctl and recommends changing runtime-PM policy for experiments. ZERO must not adopt those power changes; they are outside current authorization.
- The reference command packet uses ERT_START_CU (opcode 0), header `0x30010001`, one CU mask, 60 declared payload bytes and zero-filled tail for the driver's 76-byte fixed copy. ZERO validates only the kernel copy bounds and zero tail. The payload's semantic ABI remains unverified for the IREE artifact.
- The reference separates the PDI DEV BO (retained by context), instruction DEV BO (included in the job's argument handles), and SHMEM operand BOs. It uses host virtual addresses for operand DMA and a device address for ctrlcode. This is useful evidence, but the exact memory/address convention must be verified against the target Phoenix firmware and the selected artifact before ZERO adopts it.
- The reference uses a 64 MiB heap mapping aligned to 64 MiB and touches every page before context creation. This is an empirical firmware/runtime requirement reported by that project; it is not an explicit alignment check in the pinned 6.18.66 host driver. Treat alignment/residency as an **unverified firmware precondition**, not a hardcoded fact, until independently source- or hardware-validated.

## 4. ZERO implementation decisions

1. Keep `zero-amdxdna-abi` as a pure Rust, source-pinned UAPI/ERT declaration and validation crate.
2. Keep `zero-amdxdna-lifecycle` as a pure in-memory resource/geometry model. It is not an ioctl runtime.
3. Keep ERT_START_CU and ERT_START_NPU validators separate. Select the actual command path only after the IREE artifact's execution contract is established.
4. Do not adopt XRT, its C++ runtime, a C++ shim, Python IRON or the native C++ Peano/aiecc compiler.
5. Do not adopt RLX's direct backend as-is. Its Phoenix completion report is a high-risk signal; its kernel baseline and firmware/runtime setup differ from ZERO's.
6. Do not change firmware, kernel, driver, permissions, runtime-PM policy or power mode to make the reference implementation work.
7. Keep all generated PDI/ELF/CDO/ctrlcode binaries in the isolated research lab, outside Git.

## 5. Remaining compiler and runtime gates

- [x] Source-trace the default IREE Phoenix NPU1 ERT_START_CU packet and XAie transaction ctrlcode layout against pinned producer/runtime and Linux v6.18.66 sources. Host-only parser and range validator pass CI #327 (70 workspace tests); no hardware execution.
- [ ] Decode the full XAie TXN operation semantics in the actual compiled VMFB and prove the firmware-side interpretation of ctrlcode and operand addresses, BO lifetime, and cache visibility.
- [x] Trace the pinned IREE default NPU1 producer's operand BO class, address-selection rule, EXEC_CMD residency binding, effective subview offsets, and host/device synchronization from source. See `IREE-PHOENIX-NPU1-COMMAND-ABI.md` §7.
- [ ] Obtain read-only evidence of the actual SHMEM GET_BO_INFO address returned on the owner's Phoenix 6.18.66 host and establish firmware interpretation; this remains separate from the producer-side source trace.
- [ ] Resolve the heap size, alignment and page-residency requirements from pinned firmware/runtime source or a separately approved controlled hardware test.
- [x] Complete byte-for-byte Bootgen CDO replay and command semantic equivalence for the preserved compile-produced fixture before defining a Rust CDO writer. Owner report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`; 42,880-byte byte-exact match, 1,024 semantic commands equivalent, 35 generated NOPs attributed. This is bounded fixture evidence, not general Bootgen support.
- [ ] Establish source-grounded AIE2 instruction definitions and a minimal Rust assembler/emitter for the first neural operator.
- [ ] Implement and test a Rust ELF writer, CDO encoder and PDI packager from immutable, provenance-matched fixtures.
- [ ] Complete the Rust host executor and fail-closed resource lifecycle.
- [ ] Obtain separate explicit owner approval before any BO/HWCTX/CU/EXEC_CMD hardware submission.

**Current conclusion:** a Rust-only host runtime is structurally plausible, but the direct Phoenix NPU1 completion behavior is a material risk and the Rust-only compiler/emitter remains unproven. No hardware command submission or inference is authorized by this research.

See also: [IREE Phoenix NPU1 command and ctrlcode ABI](IREE-PHOENIX-NPU1-COMMAND-ABI.md).

### 2.5 XAie transaction source pin

The pinned IREE parent commit fddfec1 records third_party/aie-rt at Xilinx/aie-rt commit a6196ebd905ceaf92cabc2e594017fa11b9e4323. That source defines the 16-byte XAie_TxnHeader, the 0.1-era opcode family and the serialized record headers. The Rust reader currently accepts WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH and rejects unknown operations. BLOCKSET is serialized as BLOCKWRITE. The parent gitlink is known, but the actual local build's submodule checkout/dirty state still requires the full owner-side provenance report. The 112/112 fixture walk is not by itself proof of exact source provenance.

## 2026-12-04 — public AIE2 instruction-emission source audit

**Reference source only — not yet matched to the owner's installed compiler.** A public source snapshot at `Xilinx/llvm-aie@92ac8eebf63aef08ef055b0a309cba7dbf4a8a64` was inspected to determine whether a constrained Rust-native instruction emitter is technically plausible. This commit is a current public reference snapshot (its commit adds AIE4); it must not be attributed to the local Phoenix compiler until the enhanced owner provenance collector records the local LLVM/Peano checkout and tool binary identities.

### Source-grounded facts

- The repository README identifies Phoenix/XDNA as the `aie2-none-unknown-elf` target and describes AI Engine processors as in-order, exposed-pipeline VLIW processors. The same README notes that the LLVM fork supplies target-specific code generation, assembler/disassembler and linker support. See [Xilinx/llvm-aie README at the inspected commit](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/README.md).
- `AIE2Slots.td` defines the base slots and widths: ALU 20 bits, LDA 21, LDB 16, ST 21, MV 22, VEC 26, LNG 42 and NOP 1. The slot widths are not complete instruction widths; composite packet formats add format tags and combine multiple slots.
- `AIE2CompositeFormats.td` defines composite packet widths from 16 through 128 bits. A standalone ALU packet is represented by `AIE2__instr32__alu`: its 32-bit bit-field structure is `{0b00010, alu[19:0], 0b001, 0b1001}`. Multi-slot combinations use distinct 48/64/80/96/112/128-bit layouts. This is a source-derived bit layout; the serialized byte order and actual tool output still require comparison against the exact local compiler.
- `AIE2GenInstrFormats.td` defines scalar ALU operand packing. The register-register `ADD` form uses `{mRx0, mRx, mRy, op, 1}`; `AIE2GenInstrInfo.td` selects `op=0b0000`. The `MUL` form uses `{mRx0, mRx, mRy, 0b1111, 1}`. The register file defines `r0..r31` with hardware encodings 0..31.
- `AIE2AsmParser.cpp` uses generated TableGen matcher code and performs instruction-specific operand validation. `AIE2MCCodeEmitter.cpp` includes the TableGen-generated `AIE2GenMCCodeEmitter.inc`; the format tables are generated separately from the composite TableGen descriptions.
- `AIE2Schedule.td` explicitly models the exposed pipeline and resource conflicts. The `ADD` itinerary occupies the R_WX write port for one stage with one-cycle operand latencies. The `MUL` itinerary has one empty cycle before the R_WX write stage and a two-cycle result latency. This is not a processor that can be treated as a generic scalar ISA with implicit hardware interlocks; instruction scheduling and VLIW resource constraints matter.

### Vector arithmetic and MAC packet evidence

The same public snapshot contains a more relevant neural-compute path than scalar ALU instructions:

- `AIE2_vec_add_inst_mv` defines a 22-bit MV slot as `{d[3:0], 0b000, op[4:0], s1[3:0], s2[3:0], vec_size[1:0]}`. The `VADD_16` and `VADD_32` definitions use `op=0b00000` with vector-size values `01` and `10`, respectively. The single-MV 32-bit packet format `AIE2__instr32__mv` wraps that slot with fixed fields `{0b00011, mv, 0b1, 0b1001}`.
- Dense integer `VMAC` is defined by `AIE2_vmac_inst_vec` plus `vmac_cm_core_dense`. The 25-bit VMAC slot fields are `{c[4:0], acc1[3:0], 0, s1[3:0], s2[3:0], dst[3:0], mdm, md1, 0}`; the dense mode supplies `c`, `s1` and `s2`. The vector slot appends one fixed low bit, and `AIE2__instr32__vec` wraps it as a 32-bit packet with `{vec[25:0], 0b00, 0b1001}`. The dense `VMAC` form uses `mdm=0`, `md1=0`. Its operands are an accumulator source/destination, two vector registers and a scalar configuration register.
- The source patterns map 512-bit vector × 512-bit vector multiply-accumulate intrinsics to dense `VMAC` using `VEC512` inputs and an `ACC1024` accumulator. Sparse-wide and sparse-narrow variants use different vector register classes and mode fields; they must not be encoded as dense operations.
- The schedule model gives `VADD` a one-empty-cycle prefix before the W_WM write stage and a two-cycle destination latency. `VMAC` reads through R_RV, then has three empty cycles before the CM_WA accumulator write stage; its destination latency is five cycles. These are explicit schedule facts from this snapshot, not generic assumptions about the hardware.

This gives a plausible bounded first neural kernel candidate: dense integer vector MAC with fixed register classes and a tightly constrained, manually scheduled instruction stream. The packet formulas above are derived from TableGen bit-field concatenations. They still need exact local-toolchain confirmation, register allocation constraints, data movement/load instructions, and a full artifact/transaction path before they can be used by ZERO.

### Cross-check against pinned LLVM binary-output tests

The same public source snapshot includes generated byte-level golden tests. The following independent calculations match the test's emitted bytes exactly:

- **Scalar ADD:** `add r5, r3, r2` has ALU slot `{r3, r5, r2, op=0, 1}`; wrapping it in the 32-bit ALU packet yields word `0x10ca2099`, serialized little-endian as `99 20 ca 10`. This matches `BinaryOutput/alu.mir`.
- **Vector ADD:** `vadd.16 x4, x5, x6` uses destination/source register encodings 4/5/6, operation `0b00000` and vector-size `0b01`; the 32-bit MV packet yields little-endian bytes `39 2b 00 1a`. This matches `BinaryOutput/vector-alu.mir`.
- **Dense VMAC:** `vmac cm5, cm6, x4, x5, r9` uses dense mode fields and the vector-slot packet; the formula yields word `0x4b115409`, serialized little-endian as `09 54 11 4b`. This matches `BinaryOutput/vector-alu.mir`.

These byte matches verify the described bit concatenations and little-endian packet serialization for the tested instruction forms in this public snapshot. They do **not** prove the owner's installed compiler uses this exact source revision, nor do they validate the complete ELF/relocation/scheduling/runtime pipeline.

The public `BinaryOutput/vaddmac.mir` also provides independent encodings for `VADDMAC`, `VADDMSC`, `VSUBMAC` and `VSUBMSC`; `BinaryOutput/vector-loads-w128.mir` provides `VLDA.128`/`VLDB.128` golden bytes. The schedule tests separately show that dependent VMAC operations require NOP separation: the bypass case inserts one NOP between dependent accumulator updates, while the no-bypass/store case inserts four NOPs before the store. The VADD schedule fixture similarly distinguishes bypassed dependent vector adds from store hazards.

### Exact source references

All paths below are pinned to the same public reference commit `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64`:

- [AIE2 slot widths and slot instruction classes](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2Slots.td)
- [AIE2 composite packet layouts](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2CompositeFormats.td)
- [AIE2 scalar and vector instruction format classes](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenInstrFormats.td)
- [AIE2 generated scalar instruction definitions](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenInstrInfo.td)
- [AIE2 vector, VMAC and VLDA/VLDB instruction definitions](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenFixupInstrInfo.td)
- [AIE2 GPR and vector/accumulator register encodings](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenRegisterInfo.td)
- [AIE2 schedule and operand/resource latencies](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2Schedule.td)
- [AIE2 assembler parser](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/AsmParser/AIE2AsmParser.cpp)
- [AIE2 MC code emitter](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/MCTargetDesc/AIE2MCCodeEmitter.cpp)
- [Shared AIE MC emitter and composite-slot placement](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/MCTargetDesc/AIEBaseMCCodeEmitter.cpp)
- [AIE2 assembler printer and bundle-region handling](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2AsmPrinter.cpp)
- [Scalar, vector ADD and dense VMAC binary-output golden tests](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/BinaryOutput/vector-alu.mir)
- [VADDMAC/VADDMSC and related matrix-accumulate encodings](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/BinaryOutput/vaddmac.mir)
- [Vector load/store golden encodings](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/BinaryOutput/vector-loads-w128.mir)
- [VMAC schedule and bypass tests](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/schedule/vmac.mir)

### MC emission and VLIW bundle boundary

The backend's MC layer confirms why a complete emitter is larger than the individual instruction formulas:

- `AIEBaseMCCodeEmitter::encodeInstruction` obtains the generated encoding and writes it in 16-bit chunks using little-endian byte order.
- A composite instruction can contain nested slot instructions as MC operands. The emitter encodes each sub-instruction, identifies its slot in the selected packet format, extracts the slot bits and places them at the packet's little-endian slot offset. Relocation fixups from a sub-instruction are translated into the composite packet's scope.
- The `nop_slot` is an artificial one-bit slot. The source comments explain that an inserted NOP can force selection of a larger composite format when two candidate formats otherwise encode the same slot set.
- The AIE2 BinaryOutput tests exercise a two-way check: LLVM emits object code and disassembles it, then emits assembly, reassembles it with `llvm-mc -triple aie2`, and disassembles again. This provides a useful reference validation pattern for ZERO's eventual Rust encoder.

A realistic first Rust milestone should therefore be explicitly constrained to a small set of **single-slot 32-bit packets** (for example scalar ADD, vector VADD and dense VMAC), with no nested multi-slot bundles or relocations. It must still model the documented instruction latencies and insert explicit schedule NOPs. Multi-slot packet selection, sub-instruction relocation translation, delay slots, long instructions and 16/48/64/80/96/112/128-bit composites remain separate later work.

### Engineering conclusion

A **bounded single-slot scalar ALU encoder** is plausible in Rust because the register encodings, ALU slot fields and standalone 32-bit packet format are explicitly described in the source. It is a much smaller first proof than implementing the complete AIE2 backend. However, the encoding must be checked against the exact local compiler version and actual `llvm-mc` output before it is committed as authoritative. A successful scalar ADD/MUL encoding would prove only that narrow instruction subset; it would not prove vector instructions, multi-slot packets, memory operations, control flow, relocations, scheduling, ELF, TXN, CDO or PDI generation.

The owner-side validation is now packaged as one command: `bash scripts/research/validate-phoenix-compiler-provenance-and-aie2-reference.sh`. It runs the read-only provenance collector (nested source checkouts, recursive submodules, link response files and tool hashes/build IDs) and then assembles a tiny scalar ADD / vector VADD.16 / dense VMAC fixture with the discovered local `llvm-mc`, disassembles it with the matching `llvm-objdump`, and compares the bytes with the pinned public golden encodings. It writes timestamped reports under `~/Downloads/zero-diagnostics/`. If the local tools are not found, the report records a blocked tool-discovery result. The public formulas are already cross-checked against the public source's golden bytes; the owner run establishes whether the installed compiler agrees. Only after that local version is pinned should ZERO add a Rust encoder and compare its bytes with the local reference output.

**Production boundary:** the LLVM/Peano C++/TableGen source is research material only. No C++, Python, LLVM library, Peano binary or external compiler dependency is being added to ZERO production. No NPU device operation or hardware execution was performed.


## 2026-12-04 — owner toolchain probe interpretation and next action

The owner ran the combined provenance/AIE2 probe at `07edcacc8b41ad290c0e5be49e60fc3ec45c5dcf`. The provenance collector exited 0 and wrote `phoenix-iree-bootgen-provenance-20261204-141023.log`. The AIE2 probe is **BLOCKED_TOOL_TARGET_UNAVAILABLE**: the selected system `llvm-mc` is LLVM 23.1.5 with only AArch64 registered, so it rejects `-triple=aie2` before encoding the fixture. This is not an instruction mismatch and does not invalidate the public-source golden-byte calculations already documented above.

Next: inspect the complete provenance inventory to locate an already-built AIE-target-enabled Peano/LLVM MC assembler and its matching disassembler; pin source checkout revision, dirty state, file hash, build ID and version. Do not install packages, rebuild the external toolchain or change lab state. If no matching executable exists, retain local tool-confirmation as blocked and proceed with Rust encoder unit/golden tests against the immutable pinned public LLVM-AIE fixture bytes, without claiming local toolchain parity. ZERO production remains Rust-only; no hardware operation occurred.


## 2026-12-04 — existing Peano LLVM-AIE tools and integrated assembler probe

The owner audit `zero-aie2-toolchain-audit-20261204-142252.log` identified a usable AIE2-targeted backend/disassembler pair already present in the isolated Phoenix lab:

- `peano/llvm-aie/bin/llc`, LLVM 19.0.0, reports `aie`, `aie2`, `aie2p`; SHA-256 `ef4d258df8eb1f2ef8b2dd68d7baed47990c16e4eb0f2a9223706e489e09a815`, Build ID `9a298cfd8993e42832794d4b26b19b5ed0169788`.
- `peano/llvm-aie/bin/llvm-objdump`, LLVM 19.0.0, reports `aie`, `aie2`, `aie2p`; SHA-256 `9887d6fde07b9ab524351a8db83be94e6e10cf14e986d6f0445c46d50f16f860`, Build ID `234e3594d176cb4650ced51b272cd2e85267c71f`.
- `peano/llvm-aie/bin/clang`, LLVM 19.0.0, reports source revision `31d2aa6e9f865e4e2a567252244e033a381a1ba1`; SHA-256 `31805882eac7039e013cb9cf687b2be274a68be55b3dd62c0786e5b9d7146ed5`, Build ID `f3d90cfb80e278b8b72f0c489a31a60e30bb8143`. Its integrated assembler has not yet been tested.
- No `llvm-mc` executable was found. The separate LLVM 23.0.0git disassemblers are x86/x86-64 only and are not valid AIE2 references.
- The corresponding LLVM-AIE source checkout is at `31d2aa6e9f865e4e2a567252244e033a381a1ba1`, dirty in two X86 files. Keep it unchanged; its binary provenance is useful but not a clean reproducible source build.

A new owner-side script `scripts/research/probe-phoenix-aie2-clang-integrated-assembler.sh` probes the existing clang with `--target=aie2-none-unknown-elf` and disassembles using the AIE-enabled LLVM 19 objdump. Its synthetic regression is included in CI. The owner must still run it locally. A successful assembly/disassembly is only a toolchain milestone; the three instruction words must be compared byte-for-byte with the pinned public LLVM-AIE BinaryOutput fixtures before claiming local golden-byte parity.

The Peano tools remain research references only. They are not added to ZERO production or its dependency graph; the production compiler/emitter remains Rust-only. No NPU/device operation is part of this probe.


## 2026-12-04 — source-pinned AIE2 vector memory encoders

Extended `zero-aie2-encode` with standalone `VLDA.128`, indexed `VLDB.128` and indexed `VST.128` packet encoders. Each uses one 128-bit source/destination register from the lower (`wL0..wL7`) or upper (`wH0..wH7`) bank and pointer/DJ registers (`p0..p7`, `dj0..dj7`). The implementations follow the pinned AIE2 LDA/LDB/ST slot layouts and standalone packet wrappers at LLVM-AIE commit `92ac8eebf63aef08ef055b0a309cba7dbf4a8a64`.

Four independent `vector-loads-w128.mir` golden bytes are covered:
- `vlda.128 wl3, [p2]` → `d9 0d 80 02`
- `vlda.128 wl7, [p2]` → `d9 1d 80 02`
- `vlda.128 wh4, [p5]` → `d9 13 80 05`
- `vlda.128 wh6, [p5]` → `d9 1b 80 05`

All three encoders reject vector register, pointer and DJ index values outside 0..7. The indexed VST form follows `AIE2_dmv_sts_w_inst_st` with `AIE2_ag_all__ag_idx` and standalone `I32_ST`. Four independent `vector-stores-w128.mir` golden fixtures are covered: `wl3,[p2,dj0]` → `d9 8c 10 0a`; `wl7,[p2,dj3]` → `d9 9c 70 0a`; `wh4,[p5,dj7]` → `d9 92 f0 0d`; `wh6,[p5,dj6]` → `d9 9a d0 0d`. The VLDB form follows the source-pinned `AIE2_ag_no_imm__ag_idx` address-generation field. A typed `Aie2Instruction` enum now dispatches these six verified forms through one `encode_standalone()` entry point while retaining the individual validated encoders. This is an instruction-level IR only, not a scheduler or packet composer. Four independent indexed VLDB golden fixtures are also covered: `wl3,[p2,dj4]` → `19 d8 80 3a`; `wl7,[p2,dj3]` → `19 d8 61 3a`; `wh4,[p5,dj2]` → `19 38 41 3d`; `wh6,[p5,dj0]` → `19 b8 01 3d`. These remain single-slot instruction encoders only; they do not implement a load/store pipeline, memory addressing, scheduling, ELF, TXN, CDO or PDI. ZERO CI run #760 (`47328500371`) passed on commit `b78e4d4b797598ea19253f49a78de18feb7be545`: all 192 workspace tests, Rust-only policy, formatting, Clippy, shell and research regressions passed.

Pinned sources: [AIE2GenInstrFormats.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenInstrFormats.td#L148-L154), [AIE2CompositeFormats.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2CompositeFormats.td#L1081-L1090), [vector-loads-w128.mir](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/BinaryOutput/vector-loads-w128.mir), [AIE2GenFixupInstrInfo.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenFixupInstrInfo.td#L593-L600), [vector-stores-w128.mir](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/BinaryOutput/vector-stores-w128.mir), [AIE2InstrInfo.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2InstrInfo.td#L131-L141), [AIE2GenRegisterInfo.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2GenRegisterInfo.td#L359-L364).

## 2026-12-04 — AIE2 schedule evidence for the first vector-load / MAC path

The pinned LLVM-AIE scheduling model and MIR post-scheduling tests establish that encoding an instruction is not enough to form a valid kernel stream:

- `II_VMAC` has the source-declared itinerary `[InstrStage<R_RV_PORT>, EmptyCycles<3>, InstrStage<CM_WA_PORT>]`, operand latencies `[5,3,1,1,1]`, and bypass declarations `[VEC_Bypass,VEC_Bypass,NoBypass,NoBypass]`.
- `II_VADD` has an initial empty cycle then the `W_WM_PORT` write stage, operand latencies `[2,1,1]`, and MOV bypass declarations for its three operands.
- `vmac.mir` explicitly schedules one NOP between two dependent dense VMAC accumulator updates, and four NOPs between a VMAC and the tested vector store.
- `vld.mir` states the VLD write occurs at E7 and VADD reads at E1; the dependent VADD is scheduled after six NOPs. The `vlda_vldb.mir` test also confirms the 128-bit VLDA and VLDB forms can be bundled in one cycle, then followed by six NOPs in its store/load scheduling fixture.

ZERO has **not** implemented a general scheduler. These facts are retained as source-backed constraints for a later conservative dependency/resource scheduler; do not translate a single MIR test into a universal fixed NOP count for every register dependency or packet combination. In particular, the current Rust encoders emit isolated 32-bit packets only and cannot yet form the combined VLDA+VLDB bundle shown in the test.

Pinned references:
- [AIE2Schedule.td](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2Schedule.td#L776-L778) and [VMAC itinerary](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/lib/Target/AIE/aie2/AIE2Schedule.td#L951-L952).
- [vmac.mir](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/schedule/vmac.mir), [vld.mir](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/schedule/vld.mir), and [vlda_vldb.mir](https://github.com/Xilinx/llvm-aie/blob/92ac8eebf63aef08ef055b0a309cba7dbf4a8a64/llvm/test/CodeGen/AIE/aie2/schedule/vlda_vldb.mir).

## 2026-12-04 — bounded Rust AIE2 ELF32 executable writer

The `zero-aie-elf` crate now includes a bounded writer for a structurally valid ELF32 little-endian `ET_EXEC` AIE2 image with one `PT_LOAD` segment and `.text` / `.shstrtab` sections. It also consumes the typed `Aie2Instruction` IR from `zero-aie2-encode` and builds the `.text` bytes directly from a list of verified standalone instructions. It writes `EM_AIE=264`, `EF_AIE_AIE2=0x2`, a caller-supplied load address and raw `e_entry` field, executable/readable segment flags, and 2-byte instruction alignment. It rejects empty text, odd load addresses, address/file-size overflow and allocation failure.

**Verification:** the generated image is reparsed by the existing strict ELF32 reader, passes `validate_aie2_executable()`, and its text section and PT_LOAD metadata are checked. A second path builds an ELF directly from typed ADD/VLDA/VLDB/VST instructions and verifies the exact `.text` byte sequence. Negative tests cover empty text, invalid instruction operands, misalignment and overflow. ZERO CI run #775 (`47329353083`) passed on commit `a4f053b397e1f5b1719c1f24b47e65dca501adf2`: all 196 workspace tests, Rust-only policy, formatting, Clippy, shell and research regressions passed.

**Boundary:** this is a generic one-segment ELF32 serialization primitive, not a proven Phoenix tile-loader contract. It emits no symbols, relocations, BSS, overlay/stream-switch metadata, or firmware-specific sections. The caller-supplied `e_entry` is serialized raw; ZERO does not infer start-address semantics from it. No owner-produced ELF fixture or hardware loader acceptance has been demonstrated. No NPU operation occurred.

An owner-side research example and validation script are now available: `cargo run --locked -p zero-aie-elf --example build-aie2-demo -- <output.elf>` or `bash scripts/research/validate-aie2-elf-writer.sh`. The script builds the six-form demo ELF and checks it with the owner's existing Peano LLVM-AIE `llvm-objdump` against all six pinned byte sequences. **Owner validation is now the next gate**; CI verifies the Rust writer and parser, but not the local disassembler's interpretation of this generated ELF.

## 2026-12-04 — bounded source-backed Phoenix TXN v0.1 writer

The `zero-aie-txn` crate now has a matching encoder for the same five source-backed TXN v0.1 record types already supported by its parser: WRITE32, BLOCKWRITE, MASKWRITE32, TCT and DDR_PATCH. It serializes the 16-byte header, recomputes operation count and total byte size, preserves the source-defined operation-header bytes for standard records, packs TCT fields, preserves opaque BLOCKWRITE payload bytes, and writes DDR_PATCH reserved words as zero.

The writer fails closed for unsupported target versions, invalid geometry, incorrect standard opcodes/alignment bytes, reserved BLOCKWRITE coordinate bits, invalid TCT direction, non-word-aligned BLOCKWRITE payloads, size overflow and allocation failure. Parser-only metadata fields such as record offsets are not used as wire data.

**Verification:** a synthetic stream containing all five supported record types is parsed, re-encoded and compared byte-for-byte with its original bytes; the encoded stream is parsed again and compared structurally. ZERO CI run #746 (`47327380672`) first passed the writer implementation. After adding explicit stale-header recomputation and invalid BLOCKWRITE/TCT tests, ZERO CI run #751 (`47327660193`) passed on commit `184cc3d46002dc8d09b657a23b37561899b93349`: all 189 workspace tests, Rust-only policy, formatting, Clippy, shell and research regressions passed.

**Boundary:** this is a bounded TXN v0.1 subset writer, not a full XAie transaction compiler. It does not resolve high-level address attributes, generate descriptor payloads or compute registers, create the ERT ctrlcode wrapper, package ELF/CDO/PDI, or submit commands. The byte-exact round-trip test uses a synthetic fixture, not the preserved compiler-produced hardware fixture. No NPU operation occurred.

Source reference: [TxnEncoding.h at pinned MLIR-AIE commit 04e049f3e6e60fb77b9fe3a759e9315bab105610](https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/include/aie/Runtime/TxnEncoding.h).

## 2026-12-04 — source-pinned shim, memtile and core BD decoders

The pinned MLIR-AIE AIE2 target model's `makeAIE2ShimBdLayout`, `makeAIE2MemTileBdLayout`, and `makeAIE2CoreTileBdLayout` were read directly from `AIETargetModel.cpp` at commit `04e049f3e6e60fb77b9fe3a759e9315bab105610` (lines 892–984). ZERO now has separate dependency-free Rust decoders for the exact 8-word shim, 8-word memtile and 6-word core descriptor layouts.

The TCT queue-push analyzer now attaches the correct decoded descriptor variant to each matched earlier BLOCKWRITE while retaining all raw descriptor words. The CLI prints decoded fields for all three tile classes. The descriptor decoders preserve encoded values; they do not infer tensor shape, validate DMA addresses, claim queue execution or establish firmware semantics. Wrong payload size and an invalid descriptor decode are reported separately.

The descriptor arithmetic helper was also hardened to use checked multiplication when inferring a shim descriptor's implicit d2 extent from caller-constructed values.

**Verification:** CI run #710 had already passed the operand-range parser change. The follow-on descriptor-decoder change passed ZERO CI run #727 (`47325650462`) on commit `9082907432762fed429d02fe5f9b485dbc1f2ec9`: formatting, Rust-only policy, fail-closed NPU policy, all 182 workspace tests, Clippy, shell checks, provenance regression and AIE2 golden-byte regressions. This is host-only source/fixture validation; no NPU operation occurred.

## 2026-12-04 — first guarded hardware-context bring-up path

The new `zero-npu-pdi-smoke` Rust binary is an isolated Phase-5A hardware gate. It consumes only the previously preserved compile-only PDI fixture (43,216 bytes; SHA-256 `22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0`) and checks its exact hash before touching the device. The fixture remains outside the repository and is not a production artifact.

The binary transcribes the pinned IREE AMD-XDNA KMQ setup parameters: 64 MiB DEV_HEAP, 64 MiB mapping alignment, 2048 max operations per cycle, Phoenix core tile geometry derived from metadata, one PDI DEV BO and one CU with function index 0. It requires an explicit `--confirm-pdi-load` argument, checks the existing memlock limit without changing it, and tears down the context. It never creates a command BO or calls EXEC_CMD.

This allows a bounded driver/PDI-configuration test before the full Rust-only artifact compiler is complete. It does **not** validate the AIE instruction stream, transaction execution, DMA, command completion or inference, and it does not close the Phase-4 Rust-only compiler gate. The owner subsequently completed the narrowly scoped PDI context smoke successfully on 2026-12-04; see `docs/STATUS.md` and `PHOENIX-NPU1-PDI-CONTEXT-SMOKE.md`.
