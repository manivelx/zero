# Claude repository-only session report (2026-12-12)

Scope: static review plus two small hardening fixes in
`tools/zero-model-trainer/src/acceptance.rs`. **Nothing in this session was compiled
or run through `cargo`** (no Rust toolchain or network in the session sandbox), so
the Rust edits and new tests are unverified until you run the PC-side commands below.

## Starting state
- Input was an uploaded archive without `.git`; branch and commit SHA could not be
  confirmed from it. The handoff names `685a4fef507f647101c79afdb6e0336dcf79bd0b`
  as the branch head at publication. Confirm with `git status` / `git log -1`.

## Changes
1. `verify_checksum_manifest`: slicing a manifest line by byte index
   (`&line[..64]`, `[64..66]`) could panic on a non-ASCII line. Now uses
   `str::get`, so such a line is rejected as malformed. Severity: low (panic aborts,
   it does not bypass the gate).
2. `verify_with_policy`: the normalization file was only compared with the
   evaluation result's own `NORMALIZATION_SHA256`. It is now also required to match
   the `normalization` entry the trainer wrote into the training integrity manifest
   (`write_artifact_integrity` already records it). Severity: medium-low (closes a
   swap that stays self-consistent across result, log and checksum files).
3. Tests added: normalization differing from the trained one, integrity manifest
   lacking a normalization entry, non-ASCII checksum line. The test bundle helper now
   writes a `normalization` integrity entry.

## Checks actually run (sandbox)
- `bash -n` on every `scripts/**/*.sh`: pass.
- All six `scripts/tests/*.sh`: pass (acceptance gate, model integrity, Phoenix
  compile gate, provenance response files, AIE2 reference encoding, clang assembler).
- Forbidden-file scan (`*.py`, `*.c*`, `*.h*`, `CMakeLists.txt`, ...): none found.
- Independent Python recomputation of the 7 Wilson reference values in
  `stats.rs`: all match.
- NOT run: `cargo fmt`, `cargo clippy`, `cargo test` (workspace and trainer), and the
  dependency-graph half of `scripts/check-rust-only-policy.sh` (needs `cargo tree`).

## Open findings (not fixed)
- Predictions are not bound to the dataset manifest's test split: acceptance
  recomputes from the predictions' own expected labels, so a bundle covering a
  different or easier sample set would pass if internally consistent. Fix needs
  manifest parsing plus a split-membership check; do it with a compiler available.
- `acceptance.rs` reads artifacts by path after `symlink_metadata`; the handoff says
  descriptors are retained elsewhere at worker start. Not re-audited here.
- Evidence is integrity-only, not signed (already documented in the module).
- CI: `ci.yml` triggers on pull_request, push to main/development. Confirm on GitHub
  why the audit branch head showed no runs.

## Not done / PC-only
v2 retraining, sealed test evaluation, command-model compilation for Phoenix, CPU-vs-NPU
comparison, microphone end-to-end. Live execution remains disabled; no policy was
approved or changed; no recordings requested; no private data included.
