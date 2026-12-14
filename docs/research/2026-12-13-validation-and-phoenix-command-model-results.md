# ZERO validation and Phoenix command-model attempt — 2026-12-13

## Repository and validation checks

- Repository: `audit/reviewed-fixes`, starting commit `39ce42d038806f5e7748e1ac649aed240f8b9754`.
- `cargo fmt --all -- --check`, trainer formatting, workspace tests, trainer tests, strict workspace/trainer Clippy, the Rust-only policy script, shell syntax checks, and `git diff --check` passed after the changes in this report.
- The prepared audio-audit patch was already present in the repository; older patch files under `~/Downloads` did not apply to this checkout and were not reapplied.
- The installed shared IREE runtime's required AMD-AIE symbols passed verification; the Rust Phoenix inference example compiled, dynamically linked to `libiree_runtime_unified.so`, and resolved its runtime dependencies. This host build did not open the NPU or run inference.

## Read-only local corpus diagnostics

The Rust `zero-audio-audit` command inspected the existing corpus without reading held-out test audio:

- 180 train rows and 122 validation rows were present in the manifest; the experiment selected 90 rows from validation session `validation-20261206-0739`.
- 302 train/validation WAV files were inspected; decode/path failures: 0.
- Two training WAVs exceeded the clipping heuristic. They were retained, consistent with the owner's earlier review.
- All 302 inspected inputs were 48 kHz and are resampled to 16 kHz by the shared frontend.
- Test manifest rows were counted only; 90 test WAVs were not opened.

The two flags are signal heuristics, not evidence that clipping caused the validation errors. The audit report is stored privately under `~/Downloads/zero-audio-audit-20261213-123013.log` and is not part of this repository.

## Why the current validation is weak; what the transcript field does

The non-test manifest rows were checked without opening their WAV files. All 180 training rows and all 122 validation rows have non-empty transcripts and command labels. Every class has 20 training examples. Validation has 10–20 examples per class. The manifest contains one speaker in the train/validation rows, split across two train sessions and two validation sessions. Training transcripts include “Increase the volume,” “Turn the sound up,” and “Make it louder” under `volume_up`, and “Decrease the volume,” “Turn the sound down,” and “Make it quieter” under `volume_down`. The labeled examples distinguish the intended meanings.

The current nine-class trainer does not use those transcripts as model targets. It extracts a 640-value audio feature vector and trains the MLP to predict the supplied class ID; transcripts are metadata used for split-leakage checks. The model can learn that audio features from the labeled “volume up” recordings map to `volume_up`, but the transcript column is not what teaches it the words or their language meaning. Twenty recordings per class from one speaker are enough to fit the training set (the width-32 run reached 100%), but not enough to show reliable generalization across sessions, speakers, accents and microphones; validation remained about 42%. The features/MLP design also contributes: training accuracy saturates while validation is low, which is direct evidence of overfitting. The audio audit found no decode/path failure, so this is not evidence of a corrupt corpus.

