# ZERO local continuation checkpoint — 2026-12-13

This is a resume note for the active Phoenix XDNA1 command-model work. It does not claim that a ZERO command model has compiled, run on the NPU, or passed acceptance.

## Repository and remote

- Repository: `/home/mr/Projects/zero`
- Branch: `audit/reviewed-fixes`
- Expected base: `39ce42d038806f5e7748e1ac649aed240f8b9754`
- Latest pushed commit before this checkpoint: `eeb8c3be1243ed4b5de6ae511f74d7be222337aa` (`Record IRON kernel compile and memlock blocker`)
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
- Matching MLIR-AIE source checkout: `/home/mr/Downloads/zero-npu-lab/mlir-aie-v1.3.4/`, tag `v1.3.4`, commit `ed23bba7381b6f0680775fd3b6110d9268d27f43`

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
- Additional compile-only overlay progress: using the pinned MLIR-AIE v1.3.4 `whole_array.py` example and Peano 21, BF16-input/FP32-output matmuls compiled for Whisper Tiny encoder shapes: `1536×384×1536` (FFN expansion), `1536×1536×384` (FFN contraction), and `1536×384×384` (Q/K/V projection). XCLBIN and instruction files are in `/home/mr/Downloads/zero-npu-lab/xrt-local/iron-aot/`. Their SHA-256 pairs (XCLBIN, instruction binary) are respectively: `251002c34fa00c87e25aa28aaf286f9d1b482c62afc6ebd3e8a3a5e661db1cac` / `87f74515e4b1937c631b954cc6ea7a558943da77c25a7f266d5a82a6749ea461`; `ebd7e8af8a19b3696e1ed56eff11206f6cd269078f847c5276a3f5bdf68e5c88` / `359f55c1bbdef04fcf88b7dcfd30f5aa63ac8ae0d2b4b5214eb292b13418f25b`; `343a6ee0d2dc19eb3370d7c690b192e43dfb52ce95ab4ec2ea6ec5696526b0e0` / `b2715be30ed4c3d6c4cd22b61d8ae12d8a1f6a525fb4da74757c3b26bee55ce2`. These are offline AOT compile results only; they do not show NPU execution or a complete command-model graph.
- The pinned whole-array design also compiled BF16-input/FP32-output convolution-lowering shapes `3072×256×512` (Whisper Tiny conv1 after im2col and padding) and `1536×1152×512` (conv2), plus a BF16-output attention QK shape `1536×64×1536` and FP32-output AV shape `1536×1536×64`. Explicit XRT 2.21.75 `xclbinutil --info` checks found the `AIE_PARTITION` section in all four XCLBINs. SHA-256 pairs (XCLBIN, instruction binary): conv1 `25a509e48a2f65e6714c975c108204b4ea0e9353af1c572941bcb4c9ab00be96` / `18e0d84ffb9443b16d45effdfd3b33264eb6fa86eb60aec98dce4e384f978322`; conv2 `96a69a1a41fdab88d89d7d6a11194175c1ae6173514b5b84004638aae2aa5308` / `65783b054f01ea1de8d23a02a4c352937b9412067bb6b99bbd4577a00c22b73e`; QK `8a10a1bb67d917f3c48d24fd22ba82f38336fcbc755e5c9d3cabf0b6931adf38` / `4b54695250970c82a8dbb3630cc1b8516c43fd37d03ee454337be6997446d72d`; AV `afccb4dbdaceb7ed994ffea6803b86ddcff703939e1f03a4ad6fdfd00b9a3c82` / `f2162de1b042ed8e3f804c9de1577a83a3eed6012580a12b7be5afbfe7566dac`. This expands primitive coverage only; it does not show that the reference's full encoder graph is executable or NPU-only.
- Synthetic dispatch attempt: `/home/mr/Downloads/zero-npu-lab/xrt-local/test_gelu_kernel.py` and `.log`. With matching extracted XRT/plugin and `XILINX_XRT` set, XRT failed before loading/dispatching the kernel: `mmap(... len=67108864 ... offset=4294967296) failed (err=-11)`, while both soft and hard `RLIMIT_MEMLOCK` are 8192 KiB. No inference result was produced. No system resource limit or service configuration has been changed. The public XDNA1 guide identifies this 64 MiB `MAP_LOCKED` failure as insufficient memlock; a host/session resource-limit change is required before another physical kernel dispatch attempt.
- The public `whisper-xdna` project demonstrates Whisper encoder work on XDNA1, but its decoder runs on CPU, so it cannot be adopted as ZERO's learned inference path.

## Data and safety boundary

- No private audio contents were opened or processed during this compiler phase; no private audio was uploaded. The held-out test audio remains untouched.
- The test split remains sealed.
- ZERO requires every learned stage, including ASR decoding/token choice, to run on XDNA1. CPU may handle deterministic host I/O, DSP, Rust parsing, safety, and OS actions only.
- No live action is enabled. No shutdown/restart behavior is enabled.
- No microphone test has run in this phase.

