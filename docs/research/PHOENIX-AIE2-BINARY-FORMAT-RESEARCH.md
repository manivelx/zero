# Phoenix AIE2 binary-format and golden-fixture research

Date: 2026-12-01  
Target: Ryzen 7 8700F / Phoenix NPU1 / AIE2 / KMQ  
Policy: research only; ZERO production/build/compiler/runtime remains Rust-only

## 1. Executive result

This pass establishes several source-backed format facts, but does **not** establish a complete, firmware-compatible Phoenix artifact specification.

- The kernel documentation defines the NPU workload as two runtime binaries: an XDNA array overlay and ERT `ctrlcode`. The overlay configures the spatial partition, stream switches and compute-tile ELF programs; ctrlcode is an opcode sequence using `XAie_TxnOpcode`.
- The MLIR-AIE build pipeline exposes more files because it contains compiler intermediates and packaging outputs: per-core ELF, CDO init/ELF/enable blobs, partition metadata, BIF, PDI, xclbin and insts. These must not be mistaken for separate equivalent runtime workload binaries.
- LLVM's AIE target sources define ELF machine `EM_AIE = 264 (0x108)`, and `EF_AIE_AIE2 = 0x02`. The AIE2 ELF target is ELF32 little-endian.
- The MLIR-AIE repository pins `Xilinx/aie-codegen` at commit `3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`. Its `xaie_txn.h` and the matching MLIR-AIE `TxnEncoding.h` provide a useful, version-pinned TXN reference. Phoenix header defaults are generation 3, six metadata rows, five columns and one memory-tile row.
- Two independently pinned Phoenix/NPU1 AIE2 per-core ELF fixtures are now identified and byte-inspected: the MLIR-AIE `core_0_2.elf` fixture (7,568 bytes; blob SHA `71a94363e86a26b7aaf26bba96ce4ad9999a47af`) and the IREE AMD-AIE `pi.elf` host-runtime fixture (8,436 bytes; blob SHA `58cd3d10e964f8bc29b0602c50fa01a6932b7652`). Both are ELF32 little-endian ET_EXEC, EM_AIE `0x108`, AIE2 flags `0x02`, with 8 program headers and 13 sections. The IREE test explicitly selects `AMDAIEDevice::npu1_4col` / `XAIE_DEV_GEN_AIE2IPU` and passes `pi.elf` to `XAie_LoadElf`; this is a host-only CDO-generation test, not an NPU execution.
- No Phoenix-specific CDO/PDI binary fixture with independently confirmed target provenance was imported in this pass. Generic Versal Bootgen documentation is not sufficient to claim the XDNA package format.

**Decision:** GO for an offline Rust ELF32 reader/parser prototype using the generic ELF32 layout plus strict AIE2 identity checks. NO-GO for an ELF writer, CDO/TXN/PDI emitter, or hardware command submission until independent byte fixtures, exact firmware compatibility and all artifact-stage semantics are established.

## 2. Workload-level outputs versus compiler intermediates

### 2.1 Kernel workload contract

The Linux AMD NPU documentation says a workload comprises:
1. **XDNA array overlay** — configures a spatial partition and contains stream-switch configuration plus compute-tile ELF programs.
2. **`ctrlcode`** — orchestrates overlay loading/execution in the protected ERT instance; it is a sequence of `XAie_TxnOpcode` operations.

It also describes a per-context host-resident 64 MB instruction buffer mapped into ERT, into which ctrlcode is copied.

Source: https://www.kernel.org/doc/html/latest/accel/amdxdna/amdnpu.html

This is the authoritative high-level division for the kernel workload. It does not define all binary container encodings.

### 2.2 Compiler artifact inventory

The MLIR-AIE compilation-stage guide lists these outputs/intermediates:
- per-core ELF files;
- AIE CDO init blob (tile/DMA register initialization);
- AIE CDO ELF blob (per-core ELFs carried to the device);
- AIE CDO enable blob;
- AIE partition JSON;
- BIF input for Bootgen;
- PDI output;
- xclbin and paired insts binary;
- kernel/memory-topology metadata.

It describes PDI as configuration data packed by Bootgen and says the standard XRT runtime consumes the xclbin + insts pair; PDI is not a standalone IRON runtime input.

Source: https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/programming_guide/compilation_stages.md

For ZERO's direct 6.18.66 ioctl research, the CU configuration path separately uses PDI bytes in a device BO (see `docs/research/DIRECT-RUST-IOCTL-FEASIBILITY.md`). Therefore the manifest must distinguish:
- **workload concepts:** overlay + ctrlcode;
- **overlay package representation:** PDI bytes required by the direct kernel CU-configuration path;
- **compiler intermediates:** tile ELF, CDO components, partition metadata and BIF;
- **runtime transport:** command/argument BOs and instruction buffer.

Do not count PDI as a third independent workload binary alongside overlay and ctrlcode. It is the packaging representation of the overlay/configuration for the relevant loader path. The exact XDNA PDI/xclbin envelope contract remains to be proven against the target firmware/runtime.

### 2.3 PDI documentation limit

AMD Bootgen documentation describes BIF/PDI packaging for Versal platforms, including partition lists, ELF/CDO payloads, headers, alignment and security attributes. It is useful background for generic PDI construction but does not, by itself, specify the Phoenix XDNA NPU workload package or the exact PDI consumed by the 6.18.66 `amdxdna` CU-configuration ioctl.

Sources:
- https://docs.amd.com/r/en-US/ug1283-bootgen-user-guide/Boot-Image-Format-BIF
- https://docs.amd.com/r/2024.2-English/ug1304-versal-acap-ssdg/Creating-a-Boot-Image-PDI

**Status:** generic BIF/PDI concepts researched; XDNA-specific container format and exact package contract still unresolved.

## 3. AIE2 ELF32 findings

### 3.1 Target identifiers

Pinned LLVM-AIE source inspected at commit:
`Xilinx/llvm-aie@7edeb65bc3f2331091f14410fdf0eb2727e52868`

Relevant source:
- `llvm/include/llvm/BinaryFormat/ELF.h`
- `llvm/lib/Target/AIE/MCTargetDesc/AIETargetELFStreamer.cpp`
- `lld/ELF/Driver.cpp`
- AIE2 linker tests under `lld/test/ELF/AIE/aie2/`

Source URLs:
- https://github.com/Xilinx/llvm-aie/blob/7edeb65bc3f2331091f14410fdf0eb2727e52868/llvm/include/llvm/BinaryFormat/ELF.h
- https://github.com/Xilinx/llvm-aie/blob/7edeb65bc3f2331091f14410fdf0eb2727e52868/llvm/lib/Target/AIE/MCTargetDesc/AIETargetELFStreamer.cpp
- https://github.com/Xilinx/llvm-aie/blob/7edeb65bc3f2331091f14410fdf0eb2727e52868/lld/ELF/Driver.cpp

Confirmed:
- `EM_AIE = 264 decimal = 0x108`.
- `EF_AIE_AIE2 = 0x00000002`.
- `EF_AIE_AIE2P = 0x00000003`; this is a different architecture and MUST NOT be accepted as Phoenix AIE2.
- The target streamer writes architecture flags from the target triple: `aie2` selects AIE2 flags; `aie2p` selects AIE2P flags.
- LLD recognizes the AIE target as `elf32-aie`.
- AIE2 linker tests explicitly use `ELFDATA2LSB`, `ET_REL`, `EM_AIE` and `EF_AIE_AIE2`.

These facts are strong implementation references for target identification. The fixture also shows that real per-core objects can contain AMD-specific program-header and section types, and that `e_entry` may be zero. The parser must preserve unknown types and MUST NOT infer loader start semantics from `e_entry`. None of this proves firmware-loader acceptance.

### 3.2 Phoenix per-core ELF fixture candidate

MLIR-AIE pinned at commit `04e049f3e6e60fb77b9fe3a759e9315bab105610` contains:
- Binary: `test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts_elfs/core_0_2.elf`
- Git blob SHA: `71a94363e86a26b7aaf26bba96ce4ad9999a47af`
- Size: 7,568 bytes.
- Associated source test: `test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts.mlir`, which declares `aie.device(npu1_1col)` and a core on tile (0,2).

This is a Phoenix/NPU1 per-core ELF fixture, unlike AIE2P/Strix Halo samples. The 7,568 bytes were retrieved from the pinned Git blob using base64 transport and inspected without modifying the ZERO repository. Parsed header: ELF32, little-endian, ET_EXEC, EM_AIE 0x108, AIE2 flags 0x2, e_entry 0, phoff 52, 8 program headers, shoff 7048, 13 section headers, shstrndx 1. The section table includes `.text` (592 bytes), `.data.DM_bankA.4` (36 bytes), `.tctmemstrtab`, `.tctmemtab`, `.stackinfo`, `.rtstab`, `.eoltab` and `.chesstypeannotationtab`. Two PT_LOAD segments and six AMD-specific program-header types have in-bounds payloads; PT_LOAD size/alignment checks pass. This is a byte-inspected format fixture, not a hardware-accepted executable and not yet checked into ZERO. Its Git blob SHA and immutable source pin identify the exact bytes.

### 3.3 ELF parser boundary

The first ZERO reader should:
- accept ELF32 little-endian only;
- require ELF identification/version fields to be valid;
- require `e_machine = 0x108` and AIE2 architecture bits `e_flags & 0x7 = 0x2`;
- reject AIE1, AIE2P and AIE2PS;
- parse and bounds-check ELF header, program-header table, section-header table and section-name string table;
- validate all file-backed ranges, alignment values, entry sizes, links and indices with checked arithmetic;
- explicitly report unsupported extended numbering or implement it completely; never silently misparse it;
- preserve unknown section types/flags for inspection, but not assume they are loadable;
- keep loader acceptance, relocation application and executable semantics out of scope until authoritative Phoenix loader rules are found.

A parser success means only that the ELF structure is internally well-formed and carries the expected AIE2 identifiers. It does not mean the file is executable on the NPU. The new `examples/inspect.rs` tool lets the owner run the Rust parser against the exact fixture after downloading it locally.

## 4. TXN / ctrlcode findings

### 4.1 Pinned source provenance

The MLIR-AIE commit `04e049f3e6e60fb77b9fe3a759e9315bab105610` pins its `third_party/aie-codegen` submodule to:
`3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`.

The pinned source file is:
`Xilinx/aie-codegen/src/common/xaie_txn.h`
(blob SHA `d4fc29a887576ab3eb9245bd8e4a5e65114d8914`).

The same MLIR-AIE commit contains:
`include/aie/Runtime/TxnEncoding.h` (Apache-2.0 WITH LLVM-exception).

The aie-codegen file is MIT-licensed. No code has been copied into ZERO.

### 4.2 Phoenix TXN header

The pinned `TxnEncoding.h` defines Phoenix defaults:
- major = 0;
- minor = 1;
- devGen = 3 (comment identifies 3 as NPU Phoenix/Hawk Point; 4 is NPU2 Strix/Krackan);
- numRows = 6;
- numCols = 5;
- numMemTileRows = 1.

The emitted TXN header is four 32-bit words:
- word 0 = `numRows << 24 | devGen << 16 | minor << 8 | major`;
- word 1 = `numMemTileRows << 8 | numCols`;
- word 2 = operation count;
- word 3 = total transaction size in bytes.

For Phoenix defaults, the first two words are therefore `0x06030100` and `0x00000105`. This is a derivation from the pinned encoder and target metadata, not yet a captured firmware-accepted Phoenix binary fixture.

