#![forbid(unsafe_code)]

//! Deterministic CPU-side audio preparation and log-Mel feature extraction.
//!
//! This crate performs signal processing only. It contains no learned model,
//! classifier, confidence calculation, rejection policy or class selection.
//! Its defaults are an experimental feature-contract candidate; they must be
//! frozen together with training data and golden vectors before model release.

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;

/// Current feature contract. v2 replaces the v1 linear-interpolation
/// resampler (which had no anti-alias filter) with a band-limited resampler,
/// so v2 feature values differ from v1 for any input that is not already at
/// the target sample rate. Models and normalization artifacts produced under
/// v1 are therefore **incompatible** and must be retrained.
pub const FEATURE_CONTRACT_VERSION: &str = "zero-logmel-temporal-moments-v2";
/// Feature contracts whose artifacts must never be loaded by this extractor.
pub const LEGACY_FEATURE_CONTRACT_VERSIONS: &[&str] = &["zero-logmel-temporal-moments-v1"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureContractError {
    /// Artifact was produced by a retired, incompatible feature extractor.
    Legacy(String),
    /// Artifact declares a contract this extractor does not implement.
    Mismatch { found: String, expected: String },
}

impl fmt::Display for FeatureContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Legacy(found) => write!(
                f,
                "artifact uses retired feature contract {found}; it is incompatible with {FEATURE_CONTRACT_VERSION} and must be retrained"
            ),
            Self::Mismatch { found, expected } => write!(
                f,
                "artifact feature contract {found} does not match required {expected}"
            ),
        }
    }
}

impl Error for FeatureContractError {}

/// Fail-closed check that an artifact's declared feature contract matches the
/// extractor compiled into this binary.
pub fn check_feature_contract(found: &str) -> Result<(), FeatureContractError> {
    if found == FEATURE_CONTRACT_VERSION {
        Ok(())
    } else if LEGACY_FEATURE_CONTRACT_VERSIONS.contains(&found) {
        Err(FeatureContractError::Legacy(found.to_string()))
    } else {
        Err(FeatureContractError::Mismatch {
            found: found.to_string(),
            expected: FEATURE_CONTRACT_VERSION.to_string(),
        })
    }
}
pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const DEFAULT_FRAME_SAMPLES: usize = 400;
pub const DEFAULT_HOP_SAMPLES: usize = 160;
pub const DEFAULT_FFT_SIZE: usize = 512;
pub const DEFAULT_MEL_BANDS: usize = 40;
pub const MAX_AUDIO_SECONDS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct AudioConfig {
    pub target_sample_rate: u32,
    pub frame_samples: usize,
    pub hop_samples: usize,
    pub fft_size: usize,
    pub mel_bands: usize,
    pub min_frequency_hz: f32,
    pub max_frequency_hz: f32,
    pub pre_emphasis: f32,
    pub energy_floor: f32,
    pub max_audio_seconds: usize,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            target_sample_rate: TARGET_SAMPLE_RATE,
            frame_samples: DEFAULT_FRAME_SAMPLES,
            hop_samples: DEFAULT_HOP_SAMPLES,
            fft_size: DEFAULT_FFT_SIZE,
            mel_bands: DEFAULT_MEL_BANDS,
            min_frequency_hz: 80.0,
            max_frequency_hz: 7_600.0,
            pre_emphasis: 0.97,
            energy_floor: 1.0e-10,
            max_audio_seconds: MAX_AUDIO_SECONDS,
        }
    }
}

impl AudioConfig {
    /// Maximum log-Mel frame count implied by the current experimental config.
    pub fn max_feature_frames(&self) -> usize {
        let maximum_samples = (self.target_sample_rate as u128 * self.max_audio_seconds as u128)
            .min(usize::MAX as u128) as usize;
        if maximum_samples <= self.frame_samples {
            1
        } else {
            1 + (maximum_samples - self.frame_samples) / self.hop_samples.max(1)
        }
    }

