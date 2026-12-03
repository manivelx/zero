# ZERO PDIR FlatBuffer reader

Date: 2026-12-03  
Schema source: `nod-ai/iree-amd-aie@fddfec1be6ceefbdb890079d957947dfa1fe0848`  
Schema: `runtime/src/iree-amd-aie/schemas/pdi_executable_def.fbs`  
Status: **host-only parser implemented and validated against the owner-generated Phoenix PDIR artifact**

## Scope

The new `zero-pdir` crate reads a raw PDIR FlatBuffer. It is dependency-free, forbids unsafe Rust, applies bounds checks to offsets and vector lengths, and preserves PDI payloads as opaque bytes. It exposes entry-point names, PDI mappings and bytes, instruction runlists, reconfiguration runlists, and host patch runlists.

It does not currently read ZIP/VMFB containers. It does not extract members, interpret firmware semantics, construct executable images, submit commands, or access the NPU. VMFB ZIP extraction remains a separate follow-up, preferably implemented in Rust after the raw PDIR reader is validated.

## Schema mapping

The reader follows the pinned FlatBuffers schema field order:

| Slot | Field | Parsed representation |
|---:|---|---|
| 0 | `entry_points` | UTF-8 entry-point names |
| 1 | `pdi_indices` | signed indices; `-1` means no PDI |
| 2 | `pdis` | opaque PDI byte strings |
| 3 | `asm_instr_runlist_indices` | signed indices; `-1` means no instruction runlist |
| 4 | `asm_instr_runlists` | entry point → run → u32 words |
| 5 | `reconf_data_runlist_indices` | signed indices; `-1` means no reconfiguration |
| 6 | `reconf_data_runlists` | reconfiguration runlist → run → u32 words |
| 7 | `patch_runlists` | runlist → run → flat triples |

Patch runs are checked to contain a multiple of three words, matching the schema comment's `(offset, arg_idx, arg_plus)` representation. Index vectors are checked against the entry-point count and their target vectors. Patch runlist and per-run counts are checked against instruction runlists.

## Host-side command

After extracting the PDIR member from the VMFB into a raw file:

```bash
cargo run -p zero-pdir --example inspect-pdir -- /path/to/executable.pdir
```

The inspector reports entry points, PDI sizes, instruction word counts, reconfiguration runs, and patch triple counts. It ends with an explicit structural-only status.

## Verification boundary

The crate has malformed-input and index-validation unit tests. On 2026-12-03, the owner extracted the 45,112-byte PDIR member from `output-compile/phoenix_matmul.vmfb` and ran the Rust inspector successfully. It reported one entry point, one 43,216-byte PDI, one instruction run containing 376 u32 words, no reconfiguration runs, and one patch run containing 36 words (12 triples). The extracted PDIR SHA-256 was `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`.

A successful structural parse will establish only that the selected PDIR schema fields can be safely traversed and that their declared mappings and lengths are internally consistent. It does not establish firmware acceptance or NPU execution. The subsequent PDIR/TXN integration is tracked in `PHOENIX-PDIR-TXN-INTEGRATION.md`.
