# Phoenix TXN serializer reconciliation

Date: 2026-12-03  
Scope: source-only audit of the bounded Rust Phoenix TXN v0.1 reader  
Safety: offline source inspection and synthetic tests only; no NPU device access or command submission

## Purpose

The ZERO reader validates a deliberately narrow subset of the Phoenix NPU1 transaction stream. This note reconciles its padding and record-layout assumptions against the exact compiler encoder and the pinned XAie runtime headers/serializers. It does not define a generic parser for every transaction stream that any XAie runtime revision may emit.

## Pinned references

| Component | Immutable revision | Relevant source |
|---|---|---|
| MLIR-AIE compiler TXN encoder | `Xilinx/mlir-aie@04e049f3e6e60fb77b9fe3a759e9315bab105610` | `include/aie/Runtime/TxnEncoding.h`, blob `81666e46aa78dc983409535a6ba38cb7301bc84f` |
| aie-codegen struct/serializer reference pinned by that MLIR-AIE tree | `Xilinx/aie-codegen@3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf` | `src/common/xaie_txn.h`, blob `d4fc29a887576ab3eb9245bd8e4a5e65114d8914`; `src/common/xaie_txn.c` |
| IREE parent-recorded aie-rt submodule | `Xilinx/aie-rt@a6196ebd905ceaf92cabc2e594017fa11b9e4323` | `driver/src/global/xaiegbl.h`; `driver/src/common/xaie_helper.c` |

The MLIR-AIE compiler encoder, the aie-codegen serializer, and the later aie-rt helper implementation are related references but must not be silently treated as one identical producer implementation.

## Record-layout findings

### WRITE32 and MASKWRITE32

The pinned compiler encoder appends these records to a `std::vector<uint32_t>` after resizing the vector with a zero fill:

- WRITE32: six words — opcode, reserved zero, low register-offset word, high register-offset word, value, byte size (24).
- MASKWRITE32: seven words — opcode, reserved zero, low register-offset word, high register-offset word, value, mask, byte size (28).

The pinned aie-codegen structures declare `RegOff` as `uint64_t`. Its `_XAie_AppendWrite32` and `_XAie_AppendMaskWrite32` implementations also build a local header, `memset` the complete structure to zero, populate the fields and copy the full structure into the output. This independently supports both the 64-bit offset correction and zero-padding checks.

The pinned aie-rt `XAie_OpHdr` contains `Op`, `Col`, and `Row` bytes, followed by natural alignment padding before the 64-bit `RegOff`. Its WRITE32/MASKWRITE32 serializers populate the coordinate bytes from the register offset. Its transaction output buffer is allocated with `calloc`, and its growth helper zeroes the newly added tail. Therefore, the reserved/padding bytes are zero for the inspected allocation/serialization paths, although the coordinate-byte values can differ by producer path.

The ZERO parser now decodes the opcode from the low byte and preserves the complete 32-bit `XAie_OpHdr` word. The second byte is the source-derived column, the third byte is the source-derived row, and the high byte is the natural-alignment byte, which the parser requires to be zero. The following 32-bit word is also checked as zero for WRITE32/MASKWRITE32, covering the remaining alignment gap before `RegOff`. This distinction is required by the real owner-generated stream: its WRITE32 operation headers include non-zero row bytes such as `0x00140000`, `0x001c0000`, and `0x00040000`. Treating the entire first word as an opcode incorrectly rejected valid records.

### BLOCKWRITE32

The source-defined record has a 16-byte header followed by a variable-length word payload. The compiler encoder places the destination coordinates in the low 16 bits of word 1 and leaves the upper 16 bits zero through its zero-initialized vector resize.

The ZERO reader previously retained the full word 1 as `tile_coordinates` without validating its upper half. This accepted non-zero bytes in a source-reserved field. The reader now rejects `tile_coordinates & 0xffff0000 != 0` and retains the low 16-bit coordinate pair unchanged.

A synthetic regression test mutates one reserved upper-half bit and asserts rejection. This is a host-only parser test, not a captured firmware fixture.

### TCT

The compiler encoder writes a four-word TCT record. The low byte of its route word is left zero; row, column, neighbour counts and channel occupy the documented upper bytes. ZERO's existing low-byte reserved check matches this encoder layout.

### DDR_PATCH

The compiler encoder emits a 12-word custom operation. Its source comments describe the custom-op header and `patch_op_t` layout:

- words 0–1: custom operation header and byte size;
- words 2–4: zero-initialized `op_base` fields;
- word 5: action;
- words 6–7: 64-bit register address;
- words 8–9: 64-bit argument index;
- words 10–11: 64-bit argument-plus value.

The pinned compiler helper currently writes the register address and argument index into their low words and leaves their high words zero; it writes the full 64-bit argument-plus value low word first. ZERO's current bounded reader retains the low register-address/index words and requires the high words to be zero. This is valid for the inspected compiler encoder subset, not a claim that every possible `patch_op_t` producer is limited to 32-bit values.

## Owner-generated Phoenix instruction-stream validation

Owner evidence bundle captured on 2026-12-03:

