# ZERO status update — 2026-12-14

## Phoenix XDNA1 compiler checkpoint

Compile-only MLIR-AIE/IRON work produced XCLBIN and instruction binaries for reference GELU, layer norm and softmax kernels and Whisper Tiny convolution, feed-forward, attention and vocabulary-projection shapes. On 2026-12-14, synthetic GELU, a Whisper-sized Q/K/V GEMM, a precompiled encoder AOT GEMM, a precompiled vocabulary-projection chunk and a 65,536-element row max-reduction all dispatched on Phoenix and passed their numerical checks. Fresh per-user systemd services received 64 MiB memlock; the pre-existing interactive shell still reports 8 MiB. These are primitive-kernel results, not a full Whisper graph or ZERO model inference. The full NPU decoder, indexed argmax, Rust product integration and model acceptance remain incomplete. See the local continuation checkpoint for exact results, paths and hashes.

On 2026-12-14, the public MLIR-AIE vocabulary row max-reduction example compiled and passed on hardware for 65,536 BF16 values, and a 4096-column decoder vocabulary projection chunk compiled and dispatched. All 14 lab XCLBINs pass `xclbinutil` structural inspection. These do not provide token argmax: the reduction emits only the maximum value, and no indexed NPU argmax or full autoregressive decoder exists yet. See the dated resume update in the local continuation checkpoint for paths and hashes.

Read-only host inspection found `systemd --user` originally had an 8 MiB soft and hard memlock ceiling. The owner added the per-user default and `user@1000.service` hard-limit override; the restarted manager now has 64 MiB. The long-running interactive shell remains at 8 MiB, so physical tests were launched with transient user services explicitly configured for 64 MiB. No machine reboot, kernel, driver, firmware or boot configuration change occurred.

The active user manager reports a 64 MiB default and 64 MiB hard limit. New `systemd-run --user` services can dispatch NPU kernels with that limit. The original interactive shell still reports 8 MiB; no attempt was made to raise that existing shell in place.

The working branch `audit/reviewed-fixes` was validated locally from expected base `39ce42d038806f5e7748e1ac649aed240f8b9754`. Workspace tests (299), standalone trainer tests (122), strict Clippy, formatting, shell regressions and Rust-only policy passed. The installed shared IREE runtime linked successfully to the Rust Phoenix inference example; this did not open the NPU.

**Architecture decision confirmed:** every learned stage in ZERO, including an ASR encoder and autoregressive token decoder, command/wake model, and learned rejection/class selection, must execute on Phoenix XDNA1. CPU code is limited to deterministic host I/O, DSP, Rust intent parsing, safety policy and OS actions. GPU/CPU speech runs are development diagnostics only and cannot become application fallback paths.

The read-only audio audit inspected 302 train/validation WAVs, found no decode/path failures and two training clipping heuristic flags. The validation-only loader now skips test rows before inspecting labels, transcripts or audio paths; its regression test passes. No held-out test WAV has been opened. On all 122 validation samples, the strongest additional run reached 41.30% macro accuracy at width 32 with train-only augmentation, while peak training accuracy reached 100%. Width 16 with augmentation scored 39.63% macro accuracy and 40.16% ordinary accuracy. Both remain far below provisional targets and are not accepted; no test evaluation or threshold freeze occurred. The validation reporting now computes the nominal accuracy interval from exact correct counts rather than misusing macro accuracy.

The manifest confirms the recordings are labeled correctly: every train/validation row has a command class and transcript, including distinct example phrases for volume up and volume down. The current classifier does not train on transcripts; Rust extracts audio features and learns each row's class label. There are 20 training recordings per class, all from one speaker across two training sessions; validation has 10–20 per class, also from that speaker across two sessions. This is a limited personal, session-separated corpus, not a broad multi-speaker corpus. Training reaches 100% while validation stays near 42%, so limited data diversity and the present feature/model approach both contribute. The test partition remains untouched.

Two local Q8 ASR diagnostics were also run on validation only, with the owner's GT 740 explicitly selected. Whisper Tiny.en transcribed 114/122 clips and scored 37.2% word error on those successful clips; the existing Rust parser mapped 62/114 outputs to the correct intent after its validation phrase coverage was expanded. Moonshine Tiny Q8 transcribed 110/122, with 73.5% word error and 48/110 correct parser intents. Parser outputs for all validation unknown examples stayed unknown, and no wrong shutdown/restart intent was emitted. Whisper is selected as the next Phoenix compile-feasibility candidate because it performed better on this diagnostic, but neither result is remotely near acceptance. These are validation-tuned, one-speaker diagnostics; no product ASR was integrated, and the test split remains sealed. One-shot process sampling measured about 163 MiB host RSS for Whisper and 138 MiB before Moonshine's GPU load failed; treat those as this diagnostic's process observations, not NPU runtime budgets. The 46 MB and 35 MB Q8 files and official model parameter counts are not complete NPU memory measurements.

The pinned Phoenix compiler itself builds in an isolated worktree. Experimental AMD-AIE fixes removed the initial pack-permutation assertion, but the command graph still fails later AIR/ObjectFifo lowering. A clean BF16-to-FP32 256x640x256 kernel passes farther through ObjectFifo lowering than the full command graph, but fails while generating its NPU binary; the AIR path rejects the generated DMA descriptor as four-dimensional. No VMFB was produced, so no NPU dispatch or microphone test ran. The candidate also remains below validation targets and unaccepted. Details and exact local evidence are in [the 2026-12-13 validation and Phoenix report](research/2026-12-13-validation-and-phoenix-command-model-results.md). Keep ZERO application/runtime code Rust; the next viable step needs a working XDNA1 compiler/kernel path before end-to-end testing.

**Latest compiler progress (2026-12-13):** the isolated compiler was rebuilt with the pinned Torch-MLIR input support and successfully imported the public Whisper Tiny.en ONNX encoder graph. The first full AMD-AIE compile exposed a one-dimensional elementwise-copy assumption; an experimental isolated backend change generalized that tiling configuration, and the compiler advanced to ObjectFifo DMA generation. It then aborted in MLIR verification because generated `amdaie.dma_cpy_nd` mixed static/dynamic stride metadata is inconsistent (`getMixedValues` assertion), on a `batch_matmul` dispatch. The failing IR and crash reproducer are stored under `~/Downloads/zero-npu-lab/whisper-npu-build/`. This remains an experimental third-party compiler failure: no VMFB, NPU load, inference, or microphone test. The higher-rank tiling change is uncommitted and confined to the isolated compiler worktree; it is not a ZERO product change.

