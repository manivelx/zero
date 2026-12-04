# IREE AMD-AIE Runtime Integration — C API Audit

**Date:** 2026-12-04  
**Status:** C API surface and driver-creation path audited against the exact IREE submodule commit; Rust adapter not yet implemented.  
**IREE AMD-AIE source:** `fddfec1be6ceefbdb890079d957947dfa1fe0848`  
**IREE submodule (`third_party/iree`):** `26083307b8753a11870b8caf590afea15c9429fa`  
**Target:** Phoenix XDNA1 `npu1_4col`.

## Hardware evidence

The owner has executed a BF16 256×256×256 matmul through IREE's explicit `amdxdna` HAL on the actual Phoenix NPU. The e2e runner returned `RESULT=PASS`, `NPU_EXECUTION=SUCCESS`, exit 0. At the pinned IREE source revision, `tools/testing/e2e/test_utils.c` documents that `--max_elements_to_check=0` checks all tensor elements. The owner's run therefore performed full element-by-element comparison against the generated reference and passed. It is not a ZERO model inference test.

## Confirmed C API surface at the pinned IREE revision

The pinned IREE source exposes the following headers:
- `runtime/src/iree/runtime/api.h`
- `runtime/src/iree/runtime/instance.h`
- `runtime/src/iree/runtime/session.h`
- `runtime/src/iree/runtime/call.h`
- `runtime/src/iree/hal/driver_registry.h`
- `runtime/src/iree/hal/driver.h`

The runtime API includes:
- `iree_runtime_instance_options_initialize`
- `iree_runtime_instance_options_use_all_available_drivers`
- `iree_runtime_instance_create`
- `iree_runtime_instance_driver_registry`
- `iree_runtime_session_create_with_device`
- `iree_runtime_session_append_bytecode_module_from_file`
- `iree_runtime_session_lookup_function`
- `iree_runtime_session_call`
- `iree_runtime_call_initialize_by_name`, `iree_runtime_call_inputs_push_back_buffer_view`, `iree_runtime_call_invoke`, `iree_runtime_call_outputs_pop_front_buffer_view`, `iree_runtime_call_reset`, and `iree_runtime_call_deinitialize`

The HAL driver API includes:
- `iree_hal_driver_registry_try_create` — create the named driver from the runtime instance's registry.
- `iree_hal_driver_create_device_by_path` — create a device with explicit driver name, path and key/value parameters.
- `iree_hal_driver_release` and `iree_hal_device_release` — explicit lifetime management.

The allocator is a public `iree_allocator_t` value; `iree_allocator_system()` is an inline helper in the pinned header. Opaque runtime, driver, device, session and buffer-view handles must remain opaque pointers in Rust bindings. Public C struct layouts must come from generated bindings for this exact header revision, not hand-written guesses.

## Confirmed AMD XDNA HAL parameters

At the pinned IREE AMD-AIE source, `runtime/src/iree-amd-aie/driver/amdxdna/driver.cc` parses:
- `amdxdna_n_core_rows`
- `amdxdna_n_core_cols`
- `amdxdna_cmd_chain`
- `amdxdna_device_path`
- `amdxdna_power_mode`

The registration module documents `amdxdna_device_path` as the DRM accelerator path (example `/dev/accel/accel0`). The Phoenix test runner uses the `amdxdna` driver and explicit 4×4 core geometry. The Rust adapter must pass only this driver and the explicit `/dev/accel/accel0` path; it must not enumerate a different provider or retry another HAL. The device creation call should use the explicit driver path API with the parsed key/value options, rather than guessing an unverified URI encoding.

## Intended Rust adapter lifecycle

1. Generate Rust FFI bindings from the exact installed IREE headers matching submodule commit `26083307b8753a11870b8caf590afea15c9429fa`.
2. Initialize runtime instance options and register the available drivers in the instance.
3. Create the IREE runtime instance.
4. Obtain its driver registry and call `iree_hal_driver_registry_try_create` with exactly `amdxdna`.
5. Create a device through `iree_hal_driver_create_device_by_path`, explicitly passing the Phoenix accelerator path and 4×4 geometry parameters.
6. Create one runtime session bound to that device.
7. Load the VMFB once with `iree_runtime_session_append_bytecode_module_from_file`.
8. Initialize a reusable call by fully-qualified function name and retain the call object for the worker lifetime.
9. Allocate/copy input views through the IREE device allocator; append them to the call and invoke on one serialized NPU worker.
10. Pop the output view, validate rank, dimensions, element type and byte length, then read only the final NPU-selected class ID.
11. Reset/reuse call state and buffers where safe; release views, call, session, device, driver and instance in reverse ownership order.

