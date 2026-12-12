# ZERO v1 — Speech Dataset and Training Pipeline

**Status:** Rust trainer, real-audio collector, fixed DSP frontend, model exporter and Phoenix runtime path are implemented. The personal-only candidate remains experimental and unaccepted. The 2026-12-08 train-only augmentation validation reached 40.00% macro accuracy, with training accuracy reaching 100% by epoch 7; it was validation-only, did not read held-out test audio, and skipped export/NPU inference. Historical first-candidate held-out results were 32.22% post-rejection accuracy, 70.00% unknown false-accept rate and 26.25% known false-reject rate; these are not metrics for the latest validation-only candidate. The corpus contains 180 train / 122 validation / 90 test rows; the selected validation experiment uses the original 90-row session, with the additional 32-row session preserved but excluded.  
**Implementation policy:** Rust-only application, preprocessing, training, evaluation and export.  
**Inference target:** AMD Phoenix XDNA1 through IREE AMD-AIE / `amdxdna`.

## 1. Model task

ZERO v1 is a bounded direct voice-command classifier. It does not generate transcripts, interpret arbitrary language, or provide conversational responses. The model returns one bounded class ID. ZERO Core maps that ID through a versioned manifest into a typed intent.

Current versioned v1 candidate map (`models/manifests/command-v1.labels`; subject to final dataset/model validation):

0. `unknown` — explicit reject/unknown class
1. `show_time`
2. `media_play_pause`
3. `volume_up`
4. `volume_down`
5. `open_terminal`
6. `lock_screen`
7. `shutdown`
8. `restart`

Power actions remain subject to a fresh exact-intent confirmation in ZERO Core. A classifier result is never shell text.

## 2. Dataset source and licence audit

A source may be used only for the purpose its actual licence permits. A dataset's metadata/repository licence does not automatically override the licence of its recordings or upstream components.

| Source | Evidence found | ZERO decision |
|---|---|---|
| Mozilla Common Voice Scripted Speech v27 English | Dataset documentation says language datasets are CC0-1.0; v27 English is listed at approximately 88.43 GB. It is general read speech, not a labelled ZERO command corpus. | Candidate for real non-command speech / reject-class diversity after downloading the exact release and retaining its licence and provenance. Not a source of positive ZERO command labels. |
| Google Speech Commands v0.02 | 105,829 short spoken-word/background-noise clips; dataset card lists CC-BY-4.0. | Candidate for real short-word/noise data where labels map exactly. It does not cover the full ZERO intent vocabulary; do not relabel unrelated words as commands. Preserve attribution. |
| Fluent Speech Commands | 30,043 utterances, 97 speakers, 31 intents; official licence is CC BY-NC-ND 4.0 and the authors restrict use to academic research. | Excluded from the distributable ZERO training pipeline unless the licensor grants explicit broader rights. |
| SLURP | Spoken-language-understanding corpus with assistant-style intents; audio is CC BY-NC 4.0 while text annotations are CC BY 4.0. | Audio excluded unless an appropriate additional licence is obtained. Text annotations alone cannot train an audio classifier. |
| NPTEL2020 Indian-English corpus | Repository describes 15,700 hours of lecture speech with subtitle-derived transcripts and Creative Commons source content; archive is very large and clips are not command-intent labelled. | Not a command dataset. Any use as non-command speech requires source-level licence/provenance review and a manageable, documented subset. |
| Commercial Indian-English command corpora | Vendors advertise command recordings, but terms and price require a direct licence/quote. | No purchase or account commitment without owner approval. |

### Source links

- Mozilla dataset and licence documentation: https://common-voice.github.io/common-voice-docs/en/datasets/
- Common Voice v27 release: https://discourse.mozilla.org/t/common-voice-scripted-speech-v27-0-and-spontaneous-speech-v5-0-released/149490
- Google Speech Commands dataset card: https://huggingface.co/datasets/google/speech_commands
- Fluent Speech Commands licence and description: https://fluent.ai/fluent-speech-commands-a-dataset-for-spoken-language-understanding-research/
- SLURP audio licence: https://github.com/pswietojanski/slurp
- NPTEL2020 Indian-English dataset: https://github.com/AI4Bharat/NPTEL2020-Indian-English-Speech-Dataset

