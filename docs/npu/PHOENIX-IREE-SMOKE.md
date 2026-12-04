# Phoenix IREE AMD-AIE known-answer smoke

This is the first real-workload acceptance test for the hybrid development branch. It compiles a deterministic BF16 matrix multiplication for Phoenix `npu1_4col` and runs the IREE end-to-end test runner through the explicit `amdxdna` HAL.

## Prerequisites

- Existing IREE AMD-AIE source checkout at the pinned commit `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- Matching IREE install with `iree-compile` and `iree-e2e-matmul-test`.
- Matching Peano/LLVM-AIE install.
- Python with PyYAML for the upstream test generator.
- Owner host's Phoenix device bound to the in-tree `amdxdna` driver.

No XRT C API path is used by this smoke. It does not rebuild or install the driver.

## Run

Set the three paths to the already existing lab/source/install directories:

```bash
export IREE_AMD_AIE_ROOT="$HOME/path/to/iree-amd-aie"
export IREE_INSTALL_DIR="$HOME/path/to/iree-install"
export PEANO_INSTALL_DIR="$HOME/path/to/llvm-aie"
bash scripts/npu/phoenix-iree-smoke.sh
```

The script:
- refuses an unreviewed source commit or dirty IREE checkout;
- requires `npu1_4col` and `amdxdna` compiler support;
- checks the PCI identity using sysfs before running;
- sets the usable core grid to 4 rows × 4 columns (not the raw five-column metadata count);
- explicitly runs with `--device=amdxdna`;
- does not invoke a CPU fallback, reset/reload the driver, or modify host configuration;
- creates a new timestamped artifact/log directory under `~/Downloads/zero-npu-lab` and never overwrites an existing one.

## Safety and interpretation

This script **does real NPU work** when run. Only execute it when ready to test. If it fails or hangs, do not automatically reload the driver or change firmware/kernel settings; preserve the log and report the exact failure.

A successful result validates this one BF16 matmul path and its output checker. It does not yet validate the ZERO command model, audio pipeline, Rust FFI integration or complete assistant.
