# ZERO Audio Feature Contract — Temporal Moments v2

**Status:** implemented as a deterministic Rust DSP candidate; owner-corpus validation is pending. It is not yet frozen for model release.  
**Implementation:** `crates/zero-audio-features` and `tools/zero-model-trainer/src/audio.rs`  
**Contract ID:** `zero-logmel-temporal-moments-v2`

**Supersedes:** `zero-logmel-temporal-moments-v1`, which is retired and incompatible (see [Compatibility](#compatibility)).

## Processing boundary

The CPU performs only deterministic signal processing:

1. Validate finite interleaved float samples and input metadata.
2. Downmix 1–8 channels to mono by arithmetic mean.
3. Resample to 16 kHz with a band-limited Kaiser-windowed-sinc resampler (cutoff at the lower rate's Nyquist, unity DC gain, exact polyphase offsets). v1 used linear interpolation with no anti-alias filter, so energy above 8 kHz aliased into the Mel range.
4. Segment into 25 ms frames with a 10 ms hop.
5. Apply pre-emphasis (0.97) and a Hann window.
6. Compute a 512-point real-spectrum power DFT.
7. Apply 40 triangular Mel filters from 80 Hz to 7.6 kHz.
8. Take natural log energy with a 1e-10 floor.
9. Divide the complete utterance into eight ordered, relative-duration temporal bins.
10. For each bin, emit 40 per-band means followed by 40 per-band population standard deviations.

No learned operation, confidence/rejection calculation, argmax or class selection exists in this crate. All such operations remain mandatory NPU graph work.

## Static model input

- Target sample rate: 16,000 Hz.
- Raw log-Mel tensor: up to [320, 40].
- Model feature tensor: [8, 80], flattened to 640 F32 values.
- Temporal bins are relative to the utterance's observed frame count; trailing silence padding is not appended.
- Each bin contains 40 means followed by 40 standard deviations.
- The command-model frontend rejects more than 320 feature frames rather than truncating the utterance.

This halves the input count from the previous 32×40 (1,280) pooled representation while retaining coarse temporal order and within-bin variability. The statistics are deterministic DSP, not learned inference.

## Compatibility and validation

This is an incompatible feature contract. Old `zero-logmel-experimental-v0` model artifacts must not be paired with this frontend or the 640-feature runtime contract. Training, batch evaluation, feature preparation and live microphone inference all call the same Rust implementation and share the version identifier.

Required before model acceptance:
- Run validation-only training against the same original 180-train / 90-validation session split; keep the held-out test split sealed.
- Compare macro accuracy and macro loss against the prior 1,280-feature candidate.
- Verify exact WAV/live-capture feature parity and deterministic golden vectors.
- Compile the exported 640-feature model graph with the pinned Phoenix toolchain.
- Confirm normalization, learned layers, rejection and class selection remain on the NPU.
- Run the one reserved held-out NPU evaluation only after validation-based candidate selection.
- Complete microphone-to-NPU dry-run and host skill safety acceptance.

No accuracy improvement is claimed. This representation remains experimental until owner-corpus validation is complete.


## Compatibility

Changing the resampler changes feature values, so v2 is a new contract rather than a patch of v1.

| Artifact | Retired (v1) | Current (v2) | Behaviour on mismatch |
|---|---|---|---|
| Normalization | magic `ZERONRM1`, no contract id | magic `ZERONRM2` + embedded contract id | `FeatureNormalization::load` fails closed with `MODEL_ARTIFACT_LEGACY_FEATURE_CONTRACT` (v1 magic or v1 id) or `MODEL_FEATURE_CONTRACT_MISMATCH` (any other id) |
| Model (`.zmodel`) | magic `ZEROZML1` | magic `ZEROZML2` | The compile gate refuses it |
| MLIR | no contract line | `// zero-feature-contract: <id>` before `module {` | The compile gate refuses it |

All existing v1 models, normalization files and VMFBs are **incompatible with the v2 extractor and must be retrained**. They are never rewritten, migrated or deleted: the original recordings, manifests and artifacts stay as they are. A v1 normalization file cannot be relabelled as v2, because its statistics were fitted on aliased features.

To check an artifact's generation without modifying it, read its first eight bytes (`head -c 8 <file>; echo`): `ZERONRM1`/`ZEROZML1` are retired, `ZERONRM2`/`ZEROZML2` are current.

Accuracy numbers recorded under v1 (for example the 40% validation experiment) do not carry over to v2 and must be re-measured.