A static-shape ONNX experiment also failed to produce a VMFB: it exposed unsupported reduction/copy layouts and invalid dynamic slice metadata elsewhere in the imported Whisper graph. Public project `whisper-xdna` independently demonstrates Whisper Tiny's encoder on XDNA1 using MLIR-AIE/IRON and Peano, but its decoder runs on CPU, so it cannot be used as ZERO's inference path. This provides a possible source of Phoenix kernel and dataflow techniques only; adapting it still requires an NPU decoder and a Rust ZERO integration.

The durable local resume notes now include all compiler paths, crash artifacts, toolchain setup and safety boundaries in [the local continuation checkpoint](development/LOCAL-CONTINUATION-CHECKPOINT-2026-12-13.md). The existing generic BF16 256×256 smoke did pass on the physical NPU on 2026-12-08, with all output elements checked; this is separate from the still-uncompiled ZERO command graph.

The lower-level MLIR-AIE/IRON path now has a compile-only success: public Whisper reference GELU row kernel `g4f` (1536×1536) produced an XCLBIN plus instruction binary, and XRT 2.21.75's `xclbinutil` recognized the XCLBIN/AIE sections. Its synthetic dispatch has not run. With matching XRT 2.21.75 userspace extracted locally, initialization fails before dispatch because XRT requests a 64 MiB `MAP_LOCKED` mapping but this session has an 8 MiB hard/soft memlock limit; the logged error is `err=-11` / `Resource temporarily unavailable`. This is documented by the [XDNA1 runtime troubleshooting guide](https://github.com/Jonas-Augustinus-Linus/ryzen-npu-linux/blob/main/docs/GOTCHAS.md). No system settings were changed. This single kernel compile is not a Whisper encoder/decoder or ZERO inference result.

For a general-purpose command recognizer, the selected next experiment is pretrained local Whisper Tiny.en followed by deterministic Rust intent parsing. This is based on its better result against the tested legacy Moonshine Tiny Q8 on validation; it remains far below acceptance and is not integrated. The full learned graph, including token decoding, must compile and execute on Phoenix. Moonshine v2 Tiny Streaming is a secondary compile-feasibility alternative, not an accepted model; upstream benchmark results do not establish Indian-English performance or ZERO/XDNA1 compatibility.

## Historical personal-model validation — 2026-12-08

The owner explicitly requested preservation of the existing voice-specific model. It remains a separate **personal-only experimental track**; do not delete or overwrite the private corpus, manifest, experiments or local artifacts, and do not publish raw recordings/transcripts. The owner does not need to record more samples.

The latest validation-only run used 180 training samples and 90 samples from validation session `validation-20261206-0739`, hidden width 32 and AdamW weight decay 0.5. The latest train-only augmentation experiment reached 40.00% best validation accuracy; training accuracy reached 100% by epoch 7, so severe overfitting remains. This is a modest +2.22 percentage-point change from the previous 37.78% temporal-moments run, not an accepted model. Latest augmented-run per-class validation recall: unknown 80%, show_time 20%, media_play_pause 40%, volume_up 40%, volume_down 40%, open_terminal 30%, lock_screen 40%, shutdown 20%, restart 50%. Test evaluation, model export and NPU inference were skipped. This candidate remains unaccepted and must not control live OS actions.

ZERO now has two explicitly separate model tracks:
- **Personal track:** preserve the owner's existing voice-specific data and experimental model privately. No additional owner recording is required.
- **Public track:** independently investigate legally reusable multi-speaker data/pretrained speech models and speaker-disjoint evaluation. The public model must not depend on the owner's voice data.

See [Open-speaker generalization and dataset policy](models/OPEN-SPEAKER-GENERALIZATION-PLAN.md). No personal corpus or test audio is to be uploaded or committed.

## Current release gates

| Gate | Status |
|---|---|
| Repository formatting, tests, strict Clippy and shell regressions | CI #1721 and #1725 passed both `rust-policy` and `native-iree-api`; #1725 includes the command-model compile-gate regression and symlink rejection tests |
| Personal voice model | Experimental only; 40.00% best validation macro accuracy after one train-only augmentation experiment; not accepted |
| Public/open-speaker model | Not integrated; Whisper Tiny.en Q8 is the next Phoenix compile-feasibility candidate based on validation-only comparison |
| Complete ZERO command graph on Phoenix | Not compiled/dispatched; integrity-bound compile-only script added and its stubbed-toolchain regression passed in CI #1721 |
| Microphone → NPU → safe Linux skill → feedback | Not accepted on owner hardware |
| Project-wide open-source licence | Apache-2.0 selected; root `LICENSE` and Rust SPDX metadata committed |

## Software hardening and public-ASR foundation — 2026-12-07 (historical implementation notes)

