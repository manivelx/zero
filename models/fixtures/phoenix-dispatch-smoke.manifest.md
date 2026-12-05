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

The fixture is a one-dimensional elementwise `linalg.generic` with a real parallel iteration space. The AMD-AIE backend source at the pinned revision routes generic elementwise roots through `general-copy`; `pack-peel` is reserved for recognized matmul-like contraction roots. The previous attempts incorrectly used `pack-peel`, so changing tensor extent could not solve the root-config failure. The Rust smoke adapter validates that all sixteen NPU-returned class IDs agree before reporting the golden result. The general-copy lowering and scalar f32/i32 body still require owner-toolchain compilation and hardware validation.

This fixture is deliberately limited. It verifies VMFB loading, input binding, deterministic NPU dispatch and i32 output readback. It does not contain learned weights, confidence calibration, rejection logic, argmax, microphone features or a production command vocabulary. Passing it must never be reported as trained-model inference or full ZERO acceptance.


## Compile investigation (2026-12-05)

The first general-copy compile reached ObjectFIFO lowering but failed during AMD-AIE tile assignment: `No source or target tiles found` followed by `local tile assignment failed`. No VMFB was produced and the hardware runner was not invoked. The compile script was subsequently aligned with the pinned upstream CPU-comparison harness by enabling control packets, using automatic packet flow and disabling scheduling binding optimization. These settings are a testable configuration correction, not yet a proven resolution.
