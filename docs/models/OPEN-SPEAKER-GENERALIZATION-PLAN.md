# Open-speaker generalization and dataset policy

**Decision date:** 2026-12-07  
**Status:** Required direction for ZERO's distributable model; the existing owner-specific model is preserved as a separate private track  
**Owner recording requirement:** None. Do not ask the owner to record or re-record command phrases.

## Product requirement

ZERO is an open-source assistant intended to work for people other than its original developer. Its default command-recognition model must not depend on the developer's voice, microphone, accent, or private recordings.

The product model must generalize across speakers, accents, pitch ranges, speaking rates, microphones, rooms and ordinary background noise. A single-speaker session-independent score is not evidence of this property.

## Two-model strategy: preserve the personal model and build a separate public model

The owner explicitly requested that the existing voice-specific ZERO work be preserved. This is a permanent project decision:

- **Personal model track:** preserve the current single-speaker corpus, manifest, experiments, feature work, trainer outputs and any locally held model artifacts for the owner's own voice. Do not delete, overwrite, repurpose or discard this work. Keep private audio, transcripts and manifests on the owner's machine; do not publish them.
- **Public model track:** build a separate general-purpose model using legally reusable multi-speaker data and speaker-disjoint evaluation. It must not depend on the owner's recordings.
- Keep model artifacts, manifests, feature contracts, evaluation reports and release identities separate. Never mix the personal validation/test partitions into public-model training or evaluation.
- The personal model is an experimental, unaccepted candidate at present. Preservation does not imply production accuracy, NPU compatibility or permission to enable live actions.
- No more recording is required from the owner for either track. Continue with existing personal data and investigate public sources/model candidates independently.

This gives the owner a personal voice-specific model while keeping ZERO's public release useful to other people. The optional train-only feature-augmentation experiment documented in the training pipeline belongs only to this personal track; it cannot replace multi-speaker data or speaker-disjoint public evaluation.

## Data separation and privacy

- The existing private owner corpus is retained only as private development evidence unless the owner separately authorizes another use.
- Do not commit raw voice recordings, transcripts that identify the speaker, or private manifests to the public repository.
- Do not use the existing single-speaker corpus as the sole or defining source of the public release model.
- Do not require users to contribute recordings, enroll their voice, or fine-tune a personal model to use ZERO.
- Optional future personalization must be opt-in, local, removable, and layered on top of a working general-purpose model. It must not replace the default model.
- Do not inspect the sealed test split to make architecture, feature, data-source or hyperparameter decisions.

## No-more-recording decision

The owner has explicitly said they are finished recording command samples. No further owner recording, re-recording, phrase repetition or microphone capture session is part of the plan. Existing data may be audited read-only; it must not be used as a reason to request more samples.

## Preferred model direction: general-purpose speech recognition plus deterministic intent parsing

The current nine-class MLP is a closed-set acoustic classifier trained on the owner's personal corpus. It remains preserved for the personal track, but its validation results show that it is not yet accurate enough for production. It must not be presented as the public multi-speaker model. Repeatedly tuning its width or weight decay cannot create missing speaker diversity.

Investigate replacing or supplementing that classifier with this pipeline:

1. A pretrained, genuinely multi-speaker speech-recognition model converts speech to text locally.
2. A Rust deterministic parser maps recognized text to a small, versioned set of ZERO intents and safe parameters.
3. Ambiguous, low-confidence, out-of-vocabulary or unsupported utterances are rejected; ZERO never guesses a destructive action.
4. Exact-action confirmation remains mandatory for shutdown and restart.
5. Learned speech recognition must run on the approved NPU path. CPU may perform deterministic decoding support only if it does not perform learned inference; verify this boundary against the actual selected model/runtime.

This architecture can accept natural paraphrases without needing a separate recording for every speaker or every wording. It is a research direction, not a claim that an ASR model already compiles or runs on Phoenix.