    pub fn validate(&self) -> Result<(), AudioError> {
        if self.target_sample_rate == 0
            || self.frame_samples == 0
            || self.hop_samples == 0
            || self.fft_size < self.frame_samples
            || !self.fft_size.is_power_of_two()
            || self.mel_bands == 0
            || self.max_audio_seconds == 0
        {
            return Err(AudioError::InvalidConfig(
                "invalid sample, frame, FFT, or band dimensions",
            ));
        }
        if !self.min_frequency_hz.is_finite()
            || !self.max_frequency_hz.is_finite()
            || self.min_frequency_hz < 0.0
            || self.max_frequency_hz <= self.min_frequency_hz
            || self.max_frequency_hz > self.target_sample_rate as f32 / 2.0
        {
            return Err(AudioError::InvalidConfig("invalid mel frequency bounds"));
        }
        if !self.pre_emphasis.is_finite() || !(0.0..=1.0).contains(&self.pre_emphasis) {
            return Err(AudioError::InvalidConfig(
                "pre-emphasis must be finite and between 0 and 1",
            ));
        }
        if !self.energy_floor.is_finite() || self.energy_floor <= 0.0 {
            return Err(AudioError::InvalidConfig(
                "energy floor must be positive and finite",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    InvalidConfig(&'static str),
    InvalidSampleRate,
    InvalidChannelCount,
    MisalignedInterleavedSamples,
    EmptyAudio,
    NonFiniteSample { index: usize },
    NonFiniteFeature { index: usize },
    AudioTooLong { samples: usize, maximum: usize },
    InvalidFeatureTensor,
    InvalidPaddingValue,
    InvalidTemporalBins,
    InvalidNormalization,
    FeatureTensorTooLong { frames: usize, maximum: usize },
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid audio configuration: {message}"),
            Self::InvalidSampleRate => write!(f, "input sample rate must be non-zero"),
            Self::InvalidChannelCount => write!(f, "input channel count must be between 1 and 8"),
            Self::MisalignedInterleavedSamples => {
                write!(
                    f,
                    "interleaved sample count is not divisible by channel count"
                )
            }
            Self::EmptyAudio => write!(f, "audio input is empty"),
            Self::NonFiniteSample { index } => {
                write!(f, "audio sample at index {index} is NaN or infinite")
            }
            Self::NonFiniteFeature { index } => {
                write!(f, "feature value at index {index} is NaN or infinite")
            }
            Self::AudioTooLong { samples, maximum } => {
                write!(f, "audio contains {samples} samples; maximum is {maximum}")
            }
            Self::InvalidFeatureTensor => {
                write!(f, "feature tensor dimensions do not match its values")
            }
            Self::InvalidPaddingValue => write!(f, "feature padding value must be finite"),
            Self::InvalidTemporalBins => write!(f, "temporal pooling bin configuration is invalid"),
            Self::InvalidNormalization => write!(
                f,
                "normalization vectors must match the feature count and contain finite values"
            ),
            Self::FeatureTensorTooLong { frames, maximum } => {
                write!(
                    f,
                    "feature tensor has {frames} frames; fixed model input allows {maximum}"
                )
            }
        }
    }
}

impl Error for AudioError {}

#[derive(Debug, Clone, PartialEq)]
pub struct FeatureTensor {
    pub frames: usize,
    pub bands: usize,
    /// Row-major frame-major log-Mel energies.
    pub values: Vec<f32>,
}

impl FeatureTensor {
    pub fn shape(&self) -> (usize, usize) {
        (self.frames, self.bands)
    }

    /// Flattens frame-major features and pads to a static frame count for an
    /// NPU model with fixed input dimensions. This does not choose a model size.
    pub fn pad_to_frames(
        &self,
        target_frames: usize,
        padding_value: f32,
    ) -> Result<Vec<f32>, AudioError> {
        if self.frames == 0
            || self.bands == 0
            || self.values.len() != self.frames.saturating_mul(self.bands)
        {
            return Err(AudioError::InvalidFeatureTensor);
        }
        if !padding_value.is_finite() {
            return Err(AudioError::InvalidPaddingValue);
        }
        if let Some((index, _)) = self
            .values
            .iter()
            .enumerate()
            .find(|(_, value)| !value.is_finite())
        {
            return Err(AudioError::NonFiniteFeature { index });
        }
        if self.frames > target_frames {
            return Err(AudioError::FeatureTensorTooLong {
                frames: self.frames,
                maximum: target_frames,
            });
        }
        let target_len = target_frames
            .checked_mul(self.bands)
            .ok_or(AudioError::InvalidFeatureTensor)?;
        let mut output = Vec::with_capacity(target_len);
        output.extend_from_slice(&self.values);
        output.resize(target_len, padding_value);
        Ok(output)
    }

    /// Compresses the complete utterance into ordered temporal bins. Each bin
    /// stores per-band mean energy followed by per-band population standard
    /// deviation. The temporal grid is relative to the utterance duration.
    pub fn pool_mean_std_to_bins(&self, temporal_bins: usize) -> Result<Vec<f32>, AudioError> {
        if temporal_bins == 0
            || self.frames == 0
            || self.bands == 0
            || self.values.len() != self.frames.saturating_mul(self.bands)
        {
            return Err(AudioError::InvalidTemporalBins);
        }
        if let Some((index, _)) = self
            .values
            .iter()
            .enumerate()
            .find(|(_, value)| !value.is_finite())
        {
            return Err(AudioError::NonFiniteFeature { index });
        }
        let mut output = Vec::with_capacity(temporal_bins * self.bands * 2);
        for bin in 0..temporal_bins {
            let start = (bin * self.frames / temporal_bins).min(self.frames - 1);
            let mut end = (bin + 1) * self.frames / temporal_bins;
            if end <= start {
                end = start + 1;
            }
            end = end.min(self.frames);
            let count = (end - start) as f64;
            let mut means = vec![0.0_f64; self.bands];
            for frame in start..end {
                for (band, mean) in means.iter_mut().enumerate() {
                    *mean += self.values[frame * self.bands + band] as f64;
                }
            }
            for mean in &mut means {
                *mean /= count;
                output.push(*mean as f32);
            }
            for band in 0..self.bands {
                let variance = (start..end)
                    .map(|frame| {
                        let delta = self.values[frame * self.bands + band] as f64 - means[band];
                        delta * delta
                    })
                    .sum::<f64>()
                    / count;
                output.push(variance.sqrt() as f32);
            }
        }
        if output.iter().any(|value| !value.is_finite()) {
            return Err(AudioError::InvalidFeatureTensor);
        }
        Ok(output)
    }

    /// Pads a frame-major tensor and averages fixed contiguous frame groups
    /// into an ordered temporal grid. Training and inference must use the same
    /// target frame count, bin count and padding value.
    pub fn pool_to_bins(
        &self,
        target_frames: usize,
        temporal_bins: usize,
        padding_value: f32,
    ) -> Result<Vec<f32>, AudioError> {
        if temporal_bins == 0 || target_frames == 0 || target_frames % temporal_bins != 0 {
            return Err(AudioError::InvalidTemporalBins);
        }
        let padded = self.pad_to_frames(target_frames, padding_value)?;
        let frames_per_bin = target_frames / temporal_bins;
        let mut pooled = vec![0.0_f32; temporal_bins * self.bands];
        for bin in 0..temporal_bins {
            for band in 0..self.bands {
                let mut sum = 0.0_f32;
                for frame in 0..frames_per_bin {
                    sum += padded[(bin * frames_per_bin + frame) * self.bands + band];
                }
                pooled[bin * self.bands + band] = sum / frames_per_bin as f32;
            }
        }
        Ok(pooled)
    }
}

/// Apply training-derived normalization to a fixed feature vector. This is
/// deterministic preprocessing only; it does not perform inference.
pub fn normalize_features(
    features: &mut [f32],
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<(), AudioError> {
    if features.is_empty() || features.len() != mean.len() || features.len() != inverse_std.len() {
        return Err(AudioError::InvalidNormalization);
    }
    for index in 0..features.len() {
        if !features[index].is_finite()
            || !mean[index].is_finite()
            || !inverse_std[index].is_finite()
            || inverse_std[index] <= 0.0
        {
            return Err(AudioError::NonFiniteFeature { index });
        }
        features[index] = (features[index] - mean[index]) * inverse_std[index];
        if !features[index].is_finite() {
            return Err(AudioError::NonFiniteFeature { index });
        }
    }
    Ok(())
}

/// Downmix interleaved float audio to mono and linearly resample it to the
/// configured target rate. This is deterministic preprocessing, not inference.
pub fn prepare_mono(
    interleaved: &[f32],
    input_sample_rate: u32,
    channels: u16,
    config: &AudioConfig,
) -> Result<Vec<f32>, AudioError> {
    config.validate()?;
    if input_sample_rate == 0 {
        return Err(AudioError::InvalidSampleRate);
    }
    if !(1..=8).contains(&channels) {
        return Err(AudioError::InvalidChannelCount);
    }
    if interleaved.is_empty() {
        return Err(AudioError::EmptyAudio);
    }
    if interleaved.len() % channels as usize != 0 {
        return Err(AudioError::MisalignedInterleavedSamples);
    }
    for (index, sample) in interleaved.iter().enumerate() {
        if !sample.is_finite() {
            return Err(AudioError::NonFiniteSample { index });
        }
    }

    let input_frames = interleaved.len() / channels as usize;
    let maximum_input = input_sample_rate as usize * config.max_audio_seconds;
    if input_frames > maximum_input {
        return Err(AudioError::AudioTooLong {
            samples: input_frames,
            maximum: maximum_input,
        });
    }

    let mut mono = Vec::with_capacity(input_frames);
    for frame in interleaved.chunks_exact(channels as usize) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push(sum / channels as f32);
    }

    if input_sample_rate == config.target_sample_rate {
        return Ok(mono);
    }

    Ok(resample_band_limited(
        &mono,
        input_sample_rate,
        config.target_sample_rate,
    ))
}

/// Kaiser-window shape parameter (about 65 dB stop-band attenuation).
const RESAMPLE_KAISER_BETA: f64 = 6.0;
/// Sinc zero-crossings kept on each side of the kernel centre, measured at the
/// cutoff frequency. With a 3:1 decimation this gives a transition band of
/// roughly 0.9 kHz, so 7.6 kHz Mel content is preserved while energy above the
/// 8 kHz output Nyquist (which would alias into the Mel range) is removed.
const RESAMPLE_LOBES: f64 = 36.0;

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let quarter = x * x / 4.0;
    for k in 1..64 {
        term *= quarter / (k as f64 * k as f64);
        sum += term;
        if term < sum * 1.0e-16 {
            break;
        }
    }
    sum
}

/// Band-limited (windowed-sinc) rational resampler. The kernel cutoff is the
/// Nyquist frequency of the lower of the two rates, so decimation removes
/// out-of-band energy before it can alias. Kernel weights are normalised to
/// unity DC gain and cached per exact polyphase offset. Samples outside the
/// signal are treated as zero.
fn resample_band_limited(mono: &[f32], input_rate: u32, output_rate: u32) -> Vec<f32> {
    let input = input_rate as u64;
    let output = output_rate as u64;
    let divisor = gcd(input, output);
    let input_step = input / divisor;
    let phases = (output / divisor) as usize;
    let output_len =
        ((mono.len() as u128 * output as u128 + input as u128 / 2) / input as u128) as usize;

    // Cutoff in cycles per input sample: the lower rate's Nyquist.
    let cutoff = 0.5 * (output as f64 / input as f64).min(1.0);
    let half_width = RESAMPLE_LOBES / (2.0 * cutoff);
    let half_taps = half_width.ceil() as i64;
    let tap_count = (2 * half_taps) as usize;
    let window_norm = bessel_i0(RESAMPLE_KAISER_BETA);

    let build_taps = |phase: usize| -> Vec<f32> {
        let fraction = phase as f64 / phases as f64;
        let mut taps = Vec::with_capacity(tap_count);
        let mut total = 0.0_f64;
        for k in 0..tap_count as i64 {
            // Input index offset from floor(position): -half_taps+1 ..= half_taps.
            let distance = (k - half_taps + 1) as f64 - fraction;
            let ratio = distance / half_width;
            let window = if ratio.abs() >= 1.0 {
                0.0
            } else {
                bessel_i0(RESAMPLE_KAISER_BETA * (1.0 - ratio * ratio).sqrt()) / window_norm
            };
            let x = 2.0 * cutoff * distance;
            let sinc = if x.abs() < 1.0e-12 {
                1.0
            } else {
                (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
            };
            let weight = 2.0 * cutoff * sinc * window;
            total += weight;
            taps.push(weight as f32);
        }
        for tap in &mut taps {
            *tap = (*tap as f64 / total) as f32;
        }
        taps
    };

    let mut table: Vec<Option<Vec<f32>>> = vec![None; phases];
    let mut result = Vec::with_capacity(output_len);
    for output_index in 0..output_len as u64 {
        let numerator = output_index * input_step;
        let base = (numerator / phases as u64) as i64;
        let phase = (numerator % phases as u64) as usize;
        let taps = table[phase].get_or_insert_with(|| build_taps(phase));
        let first = base - half_taps + 1;
        let mut accumulator = 0.0_f64;
        for (offset, tap) in taps.iter().enumerate() {
            let index = first + offset as i64;
            if index >= 0 && (index as usize) < mono.len() {
                accumulator += *tap as f64 * mono[index as usize] as f64;
            }
        }
        result.push(accumulator as f32);
    }
    result
}

/// Extract frame-major log-Mel energies using a Hann window and a direct
/// real-spectrum radix-2 FFT. This dependency-free implementation is
/// reproducible and suitable for correctness testing; benchmark it on-device
/// before selecting it for a real-time microphone path.
pub fn extract_log_mel(mono: &[f32], config: &AudioConfig) -> Result<FeatureTensor, AudioError> {
    config.validate()?;
    if mono.is_empty() {
        return Err(AudioError::EmptyAudio);
    }
    let maximum = config.target_sample_rate as usize * config.max_audio_seconds;
    if mono.len() > maximum {
        return Err(AudioError::AudioTooLong {
            samples: mono.len(),
            maximum,
        });
    }
    for (index, sample) in mono.iter().enumerate() {
        if !sample.is_finite() {
            return Err(AudioError::NonFiniteSample { index });
        }
    }

    let frames = if mono.len() <= config.frame_samples {
        1
    } else {
        1 + (mono.len() - config.frame_samples) / config.hop_samples
    };
    let filters = mel_filterbank(config);
    let mut values = Vec::with_capacity(frames * config.mel_bands);
    let mut frame = vec![0.0_f64; config.fft_size];

    for frame_index in 0..frames {
        frame.fill(0.0);
        let start = frame_index * config.hop_samples;
        for (index, frame_sample) in frame.iter_mut().enumerate().take(config.frame_samples) {
            let sample_index = start + index;
            let current = mono.get(sample_index).copied().unwrap_or(0.0) as f64;
            let previous = if sample_index == 0 {
                0.0
            } else {
                mono.get(sample_index - 1).copied().unwrap_or(0.0) as f64
            };
            let emphasized = current - config.pre_emphasis as f64 * previous;
            let window = if config.frame_samples == 1 {
                1.0
            } else {
                0.5 - 0.5
                    * (2.0 * std::f64::consts::PI * index as f64
                        / (config.frame_samples - 1) as f64)
                        .cos()
            };
            *frame_sample = emphasized * window;
        }

        let power = real_power_spectrum(&frame);
        for filter in &filters {
            let mut energy = 0.0_f64;
            for (bin, weight) in filter.iter().enumerate() {
                energy += power[bin] * weight;
            }
            let logged = energy.max(config.energy_floor as f64).ln() as f32;
            values.push(logged);
        }
    }

    Ok(FeatureTensor {
        frames,
        bands: config.mel_bands,
        values,
    })
}

/// Experimental energy-based voice activity detection for CPU-side endpointing.
/// It is deterministic signal processing, not a learned classifier.
#[derive(Debug, Clone, PartialEq)]
pub struct VadConfig {
    pub sample_rate: u32,
    pub frame_samples: usize,
    pub start_rms_threshold: f32,
    pub continue_rms_threshold: f32,
    pub min_speech_frames: usize,
    pub trailing_silence_frames: usize,
    pub pre_roll_frames: usize,
    pub max_segment_seconds: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            sample_rate: TARGET_SAMPLE_RATE,
            frame_samples: 160,
            start_rms_threshold: 0.02,
            continue_rms_threshold: 0.012,
            min_speech_frames: 8,
            trailing_silence_frames: 25,
            pre_roll_frames: 16,
            max_segment_seconds: MAX_AUDIO_SECONDS,
        }
    }
}

impl VadConfig {
    pub fn validate(&self) -> Result<(), AudioError> {
        if self.sample_rate == 0
            || self.frame_samples == 0
            || self.min_speech_frames == 0
            || self.trailing_silence_frames == 0
            || self.max_segment_seconds == 0
            || self.pre_roll_frames < self.min_speech_frames
            || self.max_segment_frames() < self.min_speech_frames
            || self.pre_roll_frames > self.max_segment_frames()
        {
            return Err(AudioError::InvalidConfig("invalid VAD timing dimensions"));
        }
        if !self.start_rms_threshold.is_finite()
            || !self.continue_rms_threshold.is_finite()
            || self.start_rms_threshold <= 0.0
            || self.continue_rms_threshold <= 0.0
            || self.continue_rms_threshold > self.start_rms_threshold
        {
            return Err(AudioError::InvalidConfig("invalid VAD RMS thresholds"));
        }
        Ok(())
    }

