# Phoenix NPU Feasibility Collector

## Purpose

The first ZERO hardware gate is a repeatable, low-friction inventory of the owner's AMD Phoenix XDNA1 host. This collector consolidates the read-only checks already defined by the P0 plan into one timestamped report.

It is not an inference test and must never be described as one.

## Owner workflow

From the ZERO checkout:

```bash
cd ~/Projects/zero
git pull --ff-only origin development
bash scripts/diagnostics/zero-npu-feasibility.sh
```

The script prints a short summary and writes the complete stdout/stderr report to:

```
~/zero-diagnostics/zero-npu-feasibility-YYYYMMDD-HHMMSS.log
```

Share the complete report, not just the terminal summary.

No separate package, runtime, model or source download is performed by the collector. It does not build the ZERO probe. If an already-built `target/debug/zero-npu-probe` or `target/release/zero-npu-probe` exists, it runs that binary with no arguments, which is the sysfs-only mode. It never passes `--allow-transient-npu-resume`.

## Optional weekly schedule

To install a systemd **user** timer:

```bash
bash scripts/diagnostics/zero-npu-feasibility.sh --install-timer
```

It creates only these files under `~/.config/systemd/user/`:

- `zero-npu-diagnostics.service`
- `zero-npu-diagnostics.timer`

The timer runs weekly, with a 15-minute randomized delay and persistent catch-up. Installation also runs the first inventory immediately. It runs while the user systemd manager is active. The command does not enable lingering or change system services. Reports continue to be written outside the Git repository.

To remove the timer:

```bash
bash scripts/diagnostics/zero-npu-feasibility.sh --uninstall-timer
```

Existing reports are not deleted. The timer is optional; a one-time run does not install it.

## Collected evidence

- Host/kernel identity, CPU/memory and memlock limits.
- PCI identity and sysfs metadata for vendor/device `1022:1502`, including driver link, firmware version where exposed, VBNV and runtime power status.
- Accelerator node existence, ownership, permissions and current user's groups.
- `amdxdna` module presence, module metadata and source version.
- Firmware filenames and sizes for Phoenix `1502_00`.
- Known XRT/XDNA package, executable and shared-library presence.
- Rust toolchain versions and hash of an existing ZERO NPU probe binary.
- Current-boot kernel messages matching NPU/XDNA/accelerator terms.
- ZERO checkout branch, HEAD and short working-tree status.

Optional tools are reported as missing; nothing is installed.

## Safety boundary

The collector:

- does not use `sudo` or require root;
- does not download, clone, compile, build or install anything;
- does not open `/dev/accel/accel0`;
- does not issue any ioctl, including metadata GET_INFO;
- does not read/write firmware, sysfs controls, power controls or device state;
- does not run `xrt-smi examine`, `xrt-smi validate`, or another runtime enumeration command;
- does not allocate BOs, create HWCTX, configure CUs, submit commands or execute inference;
- does not change kernel modules, permissions, firmware, boot settings or desktop configuration.

The optional timer installation is the only mode that changes user configuration, and it is opt-in. The collector itself only writes a report under `$HOME/zero-diagnostics`.

## How to interpret the report

A collector exit code of zero means the report was written. It does not mean every check passed. Missing tools, permission restrictions and absent runtime packages are evidence to classify, not reasons to install things immediately.

After reviewing the report, the next decision is whether the host/runtime combination has a credible, policy-compliant path to a minimal NPU command. Only then should we prepare a separate, narrowly scoped hardware execution test. That later test requires explicit owner approval and must preserve the ZERO rule: no CPU/GPU inference fallback.

## Acceptance for this collector

- [ ] Shell syntax check passes in CI.
- [ ] Owner runs one-shot collector and shares complete report.
- [ ] Report confirms exact PCI BDF/ID, driver, firmware and device-node state.
- [ ] Runtime/compiler availability is classified from observed evidence.
- [ ] No inference or device command submission is claimed from this inventory.
