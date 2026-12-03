# P0 Acceptance Test Plan — AMD Phoenix XDNA1

## Objective

Prove that a Rust ZERO worker can execute a complete neural classifier on the user's Ryzen 7 8700F XDNA1 NPU, with every learned operation and all final classification operations on the NPU. The CPU may perform deterministic audio preprocessing and read back only the final small class/intent ID.

No NPU inference has yet been demonstrated on this host. A single metadata-only AIE GET_INFO ioctl has succeeded; it is not a compute or inference test.

## Preconditions

- PCI ID 1022:1502 is present at the expected BDF 0000:14:00.1.
- The currently loaded in-tree amdxdna driver and firmware remain unchanged unless a separate approved change is made.
- The exact CachyOS `amdxdna` UAPI/source corresponding to the currently running kernel must be compared with its matching upstream stable source. **Current host evidence:** `6.18.66-1-cachyos-lts`; eight relevant CachyOS source files were previously verified byte-identical to upstream v6.18.66. The GEM mmap and AIE2 scheduler implementation changed between 6.18.65 and 6.18.66, so Rust mapping/lifetime logic must target 6.18.66.
- The direct Rust ioctl ABI, buffer lifetimes, ERT command packet and syncobj completion path are source-reviewed before any hardware submission. The host-only `zero-amdxdna-abi` crate models 6.18.66 x86_64 UAPI layouts/request numbers, separate ERT_START_CU (76-byte fixed-copy) and ERT_START_NPU (156-byte) validators, and the pinned IREE NPU1 ERT_START_CU register map/ctrlcode range. It also includes read-only QueryHwctx telemetry. The lifecycle model validates metadata-derived context geometry and BO teardown. CI #327 passed 70 workspace tests plus Rust-only policy, formatting, Clippy and shell syntax. This is not hardware execution evidence.
- XRT's C++ runtime, C++ shims, Python workers and C++/Python compiler binaries are not approved production dependencies.
- Device access and memlock requirements are satisfied without broadening permissions unnecessarily.
- The exact NPU generation/geometry is discovered from runtime metadata; it is not guessed from the CPU marketing name.
- The compiler/emitter and all production dependencies must be Rust-only; no C++ or Python compiler/runtime binary is approved under current policy.

## Test sequence

### P0-A: read-only host and runtime inventory

Record PCI identity, BDF, kernel, driver, firmware, device permissions, memlock, installed packages, XRT libraries and runtime versions. This is inventory only; it proves no execution.

Collector: `scripts/diagnostics/zero-npu-feasibility.sh` performs the P0-A inventory in one read-only run and writes a complete timestamped report under `~/zero-diagnostics/`. See `docs/diagnostics/PHOENIX-NPU-FEASIBILITY-COLLECTOR.md`. The optional weekly systemd user timer is opt-in. The collector does not open the accelerator node, issue GET_INFO, build, download, install, or submit work.

### P0-B: device metadata query

The Rust-only `zero-npu-probe` now exists. Its default mode reads PCI sysfs only and performs no ioctl. Its explicit `--allow-transient-npu-resume` mode issues one AIE metadata `GET_INFO` query, which may temporarily resume the NPU through the kernel power-management path; it does not create a context or submit work. Do not call mutating `SET_STATE` operations.

Pass criteria: the PCI BDF, PCI ID, amdxdna driver and queried AIE metadata are returned correctly. **Target-host result (2026-12-01): PASS.** The Rust probe identified `0000:14:00.1`, `1022:1502`, `amdxdna` and returned a 5×6 array, 504-byte column size, AIE 1.1, plus core/memory/shim tile metadata. The single query may transiently resume the NPU. No BO, HWCTX or EXEC_CMD was issued. Metadata query is not proof of command submission or inference.

### P0-C: minimal Rust transport command

**Status: NOT STARTED — hardware action blocked.** The metadata query, host-only ABI model and synthetic packet validator do not authorize or imply this operation. The `zero-amdxdna-abi` crate does not open the device or issue BO/HWCTX/CU/EXEC_CMD. After the Rust-only artifact/emitter gate and separate explicit hardware-test approval, for the pinned IREE npu1_4col default path, select ERT_START_CU (opcode 0; do not substitute the optional NPU4-only ERT_START_NPU command-chain path), validate the 76-byte fixed-copy payload and XAie transaction ctrlcode/BO ranges, then use a Rust executable to create the required heap/context, configure a minimal supported CU/PDI, submit one deterministic command and wait on the returned syncobj timeline. No XRT runtime, C++ shim or Python process may be involved.

Pass criteria: the command actually executes on the physical XDNA1 NPU and returns the expected result. Device open and metadata query alone do not pass this gate.

### P0-D: single neural operator

Run a small matrix/GEMM or other validated neural operator compiled for AIE2 using a fully Rust-only compiler/emitter path. No C++/Python compiler binary may be used under the current policy. Compare every output element against a deterministic CPU reference. CPU is used only as a test oracle, not as inference execution.

### P0-E: multi-layer neural model

Run a small model with every learned layer and activation on the NPU. No host pooling, im2col, quantization/requantization, activation, normalization or other learned/model operation is permitted.

### P0-F: complete on-NPU classification

The final NPU graph must perform:
1. logits production;
2. any required reduction/max;
3. confidence calculation;
4. threshold comparison;
5. unknown/reject decision;
6. argmax and final class selection.

The host may read back one small final class/intent ID. It may map that ID to a typed ZERO intent, but it must not calculate or select the class.

Pass criteria:
- Every learned/model operation and final classification operation is evidenced as NPU execution.
- No host arithmetic computes confidence, rejection, argmax or final class.
- Output matches the deterministic reference within a declared tolerance.
- The host receives only the final small class/intent ID for production intent mapping.

### P0-G: fail-closed fault injection

Test absent device, incorrect PCI ID, missing/incompatible kernel ABI, inaccessible accelerator node, unsupported model precision, compile failure, dispatch failure, timeout and worker crash.

Every case must return a structured error and must not execute a neural model on CPU/GPU or return a fallback class.

## Evidence to retain

- Kernel, driver, XRT, plugin, firmware and compiler versions.
- NPU PCI BDF, VBNV/device name, architecture and usable geometry.
- Rust binary version and build features.
- Model artifact SHA-256 and manifest.
- Compiler logs and generated artifact identifiers.
- Runtime device/dispatch logs or profiling evidence.
- Operator-placement audit showing all neural and classification operations on NPU.
- CPU-reference comparison report.
- Cold and warm latency distributions over repeated runs.
- Process CPU/RAM usage and, where supported, NPU power/telemetry.
- Negative test output proving no result is returned when NPU access is denied.

## Source research links

- [Rust/XRT C API feasibility](research/RUST-XRT-C-API-FEASIBILITY.md)
- [amdxdna 6.18.65 ABI map](research/AMDXDNA-6.18.65-ABI-MAP.md)
- [AMD XDNA1 6.18.66 Rust ABI and memory-lifetime design](research/AMDXDNA-6.18.66-RUST-ABI-DESIGN.md)
- [AMD XDNA1 resource ownership and teardown model](research/AMDXDNA-RESOURCE-LIFETIME-MODEL.md)
- [Rust-only Phoenix artifact pipeline feasibility](research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md)
- [IREE Phoenix NPU1 command and ctrlcode ABI](research/IREE-PHOENIX-NPU1-COMMAND-ABI.md)

## Safety boundary

P0 is initially read-only plus isolated user-space development. No kernel, firmware, bootloader, GRUB, initramfs, BSPWM, SDDM or desktop changes. Driver replacement or firmware replacement requires a separate explicit approval after version-specific compatibility analysis.
