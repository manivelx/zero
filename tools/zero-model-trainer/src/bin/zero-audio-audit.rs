use std::collections::{BTreeMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use zero_model_trainer::audio::decode_wav;

const HEADER: &str = "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope";
const SILENCE_THRESHOLD: f32 = 0.005;
const CLIP_THRESHOLD: f32 = 0.999;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_AUDIO_AUDIT=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        return Err("Usage: cargo run --release --manifest-path tools/zero-model-trainer/Cargo.toml --bin zero-audio-audit -- <dataset-root> <manifest.tsv>\nThis audit is read-only and never opens test-split WAV files.".into());
    }

    let root = fs::canonicalize(&args[1])?;
    let manifest = fs::canonicalize(&args[2])?;
    if !manifest.starts_with(&root) {
        return Err("manifest must be inside the dataset root".into());
    }

    let text = fs::read_to_string(&manifest)?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("manifest header does not match the exact ZERO schema".into());
    }

    let mut seen_ids = HashSet::new();
    let mut split_rows = BTreeMap::<String, usize>::new();
    let mut session_rows = BTreeMap::<(String, String, String), usize>::new();
    let mut failures = 0usize;
    let mut quality_flagged = 0usize;
    let mut resampling_required = 0usize;
    let mut inspected = 0usize;

    println!("ZERO_AUDIO_AUDIT=START");
    println!("READ_ONLY=true");
    println!("TEST_AUDIO=NOT_READ");
    println!("line\tsample_id\tsession_id\tsplit\tlabel\tsample_rate_hz\tchannels\tbits_per_sample\tduration_seconds\trms\tpeak\tdc_offset\tsilence_ratio\tclipped_ratio\tpreprocessing\tstatus");

    for (offset, line) in lines.enumerate() {
        let line_number = offset + 2;
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10 {
            return Err(format!(
                "manifest line {line_number} has {} fields; expected 10",
                fields.len()
            )
            .into());
        }
        let sample_id = fields[0];
        let session_id = fields[2];
        let split = fields[3];
        let label = fields[4];

        if sample_id.is_empty() || session_id.is_empty() || label.is_empty() {
            return Err(
                format!("manifest line {line_number} has an empty required identifier").into(),
            );
        }
        if !seen_ids.insert(sample_id.to_owned()) {
            return Err(format!("duplicate sample_id on manifest line {line_number}").into());
        }
        if !matches!(split, "train" | "validation" | "test") {
            return Err(format!("unknown split on manifest line {line_number}").into());
        }
        *split_rows.entry(split.to_owned()).or_default() += 1;
        *session_rows
            .entry((split.to_owned(), session_id.to_owned(), label.to_owned()))
            .or_default() += 1;

        // Deliberately do not resolve, stat, hash, or open held-out test audio.
        if split == "test" {
            continue;
        }

        let relative = Path::new(fields[6]);
        if relative.is_absolute() {
            failures += 1;
            println!(
                "{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\t0\t0\t0\t0\t0\tNOT_AVAILABLE\tFAIL:absolute_audio_path",
                line_number, sample_id, session_id, split, label
            );
            continue;
        }
        let path = root.join(relative);
        let canonical = match fs::canonicalize(&path) {
            Ok(value) if value.starts_with(&root) => value,
            _ => {
                failures += 1;
                println!(
                    "{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\t0\t0\t0\t0\t0\tNOT_AVAILABLE\tFAIL:missing_or_outside_root",
                    line_number, sample_id, session_id, split, label
                );
                continue;
            }
        };

        let bytes = match fs::read(&canonical) {
            Ok(value) => value,
            Err(_) => {
                failures += 1;
                println!(
                    "{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\t0\t0\t0\t0\t0\tNOT_AVAILABLE\tFAIL:read_error",
                    line_number, sample_id, session_id, split, label
                );
                continue;
            }
        };
        let bits = match wav_bits_per_sample(&bytes) {
            Some(value) => value,
            None => {
                failures += 1;
                println!(
                    "{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\t0\t0\t0\t0\t0\tNOT_AVAILABLE\tFAIL:invalid_fmt_chunk",
                    line_number, sample_id, session_id, split, label
                );
                continue;
            }
        };
        let (sample_rate, channels, samples) = match decode_wav(&bytes) {
            Ok(value) => value,
            Err(_) => {
                failures += 1;
                println!(
                    "{}\t{}\t{}\t{}\t{}\t0\t0\t{}\t0\t0\t0\t0\t0\t0\tNOT_AVAILABLE\tFAIL:unsupported_or_malformed_wav",
                    line_number, sample_id, session_id, split, label, bits
                );
                continue;
            }
        };

        let count = samples.len() as f64;
        let sum = samples.iter().map(|v| *v as f64).sum::<f64>();
        let square_sum = samples
            .iter()
            .map(|v| (*v as f64) * (*v as f64))
            .sum::<f64>();
        let peak = samples.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
        let silent = samples
            .iter()
            .filter(|v| v.abs() < SILENCE_THRESHOLD)
            .count();
        let clipped = samples.iter().filter(|v| v.abs() >= CLIP_THRESHOLD).count();
        let rms = (square_sum / count).sqrt();
        let dc = sum / count;
        let silence_ratio = silent as f64 / count;
        let clipped_ratio = clipped as f64 / count;
        let duration = samples.len() as f64 / channels as f64 / sample_rate as f64;

        let mut flags = Vec::new();
        if duration < 0.25 {
            flags.push("very_short");
        }
        if duration > 3.2 {
            flags.push("long_for_current_frontend");
        }
        if rms < 0.005 {
            flags.push("low_rms");
        }
        if silence_ratio > 0.50 {
            flags.push("mostly_silent");
        }
        if clipped_ratio > 0.001 {
            flags.push("clipping");
        }
        if dc.abs() > 0.05 {
            flags.push("dc_offset");
        }
        let preprocessing = if sample_rate != 16_000 {
            resampling_required += 1;
            "resample_to_16000"
        } else {
            "none"
        };
        if channels > 2 {
            flags.push("multichannel");
        }
        if !flags.is_empty() {
            quality_flagged += 1;
        }
        let status = if flags.is_empty() {
            "OK".to_owned()
        } else {
            flags.join(",")
        };

        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{}\t{}",
            line_number,
            sample_id,
            session_id,
            split,
            label,
            sample_rate,
            channels,
            bits,
            duration,
            rms,
            peak,
            dc,
            silence_ratio,
            clipped_ratio,
            preprocessing,
            status
        );
        inspected += 1;
    }

    println!("SUMMARY");
    println!(
        "TRAIN_ROWS={}",
        split_rows.get("train").copied().unwrap_or(0)
    );
    println!(
        "VALIDATION_ROWS={}",
        split_rows.get("validation").copied().unwrap_or(0)
    );
    println!(
        "TEST_ROWS_MANIFEST_ONLY={}",
        split_rows.get("test").copied().unwrap_or(0)
    );
    println!("NON_TEST_WAVS_INSPECTED={inspected}");
    println!("AUDIO_DECODE_OR_PATH_FAILURES={failures}");
    println!("AUDIO_QUALITY_FLAGGED={quality_flagged}");
    println!("INPUTS_REQUIRING_FRONTEND_RESAMPLING={resampling_required}");
    println!("SESSION_LABEL_COUNTS");
    for ((split, session, label), count) in session_rows {
        println!("{split}\t{session}\t{label}\t{count}");
    }
    println!(
        "ZERO_AUDIO_AUDIT={}",
        if failures == 0 && quality_flagged == 0 {
            "PASS"
        } else {
            "REVIEW_REQUIRED"
        }
    );
    println!("NOTE=48 kHz inputs are supported and resampled to 16 kHz by the shared frontend; preprocessing is reported separately from quality flags.");
    println!("NOTE=Heuristic signal metrics are triage indicators, not proof of correct transcripts or model quality.");
    Ok(())
}

fn wav_bits_per_sample(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut cursor = 12usize;
    while cursor.checked_add(8)? <= bytes.len() {
        let size =
            u32::from_le_bytes(bytes.get(cursor + 4..cursor + 8)?.try_into().ok()?) as usize;
        let start = cursor.checked_add(8)?;
        let end = start.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        if &bytes[cursor..cursor + 4] == b"fmt " && size >= 16 {
            return Some(u16::from_le_bytes(
                bytes.get(start + 14..start + 16)?.try_into().ok()?,
            ));
        }
        cursor = end.checked_add(size & 1)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::wav_bits_per_sample;

    fn pcm16_wav_header() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&36_u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&16_000_u32.to_le_bytes());
        bytes.extend_from_slice(&32_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        bytes
    }

    #[test]
    fn reads_pcm_bit_depth_from_fmt_chunk() {
        assert_eq!(wav_bits_per_sample(&pcm16_wav_header()), Some(16));
    }

    #[test]
    fn rejects_non_wav_and_truncated_headers() {
        assert_eq!(wav_bits_per_sample(b"not a wav"), None);
        assert_eq!(wav_bits_per_sample(b"RIFF\x00\x00\x00\x00WAVE"), None);
    }
}
