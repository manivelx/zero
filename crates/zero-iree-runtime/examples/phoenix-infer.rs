use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use zero_iree_runtime::PhoenixIreeRuntime;
use zero_npu_contract::NpuModelRunner;
use zero_runtime_contract::{ModelContract, ModelOutput, PhoenixIreeBackend, PHOENIX_TARGET};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_PHOENIX_INFER=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let vmfb = args.vmfb.to_string_lossy();
    let bytes = fs::read(&args.input)
        .map_err(|error| format!("cannot read input {}: {error}", args.input.display()))?;
    let expected_bytes = args
        .feature_count
        .checked_mul(std::mem::size_of::<f32>())
        .ok_or_else(|| "feature count overflows input byte length".to_string())?;
    if bytes.len() != expected_bytes {
        return Err(format!(
            "input must contain exactly {expected_bytes} little-endian bytes for {} features; found {}",
            args.feature_count,
            bytes.len()
        ));
    }

    let input = bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect::<Vec<_>>();
    if input.iter().any(|value| !value.is_finite()) {
        return Err("input contains NaN or infinity".into());
    }

    let contract = ModelContract {
        target: PHOENIX_TARGET.into(),
        entry_point: args.entry_point,
        input_feature_count: u32::try_from(args.feature_count)
            .map_err(|_| "feature count exceeds u32".to_string())?,
        class_count: args.class_count,
        output: ModelOutput::NpuSelectedClassId,
        learned_ops_on_npu: true,
        normalization_on_npu: true,
        confidence_and_rejection_on_npu: true,
        argmax_on_npu: true,
    };

    let mut backend = PhoenixIreeBackend::initialize_with_normalization(
        PhoenixIreeRuntime::new(),
        &vmfb,
        &contract,
        Path::new(&args.normalization),
    )
    .map_err(|error| format!("Phoenix IREE initialization failed: {error}"))?;

    // The backend exposes only the NPU-produced final class ID. It has no
    // host-side logits, confidence threshold, rejection, or argmax path.
    let class_id = backend
        .run_model(&input)
        .map_err(|error| format!("Phoenix NPU inference failed: {error}"))?;

    println!("ZERO_PHOENIX_INFER=PASS");
    println!("NPU_TARGET={PHOENIX_TARGET}");
    println!("NPU_CLASS_ID={}", class_id.0);
    println!("HOST_NORMALIZATION=DETERMINISTIC_DSP_ONLY");
    println!("HOST_ARGMAX=NOT_PERFORMED");
    Ok(())
}

struct Args {
    vmfb: PathBuf,
    input: PathBuf,
    normalization: PathBuf,
    entry_point: String,
    feature_count: usize,
    class_count: u16,
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut vmfb = None;
    let mut input = None;
    let mut normalization = None;
    let mut entry_point = None;
    let mut feature_count = None;
    let mut class_count = None;

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--input-f32le" => input = Some(PathBuf::from(value)),
            "--normalization" => normalization = Some(PathBuf::from(value)),
            "--entry-point" => entry_point = Some(value),
            "--feature-count" => {
                feature_count = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--feature-count must be a positive integer".to_string())?,
                )
            }
            "--class-count" => {
                class_count = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| "--class-count must be an integer in 2..=65535".to_string())?,
                )
            }
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    let args = Args {
        vmfb: vmfb.ok_or_else(|| "missing --vmfb".to_string())?,
        input: input.ok_or_else(|| "missing --input-f32le".to_string())?,
        normalization: normalization.ok_or_else(|| "missing --normalization".to_string())?,
        entry_point: entry_point.ok_or_else(|| "missing --entry-point".to_string())?,
        feature_count: feature_count.ok_or_else(|| "missing --feature-count".to_string())?,
        class_count: class_count.ok_or_else(|| "missing --class-count".to_string())?,
    };
    if args.feature_count == 0 || args.class_count < 2 {
        return Err("--feature-count must be positive and --class-count must be at least 2".into());
    }
    if !args.vmfb.is_file() {
        return Err(format!("VMFB does not exist: {}", args.vmfb.display()));
    }
    if !args.input.is_file() {
        return Err(format!(
            "input file does not exist: {}",
            args.input.display()
        ));
    }
    if !args.normalization.is_file() {
        return Err(format!(
            "normalization file does not exist: {}",
            args.normalization.display()
        ));
    }
    Ok(args)
}
