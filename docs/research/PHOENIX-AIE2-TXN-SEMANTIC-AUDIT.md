# Phoenix AIE2 TXN semantic audit

Date: 2026-12-03  
Target: AMD Phoenix XDNA1 / AIE2, TXN v0.1  
Status: **source-backed record-layout audit; no firmware replay or NPU execution**

## Pinned sources

- MLIR-AIE compiler and TXN encoder: [`Xilinx/mlir-aie@04e049f3e6e60fb77b9fe3a759e9315bab105610`](https://github.com/Xilinx/mlir-aie/tree/04e049f3e6e60fb77b9fe3a759e9315bab105610)
  - [`include/aie/Runtime/TxnEncoding.h`](https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/include/aie/Runtime/TxnEncoding.h)
  - [`lib/Targets/AIETargetNPU.cpp`](https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/lib/Targets/AIETargetNPU.cpp)
- XAie TXN consumer structures: [`Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`](https://github.com/Xilinx/aie-codegen/tree/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf)
  - [`src/common/xaie_txn.h`](https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/common/xaie_txn.h)
  - [`src/common/xaie_txn.c`](https://github.com/Xilinx/aie-codegen/blob/3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf/src/common/xaie_txn.c)

## Header and opcode boundary

The compiler's `TxnDeviceInfo` declares TXN major 0, minor 1 and device generation 3 for NPU (Phoenix/Hawk). The header carries rows, columns, memory-tile rows, operation count and total byte size. The parser checks the supported version, nonzero geometry, reserved geometry bits, declared total size, operation count and exact stream consumption.

The pinned encoder defines standard opcodes 0–15 and custom opcodes beginning at 128. ZERO currently accepts only WRITE, BLOCKWRITE, MASKWRITE, TCT and DDR_PATCH. Other opcodes remain rejected; this is an intentionally bounded parser subset, not a complete TXN implementation.

## ZERO bounded encoder boundary (2026-12-04)

ZERO now encodes the same five source-backed record types that its parser accepts: WRITE32, BLOCKWRITE, MASKWRITE32, TCT and DDR_PATCH. The writer recomputes header operation count and total byte size, preserves raw standard operation headers, packs the decoded TCT fields, retains opaque BLOCKWRITE payloads, and emits reserved DDR_PATCH words as zero. Its synthetic all-five-record round-trip test is byte-exact.

This does not make the writer a complete XAie TXN compiler: address resolution, descriptor generation, all other standard/custom opcodes, and compiler-side transaction semantics remain outside its scope. See `docs/research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md` for the implementation and CI evidence.

## Record layouts confirmed by producer and consumer

### WRITE32

The XAie `XAie_Write32Hdr` consists of the 4-byte operation header, a 64-bit register offset, a 32-bit value and a 32-bit byte-size field (24 bytes total). The operation header is `Op, Col, Row` plus one alignment byte. The pinned MLIR-AIE static encoder currently writes the low 32-bit address and zero in the upper register-offset word; the XAie ABI field itself is 64-bit. ZERO preserves the full 64-bit field rather than assuming all producers must leave its upper half zero.

### BLOCKWRITE

The source layout is a 16-byte header followed by 32-bit payload words. The header contains the XAie operation header, a packed destination-coordinate word, a 32-bit resolved address and total record size in bytes. The packed coordinate word is `column | (row << 8)`; its upper 16 bits are reserved.

The pinned MLIR-AIE address resolver distinguishes three cases:

1. With a `buffer` symbol, it resolves the address as tile base + tile data-memory offset + buffer address + (address attribute × 4). The address attribute is a 32-bit-word offset into the buffer.
2. Without a buffer, when both `column` and `row` are present, the address is `tile_base(column,row) | (address_attribute & 0x000fffff)`. The attribute is a byte offset into that tile's first 1 MiB address window.
3. Without a buffer or both tile attributes, the address attribute is already a full 32-bit absolute array address.

The NPU1 target inherits the AIE2 address-field layout: column shift 25 and row shift 20. Therefore, for Phoenix NPU1, the address tile fields are `(address >> 25) & 0x7f` and `(address >> 20) & 0x1f`; the low 20 bits are the in-tile offset. The compiler's blockwrite encoder separately stores `column | (row << 8)` when both tile attributes are present, and stores zero/zero otherwise.

The pinned `blockwrite_address_patch.mlir` regression test further establishes that an address patch identifies the BD blockwrite by its resolved absolute address, even when the original blockwrite was expressed as a tile-relative offset. The test's tile (1,0) case resolves `0x9000` to `0x02009000` and applies the patch at `0x02009004`. This confirms the patch key is the resolved address, not the un-resolved attribute value.

ZERO retains the packed coordinate word and payload bytes, rejects nonzero reserved upper coordinate bits, and validates that the byte size is at least 16 and divisible by four. The `zero-phoenix-artifact` crate now emits a non-mutating NPU1 address diagnostic for each BLOCKWRITE: dedicated column/row, address-derived column/row, low-20-bit in-tile offset, and a tri-state consistency result (match, mismatch, or ambiguous zero coordinates). It does not reject the artifact on a mismatch.

**It intentionally does not yet reject every address/coordinate disagreement.** The raw TXN record does not preserve whether the producer used the buffer-resolution branch, the explicit tile-relative branch, or a full absolute address. In particular, a zero/zero coordinate word is ambiguous: it can represent an omitted tile pair or tile (0,0), while a buffer-resolved address can carry a nonzero tile base. A safe hard-failure rule needs producer-path provenance or an independently proven rule for the actual artifact path. For records known to come from the explicit tile-relative branch, the dedicated coordinate pair must match the address tile fields.

### MASKWRITE32

The source layout is 28 bytes: operation header, 64-bit register offset, value, mask and byte-size. The parser preserves the full register offset and validates the fixed record size and reserved alignment byte.

### TCT

The producer emits a 16-byte custom record. Word 0 is opcode 128; word 1 is the record byte size. Word 2 packs direction in bits 0–7, row in bits 8–15 and column in bits 16–23. Word 3 packs row-count in bits 8–15, column-count in bits 16–23 and channel in bits 24–31; bits 0–7 are unused by this producer and must be zero.

The pinned `AIE_NpuSyncOp` definition in `include/aie/Dialect/AIEX/IR/AIEX.td` documents the operation as a blocking wait for a task-complete token on the specified column, row, direction and channel, optionally across a column-by-row tile range. It defines direction using `DMAChannelDir`: 0 = S2MM, 1 = MM2S, 2 = ControlMM2S, 3 = TraceS2MM. The dialect-level programming guide states that S2MM BDs issue tokens by default, while MM2S requires `issue_token = true`.

ZERO now decodes the six fields into named values, rejects direction values outside 0..=3, and validates both producer-reserved regions: the upper byte of the coordinate word and the low byte of the route word must be zero. Regression tests cover both reserved-field failures. The whole-run analyzer expands rectangular TCT waits over every covered tile and performs a candidate correlation independently for each tile/channel. It reports token-requesting pushes, missing tiles, and earlier pushes without the token bit separately. It still does not validate tile-specific channel limits, BD-id pool membership, whether the corresponding BD was configured, or firmware token delivery.

### DDR_PATCH

The custom operation has a 48-byte total record: an 8-byte XAie custom header followed by the naturally aligned `patch_op_t`. The pinned XAie definition is:

- `op_base b`: 8 bytes (`type` and `size_in_bytes`)
- `action`: 32-bit value at record word 4
- alignment padding: word 5
- `regaddr`: 64-bit value at words 6–7
- `argidx`: 64-bit value at words 8–9
- `argplus`: 64-bit value at words 10–11

The pinned XAie `patch_op_t` contains an 8-byte `op_base`, a 32-bit action, then naturally aligned 64-bit `regaddr`, `argidx` and `argplus` fields. With the separate 8-byte custom-op header, the serialized record places the nested `op_base` at words 2–3, action at word 4 (byte offset 16), alignment padding at word 5, register address at words 6–7, argument index at words 8–9 and addend at words 10–11. The argument index is emitted from a 32-bit compiler value, although the XAie structure stores it as 64-bit.

**Producer/consumer comment discrepancy:** the pinned MLIR-AIE `txn_append_address_patch` builder emits zero in both word 4 and word 5, but its comment labels word 5 as the action while also noting that the struct places the action at word 4. Since the current producer always emits action zero, its emitted artifacts cannot resolve this discrepancy by observation. ZERO follows the XAie `patch_op_t` C structure layout: action is word 4; word 5 is alignment padding. The nonzero-action regression test is a synthetic structure-layout test, not evidence that the pinned compiler currently emits a nonzero action.

**Parser correction:** the action is word 4 (byte offset 16), not word 5 (byte offset 20). Word 5 is alignment padding and must be zero. ZERO now decodes the action from offset 16 and validates word 5 as reserved. A regression test covers both the synthetic nonzero action field and rejection of nonzero alignment padding.

The producer also documents a runtime-dependent DDR aperture adjustment: some xclbin/insts.bin paths add `0x80000000` for the first five arguments in firmware, while other paths fold the adjustment into `argplus` differently. This is not a universal TXN rule.

**IREE AMD-XDNA runtime-path finding (pinned `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`):**

- The AMD-XDNA HAL serializes an `amdaie-pdi-fb` executable containing PDI bytes and NPU instruction runlists. The runtime reads the PDI and instruction runlist from this FlatBuffer.
- Its normal, non-chain dispatch creates an `ERT_START_CU` command, passes the control-code BO and size, then appends each I/O binding as a buffer argument (including sub-buffer and binding offsets). The normal path does not apply the compiler's host patch table.
- The optional `ERT_CMD_CHAIN` path does apply a compiler-emitted host patch table and adds `0x80000000` to every host buffer address. The source explicitly documents this aperture handling as validated only for NPU4 / AIE2P_STRIX_B0; the chained path is not a Phoenix NPU1 implementation target.
- Therefore ZERO must not copy the NPU4 cmd-chain aperture behavior into Phoenix, and must not apply the XCLBIN/insts.bin `argplus` folding rule blindly to the PDI/ERT_START_CU path. The exact firmware-side argument translation contract for the pinned Phoenix PDI path remains an evidence gap. Keep DDR_PATCH `argplus` opaque until that contract is established from the matching Phoenix firmware/runtime sources and artifact path.

The IREE compiler's host patch table is derived from each TXN stream by matching a DDR_PATCH register address (rounded down to its 16-byte BD base) to the containing earlier BLOCKWRITE payload range. It records triples of (payload byte offset, argument index, low 32-bit addend). This table is metadata for the optional host-patched cmd-chain route; it is not itself proof that Phoenix NPU1 uses host patching.

ZERO now preserves each parsed BLOCKWRITE's record/payload byte offsets and each DDR_PATCH record offset. When a PDIR host patch table is present, `zero-phoenix-artifact` independently derives the expected triples from the TXN stream and checks triple count, payload offset, argument index and addend. It also rejects a DDR_PATCH with no earlier covering BLOCKWRITE and rejects addends wider than the table's u32 field. The report explicitly records whether the optional host patch table was present, so an older PDIR without that field is distinguishable from a present-but-empty table. This is a compiler-artifact consistency check only; it does not apply the table at runtime or imply that Phoenix should use the NPU4 cmd-chain path.

## IREE AMD-XDNA buffer address and cache-visibility findings

Pinned to `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`:

- The normal `ERT_START_CU` dispatch builds each I/O argument from the native BO's device address plus both the HAL buffer's root-relative byte offset and the binding offset. The Linux KMQ layer binds the corresponding BO slice at that offset and places the resulting address in the ERT register map. Do not use a BO base address alone for sub-buffer or nonzero binding offsets.
- The native BO address getter prefers the driver's `xdna_addr` when it is valid; otherwise it falls back to the mapped host virtual address. A Phoenix implementation must use the device-address field appropriate to the actual BO type and ownership state, not assume every mapping pointer is a device address.
- Control-code BOs are copied into a cacheable native BO and explicitly synchronized host-to-device before dispatch.
- The HAL exposes range-based host-to-device flush and device-to-host invalidate operations. Mapping for host access invalidates the requested range; unmapping flushes it. The normal dispatch invalidates each I/O binding after execution.
- In the pinned Linux KMQ shim, BO synchronization normally uses CPU cache-line flushes for SHMEM and CMD BOs. DEV BOs use cache-line flushes before context ownership is attached, and DRM `SYNC_BO` after attachment; `Debug.force_driver_sync` forces the DRM sync ioctl path.

These are IREE runtime implementation facts, not a blanket claim that ZERO's future BO/cache protocol is already correct. The exact ordering and range ownership must be implemented and tested against the pinned Linux v6.18.66 driver ABI. In particular, ZERO must define an explicit host-to-device visibility point for every input BO before `EXEC_CMD`, and a device-to-host visibility point after completion before exposing output bytes.

## Source-pinned AIE2 DMA descriptor layouts

The exact `makeAIE2ShimBdLayout`, `makeAIE2MemTileBdLayout`, and `makeAIE2CoreTileBdLayout` definitions in the pinned MLIR-AIE target model (`lib/Dialect/AIE/IR/AIETargetModel.cpp`, lines 892–984) define three distinct layouts:

- Shim: 8 words; 32-bit buffer length/offset; packet fields in word 2; d0/d1 sizes and strides, burst encoding, cache attributes, d2 stride, iteration and lock/next-BD fields.
- Memtile: 8 words; 17-bit buffer length, 19-bit offset, separate zero-before/after fields, d0/d1/d2 stride and iteration fields, and next/lock fields.
- Core: 6 words; 14-bit buffer length and word-based base offset, packet fields, 13-bit strides, 8-bit d0/d1 sizes, iteration and lock/next-BD fields.

ZERO now provides separate dependency-free Rust decoders for all three exact word layouts. The TCT queue-push correlation attaches the matching decoded descriptor variant to each candidate (shim, memtile, or core), while retaining the original eight-word raw representation for auditability. A wrong descriptor byte count remains distinct from an invalid descriptor decode. These decoders extract encoded fields only: they do not infer tensor shape, prove address validity, check lock ownership, or establish firmware execution.

Pinned source: [AIETargetModel.cpp at 04e049f3e6e60fb77b9fe3a759e9315bab105610](https://github.com/Xilinx/mlir-aie/blob/04e049f3e6e60fb77b9fe3a759e9315bab105610/lib/Dialect/AIE/IR/AIETargetModel.cpp#L892-L984).

## DMA queue-push and TCT synchronization audit

Additional pinned producer sources inspected at the same MLIR-AIE commit:

- `include/aie/Dialect/AIEX/IR/AIEX.td`: `aiex.npu.sync`, `aiex.npu.push_queue`, `aiex.npu.writebd`, and `aiex.npu.dma_memcpy_nd` definitions.
- `lib/Dialect/AIEX/Transforms/AIEDmaToNpu.cpp`: DMA memcpy lowering, queue-push lowering, and DMA wait lowering.
- `lib/Dialect/AIEX/Transforms/AIEDMATasksToNPU.cpp`: DMA-task await verification and lowering.
- `lib/Dialect/AIEX/Utils/BdLowering.cpp`: target-model BD register address calculation and descriptor packing.
- `lib/Dialect/AIE/IR/AIETargetModel.cpp`: AIE2/NPU1 DMA BD and queue-register address layouts.
- `include/aie/Dialect/AIE/IR/AIETargetModel.h`: AIE2 tile BD counts and BD-id mask derivation.
- `include/aie/Dialect/AIEX/Utils/DmaQueueModel.h`: `SyncCover` rectangular tile expansion and per-channel token accounting.
- `lib/Targets/AIETargetNPU.cpp` and `include/aie/Runtime/TxnEncoding.h`: static TXN record emission.

### Producer chain established by source

1. `aiex.npu.dma_memcpy_nd` lowers to a BD configuration, followed by a queue push. S2MM is forced to issue a token for backward compatibility; MM2S only issues one when `issue_token=true`.
2. `aiex.npu.writebd` is the low-level complete-BD programming operation. In the static TXN path, BD configuration is represented by BLOCKWRITE records containing the BD register words. Dynamic/runtime-valued BLOCKWRITE uses a separate EmitC path and is not accepted by the static binary emitter.
3. `aiex.npu.push_queue` lowers to a WRITE32 of the tile/channel/direction queue register. The command word contains the BD id, repeat count and `issue_token` in bit 31. When token issue is requested, the lowering may also program the DMA control register's TCT controller-id field with a MASKWRITE32.
4. `aiex.npu.sync` lowers directly to a TCT record. `dma_wait` resolves its shim allocation to the exact tile, direction and channel and emits a 1x1 TCT wait.
5. The DMA-task lowering rejects an await when its configured task does not issue a token. This is useful compiler-side validation, but the final TXN stream does not retain the original task SSA identity.

### Phoenix NPU1 queue-register address map used by the analyzer

The pinned AIE2 target model derives the queue register as the DMA control register plus four bytes. Shim row 0 uses control-register base `0x1D200`; memtile row(s) use `0xA0600`; core row(s) use `0x1DE00`. Each has channel stride `0x8`; MM2S adds `0x10` on shim/core and `0x30` on memtiles. Therefore the queue-register offsets are:

| Tile bank | Direction | Queue-register offset |
|---|---|---|
| Shim row 0 | S2MM | `0x1D204 + channel * 0x8` |
| Shim row 0 | MM2S | `0x1D214 + channel * 0x8` |
| Memtile row(s) | S2MM | `0xA0604 + channel * 0x8` |
| Memtile row(s) | MM2S | `0xA0634 + channel * 0x8` |
| Core row(s) | S2MM | `0x1DE04 + channel * 0x8` |
| Core row(s) | MM2S | `0x1DE14 + channel * 0x8` |

The tile coordinates are encoded in the NPU1 AIE2 address fields (column shift 25, row shift 20). The pinned compiler's `SyncCover` expands each constant range to the half-open tile rectangle `[column, column + column_num)` × `[row, row + row_num)` and checks token accounting independently for every covered tile/channel. These are queue-register addresses, not the BD register addresses. The pinned AIE2 model currently resolves shim and core BD bases to `0x1D000 + bd_id * 0x20` (its source comment flags the shared base for hardware-team confirmation), and memtile BD bases to `0xA0000 + bd_id * 0x20`.

### ZERO's conservative static analyzer

`zero-phoenix-artifact::analyze_npu1_tct_sync` now scans each parsed instruction run in operation order:

- Recognizes WRITE32 operations at the pinned NPU1 shim, memtile and core S2MM/MM2S queue-register offsets.
- Uses command bit 31 to distinguish queue pushes requesting a completion token from pushes that do not.
- Expands each constant TCT rectangle into its covered tile/channel keys, following the pinned compiler's `SyncCover` half-open range model.
- Matches each covered tile only to an earlier token-requesting queue push with the same tile, direction and channel, consuming one candidate per covered tile and wait.
- Decodes BD-id field width as 4 bits for shim/core (16 BDs) and 6 bits for memtiles (48 BDs); this does not validate channel-pool membership.
- Reports missing tiles and earlier queue pushes without the token bit separately.
- Reports ControlMM2S/TraceS2MM, zero-sized ranges and ranges outside TXN header geometry explicitly.

The inspector prints each candidate tile, queue WRITE operation and decoded BD id. The 2026-12-04 follow-up also correlates each candidate with the latest earlier BLOCKWRITE at the exact tile/BD register address, using the source-pinned descriptor stride and tile-specific descriptor word count. It reports the BLOCKWRITE operation index, payload length and descriptor word count, or a missing/incorrect-size status. This remains a static record association: it does not decode every descriptor field, prove that the BD id belongs to the channel's pool, prove firmware acceptance or token delivery, or exclude tokens from another instruction run or pre-existing device state. A wait with no earlier push in this run is therefore not automatically an invalid executable.

### Recovered compiler-produced Phoenix PDIR evidence (2026-12-04)

The original `amdaie-pdi-fb.fb` member was re-extracted from the preserved `phoenix_matmul.vmfb` archive. The raw PDIR is 45,112 bytes (SHA-256 `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`). The embedded PDI is 43,216 bytes. The selected entry point is `matmul_64x64_64xbf16__dispatch_0_matmul_64_0`.

The compiler-produced instruction run is 1,504 bytes / 376 words and contains 39 operations: 12 WRITE, 12 BLOCKWRITE, 3 TCT and 12 DDR_PATCH. The host patch table is present and all 12 triples validate against the TXN-derived records.

Direct decoding of the actual TXN words establishes three TCT waits, all starting at tile (0,0) and covering a 4-column × 1-row rectangle:

| TCT operation | Direction | Channel | Covered tiles |
|---|---|---:|---|
| 36 | S2MM | 0 | columns 0–3, row 0 |
| 37 | MM2S | 0 | columns 0–3, row 0 |
| 38 | MM2S | 1 | columns 0–3, row 0 |

The 12 earlier queue writes form four pushes for each awaited channel/direction, one per shim column 0–3. All set command bit 31 (`issue_token`). Their BD IDs are respectively 2 for S2MM channel 0, 0 for MM2S channel 0, and 1 for MM2S channel 1. The operation ordering places each tile's corresponding 48-byte BD BLOCKWRITE before its DDR_PATCH and queue push. This is strong static compiler-artifact correlation, not proof that hardware accepted the image or delivered tokens.

The restored artifact was inspected read-only. No BOs, HWCTX objects, firmware commands, or NPU execution were performed.

### TCT queue-push to BLOCKWRITE descriptor association (2026-12-04)

The analyzer now associates each queue-push candidate with the latest earlier BLOCKWRITE whose resolved address equals the candidate tile's descriptor register block:

- Shim row 0: base `0x1D000`, 8 words (32-byte payload).
- Memtile row(s): base `0xA0000`, 8 words (32-byte payload).
- Core row(s): base `0x1D000`, 6 words (24-byte payload).
- All three layouts use a `0x20`-byte BD address stride.

The tile address fields are combined with the tile-kind base and decoded BD id. The search is restricted to operations before the queue WRITE and selects the latest matching BLOCKWRITE, because a descriptor may be reprogrammed. A wrong-sized matching record is reported separately from no matching earlier record. This behavior is source-pinned to MLIR-AIE `04e049f3e6e60fb77b9fe3a759e9315bab105610`, specifically `AIE2TargetModel::getDmaBdAddress`, `makeAIE2ShimBdLayout`, `makeAIE2MemTileBdLayout`, `makeAIE2CoreTileBdLayout` and the shared `DmaBdLayout::numWords` definitions.

The implementation adds synthetic regressions for exact shim address association, wrong tile/BD rejection, wrong payload size, memtile/core descriptor sizes, and ignoring BLOCKWRITEs that occur after the queue push. The PDIR owner report establishes that its 12 BLOCKWRITE records are 48-byte TXN records (8-byte TXN header plus 32-byte descriptor payload) and that the queue writes use BD IDs 2, 0 and 1. GitHub Actions CI #469 passed on `7f7207aa16664f9ae9551f32edd7fc43b6360b85` (134 workspace tests, formatting, Rust-only policy, Clippy and shell syntax). The owner subsequently reran the updated inspector against the preserved PDIR at `14c66f0`: all 12 real-artifact queue pushes matched the exact preceding BLOCKWRITE; each payload was 32 bytes / 8 words; zero missing or invalid configurations. The PDIR SHA-256 remained `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`.

This association does **not** interpret the descriptor payload words, validate per-channel BD pool membership, infer channel ownership from the descriptor, or prove that the device applied the descriptor. Those are separate follow-up checks. No hardware operation is involved.

### AIE2 DMA channel and BD-pool validation (2026-12-04)

The analyzer now checks the queue-push BD id against the pinned AIE2 target model's channel count and BD pool:

- Shim NOC/PL tiles: 2 MM2S and 2 S2MM channels; one BD pool spanning IDs `[0, 16)`.
- Core tiles: 2 MM2S and 2 S2MM channels; one BD pool spanning IDs `[0, 16)`.
- Memtiles: 6 MM2S and 6 S2MM channels; 48 BDs split by channel parity into `[0, 24)` for even channels and `[24, 48)` for odd channels. The AIE2 implementation's pool selector is `channel & 1`, independent of direction.

Source references are pinned to MLIR-AIE `04e049f3e6e60fb77b9fe3a759e9315bab105610`: `AIE2TargetModel::getNumBDs`, `getBdPoolId`, `getBdPoolStartId`, `getNumBDsInPool`; `AIETargetModel::getNumDMAChannels` and `isDmaChannelSupported`; and AIE2 shim/core/memtile switchbox connection counts. The inspector now reports `BD_POOL: valid ids=...` or an explicit unsupported-channel/out-of-pool status.

Regression tests cover shim/core channel limits and 16-entry pools, memtile six-channel limits, even/odd pool ranges and wrong-pool IDs. GitHub Actions CI #478 passed on `d7e126de991836d77c281afc75b99bf042a84eb4`: 137 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. The owner reran the original PDIR and confirmed 12/12 valid shim pools and 12/12 raw eight-word dumps (report `zero-tct-bd-pool-words-validation-20261204-114929.txt`; unchanged PDIR SHA-256). The follow-up retains each matched BLOCKWRITE payload as up to eight little-endian `u32` words and prints those raw words. CI #486 passed on `e48537822bfd31bed85fb4d31319d1a6e33fd203` with 137 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. A source-pinned AIE2 shim field decoder now extracts the exact eight-word layout; it is covered by three real-artifact-derived fixtures plus length and unknown-burst tests. CI #502 passed 143 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. Owner-side `BD_FIELDS` rerun is pending.

This checks static compatibility with the pinned AIE2 target model only. It does not prove firmware accepted the queue push or descriptor, that tokens were delivered, or that the NPU executed the run.

## Current ZERO coverage and remaining gaps

- Structural decoding and bounded record sizes: implemented for the five supported operations.
- PDIR patch-table / TXN DDR_PATCH-to-BLOCKWRITE association: cross-validated when the compiler host patch table is present.
- TXN header and exact stream consumption: implemented.
- DDR_PATCH action/padding field offset: corrected and regression-tested.
- TCT field layout and DMA direction values: source-backed and decoded; candidate correlation to earlier S2MM/MM2S queue pushes is implemented for rectangular tile ranges. Firmware token delivery, raw descriptor field validation and cross-run synchronization remain open. Exact prior BLOCKWRITE address/size association is owner-verified on the real PDIR; static AIE2 channel/BD-pool checks are CI-verified and owner-artifact-verified for all 12 shim candidates; decoded shim fields are implemented but await CI and owner-artifact rerun.
- BLOCKWRITE address resolution and Phoenix NPU1 address-field layout: source-backed; unconditional coordinate/address equality remains intentionally unenforced because the TXN record loses the producer's address-resolution branch.
- DDR_PATCH firmware effects and Phoenix PDI/ERT_START_CU argument-aperture translation: remain open; NPU4 cmd-chain host-patching is explicitly out of scope.
- Full opcode coverage, firmware acceptance, PDI/TXN compatibility and byte-for-byte CDO replay: not established.
- No firmware replay, BO creation, HWCTX creation, CU configuration, `EXEC_CMD` or NPU execution was performed.

The Rust parser remains read-only. Unknown opcodes and unsupported versions fail closed. This audit establishes producer/consumer layout correspondence for the inspected source pins; it is not a claim that the sample instruction stream is safe to execute.
