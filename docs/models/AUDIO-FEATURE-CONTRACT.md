# ZERO Audio Feature Contract — Experimental v0

**Status:** implemented as a deterministic Rust DSP candidate; not yet frozen for a trained model.  
**Implementation:** crates/zero-audio-features  
**Contract ID:** zero-logmel-experimental-v0

## Processing boundary

The CPU performs only deterministic signal processing:

1. Validate finite interleaved float samples and input metadata.
2. Downmix 1–8 channels to mono by arithmetic mean.
3. Linearly resample to 16 kHz.
4. Segment into 25 ms frames with a 10 ms hop.
5. Apply pre-emphasis (0.97) and a Hann window.
6. Compute a 512-point real-spectrum power DFT.
7. Apply 40 triangular Mel filters from 80 Hz to 7.6 kHz.
8. Take natural log energy with a 1e-10 floor.

No learned operation, confidence/rejection calculation, argmax or class selection exists in this crate. All such operations remain mandatory NPU graph work.

## Bounded input

- Target sample rate: 16,000 Hz.
- Maximum accepted duration: 8 seconds.
- Empty audio, invalid channel counts, malformed interleaving, NaN and infinity are rejected.
- Feature output is frame-major, shape [frames, 40]; incomplete trailing frames are not padded into another frame.

## Important model gate

This is an initial reproducible DSP implementation, not a final trained-model contract. The feature dimensions, temporal windowing, scaling and frontend must be evaluated against consented Indian-English recordings and the exact candidate NPU model. Before training/release, freeze:
- a maximum utterance duration and static tensor shape,
- silence/VAD and endpointing behavior,
- normalization and quantization,
- exact golden waveform-to-feature vectors,
- matching training/inference implementation and version hashes.

The implementation deliberately does not fabricate a dataset, assign production class IDs or claim a trained model exists.