The 6 rows in this TXN header match the metadata row count; they are not six compute rows.

### 4.3 Opcode family and encoding

The pinned aie-codegen enum assigns:
- 0 WRITE;
- 1 BLOCKWRITE;
- 2 BLOCKSET;
- 3 MASKWRITE;
- 4 MASKPOLL;
- 5 NOOP;
- 6 PREEMPT;
- 7 MASKPOLL_BUSY;
- 8 LOADPDI;
- 9 LOAD_PM_START;
- 10 CREATE_SCRATCHPAD;
- 11 UPDATE_STATE_TABLE;
- 12 UPDATE_REG;
- 13 UPDATE_SCRATCH;
- 14 CONFIG_SHIMDMA_BD;
- 15 CONFIG_SHIMDMA_DMABUF_BD;
- 0x80 TCT custom operation;
- 0x81 DDR_PATCH;
- additional custom operations follow in the pinned header.

The matching MLIR-AIE encoder contains explicit appenders for WRITE, MASKWRITE, MASKPOLL, TCT, BLOCKWRITE, DDR_PATCH, LOADPDI and PREEMPT, and documents their word layouts. Its parser supports TXN versions 0.1 and 1.0. Version 0.1 encodes 64-bit register offsets and per-op byte sizes; version 1.0 uses a shorter 32-bit register-offset form for common operations. ZERO's first research target should be Phoenix v0.1 only.

Important source caveat: the separate public `Xilinx/aie-rt` repository snapshot inspected at commit `9d399e9f7535c6fff5c8ee2f6696a8ee1d4c00d3` has a shorter `XAie_TxnOpcode` enum and is not identical to the aie-codegen submodule pinned by this MLIR-AIE revision. Do not mix headers from these projects or treat the older aie-rt snapshot as the TXN opcode authority for this pinned compiler. The source pin and version must travel with every fixture.

### 4.4 Existing golden TXN test

MLIR-AIE includes:
- `test/Runtime/TxnEncoding/txn_encoding_host.cpp`
- `test/Runtime/TxnEncoding/txn_encoding_host.test`

The test byte-checks the standalone encoder's emitted words for WRITE, MASKWRITE, MASKPOLL, TCT, BLOCKWRITE, DDR_PATCH, LOADPDI and PREEMPT. It is a useful encoder-format golden vector. However, the test explicitly sets `devGen = 4` (NPU2), so its header is **not** a Phoenix NPU1 header fixture. Its opcode payload checks can be used as cross-check vectors only after the NPU1 firmware compatibility of each opcode is established.

The MLIR-AIE parser's source comments also identify some protocol features absent from its vendored enum or handled by literal opcode values. This is further reason to use a strict, explicitly versioned opcode allowlist rather than accepting arbitrary byte values.

### 4.5 Firmware compatibility remains open

The pinned encoder and aie-codegen sources are compiler/runtime references, not proof that every opcode is accepted by the user's firmware 1.5.2.380. The Linux 6.18.66 kernel source maps the host-side ioctl/BO/ERT transport but does not validate the complete ctrlcode operation set. No ctrlcode was submitted to hardware.

## 5. CDO and PDI status

| Product | Evidence | ZERO conclusion |
|---|---|---|
| Per-core ELF | LLVM AIE2 target source and Phoenix/NPU1 fixture candidate | Reader research can proceed; loader semantics remain open |
| CDO init/ELFs/enable | MLIR-AIE compilation-stage inventory | Intermediate roles identified; exact Phoenix binary schema not yet specified |
| BIF | AMD Bootgen docs | Generic input description only; not XDNA-specific proof |
| PDI | AMD Bootgen docs and MLIR-AIE artifact inventory | Overlay/package representation; exact XDNA package schema and firmware compatibility unresolved |
| ctrlcode/TXN | Pinned aie-codegen + MLIR-AIE encoder/parser | Useful versioned format reference; target firmware acceptance unproven |

No CDO/PDI bytes from a confirmed Phoenix workload were imported or validated in this pass. Generic Versal platform CDO/PDI samples MUST NOT be repurposed as Phoenix golden fixtures.

## 6. License and adoption boundary

| Reference | Pin | License evidence | ZERO use |
|---|---|---|---|
| LLVM-AIE | `7edeb65bc3f2331091f14410fdf0eb2727e52868` | Apache-2.0 WITH LLVM-exception source headers | Read-only format/target reference; no binaries or libraries |
| MLIR-AIE | `04e049f3e6e60fb77b9fe3a759e9315bab105610` | Apache-2.0 WITH LLVM-exception source headers | Read-only build-artifact inventory and fixture locator |
| aie-codegen | `3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf` | MIT license file and source headers | Read-only TXN structure/encoding reference |

No third-party code, generated tables or binary fixtures were copied into ZERO. The Rust-only policy remains unchanged: none of these C/C++ compiler/runtime sources or binaries may enter the ZERO build or production chain.

## 7. Next implementation slice

1. Add a dependency-free Rust crate for bounded ELF32 little-endian parsing.
2. First milestone: parse header and section/program tables, validate all file ranges and AIE2 identity, expose read-only metadata.
3. Add synthetic malformed/valid ELF tests generated entirely in Rust; synthetic tests are structural tests, not hardware golden fixtures.
4. Obtain the exact Phoenix ELF fixture bytes in a controlled local research directory and record its SHA-256 independently before promoting it to a checked-in golden fixture.
5. Extend the parser for symbols and relocations only after authoritative format/loader requirements are identified.
6. Keep writer, CDO, PDI, TXN emitter and hardware execution blocked until their own independent references and golden fixtures exist.

## 8. Safety and current status

- No host packages installed or configuration changed.
- No kernel/driver/firmware/boot changes.
- No NPU BO, HW context, CU configuration or command submission.
- No CPU/GPU inference fallback introduced.
- Research outcome: **GO for offline Rust ELF32 reader prototype; NO-GO for executable artifact generation and hardware submission.**


## 9. 2026-12-02 Rust reader review update

The zero-aie-elf reader review keeps parsing and target acceptance deliberately separate:
- Generic ELF32/AIE2 identity validation does not imply a per-core executable. The inspector uses an explicit ET_EXEC validation method for the located Phoenix core_0_2.elf; ET_REL remains parseable for future compiler/linker research.
- ELF32 program headers expose p_paddr as well as p_vaddr, file/memory sizes, flags and alignment.
- Standard sh_link semantics are checked only for known symbol and relocation section types. Unknown AMD/vendor section types remain opaque and their fields are preserved.
- Extended numbering remains an explicit unsupported case.
- The inspector prints all program-header metadata so the owner can compare parser output with the independently recorded fixture inspection.

This review does not change the binary-format evidence: the Phoenix fixture still needs to be downloaded locally, SHA-256 checked, and parsed by the ZERO executable. No firmware acceptance or NPU execution is implied.


## 10. 2026-12-02 Phoenix fixture: vendor-section and symbol-table follow-up

### 10.1 Real fixture integrity and parser execution

The owner downloaded the pinned MLIR-AIE fixture and ran the ZERO inspector locally.

- Upstream repository: `Xilinx/mlir-aie`
- Immutable source commit: `04e049f3e6e60fb77b9fe3a759e9315bab105610`
- Path: `test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts_elfs/core_0_2.elf`
- Upstream Git blob SHA-1: `71a94363e86a26b7aaf26bba96ce4ad9999a47af`
- Local file size: 7,568 bytes
- Owner-calculated SHA-256: `e3fbef981102068a4f2af43ffb5e984abda9350bc4d023c3b6fd7192203e8e66`
- ZERO inspector: `cargo run -p zero-aie-elf --example inspect -- ~/Downloads/zero-npu-lab/core_0_2.elf`
- Result: structural ELF32/AIE2 checks PASS; 8 program headers and 13 section headers parsed; firmware-loader acceptance NOT TESTED.

The owner also ran formatting, locked workspace tests, Clippy with warnings denied, the Rust-only policy script and shell syntax checks. The workspace reported 16 unit tests passed, 0 failed. This is local host evidence, not hardware-loader evidence.

### 10.2 Vendor section inventory and evidence strength

The Phoenix fixture inspector reports these processor-specific section types:

| Section name | `sh_type` | Fixture `sh_flags` | Evidence / interpretation |
|---|---:|---:|---|
| `.tctmemstrtab` | `SHT_STRTAB (3)` | `0` | String table associated by name with TCT memory metadata; exact record schema not established |
| `.tctmemtab` | `0x70123456` | `0` | Name/type pair appears in AMD/Xilinx AIE section listings; a later MLIR-AIE linker source groups it with Peano memory tables and comments that these tables are not loaded. Corroborating compiler evidence only, not proof of Phoenix firmware semantics |
| `.tctmemtab` | `0x70123467` | `0` | Second vendor type using the same name; distinct schema/role unresolved |
| `.stackinfo` | `0x70123458` | `0` | Name is suggestive only; binary schema and consumer unresolved |
| `.rtstab` | `0x70123469` | `0` | Present in AIE/Chess-oriented ELF examples and issue reports; exact schema and consumer unresolved |
| `.eoltab` | `0x70123470` | `0` | Present in AIE/Chess-oriented ELF examples and issue reports; exact schema and consumer unresolved |
| `.chesstypeannotationtab` | `0x70123468` | `0` | Name and public issue discussion associate it with Chess-generated metadata; exact schema and consumer unresolved |

Important distinctions:

- These numeric values are in the ELF processor-specific section-type range. Their exact meanings are vendor-defined; the generic ELF ABI does not define them.
- The fixture's listed custom sections all have `SHF_ALLOC` clear (`sh_flags = 0`). Under the generic ELF ABI, they are not marked as occupying the runtime memory image. This does not prove that a compiler or firmware never reads them as offline metadata.
- A later MLIR-AIE source snapshot (`483426acc771992a9c6a5b5140143a91bfbc3130`) contains an explicit linker-script comment: `.tctmemstrtab`, `.tctmemtabl` and `.tctmemtab` are memory tables Peano emits into core objects and are not loaded. This snapshot is later than the pinned fixture source commit and is corroborating documentation only; it is not silently substituted for the pinned fixture's toolchain.
- A Vitis Tutorials AIE simulation guide shows `.tctmemstrtab`, `.tctmemtab`, `.stackinfo`, `.rtstab`, `.eoltab` and `.chesstypeannotationtab` in an example ELF listing. It explains that `WA` and `AX` flags indicate sections loaded into tile memory. This is an AIE example, not a Phoenix-specific binary-format specification.
- A public MLIR-AIE issue describes `.tctmemtab`, `.rtstab`, `.eoltab` and `.chesstypeannotationtab` as proprietary Chess sections. Treat this as supporting context, not an authoritative byte schema.

Sources:
- Pinned fixture source test: https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts.mlir
- Later MLIR-AIE linker script: https://github.com/Xilinx/mlir-aie/blob/483426acc771992a9c6a5b5140143a91bfbc3130/lib/Targets/AIETargetLdScript.cpp
- AIE section-listing example: https://github.com/Xilinx/Vitis-Tutorials/blob/e887412cc0e65421f1930ba5ee0cc2933ebdc74f/AI_Engine_Development/AIE/Feature_Tutorials/09-debug-walkthrough/AIE_Simulation/README.md
- Chess metadata issue: https://github.com/Xilinx/mlir-aie/issues/3690
- ELF section flags: https://gabi.xinuos.com/v42/elf/03-sheader.html

**Parser decision:** keep every unrecognized vendor section opaque. Do not infer that these sections can be dropped, emitted, relocated, loaded or interpreted from their names alone. Do not assign semantic enums until a version-pinned producer/consumer definition and byte-level fixture agree.

