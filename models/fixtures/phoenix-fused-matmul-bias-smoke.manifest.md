# Phoenix fused matmul + elementwise smoke fixture

**Purpose:** test the pinned AMD-AIE compiler's matmul-elementwise fusion route after the standalone elementwise dispatch fixture failed during upstream ObjectFIFO tile assignment.

This is a deterministic compiler/dispatch fixture, not a trained ZERO model.

## Graph

- Inputs: two 32x32 BF16 matrices and one 32x32 F32 bias matrix.
- Compute: Linalg matmul, accumulating to 32x32 F32.
- Epilogue: Linalg generic adds the 32x32 F32 bias tensor.
- Output: 32x32 F32 scores.

The graph follows the pinned backend's upstream MatmulFullBias test and matmul_bias_MxK_KxN_MxN.mlir template. That test enables the matmul-elementwise-fusion flag and uses the default pack-peel pipeline. The first local attempt used packet-flow auto and hit an AIE arbiter-deadlock verifier error. The next probe uses input-only packet flow (`--iree-amdaie-packet-flow-strategy=inputs`), leaving kernel outputs on circuit routing. This follows the pinned backend's packet-flow strategy enum and upstream PR #1170, which disabled packet flow on kernel outputs because output flows can share arbiters and deadlock during DMA loop subsumption.

Upstream references:
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/build_tools/ci/cpu_comparison/run.py
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/build_tools/ci/cpu_comparison/matmul_template/matmul_bias_MxK_KxN_MxN.mlir

## Compile

Run scripts/research/compile-phoenix-fused-matmul-fixture.sh with the pinned AMD-AIE source, IREE install and Peano install directories.

The script is compile-only. It does not open /dev/accel, run IREE runtime APIs, or submit NPU work.

The first owner compile at 4x4 core geometry reached AIE core generation but failed while converting packet flows to AMSELs/rules; the AIE device could not create a valid routing configuration. No VMFB was produced. The retry constrains the same graph to 2x2 cores, matching the pinned upstream NPU1_4COL 32x32 BF16-to-F32 matmul geometry, but failed with `Potential arbiter deadlock detected`. The next bounded retry keeps 2x2 geometry and changes only packet flow from `auto` to `inputs`. This is a compiler-routing diagnostic, not an assumed fix.

## Acceptance boundary

A successful compile only establishes that the fused graph lowers to a VMFB. A subsequent Rust runtime test must still prove VMFB load, all three input bindings, NPU dispatch and output readback. This graph is not trained, does not implement confidence/rejection or class selection, and must not be treated as ZERO model acceptance.
