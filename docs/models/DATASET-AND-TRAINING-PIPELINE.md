# ZERO v1 — Speech Dataset and Training Pipeline

**Status:** engineering plan; no ZERO command model has been trained or accepted.  
**Implementation policy:** Rust-only application, preprocessing, training, evaluation and export.  
**Inference target:** AMD Phoenix XDNA1 through IREE AMD-AIE / `amdxdna`.

## 1. Model task

ZERO v1 is a bounded direct voice-command classifier. It does not generate transcripts, interpret arbitrary language, or provide conversational responses. The model returns one bounded class ID. ZERO Core maps that ID through a versioned manifest into a typed intent.

Candidate classes (IDs are not frozen yet):

1. `reject_unknown`
2. `show_time`
3. `media_play_pause`
4. `volume_up`
5. `volume_down`
6. `open_terminal`
7. `lock_screen`
8. `shutdown`
9. `restart`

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

**Important:** the sources reviewed so far do not provide a clearly reusable, open-licence, Indian-English recording set covering all nine ZERO intents. General speech must not be passed off as command-labelled speech. No TTS, voice cloning, generated utterances, or fabricated labels will be used to fill this gap.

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

## 4. Local recording workflow

A Rust PipeWire/VAD collector now records genuine utterances locally, writes PCM WAV files, and appends the ten-column manifest. It never uploads recordings. For the personal single-speaker use case, collect separate train, validation and test sessions with the same anonymized speaker ID and distinct session IDs, then use the explicit `session-independent` split policy. This measures repeatability across recording sessions, not cross-speaker generalization. The default training policy remains speaker-independent.

The collector records all nine command labels, including real non-command speech for the `unknown` class. It prompts for the exact transcript and records provenance/consent metadata. Power-action phrases are only recorded as recognition examples; recording them must never execute those actions.

## 4. Recording and quality policy

- Use only real recordings from sources whose licence and consent cover model training.
- Include natural Indian-English pronunciation and multiple speakers where available.
- Record command paraphrases only when the intended action is unambiguous.
- Include near-miss phrases, ordinary conversation, silence, music and environmental noise as reject examples.
- Do not infer an intent label from a transcript unless a reviewed, explicit label mapping exists.
- Keep source-level provenance, licence text, checksums and a manifest of every included sample.
- Never commit raw voice recordings or personal audio to the public Git repository.

The initial acceptance target is speaker-independent evaluation with per-class precision/recall, confusion matrix, false accept rate, false reject rate, rejection coverage and latency. Dataset adequacy is a measured gate, not a fixed claim based on total clip count.

## 5. Feature and candidate model shape

The current Rust log-Mel implementation is experimental v0: 16 kHz mono, 25 ms frames, 10 ms hop, 40 Mel bands. Its output shape and normalization are not yet frozen.

A compiler-friendly MLP is the first candidate, not a final architecture decision:

- CPU deterministic frontend: 40-band log-Mel.
- Fixed temporal pooling: 16 ordered time bins × 40 bands = 640 input features.
- Dense layer: 640 → 32, bias + ReLU.
- Dense classifier: 32 → 9 scores.
- NPU-side confidence/rejection and top-class selection.
- NPU returns exactly one i32 class ID; host must not receive logits or calculate softmax, thresholds, confidence or argmax.

The 640→32→9 candidate is a starting graph to prototype against the pinned compiler. The input pooling, feature normalization, hidden width and numeric precision must be tuned using real data and confirmed compiler support. Do not claim this candidate is trained or accepted.

## 6. Rust-only training and export stages

1. Validate the dataset manifest, licences, checksums and either speaker-separated splits or explicit personal session-separated splits.
2. Decode supported real audio formats and run the same versioned Rust preprocessing used by inference.
3. Produce deterministic fixed-shape feature tensors and golden waveform-to-feature fixtures.
4. Train the compact classifier in Rust; training may use host computation, but deployed learned inference may not.
5. Evaluate against the untouched speaker-independent test split and save complete per-class metrics.
6. Export learned weights, normalization constants and ordered labels into a deterministic model artifact.
7. Generate the IREE input graph from that artifact; compile the complete graph for `amd-aie`, `npu1_4col`, `amdxdna`.
8. Verify that learned layers, rejection and class selection are all in the NPU executable.
9. Run golden vectors on the physical Phoenix NPU and compare every returned class ID.
10. Only then bind the accepted model manifest to ZERO Core and enable voice-to-skill execution.

## 7. Model release contents

Each release must contain a model version, SHA-256, feature-contract version, ordered labels, dataset provenance/licences, training configuration and seed, compiler/toolchain pins, golden feature inputs, expected class IDs, evaluation report, and hardware-dispatch report.

A VMFB that compiles is not a trained model. A model that trains successfully is not accepted until its full graph—including rejection and final class selection—has been dispatched and validated on the actual Phoenix NPU.