### 10.3 Phoenix ELF symbol-table facts and next parser requirements

The fixture contains `.symtab` (section index 3) and `.strtab` (section index 2). ZERO now reports `sh_link=2`, `sh_info=20`, `sh_entsize=16`, and decodes 38 entries from the 608-byte (`0x260`) symbol table. The owner's local output was compared against `readelf -SW` and `readelf -sW`; section metadata and all 38 symbol rows matched.

The generic ELF32 ABI defines each `Elf32_Sym` as 16 bytes with fields:
- `st_name`: byte offset into the linked symbol string table;
- `st_value`: symbol value (for ET_EXEC, normally a virtual address);
- `st_size`: symbol size;
- `st_info`: binding in the high nibble and type in the low nibble;
- `st_other`: visibility/other attributes;
- `st_shndx`: defining section index or special index.

The symbol table's `sh_link` identifies its associated string table; `sh_info` records the index of the first non-local symbol. These are standard ELF semantics, not Phoenix-specific extensions.

Source: https://gabi.xinuos.com/v42/elf/05-symtab.html

Implementation update: section-header reporting and bounded ELF32 symbol decoding are implemented and have now passed the owner's local fixture run. The decoded Phoenix symbol table matches `readelf -sW` (38 entries). Continue investigating custom program-header types separately. Keep symbol values descriptive; do not treat them as loader entry points or apply relocations.

### 10.4 Current boundary

- Real Phoenix fixture parsed by ZERO locally: **PASS (structural only)**.
- Generic ELF32 symbol-table layout: **source-defined**.
- Actual Phoenix symbol entries decoded by ZERO: **PASS — 38 entries match `readelf -sW`**.
- Vendor section semantic decoding: **NOT STARTED / unresolved**.
- Vendor program-header semantic decoding: **UNRESOLVED**.
- CDO/PDI schema and Phoenix firmware acceptance: **UNRESOLVED**.
- NPU command submission and inference: **NOT AUTHORIZED / NOT TESTED**.


### 10.5 ZERO ELF32 symbol inspection implementation update

A dependency-free, read-only symbol-table decoder has now been added to `zero-aie-elf`.

- It accepts standard ELF32 `.symtab` and `.dynsym` entries only when `sh_entsize = 16` and the table size is an exact multiple of 16.
- It follows the symbol table's `sh_link` to an `SHT_STRTAB`, validates the string table's leading/trailing NUL, and bounds-checks every referenced name.
- It retains symbol names as raw bytes (not assumed UTF-8), and exposes `st_value`, `st_size`, `st_info`, `st_other` and `st_shndx`, plus binding/type nibble accessors.
- It validates the null symbol, `sh_info` bounds, local-before-global ordering and ordinary section-index bounds.
- It explicitly rejects `SHN_XINDEX` because companion `SHT_SYMTAB_SHNDX` handling is not implemented.
- It does not resolve symbols, apply relocations, infer a start address or make loader claims.

Synthetic tests now cover normal symbol decoding and malformed entry size, name offset, section index, extended index, local/global boundary, table-size divisibility, `sh_info` and unterminated string-table cases.

**Verification status (owner run 2026-12-02):** 14 `zero-aie-elf` tests passed; all workspace tests passed (14 ELF + 4 NPU contract + 4 probe = 22 tests). The Phoenix inspector reported 38 symbols, `sh_link=2`, `sh_info=20`, and `sh_entsize=16`. `readelf -SW` confirmed the section metadata and `readelf -sW` confirmed all 38 symbol rows. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, the Rust-only policy check and shell syntax checks passed. The initial `cargo fmt --all -- --check` failed only on rustfmt differences; formatting-only fixes have since been committed and require a fresh local format check. Firmware-loader acceptance remains untested.


### 10.6 Owner local verification record — 2026-12-02

- `cargo test --workspace --locked`: PASS — 22 tests total (14 `zero-aie-elf`, 4 `zero-npu-contract`, 4 `zero-npu-probe`), 0 failures.
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: PASS.
- `bash scripts/check-rust-only-policy.sh`: PASS.
- `bash -n scripts/*.sh`: PASS (loop completed without errors).
- `cargo fmt --all -- --check`: initially FAIL due to formatting-only differences in the inspector and new tests. These differences have since been corrected in commits `b8b66c52cc99d9491cf499ee3a43d2ea8a391e9a` and `5a720d3f90dca3fe4bb28278b391617b0b528708`; local recheck is still required.
- Real fixture: 7,568 bytes; ELF32 little-endian ET_EXEC, EM_AIE, AIE2 flags; 8 program headers; 13 section headers.
- Symbol table: 38 entries; `.symtab` section index 3, `.strtab` index 2, `sh_link=2`, `sh_info=20`, `sh_entsize=16`.
- Independent comparison: `readelf -SW` agrees on section headers and custom section numeric types; `readelf -sW` agrees on all 38 symbol entries and displayed values, sizes, types, bindings and section indexes.
- Firmware-loader acceptance, CDO/PDI semantics, vendor program-header meanings and NPU execution remain untested.

This establishes local parser correctness against this pinned ELF fixture and the system ELF utility. It does not establish compatibility with every Phoenix ELF or firmware acceptance.


### 10.7 Phoenix ELF program-header inventory — 2026-12-02

The exact pinned binary was fetched again from the immutable MLIR-AIE commit and its ELF32 program-header table decoded independently from the raw bytes. The Git blob SHA remains `71a94363e86a26b7aaf26bba96ce4ad9999a47af`; decoded file size is 7,568 bytes. The eight entries are:

| Index | `p_type` | `p_offset` | `p_filesz` | Exact matching section by offset + size |
|---:|---:|---:|---:|---|
| 0 | `PT_LOAD (0x1)` | `0x134` | 36 | `.data.DM_bankA.4` |
| 1 | `PT_LOAD (0x1)` | `0x158` | 592 | `.text` |
| 2 | `0x70123457` | `0x3a8` | 2,520 | `.tctmemstrtab` |
| 3 | `0x70123456` | `0xd80` | 16 | `.tctmemtab` |
| 4 | `0x70123458` | `0xd90` | 16 | `.stackinfo` |
| 5 | `0x70123459` | `0xda0` | 91 | `.rtstab` |
| 6 | `0x70123461` | `0xdfb` | 1,008 | `.eoltab` |
| 7 | `0x70123466` | `0x11eb` | 1,120 | `.chesstypeannotationtab` |

For all six processor-specific entries, the fixture has `p_vaddr=0`, `p_paddr=0`, `p_memsz=0`, `p_flags=0` and `p_align=0`. Their non-zero `p_filesz` values identify file payload ranges only. The exact offset-and-size correspondence establishes that each entry points at bytes also represented by a named section; it does not establish what a consumer does with those bytes.

Important distinction: the program-header `p_type` namespace is not interchangeable with section `sh_type`. In particular, the program header `0x70123456` maps by payload range to a `.tctmemtab` section whose `sh_type` is `0x70123467`. The fixture also contains a second `.tctmemtab` section at a different file offset that is not covered by one of these program-header payload ranges. Do not infer a one-to-one numeric mapping between segment and section type values.

The generic ELF ABI reserves `PT_LOPROC (0x70000000)` through `PT_HIPROC (0x7fffffff)` for processor-specific segment semantics; it does not assign names or meanings to these six values. The inspected public Xilinx LLVM-AIE `ELF.h` snapshot defines the generic processor-specific range but contains no named AIE-specific program-header constants for these values. This is a bounded source finding, not proof that no proprietary/private definition exists.

A later MLIR-AIE linker-script snapshot comments that Peano's `.tctmemstrtab`, `.tctmemtabl` and `.tctmemtab` memory tables are not loaded. This is useful corroborating context for those table sections only; it does not explain the other three custom segment types, define the program-header ABI, or prove the exact pinned fixture's runtime treatment.

Sources:
- ELF program-header type range: https://refspecs.linuxfoundation.org/elf/elfspec.pdf#page=41
- Inspected public LLVM-AIE ELF constants: https://github.com/Xilinx/llvm-aie/blob/5f856237fa0c1e7a57fb5b28cac18a4c90f60e65/llvm/include/llvm/BinaryFormat/ELF.h
- Later MLIR-AIE linker-script comment: https://github.com/Xilinx/mlir-aie/blob/483426acc771992a9c6a5b5140143a91bfbc3130/lib/Targets/AIETargetLdScript.cpp

**Decision:** retain all six program-header types and payload ranges as opaque metadata. Do not name them, discard them, treat them as loadable segments, or implement a loader for them until a version-pinned producer and consumer definition plus additional byte-level fixtures establish the contract.


### 10.8 Pinned XAie ELF-loader consumer behavior — 2026-12-02

A consumer implementation is now identified in the exact aie-codegen submodule revision pinned by the MLIR-AIE source used for the fixture:

- MLIR-AIE source pin: `Xilinx/mlir-aie@04e049f3e6e60fb77b9fe3a759e9315bab105610`.
- Its aie-codegen submodule pin: `Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`.
- Loader source: `src/core/xaie_elfloader.c`, blob SHA `e4fd6506b3eb75e3f67a87cfec2b0ea44eb4cc56`.
- Loader header: `src/core/xaie_elfloader.h`, blob SHA `6efc74feec30e616c8176d6631ef0216675ed0a1`.

The pinned loader's `_XAie_LoadElfFromMem` iterates the ELF program-header table and implements these branches:
1. `PT_LOAD` — passes the segment payload to `_XAie_WriteProgramSection`, which selects program-memory or data-memory handling from `p_paddr`, and uses `p_filesz`/`p_memsz` for the file and memory extents.
2. `PT_FILLSEGMENTS` — numeric value `0x70123463`; parses a fill directive and writes the requested data-memory fill.
3. Every other `p_type` — logs `Skipping program segment type 0x%x` and continues.

The same source defines `PT_FILLSEGMENTS = 0x70123463`; the six custom program-header values in the pinned Phoenix fixture are not equal to this fill-segment type. In this loader implementation, all six therefore take the generic skip branch. The fixture itself has no `PT_FILLSEGMENTS` entry.

The pinned MLIR-AIE runtime source `lib/Targets/AIERT.cpp` calls `XAie_LoadElf` from `AIERTControl::addAieElf` (line 1283 in the inspected snapshot). The generated XAIE V2 target source also emits `XAie_LoadElf` calls for core ELF files. This ties the loader API to an MLIR-AIE runtime integration path, rather than being an unrelated generic ELF example.

**Evidence boundary:** this establishes behavior of the pinned XAie loader implementation and its MLIR-AIE call sites. It does not prove that the Phoenix NPU firmware loader, the Linux `amdxdna` driver, or firmware 1.5.2.380 uses this exact host-side loader path. The fixture's six custom program-header payloads are skipped by this XAie loader; whether another consumer separately reads the corresponding sections remains unresolved. Do not infer that these metadata are globally disposable.

For the exact fixture, the two `PT_LOAD` records are:
- `p_offset=0x134`, `p_paddr=0x70800`, `p_filesz=p_memsz=36`, `p_flags=0x6`, `p_align=1`;
- `p_offset=0x158`, `p_paddr=0x0`, `p_filesz=p_memsz=592`, `p_flags=0x5`, `p_align=1`.

The six custom records retain the previously recorded offsets and file sizes, with `p_vaddr=p_paddr=p_memsz=p_flags=p_align=0`. In this loader, the custom records are not written to tile program/data memory because they do not enter either handled branch.

