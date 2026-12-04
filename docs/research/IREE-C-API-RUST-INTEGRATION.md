# IREE AMD-AIE Runtime Integration — C API Audit

**Date:** 2026-12-04  
**Status:** Native Rust adapter implemented behind an opt-in feature; pinned-header compile passes in GitHub Actions; shared runtime link and actual Phoenix dispatch validation pending.  
**IREE AMD-AIE source:** fddfec1be6ceefbdb890079d957947dfa1fe0848  
**IREE submodule:** 26083307b8753a11870b8caf590afea15c9429fa  
**Target:** Phoenix XDNA1 npu1_4col.

## Hardware evidence

The owner executed a BF16 256×256×256 matmul through IREE's explicit amdxdna HAL on the actual Phoenix NPU. The pinned test utility defines max_elements_to_check=0 as checking all elements, and the test passed full element-by-element comparison. This validates the matmul workload, not a ZERO model.

## C API surface

The pinned IREE source exposes the runtime instance, session, call, HAL driver registry, driver, buffer-view and buffer APIs needed by the proposed adapter. Required entry points include:

- iree_runtime_instance_create
- iree_runtime_session_create_with_device
- iree_runtime_session_append_bytecode_module_from_file
- iree_runtime_call_initialize_by_name
- iree_runtime_call_invoke
- iree_hal_driver_registry_try_create
- iree_hal_driver_create_device_by_path

AMD XDNA driver options audited in the pinned source include amdxdna_n_core_rows, amdxdna_n_core_cols, amdxdna_cmd_chain, amdxdna_device_path and amdxdna_power_mode. ZERO must select only amdxdna, /dev/accel/accel0 and 4×4 geometry.

## Local build evidence and blocker

The 2026-12-04 owner inventory confirms the pinned IREE source/submodule, IREE compiler executable, compiler shared library, Phoenix e2e matmul runner and Peano installation. It does not establish that a separately linkable IREE C runtime library exporting the required runtime and HAL symbols is available to Rust. The compiler shared library is not a substitute for the runtime C API.

The previous prerequisite audit could incorrectly treat any library whose filename began with libiree as sufficient. The revised read-only audit now counts the seven required C API symbols, reports the candidate libraries, and separately checks for amdxdna string evidence. It reports BLOCKED unless headers, all required symbols and the driver evidence are present. A string match is only a diagnostic hint, not proof of HAL registration; the final adapter must still initialize the driver at runtime and prove actual NPU dispatch.

The next local build gate is to produce or install a linkable IREE runtime library from the exact pinned source build with the AMD XDNA HAL included, then verify all required exported symbols and registration. Do not link ZERO against libIREECompiler.so and do not infer runtime availability from the e2e runner alone.

## Rust adapter lifecycle

1. Generate bindings from the exact pinned installed IREE headers.
2. Create a runtime instance and explicit amdxdna driver/device for /dev/accel/accel0 with 4×4 geometry.
3. Create one persistent session bound to that device.
4. Load the VMFB once and retain the call object.
5. Allocate/copy input buffers through the IREE device allocator.
6. Invoke serially on one NPU worker.
7. Validate output tensor type, rank, dimensions and byte length; read only the final NPU-selected class ID.
8. Release objects in reverse ownership order.

The session/call must be serialized; ZERO must not start a process or Python interpreter per inference. No other HAL, CPU inference or GPU fallback is permitted.

## Model and buffer requirements

- VMFB target: amd-aie / npu1_4col / amdxdna.
- CPU may provide deterministic audio features.
- Learned operations, confidence/rejection and final argmax/class selection execute on NPU.
- Host receives only the final class ID, never logits.
- Buffer allocation is not proof of dispatch; record completion and golden-output evidence.

## Remaining gates

- [ ] Linkable IREE runtime library with all required C API symbols.
- [ ] Runtime AMD XDNA HAL registration and explicit device creation.
- [ ] Concrete Rust FFI adapter with safe ownership and serialization.
- [ ] Real ZERO VMFB dispatch and output validation on Phoenix.
- [ ] Trained ZERO command model and NPU-side rejection/class selection.
