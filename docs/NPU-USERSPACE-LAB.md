# ZERO NPU userspace-only compatibility lab

Status: approved investigation path; **not yet hardware-validated**.

## Target host

- Ryzen 7 8700F / AMD IPU PCI ID `1022:1502`
- Device family: `RyzenAI-npu1` (XDNA1 / AIE2)
- Running kernel: `6.18.65-1-cachyos-lts`
- In-tree `amdxdna` driver
- Running firmware reported by sysfs: `1.5.2.380`

## Decision

Do not install CachyOS's currently available `xrt 2.25.0` with `xrt-plugin-amdxdna 2.21.75`. Their version mismatch is not acceptable for a hardware bring-up experiment.

Use AMD's matching **2.21.75** source family as the first compatibility candidate:

- XRT release 2.21.75 identifies its archive as built from XRT tag 2.21.75 and amd/xdna-driver tag 2.21.75.
- Build XRT NPU userspace from the XRT submodule pinned by that driver source.
- Build the AMD XDNA SHIM/plugin with `build/build.sh -release -nokmod`.
- The `-nokmod` option sets `SKIP_KMOD`, so the build does not build/package the kernel module and skips the plugin build's firmware synchronization path.
- This is a source-build candidate, not a guarantee of ABI compatibility with kernel 6.18.65 or firmware 1.5.2.380.

AMD's normal Arch plugin package is **not** safe for this experiment: its install hook invokes DKMS, unloads `amdxdna`, and reloads the module. Do not install that package.

## First action: read-only preflight

Run the committed script as the normal user:

```bash
bash scripts/zero-npu-userspace-preflight.sh
```

It only reports toolchain/dependency availability, free disk space, NPU identity, current XRT state, and memlock limits. It does not install packages, clone sources, change permissions, alter limits, reload drivers, or touch firmware.

## Updated decision and build-script safety note (2026-12-01)

The source audit in [Rust/XRT C API feasibility](research/RUST-XRT-C-API-FEASIBILITY.md) found that XRT's C API does not expose the modern `register_xclbin + hw_context + kernel(MLIR_AIE)` sequence used by the inspected overlay executor. XRT and its native runtime are C++-implemented dependencies and are **not approved** in ZERO's production dependency chain under the strict Rust-only policy. This lab is retained as historical source research only. Do not build, install, link or execute XRT unless the owner explicitly approves a third-party C++ exception.

The exact `amd/xdna-driver@2.21.75/build/build.sh` source also has important side effects:
- It runs `git config --global --add safe.directory '*'` during CMake generation.
- Its default install prefix is `/opt/xilinx/xrt`.
- `-nokmod` skips the kernel-module build/firmware-sync branch, but does not mean the entire script is read-only or has no downloads/package staging.

**Do not run the unmodified script.** If a separate userspace comparison build is later approved, first remove/isolate the global Git configuration write in a disposable checkout, set an explicit prefix under `~/Downloads/zero-npu-lab`, inspect every CMake/package step, and verify the staged archive before extraction. Never use sudo. This note does not authorize a build or install.

## Rust-only metadata probe

The workspace now contains `crates/zero-npu-probe`.

- Default, sysfs-only check: `cargo run -p zero-npu-probe`
- Opt-in AIE metadata query: `cargo run -p zero-npu-probe -- --allow-transient-npu-resume`

The default command performs no ioctl. The opt-in command uses the v6.18.65 `GET_INFO/QUERY_AIE_METADATA` ioctl only; the kernel may temporarily resume the NPU. It does not create a device heap, hardware context, BO, or submit an ERT command. Do not run the opt-in command until the user explicitly approves the transient NPU resume. The crate has not yet been compiled or executed on the target host.

## Historical build procedure — NOT AUTHORIZED

The following commands are retained only as historical research notes. They are not the current implementation plan and must not be run unless the owner explicitly approves a third-party C++ diagnostic dependency. The build must stay under `~/Downloads/zero-npu-lab` and must not run as root.

1. Only after the userspace comparison build is separately justified, clone AMD `xdna-driver` at tag `2.21.75`; initialize the XRT submodule pinned by that tag. Do not update submodules to arbitrary HEADs.
2. Inspect the resolved XRT submodule commit and both build scripts before compiling.
3. Build XRT's NPU-only userspace with an isolated install prefix under the lab directory:
   `./build.sh -npu -opt -disable-werror -j "$(nproc)" -install_prefix "$LAB_PREFIX"`
4. Install XRT into that user-owned prefix only; do not use `sudo`, `make install` to `/opt`, or system package installation.
5. Source the isolated prefix's setup script and build the plugin only after removing/isolating the global Git config write. Use `-release -nokmod` and an explicit lab prefix; inspect the complete script and CMake/package flow first.
6. Inspect the generated archive contents before extracting. Extract only userspace libraries/tools into the lab prefix. Never extract an archive at filesystem root.
7. Run `xrt-smi examine` using only the isolated prefix's environment. Check that it identifies `RyzenAI-npu1` at `0000:14:00.1`.
8. Run the least-invasive runtime validation available. Record exact XRT, SHIM, kernel driver, and firmware versions.

### CachyOS build-system caveat

AMD's current build system may reject the CachyOS distribution ID during CPack configuration. If that happens, do not edit the host or use the standard install script. Inspect the failing CMake logic and make a minimal, documented patch **only inside the disposable source checkout** to select a generic TGZ archive. Preserve the original file and record the patch diff.

### Explicitly forbidden during this lab

- No `sudo` build or install commands.
- No `pacman -S`, `pacman -U`, `makepkg -si`, or DKMS install.
- No module unload/reload, `modprobe`, `rmmod`, or driver replacement.
- No firmware copy, deletion, symlink changes, or firmware package installation.
- No changes to GRUB, initramfs, kernel, systemd limits, udev rules, or desktop configuration.
- No CUDA/ROCm/CPU inference fallback.

## Stop conditions

Stop and report instead of improvising if:

- the pinned XRT submodule does not match the expected release family;
- build dependencies are missing;
- build scripts attempt system installation or driver/firmware operations despite `-nokmod`;
- the plugin requires unavailable kernel ioctls;
- XRT cannot enumerate the expected NPU;
- firmware or command submission errors occur.

A successful `xrt-smi examine` is only enumeration. It is **not** proof of NPU execution. Under the current language policy, XRT is not approved for production even if enumeration succeeds. The next gate is a deterministic NPU buffer/command test, followed by a real NPU neural operator and then an end-to-end model with every learned operation on the NPU.

## References

- AMD XDNA driver source/build instructions: https://github.com/amd/xdna-driver
- AMD XDNA driver build script options: https://github.com/amd/xdna-driver/blob/main/build/build.sh
- XRT 2.21.75 release: https://github.com/Xilinx/XRT/releases/tag/2.21.75
- MLIR-AIE non-Ubuntu / in-tree-driver guide: https://github.com/Xilinx/mlir-aie/blob/main/docs/buildHostLinNonUbuntu.md
- XDNA1 open-toolchain example: https://github.com/drakosha/whisper-xdna
- CachyOS userspace-only build example (different XDNA generation; reference only): https://github.com/craigchandler/ryzen-ai-arch
