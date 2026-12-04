# IREE AMD-AIE Runtime Integration — C API Audit

**Date:** 2026-12-04  
**Status:** API path researched; no Rust adapter implemented or executed yet.  
**Target:** IREE AMD-AIE pinned source candidate `fddfec1be6ceefbdb890079d957947dfa1fe0848`, Phoenix `npu1_4col`.

## Confirmed API structure

IREE exposes a C runtime API in `iree/runtime/api.h`, which aggregates:
- `iree/base/api.h`
- `iree/hal/api.h`
- `iree/vm/api.h`
- `iree/runtime/call.h`
- `iree/runtime/instance.h`
- `iree/runtime/session.h`

The high-level runtime supports one long-lived instance, a session containing loaded modules, and reusable calls. The API documentation recommends sharing instances/sessions to reuse caches and device resources. Sessions are thread-compatible rather than freely concurrent; one worker should serialize use of the NPU session.

## Explicit AMD XDNA device selection

Do not use an implicit default device or an all-device fallback. The IREE AMD-AIE plugin registers an `amdxdna` HAL driver. Its driver code parses these device parameters:
- `amdxdna_n_core_rows`
- `amdxdna_n_core_cols`
- `amdxdna_cmd_chain`
- `amdxdna_device_path`
- `amdxdna_power_mode`

The generic HAL API supports a device URI of the form `driver://path?params`. The intended Rust adapter should create the IREE runtime instance with available drivers registered, then explicitly create a device URI using the `amdxdna` driver and the validated 4×4 Phoenix compute geometry. The exact URI syntax and parameter propagation must be verified against the pinned IREE source/build before implementation. If device creation fails, return an error; never try `local-task`, `local-sync` or another HAL.

The upstream IREE AMD-AIE e2e runner passes `--device=amdxdna` and explicit `--amdxdna_n_core_rows=4` / `--amdxdna_n_core_cols=4` on the Phoenix path. The smoke script uses that same runner contract.

## Intended C API lifecycle

1. Initialize `iree_runtime_instance_options_t`.
2. Register available drivers in the instance.
3. Create one `iree_runtime_instance_t`.
4. Create the explicitly selected `amdxdna` HAL device with validated geometry.
5. Create one `iree_runtime_session_t` bound to that device.
6. Load the compiled VMFB model once with `iree_runtime_session_append_bytecode_module_from_file`.
7. Resolve the exported model entry point once with `iree_runtime_session_lookup_function` or `iree_runtime_call_initialize_by_name`.
8. Allocate/copy input buffer views through the session's IREE device allocator.
9. Invoke the reusable `iree_runtime_call_t`; obtain the output buffer view.
10. Validate output shape/type/size, copy only the final small NPU-selected class ID to ZERO, and reuse buffers/call state.
11. Release buffers, call, session, device and instance in a well-defined reverse order.

## Rust binding strategy

Preferred integration is a small Rust crate isolating all unsafe FFI:
- Bind against the exact headers installed by the pinned IREE AMD-AIE build.
- Use bindgen or generated bindings tied to that exact header revision; do not hand-copy opaque struct layouts.
- Link only to the exact IREE runtime libraries produced with the `amdxdna` external HAL.
- Make runtime initialization fail if the AMD XDNA driver is not registered.
- Do not load or enable CPU execution providers for model graphs.
- Keep one dedicated NPU worker thread because the IREE runtime session is thread-compatible, not generally thread-safe.
- Reuse instance, device, session, executable cache and buffers. Avoid a process or Python interpreter per inference.

## Buffer and placement requirements

- Model VMFB must be compiled for `amd-aie`, `npu1_4col`, and `amdxdna`.
- Input features may be copied to device buffers; deterministic preprocessing remains CPU-allowed.
- Every learned operation, including confidence/rejection/argmax/final class selection, must be in the compiled NPU graph.
- The host must not reconstruct logits or choose the class. It may read a small final class/intent ID.
- Device-buffer allocation/copy success alone is not evidence of NPU execution. Preserve runtime dispatch and completion evidence.

## Unresolved items before implementation

- Confirm the exact IREE submodule commit and build identity in the owner's existing local tree.
- Confirm installed C headers and exported shared-library names from that build.
- Confirm the `amdxdna` HAL is present in the runtime registry and that the exact device URI parameter syntax works.
- Verify the HAL's actual buffer memory behavior and output mapping for the pinned release.
- Verify the IREE runtime C API headers match the local binary build.
- Prove successful dispatch on firmware 1.5.2.380 before treating the path as supported.

## Source references

- IREE C API: https://iree.dev/reference/bindings/c-api/
- IREE runtime instance/session/call API: https://github.com/iree-org/iree/tree/main/runtime/src/iree/runtime
- IREE AMD-AIE pinned driver: https://github.com/nod-ai/iree-amd-aie/tree/fddfec1be6ceefbdb890079d957947dfa1fe0848/runtime/src/iree-amd-aie/driver/amdxdna
- IREE AMD-AIE pinned matmul e2e runner: https://github.com/nod-ai/iree-amd-aie/blob/fddfec1be6ceefbdb890079d957947dfa1fe0848/build_tools/ci/run_matmul_test.sh

## Explicit non-claims

No Rust FFI crate has been implemented or built. No IREE runtime C API device was created on the owner's host by this research. No model or inference was executed. This document is an API integration plan, not a runtime acceptance result.
