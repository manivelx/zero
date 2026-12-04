# Phoenix AIE2 shim buffer descriptor field decoding

## Scope and pinned sources

This note documents static decoding of the eight-word AIE2 shim DMA buffer descriptor in the recovered Phoenix NPU1 transaction. Field positions are pinned to MLIR-AIE commit `04e049f3e6e60fb77b9fe3a759e9315bab105610`:

- `lib/Dialect/AIE/IR/AIETargetModel.cpp`: `makeAIE2ShimBdLayout` and `AIE2TargetModel::getShimBurstEncodingsAndLengths`.
- `include/aie/Dialect/AIE/IR/AIETargetModel.h`: `DmaBdField` and `DmaBdLayout`.
- `include/aie/Dialect/AIEX/Utils/BdLowering.h`: `encodeHardwareStridesWraps`.

Stride fields encode (stride in address-generation granules minus stepBias); the shim layout uses the default bias of 1. The d0 encoder has a special contiguous/sub-granule case, so ZERO preserves its encoded value instead of blindly adding one. d1 stride is converted to granules only when d1 size exceeds one. AIE2 shim burst encodings are 0→64 bytes, 1→128 bytes, and 2→256 bytes; unknown encodings remain unmapped.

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
| S2MM ch. 0 | `00000400 01000000 8400003f 00000000` | buffer_length=1024; d0_size=16; d1_size=64; d1_stride=63→64 granules; burst=2→256 bytes; d2_stride encoded=0 |
| MM2S ch. 0 | `00000200 01000000 8100001f 0000000f` | buffer_length=512; d0_size=16; d1_size=16; d1_stride=31→32 granules; burst=2→256 bytes; d2_stride encoded=15 |
| MM2S ch. 1 | `00000200 00800000 8400001f 00000000` | buffer_length=512; d0_size=8; d1_size=64; d1_stride=31→32 granules; burst=2→256 bytes; d2_stride encoded=0 |

These are field values, not a byte-count or tensor-shape conclusion. The artifact does not by itself establish the source-level element layout, all host buffer mappings, or firmware/runtime acceptance. d2 extent is carried through buffer_length in the shared lowering; there is no explicit shim d2-size field in this layout.

## Implementation and evidence boundary

`zero-phoenix-artifact::decode_aie2_shim_bd_words` accepts exactly eight words and returns named fields. It is read-only and has no hardware access. Three regression fixtures are copied from the three descriptor patterns above. The inspector emits `BD_FIELDS` for shim-row candidates only; memtile and core descriptors require their own layouts.

Not established: descriptor acceptance, DMA buffer-object creation/mapping, firmware token delivery, BO/HWCTX setup, command submission, hardware DMA, or inference. These remain separate gates.


## CI verification

GitHub Actions ZERO CI #502 passed on commit `e267c540b8b27d6409e0ae9ea54573b85b2e9965`: 143 workspace tests, formatting, Rust-only source/dependency policy, Clippy and diagnostic shell syntax. This is host CI evidence only; the owner must still rerun the inspector against the recovered PDIR to verify the new `BD_FIELDS` output.