**Important:** the sources reviewed so far do not provide a clearly reusable, open-licence, Indian-English recording set covering all nine ZERO intents. General speech must not be passed off as command-labelled speech. No TTS, voice cloning, generated utterances, or fabricated labels will be used to fill this gap. The owner has opted out of further recording; public-model development must use independent public resources or an already-trained, legally usable multi-speaker model.

## 3. Required labelled recording manifest

The training pipeline accepts locally stored real audio and a UTF-8 tab-separated manifest with these columns:

- `sample_id`: stable unique identifier.
- `speaker_id`: anonymized speaker identifier; never a person's name.
- `session_id`: unique recording-session identifier; one session cannot cross splits.
- `split`: exactly `train`, `validation`, or `test`.
- `label`: one of the versioned class names.
- `transcript`: what the speaker actually said, for audit only.
- `audio_path`: path relative to the dataset root.
- `source_id`: dataset or recording-session identifier.
- `license_id`: exact licence identifier or consent record.
- `consent_scope`: permitted use of the recording.

The manifest parser rejects missing fields, unknown labels, path traversal, duplicate sample IDs, missing audio, invalid split values and session leakage. The default `speaker-independent` policy keeps each speaker in one split and reserves test speakers from training/hyperparameter selection. The explicit `session-independent` policy is for a personal assistant: one consenting speaker may appear in all splits, but each split must use distinct recording sessions. This evaluates session-to-session stability only; it does not establish multi-speaker generalization.

## 4. Existing personal corpus — recording closed

The Rust PipeWire/VAD collector was used to create the owner's private corpus. The owner has explicitly completed recording and does not want to re-record any command. **Do not run the collector again or request additional personal samples.** The existing WAVs, manifest, session metadata and training artifacts are preserved locally and must not be deleted, overwritten or committed to the public repository.

The current manifest contains 392 rows: 180 train, 122 validation and 90 test. The intended personal-model experiment selects the original 90-row validation session `validation-20261206-0739`; the later 32-row validation session remains preserved but excluded from that experiment. The single-speaker `session-independent` split measures session repeatability only, not cross-speaker generalization. The trainer's release manifest marks this split `PERSONAL_ONLY`; a `speaker-independent` split is still marked `REQUIRES_SOURCE_LICENCE_REVIEW` and is not automatically cleared for public redistribution.

The collector's historical workflow used disjoint human-authored prompts, WAV playback and explicit accept/retry review before appending a manifest row. These are historical implementation details, not instructions to collect more samples. The prompted transcript is not independent speech recognition and must not be treated as a verified transcript without separate review. Recording a shutdown/restart phrase must never execute that action.

For the public model, investigate existing legally reusable multi-speaker datasets and pretrained models separately. Do not mix the private personal corpus or its validation/test partitions into public model development.

## 5. Recording and quality policy

- Use only real recordings from sources whose licence and consent cover model training.
- Include natural Indian-English pronunciation and multiple speakers where available.
- Record command paraphrases only when the intended action is unambiguous.
- Include near-miss phrases, ordinary conversation, silence, music and environmental noise as reject examples.
- Do not infer an intent label from a transcript unless a reviewed, explicit label mapping exists.
- Keep source-level provenance, licence text, checksums and a manifest of every included sample.
- Never commit raw voice recordings or personal audio to the public Git repository.

The acceptance target is per-class precision/recall, confusion matrix, false accept rate, false reject rate, rejection coverage and latency. The trainer logs per-epoch train and validation accuracy/loss (including macro values) to expose training-versus-session generalization gaps; these training metrics do not replace held-out test evaluation. Use speaker-independent evaluation for multi-speaker models or the explicit session-independent policy for the personal single-speaker model. Dataset adequacy is a measured gate, not a fixed claim based on total clip count.

## 6. Feature and candidate model shape

The current shared Rust log-Mel frontend remains experimental v0: 16 kHz mono, 25 ms frames, 10 ms hop, 40 Mel bands. The trainer and inference path now share this implementation; its final acceptance remains pending waveform/microphone golden vectors.

A compiler-friendly MLP is the first candidate, not a final architecture decision:

