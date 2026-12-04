# Hybrid Phoenix NPU preflight

Run from the ZERO repository after pulling `development`:

```bash
bash scripts/diagnostics/zero-hybrid-npu-preflight.sh
```

The script creates one timestamped report in `~/Downloads/zero-hybrid-npu-preflight-*.log`.

It is intentionally read-only. It checks the Phoenix PCI identity, bound driver, available device nodes, kernel, firmware attributes, memlock, development commands, Python package discovery, runtime shared libraries and relevant Arch packages. It does not open `/dev/accel`, issue ioctls, create buffers/contexts, submit a command, install anything, or change host configuration.

Important:
- A found `libhrx` path proves only that the library is discoverable, not that it can initialize the NPU.
- A found NPU device node proves only device discovery, not command execution.
- HRX must be explicitly selected in the later smoke harness. The MLIR-AIE default `auto` mode may use CPU-only tensors when XRT is missing; that is forbidden for ZERO.
- Do not install XRT or modify the kernel/driver/firmware/permissions based on this report alone.