## Next steps

1. Continue compile-only IRON work for the remaining Whisper encoder and decoder operations; preserve all XCLBINs and logs under `xrt-local/`.
2. Launch authorized physical kernel diagnostics through transient user services with `LimitMEMLOCK=64M`; the long-running interactive shell still has its old 8 MiB ceiling.
3. Establish whether the low-level Phoenix path can support the complete Whisper graph, including NPU token decoding. Do not treat an encoder-only CPU-decoder path as satisfying ZERO.
4. Update this checkpoint and `docs/STATUS.md`, commit, and push after meaningful state changes so interrupted work can resume.
5. Preserve private-data, test-seal, and no-live-action rules throughout.

## Resume update — 2026-12-14

After the preceding checkpoint, two decoder-feasibility compile-only artifacts were produced with the same pinned MLIR-AIE v1.3.4 / Peano 21 environment:

- `/home/mr/Downloads/zero-npu-lab/xrt-local/iron-aot/mm_512x384x4096_decoder-vocab-chunk.xclbin` plus `.bin`: BF16-input/FP32-output matmul, a 4096-column chunk of Whisper Tiny's 51,864-token vocabulary projection. SHA-256: XCLBIN `13a3fc196f9347f47bf2d0cc2b55c9c6f86b8a5f113f797ff402723bc3f609c9`; instruction binary `eff181fe055b77cc0bb4bed4129af80c019a7bd82c8e937ce8a7394ce599486a`.
- `/home/mr/Downloads/zero-npu-lab/xrt-local/iron-aot/vocab_row_reduce_max_65536_bf16.xclbin` plus `.bin`: public multi-column BF16 row max reduction, configured for 65,536 values (131,072 input bytes) to cover the padded vocabulary row. SHA-256: XCLBIN `4383ade16bebcb982da4ef0e9bf51fdefc7df7fc307a3b89285d1a191767ec30`; instruction binary `fad048bc5150d9c59380df87546b99c86989b326838acc8be7aad2b2e3ce83ca`.
- Explicit XRT 2.21.75 `xclbinutil --info` confirmed the `AIE_PARTITION` section for all 12 XCLBINs now in `iron-aot/`.

This is not decoder completion. The available reduction returns a maximum value, not the vocabulary index. A separate NPU-resident indexed argmax (with defined tie handling), full autoregressive decoder graph, runtime memory/latency measurements, Rust integration and physical dispatch are still outstanding. Current session limits remain soft/hard 8192 KiB with `NoNewPrivs: 1`; no dispatch was attempted because XRT needs the 64 MiB locked mapping. No system or user-manager setting was changed.

Read-only host configuration inspection on 2026-12-14 confirmed the cause: `systemctl --user show` reports `DefaultLimitMEMLOCK=8388608` and `DefaultLimitMEMLOCKSoft=8388608`; the active `systemd --user` process also has 8192 KiB hard/soft limits. PID 1 has a larger limit, but that does not propagate to the existing user manager. `/etc/security/limits.d/99-realtime-privileges.conf` grants unlimited memlock only to `@realtime`, and account `mr` is not in that group. The systemd user.conf has no explicit memlock override. No configuration was written. Raising the limit for a future owner session needs an administrator-controlled host/user-session configuration change and a new user-manager/login session; this agent session is constrained by `NoNewPrivs: 1` and cannot raise the inherited hard limit.

The owner applied the per-user default at `/home/mr/.config/systemd/user.conf.d/60-zero-xdna-memlock.conf` and privileged override `/etc/systemd/system/user@1000.service.d/60-zero-xdna-memlock.conf`, then restarted the user manager. The new manager PID 133388 has 65536 KiB hard/soft memlock; `systemctl --user show` reports 67108864 bytes. The old interactive shell still reports 8192 KiB, so hardware commands were run through transient user services with `LimitMEMLOCK=64M`.

### Synthetic Phoenix dispatch results — 2026-12-14

All input data below is seeded synthetic numeric data. No private audio was opened; no product model or full speech graph was executed.