- CPU deterministic frontend: 40-band log-Mel.
- Fixed temporal pooling: 32 ordered time bins × 40 bands = 1,280 input features, padded to 256 frames; utterances exceeding the fixed 2.55-second capture window are rejected.
- Dense layer: 1,280 → 32, bias + ReLU.
- Dense classifier: 32 → 9 scores.
- NPU-side training-derived normalization, confidence/rejection and top-class selection.
- NPU returns exactly one i32 class ID; host must not receive logits or calculate softmax, thresholds, confidence or argmax.

The 1,280→32→9 candidate graph is emitted by the Rust trainer. Training-derived mean/inverse-standard-deviation constants are now embedded in the graph and applied by an NPU-side linalg.generic before the first dense layer; the runtime passes raw DSP features and does not normalize them on the CPU. Compiler lowering and physical NPU execution are still required. Input pooling, hidden width and numeric precision must be tuned using real data and confirmed compiler support. Do not claim this candidate is trained or accepted.

## 7. Experimental train-only feature augmentation — 2026-12-07

An opt-in augmentation path is available for the preserved personal model. It is disabled by default and does not modify the WAV files or manifest.

When `ZERO_TRAIN_AUGMENTATION=1` is enabled, each training epoch makes a temporary feature copy for each training sample and applies:
- small normalized log-Mel mean gain variation (±0.04);
- small normalized feature noise (±0.015);
- with 50% probability, one of the eight temporal bins is masked;
- with 50% probability, one to three Mel bands are masked across all temporal bins.

The augmentation uses the trainer's seeded PRNG, applies only to indices in the training split, and leaves validation/test samples unchanged. The feature normalization is still fitted from original training samples. The validation-only experiment script `scripts/model/run-validation-augmentation-experiment.sh` uses the original 180-train / 90-validation selection, verifies the manifest hash is unchanged, and skips held-out test audio reads, export and NPU inference.

This is a single regularization experiment, not an accuracy claim. It may improve robustness to capture variation, but it cannot create new speaker identities or establish multi-speaker generalization. It is intended only for the private personal-model track; the public model remains independent.

## 8. Rust-only training and export stages

1. Validate the dataset manifest, licences, checksums and either speaker-separated splits or explicit personal session-separated splits.
2. Decode supported real audio formats and run the same versioned Rust preprocessing used by inference.
3. Produce deterministic fixed-shape feature tensors and golden waveform-to-feature fixtures.
4. Train the compact classifier in Rust; training may use host computation, but deployed learned inference may not.
5. Calibrate the top-two logit-margin rejection threshold on validation only; evaluate against the untouched test split under the declared split policy and save per-class metrics, false-accept and false-reject rates.
6. Export learned weights, normalization constants, ordered labels and provenance into the `.zmodel`, normalization sidecar, generated MLIR, metrics and release manifest.
7. Compile the generated IREE graph for `amd-aie`, `npu1_4col`, `amdxdna` using the pinned compile script.
8. Verify that normalization, learned layers, rejection and class selection are all in the NPU executable.
9. Run golden vectors on the physical Phoenix NPU and compare every returned class ID.
10. Only then mark the model accepted and enable the live voice-to-skill loop. The live loop code exists but must remain gated on a real trained model and hardware evaluation.

## 9. Model release contents

Each release must contain a model version, SHA-256, feature-contract version, ordered labels, dataset provenance/licences, training configuration and seed, compiler/toolchain pins, golden feature inputs, expected class IDs, evaluation report, and hardware-dispatch report.

A VMFB that compiles is not a trained model. A model that trains successfully is not accepted until its full graph—including rejection and final class selection—has been dispatched and validated on the actual Phoenix NPU.


**Release gate:** successful completion of the held-out NPU batch run is recorded as `ZERO_PHOENIX_BATCH_EVAL=COMPLETE`. This is not model acceptance. The live assistant independently verifies the evaluated VMFB, normalization, prediction and report hashes, then recomputes acceptance against the compiled-in policy. It does not trust a textual `MODEL_ACCEPTANCE` marker. Until owner-approved quality thresholds and genuine labelled recordings exist, the policy remains provisional and live OS actions remain blocked.
