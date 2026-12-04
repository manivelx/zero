# Hybrid Phoenix NPU preflight

Run from the ZERO repository after pulling `development`:

```bash
bash scripts/diagnostics/zero-hybrid-npu-preflight.sh
```

The script creates one timestamped report in `~/Downloads/zero-hybrid-npu-preflight-*.log`.

It is intentionally read-only. It checks Phoenix PCI identity, bound driver, device nodes, kernel, firmware attributes, memlock, IREE/Peano commands, Python package discovery, runtime shared libraries, Arch packages and hashes/sizes of known local Phoenix lab artifacts. It does not open `/dev/accel`, issue ioctls, create buffers/contexts, submit a command, install anything, or change host configuration.

The primary toolchain candidate is IREE AMD-AIE with Peano/LLVM-AIE and IREE's `amdxdna` HAL targeting `npu1_4col`. The preflight only inventories files and binaries; it does not prove the HAL can initialize or execute on this host.

Important:
- A found IREE binary, library or PDI proves availability only, not NPU execution.
- A found NPU device node proves only device discovery, not command execution.
- The later smoke harness must force the `amdxdna` HAL explicitly and fail if it selects a CPU backend.
- HRX/MLIR-AIE is a secondary candidate; do not assume its current runbook supports Phoenix NPU1.
- Do not install XRT or modify the kernel/driver/firmware/permissions based on this report alone.
