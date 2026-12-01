# ZERO Rust/XRT C API Feasibility — PoC-0 Source Audit

Date: 2026-12-01
Status: PARTIAL — source-backed execution-path gap identified; no target-host execution test
Target: Ryzen 7 8700F / AMD XDNA1 Phoenix / kernel 6.18.65-1-cachyos-lts
Decision scope: whether Rust can use the XRT C ABI directly for the current MLIR_AIE overlay execution flow without a ZERO-authored C++ shim.

## Executive result

**L0 (Rust FFI → XRT C API) is not currently supported as the execution path for the MLIR_AIE overlay flow examined here.** The C API exposes device, buffer, PL-kernel and legacy AIE-graph entry points. The concrete Phoenix overlay path used by the inspected Rust reference project instead requires the modern sequence:

1. construct/load an `xrt::xclbin`;
2. call `xrt::device::register_xclbin`;
3. create `xrt::hw_context`;
4. create `xrt::kernel(context, "MLIR_AIE")`;
5. allocate context-associated BOs, bind arguments and run the kernel.

The inspected XRT 2.21.75 headers expose those modern `hw_context` and `kernel` interfaces as C++ classes. The legacy C API has `xrtDeviceLoadXclbinFile`, `xrtPLKernelOpen`, `xrtRun*` and AIE graph functions, but no matching C entry points for the `register_xclbin + hw_context + kernel(ELF/MLIR_AIE)` sequence. The RLX shim's source comments additionally report that its plain C API `load_axlf` route returns “Operation not supported” on `amdxdna`. That is third-party implementation evidence, not a reproduction on the ZERO host.

This is a **no-go for L0 as the current MLIR_AIE kernel-overlay executor**, not proof that every XRT C API function is unusable. The C graph API exists and may support a different graph-style artifact flow; that alternative has not been shown to execute ZERO's intended overlay.

**Next Rust-only execution candidate: L2 direct `amdxdna` ioctls.** This is not yet a go decision. The inspected RLX direct backend reports that its Phoenix command path is parked because firmware accepted submissions but did not complete them. Importantly, that code documents an ABI taken from kernel 7.0, while ZERO's host is on 6.18.65. We must compare and implement against the exact 6.18.65 UAPI and kernel implementation rather than porting the RLX code verbatim.

No XRT package was installed, no build was run, and no system or driver state was changed during this source audit.

## 1. XRT C API surface inspected

Source ref: XRT `2.21.75`.

Headers inspected:
- `src/runtime_src/core/include/xrt/deprecated/xrt.h`
- `src/runtime_src/core/include/xrt/xrt_device.h`
- `src/runtime_src/core/include/xrt/xrt_bo.h`
- `src/runtime_src/core/include/xrt/xrt_kernel.h`
- `src/runtime_src/core/include/xrt/xrt_graph.h`
- `src/runtime_src/core/include/xrt/xrt_hw_context.h`

Key C ABI declarations include:
- Device: `xrtDeviceOpen`, `xrtDeviceOpenByBDF`, `xrtDeviceClose`.
- Image: `xrtDeviceLoadXclbin`, `xrtDeviceLoadXclbinFile`, `xrtDeviceLoadXclbinHandle`, `xrtDeviceLoadXclbinUUID`, `xrtDeviceGetXclbinUUID`.
- PL kernel/run: `xrtPLKernelOpen`, `xrtKernelClose`, `xrtKernelArgGroupId`, `xrtKernelRun`, `xrtRunOpen`, `xrtRunSetArg`, `xrtRunStart`, `xrtRunWait`, `xrtRunWaitFor`, `xrtRunState`, `xrtRunClose`.
- AIE graph: `xrtGraphOpen`, `xrtGraphRun`, `xrtGraphWaitDone`, `xrtGraphClose`, plus graph control functions.
- Buffer APIs are declared in the XRT C headers and expose legacy device-associated BO allocation/map/sync operations.

The C API declarations do not expose a hardware-context handle or an API equivalent to `xrt::device::register_xclbin`, `xrt::hw_context` construction, or `xrt::kernel(const xrt::hw_context&, ...)`.

The C++ `xrt::graph` API has both a device/xclbin constructor and a hardware-context constructor. The C `xrtGraphOpen(device, uuid, name)` path opens a graph through the device/xclbin route. It is not evidence that the separate MLIR_AIE ELF-kernel path is available through C.

## 2. Reference executor examined (RLX)

Reference commit: `MIT-RLX/rlx@f0ed6eda6d319d8acf20c9b98c2ae35cf299ee74`.

