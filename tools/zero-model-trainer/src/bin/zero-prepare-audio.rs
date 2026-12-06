use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use zero_audio_features::FEATURE_CONTRACT_VERSION;
use zero_model_trainer::audio::{
    extract_fixed_features, FEATURE_CHANNELS, INPUTS, MEL_BANDS, TEMPORAL_BINS,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_AUDIO_PREPARE=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mut input = None;
    let mut output = None;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--input-wav" => input = Some(PathBuf::from(value)),
            "--output-f32le" => output = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    let input = input.ok_or_else(|| "missing --input-wav".to_string())?;
    let output = output.ok_or_else(|| "missing --output-f32le".to_string())?;
    if !input.is_file() {
        return Err(format!("input WAV does not exist: {}", input.display()));
    }

    let bytes = fs::read(&input).map_err(|error| format!("cannot read WAV: {error}"))?;
    let features = extract_fixed_features(&bytes).map_err(|error| error.to_string())?;
    if features.len() != INPUTS {
        return Err(format!(
            "expected {INPUTS} features, produced {}",
            features.len()
        ));
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create output directory: {error}"))?;
    }
    let mut file = fs::File::create(&output)
        .map_err(|error| format!("cannot create feature output: {error}"))?;
    for value in &features {
        file.write_all(&value.to_le_bytes())
            .map_err(|error| format!("cannot write feature output: {error}"))?;
    }
    file.sync_all()
        .map_err(|error| format!("cannot sync feature output: {error}"))?;

    println!("ZERO_AUDIO_PREPARE=PASS");
    println!("FEATURE_CONTRACT={FEATURE_CONTRACT_VERSION}");
    println!("RAW_MEL_BANDS={MEL_BANDS}");
    println!("FEATURE_SHAPE=[{TEMPORAL_BINS},{FEATURE_CHANNELS}]");
    println!("FEATURE_COUNT={}", features.len());
    println!("FEATURE_FILE={}", output.display());
    println!("FEATURE_NORMALIZATION=NOT_APPLIED");
    println!("NOTE=PhoenixIreeBackend applies the model's training-derived normalization before dispatch");
    Ok(())
}
