//! Fixed audio feature recipes. These are signal processing only: nothing here is
//! learned, so every recipe feeds the same single NPU matmul.

use zero_audio_features::{extract_log_mel, prepare_mono, AudioConfig, FeatureTensor};

/// Frames quieter than the loudest one by more than this are trimmed (nepers).
const TRIM: f32 = 5.0;

#[derive(Debug, Clone, Copy)]
pub struct Recipe {
    pub name: &'static str,
    trim: bool,
    /// Subtract each coefficient's mean over the utterance (mic and room colour).
    level: bool,
    /// Average this many neighbouring mel bands together.
    merge: usize,
    /// Keep this many DCT coefficients instead of mel bands.
    cepstra: Option<usize>,
    bins: usize,
    spread: bool,
}

const fn recipe(
    name: &'static str,
    level: bool,
    merge: usize,
    cepstra: Option<usize>,
    bins: usize,
    spread: bool,
) -> Recipe {
    Recipe {
        name,
        trim: true,
        level,
        merge,
        cepstra,
        bins,
        spread,
    }
}

/// The first entry is what version 1 used.
pub const RECIPES: [Recipe; 8] = [
    Recipe {
        name: "v1",
        trim: false,
        level: false,
        merge: 1,
        cepstra: None,
        bins: 3,
        spread: true,
    },
    recipe("mel40x3-level", true, 1, None, 3, true),
    recipe("mel20x6", false, 2, None, 6, true),
    recipe("mel20x6-level", true, 2, None, 6, true),
    recipe("mel40x6", false, 1, None, 6, false),
    recipe("mel40x6-level", true, 1, None, 6, false),
    recipe("dct13x9-level", true, 1, Some(13), 9, true),
    recipe("dct12x20-level", true, 1, Some(12), 20, false),
];

pub fn by_name(name: &str) -> Option<Recipe> {
    RECIPES.into_iter().find(|r| r.name == name)
}

pub fn log_mel(samples: &[f32], rate: u32, channels: u16) -> Result<FeatureTensor, String> {
    let config = AudioConfig::default();
    let mono = prepare_mono(samples, rate, channels, &config).map_err(|e| format!("{e:?}"))?;
    extract_log_mel(&mono, &config).map_err(|e| format!("{e:?}"))
}

/// The original clip plus faster, slower and noisier copies, for training only.
pub fn augmented(samples: &[f32], seed: u64) -> Vec<Vec<f32>> {
    let speed = |factor: f64| -> Vec<f32> {
        let length = (samples.len() as f64 / factor) as usize;
        (0..length)
            .map(|i| {
                let at = i as f64 * factor;
                let low = (at as usize).min(samples.len() - 1);
                let high = (low + 1).min(samples.len() - 1);
                let part = (at - low as f64) as f32;
                samples[low] * (1.0 - part) + samples[high] * part
            })
            .collect()
    };
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    let mut state = seed | 1;
    let noisy = samples
        .iter()
        .map(|s| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let unit = (state >> 40) as f32 / (1_u64 << 23) as f32 - 1.0;
            s + unit * rms * 0.1
        })
        .collect();
    if samples.is_empty() {
        return vec![Vec::new()];
    }
    vec![samples.to_vec(), speed(0.9), speed(1.1), noisy]
}

impl Recipe {
    pub fn apply(&self, mel: &FeatureTensor) -> Result<Vec<f32>, String> {
        let bands = mel.bands;
        let mut frames: Vec<&[f32]> = mel.values.chunks(bands.max(1)).collect();
        if self.trim {
            let energy: Vec<f32> = frames
                .iter()
                .map(|f| f.iter().sum::<f32>() / bands as f32)
                .collect();
            let top = energy.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let loud = |e: &f32| *e > top - TRIM;
            if let (Some(first), Some(last)) =
                (energy.iter().position(loud), energy.iter().rposition(loud))
            {
                frames = frames[first..=last].to_vec();
            }
        }
        let width = self.cepstra.unwrap_or(bands / self.merge);
        let mut values = Vec::with_capacity(frames.len() * width);
        for frame in &frames {
            if self.cepstra.is_some() {
                for k in 0..width {
                    let sum: f32 = frame
                        .iter()
                        .enumerate()
                        .map(|(n, v)| {
                            let angle = std::f32::consts::PI * k as f32 * (n as f32 + 0.5);
                            v * (angle / bands as f32).cos()
                        })
                        .sum();
                    values.push(sum / (bands as f32).sqrt());
                }
            } else {
                values.extend(
                    frame
                        .chunks(self.merge)
                        .take(width)
                        .map(|c| c.iter().sum::<f32>() / c.len() as f32),
                );
            }
        }
        if self.level && !frames.is_empty() {
            for k in 0..width {
                let mean = values.iter().skip(k).step_by(width).sum::<f32>() / frames.len() as f32;
                values
                    .iter_mut()
                    .skip(k)
                    .step_by(width)
                    .for_each(|v| *v -= mean);
            }
        }
        let pooled = FeatureTensor {
            frames: frames.len(),
            bands: width,
            values,
        }
        .pool_mean_std_to_bins(self.bins)
        .map_err(|e| format!("{e:?}"))?;
        if self.spread {
            return Ok(pooled);
        }
        // Means only: each bin is `width` means followed by `width` deviations.
        Ok(pooled
            .chunks(width * 2)
            .flat_map(|bin| bin[..width].iter().copied())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recipe_fits_the_matmul() {
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.07).sin() * 0.3).collect();
        for copy in augmented(&tone, 7) {
            let mel = log_mel(&copy, 48_000, 1).unwrap();
            for r in RECIPES {
                let out = r.apply(&mel).unwrap();
                assert!(out.len() <= crate::model::MAX_FEATURES, "{}", r.name);
                assert!(out.iter().all(|v| v.is_finite()), "{}", r.name);
            }
        }
    }
}