Files inspected:
- `crates/backends/rlx-xdna/csrc/xrt_gemm_shim.cpp`
- `crates/backends/rlx-xdna/src/npu_gemm.rs`
- `crates/backends/rlx-xdna/src/direct.rs`
- `crates/backends/rlx-xdna/tools/OVERLAY_COMPILE.md`
- `crates/backends/rlx-xdna/tools/compile_overlay.sh`
- `crates/backends/rlx-xdna/README.md`

The shim's persistent executor creates:
- `xrt::device`;
- `xrt::xclbin`;
- `device.register_xclbin(xclbin)`;
- `xrt::hw_context(device, xclbin.get_uuid())`;
- `xrt::kernel(context, "MLIR_AIE")`;
- instruction and operand/result BOs;
- an `xrt::run` with bound arguments.

The hot path copies/synchronizes host buffers, starts the XRT run, waits, synchronizes output and copies the result back. The shim catches C++ exceptions and exports its own `extern "C"` wrapper functions. ZERO will not adopt or compile this shim under the current language policy.

The RLX source comments explicitly state that the NPU's modern register_xclbin + hw_context flow is exposed only in XRT's C++ API and that its plain C API `load_axlf` route returns “Operation not supported” on `amdxdna`. Treat this as a source-backed third-party report, not as a test performed on the ZERO machine.

## 3. AMD XDNA SHIM execution sequence inspected

Source ref: `amd/xdna-driver@2.21.75`.

File inspected: `src/shim/host/platform_host.cpp`.

The XDNA SHIM's host implementation calls the kernel interfaces directly for:
- `DRM_IOCTL_AMDXDNA_CREATE_HWCTX`;
- `DRM_IOCTL_AMDXDNA_CONFIG_HWCTX`;
- `DRM_IOCTL_AMDXDNA_CREATE_BO`;
- `DRM_IOCTL_AMDXDNA_GET_BO_INFO`;
- `DRM_IOCTL_AMDXDNA_SYNC_BO`;
- `DRM_IOCTL_AMDXDNA_EXEC_CMD`;
- `DRM_IOCTL_AMDXDNA_WAIT_CMD` in the matching newer UAPI path;
- DRM GEM close and syncobj timeline wait operations.

For command submission it fills `amdxdna_drm_exec_cmd` with the context handle, command BO, argument BO handles and command type, then waits for the returned sequence using the context sync object. This confirms that a direct Rust backend would need to reproduce much more than a device-open call: context setup, CU/PDI configuration, buffer lifetime/addressing, command packet ABI, synchronization and cleanup.

## 4. Exact kernel UAPI mismatch — do not port newer ioctl code blindly

The target kernel UAPI was fetched from `gregkh/linux@v6.18.65`:
- `include/uapi/drm/amdxdna_accel.h`
- blob SHA: `a1fb9785db777155210eadee618ce07cbf75c645`.

The AMD driver 2.21.75 UAPI mirror was fetched from:
- `amd/xdna-driver@2.21.75`
- `src/include/uapi/drm_local/amdxdna_accel.h`
- blob SHA: `f2324c6a9b74a7194b740b145b828117cdf6b71d`.

The RLX direct backend identifies its local header as `/usr/include/drm/amdxdna_accel.h` from an amdxdna kernel 7.0 setup. It must not be treated as a drop-in ABI definition for ZERO's 6.18.65 system.

Differences requiring exact review include:
- The 6.18.65 UAPI ioctl enum has CREATE_HWCTX, DESTROY_HWCTX, CONFIG_HWCTX, CREATE_BO, GET_BO_INFO, SYNC_BO, EXEC_CMD, GET_INFO, SET_STATE and GET_ARRAY; the newer AMD mirror additionally defines WAIT_CMD and different/newer QoS and state details.
- The 6.18.65 UAPI device-type definition is KMQ-only. The newer AMD mirror defines both KMQ and UMQ.
- The QoS structure and documented fields differ between the two headers.
- The BO structure retains a similar binary shape, but documented flag/vaddr semantics and BO naming differ. Matching struct size alone is not sufficient to establish ABI equivalence.

The next direct-backend task is to inspect the exact 6.18.65 ioctl handlers and device-specific NPU1 implementation, then derive Rust `repr(C)` layouts and request numbers from that source. No raw ioctl submission is authorized by this report.

## 5. Direct Rust ioctl reference status

RLX's `direct.rs` describes a code-complete direct ioctl implementation but explicitly marks its Phoenix execution path as **PARKED**:
- Its report says the firmware accepted the submission and reported no error, but the command did not advance to completion.
- Its user-mode queue attempt returned a zero doorbell, which it associates with KMQ-only Phoenix rather than UMQ-capable NPU2.
- The report says the issue was not diagnosed on that machine.

