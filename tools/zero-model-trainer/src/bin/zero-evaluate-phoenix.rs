use std::collections::{HashMap, HashSet};
use std::env;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use zero_iree_runtime::PhoenixIreeRuntime;
use zero_model_trainer::audio::{extract_fixed_features, INPUTS};
use zero_model_trainer::evaluation::{self, AcceptancePolicy, PredictionRow};
use zero_model_trainer::integrity::sha256_hex;
use zero_npu_contract::NpuModelRunner;
use zero_runtime_contract::{ModelContract, ModelOutput, PhoenixIreeBackend, PHOENIX_TARGET};

const LABELS: [&str; 9] = [
    "unknown",
    "show_time",
    "media_play_pause",
    "volume_up",
    "volume_down",
    "open_terminal",
    "lock_screen",
    "shutdown",
    "restart",
];
const ENTRY_POINT: &str = "module.zero_command_classifier";
const INPUT_FEATURES: u32 = INPUTS as u32;

struct Args {
    vmfb: PathBuf,
    normalization: PathBuf,
    integrity: PathBuf,
    integrity_sha256: String,
    dataset_root: PathBuf,
    manifest: PathBuf,
    output: PathBuf,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_PHOENIX_BATCH_EVAL=FAIL_CLOSED");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let root = fs::canonicalize(&args.dataset_root)
        .map_err(|error| format!("cannot resolve dataset root: {error}"))?;
    let manifest = fs::read_to_string(&args.manifest)
        .map_err(|error| format!("cannot read manifest: {error}"))?;
    let integrity_bytes = fs::read(&args.integrity)
        .map_err(|error| format!("cannot read integrity manifest: {error}"))?;
    let integrity_sha256 = sha256_hex(&integrity_bytes);
    if integrity_sha256 != args.integrity_sha256 {
        return Err("training integrity manifest SHA-256 does not match trainer output".into());
    }
    let integrity = parse_integrity_manifest(
        std::str::from_utf8(&integrity_bytes)
            .map_err(|error| format!("integrity manifest is not UTF-8: {error}"))?,
    )?;
    for required in [
        "model",
        "normalization",
        "mlir",
        "metrics",
        "dataset_manifest",
    ] {
        if !integrity.contains_key(required) {
            return Err(format!("training integrity manifest is missing {required}"));
        }
    }
    let normalization_sha256 = sha256_hex(
        &fs::read(&args.normalization)
            .map_err(|error| format!("cannot hash normalization artifact: {error}"))?,
    );
    if integrity.get("normalization") != Some(&normalization_sha256) {
        return Err("normalization artifact does not match the training integrity manifest".into());
    }
    let manifest_sha256 = sha256_hex(
        &fs::read(&args.manifest)
            .map_err(|error| format!("cannot hash dataset manifest: {error}"))?,
    );
    if integrity.get("dataset_manifest") != Some(&manifest_sha256) {
        return Err("dataset manifest does not match the training integrity manifest".into());
    }
    let mut lines = manifest.lines();
    let expected_header = "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope";
    if lines.next() != Some(expected_header) {
        return Err("manifest header does not match the ten-column schema".into());
    }

    let contract = ModelContract {
        target: PHOENIX_TARGET.to_owned(),
        entry_point: ENTRY_POINT.to_owned(),
        input_feature_count: INPUT_FEATURES,
        class_count: LABELS.len() as u16,
        output: ModelOutput::NpuSelectedClassId,
        learned_ops_on_npu: true,
        normalization_on_npu: true,
        confidence_and_rejection_on_npu: true,
        argmax_on_npu: true,
    };
    let mut backend = PhoenixIreeBackend::initialize_with_normalization(
        PhoenixIreeRuntime::new(),
        args.vmfb
            .to_str()
            .ok_or_else(|| "VMFB path is not valid UTF-8".to_owned())?,
        &contract,
        &args.normalization,
    )
    .map_err(|error| format!("Phoenix model initialization failed: {error}"))?;

    let mut sample_ids = HashSet::new();
    let mut confusion = vec![vec![0usize; LABELS.len()]; LABELS.len()];
    let mut total = 0usize;
    let mut correct = 0usize;
    let mut unknown_total = 0usize;
    let mut unknown_false_accepts = 0usize;
    let mut known_total = 0usize;
    let mut known_false_rejects = 0usize;
    let mut prediction_rows = Vec::new();
    let mut test_audio_hashes = Vec::new();
    let mut latencies_ms = Vec::new();

