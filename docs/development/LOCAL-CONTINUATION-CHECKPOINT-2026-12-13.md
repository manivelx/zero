# ZERO local continuation checkpoint — 2026-12-13

This is a resume note for the active Phoenix XDNA1 command-model work. It does not claim that a ZERO command model has compiled, run on the NPU, or passed acceptance.

## Repository and remote

- Repository: `/home/mr/Projects/zero`
- Branch: `audit/reviewed-fixes`
- Expected base: `39ce42d038806f5e7748e1ac649aed240f8b9754`
- Latest pushed commit before this checkpoint: `7c0c126 Record XDNA1 Whisper compiler follow-up`
- The repo must remain ZERO-only. Do not touch MRX Desktop or its repository.

## Durable local files

- Experiment root: `/home/mr/Downloads/zero-npu-lab/`
- Full Whisper Tiny encoder import/compile artifacts: `/home/mr/Downloads/zero-npu-lab/whisper-npu-build/`
- Encoder crash reproducer: `crash.mlir`
- Original failure log: `encoder-compile.log`
- Per-pass compiler IR: `ir-dumps/`
- Static-shape re-import failure: `encoder_static.mlir` and `encoder-static-compile.log`
- Compiler source worktree: `/home/mr/.codex/worktrees/zero-amd-aie/phoenix-source`
- Compiler build tree: `/home/mr/.codex/worktrees/zero-amd-aie/phoenix-iree-build`
- Isolated XRT/package experiment: `/home/mr/Downloads/zero-npu-lab/xrt-local/`
- Public XDNA1 Whisper encoder reference checkout: `/home/mr/Downloads/zero-npu-lab/whisper-xdna/`, commit `d43cb82843c548d3231c5352d0c8feec016084ff`

## Latest compiler evidence

The pinned IREE build with Torch-MLIR input enabled compiles successfully. The public Whisper Tiny.en ONNX encoder imports successfully. Its AMD-AIE ObjectFifo compile still fails before producing a VMFB: after an isolated, uncommitted higher-rank copy-tiling experiment passed the first assertion, `AMDAIEConvertToDma` crashed during verification because generated `amdaie.dma_cpy_nd` static/dynamic stride metadata is inconsistent on a batch-matmul dispatch. Static-shape rewriting does not make the graph compile; other reductions/copies, subview offsets, and dynamic slice sentinels fail. All experimental changes are confined to the third-party compiler worktree, not ZERO.

An earlier generic IREE BF16 256×256 matmul smoke did compile and dispatch on the physical Phoenix NPU, with every output element checked. Its existing evidence is `/home/mr/Downloads/zero-npu-lab/iree-npu1-smoke-20261208-201633/phoenix-iree-npu1-smoke.log` (`RESULT=PASS`). This proves a generic kernel path only; it does not prove ZERO command-model compilation or inference.

## Toolchain setup in progress

- The installed OS kernel/driver/firmware/boot configuration have not been changed.
- XRT 2.25 and CachyOS XDNA plugin 2.21.75 were extracted to `xrt-local/root/`; they are ABI-incompatible. `xrt-smi` reports an unresolved symbol. No NPU device was opened with this mismatched pair.
- Matching XRT 2.21.75 and plugin 2.21.75 packages were downloaded and signature-verified, then extracted to `xrt-local/root-2.21.75/`. No package was installed system-wide. `pyxrt` imports from this tree. `xrt-smi --version` still reports that its packaged executable expects `/usr/lib/libxrt_core.so.2`, because the package was extracted rather than installed. No NPU device was opened during this setup.
- Private environment: `/home/mr/Downloads/zero-npu-lab/xrt-local/ironenv/`, Python 3.14, MLIR-AIE 1.5.0, Peano `22.0.0.2026120415+f09f544d`, NumPy installed. `cloudpickle` and `ml_dtypes` are still missing for the full IRON Python import.
- Compatibility environment for the `whisper-xdna` reference: `/home/mr/Downloads/zero-npu-lab/xrt-local/ironenv-1.3.4/`, Python 3.14, MLIR-AIE 1.3.4, Peano `21.0.0.2026062301+cb664e8c`, NumPy, `ml_dtypes`, `cloudpickle`, `aiofiles`, and `rich` installed. The reference's `rowops.py` imports successfully in this environment.
- Actual AOT compile-only progress: the reference GELU row kernel (`g4f`, 1536×1536) produced `/home/mr/Downloads/zero-npu-lab/xrt-local/iron-aot/g4f_1536x1536.xclbin` and `g4f_1536x1536.bin`. XRT 2.21.75 `xclbinutil --info` recognized the XCLBIN and its AIE partition sections. SHA-256: XCLBIN `3aa95a7807e8b4322ebe60645bbcc42f75d209802cf2a915e5ff2008339748ae`, instruction binary `1d98e724005f3a4e2e56b055b87f3f146e990b217c83e7c222406414b7cf3d98`.
- Synthetic dispatch attempt: `/home/mr/Downloads/zero-npu-lab/xrt-local/test_gelu_kernel.py` and `.log`. With matching extracted XRT/plugin and `XILINX_XRT` set, XRT failed before loading/dispatching the kernel: `mmap(... len=67108864 ... offset=4294967296) failed (err=-11)`, while both soft and hard `RLIMIT_MEMLOCK` are 8192 KiB. No inference result was produced. No system resource limit or service configuration has been changed. The public XDNA1 guide identifies this 64 MiB `MAP_LOCKED` failure as insufficient memlock; a host/session resource-limit change is required before another physical kernel dispatch attempt.
- The public `whisper-xdna` project demonstrates Whisper encoder work on XDNA1, but its decoder runs on CPU, so it cannot be adopted as ZERO's learned inference path.

## Data and safety boundary

- The private dataset has not been accessed during this compiler phase; no private audio was uploaded.
- The test split remains sealed.
- ZERO requires every learned stage, including ASR decoding/token choice, to run on XDNA1. CPU may handle deterministic host I/O, DSP, Rust parsing, safety, and OS actions only.
- No live action is enabled. No shutdown/restart behavior is enabled.
- No microphone test has run in this phase.

## Next steps

1. Continue compile-only IRON work for the additional Whisper encoder operations using the compatibility environment; preserve all XCLBINs and logs under `xrt-local/`.
2. Do not repeat physical dispatch until the owner session's memlock limit allows the 64 MiB XRT mapping. This tool session has `NoNewPrivs` set and cannot elevate or adjust the host/user-manager limit. Do not modify system configuration or restart the user's session from here.
3. Establish whether the low-level Phoenix path can support the complete Whisper graph, including NPU token decoding. Do not treat an encoder-only CPU-decoder path as satisfying ZERO.
4. Update this checkpoint and `docs/STATUS.md`, commit, and push after meaningful state changes so interrupted work can resume.
5. Preserve private-data, test-seal, and no-live-action rules throughout.
