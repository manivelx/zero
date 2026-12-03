# ZERO Phoenix artifact inspector

The Rust-only `zero-artifact-inspect` binary performs offline structural inspection of a raw PDIR FlatBuffer. It uses the same bounded PDIR/TXN parsers and artifact cross-checks as the `zero-phoenix-artifact` library.

## Build and run

From the repository root:

```sh
cargo run --locked -p zero-phoenix-artifact --bin zero-artifact-inspect -- /path/to/executable.pdir
```

An optional second argument selects the entry-point ordinal (default: `0`):

```sh
cargo run --locked -p zero-phoenix-artifact --bin zero-artifact-inspect -- /path/to/executable.pdir 0
```

The input must be the raw PDIR FlatBuffer, not the PDI firmware payload by itself. The inspector reports the selected entry point, PDI mapping and size, CU function, instruction-run operation counts, BLOCKWRITE address diagnostics, and whether the optional PDIR host patch table was present and validated.

## Safety boundary

This is offline, host-only parsing. It does not create BOs or hardware contexts, configure a CU, issue firmware commands, submit `EXEC_CMD`, or execute the NPU. A successful report establishes structural and compiler-artifact consistency for the supported subset only; it does not prove firmware acceptance, full TXN semantics, or execution safety.