    for (line_index, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10 {
            return Err(format!(
                "manifest line {} does not have ten fields",
                line_index + 2
            ));
        }
        let sample_id = fields[0];
        let split = fields[3];
        let label = fields[4];
        let audio_path = fields[6];
        if split != "test" {
            continue;
        }
        if !sample_ids.insert(sample_id.to_owned()) {
            return Err(format!("duplicate test sample ID: {sample_id}"));
        }
        let expected = LABELS
            .iter()
            .position(|candidate| *candidate == label)
            .ok_or_else(|| format!("unknown test label {label}"))?;
        let relative = PathBuf::from(audio_path);
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    std::path::Component::ParentDir | std::path::Component::RootDir
                )
            })
        {
            return Err(format!("unsafe test audio path: {audio_path}"));
        }
        let canonical = fs::canonicalize(root.join(relative))
            .map_err(|error| format!("missing test audio for {sample_id}: {error}"))?;
        if !canonical.starts_with(&root) || !canonical.is_file() {
            return Err(format!("test audio escapes dataset root: {sample_id}"));
        }
        let audio = fs::read(&canonical)
            .map_err(|error| format!("cannot read test audio {sample_id}: {error}"))?;
        let audio_sha256 = sha256_hex(&audio);
        let integrity_key = format!("sample:{sample_id}");
        if integrity.get(&integrity_key) != Some(&audio_sha256) {
            return Err(format!("test audio hash mismatch for {sample_id}"));
        }
        test_audio_hashes.push((sample_id.to_owned(), audio_sha256));
        let features = extract_fixed_features(&audio)
            .map_err(|error| format!("feature extraction failed for {sample_id}: {error}"))?;
        let started = Instant::now();
        let class_id = backend
            .run_model(&features)
            .map_err(|error| format!("Phoenix inference failed for {sample_id}: {error}"))?;
        latencies_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        let predicted = class_id.0 as usize;
        if predicted >= LABELS.len() {
            return Err(format!("NPU returned out-of-range class ID {}", class_id.0));
        }

        confusion[expected][predicted] += 1;
        total += 1;
        if expected == predicted {
            correct += 1;
        }
        if expected == 0 {
            unknown_total += 1;
            if predicted != 0 {
                unknown_false_accepts += 1;
            }
        } else {
            known_total += 1;
            if predicted == 0 {
                known_false_rejects += 1;
            }
        }
        prediction_rows.push((sample_id.to_owned(), expected, predicted));
        println!(
            "TEST_SAMPLE={} EXPECTED={} PREDICTED={} MATCH={}",
            sample_id,
            expected,
            predicted,
            expected == predicted
        );
    }

    if total == 0 {
        return Err("test split contains no samples".into());
    }
    if (0..LABELS.len()).any(|class| confusion[class].iter().sum::<usize>() == 0) {
        return Err("test split must contain at least one sample for every class".into());
    }

    if let Some(parent) = args.output.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create report directory: {error}"))?;
    }
    let mut report =
        fs::File::create(&args.output).map_err(|error| format!("cannot create report: {error}"))?;
    writeln!(
        report,
        "sample_id\texpected_class_id\tpredicted_class_id\tmatch"
    )
    .map_err(|error| error.to_string())?;
    for (sample_id, expected, predicted) in &prediction_rows {
        writeln!(
            report,
            "{sample_id}\t{expected}\t{predicted}\t{}",
            expected == predicted
        )
        .map_err(|error| error.to_string())?;
    }
    let accuracy = correct as f64 / total as f64;
    let false_accept_rate = ratio(unknown_false_accepts, unknown_total);
    let false_reject_rate = ratio(known_false_rejects, known_total);
    latencies_ms.sort_by(f64::total_cmp);
    let latency_mean_ms = latencies_ms.iter().sum::<f64>() / latencies_ms.len() as f64;
    let latency_p50_ms = percentile(&latencies_ms, 0.50);
    let latency_p95_ms = percentile(&latencies_ms, 0.95);
    let latency_max_ms = *latencies_ms.last().unwrap_or(&0.0);
    writeln!(report, "# sample_count={total}").map_err(|error| error.to_string())?;
    writeln!(report, "# accuracy={accuracy:.8}").map_err(|error| error.to_string())?;
    writeln!(report, "# false_accept_rate={false_accept_rate:.8}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# false_reject_rate={false_reject_rate:.8}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# dispatch_latency_mean_ms={latency_mean_ms:.3}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# dispatch_latency_p50_ms={latency_p50_ms:.3}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# dispatch_latency_p95_ms={latency_p95_ms:.3}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# dispatch_latency_max_ms={latency_max_ms:.3}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# confusion_matrix_actual_rows_predicted_columns")
        .map_err(|error| error.to_string())?;
    for (class_id, label) in LABELS.iter().enumerate() {
        writeln!(
            report,
            "# {class_id}:{label}\t{}",
            confusion[class_id]
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join("\t")
        )
        .map_err(|error| error.to_string())?;
    }
    writeln!(
        report,
        "# class_metrics=id:label:support:predicted:precision:recall"
    )
    .map_err(|error| error.to_string())?;
    for (class_id, label) in LABELS.iter().enumerate() {
        let true_positive = confusion[class_id][class_id];
        let support = confusion[class_id].iter().sum::<usize>();
        let predicted = confusion.iter().map(|row| row[class_id]).sum::<usize>();
        let precision = ratio(true_positive, predicted);
        let recall = ratio(true_positive, support);
        writeln!(
            report,
            "# class={class_id}:{label}:{support}:{predicted}:{precision:.8}:{recall:.8}"
        )
        .map_err(|error| error.to_string())?;
        println!(
            "NPU_CLASS_METRIC={} PRECISION={precision:.8} RECALL={recall:.8}",
            label
        );
    }
    let vmfb_sha256 =
        sha256_hex(&fs::read(&args.vmfb).map_err(|error| format!("cannot hash VMFB: {error}"))?);
    let normalization_sha256 = sha256_hex(
        &fs::read(&args.normalization)
            .map_err(|error| format!("cannot hash normalization artifact: {error}"))?,
    );
    test_audio_hashes.sort_by(|left, right| left.0.cmp(&right.0));
    let mut test_audio_manifest = String::new();
    for (sample_id, digest) in &test_audio_hashes {
        writeln!(test_audio_manifest, "{sample_id}\t{digest}")
            .map_err(|error| error.to_string())?;
    }
    let test_audio_set_sha256 = sha256_hex(test_audio_manifest.as_bytes());
    writeln!(report, "# integrity_sha256={integrity_sha256}").map_err(|error| error.to_string())?;
    writeln!(report, "# vmfb_sha256={vmfb_sha256}").map_err(|error| error.to_string())?;
    writeln!(report, "# normalization_sha256={normalization_sha256}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# manifest_sha256={manifest_sha256}").map_err(|error| error.to_string())?;
    writeln!(report, "# test_audio_set_sha256={test_audio_set_sha256}")
        .map_err(|error| error.to_string())?;
    writeln!(report, "# test_audio_sample_hashes").map_err(|error| error.to_string())?;
    for (sample_id, digest) in &test_audio_hashes {
        writeln!(report, "# audio={sample_id}:{digest}").map_err(|error| error.to_string())?;
    }
    report.sync_all().map_err(|error| error.to_string())?;

    println!("INTEGRITY_SHA256={integrity_sha256}");
    println!("VMFB_SHA256={vmfb_sha256}");
    println!("NORMALIZATION_SHA256={normalization_sha256}");
    println!("MANIFEST_SHA256={manifest_sha256}");
    println!("TEST_AUDIO_SET_SHA256={test_audio_set_sha256}");
    println!("NPU_TEST_SAMPLE_COUNT={total}");
    println!("NPU_TEST_ACCURACY={accuracy:.8}");
    println!("NPU_FALSE_ACCEPT_RATE={false_accept_rate:.8}");
    println!("NPU_FALSE_REJECT_RATE={false_reject_rate:.8}");
    println!("NPU_DISPATCH_LATENCY_MEAN_MS={latency_mean_ms:.3}");
    println!("NPU_DISPATCH_LATENCY_P50_MS={latency_p50_ms:.3}");
    println!("NPU_DISPATCH_LATENCY_P95_MS={latency_p95_ms:.3}");
    println!("NPU_DISPATCH_LATENCY_MAX_MS={latency_max_ms:.3}");
    // Report what these held-out results would mean under the provisional,
    // unapproved acceptance policy. This is information only: acceptance is
    // never claimed here.
    let acceptance_rows: Vec<PredictionRow> = prediction_rows
        .iter()
        .map(|(sample_id, expected, predicted)| PredictionRow {
            sample_id: sample_id.clone(),
            expected: *expected,
            predicted: *predicted,
        })
        .collect();
    let acceptance = evaluation::evaluate_acceptance(&acceptance_rows, &AcceptancePolicy::CURRENT)
        .map_err(|error| format!("acceptance evaluation failed: {error}"))?;
    print!("{}", acceptance.render());
    println!("ZERO_PHOENIX_BATCH_EVAL=COMPLETE");
    println!("MODEL_ACCEPTANCE=NOT_CLAIMED");
    println!("REPORT={}", args.output.display());
    Ok(())
}

