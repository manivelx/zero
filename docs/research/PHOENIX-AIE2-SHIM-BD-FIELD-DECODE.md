# Phoenix AIE2 shim buffer descriptor field decoding

## Scope and pinned sources

This note documents static decoding of the eight-word AIE2 shim DMA buffer descriptor in the recovered Phoenix NPU1 transaction. Field positions are pinned to MLIR-AIE commit `04e049f3e6e60fb77b9fe3a759e9315bab105610`:

- `lib/Dialect/AIE/IR/AIETargetModel.cpp`: `makeAIE2ShimBdLayout` and `AIE2TargetModel::getShimBurstEncodingsAndLengths`.
- `include/aie/Dialect/AIE/IR/AIETargetModel.h`: `DmaBdField` and `DmaBdLayout`.
- `include/aie/Dialect/AIEX/Utils/BdLowering.h`: `encodeHardwareStridesWraps`.

Stride fields encode (stride in address-generation granules minus stepBias); the shim layout uses the default bias of 1. The d0 encoder has a special contiguous/sub-granule case, so ZERO preserves its encoded value instead of blindly adding one. d1 stride is converted to granules only when d1 size exceeds one. AIE2 shim burst encodings are 0→64 bytes, 1→128 bytes, and 2→256 bytes; unknown encodings remain unmapped.

The pinned shared lowering also defines `buffer_length = hwS[0] * inputSize[1] * inputSize[2]`, where `hwS[0]` is d0 size in address-generation granules. Because the AIE2 shim layout has no explicit d2-size field, ZERO can derive a *candidate implicit d2 extent* as `buffer_length / (d0_size * d1_size)` when both encoded sizes are nonzero and the division is exact. The decoder labels this `implied_d2_size`, not a direct descriptor field. The d2 stride is converted from its biased encoding only when this implied extent exceeds one.

## Exact shim field map

| Word | Field | Shift | Width |
|---:|---|---:|---:|
| 0 | buffer_length | 0 | 32 |
| 1 | buffer_offset | 0 | 32 |
| 2 | enable_packet | 30 | 1 |
| 2 | out_of_order_id | 24 | 6 |
| 2 | packet_id | 19 | 5 |
| 2 | packet_type | 16 | 3 |
| 3 | d0_size | 20 | 10 |
| 3 | d0_stride | 0 | 20 |
| 4 | burst_length | 30 | 2 |
| 4 | d1_size | 20 | 10 |
| 4 | d1_stride | 0 | 20 |
| 5 | axcache | 24 | 4 |
| 5 | d2_stride | 0 | 20 |
| 6 | iteration_current | 26 | 6 |
| 6 | iteration_size | 20 | 6 |
| 6 | iteration_stride | 0 | 20 |
| 7 | next_bd | 27 | 4 |
| 7 | use_next_bd | 26 | 1 |
| 7 | valid_bd | 25 | 1 |
| 7 | lock_release_value | 18 | 7 |
| 7 | lock_release_id | 13 | 4 |
| 7 | lock_acquire_enable | 12 | 1 |
| 7 | lock_acquire_value | 5 | 7 |
| 7 | lock_acquire_id | 0 | 4 |

## Real recovered PDIR patterns

Owner report: `zero-tct-bd-pool-words-validation-20261204-114929.txt`. PDIR SHA-256: `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`.

| Group | Words 0, 3, 4, 5 | Source-pinned field extraction |
|---|---|---|
| S2MM ch. 0 | `00000400 01000000 8400003f 00000000` | buffer_length=1024; d0_size=16; d1_size=64; d1_stride=63→64 granules; implied d2_size=1; d2 stride unused; burst=2→256 bytes |
| MM2S ch. 0 | `00000200 01000000 8100001f 0000000f` | buffer_length=512; d0_size=16; d1_size=16; d1_stride=31→32 granules; implied d2_size=2; d2_stride=15→16 granules; burst=2→256 bytes |
| MM2S ch. 1 | `00000200 00800000 8400001f 00000000` | buffer_length=512; d0_size=8; d1_size=64; d1_stride=31→32 granules; implied d2_size=1; d2 stride unused; burst=2→256 bytes |

These are field values, not a byte-count or tensor-shape conclusion. The artifact does not by itself establish the source-level element layout, all host buffer mappings, or firmware/runtime acceptance. d2 extent is carried through buffer_length in the shared lowering; there is no explicit shim d2-size field in this layout.