- ZERO repository HEAD: `16b12901f7dcfdcfa77c7484e92c36fb0a341748`, branch `development`; the evidence capture reported an untracked `run-phoenix-npu1-lab.sh`.
- Compiler output: `dumped-executables/matmul_64x64_64xbf16__dispatch_0_matmul_64_0.npu_inst.txt`.
- Instruction text SHA-256: `0a6cc487e1300dea8eaab8188b5a38d9118a72e9e6681083288bc05449efa35e`.
- The text contains 376 little-endian u32 words (1,504 bytes), with TXN header operation count 39 and declared size 1,504 bytes.
- A bounded independent record walk using the pinned XAie layouts accounts for all 39 records and ends exactly at word 376. The observed record types are BLOCKWRITE (1), DDR_PATCH (129), WRITE32 (0), and TCT (128).
- The VMFB is a ZIP container. Its embedded `matmul_64x64_64xbf16__dispatch_0_amdaie_pdi_fb.fb` member is 45,112 bytes and carries the FlatBuffer identifier `PDIR`; the separate PDI is 43,216 bytes. This establishes the package structure, not firmware acceptance.

The first ZERO inspection failed at record 2, byte offset `0x70`, because it compared the complete first word against opcode zero. The word at that location is `0x00140000`: its low byte is WRITE (0), while its column/row bytes are non-zero XAie `OpHdr` metadata. The pinned `_XAie_AppendWrite32` implementation sets `OpHdr.Col` and `OpHdr.Row` from the register offset using `_XAie_GetColfromRegOff` and `_XAie_GetRowfromRegOff`; these bytes are not reserved bits.

The parser was corrected to:
- dispatch standard XAie operations using the low opcode byte;
- retain the complete operation-header word for WRITE32, BLOCKWRITE32 and MASKWRITE32;
- reject a non-zero high alignment byte;
- continue validating the subsequent reserved/alignment words and fixed/variable record sizes;
- require exact opcode words for the currently supported custom operations (TCT and DDR_PATCH).

Synthetic regression tests now cover non-zero XAie row metadata and rejection of a non-zero alignment byte. The owner-generated 39-record stream was independently walked against the pinned XAie record layouts and all records end exactly at the declared 1,504-byte boundary. The same 376 u32 words were extracted from the embedded PDIR runlist and match the complete compiler-generated `.npu_inst.txt` word-for-word. The owner subsequently ran the Rust TXN inspector against the corresponding compiler-produced `.npu_inst.txt` stream. It reported all 39 operations, consumed exactly 1,504 of 1,504 bytes, and passed structural subset checks. The owner also extracted the 45,112-byte PDIR member from `phoenix_matmul.vmfb`; the Rust PDIR reader reported one 376-word instruction run and 12 patch triples. The integrated PDIR/TXN cross-validator is being added separately. No NPU execution was performed.

**Producer provenance caveat:** the owner bundle reports the local `aie-rt` worktree at the pinned commit `a6196ebd905ceaf92cabc2e594017fa11b9e4323`, with one tracked modification (`driver/src/io_backend/ext/xaie_cdo.c`) and an empty lock file. The transaction serializer used for the documented `XAie_OpHdr` fields is in `driver/src/common/xaie_helper.c`, which is not listed as modified. The `bootgen` and `mlir-air` worktrees also contain tracked modifications. Therefore the observed `aie-rt` serializer source matches the pin, but the complete compile/PDI generation is not yet reproducible from a clean source tree; retain that qualification until the local diffs are reviewed.

## Producer-scope boundary

The pinned `aie-rt@a6196...` helper serializer derives WRITE32/MASKWRITE32 operation coordinates from `RegOff`, whereas the pinned MLIR-AIE compiler `TxnEncoding.h` appends the compiler's v0.1 transaction words with its documented reserved fields and coordinates. ZERO's parser is intended to validate the compiler-produced NPU1 stream used by the IREE/MLIR-AIE path under investigation. It must not be advertised as a generic decoder for arbitrary XAie runtime-generated streams or other transaction versions.

Before extending the parser to additional opcodes or alternate producer variants, require the exact producer revision, source-defined byte layout, and a real immutable artifact fixture. Keep unsupported operations fail-closed.

## ZERO change and verification

- Updated `crates/zero-aie-txn/src/lib.rs` to dispatch standard XAie records by the low opcode byte and retain the complete `OpHdr` word (opcode, column, row, alignment byte) for WRITE32, BLOCKWRITE32 and MASKWRITE32.
- The parser rejects a non-zero `OpHdr` alignment byte, retains the coordinate metadata, and continues checking the following reserved fields and record sizes.
- BLOCKWRITE's separate auxiliary coordinate word still rejects non-zero upper 16 reserved bits.
- Added regression coverage for coordinate-bearing WRITE32 and BLOCKWRITE headers, alignment-byte rejection, and unsupported low-byte opcodes.
- Existing WRITE32/MASKWRITE32 64-bit register-offset behavior remains unchanged.
- GitHub Actions run 366 passed on code commit `28d55fd425eff0c2561be52683ce494bcf73fec5`: formatting, Rust-only policy, fail-closed NPU policy, Clippy, shell syntax, and all workspace tests (77 tests total, including all 17 `zero-aie-txn` tests).
- No device node was opened, no BO/HWCTX/CU was created, no command was submitted, and no firmware or inference behavior was tested.

## Remaining evidence

1. Keep the 2026-12-03 owner-generated instruction stream and its embedded PDIR runlist as a regression fixture candidate; the stream has now been structurally reconciled, but it is not yet committed as a fixture.
2. Reconcile the modified local `aie-rt`, `bootgen`, and `mlir-air` worktrees against their pinned revisions before claiming clean-build reproducibility.
3. Continue only with additional opcodes/fields actually present in future artifacts and supported by pinned producer/consumer source.
