# P0 Acceptance Test Plan — AMD Phoenix XDNA1

## Objective

Prove that a Rust ZERO worker can execute a complete neural classifier on the user's Ryzen 7 8700F XDNA1 NPU, with every learned operation and all final classification operations on the NPU. The CPU may perform deterministic audio preprocessing and read back only the final small class/intent ID.

No NPU inference has yet been demonstrated on this host.

## Preconditions

- PCI ID 1022:1502 is present at the expected BDF 0000:14:00.1.
- The currently loaded in-tree amdxdna driver and firmware remain unchanged unless a separate approved change is made.
- A mutually compatible XRT base runtime and XDNA plugin/SHIM are available as isolated userspace dependencies.
- Rust can access the required XRT C API without a C++ shim, or the exact API gap is documented before considering direct Rust ioctl research.
- Device access and memlock requirements are satisfied without broadening permissions unnecessarily.
- The exact NPU generation/geometry is discovered from runtime metadata; it is not guessed from the CPU marketing name.
- Any compiler path used by ZERO is audited for Python runtime execution and ZERO-authored C/C++.

## Test sequence

### P0-A: read-only host and runtime inventory

Record PCI identity, BDF, kernel, driver, firmware, device permissions, memlock, installed packages, XRT libraries and runtime versions. This is inventory only; it proves no execution.

### P0-B: runtime enumeration

Pass criteria: the selected runtime reports the expected AMD XDNA device and architecture/geometry, and the PCI BDF matches the host diagnostic.

Enumeration is not proof of command submission or inference.

### P0-C: minimal Rust transport command

Use a Rust executable and the XRT C API to run a minimal passthrough/buffer command. Verify output bytes and completion state. No C++ shim or Python process may be involved.

Pass criteria: the command actually executes on the physical XDNA1 NPU and returns the expected result.

### P0-D: single neural operator

Run a small matrix/GEMM or other validated neural operator compiled for AIE2. Compare every output element against a deterministic CPU reference. CPU is used only as a test oracle, not as inference execution.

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

Test absent device, incorrect PCI ID, missing XRT plugin, incompatible driver/runtime, unsupported model precision, compile failure, dispatch failure, timeout and worker crash.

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

## Safety boundary

P0 is initially read-only plus isolated user-space development. No kernel, firmware, bootloader, GRUB, initramfs, BSPWM, SDDM or desktop changes. Driver replacement or firmware replacement requires a separate explicit approval after version-specific compatibility analysis.
