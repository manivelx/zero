# Phoenix XDNA1 CDO Merge and Bootgen Re-encoding Investigation

**Date:** 2026-12-03  
**Repository:** [manivelx/zero](https://github.com/manivelx/zero)  
**Scope:** Offline analysis of one Phoenix/NPU1 compile-only PDI generated in the isolated lab. This document records measured facts and source-trace findings; it does not claim firmware acceptance or hardware execution.

## Executive status

**Status: BYTE-EXACT FIXTURE REPLAY PASS (2026-12-04) — bounded Rust replay reproduces the preserved compile-produced merged CDO byte-for-byte; semantic equivalence and all 35 generated NOP placements are verified for this fixture.**

The four ordered CDO input files in the generated BIF are not simply concatenated as opaque byte arrays. The ordinary Bootgen `type=cdo` path loads CDO data into an internal command sequence and serializes it again while constructing the single AIE partition CDO. The output is a CDO v2.0 stream with one header.

This makes decode/re-encode canonicalisation the relevant place to explain the size difference. The owner's command inventory quantifies the aggregate changes: 840 words removed by compact write encodings and 67 words added as NOPs, for a net reduction of 773 words. The corrected source-pinned replay now reproduces all 35 generated NOP records and their exact positions in the merged output.

## 1. Provenance and input order

The lab BIF describes:

- Image name: `aie_image`
- Image ID: `0x1c000000`
- Partition type: `cdo`
- Bootgen architecture: Versal
- PDI output: `design.pdi`

The BIF input order is:

1. `aie_cdo_elfs.bin`
2. `aie_cdo_init.bin`
3. `aie_cdo_switches.bin`
4. `aie_cdo_enable.bin`

The source CDO files and extracted partition were retained under the local lab directory `~/Downloads/zero-npu-lab/phoenix/`. The generated binary artefacts are deliberately not committed to this repository.

## 2. Measured byte and word accounting

Each source CDO was observed to contain a 20-byte (five 32-bit word) header followed by its declared payload, with no trailing bytes.

| Input | File bytes | Payload words |
|---|---:|---:|
| `aie_cdo_elfs.bin` | 23,568 | 5,887 |
| `aie_cdo_init.bin` | 16,480 | 4,115 |
| `aie_cdo_switches.bin` | 5,640 | 1,405 |
| `aie_cdo_enable.bin` | 344 | 81 |
| **Total inputs** | **46,032** | **11,488** |
| Extracted `aie_image.0.0.bin` | **42,880** | **10,715** |

The extracted partition starts with this CDO header:

| Field | Value | Meaning |
|---|---:|---|
| `remaining_words` | `0x00000004` | Four words remain in the header after this field |
| `id_word` | `0x004f4443` | CDO identifier |
| `version` | `0x00000200` | CDO 2.0 |
| `length` | `0x000029db` | 10,715 payload words |
| `checksum` | Header checksum | Constructed from the preceding header fields in the inspected Bootgen path |

The exact arithmetic is:

- Four complete input files: 46,032 bytes.
- One output CDO partition: 42,880 bytes.
- Complete-file reduction: **3,152 bytes**.
- Four input headers: 4 × 20 = 80 bytes.
- One output header: 20 bytes.
- Header consolidation accounts for **60 bytes**.
- Input payload total: 11,488 words.
- Output payload: 10,715 words.
- Payload reduction: **773 words = 3,092 bytes**.

Therefore the 3,152-byte full-file delta must not be confused with the 3,092-byte payload delta. The aggregate delta is reconciled, and section 6C records the subsequent owner-verified semantic comparison and byte-exact replay.

### Source file SHA-256

```text
aie_cdo_elfs.bin
05ddd3fd8307bcabcc73bbdee11c6d2dbd227a7cd12dadc40cf939f5b750c0c4

aie_cdo_init.bin
e91841ae7ae834784f112b0c8916fba44ce6238e64c4acd6de8b979eb20372c5

aie_cdo_switches.bin
d2721d0c6d8d72d4d6d7f3f5c5f6d6764827154f0cd152708465698ff247c403

aie_cdo_enable.bin
31e218bbfeb2a1943db68b7919ea3b82082e919a3be369703b97f8c0ac02290d
```

The earlier investigation ledger recorded the extracted CDO payload SHA-256 as:

```text
1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f
```

Recompute this hash from the retained local file before using it as a fixture identity in any future automated test.

## 3. Bootgen control-flow findings

The inspected ordinary Versal CDO import path is:

```text
BIF type=cdo inputs
        |
        v
ImportCdo
        |
        v
ParseCdos
        |
        +--> load each CDO into a CDO command sequence
        |      (cdoseq_load_cdo / binary decoder)
        |
        +--> serialize the decoded sequence
        |      (cdoseq_to_binary)
        |
        +--> merge command bodies in BIF order
        |
        v
construct one Versal CDO v2.0 header
        |
        v
AIE CDO partition in design.pdi
```

The owner inspected the exact pinned Bootgen checkout `Xilinx/bootgen@92e09bf37ea17d7b1f0e102a2548f27fb768651c`. In that pinned source, `ParseCdos()` is at `imageheadertable-versal.cpp:2176`; it calls `cdoseq_to_binary()` at line 2268 and `cdocmd_post_process_cdo()` at line 2279 for each input. The latter post-process pass sets `auto_align=1` before its decode/re-encode operation. This is a pinned-source finding, not merely a HEAD observation.

The inspected `ParseCdos()` implementation constructs a single header with:

- `remaining_words = 4`
- `id_word = 0x004f4443`
- `version = 0x00000200`
- `length = (total_cdo_length - sizeof(VersalCdoHeader)) / 4`
- `checksum = ~(remaining_words + id_word + version + length)`

The BIF order is the order to preserve when reproducing this merge. The exact per-input byte offsets and command boundaries still need to be reconciled.

### Pinned-call-path correction (verified 2026-12-03)

The earlier ledger's correction was itself wrong. The owner inspected the exact pinned Bootgen source at `92e09bf37ea17d7b1f0e102a2548f27fb768651c` and verified:

- `VersalImageHeader::ParseCdos()` begins at `imageheadertable-versal.cpp:2176`.
- It calls `cdoseq_to_binary()` at line 2268.
- It then calls `cdocmd_post_process_cdo()` at line 2279 for each input.
- That post-processing path sets `auto_align=1` and performs another decode/re-encode.

Therefore auto-alignment is on the ordinary pinned AIE `type=cdo` path for this build. The prior claim that it was not established is withdrawn. Keep the special `ParseSlaveSlrConfigCdos()` SLR/NoC-marker path distinct; it is not needed to explain this ordinary AIE merge.

The AIE ELF import/partition-building functions remain a separate path and must not be conflated with merging these four precompiled CDO files.

## 4. Encoder transformations confirmed so far

The inspected CDO binary encoder has separate version-specific handling and command-specific serializers.

Confirmed source-level behaviour:

- Comment commands are omitted by the inspected encoder branches.
- `WRITE64` and `MASK_WRITE64` are emitted in their 32-bit forms when their high address word is zero, saving one word per command.
- The pinned post-processing path enables `auto_align`; alignment can add NOP words around eligible commands, including DMA-related commands.
- Mask-write, keyhole-write, scatter-write and related commands have dedicated serialization paths.
- PSM sequence commands have specialised encoding logic and can be regenerated rather than copied as opaque bytes.
- Generic command payloads are handled through their own serialization branch.

The owner's original aggregate inventory measured the two write compactions and NOP growth. At that stage it did not map every added NOP; the later real-fixture replay and event trace in §6C close that gap.

## 5. Remaining questions

1. Which exact output NOPs correspond to each `auto_align` insertion, and what alignment boundary caused each insertion?
2. Can the pinned Bootgen decode/re-encode path be replayed byte-for-byte against the retained PDI partition?
3. Do the `WRITE64` and `MASK_WRITE64` decoder bodies preserve the expected address/data fields in every observed case? The aggregate word counts strongly support the model, but those decoder bodies and all command parameters still need a direct semantic comparison.
4. Are all input command bodies preserved in original BIF order after normalisation?
5. Does the output preserve the exact semantics of every input command?
6. Are there malformed-input, integer-overflow, length-validation, checksum, or allocation edge cases in the decoder/encoder?
7. Which CDO v2 details are backed by authoritative AMD documentation versus reverse-engineered Bootgen behaviour?

## 6. Exact 773-word accounting — owner inventory (2026-12-03)

The owner ran the read-only `cdo_inventory.py` against the four generated CDO inputs and the extracted `aie_image.0.0.bin` output. The inventory reported:

| Input | Payload words | Commands |
|---|---:|---:|
| `aie_cdo_elfs.bin` | 5,887 | 49 |
| `aie_cdo_enable.bin` | 81 | 17 |
| `aie_cdo_init.bin` | 4,115 | 797 |
| `aie_cdo_switches.bin` | 1,405 | 349 |
| **Combined inputs** | **11,488** | **1,212** |
| Extracted output | **10,715** | **1,247** |

The measured command/word delta is:

| Transformation | Count | Word delta |
|---|---:|---:|
| `WRITE64` (4 words) → 32-bit write (3 words, observed opcode `0x103`) | 540 | −540 |
| `MASK_WRITE64` (5 words) → 32-bit masked write (4 words, observed opcode `0x102`) | 300 | −300 |
| NOP growth (188 → 223 commands; 412 → 479 words) | +35 commands | +67 |
| `DMA_WRITE` (184 commands, 7,416 words) | unchanged | 0 |
| **Net payload delta** | | **−773 words** |

Arithmetic: `−540 − 300 + 67 = −773`. The output command count is 1,247, which equals 1,212 input commands plus 35 NOP commands. The aggregate accounting therefore has **zero unexplained words**.

### Evidence qualification

- The 540 and 300 reductions match the one-word compact-form rule for the observed 64-bit writes with zero high address words.
- The +67 words are consistent with the pinned `auto_align=1` pass. They are **not yet individually proven** to be padding before specific DMA_WRITE commands; the inventory counted NOP growth but did not verify each NOP's position/alignment cause.
- The exact aggregate match supports the decoder/encoder model, but byte-for-byte replay and full command-parameter equivalence have not been run.
- Firmware acceptance and hardware execution remain untested.

### Inventory-tool correction

The uploaded `cdo_inventory.py` copy still has stale opcode names in its `NAMES` table: it labels `0x102` as a plain 32-bit write and `0x106` as a masked write. The owner's observed output identifies `0x102` as the 32-bit masked write and `0x103` as the 32-bit plain write. The local script must correct that table before reuse. Its current model correctly uses the input opcodes `0x108` (`WRITE64`) and `0x107` (`MASK_WRITE64`), but its label table must not be treated as authoritative until fixed.

### Next forensic work

1. Verify each added NOP against the next eligible command's alignment requirement in the merged output.
2. Read and compare the pinned `WRITE64` and `MASK_WRITE64` decoder bodies and verify address/data fields, not just word counts.
3. Replay the pinned Bootgen `ParseCdos -> cdoseq_to_binary -> cdocmd_post_process_cdo` sequence in the exact input order and compare output bytes with the extracted partition.
4. Keep the test host-only and read-only; no NPU device operation or firmware acceptance test is part of this phase.


## 6A. Pinned encoder alignment rules — source audit (2026-12-04)

The exact pinned source `Xilinx/bootgen@92e09bf37ea17d7b1f0e102a2548f27fb768651c` was re-read in `cdo-binary.c`. This source audit narrows the possible origins of alignment-generated NOP records. At the time of this subsection it did not assign the observed 35 extra NOP commands; the subsequent fixture replay and event trace do so in §6C.

### Alignment-generated NOP sites in `encode_v2_cmd`

1. **`CdoCmdWrite` / DMA_WRITE path** (`cdo-binary.c`, around lines 1590–1650): when auto-align is enabled and the destination is in `[0xf6000000, 0xf8000000)`, the encoder first scalarizes leading words until the destination reaches a 16-byte boundary and scalarizes a trailing remainder so the DMA body length is a multiple of four words. It then tries a 0–3-word NOP prefix before `CMD2_DMA_WRITE`. After writing the DMA header and two address words, it accepts the placement only when `(pos & 3) == ((dstaddr >> 2) & 3)`. Thus the DMA payload's stream-word alignment is made consistent with the destination's word offset.
2. **`CdoCmdWriteKeyhole`** (around lines 1660–1685): the encoder tries a 0–3-word NOP prefix before `CMD2_DMA_WRITE_KEYHOLE`; after its header, address and value fields, it applies the same `(pos & 3) == ((dstaddr >> 2) & 3)` condition.
3. **`CdoCmdCframeRead`** (around lines 1780–1810): the encoder tries a 0–3-word NOP prefix before `CMD2_CFRAME_READ` and requires `(pos & 3) == 0` after its fixed fields, aligning the read payload to a four-word boundary.
4. **Enclosing `CdoCmdProc`** (around lines 1915–1965): if a nested command reports that it needs alignment, the encoder can insert a NOP before the PROC record and retry header sizing/placement until the PROC payload is aligned. These outer-container NOPs must not be misattributed to the nested DMA command itself.

For each of these sites, a generated padding value `p` is represented as one NOP record of `p` total words: one command header plus `p-1` zero payload words. The source bounds `p` below four. Existing input `CdoCmdNop` records are separately serialized from their original count/payload and must be distinguished from generated zero-padding NOPs during comparison.

### WRITE64 / MASK_WRITE64 source reconciliation

The pinned decoder maps `CMD2_WRITE64` to the same internal `CdoCmdWrite` representation as `CMD2_WRITE`, reconstructing the 64-bit destination from high and low words. It similarly maps `CMD2_MASK_WRITE64` to the same internal `CdoCmdMaskWrite` representation as the 32-bit form. The encoder then selects `CMD2_WRITE` or `CMD2_WRITE64`, and `CMD2_MASK_WRITE` or `CMD2_MASK_WRITE64`, based on whether the upper 32 address bits are zero. Therefore the observed one-word compaction is directly explained by the pinned decoder/encoder path; exact per-record address/value equivalence still requires comparing the actual input and output command streams.


### Fixture-specific narrowing from the recorded command histogram

The recorded histogram accounts for every command in both streams: the input classes sum exactly to 1,212 (`540 WRITE64 + 300 MASK_WRITE64 + 184 DMA_WRITE + 188 NOP`), and the output classes sum exactly to 1,247 (`540 WRITE + 300 MASK_WRITE + 184 DMA_WRITE + 223 NOP`). If those inventories are complete and count nested commands consistently, this fixture contains no DMA_WRITE_KEYHOLE, CFRAME_READ or PROC records. Under that condition, the only applicable direct NOP insertion site is the multiword `CdoCmdWrite` → `CMD2_DMA_WRITE` branch. The other source sites remain documented for completeness but are not candidates for this fixture.

The DMA_WRITE command count and total payload words are both reported unchanged (184 commands; 7,416 words). The output contains exactly the same number of compact WRITE/MASK_WRITE records as the 540+300 input records. This is consistent with no NPI-window scalarization in this artifact, but address/payload-level comparison is still required before marking that behavior absent.

### Important merge detail: alignment is applied per input CDO

`VersalImageHeader::ParseCdos` processes each BIF input separately: it loads one CDO sequence, serializes it, invokes `cdocmd_post_process_cdo` on that one serialized CDO, then appends only the post-processed body (the five-word header is stripped) to the merged output. The merged header is written after all inputs. Therefore the replay model must preserve BIF order and reproduce the auto-align pass independently for each input CDO before concatenating its body. It must not simply concatenate all four input command lists and run one global alignment pass. The per-input restart point is the five-word CDO header used by `encode_v2`.
### What this source audit does and does not prove

- It identifies the only direct `CMD2_NOP` insertion sites in the pinned `encode_v2_cmd` implementation: DMA_WRITE, DMA_WRITE_KEYHOLE, CFRAME_READ and enclosing PROC alignment.
- It explains why NOP records may be 1, 2 or 3 words and why an NOP immediately preceding a DMA command is not, by itself, enough to establish which alignment site created it.
- It source-confirms the zero-high-word compaction rule for WRITE64 and MASK_WRITE64.
- It does **not** establish which of the 35 additional NOP records in this particular merged CDO came from each insertion site, nor the command's expected stream position before padding.
- By itself, this source audit does **not** establish byte-for-byte replay or semantic equivalence; those fixture-specific results are recorded in §6C.

**Historical next step (completed in §6C):** a host-only parser/comparator read the four original CDOs in exact BIF order and the extracted merged CDO, retained command offsets/argument words, classified original versus generated NOPs, tested the pinned alignment predicates and compared replay bytes. No hardware/device operation was part of this gate.


## 6B. Strict Rust CDO v2 parser foundation (2026-12-04)

A host-only Rust parser has been added in `crates/zero-phoenix-artifact/src/cdo_v2.rs` and exported from the crate. Its deliberately narrow admitted command subset matches the four classes in the recorded fixture inventory:

| Family | CDO v2 opcode | Accepted argument shape | Normalised fields |
|---|---:|---:|---|
| WRITE | `0x103` | 2 words | 32-bit address, value |
| MASK_WRITE | `0x102` | 3 words | 32-bit address, mask, value |
| DMA_WRITE | `0x105` | at least 2 words | 64-bit address; remaining words retained as payload |
| MASK_WRITE64 | `0x107` | 4 words | 64-bit address, mask, value |
| WRITE64 | `0x108` | 3 words | 64-bit address, value |
| NOP | `0x111` | variable | raw argument words retained |

The parser validates the five-word CDO v2.0 header, declared payload length, header checksum, command argument bounds, extended argument counts, and fixed arities for the write families. It records each command's original word offset, opcode and raw argument words. WRITE/WRITE64 and MASK_WRITE/MASK_WRITE64 are normalised to the same semantic variants so a later comparator can test the one-word address-form compaction without discarding the original encoding.

Unknown opcodes fail closed. The parser does not skip or reinterpret unrecognised commands, does not infer that a zero-filled NOP was generated by alignment, and does not perform any output re-encoding. A semantic sequence comparator is also available as `compare_cdo_semantics`: it preserves caller-supplied BIF order, normalises 32-/64-bit write variants, compares DMA payload words, and ignores NOP records for semantic comparison. It reports the first differing semantic command with source-file index and word offsets. Ignoring NOPs deliberately does not prove their placement, count attribution, or alignment cause. This is a parser/comparator foundation, **not** a Bootgen replay implementation.

### Validation boundary

- Unit tests cover compact/wide write semantic equivalence, DMA address/payload retention, NOP raw-word retention, semantic sequence comparison across ordered inputs, DMA payload mismatch detection, extended argument counts, unknown-opcode rejection, truncated command rejection, declared-length mismatch and header checksum rejection.
- CI #561 passed 156 workspace tests, formatting, Rust-only policy, all-target/all-feature Clippy and diagnostic shell syntax on `2cd9d0fd7a7b804717edd4bf14c6b9776e18c3e4`. This verifies synthetic tests and compilation only. The owner must rerun `bash scripts/research/validate-phoenix-cdo-parser.sh` on the corrected branch; it writes a complete report under `~/Downloads/zero-diagnostics/` and prints a concise summary.
- The parser intentionally assumes the little-endian representation recorded for this fixture. Any alternate byte order is rejected by header validation rather than guessed.
- The full collector log from 2026-12-04 is still needed to independently verify the current input/output hashes, exact BIF path order and artifact identities before the parser is run against the owner's actual CDO files.
- The comparator/replayer must preserve four independent per-input stream positions, original NOP records, nested command boundaries if encountered, and the exact Bootgen version/source identity. No byte-for-byte replay claim is made at this stage.

## 6C. Owner real-fixture replay result — byte-exact PASS (2026-12-04)

The owner ran the corrected `compare-phoenix-cdo-fixture.sh` at local HEAD `c126bc529ed137ee8434a1e9d29ee57587fb25f1`. The four compile-produced CDO inputs were read in BIF order and compared with the extracted `aie_image.0.0.bin` partition.

| Check | Result |
|---|---|
| Input semantic commands | 1,024 |
| Output semantic commands | 1,024 |
| Semantic comparison | `equivalent=true` |
| DMA payload words | 6,848 on both sides |
| Generated alignment NOPs | 35, all reproduced at exact positions |
| Replay output | 42,880 bytes |
| Extracted merged CDO | 42,880 bytes |
| Byte comparison | `byte_exact=true` |

The event trace attributes 16 one-word padding records to input 0. Input 1 contributes 16 three-word and 3 one-word records. Inputs 2 and 3 require no generated padding. Original source NOP records are retained by the replay and are not conflated with generated padding.

The merged fixture SHA-256 is `1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f`. Owner report: `zero-phoenix-cdo-fixture-comparison-20261204-134431.log`. GitHub push workflow #596 / run `47295515553` completed successfully.

**Claim boundary:** this is a byte-exact replay of the pinned transformation for this preserved fixture and the command subset admitted by ZERO's strict parser. It is not a general Bootgen implementation, complete CDO specification, firmware-acceptance test or NPU execution proof. No device node, ioctl, firmware operation, BO/HWCTX creation, command submission, DMA execution or inference was used.

## 7. Evidence boundaries

### Established

- One generated Phoenix/NPU1 compile-only BIF contains four ordered CDO inputs.
- The four input file sizes, their payload word counts, and their SHA-256 values were measured.
- One extracted AIE CDO partition is 42,880 bytes with a CDO 2.0 header and 10,715 payload words.
- The payload delta is exactly 773 words / 3,092 bytes.
- The owner's command inventory reconciles all 773 words at aggregate count level: 840 words removed by write compaction, offset by 67 additional NOP words; residual 0.
- At pinned Bootgen commit `92e09bf`, ordinary `ParseCdos()` calls `cdocmd_post_process_cdo()` for each input; the post-process pass enables `auto_align=1`.
- The inspected encoder omits comments and applies command-specific encodings.

### Not established

- General Bootgen behavior outside the bounded parser/replay command subset and this exact fixture.
- Firmware acceptance of the generated PDI.
- Firmware acceptance of the generated PDI.
- Successful NPU command execution or inference.
- A complete authoritative Phoenix CDO/PDI binary specification.
- Suitability of any Bootgen/IREE/Peano component for ZERO production.

### Safety and production boundary

This work is offline source/artifact analysis only. No NPU device operation, firmware load, driver modification, kernel change, BO/HWCTX/CU configuration, command submission, or inference is claimed.

Bootgen, IREE and Peano remain isolated research tooling. ZERO's production Rust-only and NPU-only decisions are unchanged. Do not commit generated PDI/CDO/ELF binaries or adopt vendor C/C++/Python toolchains as production dependencies.

## 8. Related project documents

- `docs/development/PLAN.md`
- `docs/development/CHECKLIST.md`
- `docs/NPU-RESEARCH.md`
- `docs/research/PHOENIX-NPU1-CROSS-COMPILATION.md`
- `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`
- `docs/research/AMDXDNA-6.18.65-ABI-MAP.md`


## 9. Owner provenance report and exact fixture selection (2026-12-04)

The latest owner collector report is phoenix-iree-bootgen-provenance-20261204-132223.log. It identifies two distinct four-CDO fixture families. They must not be mixed.

### 9.1 Compile-produced artifact set — target of the current replay investigation

The BIF at output-compile/dumped-executables/design.bif lists the inputs in this order:

1. aie_cdo_elfs.bin — 23,568 bytes; SHA-256 05ddd3fd8307bcabcc73bbdee11c6d2dbd227a7cd12dadc40cf939f5b750c0c4.
2. aie_cdo_init.bin — 16,480 bytes; SHA-256 e91841ae7ae834784f112b0c8916fba44ce6238e64c4acd6de8b979eb20372c5.
3. aie_cdo_switches.bin — 5,640 bytes; SHA-256 d2721d0c6d8d72d4d6d7f3f5c5f6d6764827154f0cd152708465698ff247c403.
4. aie_cdo_enable.bin — 344 bytes; SHA-256 31e218bbfeb2a1943db68b7919ea3b82082e919a3be369703b97f8c0ac02290d.

Its design.pdi is 43,216 bytes (SHA-256 22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c). The extracted pdi-partition-dump/aie_image.0.0.bin is 42,880 bytes (SHA-256 1d07091ebeac0ad106a3c7c55010d9ecaa279e0bf8ccfc6a748eea302afa5b7f) and is the merged CDO candidate used by the new host-only comparator.

### 9.2 Runtime test executable fixture — separate and not interchangeable

The BIF under source/iree-build/runtime/plugins/AMD-AIE/iree-amd-aie/driver/amdxdna/test/executable/design.bif names another four CDO files: 6,160-byte elfs, 1,904-byte init, 564-byte switches and 44-byte enable; its own design.pdi is 8,624 bytes. These are runtime test fixtures, not the compile-produced output-compile set. The two groups have different BIF hashes, CDO hashes and PDI identities.

### 9.3 Embedded Bootgen build evidence and remaining provenance boundary

The collector confirms the Bootgen source submodule HEAD 92e09bf37ea17d7b1f0e102a2548f27fb768651c, with four tracked source modifications and four zero-byte lock files. Each lock file had no live lsof/fuser holder at collection; that only describes the snapshot and does not identify the historical creator. Do not remove or alter them.

The IREE build tree contains libiree-aie-bootgen.a (177,054 bytes; SHA-256 adaa4414f52cf6727d96cda2d9cc8a069fdea13abb49aaf08cbe5ee1d461a444) and a hashed object inventory. However, the collector's compact final shared-library linker-argument extraction returned empty Bootgen-argument lists. Therefore the archive's presence and Ninja target dependency are established, but exact inclusion in the final libIREECompiler.so link command remains unproven by that extraction.

The standalone Bootgen v2024.1 executable has SHA-256 87ba042056bc3ae7296a6167116826f756417df53973e6fcae42b66f41fa619c. It is separate from the embedded Bootgen implementation inside libIREECompiler.so; do not attribute the compiler's PDI output to the standalone executable without evidence.

### 9.4 Parser/comparator runner

Added the Rust binary zero-cdo-inspect and scripts/research/compare-phoenix-cdo-fixture.sh. The runner uses the four compile-produced inputs in BIF order and the extracted 42,880-byte merged partition. It reports opcode counts, NOP argument-word histograms, DMA payload-word totals and semantic comparison results. NOP records are excluded from semantic equivalence; therefore a PASS does not establish NOP attribution, exact alignment, or byte-for-byte replay. Real owner execution and CI for this addition are pending.

**Next steps:** run the fixture comparator against the preserved artifacts; expand the parser only for source-confirmed commands; implement independent per-input Bootgen auto-align state; classify every output NOP against the following command's exact alignment predicate; compare the replayed CDO byte-for-byte with the extracted partition. Keep all operations host-only. Hardware submission/inference remains separately gated.


## 10. CDO fixture inspector CI verification (2026-12-04)

The new zero-cdo-inspect binary and compare-phoenix-cdo-fixture.sh passed GitHub Actions CI #574 / run 47293501686 at commit 6c1a9cf4a23f7c0676a658cb859ae905df153cc0. Rust-only policy, formatting, locked workspace tests, all-target/all-feature Clippy and diagnostic shell syntax passed. Initial compile/Clippy/format findings were corrected before this passing run.

This is build/test evidence only. The owner must still run the comparator on the exact four compile-produced CDO inputs and extracted merged partition. No real-fixture semantic equivalence, NOP attribution or byte-exact Bootgen replay is claimed.


## 11. Source-pinned Bootgen auto-align replay implementation (2026-12-04)

Added `crates/zero-phoenix-artifact/src/bootgen_replay.rs` and exported `replay_bootgen_cdo_v2`. The implementation is a bounded, host-only replay of the command subset admitted by the strict parser; it is not a general Bootgen implementation.

The replay follows the pinned `Xilinx/bootgen@92e09bf37ea17d7b1f0e102a2548f27fb768651c` source path:

- `VersalImageHeader::ParseCdos` serializes each BIF input, calls `cdocmd_post_process_cdo`, strips the resulting five-word CDO header and appends the processed body in BIF order, then writes one merged CDO v2.0 header.
- `cdocmd_post_process_cdo` enables `auto_align=1` and re-encodes the decoded command sequence.
- The replay starts each input at word position 5, applies the source-confirmed WRITE/WRITE64 and MASK_WRITE/MASK_WRITE64 compaction, preserves original NOP payloads, and models DMA_WRITE alignment, including the NPI-window head/tail scalarization rule.
- Every generated padding event records the input index, source DMA command offset, NOP word count, position before padding, position after the DMA header/address and destination word lane.
- The four processed input bodies are concatenated in caller-provided BIF order and wrapped in a regenerated five-word header.

**Auto-align state nuance:** Bootgen stores `auto_align` in a file-static variable. The post-process function sets it to one and the inspected path does not reset it. Consequently, after the first input, the next input's preliminary `cdoseq_to_binary` may already run with alignment enabled before its own post-process pass. The Rust replay models the final per-input aligned encoding once. A synthetic idempotence regression verifies that a supported already-aligned stream remains byte-identical under another replay pass; this does not replace comparison against the actual compiler-produced fixture.

### Replay validation state

- [x] Add source-bounded replay for WRITE, MASK_WRITE, DMA_WRITE and NOP commands.
- [x] Add tests for wide-write compaction, original NOP preservation, DMA alignment padding, per-input position reset, NPI head/tail scalarization and auto-align idempotence.
- [x] CI #586 / run 47294504399 passed at commit `ced0f0fd0da31a4cd7bef0f75965b8c16e42f521`: Rust-only policy, formatting, workspace tests, all-target/all-feature Clippy and diagnostic shell syntax.
- [x] Owner reran `bash scripts/research/compare-phoenix-cdo-fixture.sh` against the preserved four compile-produced inputs and extracted partition. Report `zero-phoenix-cdo-fixture-comparison-20261204-134431.log` records 42,880 replay bytes and 42,880 expected bytes.
- [x] Confirmed `byte_exact=true`; the per-input event trace accounts for all 35 generated NOP records at exact positions. See §6C.

The owner-side report records 1,024 input and output semantic commands with `equivalent=true`, equal 6,848-word DMA payload totals, and a byte-exact 42,880-byte replay. Although the semantic comparator itself excludes NOPs, the independent replay comparison and generated-padding event trace prove the NOP placement for this fixture. The real-fixture replay gate is closed; general Bootgen support remains out of scope.

**Safety boundary:** all replay operations read ordinary files and run on the host. No device node, ioctl, firmware operation, BO/HWCTX creation, command submission, DMA execution or inference is performed.