- Fixed a fail-open execution-mode default: direct invocation of the compiled assistant now defaults to dry-run. The launcher also defaults to dry-run; explicit `--live` is required. Live mode passes the evaluation-result path to the executable, which independently verifies artifact hashes, training integrity, dataset manifest and predictions, then recomputes acceptance. No textual acceptance marker authorizes it. A regression test covers dry-run, handoff to the in-process gate and dataset tampering.
- Added a tested Rust execution-mode parser; its default-dry-run behavior and mutually exclusive `--dry-run` / `--live` flags are covered by trainer library tests.
- Added a conservative English transcript-to-intent parser to `zero-core`, with a `CommandRouter::route_transcript` API that uses the existing exact-intent confirmation gate. Tests cover supported direct phrases, negation, meta-questions, conflicting intents, unsupported language and destructive-command confirmation. This is not yet connected to an ASR model and is not used by the live assistant.
- CI #1608 (run `47844689692`, exact head `9916e880d5167e8099661755ca482cad23afc858`) and CI #1611 (run `47844901042`, exact head `3e7d581d5df93a1c7f49dfe1737f41c74491f5e9`) passed both `rust-policy` and `native-iree-api`. This verifies the tested execution-mode helper, dry-run-by-default assistant binary and transcript-to-intent router at those exact commits. The subsequent change making the shell launcher itself dry-run by default passed both jobs in CI #1614 (run `47845014348`, exact head `71d5ecb16603da82403be905a9663b4da426956e`) and CI #1615 (run `47845090015`, exact head `23236ae2c85c01119c22603c3c46806fd894b417`). The verified-launcher marker hardening passed both jobs in CI #1622 (run `47845373462`, exact head `25b1133836fcd46908e9f15e046943409bda1e5d`). The launcher and binary now both default to dry-run; later hardening moved the authorization decision into the executable, which recomputes acceptance rather than trusting a process marker. PipeWire overflow/EOF hardening subsequently passed both jobs in CI #1627 (details below).
- Public ASR feasibility research is recorded in [the Phoenix ASR note](research/2026-12-07-public-asr-phoenix-feasibility.md). No pretrained ASR model is yet approved or proven to execute its complete learned path on Phoenix.
- Licensing audit found no root `LICENSE` file or Cargo SPDX licence metadata. ZERO is source-visible but not yet an officially licensed open-source release; the owner must choose a project licence before public redistribution/contribution claims. See [licensing status](LICENSING-STATUS.md).
- Hardened PipeWire capture error handling: if a malformed-stream/read error cannot enter a full bounded queue, the overflow flag is raised so queued audio is rejected; queued chunks are also rejected after overflow. Intentional capture stop is distinguished from a process that had already exited, preserving truncated-frame diagnostics. CI #1627 (run `47845725456`, exact head `ba222ace83dd3ad404977dc7550ac79f5c53e1b9`) passed both `rust-policy` and `native-iree-api`.
- Added an opt-in deterministic training-feature augmentation path for the personal model: normalized gain/noise variation plus temporal-bin and Mel-band masking, applied only to training samples. It is disabled by default, does not alter WAVs/manifests, and does not augment validation/test data. A single validation-only experiment script was prepared; the owner ran it on 2026-12-08, with 40.00% best validation accuracy. It did not improve speaker diversity or eliminate overfitting. The one-shot owner acceptance script can opt into it with `ZERO_RUN_PERSONAL_AUGMENTATION=1`; default behavior skips personal-corpus training. This may improve capture robustness but does not create speaker diversity.
- The trainer's release manifest now marks `session-independent` artifacts as `PERSONAL_ONLY`; `speaker-independent` artifacts still require source-licence review before redistribution. CI #1657 (run `47847499604`, exact head `6e890cef2d37bd080e6f3309e5c2fc7693de231b`) passed both `rust-policy` and `native-iree-api`. CI #1674 (run `47848494948`, exact head `ec59276815432a41f12a47d1f326f33f6518f2dd`) passed both jobs for the optional no-recording augmentation step in the one-shot owner acceptance script.
- Hardened LockScreen execution: ZERO now sends `loginctl lock-session` and polls the current session's `LockedHint` for up to one second; it reports success only when the session reports locked. A rejected lock request or missing LockedHint fails closed. This depends on the desktop session locker handling logind's Lock signal; the owner's Quickshell/X11 integration still needs host validation. CI #1663 (run `47847959757`, exact head `6ed35bf5bede8a33c1428d2e7584cebbef86c6df`) passed both `rust-policy` and `native-iree-api` for the lock-request failure and LockedHint postcondition tests. CI #1665 (run `47848041470`, exact head `e3f4102b13752285fc64ab28068fe89c7990d9d9`) passed both `rust-policy` and `native-iree-api` for the one-second LockedHint polling window.
- CI #1647 (run `47847102017`, exact head `70ec3be4d0ca5f49ea4bdd10e53670c7c6df5d1b`) passed both `rust-policy` and `native-iree-api` for the augmentation implementation, deterministic tests, release-manifest recording and validation-only wrapper.

The 2026-12-08 owner acceptance run completed with `ACCEPTANCE_EXIT=0`. Rust formatting, policy, workspace tests, trainer tests, strict Clippy, shell regressions, native IREE header binding generation, native adapter compilation, shared-runtime linking and the Phoenix generic BF16 matmul smoke all passed. The matmul smoke checked all output elements on the physical Phoenix NPU. The train-only augmentation experiment passed but reached only 40.00% validation accuracy and remains unaccepted. This does not compile or dispatch ZERO's command-model VMFB. Public ASR is not integrated, and owner-PC microphone-to-skill acceptance remains pending.

---

## Latest validation-only capacity sweep — 2026-12-06

The owner completed the width 4/8/16 sweep at AdamW weight decay 0.5 on the original 90-row validation session. Results: width 4 = 27.78% macro accuracy / 2.191720 macro loss; width 8 = 34.44% / 2.860030; width 16 = 38.89% / 2.322381. The earlier width-32, weight-decay-0.5 run remains the best candidate by the established primary metric at 41.11% macro accuracy (2.449767 macro loss). The full results and learning-curve interpretation are in [the capacity report](research/2026-12-06-validation-capacity-results.md).

All runs used 180 train and 90 validation samples. The source manifest SHA-256 remained `b687863b7c539d9dec65151de6e5065b499f9720a55570f5f5ae6412105f965b`. Test evaluation, model export, compiler invocation and NPU inference were skipped. Width 16 reached 100% training accuracy while validation peaked at 38.89%, so overfitting remains severe. No model is accepted.

CI #1531 (run `47646774829`, commit `b54130cdc2d636fa2116099477d5a4781e6901d8`) passed both `rust-policy` and `native-iree-api`. This is software CI evidence only.

## Configurable model capacity — 2026-12-06

The Rust trainer now accepts `--hidden-size` (4..=128), with the original width 32 retained as the default. Training, backpropagation, model binary header, release-manifest architecture and generated MLIR tensor shapes use the selected width. The training wrapper exposes `ZERO_HIDDEN_SIZE`. Regression tests cover an 8-unit model's tensor dimensions, generated MLIR and serialized model header. The capacity sweep is `scripts/model/run-validation-capacity-sweep.sh`; it compares widths 4, 8 and 16 at fixed AdamW weight decay 0.5, using only the original 90-row validation session. The owner completed it successfully; results are recorded in [the capacity report](research/2026-12-06-validation-capacity-results.md). It preserved the dataset manifest and skipped test evaluation, export, VMFB compilation and NPU dispatch. CI #1524 (run `47646557834`) passed both `rust-policy` and `native-iree-api`; CI #1531 (run `47646774829`) also passed both jobs on the capacity-sweep implementation. No model is accepted.

## Latest model experiment result — 2026-12-06

