use std::env;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;
use std::process::ExitCode;

use zero_iree_runtime::PhoenixIreeRuntime;
use zero_model_trainer::integrity::sha256_hex;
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
    // Live mode supplies hashes from the assistant's in-process evidence check.
    // Re-open each already-pinned parent descriptor once, verify that exact inode
    // here, then hand IREE a path to this worker's own retained descriptor.
    let (vmfb_file, vmfb_path, normalization_file, normalization_path) =
        match (&args.vmfb_sha256, &args.normalization_sha256) {
            (Some(vmfb_hash), Some(normalization_hash)) => {
                let (vmfb_file, vmfb_path) = pin_verified_artifact(&args.vmfb, vmfb_hash, "VMFB")?;
                let (normalization_file, normalization_path) = pin_verified_artifact(
                    &args.normalization,
                    normalization_hash,
                    "normalization",
                )?;
                (
                    Some(vmfb_file),
                    vmfb_path,
                    Some(normalization_file),
                    normalization_path,
                )
            }
            (None, None) => (None, args.vmfb.clone(), None, args.normalization.clone()),
            _ => return Err("both expected artifact hashes must be supplied together".into()),
        };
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
        vmfb_path
            .to_str()
            .ok_or_else(|| "VMFB path is not valid UTF-8".to_owned())?,
        &contract,
        &normalization_path,
    )
    .map_err(|error| format!("Phoenix NPU model initialization failed: {error}"))?;
    println!("ZERO_NPU_WORKER=READY");
    println!("NPU_TARGET=Phoenix_XDNA1");
    let result = serve_worker(
        &args.socket,
        backend,
        args.input_features as usize,
        args.class_count,
    );
    // Keep pinned descriptors alive while the runtime is serving requests.
    drop((vmfb_file, normalization_file));
    result
}

fn pin_verified_artifact(
    path: &std::path::Path,
    expected_sha256: &str,
    what: &str,
) -> Result<(File, PathBuf), String> {
    let mut file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|error| format!("cannot open verified {what} descriptor: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("cannot inspect verified {what}: {error}"))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 512 * 1024 * 1024 {
        return Err(format!(
            "verified {what} descriptor is not a regular bounded file"
        ));
    }
    let mut reader = file
        .try_clone()
        .map_err(|error| format!("cannot clone verified {what}: {error}"))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read verified {what}: {error}"))?;
    if bytes.len() as u64 != metadata.len() || sha256_hex(&bytes) != expected_sha256 {
        return Err(format!(
            "{what} changed after assistant evidence verification"
        ));
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|error| format!("cannot rewind verified {what}: {error}"))?;
    let worker_path = PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        file.as_raw_fd()
    ));
    Ok((file, worker_path))
}

struct Args {
    socket: PathBuf,
    vmfb: PathBuf,
    normalization: PathBuf,
    entry_point: String,
    input_features: u32,
    class_count: u16,
    vmfb_sha256: Option<String>,
    normalization_sha256: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut socket = None;
    let mut vmfb = None;
    let mut normalization = None;
    let mut entry_point = None;
    let mut input_features = None;
    let mut class_count = None;
    let mut vmfb_sha256 = None;
    let mut normalization_sha256 = None;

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
            "--vmfb-sha256" => vmfb_sha256 = Some(value),
            "--normalization-sha256" => normalization_sha256 = Some(value),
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
        vmfb_sha256,
        normalization_sha256,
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
