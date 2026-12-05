# Phoenix deterministic dispatch fixture

- Fixture ID: `zero-phoenix-dispatch-smoke-v1`
- Kind: deterministic compiler/runtime dispatch smoke test; **not a trained model**
- Target: `amd-aie` / `npu1_4col` / `amdxdna`
- Entry point: `module.zero_dispatch_fixture`
- Input: one little-endian IEEE-754 f32 value, shape `[1]`
- Output: one i32 class ID, shape `[1]`
- Graph operation: input-dependent compare and select inside `linalg.generic`
- Rule: input > 0.5 returns class ID 2; input <= 0.5 returns class ID 8
- Golden input A: 0.75 -> class ID 2
- Golden input B: 0.25 -> class ID 8
- Class count: 9

This fixture is deliberately limited. It verifies VMFB loading, input binding, a deterministic NPU dispatch and i32 output readback. It does not contain learned weights, confidence calibration, rejection logic, argmax, microphone features or a production command vocabulary. Passing it must never be reported as trained-model inference or full ZERO acceptance.
