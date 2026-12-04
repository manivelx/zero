# Phoenix IREE AMD-AIE smoke

This smoke compiles a deterministic BF16 256×256×256 matrix multiplication for `npu1_4col` and dispatches it only through IREE's `amdxdna` HAL. The runner is invoked with `--max_elements_to_check=0`. At the pinned IREE revision this means compare every output element against the generated reference (the IREE test utility documents zero as “check all elements”).

Required local inputs:
- IREE AMD-AIE source at the reviewed commit `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- Matching IREE install prefix and Peano/LLVM-AIE install prefix.
- Python environment containing PyYAML.
- Phoenix device `1022:1502` at `0000:14:00.1`, bound to `amdxdna`.

Run via `scripts/npu/phoenix-iree-smoke.sh`, or use the complete owner-side sequence `scripts/build/zero-owner-acceptance.sh`.

The test does not use CPU HAL fallback. It proves the matmul workload and full output comparison only; it does not prove ZERO's native Rust IREE adapter, trained command model, audio pipeline or assistant behavior. Preserve the generated log and artifacts under `~/Downloads`.
