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

ZERO retains the packed coordinate word and payload bytes, rejects nonzero reserved upper coordinate bits, and validates that the byte size is at least 16 and divisible by four. **It intentionally does not yet reject every address/coordinate disagreement.** The raw TXN record does not preserve whether the producer used the buffer-resolution branch, the explicit tile-relative branch, or a full absolute address. In particular, a zero/zero coordinate word is ambiguous: it can represent an omitted tile pair or tile (0,0), while a buffer-resolved address can carry a nonzero tile base. A safe cross-check needs producer-path provenance or an independently proven rule for the actual artifact path. For records known to come from the explicit tile-relative branch, the dedicated coordinate pair must match the address tile fields.

### MASKWRITE32

The source layout is 28 bytes: operation header, 64-bit register offset, value, mask and byte-size. The parser preserves the full register offset and validates the fixed record size and reserved alignment byte.

### TCT

The producer emits a 16-byte custom record. Word 0 is opcode 128; word 1 is the record byte size. Word 2 packs direction in bits 0–7, row in bits 8–15 and column in bits 16–23. Word 3 packs row-count in bits 8–15, column-count in bits 16–23 and channel in bits 24–31; bits 0–7 are unused by this producer and must be zero.

The pinned `AIE_NpuSyncOp` definition in `include/aie/Dialect/AIEX/IR/AIEX.td` documents the operation as a blocking wait for a task-complete token on the specified column, row, direction and channel, optionally across a column-by-row tile range. It defines direction using `DMAChannelDir`: 0 = S2MM, 1 = MM2S, 2 = ControlMM2S, 3 = TraceS2MM. The dialect-level programming guide states that S2MM BDs issue tokens by default, while MM2S requires `issue_token = true`.

ZERO now decodes the six fields into named values and rejects direction values outside 0..=3. It does not yet validate channel limits for a particular tile class, coordinate/range bounds against a concrete target topology, or whether a matching BD actually emits the awaited token. Those require tile-specific DMA metadata and whole-program synchronization analysis.

### DDR_PATCH

The custom operation has a 48-byte total record: an 8-byte XAie custom header followed by the naturally aligned `patch_op_t`. The pinned XAie definition is:

- `op_base b`: 8 bytes (`type` and `size_in_bytes`)
- `action`: 32-bit value at record word 4
- alignment padding: word 5
- `regaddr`: 64-bit value at words 6–7
- `argidx`: 64-bit value at words 8–9
- `argplus`: 64-bit value at words 10–11

The pinned MLIR-AIE producer emits the action as zero, leaves words 2–4 zero in its current builder, writes register address at word 6, argument index at word 8 and the 64-bit addend at words 10–11. The producer comment explicitly notes the action field is inert while zero. The argument index is emitted from a 32-bit compiler value, although the XAie structure stores it as 64-bit.

**Parser correction:** the action is word 4 (byte offset 16), not word 5 (byte offset 20). Word 5 is alignment padding and must be zero. ZERO now decodes the action from offset 16 and validates word 5 as reserved. A regression test covers both the nonzero action field and rejection of nonzero alignment padding.

The producer also documents a runtime-dependent DDR aperture adjustment: some xclbin/insts.bin paths add `0x80000000` for the first five arguments in firmware, while other paths fold the adjustment into `argplus` differently. This is not a universal TXN rule. ZERO must not synthesize or rewrite `argplus` until the exact selected runtime path and argument-address convention are proven.

## Current ZERO coverage and remaining gaps

- Structural decoding and bounded record sizes: implemented for the five supported operations.
- TXN header and exact stream consumption: implemented.
- DDR_PATCH action/padding field offset: corrected and regression-tested.
- TCT field layout and DMA direction values: source-backed and decoded; matching-token and tile-specific topology validation remain open.
- BLOCKWRITE address resolution and Phoenix NPU1 address-field layout: source-backed; unconditional coordinate/address equality remains intentionally unenforced because the TXN record loses the producer's address-resolution branch.
- DDR_PATCH firmware effects and address-aperture translation: remain open.
- Full opcode coverage, firmware acceptance, PDI/TXN compatibility and byte-for-byte CDO replay: not established.
- No firmware replay, BO creation, HWCTX creation, CU configuration, `EXEC_CMD` or NPU execution was performed.

The Rust parser remains read-only. Unknown opcodes and unsupported versions fail closed. This audit establishes producer/consumer layout correspondence for the inspected source pins; it is not a claim that the sample instruction stream is safe to execute.