Initial Phoenix feasibility findings are recorded in [Public multi-speaker ASR feasibility for Phoenix XDNA1](../research/2026-12-07-public-asr-phoenix-feasibility.md). Moonshine English Tiny Streaming (34M, MIT) is a compact candidate for compiler-only investigation; no Phoenix/IREE compatibility or Indian-English accuracy is established. The community Whisper-XDNA1 encoder project is a research reference only: it uses Python/C++/XRT, leaves the decoder on CPU and has host fallback paths, so it does not satisfy ZERO's current NPU-only learned-inference and Rust integration requirements.

## Public model and dataset requirements

Evaluate existing public pretrained speech models and corpora before considering new data collection. For every candidate, record:

- exact model/dataset version and immutable revision;
- training-data and speaker-diversity statements actually disclosed by the provider;
- model-weight licence separately from code licence;
- dataset licence, attribution, redistribution and commercial-use restrictions;
- supported languages/accents and evidence for Indian English;
- model size, input sample rate, decoding requirements and runtime dependencies;
- whether the full learned graph can be compiled and executed on Phoenix XDNA1 through the pinned IREE AMD-AIE / `amdxdna` path.

Previously audited data sources remain subject to their existing decisions:

- Common Voice English: possible broad read-speech resource; verify exact release and licence. It is not automatically a command-intent dataset.
- Google Speech Commands: possible multi-speaker short-word/noise resource under its dataset-card terms; it does not cover all ZERO intents.
- Fluent Speech Commands: excluded from the distributable model unless the rights holder grants broader rights.
- SLURP audio: excluded unless compatible rights are obtained.
- NPTEL Indian-English: potential non-command speech only after source-level licence/provenance review; not a labelled command corpus.

Do not fabricate command labels for unrelated speech. Only map a clip to a ZERO intent when its actual transcript unambiguously expresses that intent and the source licence permits the intended use. Do not use generated/TTS speech as a substitute for speaker diversity under the current project policy.

## Rust transcript intent parser — software foundation added

The Rust `zero-core` now contains a conservative English transcript-to-intent parser and a `CommandRouter::route_transcript` entry point. It recognizes only the currently supported bounded intents, rejects negation/meta-questions/conflicting intents/unsupported language, and routes destructive intents through the same exact-action confirmation gate as the existing NPU class-ID path. Unit tests cover supported phrases, ambiguity and destructive-command confirmation.

This is a parser foundation only. It is not connected to a speech-recognition model, does not perform ASR, and does not establish Indian-English transcription quality. Do not enable transcript routing in the live assistant until a legally usable ASR model is integrated and its complete learned inference path is validated on Phoenix.

## Evaluation protocol for an open-speaker model

- Speaker-disjoint train, validation and test partitions. No speaker may appear in more than one partition.
- Keep session separation within each partition where metadata permits.
- Report speaker count and per-speaker/per-accent coverage only when the source actually supplies those metadata.
- Report per-intent precision/recall, macro metrics, confusion matrix, false accepts, false rejects, unknown/rejection behavior and latency.
- Include negative speech and out-of-domain utterances; do not optimize only on the nine known commands.
- Set acceptance thresholds before the final test run. Keep the test partition sealed until model and thresholds are frozen.
- Test destructive-action confusion separately; shutdown/restart recognition must always require a fresh confirmation.

## Phoenix/NPU feasibility gate

Before adopting a large ASR model, run a compiler feasibility spike using the exact pinned toolchain. Verify operator coverage, static/dynamic shape handling, memory, quantization accuracy, decoder support and full learned-graph placement. Do not quietly fall back to CPU, GPU, CUDA, ROCm or a remote API. If the selected model cannot meet the NPU-only inference invariant, it is not an acceptable ZERO model.

## Exit criteria

The general-purpose model direction is ready for implementation only when there is a legally usable multi-speaker model/data source, a reproducible Rust integration/training or inference path, and a credible Phoenix compilation plan. The model is accepted only after speaker-disjoint evaluation and physical NPU validation.

Until then, ZERO remains an open-source software project with an unaccepted experimental command model. Do not claim general-speaker support or production readiness.