Sources:
- Pinned aie-codegen loader: https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/core/xaie_elfloader.c#L48-L48 and https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/core/xaie_elfloader.c#L550-L593
- Pinned loader API: https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/core/xaie_elfloader.h
- MLIR-AIE runtime call site: https://github.com/Xilinx/mlir-aie/blob/483426acc771992a9c6a5b5140143a91bfbc3130/lib/Targets/AIERT.cpp#L1278-L1289
- Generated XAIE V2 call site: https://github.com/Xilinx/mlir-aie/blob/483426acc771992a9c6a5b5140143a91bfbc3130/lib/Targets/AIETargetXAIEV2.cpp#L505-L548

**Decision update:** the XAie loader behavior is now source-backed: custom segment types outside `PT_LOAD` and `PT_FILLSEGMENTS` are ignored by this implementation. Keep the ZERO parser's representation opaque and preserve every segment. No loader, writer or firmware-compatibility behavior should be implemented from this single consumer.


### 10.9 Cross-linker evidence for vendor metadata retention — 2026-12-02

A further source review found independent compiler/linker handling for several of the same section names. This adds producer/linker context, but does not provide a complete section ABI.

**Pinned MLIR-AIE linker-script generator**

At `Xilinx/mlir-aie@483426acc771992a9c6a5b5140143a91bfbc3130`, `lib/Targets/AIETargetLdScript.cpp` emits output-section rules for `.tctmemstrtab`, `.tctmemtabl` and `.tctmemtab`. Its adjacent comment specifically says these are memory tables Peano emits into core objects and that they are not loaded. The comment is scoped to those named Peano tables; it does not establish semantics for `.stackinfo`, `.rtstab`, `.eoltab` or `.chesstypeannotationtab`, nor does it define Phoenix firmware behavior.

**Independent IREE AMD-AIE linker-script generator**

At `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`, `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/AMDAIETargetLdScript.cpp` explicitly places output rules for:
- `.tctmemtab`
- `.rtstab`
- `.eoltab`
- `.chesstypeannotationtab`

This proves that this compiler/linker path deliberately gives those input sections output-section homes rather than leaving them as unhandled orphans. The inspected code does not decode their payload formats or establish that a runtime loads them. It also does not include rules for every section present in the Phoenix fixture.

**Vitis AIE simulation documentation**

The pinned Vitis Tutorials AIE simulation guide at `Xilinx/Vitis-Tutorials@e887412cc0e65421f1930ba5ee0cc2933ebdc74f` includes an example `readelf -S` listing with all six familiar Chess/TCT section names. In that example, each of those metadata sections has no `A` (SHF_ALLOC) flag, while the text/data sections have `AX`/`WA`. The guide explains that `WA` and `AX` identify sections loaded into tile memory. This is an AIE simulation example, not a Phoenix/NPU1 golden fixture; it corroborates the distinction between tile-memory sections and non-alloc metadata but cannot be used to infer the exact Phoenix consumer contract.

**Additional linker implementation lead — not yet accepted as ABI authority**

A public GNU gold fork search result contains a target-specific `.tctmemtab` output-section implementation. Its code associates the table with a string table, sets an 8-byte entry size and 16-byte alignment, marks it no-load, and creates a processor-specific non-load segment. However, repository provenance and correspondence to the exact Phoenix fixture toolchain have not been established. Treat this as a lead for further provenance review only; do not import its record layout or numeric values into ZERO.

Sources:
- MLIR-AIE linker script: https://github.com/Xilinx/mlir-aie/blob/483426acc771992a9c6a5b5140143a91bfbc3130/lib/Targets/AIETargetLdScript.cpp
- IREE AMD-AIE linker script: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/AMDAIETargetLdScript.cpp
- Vitis AIE simulation example: https://github.com/Xilinx/Vitis-Tutorials/blob/e887412cc0e65421f1930ba5ee0cc2933ebdc74f/AI_Engine_Development/AIE/Feature_Tutorials/09-debug-walkthrough/AIE_Simulation/README.md
- Unverified GNU gold fork lead: https://github.com/nxp-auto-tools/apex_gold/blob/58cb5f07ccb3c1ba17170acd75ba3988081c6a27/gold/apex.cc

**Updated conclusion:** more than one compiler/linker path preserves or assigns explicit output-section handling to parts of this vendor metadata family. The pinned XAie host loader separately skips the six custom program-header types in the inspected Phoenix fixture. These facts are compatible: linker retention and runtime tile-memory loading are different questions. ZERO must preserve all unknown vendor section and segment records as opaque bytes. No vendor decoder or dropping policy is justified yet.

**Next research target:** identify a version-pinned Phoenix firmware or Linux `amdxdna` consumer that defines the vendor metadata contract, and obtain independent CDO/PDI/ctrlcode byte fixtures. The second per-core ELF comparison is now complete; AIE1/Vitis examples and AIE2P/NPU2 artifacts remain unsuitable substitutes for Phoenix evidence.


### 10.10 Second independently pinned Phoenix/NPU1 per-core ELF — 2026-12-02

A second byte-level fixture was found in the independent IREE AMD-AIE compiler/runtime repository. Unlike the first MLIR-AIE fixture, this one is directly consumed by a host-only IREE AIE runtime test configured for the NPU1 4-column device.

**Immutable fixture provenance**

- Repository: `nod-ai/iree-amd-aie`
- Source commit: `fddfec1be6ceefbdb890079d957947dfa1fe0848`
- Binary path: `runtime/src/iree-amd-aie/aie_runtime/test/pi.elf`
- Git blob SHA-1: `58cd3d10e964f8bc29b0602c50fa01a6932b7652`
- File size: 8,436 bytes
- ELF header: ELF32, little-endian, ET_EXEC, EM_AIE `0x108`, AIE2 flags `0x02`, entry `0`
- Program headers: 8
- Section headers: 13

The adjacent `CMakeLists.txt` explains that the test program fetches a float from core tile (0,2) through memory tile (0,1) and shim tile (0,0), with the value produced by `pi.elf`. The lit test in `utest.cc` runs `aie_runtime_utest %S/pi.elf` and checks the resulting host-generated CDO command stream. Its device model is explicitly constructed with `XAIE_DEV_GEN_AIE2IPU`, `AMDAIEDevice::npu1_4col`, a four-column partition starting at column 1, and tile (0,2). The test calls `XAie_LoadElf` with the adjacent `pi.elf`. This is a host-only compiler/runtime test; it is not evidence of a physical NPU run or firmware acceptance.

**Comparison with the MLIR-AIE fixture**

| Property | MLIR-AIE `core_0_2.elf` | IREE AMD-AIE `pi.elf` |
|---|---:|---:|
| Immutable source commit | `04e049f3e6e60fb77b9fe3a759e9315bab105610` | `fddfec1be6ceefbdb890079d957947dfa1fe0848` |
| Git blob SHA-1 | `71a94363e86a26b7aaf26bba96ce4ad9999a47af` | `58cd3d10e964f8bc29b0602c50fa01a6932b7652` |
| File size | 7,568 | 8,436 |
| ELF class / endian | ELF32 / little-endian | ELF32 / little-endian |
| Type / machine / flags | ET_EXEC / EM_AIE / `0x02` | ET_EXEC / EM_AIE / `0x02` |
| Program headers | 8 | 8 |
| Section headers | 13 | 13 |
| Program-header type sequence | `PT_LOAD, PT_LOAD, 0x70123457, 0x70123456, 0x70123458, 0x70123459, 0x70123461, 0x70123466` | Same |
| Section name/type sequence | Same 13 names and type values | Same |

The two fixtures are not duplicates: their file sizes, text payloads, TCT string-table payloads, EOL table payloads and Chess annotation payloads differ. The two PT_LOAD segments retain the same broad roles (36-byte data segment and executable text segment), while the second text segment is 704 bytes rather than 592 bytes. The six processor-specific program-header type values and the section-name/type inventory are identical across both independently pinned files.

**Second fixture program-header payload inventory**

| Index | `p_type` | `p_offset` | `p_filesz` | Exact matching section by offset + size |
|---:|---:|---:|---:|---|
| 0 | `PT_LOAD (0x1)` | `0x134` | 36 | `.data.DM_bankA.4` |
| 1 | `PT_LOAD (0x1)` | `0x158` | 704 | `.text` |
| 2 | `0x70123457` | `0x418` | 2,663 | `.tctmemstrtab` |
| 3 | `0x70123456` | `0xe7f` | 16 | `.tctmemtab` |
| 4 | `0x70123458` | `0xe8f` | 16 | `.stackinfo` |
| 5 | `0x70123459` | `0xe9f` | 91 | `.rtstab` |
| 6 | `0x70123461` | `0xefa` | 1,248 | `.eoltab` |
| 7 | `0x70123466` | `0x13da` | 1,328 | `.chesstypeannotationtab` |

For the six processor-specific entries, `p_vaddr=p_paddr=p_memsz=p_flags=p_align=0`, matching the first fixture's pattern. Their file payloads again map exactly by offset and size to named metadata sections. The ELF also contains two `.tctmemtab` sections with distinct `sh_type` values (`0x70123456` and `0x70123467`); only the former is covered by the corresponding program-header payload range. Do not conflate program-header and section-header type namespaces.

**What this comparison establishes**

1. The six custom segment type values are not an accidental property of one test artifact; they recur unchanged in an independently pinned IREE AMD-AIE AIE2/NPU1 fixture.
2. The seven vendor section records (including both `.tctmemtab` variants) and the six custom program-header records are stable structural features across two independent compiler/runtime fixture sources, while payload sizes and bytes vary.
3. The IREE host test passes this second ELF through `XAie_LoadElf` and checks the generated CDO output. This is stronger consumer context than a standalone disassembly listing, but it remains host-side test behavior.
4. The first fixture's pinned aie-codegen loader handles `PT_LOAD`, `PT_FILLSEGMENTS` and generic skip behavior. The IREE repository's exact `third_party/aie-rt` submodule commit is also pinned and its loader source is inspected separately: that implementation processes only `PT_LOAD` program headers. Do not conflate the two implementations; their behavior differs for `PT_FILLSEGMENTS`.

**Evidence boundary and decision**

- Two independent, immutable Phoenix/NPU1 AIE2 ELF32 ET_EXEC fixtures are now byte-inspected and structurally compared.
- Their repeated section and program-header inventories strengthen the requirement that ZERO preserve these vendor records losslessly and treat them as opaque.
- This does **not** decode any TCT/Chess metadata payload, establish the full vendor ABI, prove Phoenix firmware or `amdxdna` consumption, or validate CDO/PDI/ctrlcode.
- Neither host-only test is a physical NPU firmware-acceptance test. No hardware command or inference was run.

Sources:
- IREE AMD-AIE fixture: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/aie_runtime/test/pi.elf
- IREE host test and NPU1 device configuration: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/aie_runtime/test/utest.cc
- IREE host test fixture description: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/aie_runtime/test/CMakeLists.txt
- Original MLIR-AIE fixture: https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts_elfs/core_0_2.elf

**Next step:** run ZERO's existing `zero-aie-elf` inspector against the second fixture locally, compare all 13 section headers and 8 program headers against the raw-byte inventory above, then retain the two files as external pinned fixtures (do not copy third-party binaries into ZERO without a separate licence/provenance decision). Further research should focus on the firmware/driver consumer and CDO/PDI/TXN payload schemas, not searching for another per-core ELF.


### 10.11 Exact IREE-pinned aie-rt loader for the second fixture — 2026-12-02

