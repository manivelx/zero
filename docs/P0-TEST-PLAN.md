# P0 Acceptance Test Plan — Hybrid Phoenix XDNA1

## Objective

Prove that the first ZERO model and assistant runtime can execute a complete learned classifier on the owner's Ryzen 7 8700F Phoenix XDNA1 NPU. Every learned operation and final classification operation must execute on the NPU. The CPU may perform deterministic audio preprocessing and read back only the final small class/intent ID.

The first build uses the existing IREE AMD-AIE compiler/runtime and Peano toolchain. This supersedes the earlier P0 requirement to build a Rust-only compiler/emitter before testing the NPU. The fully Rust-only toolchain is deferred to branch `rust-only`.

No ZERO command-model inference has yet been demonstrated. The owner has executed a BF16 256×256×256 matmul through the explicit IREE `amdxdna` HAL on the actual Phoenix NPU, and the pinned IREE test utility confirms `--max_elements_to_check=0` checks every output element. The matmul therefore passed full numerical comparison; it is a hardware compute/runtime proof, not the ZERO voice model.

## Preconditions

- PCI ID 1022:1502 is present at expected BDF 0000:14:00.1.
- The in-tree `amdxdna` driver and firmware remain unchanged unless separately approved.
- Current known host baseline: CachyOS `6.18.66-1-cachyos-lts`, firmware 1.5.2.380; exact runtime compatibility must be proven.
- IREE AMD-AIE source, IREE runtime, Peano and all submodules/dependencies are pinned to immutable commits and hashes.
- Target is explicitly `npu1_4col` and runtime explicitly `amdxdna`; CPU backends and fallback are forbidden.
- Correct usable geometry is four compute rows × four compute columns. Do not treat the raw metadata's five columns as five usable compute columns.
- No driver reload, firmware update, permission broadening, kernel change or other host modification is part of this test.

## Test sequence

### P0-A: read-only host and toolchain inventory

Record PCI identity, BDF, kernel, driver, firmware, device permissions, memlock, installed packages, IREE/Peano versions, runtime libraries and existing Phoenix artifacts.

Collector:
`scripts/diagnostics/zero-hybrid-npu-preflight.sh`

It writes one timestamped report under `~/Downloads/` and does not open the accelerator device or submit work.

### P0-B: known-answer IREE AMD-AIE NPU workload

Runner:
`scripts/npu/phoenix-iree-smoke.sh`

- Compile deterministic BF16 matrix multiplication for `npu1_4col`.
- Set the IREE device HAL to `amdxdna`.
- Use 4×4 compute geometry.
- Run through the IREE AMD-AIE end-to-end matmul test runner.
- Compare the generated NPU result with the independent reference.
- Capture compile time, execution/reference time, logs and artifact hashes.

Pass criteria:
- The test runner creates the explicit `amdxdna` device successfully.
- The NPU workload completes and all checked outputs match.
- No CPU HAL is selected for the compiled model workload.
- The complete report and artifacts are preserved.

This test performs real NPU work. It is not run automatically by repository setup.

### P0-C: complete ZERO command model

- Audit repository and local lab for existing trained model, dataset and labels; verify provenance/licences.
- If no usable model exists, define Indian-English command labels, unknown/reject class and deterministic audio feature contract.
- Select an operator/precision/shape-compatible model for Phoenix NPU1.
- Train/fine-tune offline if necessary; training compute is separate from inference placement.
- Compile the complete learned graph, including confidence/rejection and final class selection, for `npu1_4col`.
- Compare every output against golden vectors and an independent test oracle.
- Prove that the production inference graph does not route any learned operation to CPU/GPU.

### P0-D: runtime integration

- Audit IREE's C runtime API, `amdxdna` HAL registration, device selection, buffer ownership, synchronization and error lifetimes.
- Implement the first-build application/runtime binding in Rust through IREE's native C runtime API; keep unsafe FFI isolated. The future Rust-only compiler/runtime rebuild remains separate.
- Keep one persistent runtime instance/device/session. Allocate one typed input buffer per loaded model and refresh it through `iree_hal_device_transfer_h2d` for each inference; verify that no per-inference input-buffer allocation occurs. The product model returns one `i32` class ID, which the current adapter reads and releases after each call; output-buffer reuse is not a v1 gate unless owner-host profiling shows its allocation cost is material. Record output allocation/transfer timing separately.
- Force `amdxdna` explicitly; absent device or failed dispatch returns a structured error.
- No per-inference process launch and no silent backend fallback.

### P0-E: voice-command flow

- v1 input mode is terminal Enter-to-speak push-to-talk; a dedicated wake-word model is not required for v1.
- PipeWire microphone capture and bounded audio buffering.
- Deterministic VAD, framing, resampling and log-Mel feature extraction.
- The command classifier and all learned operations run exclusively on the NPU.
- Any future `Hey Zero` wake-word model must also run exclusively on the NPU.
- Final NPU-selected class/intent ID maps to a typed allowlisted action.
- Exact-action confirmation for destructive/power operations.
- Polkit or trusted terminal handles administrator authentication; ZERO never captures spoken passwords.
- Verify action postconditions before reporting success.

### P0-F: fail-closed fault injection

Test absent device, wrong PCI ID, inaccessible accelerator, incompatible runtime, missing/corrupt model, unsupported precision, compile failure, dispatch failure, absolute five-second worker IPC deadline (including delayed partial frames), worker termination and worker crash. A separate native-runtime/device timeout remains an owner-host validation gate.

Every case must return a structured error and must not run a learned model on CPU/GPU or return a fallback class.

## Evidence to retain

- IREE AMD-AIE commit, IREE submodule commits, Peano version/hash and runtime build identity.
- Kernel, driver, firmware and device geometry.
- Compiler flags and target `npu1_4col`.
- Explicit runtime HAL/device selection and dispatch evidence.
- Model artifact SHA-256, dataset/licence provenance and feature-contract version.
- Golden-vector comparison and operator-placement report.
- Cold/warm latency distributions, transfer/dispatch timing, CPU/RAM use.
- Negative test output proving no result is returned when NPU access is denied.

## Existing research

- [Hybrid toolchain assessment](research/EXISTING-PHOENIX-TOOLCHAIN.md)
- [Rust/XRT C API feasibility](research/RUST-XRT-C-API-FEASIBILITY.md)
- [IREE Phoenix NPU1 command and ctrlcode ABI](research/IREE-PHOENIX-NPU1-COMMAND-ABI.md)
- [Rust-only Phoenix artifact pipeline feasibility (deferred)](research/RUST-ONLY-PHOENIX-ARTIFACT-PIPELINE.md)

## Safety boundary

P0 is isolated user-space development plus explicitly invoked NPU tests. No kernel, firmware, bootloader, GRUB, initramfs, BSPWM, SDDM or desktop changes. Driver replacement or firmware replacement requires separate explicit approval after version-specific compatibility analysis.