The owner completed both the validation-only AdamW regularization sweep and the validation-only capacity sweep. The best tested candidate remains width 32 / weight decay 0.5 at 41.11% validation macro accuracy (macro loss 2.449767); widths 4, 8 and 16 achieved 27.78%, 34.44% and 38.89%, respectively. Training/validation gaps remain severe. Both experiments preserved the manifest and skipped the held-out test set, model export and NPU inference. See the [regularization report](research/2026-12-06-validation-regularization-results.md) and [capacity report](research/2026-12-06-validation-capacity-results.md). No model is accepted. Next: investigate a lower-dimensional temporal feature representation with exact training/inference parity.

# ZERO — Current Project Status

**Updated:** 2026-12-06  
**Active branch:** `development` (hybrid first build)  
**Preserved branch:** `rust-only` (previous Rust-only compiler/runtime research)  
**Target:** CachyOS/Linux, AMD Phoenix XDNA1 / NPU1 only.

## Validation-only regularization experiment support — 2026-12-06

The trainer now supports configurable decoupled AdamW weight decay (`--weight-decay`, bounded to 0..=1; default 0.0 preserves the prior optimizer behavior) and a strict validation-only mode (`--validation-only true`). Validation-only runs select checkpoints using the selected validation session and persist the learning curve, but explicitly skip test evaluation, rejection calibration and model export. The wrapper exposes these controls through `ZERO_WEIGHT_DECAY` and `ZERO_VALIDATION_ONLY=1`. Weight decay applies only to the two weight matrices, not biases. Unit tests cover the AdamW decay operation and zero-decay compatibility. CI #1503 (run `47636642587`, commit `2558b3a8f03b39e89d55f8a8982430a5cdc58026`) passed both `rust-policy` and `native-iree-api`. A consolidated owner-side sweep script, `scripts/model/run-validation-capacity-sweep.sh`, runs validation-only experiments at weight decay 0.01, 0.1 and 0.5, saves separate reports under Downloads and verifies the dataset manifest hash is unchanged. CI #1505 (run `47636767156`, commit `349b014a7914558e60b8bb01187998c5cbbf9566`) passed both `rust-policy` and `native-iree-api`. This is experiment infrastructure, not evidence of improved accuracy; no candidate has yet been retrained with regularization. Test split remains reserved for a single final evaluation after validation-based selection.

The trainer now supports configurable decoupled AdamW weight decay (`--weight-decay`, bounded to 0..=1; default 0.0 preserves the prior optimizer behavior) and a strict validation-only mode (`--validation-only true`). Validation-only runs select checkpoints using the selected validation session and persist the learning curve, but explicitly skip test evaluation, rejection calibration and model export. The wrapper exposes these controls through `ZERO_WEIGHT_DECAY` and `ZERO_VALIDATION_ONLY=1`. Weight decay applies only to the two weight matrices, not biases. Unit tests cover the AdamW decay operation and the zero-decay compatibility path. This is experiment infrastructure, not evidence of improved accuracy; no candidate has yet been retrained with regularization. Test split remains reserved for a single final evaluation after validation-based selection. CI for these commits is pending.

## Current command-model candidate — 2026-12-06

The owner trained the candidate from 180 training, 90 selected validation and 90 held-out test recordings. It remains **not accepted**: post-rejection test accuracy is 32.22%, raw classifier accuracy is 33.33%, unknown false-accept rate is 70.00%, raw known false-reject rate is 25.00%, and post-rejection known false-reject rate is 26.25%. The original validation session `validation-20261206-0739` was selected explicitly; the additional 32-row validation session remains preserved and excluded.

The raw confusion matrix shows that the rejection gate changes only one of 90 test predictions; the main problem is classifier discrimination, not margin calibration. The model, normalization and MLIR SHA-256 values are byte-identical to the preceding candidate, so the macro-checkpoint change and diagnostic instrumentation did not produce new learned weights. Commit `91da8d23362a68df7705193e7bd0522400ec1f65` adds per-epoch training micro/macro accuracy and loss alongside validation metrics; commit `1bf15b5500765b90692bf43c9303ca2fdaa391a4` records raw metrics in the release manifest. CI #1480–#1484 (runs `47629482131`, `47629495444`, `47629501094`, `47629551300`, `47629577607`) passed both `rust-policy` and `native-iree-api` on the respective revisions. The trainer now persists the eight per-epoch train/validation micro/macro metrics in a machine-readable `.learning-curve.tsv`, covered by the artifact-integrity manifest and wrapper SHA-256 list. The owner's 2026-12-06 09:26 UTC run produced a verified curve: training accuracy reached 100% at epoch 9 and training loss fell to 0.0177 by epoch 20, while validation accuracy peaked at 37.78% and validation loss rose from 2.31 to 3.04. This is strong evidence of severe session-generalization overfitting. The selected model still has 32.22% post-rejection test accuracy, 33.33% raw accuracy and 70% unknown false-accept rate. All six SHA256SUMS entries match the uploaded model, normalization, MLIR, metrics, learning-curve and release-manifest artifacts; model/normalization/MLIR hashes remain identical to the prior run. CI #1493 (run `47629934982`, commit `06c2ea08a38a13da5390fe0a033498ea7d38a6eb`) passed both `rust-policy` and `native-iree-api`. Do not run command-model inference or live skill execution. Next engineering work is to reduce model capacity / improve generalization using validation only, while preserving the held-out test split for final evaluation.

## Software and CI baseline — 2026-12-06

CI #1410, #1411 and #1415 passed both `rust-policy` and `native-iree-api`. CI #1420 also passed both jobs for `8c22ed7f22104c88bd7cca44aa3917c08b3acdfd`. CI #1423 passed the Rust-policy job, CI #1426 passed both jobs for `dca949b6a4cc5344d798c3bf4beb271f6a697c55`, CI #1430 passed both jobs for `26160bd1a78265c555a3b1a98c42b0895f20878c`, CI #1432 passed both jobs for commit `c1045c2aff3222025d04eaff4a31ebd133dc599f`; CI #1436 passed both jobs for commit `93dfcb9fee5cb4634fc9146b88b1f86dda2c8503`.

The native job compiles the Rust IREE adapter and Phoenix inference harness against the pinned IREE headers, type-checks the assistant/evaluator and isolated worker, and tests the bounded worker IPC protocol. The Rust-policy job runs formatting, workspace tests, Clippy, separate trainer formatting/tests/strict Clippy, shell syntax and integrity regressions. The current adapter explicitly includes the pinned buffer-transfer, buffer-view, device and status headers; the prerequisite audit checks every IREE C function called by the adapter. The persistent input view's byte length is checked before retaining its backing buffer.