The session and call are documented as thread-compatible, not freely concurrent. ZERO will serialize access through one dedicated worker. Reuse instance/session/device and buffers; do not launch a process or Python interpreter per inference.

For tensor I/O, the pinned IREE C API provides `iree_hal_buffer_view_allocate_buffer_copy` for constructing an input view from a host byte span, `iree_runtime_call_inputs_push_back_buffer_view` to retain it in the call, `iree_runtime_call_invoke` for synchronous dispatch, `iree_runtime_call_outputs_pop_front_buffer_view` for output ownership transfer, `iree_hal_buffer_view_buffer` to obtain the backing buffer, and `iree_hal_buffer_map_read` for synchronous output readback. The adapter must validate view rank, dimensions, element type and byte length before copying a class ID. The buffer-view helper and buffer read APIs are defined in `runtime/src/iree/hal/buffer_view_util.h` and `runtime/src/iree/hal/buffer.h` at the pinned IREE revision.

## Rust binding and build strategy

The repository now includes `crates/zero-iree-sys`, an optional generated-bindings crate. Its default feature set is dependency-free and CI-safe. Enabling `native-iree` invokes the external `bindgen` CLI against the pinned local headers using `ZERO_IREE_INCLUDE_DIRS`; the generated wrapper header and bindings live only under Cargo's `OUT_DIR`. The owner acceptance script attempts this binding-generation check when `bindgen` and the pinned IREE headers are present. This scaffold generates declarations only; it does not yet link the runtime or implement the native adapter.


- Keep all unsafe FFI in a dedicated adapter crate.
- Generate bindings from the pinned local headers; do not hand-copy opaque struct layouts.
- Link only against the matching IREE runtime libraries that include the AMD XDNA HAL.
- Do not add CPU execution providers or generic fallback selection.
- Build/test the policy and product contracts without requiring IREE on CI; gate native linking/integration tests behind explicit local IREE build paths.
- Verify the local headers and runtime shared libraries belong to the same build before enabling the adapter.

## Model and buffer requirements

- VMFB target must be `amd-aie`, `npu1_4col`, `amdxdna`.
- CPU may supply deterministic audio features.
- Every learned operation, confidence/rejection calculation and argmax/final class selection must be in the NPU graph.
- Host receives only a final small class/intent ID; it must not reconstruct logits or select the class.
- Buffer allocation/copy alone is not proof of NPU dispatch; preserve dispatch completion and output-validation evidence.

## Remaining blockers

- The owner's exact IREE headers and matching runtime library paths must be verified from the local build.
- The runtime library must be shown to contain/register the AMD XDNA HAL in the exact installed binary.
- The generated bindings and native Rust adapter still need implementation and compile/link validation. The audited call/buffer-view helper sequence is now pinned.
- The adapter must load a deterministic VMFB, execute a real NPU dispatch and validate output on the owner's firmware 1.5.2.380.
- No trained ZERO command model currently exists in the repository inventory.

## Source references

- Pinned IREE submodule: https://github.com/iree-org/iree/tree/26083307b8753a11870b8caf590afea15c9429fa
- Pinned AMD XDNA driver: https://github.com/nod-ai/iree-amd-aie/tree/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna
- Pinned AMD XDNA driver options: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna/driver.cc
- IREE runtime API: https://github.com/iree-org/iree/tree/26083307b8753a11870b8caf590afea15c9429fa/runtime/src/iree/runtime
- IREE HAL driver API: https://github.com/iree-org/iree/tree/26083307b8753a11870b8caf590afea15c9429fa/runtime/src/iree/hal

## Explicit non-claims

No native Rust FFI adapter has been implemented or built. No trained ZERO command model has been compiled or executed. The successful owner-side hardware run is a numerically validated matmul smoke, not voice-model inference. This document records the verified C API surface and implementation plan; it is not runtime integration acceptance.
