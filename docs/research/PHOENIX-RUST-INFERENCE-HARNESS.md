# Phoenix Rust inference harness

The `zero-iree-runtime` example `phoenix-infer` is the first executable acceptance seam between the native Rust IREE adapter and a future ZERO classifier VMFB. It initializes the strict Phoenix backend, loads one named VMFB entry point, dispatches one fixed-size input vector, and prints only the NPU-returned class ID.

## Build prerequisites

The owner acceptance flow must first build and install the pinned shared IREE runtime, with the `amdxdna` HAL enabled. The repository's native headers and runtime pins must match the configured owner lab.

Build the executable on the owner's CachyOS system:

```bash
export ZERO_IREE_INCLUDE_DIRS="$HOME/Downloads/zero-npu-lab/phoenix/source/third_party/iree/runtime/src:$HOME/Downloads/zero-npu-lab/phoenix/source/iree-build/runtime/src"
export ZERO_IREE_LIB_DIR="$HOME/Downloads/zero-npu-lab/phoenix/iree-install/lib"
cargo build -p zero-iree-runtime --example phoenix-infer --features native-iree --locked
```

## Invocation

The input file is a raw little-endian f32 vector with exactly `feature-count * 4` bytes:

```bash
cargo run -p zero-iree-runtime --example phoenix-infer --features native-iree --locked -- \
  --vmfb /absolute/path/to/classifier.vmfb \
  --entry-point module.zero_command_classifier \
  --input-f32le /absolute/path/to/golden-input.f32le \
  --feature-count 1600 \
  --class-count 9
```

The dimensions and entry point above are illustrative only; they must come from the accepted model manifest and its golden-vector bundle. Do not use a random or fabricated input as a model correctness test.

A successful run prints `ZERO_PHOENIX_INFER=PASS`, the fixed target and `NPU_CLASS_ID`. Errors fail closed. The executable does not implement a CPU/GPU fallback and does not expose logits or perform host-side argmax.

## Acceptance limitations

This harness is an integration tool, not a trained model and not proof that an arbitrary VMFB obeys the model contract. The booleans in the Rust contract are assertions supplied by the caller; model graph inspection, compiler placement evidence, golden-vector comparison and full command-model evaluation remain mandatory. It also does not yet connect microphone capture, VAD/features, command routing or Linux skills.

The first hardware run must use a deterministic, independently checked fixture VMFB and a known golden input/class pair. Only after that succeeds should the harness be used with a trained command model.


## Deterministic dispatch smoke fixture

A separate test-only fixture is provided at `models/fixtures/phoenix-dispatch-smoke.mlir`. It performs an input-dependent f32 comparison and i32 class selection inside one `linalg.generic` region. It is intentionally **not a trained model** and has no learned weights, confidence calibration, rejection logic or argmax. The dedicated `phoenix-dispatch-smoke` Rust example bypasses the production model contract specifically so this limited test cannot be mistaken for classifier acceptance.

Golden cases:
- sixteen f32 values of 0.75 -> sixteen i32 values, all class ID 2;
- sixteen f32 values of 0.25 -> sixteen i32 values, all class ID 8.

Compile it without touching the device:

```bash
bash scripts/research/compile-phoenix-dispatch-fixture.sh \
  "$HOME/Downloads/zero-npu-lab/phoenix/source" \
  "$HOME/Downloads/zero-npu-lab/phoenix/iree-install" \
  "$HOME/Downloads/zero-npu-lab/phoenix/peano/llvm-aie"
```

The source argument is the parent AMD-AIE checkout at `phoenix/source` (the directory containing `third_party/iree`). The Peano path shown is the owner's previously verified LLVM-AIE install. The compile script enforces the AMD-AIE/IREE/Peano pins and writes a report directory under `~/Downloads`. It does not open `/dev/accel` or run inference.

Then run the hardware dispatch smoke on Phoenix:

```bash
bash scripts/npu/run-phoenix-dispatch-smoke.sh \
  "$HOME/Downloads/zero-phoenix-dispatch-fixture-<timestamp>"
```

The hardware runner builds the native Rust example, verifies shared IREE library resolution, and submits both golden inputs through the explicit `amdxdna` runtime. A pass establishes only VMFB load, input binding, dispatch and class-ID output agreement for this tiny deterministic fixture. It does **not** establish learned inference or full ZERO acceptance.