This is an important risk signal, not a verdict for ZERO. Its local ABI source was kernel 7.0, its firmware and host setup differ, and its Secure Boot diagnostic environment differs from ZERO's recorded baseline. We must not change Secure Boot, kernel, driver or firmware to reproduce it without separate approval.

## 6. Compiler-path finding

The inspected RLX overlay compilation note describes a Python-free invocation of the native ELF `mlir_aie/bin/aiecc` and native Peano/LLVM tools. It also says the existing `aie.mlir` source was still produced through an IRON Python design workflow, while Rust-side AIE-MLIR emission is a future direction.

Implication for ZERO:
- A Python-free invocation alone is not enough for ZERO: C++-implemented native compiler binaries are not approved under the strict Rust-only policy.
- ZERO must emit its AIE representation and implement/own a Rust-only compiler path, or record a hard blocker.
- Do not use IRON Python design scripts, Python wrappers, Peano/aiecc binaries until their language status is audited and explicitly approved, or a Python runtime in the ZERO build/runtime path.
- The RLX note is third-party evidence and has not been reproduced in ZERO's environment.

## 7. AMD userspace build-script safety finding

The `amd/xdna-driver@2.21.75/build/build.sh` source was inspected. Before any use:
- Its CMake setup executes `git config --global --add safe.directory '*'`, which modifies the user's global Git configuration unless isolated or patched.
- Its default install prefix is `/opt/xilinx/xrt`; an explicit user-owned prefix is required.
- `-nokmod` sets the build's `SKIP_KMOD` option and skips the firmware-sync branch, but it is not a blanket “no side effects” guarantee. The script still stages/install-packages userspace components and performs other build/package preparation.
- The script and its CMake/package files must be reviewed at the pinned commit. If it is ever used, keep all output under `~/Downloads/zero-npu-lab`, do not run as root, isolate `GIT_CONFIG_GLOBAL` or patch out the global setting in a disposable checkout, and verify the generated package contents before extraction.

No build script was executed during this audit.

## 8. Source matrix and decision

| Requirement | Source evidence | Result |
|---|---|---|
| Rust can call XRT's legacy C API | XRT C headers expose device/BO/PL-kernel/AIE-graph APIs | Yes in principle |
| C API can create the modern hw_context used by MLIR_AIE overlay executor | No matching C API declaration found; required C++ classes are `xrt::hw_context` and `xrt::kernel` | Gap identified |
| C API load path works on amdxdna for this overlay | RLX source reports plain C `load_axlf` returns “Operation not supported” | Third-party report; not host-verified |
| Direct Rust ioctls can run Phoenix overlay | RLX code exists but reports command never completes on its Phoenix setup | Unverified / high risk |
| Direct Rust ABI can be copied from RLX | RLX notes kernel 7.0 headers; ZERO runs 6.18.65 | No |
| Python-free compiler invocation exists | RLX documents native aiecc + Peano; AIE MLIR source still needs Rust emitter for ZERO | Plausible, not reproduced |
| ZERO can run an NPU model today | No hardware test has been run | No evidence |

### Decision

1. **Do not implement an L0 XRT C-API inference executor for the current `MLIR_AIE` + `insts.bin` model artifact format.** Keep C API investigation available for discovery or a separately proven graph-based flow.
2. **Promote L2 direct Rust ioctl feasibility to the next source-research priority**, but do not assume it will work on Phoenix.
3. Do not introduce an L1 C++ shim. It is prohibited under the current policy unless the owner explicitly approves an exception.
4. Do not install/link XRT or compile the AMD plugin into ZERO's production chain; their native runtime/SHIM are C++-implemented. XRT remains reference-only.
5. Keep the final-classification-on-NPU requirement unchanged and do not change the host.

## 9. Exact next actions

1. Complete a source-level audit of the 6.18.65 kernel ioctl handlers and NPU1 implementation corresponding to the UAPI above.
2. Build a field-by-field ABI table for Rust `repr(C)` types, ioctl numbers, alignment and supported operations.
3. Compare XRT's 2.21.75 NPU1 path with the 6.18.65 in-tree driver's accepted UAPI; identify whether direct Rust can reproduce the XRT command setup without using a newer ABI.
4. Audit the pinned XRT submodule commit and native compiler dependency chain, including Python build/runtime requirements.
5. Only after the source audit, propose a read-only Rust device-info probe. Hardware submission remains a separate approval gate.

## 10. Limits

This report is source analysis only. It does not establish that:
- XRT 2.21.75 is compatible with the user's current kernel/firmware;
- the C API failure reported by RLX reproduces on this host;
- direct ioctls will or will not complete on this host;
- a native aiecc/Peano toolchain can be built and run without Python on this host;
- any NPU command or neural model has executed on ZERO's machine.
