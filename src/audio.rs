//! Microphone capture and playback through the PipeWire tools, plus WAV reading.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;

use crate::engine::SAMPLE_RATE;

/// Longest single recording.
pub const MAX_SECONDS: usize = 60;

pub struct Recorder {
    child: Child,
    reader: Option<JoinHandle<Vec<u8>>>,
}

impl Recorder {
    /// Records the default source, so switching devices needs no setting.
    pub fn start() -> Result<Self, String> {
        let mut child = Command::new("pw-cat")
            .args([
                "--record",
                "--raw",
                "--rate",
                "16000",
                "--channels",
                "1",
                "--format",
                "f32",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start pw-cat: {e}"))?;
        let stdout = child.stdout.take().ok_or("pw-cat has no output")?;
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout
                .take((MAX_SECONDS * SAMPLE_RATE * 4) as u64)
                .read_to_end(&mut bytes);
            bytes
        });
        Ok(Self {
            child,
            reader: Some(reader),
        })
    }

    fn end(&mut self) -> Vec<u8> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.reader
            .take()
            .and_then(|r| r.join().ok())
            .unwrap_or_default()
    }

    pub fn finish(mut self) -> Vec<f32> {
        self.end()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.end();
    }
}

pub fn play(path: &Path) {
    let child = Command::new("pw-play")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

/// Band-limited resampling (windowed sinc).
fn resample(input: &[f32], from: u32) -> Vec<f32> {
    let ratio = f64::from(from) / SAMPLE_RATE as f64;
    if (ratio - 1.0).abs() < f64::EPSILON {
        return input.to_vec();
    }
    let cutoff = (1.0 / ratio).min(1.0);
    let radius = 16.0 / cutoff;
    let length = (input.len() as f64 / ratio) as usize;
    (0..length)
        .map(|i| {
            let centre = i as f64 * ratio;
            let first = (centre - radius).ceil().max(0.0) as usize;
            let last = ((centre + radius) as usize).min(input.len().saturating_sub(1));
            let (mut sum, mut weight) = (0.0, 0.0);
            for (n, sample) in input.iter().enumerate().take(last + 1).skip(first) {
                let x = n as f64 - centre;
                let pix = std::f64::consts::PI * x * cutoff;
                let sinc = if pix == 0.0 { 1.0 } else { pix.sin() / pix };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * x / radius).cos();
                sum += f64::from(*sample) * sinc * window;
                weight += sinc * window;
            }
            (sum / weight) as f32
        })
        .collect()
}

/// Reads a 16-bit or 32-bit float WAV as 16 kHz mono.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_wav(&bytes).ok_or_else(|| format!("{}: not a supported WAV file", path.display()))
}

fn parse_wav(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let u16_at = |b: &[u8], i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let (mut at, mut format, mut data) = (12, None, None);
    while at + 8 <= bytes.len() {
        let size = u32_at(bytes, at + 4)? as usize;
        let body = bytes.get(at + 8..(at + 8).checked_add(size)?)?;
        match &bytes[at..at + 4] {
            b"fmt " => {
                format = Some((
                    u16_at(body, 0)?,
                    u16_at(body, 2)?,
                    u32_at(body, 4)?,
                    u16_at(body, 14)?,
                ));
            }
            b"data" => data = Some(body),
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    let (kind, channels, rate, bits) = format?;
    let samples: Vec<f32> = match (kind, bits) {
        (1, 16) => data?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect(),
        (3, 32) => data?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
        _ => return None,
    };
    if channels == 0 || rate == 0 {
        return None;
    }
    let mono: Vec<f32> = samples
        .chunks_exact(channels.into())
        .map(|frame| frame.iter().sum::<f32>() / f32::from(channels))
        .collect();
    Some(resample(&mono, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_length_and_level() {
        let out = resample(&vec![0.25; 4800], 48_000);
        assert_eq!(out.len(), 1600);
        assert!(out.iter().all(|s| (s - 0.25).abs() < 1e-3));
    }
}