For a public, multi-speaker product, pretrained ASR followed by deterministic Rust intent parsing remains a better research direction than fitting a personal classifier from 20 examples per class. It is not an immediate fix: the complete learned model and decoder must execute locally on Phoenix, and validation performance must meet policy before acceptance. The earlier Moonshine suggestion referred to Moonshine v2 Tiny Streaming (34M parameters), but the local `wavo` diagnostic used the older, non-streaming `moonshine-tiny` Q8 model; it did not test v2. Moonshine v2 Tiny has 33.57M parameters and a full-attention autoregressive decoder, which is a material compiler/runtime concern for an NPU-only design ([Moonshine model catalogue](https://github.com/moonshine-ai/moonshine/blob/main/docs/models/available-models.md), [streaming paper](https://download.moonshine.ai/docs/moonshine_streaming_paper.pdf)).

### Local validation-only ASR comparison and choice

To choose a concrete next compiler target, two quantized models were run locally using the Rust `wavo` diagnostic on the owner's explicitly selected NVIDIA GT 740. Only rows with `split=validation` were read; the held-out test rows and audio were not used. The private comparison output is under `~/Downloads/zero-npu-lab/validation-asr-comparison.tsv`, not in the repository. This is a personal one-speaker validation experiment, not an independent benchmark.

| Local Q8 model | Completed validation clips | Weighted WER on completed clips | Exact ZERO intent after Rust parser | Failures |
|---|---:|---:|---:|---:|
| Whisper Tiny.en | 114/122 | 37.2% | 62/114 (54.4%); 62/122 if failures count as incorrect | 8 |
| Moonshine Tiny (legacy, non-streaming) | 110/122 | 73.5% | 48/110 (43.6%); 48/122 if failures count as incorrect | 12 |

These scores make Whisper Tiny.en the choice for the next Phoenix compile-feasibility investigation, not a product or acceptance choice. Whisper Tiny.en is a 39M-parameter English-only encoder-decoder ASR model ([model card](https://huggingface.co/openai/whisper-tiny.en), [Whisper project](https://github.com/openai/whisper)). The parser was expanded with direct command paraphrases visible in validation references. As expected, its exact mapping score on those same references rose to 122/122; this is a validation fit and provides no held-out generalization evidence. With actual ASR output, 52/114 completed Whisper results and 62/110 completed Moonshine results still mapped to `Unknown`. The parser emitted no false command for any validation `unknown` row and no wrong shutdown/restart intent; rejected outputs fail closed. Recognition quality, not only parser coverage, remains a problem.

On one fixed validation clip, a process monitor sampled about 163 MiB peak host RSS for Whisper and about 138 MiB for Moonshine before its GPU run failed. The Q8 model files are about 46 MB and 35 MB, respectively. These figures describe the diagnostic only; they are not Phoenix/NPU memory measurements. A reasonable planning estimate for a single quantized Tiny model plus input, decoder cache and buffers is roughly 0.2–0.5 GiB of host-visible RAM, but the actual NPU allocation and compiler scratch are not yet known. Upstream Whisper documentation lists about 1 GB required VRAM for its Tiny model; that GPU figure must not be substituted for NPU memory use. On this PC, 32 GiB of system RAM is available, so RAM is not the present blocker.

The choice is therefore: continue with Whisper Tiny.en Q8 as the primary Phoenix feasibility target because it materially outperformed the tested legacy Moonshine Tiny Q8 on validation, while retaining Moonshine v2 as an alternate architecture only if Whisper's full encoder-decoder graph cannot be compiled. Do not run the model on CPU or GPU in the ZERO application; those devices were used only for this explicitly requested local comparison. The eventual app must keep the whole learned recognizer on the NPU and use ordinary Rust for deterministic parsing and the confirmation gate. No model is accepted, no thresholds are frozen, and the test split stays sealed.

The initial trainer version did canonicalize test audio paths while parsing the manifest, although it never decoded or read test WAV contents. That metadata touch was unnecessary. Validation-only loading now skips a test row immediately after identifying the split field, before checking its label, transcript or path. The regression test supplies an invalid test label and a missing absolute path and confirms the row is ignored. Subsequent validation-only experiments loaded only train/validation audio. The manifest TSV itself is read and hashed for integrity; test audio bytes remain untouched.

## Validation-only candidates and follow-up

The existing v2 evidence favored width 16 with AdamW weight decay 1.0: 40.00% best validation macro accuracy and 2.169682 macro loss. A repeat using seed `20261205`, 180 training samples, the selected 90-sample validation session, and no augmentation reproduced those values. Training reached 99.44% accuracy by early stopping at epoch 26. The maximum-over-epochs validation score is optimistic: the 95% Wilson interval for 36/90 correct is approximately 30.49%–50.33%, before accounting for checkpoint selection.

Raw validation recall by class was: unknown 80%, show_time 10%, media_play_pause 60%, volume_up 20%, volume_down 60%, open_terminal 30%, lock_screen 40%, shutdown 40%, restart 20%. This remains far below the project's provisional targets and is not an accepted model.

An explicit opt-in was added to export a validation-only candidate after validation checkpoint selection and validation-only rejection calibration. It does not evaluate or read test audio, and writes hash-bound model, normalization, MLIR, metrics, learning-curve and integrity artifacts. Its sidecar records `test_audio=not_read`, `test_evaluation=skipped`, and `model_acceptance=not_claimed`. Default validation-only runs still skip export.

Private candidate output: `~/Downloads/zero-command-model-20261213-123359/`. Validation standard/destructive rejection margins: `0.34982479` / `2.93446922`. These are calibration values from the selected validation set, not independent safety evidence.

A follow-up used all 122 validation rows (rather than only the 90-row validation session), with the same 180 training rows and test split excluded. Checkpoint selection still examined validation each epoch, so every headline remains optimistic and is not held-out performance:

| Hidden width | Train augmentation | Best validation macro accuracy | Best macro loss | Selected ordinary accuracy | Peak training accuracy |
|---:|:---:|---:|---:|---:|---:|
| 4 | Yes | 32.59% | 2.122098 | 32.79% (40/122) | 62.22% |
| 8 | Yes | 35.19% | — | 36.89% (45/122) | 94.44% |
| 16 | No | 37.96% | 2.158607 | 39.34% (48/122) | 99.44% |
| 16 | Yes | 39.63% | 2.022598 | 40.16% (49/122) | 98.33% |
| 32 | Yes | 41.30% | 2.039759 | 41.80% (51/122) | 100% |

The width-16 augmented run's nominal Wilson interval for 49/122 is 31.89%–49.03%; the width-32 augmented run's nominal interval for 51/122 is 33.43%–50.67%. These intervals do not correct for repeated checkpoint selection on the same validation set. The width-32 run examined 35 epochs and reached 100% peak training accuracy. Augmentation and width 32 improved the validation point estimates only slightly and did not resolve overfitting. Width 32 is not frozen as the candidate.

A Rust nearest-centroid baseline fit one normalized prototype per class using only the 180 training samples and scored the same 122 validation samples. It reached 30.33% ordinary accuracy and 29.26% macro accuracy, below the MLP. The baseline remains diagnostic and is not exported.

The provisional policy requires at least 90% accuracy, 0.90 macro F1, at least 0.80 recall in every class, unknown false acceptance no higher than 5%, and zero unintended shutdown/restart activations. These experiments are far below those targets. No new candidate or thresholds were frozen or exported, and test evaluation was skipped.

The trainer also had labeled a Wilson interval derived from macro accuracy as ordinary validation accuracy. That statistic is invalid for the imbalanced 122-row split. The code now reports a nominal interval from the selected model's exact correct count and labels the checkpoint-selection optimism; metrics no longer emit the mislabeled interval.

## Phoenix compiler result

The candidate was compiled with IREE AMD-AIE `fddfec1be6ceefbdb890079d957947dfa1fe0848`, IREE submodule `26083307b8753a11870b8caf590afea15c9429fa`, Peano `19.0.0.2025052701+31d2aa6e`, target `npu1_4col`, and backend `amdxdna`. The unmodified compiler aborted with exit 134 in pinned MLIR `LinalgOps.cpp` at `commonPermutationOfPackAndUnPackOp`: assertion `innerPermutation.size() == metadata.innerDimsPos.size() && isPermutationVector(innerPermutation)` failed. A GDB backtrace traced this through `PackOp::createTransposedClone`, `linalg::packTranspose`, and AMD-AIE's `AMDAIEPackAndTransposePass`.

After the owner authorized full access, a separate AMD-AIE worktree was created at `/home/mr/.codex/worktrees/zero-amd-aie/phoenix-source`; its original checkout and install were left untouched. An isolated IREE build completed successfully (`ninja iree-compile`). Experimental backend changes corrected rank-specific pack permutations, second-level packed-loop indexing when the unit M tile is omitted, and per-dispatch tiling selection for elementwise ops. This removed the original assertion and reached later compiler stages, but did not produce a VMFB:

- AIR lowering now reports unsupported DMA memory spaces/materializations and an invalid `memref.expand_shape` for the two matmuls. The final scalar argmax dispatch also fails because the backend does not support a dispatch with no root compute op.
- ObjectFifo lowering reports unsupported non-zero subview base offsets, missing `linalg.unpack` lowering, and unsupported materializations; it also cannot lower the final scalar argmax dispatch.
- Compiler logs and generated dumps are stored locally under `~/Downloads/zero-command-model-20261213-123359/phoenix-command-compile-fixed/`.

The experimental third-party compiler edits remain isolated in that separate worktree and are not part of the ZERO repository. The compiler executable built; the ZERO command graph did not. No VMFB was produced, no NPU device was opened, no dispatch occurred, and no microphone test ran.

Clean standalone matmul probes were also compiled with the isolated compiler to distinguish graph complexity from a toolchain limitation. A synthetic F32 `2x640 * 640x256` matmul failed AIR DMA legalization with external/internal memory-space errors. BF16 probes (`4x640 * 640x256`, then `256x640 * 640x256`) reached AIE descriptor checks but failed with inner-stride/layout validation and a descriptor-dimension limit. The ObjectFifo BF16 probe also failed the descriptor stride check. No synthetic or ZERO VMFB was produced. The Peano 22 wheel was downloaded into a separate local directory and its SHA-256 matched `9287150ed7bc6be501c4c0d8f36448bfd7606600eb2989cd056aa23f5e86fc5a`; retrying the ZERO graph with it produced the same AIR and shape-lowering errors. This rules out the original graph alone as the sole cause, but does not establish a working standalone Phoenix kernel.

## Follow-up: clean kernel and pipeline flags

A later public XDNA1 workflow suggested isolating dense operations as clean BF16-input/FP32-output matmuls padded to at least 256 and using the AIR/pack-peel route for `npu1_4col` ([workflow description](https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux/tree/main/tools/npu-trim)). I reproduced the clean `linalg.fill` + `linalg.matmul` shape as a 256x640x256 kernel outside the repository and compiled it with the isolated compiler. The AIR pipeline failed during translation because a generated `aie.dma_bd` had four dimensions where the descriptor supports at most three. Repeating with the locally verified Peano 22 install produced the same descriptor failure. The ObjectFifo/four-level experiment advanced through tiling and kernel generation but could not emit the PDI: local memory bank allocation failed, and the requested `npu1/peano/matmul.cc` kernel source is absent from the installed compiler tree. It produced no VMFB. These results narrow the blocker to target-specific data movement, memory placement and kernel availability; they do not establish an alternative compiler or executable model.

Padding the final score matmul from 9 to 16 columns did not remove the original assertion. Replicating each input across a four-row batch got past that assertion, but the unmodified compiler then failed in later lowering. The alternate four-level pack-peel pipeline terminated with a floating-point exception. Both graph-shape experiments were removed from product code because neither produced a VMFB. Their compile dumps remain in private Downloads directories. Do not claim command-model compilation, NPU inference, or microphone-to-command completion.

## Toolchain choice

Continue with the authorized hybrid build: ZERO application, trainer, policy and integration stay Rust; the pinned IREE AMD-AIE/Peano toolchain supplies the Phoenix compiler backend and the Rust runtime adapter executes the generated VMFB. A full compiler rewrite in Rust is not justified by the current evidence and would not resolve this pinned backend defect by itself. Keep the separate Rust-only AIE research branch preserved.

## Follow-up: ONNX encoder import and ObjectFifo DMA verifier crash

The isolated IREE build was reconfigured to enable the exact pinned Torch-MLIR revision and rebuilt successfully with `iree-compile`. A public Xenova Whisper Tiny.en fp16 ONNX encoder was imported to Torch MLIR using the local importer. This used public model files only; no private audio or dataset material was involved.

The first AMD-AIE compile using the ONNX input pipeline aborted in `setRootConfigForElementwiseCopyPipeline`, whose rank-one assertion was too narrow for the imported graph. In the separate compiler worktree only, an experimental change extended its tile vectors to the input rank and selected a non-unit dimension. Rebuilding `iree-compile` succeeded. The next compile advanced past that assertion but aborted during `AMDAIEConvertToDma` verification: MLIR's `getMixedValues` assertion found a mismatch between static strides and dynamic stride operands for generated `amdaie.dma_cpy_nd` metadata in `torch_jit$async_dispatch_25_batch_matmul_Dx1500x384x1536_f16xf16xf32`.

The current compile log, crash reproducer, and per-pass IR dumps are in `~/Downloads/zero-npu-lab/whisper-npu-build/` (`encoder-compile.log`, `crash.mlir`, `ir-dumps/`). The higher-rank tile experiment remains uncommitted and isolated from the ZERO repository. No VMFB exists; the NPU was not opened and there was no inference or microphone test. This is still a compiler/toolchain blocker, not evidence that the Whisper candidate runs on XDNA1. The prior decision to keep all learned inference NPU-only remains unchanged.

An additional offline experiment specialized the public encoder ONNX symbolic dimensions (batch 1, 80 mel features, 3000 input frames, 1500 encoder frames) and re-imported it. The static graph still did not compile: the AMD-AIE backend reported unsupported reduction/copy configurations, non-zero subview base offsets, and `tensor.extract_slice` metadata that retained dynamic sentinels. No static VMFB was emitted. The static ONNX/MLIR files and compile log remain in the same private build directory.

Current public XDNA1 research shows a useful precedent but not a ready ZERO solution. [`whisper-xdna`](https://github.com/drakosha/whisper-xdna) reports Whisper Tiny's 74 encoder GEMMs on Phoenix XDNA1 with MLIR-AIE/IRON, and states its service runs the decoder on CPU; its tests and implementation are Python-driven. That violates ZERO's NPU-only learned inference boundary as-is. It may inform a separate implementation of encoder kernels, but ZERO would still need a decoder on the NPU and Rust host orchestration. The [MLIR-AIE/IRON project](https://github.com/Xilinx/mlir-aie) is a lower-level programming/compiler stack, not a ready general-purpose ONNX Whisper runtime. The most direct reports for the encoder's demonstrated scope and CPU decoder are in the project's [hardware and accuracy notes](https://github.com/drakosha/whisper-xdna#does-it-produce-the-right-answer) and [runtime description](https://github.com/drakosha/whisper-xdna#what-is-in-here).

## Local userspace setup checkpoint

The PC has a Phoenix device node but lacked XRT userspace. No system packages were installed and no kernel, driver, firmware or boot files were touched. CachyOS XRT 2.25 and its available AMD XDNA plugin 2.21.75 were verified and extracted privately; that pair is ABI-incompatible (`xrt-smi` reports an unresolved symbol), so the device was not opened. Matching XRT/plugin 2.21.75 packages were then signature-verified and extracted to `~/Downloads/zero-npu-lab/xrt-local/root-2.21.75/`. `pyxrt` imports from that isolated root. The packaged `xrt-smi` still expects `/usr/lib/libxrt_core.so.2` because the package has not been system-installed; this is not treated as a successful device probe.

An isolated Python 3.14 environment at `~/Downloads/zero-npu-lab/xrt-local/ironenv/` now contains MLIR-AIE 1.5.0, Peano `22.0.0.2026120415+f09f544d`, and NumPy. `cloudpickle` and `ml_dtypes` remain missing. Do not open the NPU with the mismatched XRT pair. See the [local continuation checkpoint](../development/LOCAL-CONTINUATION-CHECKPOINT-2026-12-13.md) for artifact locations and next steps.

For the public `whisper-xdna` reference's API, a second isolated Python 3.14 environment uses MLIR-AIE 1.3.4 and its pinned Peano `21.0.0.2026062301+cb664e8c`. Its `rowops.py` imports successfully. Compile-only `gelu_row4f` at 1536×1536 produced XCLBIN SHA-256 `3aa95a7807e8b4322ebe60645bbcc42f75d209802cf2a915e5ff2008339748ae` and instruction-binary SHA-256 `1d98e724005f3a4e2e56b055b87f3f146e990b217c83e7c222406414b7cf3d98`. `xclbinutil --info` recognized the artifact and its AIE partition sections. The subsequent synthetic XRT dispatch stopped before kernel load because the process hard/soft memlock limit is 8192 KiB and XRT needs a 64 MiB `MAP_LOCKED` mapping; this matches the documented [XDNA1 XRT memlock failure](https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux/blob/main/docs/GOTCHAS.md). No NPU kernel inference result was produced by this attempt, no system limit was raised, and the command model remains uncompiled.

Follow-up compile-only work fetched the pinned MLIR-AIE `v1.3.4` source (commit `ed23bba7381b6f0680775fd3b6110d9268d27f43`) and used its `whole_array.py` design with the matching Peano 21 compiler. It produced BF16-input overlays for Whisper Tiny's padded conv1 and conv2 im2col dimensions, FFN expansion and contraction, Q/K/V projection, and attention QK and AV shapes. The XCLBIN and instruction-binary hashes are recorded in the local continuation checkpoint. These compile-only shapes demonstrate several usable primitive kernels, but do not constitute the 74-operation encoder graph, a Whisper token decoder, a Rust product integration, or NPU inference. The 8 MiB host memlock ceiling still blocks XRT initialization before any kernel dispatch.

### Decoder feasibility follow-up — 2026-12-14

A 4096-column BF16-to-FP32 matmul overlay compiled for a chunk of Whisper Tiny's vocabulary projection, and the public IRON multi-column BF16 row-reduce-max example compiled with capacity for 65,536 padded vocabulary entries. All 12 XCLBINs in the isolated artifact directory contain an AIE partition according to XRT 2.21.75 `xclbinutil`. This does not close decoder feasibility: the reduction returns only the maximum value, not its token index; the full autoregressive decoder and NPU-resident indexed argmax remain unimplemented. No kernel was dispatched because the process memlock limit remains 8 MiB.

Read-only inspection traced the memlock ceiling to the active systemd user manager's `DefaultLimitMEMLOCK=8388608` (soft and hard). The host's `@realtime` unlimited rule does not apply to the current account, which is not in that group. PID 1's larger limit does not change the already-running user manager. The 64 MiB host/session requirement and this finding are recorded in the continuation checkpoint; no system configuration or session state was changed.
