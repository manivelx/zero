//! A one-layer command classifier shaped as a single 256x256x256 matmul.
//!
//! `scores = [features, 1, 1, 0...] x W`. Feature normalisation and the bias are
//! folded into `W`, so all learned arithmetic happens inside the NPU matmul.
//! The CPU only picks the largest score and applies the confidence threshold.

use zero_audio_features::{extract_log_mel, prepare_mono, AudioConfig};

pub const SIDE: usize = 256;
const BINS: usize = 3;
const FEATURES: usize = 240;
const STEPS: usize = 600;
const RATE: f64 = 0.05;
const DECAY: f64 = 0.05;

pub fn features(samples: &[f32], rate: u32, channels: u16) -> Result<Vec<f32>, String> {
    let config = AudioConfig::default();
    let mono = prepare_mono(samples, rate, channels, &config).map_err(|e| format!("{e:?}"))?;
    let out = extract_log_mel(&mono, &config)
        .and_then(|tensor| tensor.pool_mean_std_to_bins(BINS))
        .map_err(|e| format!("{e:?}"))?;
    if out.len() != FEATURES {
        return Err(format!("expected {FEATURES} features, got {}", out.len()));
    }
    Ok(out)
}

/// Round to the nearest bfloat16.
pub fn bf16(value: f32) -> u16 {
    let bits = value.to_bits();
    let round = 0x7fff + ((bits >> 16) & 1);
    (bits.wrapping_add(round) >> 16) as u16
}

fn from_bf16(bits: u16) -> f32 {
    f32::from_bits(u32::from(bits) << 16)
}

/// The LHS matrix as raw little-endian bf16: row 0 is the utterance.
pub fn input_bytes(features: &[f32]) -> Vec<u8> {
    let mut matrix = vec![0.0_f32; SIDE * SIDE];
    matrix[..FEATURES].copy_from_slice(features);
    matrix[FEATURES] = 1.0;
    matrix[FEATURES + 1] = 1.0;
    matrix.iter().flat_map(|v| bf16(*v).to_le_bytes()).collect()
}

fn softmax(scores: &[f64]) -> Vec<f64> {
    let top = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exp: Vec<f64> = scores.iter().map(|s| (s - top).exp()).collect();
    let sum: f64 = exp.iter().sum();
    exp.iter().map(|e| e / sum).collect()
}

/// Best class and its probability.
pub fn pick(scores: &[f32]) -> (usize, f64) {
    let p = softmax(&scores.iter().map(|s| f64::from(*s)).collect::<Vec<_>>());
    let mut best = 0;
    for (index, value) in p.iter().enumerate() {
        if *value > p[best] {
            best = index;
        }
    }
    (best, p[best])
}

/// Trains softmax regression and returns the folded `SIDE x SIDE` weight matrix.
pub fn train(data: &[(Vec<f32>, usize)], classes: usize) -> Vec<f32> {
    let n = data.len() as f64;
    let mut mean = vec![0.0_f64; FEATURES];
    let mut scale = vec![0.0_f64; FEATURES];
    for (x, _) in data {
        for (m, v) in mean.iter_mut().zip(x) {
            *m += f64::from(*v) / n;
        }
    }
    for (x, _) in data {
        for ((s, m), v) in scale.iter_mut().zip(&mean).zip(x) {
            *s += (f64::from(*v) - m).powi(2) / n;
        }
    }
    for s in &mut scale {
        *s = s.sqrt().max(1e-2);
    }
    let normalised: Vec<Vec<f64>> = data
        .iter()
        .map(|(x, _)| {
            (0..FEATURES)
                .map(|i| (f64::from(x[i]) - mean[i]) / scale[i])
                .collect()
        })
        .collect();

    // weights[class][feature], with the bias in the last slot.
    let width = FEATURES + 1;
    let mut weights = vec![vec![0.0_f64; width]; classes];
    let mut moment = weights.clone();
    let mut variance = weights.clone();
    for step in 1..=STEPS {
        let mut gradient = vec![vec![0.0_f64; width]; classes];
        for (x, (_, label)) in normalised.iter().zip(data) {
            let scores: Vec<f64> = weights
                .iter()
                .map(|w| w[FEATURES] + x.iter().zip(w).map(|(a, b)| a * b).sum::<f64>())
                .collect();
            for (class, p) in softmax(&scores).iter().enumerate() {
                let error = (p - f64::from(u8::from(class == *label))) / n;
                for (g, v) in gradient[class].iter_mut().zip(x) {
                    *g += error * v;
                }
                gradient[class][FEATURES] += error;
            }
        }
        let (c1, c2) = (
            1.0 - 0.9_f64.powi(step as i32),
            1.0 - 0.999_f64.powi(step as i32),
        );
        for class in 0..classes {
            for i in 0..width {
                let g = gradient[class][i]
                    + if i < FEATURES {
                        DECAY * weights[class][i]
                    } else {
                        0.0
                    };
                moment[class][i] = 0.9 * moment[class][i] + 0.1 * g;
                variance[class][i] = 0.999 * variance[class][i] + 0.001 * g * g;
                weights[class][i] -=
                    RATE * (moment[class][i] / c1) / ((variance[class][i] / c2).sqrt() + 1e-8);
            }
        }
    }

    let mut folded = vec![0.0_f32; SIDE * SIDE];
    for (class, w) in weights.iter().enumerate() {
        let mut bias = w[FEATURES];
        for i in 0..FEATURES {
            folded[i * SIDE + class] = (w[i] / scale[i]) as f32;
            bias -= w[i] * mean[i] / scale[i];
        }
        // Two constant columns: the second carries the bf16 rounding remainder.
        let high = from_bf16(bf16(bias as f32));
        folded[FEATURES * SIDE + class] = high;
        folded[(FEATURES + 1) * SIDE + class] = (bias - f64::from(high)) as f32;
    }
    folded
}

pub fn weight_bytes(weights: &[f32]) -> Vec<u8> {
    weights
        .iter()
        .flat_map(|v| bf16(*v).to_le_bytes())
        .collect()
}

/// CPU copy of the NPU matmul, used only to report accuracy after training and to
/// check the NPU result. It is never used to decide a live command.
pub fn reference(input: &[u8], weights: &[u8], classes: usize) -> Vec<f32> {
    let value = |m: &[u8], i: usize| from_bf16(u16::from_le_bytes([m[2 * i], m[2 * i + 1]]));
    (0..classes)
        .map(|c| {
            (0..SIDE)
                .map(|k| value(input, k) * value(weights, k * SIDE + c))
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bf16_round_trips_and_rounds_to_even() {
        for v in [0.0_f32, 1.0, -2.5, 100.0] {
            assert_eq!(from_bf16(bf16(v)), v);
        }
        assert_eq!(from_bf16(bf16(1.0 + 1.0 / 256.0)), 1.0);
    }

    #[test]
    fn folded_weights_separate_classes_with_offsets() {
        let data: Vec<(Vec<f32>, usize)> = (0..30)
            .map(|i| {
                let class = i % 3;
                let mut x = vec![-9.0_f32; FEATURES];
                x[class] += 2.0 + (i % 5) as f32 * 0.1;
                (x, class)
            })
            .collect();
        let weights = weight_bytes(&train(&data, 3));
        for (x, label) in &data {
            let scores = reference(&input_bytes(x), &weights, 3);
            assert_eq!(pick(&scores).0, *label);
        }
    }
}
