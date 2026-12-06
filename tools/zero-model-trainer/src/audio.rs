use std::error::Error;

use zero_audio_features::{extract_log_mel, prepare_mono, AudioConfig};

pub const MEL_BANDS: usize = 40;
pub const FEATURE_CHANNELS: usize = MEL_BANDS * 2;
pub const FEATURE_FRAMES: usize = 320;
pub const TEMPORAL_BINS: usize = 8;
pub const INPUTS: usize = FEATURE_CHANNELS * TEMPORAL_BINS;

/// Decode real WAV samples for the Rust preprocessing and training pipeline.
pub fn decode_wav(bytes: &[u8]) -> Result<(u32, u16, Vec<f32>), Box<dyn Error>> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("audio file is not a RIFF/WAVE file".into());
    }
    let mut cursor = 12usize;
    let mut format = None;
    let mut channels = None;
    let mut sample_rate = None;
    let mut bits_per_sample = None;
    let mut audio_data = None;

    while cursor + 8 <= bytes.len() {
        let chunk_id = &bytes[cursor..cursor + 4];
        let chunk_size = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into()?) as usize;
        let start = cursor + 8;
        let end = start
            .checked_add(chunk_size)
            .ok_or("WAV chunk size overflow")?;
        if end > bytes.len() {
            return Err("WAV chunk extends beyond file".into());
        }
        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return Err("WAV fmt chunk is too short".into());
            }
            format = Some(u16::from_le_bytes(bytes[start..start + 2].try_into()?));
            channels = Some(u16::from_le_bytes(bytes[start + 2..start + 4].try_into()?));
            sample_rate = Some(u32::from_le_bytes(bytes[start + 4..start + 8].try_into()?));
            bits_per_sample = Some(u16::from_le_bytes(
                bytes[start + 14..start + 16].try_into()?,
            ));
        } else if chunk_id == b"data" && audio_data.is_none() {
            audio_data = Some(bytes[start..end].to_vec());
        }
        cursor = end + (chunk_size & 1);
    }

    let format = format.ok_or("WAV fmt chunk is missing")?;
    let channels = channels.ok_or("WAV channel count is missing")?;
    let sample_rate = sample_rate.ok_or("WAV sample rate is missing")?;
    let bits = bits_per_sample.ok_or("WAV bit depth is missing")?;
    let data = audio_data.ok_or("WAV data chunk is missing")?;
    if !(1..=8).contains(&channels) || sample_rate == 0 {
        return Err("WAV channel count or sample rate is invalid".into());
    }

    let bytes_per_sample = (bits / 8) as usize;
    if bytes_per_sample == 0 || data.len() % bytes_per_sample != 0 {
        return Err("WAV data is not aligned to its sample width".into());
    }
    let samples: Vec<f32> = match (format, bits) {
        (1, 16) => data
            .chunks_exact(2)
            .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0)
            .collect(),
        (1, 24) => data
            .chunks_exact(3)
            .map(|chunk| {
                let raw = (chunk[0] as i32) | ((chunk[1] as i32) << 8) | ((chunk[2] as i32) << 16);
                let signed = if raw & 0x0080_0000 != 0 {
                    raw | !0x00ff_ffff
                } else {
                    raw
                };
                signed as f32 / 8_388_608.0
            })
            .collect(),
        (1, 32) => data
            .chunks_exact(4)
            .map(|chunk| {
                i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as f32
                    / 2_147_483_648.0
            })
            .collect(),
        (3, 32) => data
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect(),
        _ => {
            return Err(format!(
                "unsupported WAV encoding: format={format}, bits_per_sample={bits}"
            )
            .into())
        }
    };
    if samples.is_empty() || samples.len() % channels as usize != 0 {
        return Err("WAV contains no complete interleaved audio frames".into());
    }
    if samples.iter().any(|sample| !sample.is_finite()) {
        return Err("WAV contains NaN or infinite samples".into());
    }
    Ok((sample_rate, channels, samples))
}

pub fn extract_fixed_features(bytes: &[u8]) -> Result<Vec<f32>, Box<dyn Error>> {
    let (sample_rate, channels, waveform) = decode_wav(bytes)?;
    extract_fixed_features_from_samples(&waveform, sample_rate, channels)
}

/// Convert live f32 capture to the same PCM16 precision used by the local WAV
/// collector, then run the exact shared training/inference frontend.
pub fn extract_fixed_features_from_capture(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<Vec<f32>, Box<dyn Error>> {
    if samples.iter().any(|sample| !sample.is_finite()) {
        return Err("live audio contains NaN or infinity".into());
    }
    let pcm16_samples: Vec<f32> = samples
        .iter()
        .map(|sample| {
            let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            pcm as f32 / 32768.0
        })
        .collect();
    extract_fixed_features_from_samples(&pcm16_samples, sample_rate, channels)
}

fn extract_fixed_features_from_samples(
    waveform: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<Vec<f32>, Box<dyn Error>> {
    let config = AudioConfig::default();
    let mono = prepare_mono(waveform, sample_rate, channels, &config)?;
    let tensor = extract_log_mel(&mono, &config)?;
    if tensor.frames > FEATURE_FRAMES {
        return Err(format!(
            "audio has {} feature frames; fixed model accepts at most {} (audio is rejected, not truncated)",
            tensor.frames, FEATURE_FRAMES
        )
        .into());
    }
    let features = tensor.pool_mean_std_to_bins(TEMPORAL_BINS)?;
    if features.len() != INPUTS || features.iter().any(|value| !value.is_finite()) {
        return Err("audio produced an invalid fixed-shape feature vector".into());
    }
    Ok(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm16_wav(samples: &[i16]) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let mut bytes = Vec::with_capacity(44 + data_bytes as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&16_000_u32.to_le_bytes());
        bytes.extend_from_slice(&32_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_bytes.to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn fixed_audio_frontend_returns_the_model_feature_shape() {
        let wav = pcm16_wav(&vec![0_i16; 4_000]);
        let features = extract_fixed_features(&wav).unwrap();
        assert_eq!(features.len(), INPUTS);
        assert!(features.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn three_second_voice_window_fits_but_longer_utterances_are_rejected() {
        let three_seconds = pcm16_wav(&vec![0_i16; 48_000]);
        assert_eq!(
            extract_fixed_features(&three_seconds).unwrap().len(),
            INPUTS
        );

        let four_seconds = pcm16_wav(&vec![0_i16; 64_000]);
        assert!(extract_fixed_features(&four_seconds).is_err());
    }

    #[test]
    fn live_capture_and_pcm16_wav_share_identical_feature_vectors() {
        let samples: Vec<i16> = (0..4_000)
            .map(|index| ((index * 37 % 30_000) as i16) - 15_000)
            .collect();
        let wav = pcm16_wav(&samples);
        let (sample_rate, channels, decoded) = decode_wav(&wav).unwrap();
        let file_features = extract_fixed_features(&wav).unwrap();
        let live_features =
            extract_fixed_features_from_capture(&decoded, sample_rate, channels).unwrap();
        assert_eq!(file_features, live_features);
    }

    #[test]
    fn decoder_rejects_non_wav_bytes() {
        assert!(decode_wav(b"not a wav").is_err());
    }
}