- GELU row kernel: `test_gelu_kernel.py` dispatched a 1536×1536 F32-input/BF16-output kernel. All values were finite; RMSE versus tanh-GELU was `0.00173514`; `RESULT=PASS`. Log: `/home/mr/Downloads/zero-npu-lab/xrt-local/gelu-npu-smoke-20261214.log`; transient service peak memory reported 213 MiB.
- Whisper Tiny Q/K/V-sized BF16-input/FP32-output matrix multiplication (1536×384×384): XRT reported average NPU time `474.0 µs`, end-to-end `640.2 µs`, `955.72 GFLOPS`, and `PASS!`. Log: `/home/mr/Downloads/zero-npu-lab/xrt-local/whisper-qkv-matmul-npu-smoke-20261214.log`; service peak memory 357.5 MiB.
- Precompiled AOT encoder projection XCLBIN: the raw-XRT path loaded `mm_1536x384x1536.xclbin` and dispatched the 1500×384 by 384×1536 workload. Against the BF16-rounded-input/FP32 NumPy primitive reference, relative L2 error was `1.5e-7`, max absolute error `2.15e-6`; `RESULT=PASS`. Log: `/home/mr/Downloads/zero-npu-lab/xrt-local/aot-matmul-npu-smoke-20261214.log`; service peak memory 183.4 MiB.
- Precompiled vocabulary-projection chunk XCLBIN: the raw-XRT path loaded the `512×384×4096` overlay for a 1×384 by 384×4096 synthetic input. Relative L2 error was `1.5e-7`, max absolute error `9.5e-7`; `RESULT=PASS`. Log: `/home/mr/Downloads/zero-npu-lab/xrt-local/aot-vocab-npu-smoke-20261214.log`; service peak memory 119 MiB.
- Vocabulary-width row max reduction: the public IRON multi-column BF16 reduction ran on 65,536 values (128 KiB input) and returned `PASS!`. Log: `/home/mr/Downloads/zero-npu-lab/xrt-local/vocab-reduce-max-npu-smoke-20261214.log`; service peak memory 259.6 MiB. This returns a maximum value, not its index.
- The Q/K/V and feed-forward contraction AOT shapes were compiled for raw-XRT's padded geometry; their XCLBINs are `mm_1536x384x512.xclbin` and `mm_1536x1536x512.xclbin`. Their hashes are: Q/K/V XCLBIN `45f1ecc13c5c8190886005a576ebeb2ce9ebd7c51c3dfdd461a16b9bc107ce98`, instruction binary `a77f125bc41e75c1fa389f834e522b5f1f53e4ea0554e046389de275176463f2`; contraction XCLBIN `1cb1fd7b18ab79d72626ec006e037b2493293ac161f165f9ae12e3d903e5d152`, instruction binary `89fdfffe3b1a3fb33d23abf83fe1cc6dacfff55b8e6e6d636c09e5d5f9dcf781`. All 14 XCLBINs in `iron-aot/` passed XRT 2.21.75 `xclbinutil --info` inspection for an `AIE_PARTITION` section.

These results prove that the individual AOT/runtime paths can execute numeric primitive kernels on this Phoenix device under the fresh 64 MiB user service. They do not prove the complete Whisper encoder, token decoder/indexed argmax, Rust application path, ZERO command-model inference, model acceptance, or microphone-to-command pipeline. The IREE full-graph compile failure remains unresolved, and the `whisper-xdna` reference still runs its decoder on CPU, so that project is not an acceptable ZERO runtime.

## Resume update — 2026-12-14 (memlock and command graph)

The owner applied a 64 MiB memlock default for the systemd user manager and restarted it. The active manager now reports `DefaultLimitMEMLOCK=67108864` and `DefaultLimitMEMLOCKSoft=67108864`; an already-open terminal still reports soft/hard 8192 KiB. Continue all physical XRT work through new user services with `LimitMEMLOCK=64M`.

Using that limit, synthetic numeric Phoenix diagnostics passed for a GELU row kernel, Q/K/V-sized matrix multiplication, AOT encoder projection, vocabulary projection chunk and 65,536-value max reduction. Logs remain under `~/Downloads/zero-npu-lab/xrt-local/`. They prove only primitive dispatch, not a complete model.

The existing validation-only candidate `~/Downloads/zero-command-model-20261213-123359/` passed integrity checks (manifest SHA-256 `aa1cc38e2144b4836005f24ba4818ad468737425bae5ceab62badba4e9a1610f`). Compile-only using `scripts/npu/phoenix-compile-zero-command-model.sh` still aborts before emitting a VMFB in the pinned IREE toolchain: AIR + `pack-peel` triggers MLIR `commonPermutationOfPackAndUnPackOp`'s invalid-inner-permutation assertion (exit 134). An isolated `objectFifo` + `pack-peel-4-level-tiling` retry ends in a floating-point exception. No VMFB was produced and no NPU was opened for this candidate. The held-out test audio remains sealed, and no private audio was accessed in this continuation.

An additional compile-only IR trace localizes the abort to `zero_command_classifier_dispatch_1_matmul_1x16x640_f32` immediately after `AMDAIETileAndFuse`. The emitted matmul `packing_config` contains zero-sized packed dimensions before the Linalg pack/unpack permutation assertion. The trace and its 12 executable dumps are in `~/Downloads/zero-command-model-20261213-123359/compile-ir-diagnostic-20261214/` (486 IR snapshots); no VMFB was produced.

Next, investigate the pinned compiler's pack/unpack lowering failure or replace this compilation route with a validated Rust-to-AIE path that keeps all learned computation, class selection and rejection on the NPU. Do not use the test split to choose or tune a candidate. Microphone-to-command testing remains blocked until a genuine ZERO VMFB can be loaded and dispatched. Live system actions and shutdown/restart remain disabled.
