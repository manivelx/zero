# Phoenix deterministic dispatch fixture

- Fixture ID: `zero-phoenix-dispatch-smoke-v2`
- Kind: deterministic compiler/runtime dispatch smoke test; **not a trained model**
- Target: `amd-aie` / `npu1_4col` / `amdxdna`
- Entry point: `module.zero_dispatch_fixture`
- Input: sixteen little-endian IEEE-754 f32 values, shape `[16]`
- Output: sixteen i32 class IDs, shape `[16]`
- Graph operation: input-dependent compare and select in a 16-element parallel `linalg.generic`
- Rule: each input > 0.5 returns class ID 2; each input <= 0.5 returns class ID 8
- Golden input A: sixteen values of 0.75 -> sixteen class IDs, all 2
- Golden input B: sixteen values of 0.25 -> sixteen class IDs, all 8
- Class count: 9

The vector extent is intentionally greater than one. The initial one-element fixture was scalarized during the pack-peel pipeline and reached an unsupported zero-dimensional `linalg.generic` root configuration. This revision keeps a real parallel iteration space. The Rust smoke adapter validates that all sixteen NPU-returned class IDs agree before reporting the golden result.

This fixture is deliberately limited. It verifies VMFB loading, input binding, deterministic NPU dispatch and i32 output readback. It does not contain learned weights, confidence calibration, rejection logic, argmax, microphone features or a production command vocabulary. Passing it must never be reported as trained-model inference or full ZERO acceptance.