The second fixture's loader dependency is now pinned rather than inferred from the generic `XAie_LoadElf` symbol.

**Submodule provenance**

- Parent repository: `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- Parent `.gitmodules` declares `third_party/aie-rt` as the Xilinx aie-rt dependency.
- The parent commit's Git tree records the submodule gitlink at `third_party/aie-rt` as commit `a6196ebd905ceaf92cabc2e594017fa11b9e4323`.
- Loader source: `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/core/xaie_elfloader.c`, blob SHA `f680dfe48a999aa2853a33bfc9ad7d091696c638`.
- Loader header: `driver/src/core/xaie_elfloader.h`, blob SHA `b8d7f39510fb8a078b1629f0dd0f8a0bdd71c0be`.

**Observed loader behavior**

The pinned `_XAie_LoadElfFromMem` iterates `e_phnum` program headers. Its only program-header dispatch branch is:

- If `p_type == PT_LOAD`, it selects the segment bytes at `p_offset` and passes the record to `_XAie_WriteProgramSection`.
- There is no `else` branch that processes the other program-header types. All non-`PT_LOAD` entries are ignored by this iteration.
- This revision does not define or handle the `PT_FILLSEGMENTS = 0x70123463` extension found in the separately pinned aie-codegen loader implementation.

The public `XAie_LoadElf` entry point calls `XAie_LoadElfPartial`, which reads the ELF file and passes the complete buffer into `_XAie_LoadElfFromMem`. The IREE host test's `XAie_LoadElf(&deviceModel.devInst, tile02, elfPath.c_str(), false)` call therefore reaches this exact loader path in the IREE dependency graph.

For the second `pi.elf` fixture, the two `PT_LOAD` records are processed by this loader. Its six processor-specific records (`0x70123457`, `0x70123456`, `0x70123458`, `0x70123459`, `0x70123461`, `0x70123466`) do not enter the only handled branch and are not written to tile program/data memory by this implementation. The loader walks program headers; it does not separately decode the corresponding vendor section payloads.

**Comparison of the two pinned host-loader implementations**

| Consumer implementation | Exact source pin | Program-header behavior |
|---|---|---|
| aie-codegen loader used by pinned MLIR-AIE | `Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf` | Handles `PT_LOAD` and `PT_FILLSEGMENTS=0x70123463`; generic skip for other types |
| aie-rt loader pinned by IREE AMD-AIE | `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323` | Handles `PT_LOAD` only; other program-header types are not processed |

This independent consumer trace corroborates that the six custom program-header entries in both Phoenix fixtures are metadata records rather than tile-memory load segments for these two host-side XAie loader implementations. It still does not establish that all metadata is globally unused: the IREE linker script deliberately retains output sections for several TCT/Chess metadata names, and another compiler, host tool, packaging step or firmware component may consume them outside this ELF-to-tile-memory loader loop.

**Evidence boundary**

- The second fixture's IREE host test and exact aie-rt submodule revision are both pinned.
- The loader's `PT_LOAD`-only dispatch is source-inspected, not inferred from output.
- The result is specific to this aie-rt revision and this host-side loader.
- Phoenix NPU firmware, Linux `amdxdna`, firmware 1.5.2.380 and any other metadata consumers remain unproven.
- No NPU hardware execution or firmware acceptance test was run.

Sources:
- IREE parent submodule declaration: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/.gitmodules
- IREE pinned aie-rt gitlink: https://github.com/nod-ai/iree-amd-aie/tree/fddfec1be6ceefbdb890079d957947dfa1fe0848/third_party/aie-rt
- Exact pinned aie-rt loader: https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/core/xaie_elfloader.c
- Exact pinned loader header: https://github.com/Xilinx/aie-rt/blob/a6196ebd905ceaf92cabc2e594017fa11b9e4323/driver/src/core/xaie_elfloader.h
- IREE test call site: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/aie_runtime/test/utest.cc

**Updated decision:** preserve all six vendor program-header records and all vendor section payloads in ZERO's parser. The two host-side loader traces establish a bounded non-load role for the custom program-header entries in those implementations; they do not justify dropping the associated sections or claiming firmware-level semantics.


### 10.12 Owner-local ZERO inspector verification of both pinned ELF fixtures — 2026-12-02

The owner supplied terminal output after pulling the latest documentation and downloading the second pinned fixture.

**Second fixture identity check**
- `stat -c '%s bytes' ~/Downloads/zero-npu-lab/pi.elf`: `8436 bytes`.
- `git hash-object ~/Downloads/zero-npu-lab/pi.elf`: `58cd3d10e964f8bc29b0602c50fa01a6932b7652`, matching the pinned IREE Git blob.

**ZERO inspector results**
- `core_0_2.elf`: ELF32 little-endian, ET_EXEC, EM_AIE `0x0108`, AIE2 flags `0x00000002`, 8 program headers, 13 sections, 38 symbol entries; `Structural ELF32/AIE2 checks: PASS`.
- `pi.elf`: same ELF class/encoding/type/machine/architecture identity, 8 program headers, 13 sections and 42 symbol entries; `Structural ELF32/AIE2 checks: PASS`.
- The second fixture's program-header offsets/types/sizes and all section names/types shown by ZERO agree with the independently decoded inventory in section 10.10. Vendor types remain preserved as numeric opaque values; the parser does not assign undocumented semantics.

**Interpretation**
- The second pinned IREE ELF is no longer awaiting the local ZERO inspector run. Both real independent fixtures have now passed the existing structural reader.
- This is structural parsing and identity evidence only. Both outputs explicitly state `Firmware-loader acceptance: NOT TESTED`. No firmware load, device command, NPU inference, CDO/PDI/TXN validation or custom vendor payload decoding was performed.
- No third-party binary was copied into the ZERO repository and no ZERO production code changed in this verification.

**Next research direction:** stop searching for another equivalent ELF fixture. Continue with immutable Phoenix CDO/TXN/PDI producers and consumers, exact schema tracing and independent byte fixtures. Keep the six custom program-header records and vendor sections opaque until their producer/consumer formats are established.


### 10.13 Pinned Phoenix TXN opcode and header reference — 2026-12-02

**Authority and immutable pins**
- The Linux `amdxdna` application-binary documentation at kernel commit `693c2e04e3f1d4c59af236e1211b7b8cb165a790` states that the NPU workload uses two distinct binaries: the XDNA array overlay (stream-switch configuration plus compute-tile ELF) and ERT `ctrlcode` (a sequence of `XAie_TxnOpcode` operations). It describes ctrlcode execution by ERT on the microcontroller, but does not fully specify the opcode binary ABI.
- MLIR-AIE commit `04e049f3e6e60fb77b9fe3a759e9315bab105610` contains `include/aie/Runtime/TxnEncoding.h`, blob SHA `81666e46aa78dc983409535a6ba38cb7301bc84f`, SPDX `Apache-2.0 WITH LLVM-exception`. The header says its enum matches the pinned aie-codegen header.
- MLIR-AIE's `third_party/aie-codegen` is pinned at `3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`; `src/common/xaie_txn.h` blob SHA `d4fc29a887576ab3eb9245bd8e4a5e65114d8914`, SPDX `MIT`.

**Opcode namespace**
The two exact pins agree:
| Opcode | Value |
|---|---:|
| WRITE | 0 |
| BLOCKWRITE | 1 |
| BLOCKSET | 2 |
| MASKWRITE | 3 |
| MASKPOLL | 4 |
| NOOP | 5 |
| PREEMPT | 6 |
| MASKPOLL_BUSY | 7 |
| LOADPDI | 8 |
| LOAD_PM_START | 9 |
| CREATE_SCRATCHPAD | 10 |
| UPDATE_STATE_TABLE | 11 |
| UPDATE_REG | 12 |
| UPDATE_SCRATCH | 13 |
| CONFIG_SHIMDMA_BD | 14 |
| CONFIG_SHIMDMA_DMABUF_BD | 15 |
| TCT (custom-op base) | 128 |
| DDR_PATCH | 129 |
| READ_REGS | 130 |
| RECORD_TIMER | 131 |
| MERGE_SYNC | 132 |
| CUSTOM_OP_NEXT | 133 |
| LOAD_PM_END_INTERNAL | 200 |
| CUSTOM_OP_MAX | 255 |

**Phoenix TXN header derivation**
The pinned standalone encoding header defines defaults major 0, minor 1, devGen 3 (commented as Phoenix/Hawk Point), numRows 6, numCols 5, and numMemTileRows 1. It emits four little-endian 32-bit words:
1. `(numRows << 24) | (devGen << 16) | (minor << 8) | major`
2. `(numMemTileRows << 8) | numCols`
3. operation count
4. total transaction byte length

Under those exact defaults, word 0 is `0x06030100` and word 1 is `0x00000105`. This is a derivation from a compiler-side reference, not a byte-observed Phoenix ctrlcode sample and not proof of firmware acceptance.

**Source-derived record layouts**
The same header provides builders/layout comments for a subset:
- WRITE32: 6 32-bit words (24 bytes): opcode, reserved, address, register-offset extension, value, record size.
- MASKWRITE32 / MASKPOLL32: 7 words (28 bytes).
- TCT sync: 4 words (16 bytes).
- BLOCKWRITE: 4-word header plus variable 32-bit payload, with record byte size in the header.
- DDR_PATCH: 12 words (48 bytes), custom payload.
- LOADPDI: 4 words (16 bytes).
- PREEMPT: a single word.
These are implementation-specific source layouts. The generic `XAie_TxnCmd` structure is not the serialized record schema; serialized structures in the pinned header and encoder must be used instead.

**Independent narrow consumer**
IREE AMD-AIE's pinned `AMDAIEConvertDeviceToControlPackets.cpp` at parent commit `fddfec1be6ceefbdb890079d957947dfa1fe0848` (blob SHA `a678710ce386e1847aa16a9640e284ee24961143`) obtains an aie-rt transaction and then converts only WRITE, BLOCKWRITE and MASKWRITE records into its selected control-packet form; the default branch rejects other opcodes. This proves only what that specific pass supports. It is not an exhaustive firmware TXN parser and must not be used to claim other opcodes are invalid to firmware.

**Open questions before ZERO parser implementation**
- Confirm the complete framing/size contract and whether operation sizes are byte counts, alignment rules and termination invariants for each opcode family.
- Confirm how the 3-byte tile coordinate prefix in `XAie_OpHdr` interacts with op-specific structures, and distinguish that from optimized format variants.
- Establish which opcodes/records occur in Phoenix `npu1` overlays and ctrlcode for the runtime/firmware generation actually targeted by ZERO.
- Locate at least one independently pinned Phoenix ctrlcode byte fixture and compare its header/opcode framing against the exact producer and consumer source pins.
- Establish the endianness and any host ABI/packing assumptions without relying solely on native C struct casts.
- Verify PDI IDs/addresses, overlay references, and LOADPDI semantics with version-specific evidence.

**Decision:** record the stable enum and source-derived header/record examples, but do not implement a writer or declare the TXN stream grammar complete. The next useful step is finding a Phoenix-produced TXN/ctrlcode fixture and tracing its exact consumer version. Retain all unknown opcodes/records as opaque when they are safely framed. No production code change, hardware command or inference is implied.



### 10.14 Pinned host loader constraints and IREE .pdir container boundary — 2026-12-02

**Pinned aie-rt loader source**
- Parent: IREE AMD-AIE fddfec1be6ceefbdb890079d957947dfa1fe0848.
- Submodule: Xilinx aie-rt a6196ebd905ceaf92cabc2e594017fa11b9e4323.
- Source: driver/src/core/xaie_elfloader.c, blob SHA f680dfe48a999aa2853a33bfc9ad7d091696c638.
- The public XAie_LoadElf calls XAie_LoadElfPartial, reads the file into memory and reaches _XAie_LoadElfFromMem.
- The loader's program-header loop calculates the header pointer from ElfMem + sizeof(*Ehdr) + phnum * sizeof(*Phdr). It does not consult e_phoff or e_phentsize in this loop. It dispatches only PT_LOAD to _XAie_WriteProgramSection; all other p_types are skipped by this implementation.
- Both Phoenix fixtures use e_phoff = 0x34, matching the ELF32 header size, and 32-byte program header entries. They therefore match this particular loader assumption. This is not a general ELF requirement and must not constrain ZERO's generic parser. The loader itself is a legacy host-side library implementation and is not the Phoenix firmware.

**IREE .pdir FlatBuffer schema**
- Parent: IREE AMD-AIE fddfec1be6ceefbdb890079d957947dfa1fe0848.
- Path: runtime/src/iree-amd-aie/schemas/pdi_executable_def.fbs, blob SHA 6d6b787c0914ba19ffe8c9395d9f72b72672c097, SPDX Apache-2.0 WITH LLVM-exception.
- The schema declares FlatBuffer identifier PDIR, file extension .pdir, and ExecutableDef.
- It stores entry point names, PDI strings and indices, LX6 assembly-instruction runlists, device reconfiguration control-packet runlists, and patch runlists.
- The schema comments define each patch as a flat triple (offset, arg_idx, arg_plus); the AMD XDNA HAL writes a 48-bit shim-DMA address derived from the selected argument, offset and aperture. The comments state that transaction-format knowledge remains in the compiler and the HAL does not parse the instruction stream.
- Consequently, .pdir is an IREE runtime container. It is not interchangeable with raw PDI, raw ERT ctrlcode/TXN, an XDNA overlay CDO, or an AIE tile ELF.

**Golden artifact search status**
A separate Phoenix npu1 compile-only log in public repository midhatn/phoenix-npu-pqc@54db01cd4d9b7eef1673ae2cc9040942f172f408 records CDO and PDI file paths, sizes and SHA-256 hashes. The corresponding generated binary files are absent from that pinned Git tree. The evidence log is not substituted for a downloadable byte fixture, and its own project README claims are not treated as validation. A public manifest is only identity metadata; it is not the artifact itself.

**ZERO implementation decision**
Keep the following as separate artifact types with independent provenance and parsers: tile ELF, XDNA array-overlay CDO, raw ERT ctrlcode/TXN, PDI, XCLBIN and IREE .pdir. Continue source tracing and byte-fixture search. No parser/writer is implemented from header definitions alone. Unknown metadata remains opaque. No hardware command, firmware loading or NPU dispatch was attempted.




### 10.15 IREE pinned NPU1 overlay packaging path and no-artifact result — 2026-12-02

**Pinned IREE compiler source**
- Commit: `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- File: `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`.
- Blob SHA: `5bea25e0ec8562d100e190c603784ed822dd41b6`.
- The target selector maps NPU version `npu1` to `target_aie_ml` and architecture version `20`; `npu4` maps to `target_aie2p` and architecture version `21`.

