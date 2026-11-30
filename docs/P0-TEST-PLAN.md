# P0 Acceptance Test Plan — AMD Phoenix XDNA1

## Objective

Prove that the user's Ryzen 7 8700F executes a neural model on the physical XDNA1 NPU, with no neural operation falling back to CPU or NVIDIA GPU.

## Preconditions

- PCI ID 1022:1502 is present.
- The currently loaded amdxdna driver remains unchanged unless a separate approved change is made.
- A mutually compatible XRT base runtime and XDNA plugin/SHIM are installed and version-pinned.
- Device access and memlock requirements are satisfied without broadening permissions unnecessarily.
- The exact NPU generation/geometry is discovered from runtime metadata; it is not guessed from the CPU marketing name.

## Test sequence

### P0-A: runtime enumeration

Pass criteria: xrt-smi or the chosen runtime reports exactly the expected AMD XDNA device and its architecture/geometry. The PCI BDF must match the device at 14:00.1 reported by the host diagnostic.

### P0-B: minimal device command

Run a minimal passthrough or vector kernel using the selected compiler/runtime. Verify output bytes and command completion. This proves command submission, not neural inference.

### P0-C: single neural operator

Run a small convolution or matrix operator compiled for AIE2. Compare every output element against a deterministic CPU reference. CPU is used only as a test oracle, not as the inference execution path.

### P0-D: complete tiny neural classifier

Build a compact feature-to-class model. Candidate pipeline:

1. CPU: deterministic audio framing, VAD and log-Mel feature extraction.
2. NPU: convolution(s), learned activation(s), pooling/normalization if present, and classifier projection.
3. NPU or deterministic non-neural output handling: return bounded class scores/intent ID. Any operation that is part of the learned model graph must remain on the NPU.

INT8 is the first precision to test. The model is not considered complete if activations, normalization, pooling or learned projections execute on CPU. If INT8 is not supported by the validated NPU1 operator path, test a different precision and record the reason; do not change the NPU-only placement rule.

Pass criteria:
- Device is explicitly selected as XDNA1/NPU1.
- No CPU/GPU inference provider is registered or available as fallback.
- Every learned layer/operator dispatch is evidenced as NPU execution.
- Removing/denying access to the NPU causes inference to fail, not produce a CPU result.
- Outputs match the deterministic reference within a declared tolerance.
- Repeated runs produce stable results and measured latency.

### P0-E: fail-closed fault injection

Test absent device, incorrect PCI ID, missing XRT plugin, incompatible driver/runtime, unsupported model precision, compile failure and dispatch failure. Every case must return a structured error and must not execute a neural model on another device.

## Evidence to retain

- Kernel, driver, XRT, plugin, firmware, MLIR-AIE, Peano and Python versions.
- NPU PCI BDF, VBNV/device name, architecture and usable geometry.
- Model artifact SHA-256 and manifest.
- Compiler logs and generated artifact identifiers.
- Runtime device/dispatch logs or profiling evidence.
- CPU-reference comparison report.
- Warm and cold latency distributions; do not report a single unqualified timing.
- Process CPU/RAM usage and, where supported, NPU power/telemetry.

## Safety boundary

P0 is initially read-only plus user-space development. No kernel, firmware, bootloader, GRUB, BSPWM, SDDM, or desktop changes. Driver replacement or firmware replacement requires a separate explicit approval after a version-specific compatibility analysis.