fn percentile(sorted_values: &[f64], quantile: f64) -> f64 {
    if sorted_values.is_empty() {
        return 0.0;
    }
    let index = ((sorted_values.len() as f64 * quantile).ceil() as usize)
        .saturating_sub(1)
        .min(sorted_values.len() - 1);
    sorted_values[index]
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut vmfb = None;
    let mut normalization = None;
    let mut integrity = None;
    let mut integrity_sha256 = None;
    let mut dataset_root = None;
    let mut manifest = None;
    let mut output = None;

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--normalization" => normalization = Some(PathBuf::from(value)),
            "--integrity" => integrity = Some(PathBuf::from(value)),
            "--integrity-sha256" => integrity_sha256 = Some(value),
            "--dataset-root" => dataset_root = Some(PathBuf::from(value)),
            "--manifest" => manifest = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    let args = Args {
        vmfb: vmfb.ok_or_else(|| "missing --vmfb".to_owned())?,
        normalization: normalization.ok_or_else(|| "missing --normalization".to_owned())?,
        integrity: integrity.ok_or_else(|| "missing --integrity".to_owned())?,
        integrity_sha256: integrity_sha256
            .ok_or_else(|| "missing --integrity-sha256".to_owned())?,
        dataset_root: dataset_root.ok_or_else(|| "missing --dataset-root".to_owned())?,
        manifest: manifest.ok_or_else(|| "missing --manifest".to_owned())?,
        output: output.ok_or_else(|| "missing --output".to_owned())?,
    };
    if !args.vmfb.is_file()
        || !args.normalization.is_file()
        || !args.integrity.is_file()
        || !args.dataset_root.is_dir()
        || !args.manifest.is_file()
    {
        return Err("one or more model, integrity or dataset inputs do not exist".into());
    }
    if args.integrity_sha256.len() != 64
        || !args
            .integrity_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("--integrity-sha256 must be 64 lowercase hexadecimal characters".into());
    }
    Ok(args)
}