**Overlay component order**
In normal (non-control-packet) mode, the generated BIF lists:
1. `aie_cdo_elfs.bin`
2. `aie_cdo_init.bin`
3. `aie_cdo_switches.bin`
4. `aie_cdo_enable.bin`

The source explicitly describes this order as critical. In control-packet mode, the generated BIF includes only `aie_cdo_switches.bin`; the comment says the other binaries are skipped because configuration is carried through control packets. The compiler's `generateControlPackets` path separately emits the control-packet instruction and sequence outputs. The same NPU1 target pipeline subsequently generates PDI and XCLBIN outputs.

These are compiler packaging observations at the pinned revision. They do not establish the exact internal record schemas of CDO or PDI and are not a general promise that all firmware versions consume identical files.

**Downloadable golden-artifact search**
- Public repository `midhatn/phoenix-npu-pqc@54db01cd4d9b7eef1673ae2cc9040942f172f408`: release entries have no attached assets; selected Actions runs 46366574658, 45124121726, 43816536420, 42572693108, 40279323457 and 34012707263 have zero downloadable workflow artifacts. The compile-only log records output sizes/hashes but not binary bytes.
- IREE AMD-AIE tree at `fddfec1be6ceefbdb890079d957947dfa1fe0848`: the only raw .pdi/.pdir/.cdo/.bin/.txn/.elf match in its test tree is the already inspected 8,436-byte `pi.elf`; no raw CDO, PDI or ctrlcode fixture appears in that pinned tree.

**Decision / next action**
Treat output packaging order and mode separation as established compiler-source facts, but keep CDO, PDI and transaction byte schemas open. The next useful input is an immutable public or owner-supplied Phoenix/NPU1 raw artifact (with hash and compiler/target provenance). No ZERO code change, third-party binary addition, hardware command or inference was made.




### 10.16 Byte-available Phoenix NPU1 instruction-stream candidate — 2026-12-02

A stronger fixture lead was found in the public repository `MirakSalama/phoenix-xdna1-runtime`.

**Immutable identity**
- Repository commit: `bf71e2bf237920f4c17167c4478fbb56c73f65f7`, message `Release Phoenix XDNA 1 0.5.0`.
- Path: `runtime/programs/bonsai-q1-3072x5120.bin`.
- Size: 4,208 bytes.
- Git blob SHA-1: `7226dcb19fd67b723780a17b7acb6d1730d3872f`.
- Adjacent `runtime/programs/source/provenance.json` blob: `9c0b1d8ded337a43baefd63ffb14e7ae7120491b`; recorded binary SHA-256: `86408450a3c80307a73a690f89a048eeab20761e7e6217df6f0839d4edfc1925`.
- v0.5.0 release asset ZIP: 253,069 bytes, release SHA-256 `9aa3af6a78e7684db4ee6bd36d94e126e1cfa6323bcb22fe1f1d4702a3cc6b31`.

**Producer evidence**
The pinned `runtime/programs/source/bonsai_q1.py` (blob `644381ce7939cf16dc6cd59d1e7e8def57113709`) imports `NPU1`, selects `iron.set_current_device(NPU1())`, compiles the resolved IRON program and copies the returned `instructions` file to the named `.bin`. The provenance records variant `paired16`, 16 cores, device `NPU1 (XDNA 1, Ryzen 5 8645HS)`, shape 3072x5120, MLIR-AIE 1.4.3 and LLVM AIE `22.0.0.2026090701+3e93bf7b`.

**Consumer evidence**
The pinned runtime source reads the 4,208-byte file, rejects non-four-byte-aligned lengths, writes it into an XRT buffer object, syncs the buffer to device and passes both buffer and length as kernel arguments. The repository's hardware target check accepts device names containing Phoenix or Hawk. This is stronger producer/consumer provenance than the previously discovered hash-only compile log.

**Classification is deliberately conservative**
The source calls the file an IRON compiler-returned `instructions` artifact. It does not explicitly identify this standalone file as a raw generic `XAie_TxnOpcode` stream or define a universal ctrlcode ABI. Record it as a byte-available Phoenix NPU1 instruction-stream candidate. Do not silently rename it to ctrlcode or assume it contains only standard transaction records. It may be a kernel-specific instruction buffer with a producer/consumer contract narrower than the general AMD ctrlcode format.

**What is and is not verified**
- Verified from immutable Git metadata: the binary object exists at the pinned commit, size 4,208 bytes, Git blob SHA-1 as above.
- Verified from the producer's adjacent provenance manifest: expected SHA-256 as above.
- Verified from source: NPU1 target selection, compile output naming, and XRT buffer/argument consumption.
- Not yet verified by ZERO: downloaded bytes, SHA-256 recomputation, byte order/word inspection, record framing, comparison against the pinned TXN header, or actual firmware acceptance.
- Third-party README claims about successful hardware execution and timings are not independently reproduced and are not treated as ZERO test results.

**Next action:** download the file to `~/Downloads/zero-npu-lab/bonsai-q1-3072x5120.bin`, verify the recorded SHA-256, then inspect it offline only. No NPU hardware command is needed or authorized for this check.


### 10.15 Owner byte inspection of the pinned Phoenix NPU1 instruction stream — 2026-12-02

The owner downloaded the exact binary identified in section 10.14 and supplied its local integrity and initial byte inspection output.

**Artifact identity**
- Repository: `MirakSalama/phoenix-xdna1-runtime`
- Immutable source commit: `bf71e2bf237920f4c17167c4478fbb56c73f65f7`
- Path: `runtime/programs/bonsai-q1-3072x5120.bin`
- Size: 4,208 bytes
- SHA-256: `86408450a3c80307a73a690f89a048eeab20761e7e6217df6f0839d4edfc1925`
- Git blob SHA-1: `7226dcb19fd67b723780a17b7acb6d1730d3872f`
- Both hashes and the size match the immutable upstream artifact/provenance exactly.
- `file(1)` heuristically labels it as Targa image data. This is a magic/signature heuristic only; it does not override the source provenance or the structured word-level evidence below.

**Byte-observed header**

The first four little-endian 32-bit words are:
```text
0x06030100
0x00000104
0x00000070
0x00001070
```

They decode exactly according to the pinned MLIR-AIE `TxnEncoding.h` four-word header builder:
- word 0: 6 rows, device generation 3 (Phoenix/Hawk Point), minor 1, major 0;
- word 1: 1 memory-tile row and 4 columns;
- word 2: 112 operations;
- word 3: 4,208 total bytes.

The operation count and total byte length agree with the file's independently checked size. The first word matches the pinned Phoenix generation/version encoding. The second word is **four columns**, not the five-column default in `TxnDeviceInfo`; the source explicitly allows target-model values to override defaults. Interpret this as the encoded target/partition geometry of this artifact, not proof of the complete physical NPU topology.

**First two byte-observed operations**

The bytes at offsets `0x10` and `0x40` match two record builders in the same pinned `TxnEncoding.h`:

| File offset | Opcode word | Source opcode | Record size | Byte-level observation |
|---:|---:|---|---:|---|
| `0x10` | `0x00000001` | BLOCKWRITE | `0x30` = 48 bytes | word 1 is zero tile-coordinate pair; word 2 is address `0x0001d000`; word 3 is 48-byte record size; 8 payload words follow the 4-word header |
| `0x40` | `0x00000081` | DDR_PATCH | `0x30` = 48 bytes | word 1 is 48-byte custom-op size; 12-word record matches the source builder's fixed DDR_PATCH extent |

The first BLOCKWRITE occupies `[0x10, 0x40)`; the following DDR_PATCH begins exactly at `0x40`. These opcode values, size fields and first-record fields agree with the pinned standalone encoder's explicit append routines. This is materially stronger than header-only matching: the downloaded bytes contain actual records matching the source-derived encoding.

**Evidence boundary**
- The full file identity and four-word header are owner-verified.
- The first BLOCKWRITE and DDR_PATCH records are directly inspectable from the supplied 128-byte dump and match the pinned source builders.
- The remaining 110 operations have **not** yet been walked and validated by a parser. Do not report the complete stream as fully parsed or all record boundaries as verified.
- The artifact's producer path returns compiler-generated `instructions` bytes from an IRON `NPU1()` program; the pinned runtime consumer passes the byte buffer and its length to XRT. This supports classifying it as a real NPU1 compiler-produced instruction stream and now as a **byte-confirmed Phoenix/AIE2 TXN-format fixture candidate**. The repository does not independently call it generic ERT ctrlcode, and the exact firmware acceptance contract remains unproven.
- No binary was copied into ZERO, no production code changed in this owner verification, and no NPU BO/HWCTX/EXEC_CMD, firmware load, dispatch or inference was performed.

