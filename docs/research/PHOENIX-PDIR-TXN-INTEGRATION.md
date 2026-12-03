# ZERO Phoenix PDIR/TXN cross-validation

Date: 2026-12-03  
Scope: host-only structural validation of compiler-produced Phoenix executable metadata  
Hardware access: none

## Purpose

The `zero-phoenix-artifact` crate joins the existing read-only `zero-pdir` and `zero-aie-txn` parsers. It selects a PDIR entry point, resolves its PDI and instruction-runlist indices, parses each instruction run as a complete Phoenix TXN v0.1 stream, and checks every PDIR patch byte offset for four-byte alignment and an in-bounds u32 word.

It reports operation counts by supported TXN record type and patch-triple counts. Patch argument indices and effects remain opaque. The crate does not claim that the patch triples have firmware-approved semantics, does not build a device image, and does not access the NPU.

## Owner artifact validated

The owner-generated VMFB is:

`~/Downloads/zero-npu-lab/phoenix/output-compile/phoenix_matmul.vmfb`

Its ZIP member `matmul_64x64_64xbf16__dispatch_0_amdaie_pdi_fb.fb` was extracted to `/tmp/zero-phoenix.pdir`.

Observed artifact facts:

- PDIR size: 45,112 bytes.
- PDIR SHA-256: `224f46842dd731d78065ec1506caccdceca2bbb1f6565275b958e947be444037`.
- Entry point: `matmul_64x64_64xbf16__dispatch_0_matmul_64_0`.
- PDI payload: 43,216 bytes.
- Instruction runlist: one run, 376 u32 words (1,504 bytes).
- Patch runlist: one run, 36 words (12 triples).

The Rust `zero-pdir` inspector successfully parsed this exact extracted PDIR and reported structural checks PASS. The TXN parser was separately run by the owner against the corresponding 1,504-byte `.npu_inst.txt` artifact and reported 39 operations with exact end-of-stream.

## Integrated validation

Run the integrated inspector after extracting the PDIR member:

```bash
cargo run -p zero-phoenix-artifact --example inspect-phoenix-pdir -- /tmp/zero-phoenix.pdir
```

The integration parses each instruction run with `TxnStream` and validates each patch offset as an aligned, in-bounds u32 location. Unit tests cover a valid TXN/patch mapping, unaligned and out-of-range offsets, malformed TXN, and invalid entry-point selection.

A successful integrated run proves structural compatibility between the selected PDIR entry point, TXN run and patch offsets only. It does not prove that the PDI is accepted by firmware, that argument indices or patch semantics are correct, or that the NPU executes the workload.