    fn max_segment_frames(&self) -> usize {
        ((self.sample_rate as u128 * self.max_segment_seconds as u128) / self.frame_samples as u128)
            as usize
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeechSegment {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

/// Streaming frame-energy VAD with onset hysteresis, bounded pre-roll,
/// trailing-silence endpointing and a hard maximum segment duration.
pub struct VoiceActivityDetector {
    config: VadConfig,
    pending: Vec<f32>,
    pre_roll: VecDeque<Vec<f32>>,
    active_samples: Option<Vec<f32>>,
    speech_run_frames: usize,
    silence_run_frames: usize,
}

impl VoiceActivityDetector {
    pub fn new(config: VadConfig) -> Result<Self, AudioError> {
        config.validate()?;
        Ok(Self {
            config,
            pending: Vec::new(),
            pre_roll: VecDeque::new(),
            active_samples: None,
            speech_run_frames: 0,
            silence_run_frames: 0,
        })
    }

    pub fn push_samples(&mut self, samples: &[f32]) -> Result<Vec<SpeechSegment>, AudioError> {
        for (index, sample) in samples.iter().enumerate() {
            if !sample.is_finite() {
                return Err(AudioError::NonFiniteSample { index });
            }
        }
        self.pending.extend_from_slice(samples);

        let mut segments = Vec::new();
        while self.pending.len() >= self.config.frame_samples {
            let frame: Vec<f32> = self.pending.drain(..self.config.frame_samples).collect();
            if let Some(segment) = self.process_frame(frame) {
                segments.push(segment);
            }
        }
        Ok(segments)
    }

    /// Flushes a partial frame and returns any segment still in progress.
    pub fn finish(&mut self) -> Vec<SpeechSegment> {
        let mut segments = Vec::new();
        if !self.pending.is_empty() {
            let mut frame = std::mem::take(&mut self.pending);
            frame.resize(self.config.frame_samples, 0.0);
            if let Some(segment) = self.process_frame(frame) {
                segments.push(segment);
            }
        }
        if let Some(segment) = self.finalize_active() {
            segments.push(segment);
        }
        self.reset();
        segments
    }

    fn process_frame(&mut self, frame: Vec<f32>) -> Option<SpeechSegment> {
        let rms = (frame
            .iter()
            .map(|sample| (*sample as f64) * (*sample as f64))
            .sum::<f64>()
            / frame.len() as f64)
            .sqrt() as f32;

        if let Some(active) = self.active_samples.as_mut() {
            active.extend_from_slice(&frame);
            if rms <= self.config.continue_rms_threshold {
                self.silence_run_frames += 1;
            } else {
                self.silence_run_frames = 0;
            }

            let maximum_samples = self.config.max_segment_frames() * self.config.frame_samples;
            if self.silence_run_frames >= self.config.trailing_silence_frames
                || active.len() >= maximum_samples
            {
                active.truncate(maximum_samples);
                return self.finalize_active();
            }
            return None;
        }

        self.pre_roll.push_back(frame);
        while self.pre_roll.len() > self.config.pre_roll_frames {
            self.pre_roll.pop_front();
        }

        if rms >= self.config.start_rms_threshold {
            self.speech_run_frames += 1;
        } else {
            self.speech_run_frames = 0;
        }

        if self.speech_run_frames >= self.config.min_speech_frames {
            let mut active = Vec::with_capacity(self.pre_roll.len() * self.config.frame_samples);
            for buffered_frame in self.pre_roll.drain(..) {
                active.extend_from_slice(&buffered_frame);
            }
            self.active_samples = Some(active);
            self.silence_run_frames = 0;
            self.speech_run_frames = 0;
        }
        None
    }

    fn finalize_active(&mut self) -> Option<SpeechSegment> {
        let mut samples = self.active_samples.take()?;
        let trailing_samples = self.silence_run_frames * self.config.frame_samples;
        samples.truncate(samples.len().saturating_sub(trailing_samples));
        self.reset();
        if samples.is_empty() {
            return None;
        }
        Some(SpeechSegment {
            sample_rate: self.config.sample_rate,
            samples,
        })
    }

    fn reset(&mut self) {
        self.pre_roll.clear();
        self.active_samples = None;
        self.speech_run_frames = 0;
        self.silence_run_frames = 0;
    }
}

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10.0_f64.powf(mel / 2595.0) - 1.0)
}

fn mel_filterbank(config: &AudioConfig) -> Vec<Vec<f64>> {
    let bins = config.fft_size / 2 + 1;
    let low_mel = hz_to_mel(config.min_frequency_hz as f64);
    let high_mel = hz_to_mel(config.max_frequency_hz as f64);
    let points: Vec<f64> = (0..config.mel_bands + 2)
        .map(|index| {
            let mel = low_mel + (high_mel - low_mel) * index as f64 / (config.mel_bands + 1) as f64;
            mel_to_hz(mel)
        })
        .collect();

    (0..config.mel_bands)
        .map(|band| {
            let left = points[band];
            let center = points[band + 1];
            let right = points[band + 2];
            (0..bins)
                .map(|bin| {
                    let hz = bin as f64 * config.target_sample_rate as f64 / config.fft_size as f64;
                    if hz < left || hz > right {
                        0.0
                    } else if hz <= center {
                        (hz - left) / (center - left)
                    } else {
                        (right - hz) / (right - center)
                    }
                })
                .collect()
        })
        .collect()
}

fn real_power_spectrum(frame: &[f64]) -> Vec<f64> {
    let size = frame.len();
    debug_assert!(size.is_power_of_two());
    let mut real = frame.to_vec();
    let mut imaginary = vec![0.0_f64; size];

    // In-place bit-reversal permutation.
    let mut reversed = 0usize;
    for index in 1..size {
        let mut bit = size >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if index < reversed {
            real.swap(index, reversed);
            imaginary.swap(index, reversed);
        }
    }

    // Iterative radix-2 Cooley-Tukey FFT.
    let mut width = 2usize;
    while width <= size {
        let half = width / 2;
        let angle_step = -2.0 * std::f64::consts::PI / width as f64;
        for start in (0..size).step_by(width) {
            for offset in 0..half {
                let angle = angle_step * offset as f64;
                let twiddle_real = angle.cos();
                let twiddle_imaginary = angle.sin();
                let even = start + offset;
                let odd = even + half;
                let odd_real = real[odd] * twiddle_real - imaginary[odd] * twiddle_imaginary;
                let odd_imaginary = real[odd] * twiddle_imaginary + imaginary[odd] * twiddle_real;
                let even_real = real[even];
                let even_imaginary = imaginary[even];
                real[even] = even_real + odd_real;
                imaginary[even] = even_imaginary + odd_imaginary;
                real[odd] = even_real - odd_real;
                imaginary[odd] = even_imaginary - odd_imaginary;
            }
        }
        width *= 2;
    }

    real.iter()
        .zip(imaginary.iter())
        .take(size / 2 + 1)
        .map(|(real, imaginary)| (real * real + imaginary * imaginary) / size as f64)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_and_resamples_48khz_to_16khz() {
        let stereo = [1.0, -1.0, 0.5, 0.5, 0.0, 0.0, -0.5, 0.5, 1.0, 1.0, 0.0, 0.0];
        // Exact downmix is checked at the target rate, where no filtering applies.
        let downmixed = prepare_mono(&stereo, 16_000, 2, &AudioConfig::default()).unwrap();
        assert_eq!(downmixed, vec![0.0, 0.5, 0.0, 0.0, 1.0, 0.0]);
        // At 48 kHz the band-limited resampler keeps one third of the samples; its
        // filtered values are covered by the resampler tests, not pinned here.
        let resampled = prepare_mono(&stereo, 48_000, 2, &AudioConfig::default()).unwrap();
        assert_eq!(resampled.len(), 2);
        assert!(resampled.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn preserves_mono_samples_at_target_rate() {
        let samples = vec![0.0, 0.25, -0.5, 0.75];
        assert_eq!(
            prepare_mono(&samples, 16_000, 1, &AudioConfig::default()).unwrap(),
            samples
        );
    }

    #[test]
    fn extracts_finite_deterministic_log_mel_features() {
        let samples: Vec<f32> = (0..800)
            .map(|index| (index as f32 * 0.031).sin() * 0.2)
            .collect();
        let first = extract_log_mel(&samples, &AudioConfig::default()).unwrap();
        let second = extract_log_mel(&samples, &AudioConfig::default()).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.shape(), (3, DEFAULT_MEL_BANDS));
        assert!(first.values.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn log_mel_synthetic_waveform_matches_versioned_golden_values() {
        let samples: Vec<f32> = (0..800)
            .map(|index| (index as f32 * 0.031).sin() * 0.2)
            .collect();
        let features = extract_log_mel(&samples, &AudioConfig::default()).unwrap();
        let expected = [
            (0, -7.477_28_f32),
            (1, -14.714_263_f32),
            (2, -15.671_315_f32),
            (3, -18.843_416_f32),
            (4, -19.860_95_f32),
            (5, -21.204_786_f32),
            (40, -7.477_034_f32),
            (41, -14.723_294_f32),
            (80, -7.480_415_3_f32),
            (81, -14.605_991_f32),
        ];
        for (index, value) in expected {
            assert!(
                (features.values[index] - value).abs() < 2.0e-4,
                "golden feature {index} changed: expected {value}, received {}",
                features.values[index]
            );
        }
    }

    #[test]
    fn pads_feature_tensor_to_static_frame_count() {
        let tensor = FeatureTensor {
            frames: 2,
            bands: 3,
            values: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        };
        assert_eq!(
            tensor.pad_to_frames(4, -10.0).unwrap(),
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, -10.0, -10.0, -10.0, -10.0, -10.0, -10.0]
        );
    }

    #[test]
    fn temporal_pooling_is_fixed_ordered_and_uses_the_shared_padding_rule() {
        let tensor = FeatureTensor {
            frames: 2,
            bands: 2,
            values: vec![1.0, 2.0, 3.0, 4.0],
        };
        assert_eq!(
            tensor.pool_to_bins(4, 2, -1.0).unwrap(),
            vec![2.0, 3.0, -1.0, -1.0]
        );
    }

    #[test]
    fn temporal_moments_preserve_order_and_emit_mean_then_standard_deviation() {
        let tensor = FeatureTensor {
            frames: 4,
            bands: 2,
            values: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
        };
        assert_eq!(
            tensor.pool_mean_std_to_bins(2).unwrap(),
            vec![2.0, 3.0, 1.0, 1.0, 6.0, 7.0, 1.0, 1.0]
        );
    }

    #[test]
    fn temporal_moments_handle_short_input_without_empty_bins() {
        let tensor = FeatureTensor {
            frames: 1,
            bands: 2,
            values: vec![3.0, -2.0],
        };
        assert_eq!(
            tensor.pool_mean_std_to_bins(2).unwrap(),
            vec![3.0, -2.0, 0.0, 0.0, 3.0, -2.0, 0.0, 0.0]
        );
    }

    #[test]
    fn temporal_pooling_rejects_non_divisible_shapes() {
        let tensor = FeatureTensor {
            frames: 1,
            bands: 2,
            values: vec![1.0, 2.0],
        };
        assert_eq!(
            tensor.pool_to_bins(4, 3, 0.0),
            Err(AudioError::InvalidTemporalBins)
        );
    }

    #[test]
    fn feature_normalization_uses_training_statistics() {
        let mut features = vec![2.0, 4.0];
        normalize_features(&mut features, &[1.0, 2.0], &[0.5, 0.25]).unwrap();
        assert_eq!(features, vec![0.5, 0.5]);
    }

    #[test]
    fn feature_normalization_rejects_mismatched_vectors() {
        let mut features = vec![2.0, 4.0];
        assert_eq!(
            normalize_features(&mut features, &[1.0], &[0.5, 0.25]),
            Err(AudioError::InvalidNormalization)
        );
    }

    #[test]
    fn rejects_non_finite_feature_values_before_packing() {
        let tensor = FeatureTensor {
            frames: 1,
            bands: 2,
            values: vec![0.0, f32::NAN],
        };
        assert_eq!(
            tensor.pad_to_frames(2, 0.0),
            Err(AudioError::NonFiniteFeature { index: 1 })
        );
    }

    #[test]
    fn rejects_feature_tensor_that_exceeds_static_shape() {
        let tensor = FeatureTensor {
            frames: 3,
            bands: 2,
            values: vec![0.0; 6],
        };
        assert_eq!(
            tensor.pad_to_frames(2, 0.0),
            Err(AudioError::FeatureTensorTooLong {
                frames: 3,
                maximum: 2
            })
        );
    }

    #[test]
    fn silence_has_finite_floor_features() {
        let features = extract_log_mel(&vec![0.0; 400], &AudioConfig::default()).unwrap();
        assert_eq!(features.shape(), (1, DEFAULT_MEL_BANDS));
        assert!(features.values.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn rejects_non_finite_input_before_processing() {
        let error = prepare_mono(&[0.0, f32::NAN], 16_000, 1, &AudioConfig::default()).unwrap_err();
        assert_eq!(error, AudioError::NonFiniteSample { index: 1 });
    }

    #[test]
    fn rejects_misaligned_stereo_samples() {
        assert_eq!(
            prepare_mono(&[0.0, 0.1, 0.2], 48_000, 2, &AudioConfig::default()),
            Err(AudioError::MisalignedInterleavedSamples)
        );
    }

    #[test]
    fn rejects_oversized_audio() {
        let samples = vec![0.0; 16_000 * (MAX_AUDIO_SECONDS + 1)];
        assert!(matches!(
            prepare_mono(&samples, 16_000, 1, &AudioConfig::default()),
            Err(AudioError::AudioTooLong { .. })
        ));
    }

    #[test]
    fn vad_detects_speech_and_trims_trailing_silence() {
        let config = VadConfig {
            sample_rate: 16,
            frame_samples: 4,
            start_rms_threshold: 0.1,
            continue_rms_threshold: 0.05,
            min_speech_frames: 2,
            trailing_silence_frames: 2,
            pre_roll_frames: 3,
            max_segment_seconds: 2,
        };
        let mut vad = VoiceActivityDetector::new(config).unwrap();
        assert!(vad.push_samples(&[0.0; 4]).unwrap().is_empty());
        let segments = vad
            .push_samples(&[
                0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0,
            ])
            .unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].sample_rate, 16);
        assert_eq!(segments[0].samples.len(), 16);
    }

    #[test]
    fn vad_ignores_short_noise_bursts() {
        let config = VadConfig {
            sample_rate: 16,
            frame_samples: 4,
            start_rms_threshold: 0.1,
            continue_rms_threshold: 0.05,
            min_speech_frames: 3,
            trailing_silence_frames: 2,
            pre_roll_frames: 3,
            max_segment_seconds: 2,
        };
        let mut vad = VoiceActivityDetector::new(config).unwrap();
        let segments = vad
            .push_samples(&[0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0])
            .unwrap();
        assert!(segments.is_empty());
        assert!(vad.finish().is_empty());
    }

    #[test]
    fn vad_rejects_non_finite_samples() {
        let mut vad = VoiceActivityDetector::new(VadConfig::default()).unwrap();
        assert_eq!(
            vad.push_samples(&[0.0, f32::INFINITY]),
            Err(AudioError::NonFiniteSample { index: 1 })
        );
    }

    #[test]
    fn vad_flushes_an_active_segment_on_finish() {
        let config = VadConfig {
            sample_rate: 16,
            frame_samples: 4,
            start_rms_threshold: 0.1,
            continue_rms_threshold: 0.05,
            min_speech_frames: 2,
            trailing_silence_frames: 3,
            pre_roll_frames: 2,
            max_segment_seconds: 2,
        };
        let mut vad = VoiceActivityDetector::new(config).unwrap();
        assert!(vad.push_samples(&[0.5; 12]).unwrap().is_empty());
        let segments = vad.finish();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].samples.len(), 12);
    }

    #[test]
    fn rejects_invalid_fft_configuration() {
        let config = AudioConfig {
            fft_size: 500,
            ..AudioConfig::default()
        };
        assert!(matches!(
            config.validate(),
            Err(AudioError::InvalidConfig(_))
        ));
    }
}

#[cfg(test)]
mod resampler_and_contract_tests {
    use super::*;

