# Phoenix XDNA1 CDO Merge and Bootgen Re-encoding Investigation

**Date:** 2026-12-02  
**Repository:** [manivelx/zero](https://github.com/manivelx/zero)  
**Scope:** Offline analysis of one Phoenix/NPU1 compile-only PDI generated in the isolated lab. This document records measured facts and source-trace findings; it does not claim firmware acceptance or hardware execution.

## Executive status

**Status: PARTIAL — the byte arithmetic and likely transformation stage are identified; the 773-word payload reduction is not yet explained command-by-command.**

The four ordered CDO input files in the generated BIF are not simply concatenated as opaque byte arrays. The ordinary Bootgen `type=cdo` path loads CDO data into an internal command sequence and serializes it again while constructing the single AIE partition CDO. The output is a CDO v2.0 stream with one header.

This makes decode/re-encode canonicalisation the relevant place to investigate the size difference. The encoder explicitly omits comment commands and contains command-specific encoders that can compact or rewrite representations. However, the available evidence does **not** yet quantify how many words are removed by comments, compaction, padding/alignment, or any other transformation.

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

Therefore the 3,152-byte full-file delta must not be confused with the 3,092-byte payload delta. The latter is the unresolved transformation amount.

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

The inspected `ParseCdos()` implementation constructs a single header with:

- `remaining_words = 4`
- `id_word = 0x004f4443`
- `version = 0x00000200`
- `length = (total_cdo_length - sizeof(VersalCdoHeader)) / 4`
- `checksum = ~(remaining_words + id_word + version + length)`

The BIF order is the order to preserve when reproducing this merge. The exact per-input byte offsets and command boundaries still need to be reconciled.

### Important correction to the earlier ledger

An earlier checklist note described the ordinary `ParseCdos()` path as post-processing with auto-alignment. That is **not established by the source trace currently in hand**.

The inspected `cdocmd_post_process_cdo()` path sets auto-alignment and decodes/re-encodes a CDO, but it is reached through a separate post-processing call path. The special `ParseSlaveSlrConfigCdos()` path also has its own merge logic and is not automatically the path used by this ordinary AIE `type=cdo` BIF.

Do not attribute auto-alignment or `cdocmd_post_process_cdo()` to the ordinary AIE `ParseCdos()` path unless the exact call graph proves it. Keep the special SLR/NoC-marker flow separate.

The AIE ELF import/partition-building functions are another distinct path. They must not be conflated with merging these four precompiled CDO files.

## 4. Encoder transformations confirmed so far

The inspected CDO binary encoder has separate version-specific handling and command-specific serializers.

Confirmed source-level behaviour:

- Comment commands are omitted by the inspected encoder branches.
- Write commands may use compact command encodings depending on count/address constraints.
- Mask-write, keyhole-write, scatter-write and related commands have dedicated serialization paths.
- PSM sequence commands have specialised encoding logic and can be regenerated rather than copied as opaque bytes.
- Generic command payloads are handled through their own serialization branch.

These observations prove that decode/re-encode can change representation and size. They do **not** prove the quantitative contribution of any transformation to the 773-word delta.

## 5. Unresolved questions

1. How many comment commands and payload words exist in each of the four input CDOs?
2. Does the decoder retain every command and payload, or normalise/drop any forms before encoding?
3. Which commands are compacted, expanded, rewritten, or regenerated, and by how many words?
4. Are there command-specific padding or alignment effects in the ordinary path?
5. Are command end markers duplicated, inserted, or normalised?
6. Are all input command bodies preserved in their original BIF order?
7. Can every output command be mapped back to one or more input byte ranges?
8. Does the output preserve the exact semantics of every input command?
9. Are there malformed-input, integer-overflow, length-validation, checksum, or allocation edge cases in the decoder/encoder?
10. Which CDO v2 details are backed by authoritative AMD documentation versus reverse-engineered Bootgen behaviour?

## 6. Required next forensic work

The next analysis should be a reproducible command-level reconciliation, not another broad grep dump.

1. Pin the exact Bootgen source revision and verify the source tree used to build the local binary.
2. Extract the exact ordinary `ImportCdo -> ParseCdos` implementation and its direct callees.
3. Build an input inventory for each source file:
   - header fields and checksum;
   - command byte offset;
   - command opcode/version;
   - header word count and extended-count use;
   - payload length;
   - decoder output command type;
   - encoded output length.
4. Build the same inventory for the extracted output CDO.
5. Match commands across inputs and output, preserving input provenance and ordering.
6. Account for every byte/word removed, inserted, compacted, or rewritten. The sum must reconcile exactly to 773 payload words.
7. Add semantic checks for command parameters and payload bytes, not only matching opcodes.
8. Run malformed-input tests against the offline parser/encoder code paths where practical.
9. Keep the analysis read-only and host-only. Do not load firmware, open the accelerator device, create BO/HWCTX, configure a CU, submit commands, or run inference.

A small temporary forensic utility outside the ZERO production tree may be justified if Bootgen's existing diagnostic output cannot expose command boundaries. Any such utility is research-only; do not introduce C/C++/Python into ZERO's production chain.

## 7. Evidence boundaries

### Established

- One generated Phoenix/NPU1 compile-only BIF contains four ordered CDO inputs.
- The four input file sizes, their payload word counts, and their SHA-256 values were measured.
- One extracted AIE CDO partition is 42,880 bytes with a CDO 2.0 header and 10,715 payload words.
- The payload delta is exactly 773 words / 3,092 bytes.
- Bootgen's ordinary CDO import path decodes and re-serializes CDO command sequences before constructing the merged partition.
- The inspected encoder omits comments and applies command-specific encodings.

### Not established

- Exact command-by-command accounting of the 773 words.
- Complete semantic equivalence between the four inputs and merged output.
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