## Implementation and evidence boundary

`zero-phoenix-artifact::decode_aie2_shim_bd_words` accepts exactly eight words and returns named fields. It is read-only and has no hardware access. Three regression fixtures are copied from the three descriptor patterns above. The inspector emits `BD_FIELDS` for shim-row candidates only; memtile and core descriptors require their own layouts.

Not established: descriptor acceptance, DMA buffer-object creation/mapping, firmware token delivery, BO/HWCTX setup, command submission, hardware DMA, or inference. These remain separate gates.


## CI verification

GitHub Actions ZERO CI #502 passed on commit `e267c540b8b27d6409e0ae9ea54573b85b2e9965`: 143 workspace tests, formatting, Rust-only source/dependency policy, Clippy and diagnostic shell syntax. This is host CI evidence only; the owner must still rerun the inspector against the recovered PDIR to verify the new `BD_FIELDS` output.


## Follow-up: implicit d2 extent

The shared `BdLowering.cpp::encodeBdCommon` formula was traced at the same pinned source revision. For non-linear shim descriptors with nonzero d0/d1 sizes and an exact quotient, the decoder now reports `implied_d2_size = buffer_length / (d0_size * d1_size)` and reports d2 stride in granules only when that inferred extent is greater than one. This is explicitly a lowering-derived inference, not a separately stored BD field. Expected real-PDIR values are 1 (S2MM ch0), 2 (MM2S ch0), and 1 (MM2S ch1). New unit assertions cover all three patterns; CI and owner rerun are pending.

CI update: ZERO CI #508 passed on code commit `d8ad0319a62d3e2fe81989d66e5848125f0a0752` with 143 workspace tests, formatting, Rust-only policy, Clippy and shell syntax. Owner-side real-PDIR validation of the inferred d2 fields passed on 2026-12-04; see the owner-validation section below.


## Complete field reporting and CI #517

The inspector now prints all decoded shim fields, including packet enable/type/IDs, iteration current/size/stride, next-BD controls, validity and lock release/acquire values. A synthetic regression test sets and checks every packet, AXI-cache, iteration and lock bitfield. ZERO CI #517 passed on `3cebc4159a7029a312ee4fbef9322de6553ac50e` with 144 workspace tests, formatting, Rust-only policy, Clippy and diagnostic shell syntax. Owner-side validation against the recovered PDIR passed for the updated complete `BD_FIELDS` line and inferred d2 fields on 2026-12-04; see the owner-validation section below.

## Owner validation against the recovered PDIR — 2026-12-04

Owner pulled development to `bd29018cf7095cd59f64fa57f6360a471d4c25fd` and reran the Rust inspector against the unchanged 45,112-byte recovered PDIR (SHA-256 `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`). The owner report confirms:

- 12/12 queue-push candidates have valid shim BD pool IDs, exact preceding BLOCKWRITE associations, 32-byte/eight-word raw descriptors and complete `BD_FIELDS` output.
- S2MM channel 0: four descriptors each report `buffer_length=1024`, d0 size 16, d1 size 64, inferred d2 extent 1, and no used d2 stride.
- MM2S channel 0: four descriptors each report `buffer_length=512`, d0 size 16, d1 size 16, inferred d2 extent 2, and d2 stride 16 address-generation granules.
- MM2S channel 1: four descriptors each report `buffer_length=512`, d0 size 8, d1 size 64, inferred d2 extent 1, and no used d2 stride.
- All 12 descriptors map burst encoding 2 to 256 bytes; packet, iteration and lock fields are zero in these real descriptors. All three TCT ranges report zero missing tiles and zero missing token pushes.
- Formatting, locked workspace tests, all-features Clippy, Rust-only policy and diagnostic shell syntax passed. The existing local lab script hash was unchanged.

Owner report: `zero-aie2-shim-bd-fields-validation-20261204-120311.txt`.

**Interpretation boundary:** this closes static owner-side validation of the decoded fields for this PDIR. The inferred d2 extent remains derived from the pinned lowering equation, not directly encoded. The report explicitly performed no BO/HWCTX creation, firmware command, command submission or NPU execution; structural validation is not proof of firmware acceptance or execution safety.
