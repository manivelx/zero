use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use zero_iree_runtime::PhoenixIreeRuntime;

const ENTRY_POINT: &str = "module.zero_dispatch_fixture";
const INPUT_FEATURE_COUNT: usize = 16;
const CLASS_COUNT: u16 = 9;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_PHOENIX_DISPATCH_SMOKE=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let bytes = fs::read(&args.input)
        .map_err(|error| format!("cannot read input {}: {error}", args.input.display()))?;
    if bytes.len() != INPUT_FEATURE_COUNT * 4 {
        return Err(format!(
            "fixture expects exactly {} little-endian bytes for {INPUT_FEATURE_COUNT} f32 values; found {}",
            INPUT_FEATURE_COUNT * 4,
            bytes.len()
        ));
    }
    let input: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect();
    if input.iter().any(|value| !value.is_finite()) {
        return Err("input contains NaN or infinity".into());
    }
    if args.expected_class_id >= CLASS_COUNT {
        return Err(format!(
            "expected class ID must be in 0..{CLASS_COUNT}, received {}",
            args.expected_class_id
        ));
    }

    let mut runtime = PhoenixIreeRuntime::new();
    let identity = runtime
        .initialize_phoenix()
        .map_err(|error| format!("Phoenix device initialization failed: {error}"))?;
    runtime
        .load_phoenix_dispatch_fixture(
            &args.vmfb.to_string_lossy(),
            ENTRY_POINT,
            INPUT_FEATURE_COUNT,
            CLASS_COUNT,
        )
        .map_err(|error| format!("fixture VMFB load failed: {error}"))?;
    let class_id = runtime
        .run_phoenix_dispatch_fixture(&input)
        .map_err(|error| format!("Phoenix NPU dispatch failed: {error}"))?;

    println!("NPU_VENDOR_ID={:04x}", identity.vendor_id);
    println!("NPU_DEVICE_ID={:04x}", identity.device_id);
    println!("NPU_DEVICE_NODE={}", identity.device_node);
    println!("NPU_CLASS_ID={}", class_id.0);
    println!("EXPECTED_CLASS_ID={}", args.expected_class_id);
    if class_id.0 != args.expected_class_id {
        return Err(format!(
            "golden mismatch: NPU returned {}, expected {}",
            class_id.0, args.expected_class_id
        ));
    }
    println!("GOLDEN_OUTPUT_MATCH=PASS");
    println!("ZERO_PHOENIX_DISPATCH_SMOKE=PASS");
    println!("MODEL_ACCEPTANCE=NOT_CLAIMED");
    Ok(())
}

struct Args {
    vmfb: PathBuf,
    input: PathBuf,
    expected_class_id: u16,
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut vmfb = None;
    let mut input = None;
    let mut expected_class_id = None;

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--input-f32le" => input = Some(PathBuf::from(value)),
            "--expected-class-id" => {
                expected_class_id = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| "--expected-class-id must be a u16".to_string())?,
                )
            }
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    let args = Args {
        vmfb: vmfb.ok_or_else(|| "missing --vmfb".to_string())?,
        input: input.ok_or_else(|| "missing --input-f32le".to_string())?,
        expected_class_id: expected_class_id
            .ok_or_else(|| "missing --expected-class-id".to_string())?,
    };
    if !args.vmfb.is_file() {
        return Err(format!("VMFB does not exist: {}", args.vmfb.display()));
    }
    if !args.input.is_file() {
        return Err(format!(
            "input file does not exist: {}",
            args.input.display()
        ));
    }
    Ok(args)
}