fn parse_integrity_manifest(content: &str) -> Result<HashMap<String, String>, String> {
    let mut lines = content.lines();
    if lines.next() != Some("artifact_or_sample_id\tsha256") {
        return Err("training integrity manifest has an invalid header".into());
    }
    let mut entries = HashMap::new();
    for (index, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 2
            || fields[0].is_empty()
            || fields[1].len() != 64
            || !fields[1]
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(format!("invalid integrity manifest row {}", index + 2));
        }
        if entries
            .insert(fields[0].to_owned(), fields[1].to_owned())
            .is_some()
        {
            return Err(format!("duplicate integrity entry {}", fields[0]));
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::parse_integrity_manifest;

    #[test]
    fn parses_training_integrity_manifest() {
        let content = format!(
            "artifact_or_sample_id\tsha256\nnormalization\t{}\nsample:test-1\t{}\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        let entries = parse_integrity_manifest(&content).unwrap();
        assert_eq!(entries.get("normalization"), Some(&"a".repeat(64)));
        assert_eq!(entries.get("sample:test-1"), Some(&"b".repeat(64)));
    }

    #[test]
    fn rejects_duplicate_or_malformed_integrity_entries() {
        let duplicate = format!(
            "artifact_or_sample_id\tsha256\nnormalization\t{}\nnormalization\t{}\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert!(parse_integrity_manifest(&duplicate).is_err());

        let malformed = "artifact_or_sample_id\tsha256\nnormalization\txyz\n";
        assert!(parse_integrity_manifest(malformed).is_err());
    }
}