    fn tone(frequency: f32, rate: u32, seconds: f32) -> Vec<f32> {
        let count = (rate as f32 * seconds) as usize;
        (0..count)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * frequency * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(values: &[f32]) -> f64 {
        (values.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / values.len() as f64).sqrt()
    }

    /// RMS ignoring the filter's start/end transients.
    fn steady_rms(values: &[f32]) -> f64 {
        let guard = values.len() / 10;
        rms(&values[guard..values.len() - guard])
    }

    fn resample(input: &[f32], rate: u32) -> Vec<f32> {
        prepare_mono(input, rate, 1, &AudioConfig::default()).unwrap()
    }

    #[test]
    fn out_of_band_tones_no_longer_alias_into_the_mel_range() {
        for frequency in [8_700.0_f32, 10_000.0, 14_000.0, 20_000.0] {
            let input = tone(frequency, 48_000, 1.0);
            let output = resample(&input, 48_000);
            let attenuation_db = 20.0 * (steady_rms(&output) / rms(&input)).log10();
            assert!(
                attenuation_db < -40.0,
                "{frequency} Hz leaked at {attenuation_db:.1} dB"
            );
        }
    }

    #[test]
    fn in_band_tones_are_preserved_when_decimating() {
        for (frequency, tolerance_db) in [
            (300.0_f32, 0.2),
            (1_000.0, 0.2),
            (4_000.0, 0.2),
            (7_000.0, 1.0),
        ] {
            let input = tone(frequency, 48_000, 1.0);
            let output = resample(&input, 48_000);
            let gain_db = 20.0 * (steady_rms(&output) / rms(&input)).log10();
            assert!(
                gain_db.abs() < tolerance_db,
                "{frequency} Hz gain {gain_db:.2} dB exceeds {tolerance_db} dB"
            );
        }
    }

    #[test]
    fn non_integer_ratio_is_band_limited_and_correctly_sized() {
        let input = tone(12_000.0, 44_100, 1.0);
        let output = resample(&input, 44_100);
        assert_eq!(output.len(), 16_000);
        assert!(20.0 * (steady_rms(&output) / rms(&input)).log10() < -40.0);
        let in_band = resample(&tone(1_000.0, 44_100, 1.0), 44_100);
        let gain_db = 20.0 * (steady_rms(&in_band) / rms(&tone(1_000.0, 44_100, 1.0))).log10();
        assert!(gain_db.abs() < 0.2, "gain {gain_db:.2} dB");
    }

    #[test]
    fn upsampling_preserves_tone_amplitude_and_length() {
        let input = tone(1_000.0, 8_000, 1.0);
        let output = resample(&input, 8_000);
        assert_eq!(output.len(), 16_000);
        let gain_db = 20.0 * (steady_rms(&output) / rms(&input)).log10();
        assert!(gain_db.abs() < 0.2, "gain {gain_db:.2} dB");
    }

    #[test]
    fn constant_signal_keeps_unity_dc_gain_away_from_edges() {
        let input = vec![0.25_f32; 48_000];
        let output = resample(&input, 48_000);
        for value in &output[400..output.len() - 400] {
            assert!((value - 0.25).abs() < 1.0e-4, "dc value {value}");
        }
    }

    #[test]
    fn matching_rate_passes_samples_through_unchanged() {
        let input = tone(1_000.0, 16_000, 0.1);
        assert_eq!(resample(&input, 16_000), input);
    }

    #[test]
    fn resampling_is_deterministic() {
        let input = tone(2_000.0, 48_000, 0.25);
        assert_eq!(resample(&input, 48_000), resample(&input, 48_000));
    }

    #[test]
    fn current_contract_is_v2_and_accepted() {
        assert_eq!(FEATURE_CONTRACT_VERSION, "zero-logmel-temporal-moments-v2");
        assert!(check_feature_contract(FEATURE_CONTRACT_VERSION).is_ok());
    }

    #[test]
    fn v1_artifacts_are_rejected_as_legacy() {
        let error = check_feature_contract("zero-logmel-temporal-moments-v1").unwrap_err();
        assert!(matches!(error, FeatureContractError::Legacy(_)));
        assert!(error.to_string().contains("must be retrained"));
    }

    #[test]
    fn unknown_contracts_are_rejected_as_mismatch() {
        let error = check_feature_contract("something-else").unwrap_err();
        assert!(matches!(error, FeatureContractError::Mismatch { .. }));
        assert!(check_feature_contract("").is_err());
    }
}