**Decision update:** promote this artifact from an uninspected instruction-stream candidate to a byte-confirmed TXN-format fixture candidate for offline research. Do not call it a complete firmware-accepted ctrlcode golden fixture. The next offline step is a bounded Rust-only read-only walker for the observed, source-backed record encodings, with unknown opcodes failing closed and tests against owner-supplied complete bytes. Before implementing broader framing, obtain the full record walk or complete binary bytes and reconcile every operation boundary against the pinned producer/consumer. Keep hardware submission blocked.

Sources:
- Immutable artifact: https://github.com/MirakSalama/phoenix-xdna1-runtime/blob/bf71e2bf237920f4c17167c4478fbb56c73f65f7/runtime/programs/bonsai-q1-3072x5120.bin
- Pinned encoder: https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/include/aie/Runtime/TxnEncoding.h
- Pinned matching opcode/structure definitions: https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/common/xaie_txn.h
- Producer and runtime consumer provenance: https://github.com/MirakSalama/phoenix-xdna1-runtime/tree/bf71e2bf237920f4c17167c4478fbb56c73f65f7/runtime/programs


### 10.17 Owner diagnostic walk of all 112 operations — 2026-12-02

The owner ran a read-only Python diagnostic against the locally downloaded, hash-verified `bonsai-q1-3072x5120.bin`. The diagnostic decoded little-endian 32-bit words, used the pinned source-derived framing rules for the five observed opcodes, bounded every record against the file, and advanced once per declared operation.

**Observed result**
- Header operation count: 112.
- Header total byte count: 4,208.
- Opcode histogram: WRITE (0): 32; BLOCKWRITE (1): 32; MASKWRITE (3): 8; TCT (128 / `0x80`): 8; DDR_PATCH (129 / `0x81`): 32.
- Total records walked: 112 / 112.
- Consumed bytes: 4,208 / 4,208.
- Exact end-of-file boundary: true.
- No unknown opcode, truncation, invalid BLOCKWRITE size, fixed-record size mismatch, or out-of-bounds record was reported by the diagnostic.

**Framing rules exercised**
- WRITE: 6 words, operation-size field at word 5.
- BLOCKWRITE: 4-word header plus payload; total byte size from word 3, at least 16 and divisible by 4.
- MASKWRITE: 7 words, operation-size field at word 6.
- TCT: 4 words, operation-size field at word 1.
- DDR_PATCH: 12 words, operation-size field at word 1.

These record extents and size-field positions are directly grounded in the pinned MLIR-AIE `TxnEncoding.h` append routines. The diagnostic's opcode dispatch used the low byte of the first word. The complete opcode words, all reserved fields, tile-coordinate semantics, register addresses, payload contents, DDR patch action/arguments, and firmware-side effects were **not** comprehensively validated by that diagnostic. In particular, the script was a one-off host-side Python inspection, not ZERO production code and not an independent Rust parser.

**Interpretation**
This upgrades the fixture evidence from matching header and two leading records to a **complete source-framed walk of all 112 declared records to the exact file boundary**. The opcode histogram is internally consistent with the declared operation count. It is strong evidence that this compiler-produced NPU1 instruction artifact uses the pinned TXN record encodings for the observed opcode set.

It does not establish that the file is universal ERT ctrlcode, that every field is semantically valid for every firmware revision, or that Phoenix firmware accepted or executed it. The producer/consumer contract remains the pinned third-party project's IRON-to-XRT instruction-buffer path. No ZERO Rust parser, writer, firmware loader, BO/HWCTX/EXEC_CMD, dispatch or inference was exercised.

**Next implementation boundary**
A Rust-only read-only decoder may now be designed for this explicitly supported subset (WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH), with:
- strict bounds/overflow checks and exact header size/count validation;
- exact opcode-word and reserved-field checks where pinned source semantics justify them;
- explicit per-opcode parsed records, with BLOCKWRITE payload retained as opaque bytes;
- fail-closed behavior for every unsupported opcode, TXN version or ambiguous field;
- synthetic unit tests labelled as synthetic, plus a real-fixture test when the owner supplies the binary bytes to the local build environment.

Do not add unverified opcodes or infer firmware acceptance. Keep hardware submission blocked.

Sources:
- Pinned standalone encoder: https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/include/aie/Runtime/TxnEncoding.h
- Pinned matching XAie opcode definitions: https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/common/xaie_txn.h
- Byte fixture: https://github.com/MirakSalama/phoenix-xdna1-runtime/blob/bf71e2bf237920f4c17167c4478fbb56c73f65f7/runtime/programs/bonsai-q1-3072x5120.bin


### 10.18 Bounded Rust TXN v0.1 reader implemented — 2026-12-02

ZERO now has a separate dependency-free crate, `crates/zero-aie-txn`, for offline parsing of the explicitly source-backed subset observed in the pinned Phoenix NPU1 instruction fixture.

**Supported record subset**
- WRITE (opcode 0): fixed 24-byte record; source-grounded reserved words and size field checked.
- BLOCKWRITE (opcode 1): 16-byte header plus bounded payload; total record size must be at least 16 bytes and divisible by four. Tile-coordinate word, address and payload bytes are retained without assigning undocumented semantics.
- MASKWRITE (opcode 3): fixed 28-byte record; source-grounded reserved words and size field checked.
- TCT (opcode 128): fixed 16-byte record; packed coordinate/route words are retained raw. The source-defined low byte of the route word is checked as zero; no tile-route semantic decoder is claimed.
- DDR_PATCH (opcode 129): fixed 48-byte record; source-grounded reserved words and size field checked. Action, register address, argument index and 64-bit argument-plus value are retained; no firmware-side effect is inferred.

**Stream checks**
- Requires TXN major 0, minor 1 and device generation 3.
- Checks header geometry encoding, exact declared total byte length and operation count against the minimum possible record extent.
- Uses checked record bounds, validates fixed record sizes, rejects unknown or non-exact opcode words, and requires the final cursor to equal end-of-file.
- BLOCKWRITE payloads are borrowed opaque bytes; no rewriting or normalization occurs.
- A small Rust example prints target/header information and opcode counts: `cargo run -p zero-aie-txn --example inspect-txn -- <txn-file>`.

**Tests and evidence status**
- Ten synthetic unit tests cover all five supported record layouts, opaque BLOCKWRITE payload preservation, unsupported opcode/version rejection, header-size/count mismatch, fixed-size mismatch, source-grounded reserved fields, truncated BLOCKWRITE payloads, invalid BLOCKWRITE lengths and TCT reserved-byte handling.
- These are synthetic parser tests, not a substitute for the owner-supplied 4,208-byte artifact. The binary is deliberately not checked into ZERO.
- **Owner fixture validation 2026-12-02:** the Rust example accepted the hash-verified 4,208-byte fixture, walked all 112 operations, and ended at exactly 4,208/4,208 bytes. Histogram: WRITE 32, BLOCKWRITE 32, MASKWRITE 8, TCT 8, DDR_PATCH 32. Workspace tests passed 32/32 (14 ELF, 10 TXN, 4 contract, 4 probe); Clippy, Rust-only policy and shell syntax checks passed. The initial `cargo fmt --all -- --check` found style differences, which were corrected. Owner rerun on 2026-12-02 passed `cargo fmt --all -- --check`; the renamed `inspect-txn` example also passed against the real fixture. GitHub combined status returned no status checks for commit `668119e03159f9f3e792a5ee30c10fba0814c504`; CI remains unconfirmed.
- This parser is not a general ERT ctrlcode reader, a TXN writer, a firmware validator or proof of Phoenix firmware acceptance. It does not submit any command, create BO/HWCTX, load firmware or invoke the NPU.

**Verification closure:** owner reran `cargo fmt --all -- --check` and `cargo run -p zero-aie-txn --example inspect-txn -- ~/Downloads/zero-npu-lab/bonsai-q1-3072x5120.bin`; both passed. The example reported 112 operations, exact 4,208/4,208-byte consumption, and the histogram above. Workspace tests (32/32), Clippy, Rust-only policy and shell syntax had already passed in the owner's preceding run. This closes the read-only TXN v0.1 parser stage; semantic validation and firmware acceptance remain untested.


### 10.19 Owner final TXN parser verification — 2026-12-02

The owner pulled commit `668119e03159f9f3e792a5ee30c10fba0814c504` into the CachyOS checkout and reran the two outstanding checks:

- `cargo fmt --all -- --check`: PASS.
- `cargo run -p zero-aie-txn --example inspect-txn -- ~/Downloads/zero-npu-lab/bonsai-q1-3072x5120.bin`: PASS.
- Real fixture: 4,208 bytes; devGen 3; six encoded rows; four encoded columns; one memory-tile row; TXN 0.1; 112 operations; exact consumption 4,208/4,208 bytes.
- Histogram: WRITE 32, BLOCKWRITE 32, MASKWRITE 8, TCT 8, DDR_PATCH 32.
- Output explicitly reports `Structural TXN subset checks: PASS` and `Semantic/firmware acceptance: NOT TESTED`.

The earlier owner run passed `cargo test --workspace --locked` (32/32), Clippy with warnings denied, the Rust-only policy script and `bash -n` for all shell scripts. No hardware command, BO/HWCTX creation, firmware load, dispatch or inference was performed. The binary remains outside the ZERO repository. GitHub combined status for the code commit returned an empty status list; CI is unconfirmed.

**Stage decision:** close the bounded, read-only Phoenix TXN v0.1 parser implementation and owner verification. Do not describe it as a generic ctrlcode implementation or firmware-accepted artifact. Next artifact-format work returns to the unresolved overlay path: trace and classify the raw CDO/PDI/container boundary from pinned NPU1 producer and kernel-consumer sources, and seek immutable byte fixtures before writing any parser. No hardware testing is required for this research.


### 10.20 Pinned CachyOS kernel PDI-consumer trace — 2026-12-02

A read-only source trace was added for the current CachyOS kernel source tag `CachyOS/linux@cachyos-6.18.66-1`. This narrows the direct-kernel boundary for the overlay/PDI investigation; it does not define the PDI byte format.

**Pinned source files and blob identities**
- `include/uapi/drm/amdxdna_accel.h`, blob `a1fb9785db777155210eadee618ce07cbf75c645`.
- `drivers/accel/amdxdna/amdxdna_ctx.c`, blob `feac65f2cab766ae7449b5272b74602d563a9e63`.
- `drivers/accel/amdxdna/aie2_ctx.c`, blob `fb411887b64701b73d22319085d5b2cff0316f43`.
- `drivers/accel/amdxdna/aie2_message.c`, blob `9b3a0706a786cf58c1ddea9a437180f7aef6d5d8`.

**UAPI CU configuration contract**
- `struct amdxdna_cu_config` contains a `cu_bo` GEM handle, `cu_func`, and three zero-required padding bytes.
- `struct amdxdna_hwctx_param_config_cu` contains a 16-bit `num_cus`, three 16-bit zero-required padding values, and a counted array of CU entries.
- `DRM_AMDXDNA_HWCTX_CONFIG_CU` is passed through `DRM_IOCTL_AMDXDNA_CONFIG_HWCTX`; the UAPI comment caps the pointer-backed parameter buffer at 4 KiB.
- The generic ioctl copies the parameter structure from userspace, and the AIE2 path checks padding, nonzero CU count, counted-structure extent, and initial context state before retaining the config.

