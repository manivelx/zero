use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use zero_iree_runtime::PhoenixIreeRuntime;
use zero_model_trainer::npu_ipc::{serve_worker, MAX_FEATURES};
use zero_runtime_contract::{ModelContract, ModelOutput, PhoenixIreeBackend, PHOENIX_TARGET};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_NPU_WORKER=FAIL_CLOSED");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let contract = ModelContract {
        target: PHOENIX_TARGET.to_owned(),
        entry_point: args.entry_point,
        input_feature_count: args.input_features,
        class_count: args.class_count,
        output: ModelOutput::NpuSelectedClassId,
        learned_ops_on_npu: true,
        normalization_on_npu: true,
        confidence_and_rejection_on_npu: true,
        argmax_on_npu: true,
    };
    let backend = PhoenixIreeBackend::initialize_with_normalization(
        PhoenixIreeRuntime::new(),
        args.vmfb
            .to_str()
            .ok_or_else(|| "VMFB path is not valid UTF-8".to_owned())?,
        &contract,
        &args.normalization,
    )
    .map_err(|error| format!("Phoenix NPU model initialization failed: {error}"))?;
    println!("ZERO_NPU_WORKER=READY");
    println!("NPU_TARGET=Phoenix_XDNA1");
    serve_worker(
        &args.socket,
        backend,
        args.input_features as usize,
        args.class_count,
    )
}

struct Args {
    socket: PathBuf,
    vmfb: PathBuf,
    normalization: PathBuf,
    entry_point: String,
    input_features: u32,
    class_count: u16,
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut socket = None;
    let mut vmfb = None;
    let mut normalization = None;
    let mut entry_point = None;
    let mut input_features = None;
    let mut class_count = None;

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--socket" => socket = Some(PathBuf::from(value)),
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--normalization" => normalization = Some(PathBuf::from(value)),
            "--entry-point" => entry_point = Some(value),
            "--input-features" => {
                input_features = Some(value.parse::<u32>().map_err(|e| e.to_string())?)
            }
            "--class-count" => class_count = Some(value.parse::<u16>().map_err(|e| e.to_string())?),
            _ => return Err(format!("unknown worker argument: {flag}")),
        }
    }

    let args = Args {
        socket: socket.ok_or_else(|| "missing --socket".to_owned())?,
        vmfb: vmfb.ok_or_else(|| "missing --vmfb".to_owned())?,
        normalization: normalization.ok_or_else(|| "missing --normalization".to_owned())?,
        entry_point: entry_point.ok_or_else(|| "missing --entry-point".to_owned())?,
        input_features: input_features.ok_or_else(|| "missing --input-features".to_owned())?,
        class_count: class_count.ok_or_else(|| "missing --class-count".to_owned())?,
    };
    if !args.vmfb.is_file()
        || !args.normalization.is_file()
        || args.input_features == 0
        || args.input_features as usize > MAX_FEATURES
        || args.class_count == 0
    {
        return Err("worker model inputs or dimensions are invalid".into());
    }
    Ok(args)
}
