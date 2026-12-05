# Phoenix fused matmul + elementwise smoke fixture

**Purpose:** test the pinned AMD-AIE compiler's matmul-elementwise fusion route after the standalone elementwise dispatch fixture failed during upstream ObjectFIFO tile assignment.

This is a deterministic compiler/dispatch fixture, not a trained ZERO model.

## Graph

- Inputs: two 32x32 BF16 matrices and one 32x32 F32 bias matrix.
- Compute: Linalg matmul, accumulating to 32x32 F32.
- Epilogue: Linalg generic adds the 32x32 F32 bias tensor.
- Output: 32x32 F32 scores.

The graph follows the pinned backend's upstream MatmulFullBias test and matmul_bias_MxK_KxN_MxN.mlir template. That test enables matmul-elementwise fusion and uses the pack-peel pipeline. The initial 4x4 compile failed during packet-flow routing; 2x2 with packet-flow strategy `auto` and then `inputs` both hit an AIE arbiter-deadlock verifier error. A 2x2 retry with packet flows and control packets disabled removed that verifier error but failed during DMA channel assignment: `amdaie.connection: no producer DMA channel available` for a connection from a `memref<256xf32, 1>` FIFO to the `memref<32x32xf32>` output FIFO. No VMFB was produced.

The pinned upstream `AMDAIEAssignChannels.cpp` emits this error when `ChannelGenerator::getAndAssignProducerDMAChannel` cannot allocate another MM2S channel on a source tile. The pinned upstream `assign_channels.mlir` includes a deliberate test that exhausts the shim tile's producer channels and expects this exact diagnostic. This points to per-tile DMA channel exhaustion in the generated FIFO/connection topology. The uploaded configured-MLIR report (`zero-phoenix-dma-mlir-full-20261205-092358.txt`) contains only high-level HAL/Linalg IR and the benchmark wrapper; it has no `amdaie.*` tile, ObjectFIFO, connection or DMA-channel operations. Therefore it cannot identify the exhausted tile. The compile harness now enables MLIR pass-by-pass IR printing and writes the intermediate IR tree to the report directory's `mlir-ir/` subdirectory (`--mlir-print-ir-after-all` and `--mlir-print-ir-tree-dir`). Re-run the same pinned compile without changing graph, geometry, packet-flow or control-packet settings, then inspect the last IR snapshots before `AMDAIEAssignChannels` fails. The failing FIFO is in memory space 1, so do not assume the three external inputs are the cause.

Upstream references:
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/build_tools/ci/cpu_comparison/run.py
- https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/build_tools/ci/cpu_comparison/matmul_template/matmul_bias_MxK_KxN_MxN.mlir

## Compile

Run scripts/research/compile-phoenix-fused-matmul-fixture.sh with the pinned AMD-AIE source, IREE install and Peano install directories.

The script is compile-only. It does not open /dev/accel, run IREE runtime APIs, or submit NPU work.

The first owner compile at 4x4 core geometry reached AIE core generation but failed while converting packet flows to AMSELs/rules; the AIE device could not create a valid routing configuration. No VMFB was produced. The retry constrains the same graph to 2x2 cores, matching the pinned upstream NPU1_4COL 32x32 BF16-to-F32 matmul geometry, but failed with `Potential arbiter deadlock detected`. The next bounded retry keeps 2x2 geometry and disables packet flows and control packets. This is a compiler-routing diagnostic, not an assumed fix.

## Acceptance boundary

A successful compile only establishes that the fused graph lowers to a VMFB. A subsequent Rust runtime test must still prove VMFB load, all three input bindings, NPU dispatch and output readback. This graph is not trained, does not implement confidence/rejection or class selection, and must not be treated as ZERO model acceptance.
