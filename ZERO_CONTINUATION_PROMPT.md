# ZERO continuation prompt

Use this repository as the source of truth:
https://github.com/manivelx/zero
Branch: `audit/reviewed-fixes`

Start by reading `PROJECT_STATUS.md`, then inspect the current branch, recent commits, CI/workflow results, and the actual source files. Continue from the exact repository state; do not rely on stale chat summaries or assume a patch is committed merely because it was applied locally.

Claude's `zero-logreg-diagnostic(1).patch` (the numbered revision, not the older patch) has now been applied to `audit/reviewed-fixes`; its source integration commit is `b22a643891042aad2b8d53dd7693fc1811b0b517`. Audit the resulting code and verify tests/CI rather than re-applying the patch. The owner has explicitly authorized direct GitHub commits and replacement of local working copies when needed; preserve unrelated history and do not force-push.

Continue the remaining work in this order:
1. Audit the logistic-regression diagnostic implementation and its train/CV/validation/test data boundaries.
2. Ensure validation data is not used for cross-validation or hyperparameter selection and is scored only in the intended final validation step.
3. Check and fix any current Clippy findings based on exact source locations; do not make broad speculative Vec-to-array edits.
4. Run formatting, all Rust tests, and Clippy; capture exact outputs and commit the verified results/status.
5. Revisit the known IREE AMD-AIE 1x16x640 matmul zero-pack/M0 issue and bias constant handling against the pinned Phoenix toolchain.
6. Prepare the exact owner-side commands for compiling VMFB and running the real microphone test on the AMD Phoenix XDNA1 NPU. Do not claim these tests passed unless the owner has run them and supplied evidence or an available connected environment has actually run them.
7. Keep the project fail-closed, Rust-only, NPU-only for learned inference, with no CPU/GPU inference fallback and no unconfirmed live actions.

The project is not complete until the generated model compiles to VMFB and real microphone inference is verified on the Phoenix NPU. Do not stop after unit tests. Work through all tasks that can be completed remotely, commit meaningful progress to this branch, update `PROJECT_STATUS.md` after each milestone, and stop only when physical PC/NPU testing is required.

Never give Rust source code as terminal input. Provide source changes as repository commits or proper patch files. When a PC command is needed, provide a complete, Fish-compatible command/script and clearly state what evidence to return.

At the end of each work session, report:
- current branch and commit SHA;
- files changed;
- exact checks run and pass/fail results;
- remaining blockers;
- whether the next step requires the owner's PC/NPU.
