# Building a linkable IREE runtime for ZERO

The Phoenix e2e matmul executable proves that the compiler/runtime test path can dispatch to the NPU. It does not automatically provide a shared C runtime library that a Rust process can link.

The pinned IREE runtime CMake file defines an iree_runtime_unified target through iree_cc_unified_library. That helper supports a SHARED mode and resolves the target's transitive runtime dependencies. The ZERO helper script temporarily enables that mode for the unified runtime target, reconfigures the exact CMake source directory recorded in the existing build cache, preserving its amdxdna external-HAL registration, builds the target, checks the required C API exports and amdxdna string evidence, installs the resulting library, and restores the original IREE CMakeLists on exit.

Run from the ZERO repository:

    bash scripts/build/zero-build-iree-runtime-shared.sh

The script:
- refuses unexpected IREE source/submodule commits,
- requires the existing configured build tree,
- does not install packages or change the host kernel, driver, firmware, boot, udev, permissions or desktop,
- temporarily edits only the pinned IREE runtime CMakeLists and restores it via an EXIT trap,
- builds the shared unified runtime target with a bounded default of four parallel jobs,
- checks seven required C API symbols and driver-name evidence,
- copies the library to the IREE install prefix.

This is a build prerequisite, not adapter acceptance. ZERO must still initialize the explicit amdxdna driver, create the Phoenix device, load a deterministic VMFB, dispatch it, validate the NPU-selected class ID and prove no fallback on the actual device.