Worker inference IPC now uses an absolute five-second wall-clock deadline across request writes and response reads. The remaining budget is reset before each partial read/write and frame flush, so a slow partial frame cannot extend the request indefinitely. Timeout terminates the worker and fails closed. The worker now tolerates idle periods between push-to-talk commands: a socket timeout before the first frame byte is retried, while an incomplete frame remains bounded by the peer timeout. CI #1426 covers the absolute-deadline regression and CI #1436 covers the idle-worker regression.

These are CI compile/type-check and software-test results. They do not prove shared-runtime linking for the current source, VMFB loading, generated command-model compilation, NPU dispatch or hardware inference. The earlier owner-provided IREE matmul and Rust device-init results remain separate hardware milestones; neither is ZERO command-model inference.

## Verified hardware milestones

### Phoenix IREE matmul — 2026-12-04

The owner ran a deterministic BF16 256×256×256 matmul through IREE's explicit `amdxdna` HAL on the actual Phoenix NPU.

- Device: AMD Phoenix XDNA1, PCI `1022:1502`, BDF `0000:14:00.1`.
- Driver: Linux `amdxdna`.
- IREE AMD-AIE source: `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- IREE submodule: `26083307b8753a11870b8caf590afea15c9429fa`.
- Target: `npu1_4col`, 4×4 geometry.
- Result: `RESULT=PASS`, `NPU_EXECUTION=SUCCESS`, exit code 0.
- At the pinned revision, `--max_elements_to_check=0` checks all output elements; the complete output comparison passed.

This proves the matmul workload's NPU execution and numerical correctness. It is not ZERO command-model inference.

### Native Rust IREE device initialization — 2026-12-05

The owner ran the feature-gated Rust `phoenix-device-smoke` example against the locally built shared IREE runtime and actual Phoenix NPU.

- `ZERO_PHOENIX_DEVICE_INIT=PASS`
- `NPU_VENDOR_ID=1022`
- `NPU_DEVICE_ID=1502`
- `NPU_DEVICE_NODE=/dev/accel/accel0`
- `NPU_ARCHITECTURE=aie2`
- `NPU_RUNTIME=IREE amdxdna`
- `NPU_CORE_GEOMETRY=4x4`
- `NPU_DEVICE_CLEANUP=PASS`
- `MODEL_LOADED=NO`
- `NPU_INFERENCE=NOT_RUN`

Latest owner report: `~/Downloads/zero-phoenix-device-20261205-131050/device-init.log`.

The same run also passed the post-proactor-pool Rust native build/link preflight (`zero-iree-rust-link-20261205-131049/rust-link.log`): all 13 required runtime/AMD-XDNA exports were present, the Rust inference example compiled, and the shared runtime resolved through `ldd`. The owner also ran `cargo fmt --all -- --check` successfully (the command sequence continued under `set -e`).

This proves that the Rust native adapter can register the AMD-XDNA driver, create an IREE instance and async proactor pool, open the Phoenix device, and tear the device down cleanly. It does **not** yet prove VMFB loading, model dispatch, or learned inference.

### Phoenix dispatch fixture investigation — 2026-12-05

The owner ran the updated standalone elementwise fixture at 08:28:21 UTC. It still failed before VMFB generation with `amdaie.logicalobjectfifo.from_memref: No source or target tiles found` and `local tile assignment failed`. The upstream-aligned control-packet, packet-flow and scheduling flags did not change the failure. The NPU device was not opened and the Rust hardware runner did not execute.

The dumped IR shows unplaced memory-space-1 FIFOs in the transfer path around the elementwise core. This exact failure is tracked upstream in [IREE AMD-AIE issue #1299](https://github.com/nod-ai/iree-amd-aie/issues/1299), whose standalone 1D elementwise reproduction fails at ObjectFIFO distribution/tile assignment. The general-copy pipeline was introduced by [PR #1297](https://github.com/nod-ai/iree-amd-aie/pull/1297), which itself documents that its standalone elementwise example fails during `AMDAIEDistributeCoresAndObjectFifos`. Do not keep changing tensor shapes or retrying compiler flags for this fixture.

The pinned backend already contains a supported alternative: its CPU-comparison harness defines `MatmulFullBias` and `MatmulThinBias` tests, enables `--iree-amdaie-matmul-elementwise-fusion`, and uses the default `pack-peel` pipeline. The matching upstream full-bias MLIR template is `matmul_bias_MxK_KxN_MxN.mlir`. The pinned source includes the merge commit for PR #1297, so this route does not require an unverified compiler upgrade.

A new deterministic BF16 matmul + F32 bias-add fixture and a pinned compile-only script have been added:
- `models/fixtures/phoenix-fused-matmul-bias-smoke.mlir`
- `models/fixtures/phoenix-fused-matmul-bias-smoke.manifest.md`
- `scripts/research/compile-phoenix-fused-matmul-fixture.sh`

The owner compiled this fixture on 2026-12-05 at 08:53 UTC. Lowering reached AIE core generation and emitted a matmul kernel using `aievec.matmul`, but PDI translation failed during packet-flow routing:
- `aie.device` could not create a valid routing configuration.
- `failed to convert packet flows to amsels and rules`.
- The dump contained a 4×4 core layout and a generated runtime sequence, but no VMFB was produced.
- No NPU device was opened and no dispatch was attempted.

This is later than the standalone ObjectFIFO failure, but it is not a successful compile. The compile log is `~/Downloads/zero-phoenix-fused-matmul-20261205-085311/compile.log`.

The 2×2 retry was run at 09:04 UTC (`~/Downloads/zero-phoenix-fused-matmul-20261205-090427/compile.log`). It generated AIE cores and `aievec.matmul`, but the verifier rejected the device graph with `Potential arbiter deadlock detected`; no VMFB was produced and no hardware dispatch occurred.

A further 2×2 retry at 09:06 UTC used `--iree-amdaie-packet-flow-strategy=inputs` with control packets enabled (`~/Downloads/zero-phoenix-fused-matmul-20261205-090650/compile.log`). It failed with the same arbiter-deadlock verifier error, and the dump confirms `aievec.matmul` plus the F32 bias-add epilogue were generated before failure. No VMFB was produced and no hardware dispatch occurred.

The packet-free 2×2 retry ran at 09:09:53 UTC (`~/Downloads/zero-phoenix-fused-matmul-20261205-090953/compile.log`). With packet-flow strategy `none` and control packets disabled, the arbiter-deadlock error disappeared. Compilation instead failed in `AMDAIEAssignChannels` with `amdaie.connection: no producer DMA channel available`, for a connection from `memref<256xf32, 1>` to `memref<32x32xf32>`. No VMFB was produced and no hardware dispatch occurred. The pinned upstream `AMDAIEAssignChannels.cpp` shows this diagnostic is returned when `ChannelGenerator::getAndAssignProducerDMAChannel` cannot allocate another MM2S channel on a source tile. The pinned upstream `assign_channels.mlir` deliberately exhausts the shim tile's producer channels and expects this exact diagnostic. This is therefore a DMA-channel capacity/topology failure; the exact exhausted tile and previously assigned connections must be identified before selecting a next probe. The uploaded configured-MLIR report (`zero-phoenix-dma-mlir-full-20261205-092358.txt`) contains only high-level HAL/Linalg IR and the benchmark wrapper; it has no `amdaie.*` tile, ObjectFIFO, connection or DMA-channel operations, so it cannot identify the exhausted tile. The failing FIFO is in memory space 1, so it is not yet justified to blame the three external inputs. The subsequently uploaded pass-by-pass IR archive (`zero-phoenix-ir-topology-summary-20261205-093241.tar.gz`) resolves the missing topology: after ObjectFIFO distribution and DMA composition, each of the two L1/memory tiles has four distinct outbound FIFO connections to shim-side placeholders (two BF16 inputs and two F32 transfers). The failing F32 connection is one of these outbound memory-space-1 to external-output connections. The channel allocator assigns producer MM2S channels per source tile and fails when it reaches a connection for which that tile has no free channel. This is a generated graph/channel-budget mismatch, not a device-open failure. The pinned `AMDAIEAssignConnectionTypes.cpp` confirms that the explicit `outputs` packet-flow strategy marks memory-space-1 to lower-memory-space output connections as packet flows; `ChannelGenerator::getAndAssignProducerDMAChannel(RoundRobinPacketFlow)` can reuse packet channels rather than requiring a distinct circuit channel for every output. This is materially different from the earlier `inputs` experiment, which failed in routing/arbiter verification.

The compile harness now enables MLIR pass-by-pass IR printing (`--mlir-print-ir-after-all`) and writes the intermediate IR tree to the report directory's `mlir-ir/` subdirectory (`--mlir-print-ir-tree-dir`). This is a diagnostic-only change: graph, 2×2 geometry, packet-flow strategy `none`, control packets disabled, compiler pins and compile-only/device-safety boundary remain unchanged.

Next step: use the newly configurable compile harness to run the same 2×2 fused fixture with `--iree-amdaie-packet-flow-strategy=outputs` (control packets remain disabled). This targets only the oversubscribed outbound connections and preserves the full 32×32 operation. Compile-only: no device open or dispatch. If it still fails, inspect the new pass-by-pass IR and then test smaller core geometry; do not modify hardware/runtime configuration.

This remains a deterministic compiler probe, not a trained model. No VMFB, fused dispatch, confidence/rejection, class selection or learned inference has passed yet.

### Subsequent Phoenix fused-operation hardware validation — 2026-12-05

The owner subsequently built an embedded-bias version of the fused BF16 matmul + F32 bias operation. The pinned AMD-AIE compiler generated the AIE2 core ELF and PDI, and the VMFB was produced for `npu1_4col` with 1×1 core geometry. The owner then built and ran the Rust hardware dispatch harness on the physical Phoenix NPU.

- `NPU_VENDOR_ID=1022` and `NPU_DEVICE_ID=1502`; device node `/dev/accel/accel0`.
- `OUTPUT_ELEMENTS=1024`.
- `MAX_ABS_ERROR=0.000000000` and `MISMATCH_COUNT=0`.
- `NPU_EXECUTION=SUCCESS`, `GOLDEN_OUTPUT_MATCH=PASS`, and `ZERO_PHOENIX_FUSED_MATMUL_HARDWARE=PASS`.
- The compiler log explicitly records `NPU_DEVICE_OPENED=NO` because that was the compile-only stage; the separate hardware log confirms the subsequent device execution.

This proves actual Phoenix execution of a deterministic fused matmul+bias fixture. It is **not** trained command-model inference and does not validate learned confidence/rejection or final class selection.


## Architecture and product requirements

- ZERO v1 is a local-first direct voice-command assistant, not conversational AI.
- ZERO application/core, typed intents, policy, skills, orchestration and Linux integration are Rust.
- IREE AMD-AIE + Peano and IREE's `amdxdna` HAL are the first compiler/runtime route.
- Phoenix XDNA1 `npu1_4col` is the only active inference target.
- Every learned operation, confidence/rejection and final class selection must execute on the NPU.
- CPU is allowed for deterministic audio capture, VAD, framing, resampling/features, policy, routing and OS actions.
- No CPU/GPU/software inference fallback. Missing NPU/runtime/model or failed dispatch must fail closed.
- CachyOS/Linux only now. Windows adapter is reserved future work, not being implemented.
- Other NPU vendors/generations are deferred.
- No kernel, driver, firmware, boot, permission, udev or desktop configuration changes without separate approval.

## Repository implementation status

| Component | Status |
|---|---|
| Rust NPU identity/fail-closed contract | Implemented with unit tests |
| IREE runtime/model contract | Implemented; validates Phoenix configuration and model metadata |
| Native Rust-to-IREE C runtime adapter | Implemented behind opt-in features; local host build/link and actual Phoenix device initialization/cleanup passed |
| Phoenix IREE BF16 matmul | Owner hardware PASS; all output elements checked against generated reference |
| Phoenix device open/cleanup through Rust adapter | Owner hardware PASS; also exercised by subsequent fused-operation dispatch |
| Standalone elementwise dispatch fixture | Known upstream ObjectFIFO tile-assignment failure; no VMFB; hardware not run |
| Fused matmul + embedded bias fixture | Compiler generated VMFB/PDI/AIE2 ELF; actual Phoenix Rust dispatch passed 1,024 outputs with zero mismatches (1×1 geometry, embedded bias) |
| Rust command-model trainer | Implemented: strict WAV/TSV ingestion, speaker/session-independent splits, MLP training, validation-calibrated rejection, per-class test metrics, binary model/normalization export and generated IREE MLIR; separate trainer formatting, unit tests and strict Clippy checks passed in CI #1376 |
| Real command-data collector | Rust PipeWire/VAD collector records real PCM16 WAV utterances locally from a 360-phrase curated prompt bank with disjoint train/validation/test text; every sample is played back and requires human approval. New recordings and manifests use private permissions, symlinked paths are rejected, and an approved WAV is removed if manifest insertion fails. Regression tests passed in CI #1366. Owner recorded a 360-sample personal corpus; a later partial validation session added 32 more rows (392 manifest rows total) |
| Artifact integrity | Rust-native SHA-256 records cover model, normalization, MLIR, metrics and every training recording. The one-shot build rechecks the integrity-manifest digest and each training artifact before compile, binds compilation to the trained MLIR hash, and verifies the complete compiler report checksums. The shared verifier rejects duplicate, absolute, traversal and symlinked evidence paths/files. Phoenix evaluation binds the VMFB, normalization, manifest and held-out audio; the live gate rechecks the exact dataset manifest and evaluated artifacts and recomputes the compiled-in acceptance policy from the held-out predictions |
| Phoenix model normalization | Rust trainer embeds training-derived mean/inverse-standard-deviation constants in the generated NPU graph; runtime validates the sidecar for release consistency and passes raw deterministic DSP features. Compiler lowering and physical graph placement remain unverified |
| Live Rust voice-to-skill loop | Implemented as an optional native-IREE assistant plus isolated NPU worker: terminal push-to-talk → PipeWire/VAD → shared PCM16-consistent DSP → Phoenix inference → typed intent router → allowlisted Linux skills. Versioned bounded Unix IPC checks peer credentials, applies client and peer read/write timeouts, validates worker input bounds before device initialization and returns only the selected class ID. Local generated beep feedback and a 15-second spoken same-intent power confirmation are included. Worker compile-only and IPC checks pass; no trained VMFB has been loaded and the live voice loop remains untested |
| Held-out Phoenix evaluator | Rust batch evaluator dispatches test WAVs through one loaded Phoenix model and reports confusion, per-class precision/recall, FAR/FRR and NPU dispatch latency; native-IREE type-check passed, hardware run pending |
| ZERO trained command model | Historical full-training candidate: raw test accuracy 33.33%; post-rejection accuracy 32.22%; unknown false-accept 70.00%. Separate latest augmented validation-only candidate reached 40.00% macro validation accuracy; it skipped test evaluation/export/NPU inference. Neither candidate is accepted or permitted for live actions |
| NPU-side confidence/rejection/class selection | Rust exporter now emits an MLP graph with NPU-side top-two margin rejection and one i32 class output; compiler and hardware validation pending |
| Typed ZERO Core | Provisional class mapping, command router, exact-action confirmation and authorization-token boundary implemented |
| Linux skill executor | Fixed-allowlist Rust executor implemented; validates 24-hour time output and verifies before/after media and volume state. Lock-screen, terminal-window and power-transition postconditions still need host validation |
| Audio preprocessing | Rust mono downmix, resampling, log-Mel, streaming energy VAD/endpointing and fixed-shape packing implemented with tests |
| PipeWire capture | Rust `pw-cat` transport implemented; owner-side microphone validation and complete voice-loop integration pending |
| Complete ZERO voice assistant | Not complete |

## First owner corpus and model baseline — 2026-12-06

The owner completed four manually reviewed real-voice collection sessions with 360 accepted WAVs (two train sessions, one validation session and one test session). A later fifth session, `validation-20261206-1246`, appended 32 additional validation rows. The current manifest therefore contains 392 rows across five sessions:

- Train: 180 (20 per class).
- Validation: 122 (per-class counts are uneven: 10–20).
- Test: 90 (10 per class).
- Speaker policy: one consenting owner across distinct sessions; this measures session-to-session stability, not multi-speaker generalization.
- Raw recordings remain local under the owner's home directory and are not committed to Git.

The first training run completed on the owner's PC and produced a candidate at `~/Downloads/zero-command-model-20261206-080534`. It was trained with the original micro-accuracy checkpoint-selection policy, before the macro-balanced validation change below:

| Metric | Result |
|---|---:|
| Historical best validation accuracy (micro; earlier full-training candidate) | 40.98% |
| Latest augmented validation-only macro accuracy (2026-12-08) | 40.00% |
| Held-out test accuracy after rejection | 32.22% |
| Unknown false-accept rate | 70.00% |
| Known-command false-reject rate | 26.25% |
| Rejection margin | 0.00364566 |

Per-class test recall: unknown 30%, show_time 30%, media_play_pause 80%, volume_up 20%, volume_down 10%, open_terminal 60%, lock_screen 10%, shutdown 30%, restart 20%. This is a poor baseline and is not suitable for live use.

Artifact SHA-256:
- Model: `dcc41bb6f9562f70dad9fa7156b568fa10f160aa88cdd80841636b2ed36291da`
- Normalization: `06171fa142ad7da21625a89b284c777184e3b23eeb07a673d92c138e833d8bc6`
- MLIR: `f3592e97d3d879b63b522c1a7b82d751067d7af431081d127a7fa4d575730b29`
- Integrity manifest: `e99d7aa1e0cc5a7e01a180fb2ba674def3d3890dd8592167453754e6c91336af`

The trainer was subsequently changed in commit `fc104a35c9d5d087181505af3c9db6d56d9e473e` to retain micro validation metrics but select checkpoints using nine-class macro accuracy and macro loss, preventing classes with more validation samples from dominating checkpoint selection. The new policy has not yet been run against the owner's corpus; a fresh training artifact and metrics report are required.
The combined build script is now safe by default: it performs trainer checks/training and compile-only, while physical Phoenix NPU dispatch requires the explicit `ZERO_ENABLE_NPU_EVALUATION=1` opt-in.

The fifth session was caused by a resume-workflow defect: the top-level recording script generated a new timestamp/session ID on each invocation, while the Rust collector resumed only when given the exact prior session ID. The original validation session `validation-20261206-0739` remains the intended 90-row validation split. The additional partial session `validation-20261206-1246` contains 32 rows and is preserved, not deleted. The recorder wrapper now persists exact session IDs for future reruns. The trainer also supports `ZERO_VALIDATION_SESSION_ID=validation-20261206-0739` to include only the intended validation session while retaining the full source-manifest hash in the integrity record.
 No command-model MLIR compile, VMFB load, NPU inference or model acceptance is claimed for this candidate.

## Audio preprocessing milestone

The dependency-free Rust `zero-audio-features` crate validates finite audio, downmixes 1–8 interleaved channels, linearly resamples to 16 kHz, emits deterministic frame-major 40-band log-Mel energies using a radix-2 FFT, detects speech with bounded pre-roll/trailing-silence endpointing, and packs features to a static frame count. CI now checks synthetic waveform-to-feature golden values and WAV/live-capture feature parity. The PipeWire reader rejects unexpected truncated f32 samples and incomplete channel frames while treating intentional capture stop separately.

Defaults remain experimental v0, not a frozen training/inference contract. Microphone calibration, owner-side device testing and real-time performance measurements remain mandatory.

## Linux skill adapter milestone

The Rust Linux adapter accepts only the unforgeable `AuthorizedIntent` token from ZERO Core and maps it to fixed process names and argument arrays. It never invokes a shell or accepts transcript text as a command. Shutdown/restart require the exact-intent confirmation gate. Time output, media state and volume direction now have explicit postcondition checks; lock-screen, terminal-window and power-transition outcomes still require host validation.

## Next engineering gates

1. Improve the genuine consented personal corpus and audit its class/session balance. The initial 360 recordings are present; the manifest also contains 32 additional validation recordings in a fifth, partial session.
2. Retrain with class-balanced validation checkpoint selection, then review per-class precision/recall, false accepts, false rejects and dataset adequacy. The first candidate is a poor baseline (32.22% test accuracy, 70.00% false-accept rate) and is not accepted.
3. Compile the generated dense/ReLU/dense graph with the pinned IREE AMD-AIE/Peano toolchain; inspect MLIR lowering and verify normalization, learned layers, rejection and class selection remain on the NPU.
4. Link and launch the isolated NPU worker against the owner's installed IREE runtime, load the exact VMFB and run held-out WAV vectors on the physical Phoenix NPU.
5. Freeze the Indian-English feature contract only after waveform golden vectors, microphone calibration and repeatability tests.
6. Review measured quality against explicit acceptance thresholds.
7. Hardware-test the full push-to-talk → NPU → typed intent → allowlisted Linux skill loop, including destructive-action confirmation and failure injection.

GitHub Actions #1366–#1378 covered the integrity verifier, path/symlink regressions, trainer checks and compiler checksum pipeline. Later CI #1410, #1411, #1415, #1420, #1426, #1430, #1432 and #1436 passed both `rust-policy` and `native-iree-api` (with #1423 passing `rust-policy`). CI #1426 verified all 17 trainer IPC tests, including the absolute five-second deadline regression. CI #1436's native job compiled the adapter and Phoenix harness against pinned IREE headers, type-checked the assistant/evaluator and isolated worker, and passed bounded worker IPC tests; its Rust-policy job passed formatting, workspace/trainer tests, Clippy, shell syntax and integrity regressions. The isolated NPU worker CI check remains compile-only: it does not link or launch the worker against the installed runtime. CI verifies software contracts only; it does not compile the trained command graph with the owner's pinned AMD-AIE/Peano toolchain or dispatch it on the physical NPU. The previously verified fused embedded-bias fixture remains separate from learned command-model inference.


The assistant launcher now has two modes: live mode requires explicit `--live` and passes the evidence bundle to the executable for in-process verification and acceptance recomputation; the current provisional policy refuses live mode. `--dry-run` requires a completed, hash-verified NPU evaluation but never executes Linux skills. This allows future microphone/NPU integration testing before model quality acceptance without enabling OS actions.


## Temporal-moment feature candidate — 2026-12-06

The shared Rust audio frontend now has an incompatible experimental contract, `zero-logmel-temporal-moments-v1`: 40-band log-Mel extraction is summarized into eight relative-duration bins, with per-band means and population standard deviations in each bin (640 F32 values). This halves the previous 1,280-feature input count while retaining coarse temporal order and within-bin variability. Trainer, WAV evaluation, feature preparation and live capture use the same extractor; assistant/evaluator model input dimensions are now 640. Old v0 model artifacts are not compatible. Regression tests cover temporal bin ordering, mean/standard-deviation layout, short-input handling and existing WAV/live parity.

This is a validation candidate only. No accuracy improvement is claimed. The owner must run the new validation-only sweep against the original 180-train / 90-validation sessions. The 90-row held-out test split remains sealed; model export, NPU dispatch and acceptance are skipped. See [the versioned feature contract](models/AUDIO-FEATURE-CONTRACT.md).


Validation-only training now excludes held-out test rows before feature extraction: test WAV bytes are not read, transformed or hashed during validation experiments. The manifest schema/path checks still validate the split structure, but the test audio remains sealed until the reserved final evaluator run.


The model frontend frame ceiling is now 320 frames (about 3.2 seconds at the 10 ms hop), covering the live assistant's configured three-second VAD segment limit. A regression test confirms a three-second PCM16 utterance is accepted and a four-second utterance is rejected. This does not change the 640-value feature shape.

## Phoenix continuation update — 2026-12-14

The owner raised the systemd user-manager memlock default to 64 MiB and restarted that manager. It now reports 67,108,864 bytes soft and hard. The already-open interactive shell remains at 8 MiB, so hardware diagnostics must continue through fresh transient user services explicitly limited to 64 MiB. Under that service limit, synthetic Phoenix GELU, Q/K/V-sized matmul, AOT matmul, vocabulary projection and max-reduction smoke tests passed; these are primitive tests, not ZERO inference.

The hash-verified validation-only ZERO command candidate at `~/Downloads/zero-command-model-20261213-123359` was checked and passed all five integrity artifact hashes. Compile-only with the pinned IREE AMD-AIE/Peano toolchain still fails before producing a VMFB: the AIR + `pack-peel` path aborts in MLIR `commonPermutationOfPackAndUnPackOp` with an invalid inner permutation assertion (exit 134). A separate `objectFifo` + `pack-peel-4-level-tiling` experiment terminates with a floating-point exception. The trained candidate is therefore not compiled or dispatchable. The held-out test audio remains sealed; no dataset audio was opened in this continuation. No model acceptance, product inference or microphone test is claimed. Live system actions remain disabled.

A saved compiler IR trace narrows the assertion to dispatch `zero_command_classifier_dispatch_1_matmul_1x16x640_f32`, immediately after `AMDAIETileAndFuse`; its generated `packing_config` contains zero-sized packed dimensions. The trace contains 486 IR snapshots and 12 executable dumps under the candidate's `compile-ir-diagnostic-20261214/` directory. No VMFB was produced.