**PDI consumer boundary in the AIE2 driver**
- `aie2_config_cu()` resolves each `cu_bo` GEM handle and requires its object type to be `AMDXDNA_BO_DEV`.
- It takes the BO's device address, shifts it by the device's `dev_mem_buf_shift`, packs that address into `AIE2_MSG_CFG_CU_PDI_ADDR`, packs the CU function, and sends a firmware mailbox message with opcode `MSG_OP_CONFIG_CU`.
- The inspected path does not parse, inspect, validate, or transform PDI bytes in host kernel code. The PDI content is opaque at this boundary; firmware receives a device address through the configuration message.
- The context becomes READY only after the firmware configuration request succeeds. This is an actual hardware configuration path, not a safe test operation; ZERO did not invoke it.

**What this establishes / does not establish**
- Establishes the direct `amdxdna` CU-config interface shape and that the kernel treats the CU BO payload as opaque PDI data at this layer.
- Does not establish PDI header/section grammar, authentication/signature rules, payload length constraints, alignment, required contents, version compatibility, firmware parsing behavior, or whether the selected firmware accepts any particular PDI.
- Does not imply that raw CDO files can be passed directly as the CU BO. Compiler packaging evidence still distinguishes CDO intermediate blobs from the final PDI/package representation.
- Does not prove that a standalone PDI is sufficient: the CU configuration also associates a CU function, and runtime command/instruction buffers are a separate contract.

**Artifact research decision**
Keep the overlay/PDI parser blocked. The next source task is to trace the pinned NPU1 compiler's exact BIF/Bootgen inputs and final PDI output provenance, then seek a downloadable PDI plus its corresponding BIF/partition metadata and hashes. Only after the producer and consumer agree on a byte-level contract should ZERO define a PDI inspection crate. CDO intermediates, final PDI, tile ELF, TXN instructions and IREE `.pdir` remain distinct types. No hardware command, BO allocation, context creation, firmware load or NPU dispatch was performed.

Sources:
- https://github.com/CachyOS/linux/blob/cachyos-6.18.66-1/include/uapi/drm/amdxdna_accel.h
- https://github.com/CachyOS/linux/blob/cachyos-6.18.66-1/drivers/accel/amdxdna/amdxdna_ctx.c
- https://github.com/CachyOS/linux/blob/cachyos-6.18.66-1/drivers/accel/amdxdna/aie2_ctx.c
- https://github.com/CachyOS/linux/blob/cachyos-6.18.66-1/drivers/accel/amdxdna/aie2_message.c
- https://xilinx.github.io/mlir-aie/1.4.5/programming_guide/compilation_stages/
- https://docs.amd.com/r/2024.1-English/ug1642-aie-sw-driver-ref/XRT-and-AI-Engine-Driver


### 10.21 NPU1 PDI producer and Bootgen packaging trace — 2026-12-02

This pass traced the pinned NPU1 compiler-side packaging path and checked candidate public repositories for actual Phoenix PDI bytes. It closes the source-tracing portion of the current research task, but does not establish a byte-complete PDI parser contract.

**Pinned IREE NPU1 producer path**
- Source: `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`, `compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp`, blob `5bea25e0ec8562d100e190c603784ed822dd41b6`.
- NPU1 target selection in this file maps `npu1` to `target_aie_ml` and AIE architecture version `20`; NPU4 uses a distinct target path.
- The producer writes `design.bif` with `id_code = 0x14ca8093`, `extended_id_code = 0x01`, image name `aie_image`, image ID `0x1c000000`, and a `type=cdo` group.
- Normal mode lists the CDO inputs in this exact order: `aie_cdo_elfs.bin`, `aie_cdo_init.bin`, `aie_cdo_switches.bin`, `aie_cdo_enable.bin`. The source explicitly warns that order is critical.
- Control-packet mode includes only `aie_cdo_switches.bin`; the producer comments that the other CDO blobs are skipped because reconfiguration is carried as control packets. This is a different packaging mode, not a truncated version of normal mode.
- PDI generation calls the in-process `iree_aie_bootgen_main` entry point with `-arch versal -image design.bif -o design.pdi -w`.
- The generated `aie_partition.json` records a PDI UUID, `file_name: ./design.pdi`, and a CDO group with `name: DPU`, `type: PRIMARY`, `pdi_id: 0x01`, the kernel ID and pre-CDO group `0xC1`. The same producer writes kernel and memory-topology metadata, then invokes `iree-aie-xclbinutil` to package the PDI and metadata into the final XCLBIN.
- Therefore `design.bif` is a Bootgen packaging description, the four CDO files are packaging inputs, `design.pdi` is the resulting Versal PDI, and the XCLBIN is a higher-level container carrying PDI plus AIE partition/kernel/memory metadata. None of these are interchangeable with tile ELF or TXN instruction bytes.

**Independent current MLIR-AIE documentation cross-check**
- Pinned `Xilinx/mlir-aie@d2b60ceda08fbb59adbda606c55d6792d3b1f594` documents `.pdi` as the Bootgen-packed configuration image, alongside per-runtime-sequence instruction binaries and optional XCLBIN output.
- The same docs distinguish the host runtime paths: XRT/HRX consume `final.xclbin + insts.bin`; HSA consumes `main.pdi + insts.bin`. This confirms that PDI is a configuration artifact and that the exact runtime package differs by backend. It does not prove that every backend uses the direct `amdxdna` CU-config ioctl path.
- The `aiecc` driver documents `--get-pdi` as a separate output option. This provides a route to request the raw PDI from a build, but the documented compiler route itself uses the vendor MLIR-AIE/Peano toolchain.

**Bootgen format source and Rust-only constraint**
- Pinned `Xilinx/bootgen@e28e05fa04b270873afb43f98c63f7d1406f6dbc` provides the Versal image-header-table and partition-header definitions: `versal/include/imageheadertable-versal.h` blob `ec50bf60aefb97c03c1bdbe55f5b7cc465709bb8`; `versal/include/partitionheadertable-versal.h` blob `c97814f26d11baea1a9c63814326ee205d158418`.
- The official header defines a 32-word image header table and 16-word image header; the partition header table is 32 words. Fields include offsets/counts, image and partition IDs, section counts, data lengths, load/exec addresses, security attributes, optional authentication/encryption metadata, reserved words and checksums. These definitions show why a fixed-offset single-partition sketch is not a safe generic parser.
- The same Bootgen revision's `cdo-driver/cdo_driver.c` blob `08b1c7bd763780f12af65b3beff91eb69c6df5a4` and `utils/src/cdo-binary.c` blob `94ded60b6d82c09eaa1d6c15454c1fe64ed89ebf` define CDO framing/commands. The CDO command language is separate from the outer Versal PDI container.
- The pinned IREE build's `cmake/iree_aie_rt.cmake` builds Bootgen's C implementation `cdo_driver.c` as a static library; the current MLIR-AIE Bootgen CMake target builds mixed C/C++ sources, OpenSSL and Threads. Those vendor compiler/packager dependencies are not approved in ZERO's Rust-only production chain. They remain source references only; no binary or dependency was imported.

**Public Phoenix fixture search result**
- The pinned `midhatn/phoenix-npu-pqc@54db01cd4d9b7eef1673ae2cc9040942f172f408` tree has 692 entries and contains no `.pdi` or `.xclbin` file. Its GitHub releases have no uploaded binary assets. Some documentation reports PDI sizes, UUIDs and hashes, but those claims are explicitly self-reported/unverified in that repository and do not provide the bytes; they are not accepted as a golden fixture.
- The repository's actual tracked binary inventory includes only a small evidence `.bin`, not the reported PDI/XCLBIN. A hash or byte-count record is not a substitute for a downloadable artifact.
- A separate public Rust project `warpfront/hipfire@c1061ff001f24d0fd42f575525bee5adc14256c9` has a Bootgen PDI builder/parser, but its crate metadata explicitly targets AIE2P / XDNA2 / Strix Halo. It is not a Phoenix/NPU1 implementation and is excluded from ZERO's target evidence. No code was copied.

**Current decision**
- Producer-to-package structure is now source-traced, but the exact PDI bytes and firmware-facing accepted variant remain unverified.
- Do not implement a PDI parser or writer from the AIE2P third-party implementation, a fixed-offset sketch, or hash-only Phoenix claims.
- The remaining prerequisite is an actual Phoenix/NPU1 PDI byte fixture with immutable producer revision, matching BIF, four input CDO artifacts (or equivalent build provenance), partition metadata and SHA-256. If the raw PDI is extracted from an XCLBIN, record both source XCLBIN hash and exact extracted PDI hash.
- The next owner-side test gate is only artifact acquisition and read-only hashing/inspection; no BO, context, CU config, firmware load, command submission or inference is needed or authorized.

Sources:
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/compiler/plugins/target/AMD-AIE/iree-amd-aie/Target/XCLBinGen.cpp
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/cmake/iree_aie_rt.cmake
- https://github.com/Xilinx/mlir-aie/blob/d2b60ceda08fbb59adbda606c55d6792d3b1f594/programming_guide/compilation_stages.md
- https://github.com/Xilinx/mlir-aie/blob/d2b60ceda08fbb59adbda606c55d6792d3b1f594/tools/aiecc/README.md
- https://github.com/Xilinx/bootgen/blob/e28e05fa04b270873afb43f98c63f7d1406f6dbc/versal/include/imageheadertable-versal.h
- https://github.com/Xilinx/bootgen/blob/e28e05fa04b270873afb43f98c63f7d1406f6dbc/versal/include/partitionheadertable-versal.h
- https://github.com/Xilinx/bootgen/blob/e28e05fa04b270873afb43f98c63f7d1406f6dbc/cdo-driver/cdo_driver.c
- https://github.com/Xilinx/bootgen/blob/e28e05fa04b270873afb43f98c63f7d1406f6dbc/utils/src/cdo-binary.c
- https://github.com/midhatn/phoenix-npu-pqc/tree/54db01cd4d9b7eef1673ae2cc9040942f172f408
- https://github.com/warpfront/hipfire/tree/c1061ff001f24d0fd42f575525bee5adc14256c9/crates/peacemaker-npu


**Additional byte-available but wrong-target PDI candidate**
- `joshmorgan1000/xdna-npu@6483d0a80c11fd0bdde10399f3561b22cd8abd78` tracks `kernels/dense_bf16_f32/main.pdi` (70,560 bytes; Git blob SHA-1 `945c93fe213eb3e542044b42ce1fbb2acae248d0`). The repository README and commit message explicitly identify its compiled target as NPU2 / Strix and say the earlier NPU1 target was wrong. It is therefore not a Phoenix/NPU1 fixture and is excluded from target validation.
- A read-only decode of the first 48 little-endian words shows the common Versal Bootgen framing pattern: SMAP words, IHT version `0x00040000`, one image, first image-header word offset `0x24`, one partition, first partition-header word offset `0x34`, ID code `0x14ca8093`, identification string `IDPP`, header-size word `0x00201020`, and AIE image ID `0x1c000000`. This is useful generic container evidence only; it does not identify the CDO payload as Phoenix-compatible or establish the full PDI grammar.
- This candidate may be useful later as an explicitly NPU2-labelled generic Versal-PDI parser fixture if a parser is deliberately scoped to the outer Bootgen container. It must not be presented as a Phoenix acceptance fixture or silently mixed with the NPU1 artifact set.
