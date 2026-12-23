use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use zero_audio_features::{normalize_features, FEATURE_CONTRACT_VERSION};
use zero_model_trainer::audio::{
    extract_fixed_features, FEATURE_CHANNELS, FEATURE_FRAMES, INPUTS, MEL_BANDS, TEMPORAL_BINS,
};
use zero_model_trainer::integrity::sha256_hex;
use zero_model_trainer::logreg;
use zero_model_trainer::stats::{self, SelectionSummary};

/// Model artifact magic. v2 is written under the v2 feature contract; `ZEROZML1`
/// artifacts (v1 extractor) are incompatible and must be retrained.
const MODEL_ARTIFACT_MAGIC: &[u8; 8] = b"ZEROZML2";
/// Normalization artifact magic. v2 embeds the feature-contract identifier;
/// `ZERONRM1` artifacts (v1 extractor) are incompatible and must be retrained.
const NORMALIZATION_ARTIFACT_MAGIC: &[u8; 8] = b"ZERONRM2";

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
const DEFAULT_HIDDEN: usize = 32;
const CLASSES: usize = LABELS.len();
const BATCH_SIZE: usize = 16;
const MIN_SAMPLES_PER_CLASS_PER_SPLIT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Split {
    Train,
    Validation,
    Test,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitMode {
    SpeakerIndependent,
    SessionIndependent,
}

#[derive(Debug)]
struct Row {
    sample_id: String,
    speaker_id: String,
    session_id: String,
    split: Split,
    label: usize,
    audio_path: PathBuf,
    source_id: String,
    license_id: String,
    consent_scope: String,
}

#[derive(Clone)]
struct Sample {
    sample_id: String,
    audio_sha256: String,
    features: Vec<f32>,
    label: usize,
    split: Split,
}

struct Args {
    dataset_root: PathBuf,
    manifest: PathBuf,
    labels: PathBuf,
    output: PathBuf,
    epochs: usize,
    seed: u64,
    split_mode: SplitMode,
    validation_session_id: Option<String>,
    weight_decay: f32,
    validation_only: bool,
    validation_candidate_export: bool,
    hidden_size: usize,
    augment_training: bool,
    logreg_diagnostic: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_MODEL_TRAINING=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = parse_args()?;
    validate_label_file(&args.labels)?;
    let root = fs::canonicalize(&args.dataset_root)?;
    let manifest_sha256_before = sha256_hex(&fs::read(&args.manifest)?);
    let rows = read_manifest(
        &root,
        &args.manifest,
        args.split_mode,
        args.validation_session_id.as_deref(),
        args.validation_only,
    )?;
    validate_splits(&rows, args.split_mode, args.validation_only)?;

    println!("ZERO_MODEL_TRAINING=START");
    println!(
        "MODEL_ARCHITECTURE=MLP_{}_{}_{}",
        INPUTS, args.hidden_size, CLASSES
    );
    println!("OPTIMIZER=AdamW");
    println!("WEIGHT_DECAY={:.8}", args.weight_decay);
    println!("VALIDATION_ONLY={}", args.validation_only);
    println!(
        "VALIDATION_CANDIDATE_EXPORT={}",
        args.validation_candidate_export
    );
    println!("TRAIN_AUGMENTATION={}", args.augment_training);
    println!("RAW_MEL_FEATURE_SHAPE=[{FEATURE_FRAMES},{MEL_BANDS}]");
    println!("POOLED_FEATURE_SHAPE=[{TEMPORAL_BINS},{FEATURE_CHANNELS}]");
    println!("DATASET_ROWS={}", rows.len());
    println!("SPLIT_MODE={:?}", args.split_mode);
    if let Some(session_id) = args.validation_session_id.as_deref() {
        println!("VALIDATION_SESSION_ID={session_id}");
    }
    println!("DATASET_ROOT={}", root.display());

    // Validation-only experiments must not read held-out test audio at all.
    let feature_rows: Vec<&Row> = rows
        .iter()
        .filter(|row| include_feature_row(row.split, args.validation_only))
        .collect();
    let mut samples = Vec::with_capacity(feature_rows.len());
    for (index, row) in feature_rows.iter().enumerate() {
        let path = root.join(&row.audio_path);
        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(&root) {
            return Err(
                format!("sample {} resolves outside the dataset root", row.sample_id).into(),
            );
        }
        let audio = fs::read(&canonical)?;
        let features = extract_fixed_features(&audio)
            .map_err(|error| format!("sample {}: {error}", row.sample_id))?;
        if features.len() != INPUTS || features.iter().any(|value| !value.is_finite()) {
            return Err(format!("sample {} produced invalid model features", row.sample_id).into());
        }
        samples.push(Sample {
            sample_id: row.sample_id.clone(),
            audio_sha256: sha256_hex(&audio),
            features,
            label: row.label,
            split: row.split,
        });
        if (index + 1) % 100 == 0 || index + 1 == feature_rows.len() {
            println!("FEATURES_READY={}/{}", index + 1, rows.len());
        }
    }

    let train_indices = indices_for(&samples, Split::Train);
    let validation_indices = indices_for(&samples, Split::Validation);
    let test_indices = indices_for(&samples, Split::Test);
    let (mean, inverse_std) = fit_normalization(&samples, &train_indices)?;
    let mut model = Model::new(args.seed, args.hidden_size);
    let mut optimizers = Optimizers::new(&model, args.weight_decay);
    let mut best_model = model.clone();
    let mut learning_curve = Vec::with_capacity(args.epochs.min(256));
    let mut best_accuracy = -1.0_f32;
    let mut best_loss = f32::INFINITY;
    let mut stale_epochs = 0usize;
    let mut rng = XorShift64::new(args.seed);
    let training_features = TrainingFeatureConfig {
        mean: &mean,
        inverse_std: &inverse_std,
        augment_training: args.augment_training,
    };

    for epoch in 1..=args.epochs {
        train_epoch(
            &mut model,
            &samples,
            &train_indices,
            training_features,
            &mut optimizers,
            &mut rng,
        )?;
        let training = evaluate(&model, &samples, &train_indices, &mean, &inverse_std)?;
        let validation = evaluate(&model, &samples, &validation_indices, &mean, &inverse_std)?;
        println!(
            "EPOCH={epoch} TRAIN_ACCURACY={:.6} TRAIN_LOSS={:.6} TRAIN_MACRO_ACCURACY={:.6} TRAIN_MACRO_LOSS={:.6} VALIDATION_ACCURACY={:.6} VALIDATION_LOSS={:.6} VALIDATION_MACRO_ACCURACY={:.6} VALIDATION_MACRO_LOSS={:.6}",
            training.accuracy,
            training.loss,
            training.macro_accuracy,
            training.macro_loss,
            validation.accuracy,
            validation.loss,
            validation.macro_accuracy,
            validation.macro_loss
        );
        learning_curve.push(EpochMetrics {
            epoch,
            train_accuracy: training.accuracy,
            train_loss: training.loss,
            train_macro_accuracy: training.macro_accuracy,
            train_macro_loss: training.macro_loss,
            validation_accuracy: validation.accuracy,
            validation_loss: validation.loss,
            validation_macro_accuracy: validation.macro_accuracy,
            validation_macro_loss: validation.macro_loss,
        });
        // Select checkpoints with equal class weight. This prevents an uneven
        // validation manifest from favoring classes with more recordings.
        if validation.macro_accuracy > best_accuracy
            || (validation.macro_accuracy == best_accuracy && validation.macro_loss < best_loss)
        {
            best_accuracy = validation.macro_accuracy;
            best_loss = validation.macro_loss;
            best_model = model.clone();
            stale_epochs = 0;
        } else {
            stale_epochs += 1;
        }
        if stale_epochs >= 12 {
            println!("EARLY_STOPPING_EPOCH={epoch}");
            break;
        }
    }

    let learning_curve_path =
        PathBuf::from(format!("{}.learning-curve.tsv", args.output.display()));
    write_learning_curve(&learning_curve_path, &learning_curve)?;
    let selection = stats::selection_summary(
        &learning_curve
            .iter()
            .map(|epoch| epoch.validation_macro_accuracy)
            .collect::<Vec<_>>(),
    );
    if args.validation_only {
        let validation = evaluate(
            &best_model,
            &samples,
            &validation_indices,
            &mean,
            &inverse_std,
        )?;
        let prototype = evaluate_nearest_centroid(
            &samples,
            &train_indices,
            &validation_indices,
            &mean,
            &inverse_std,
        )?;
        let manifest_sha256_after = sha256_hex(&fs::read(&args.manifest)?);
        if manifest_sha256_after != manifest_sha256_before {
            return Err("dataset manifest changed during validation-only training".into());
        }
        println!("TRAIN_SAMPLES={}", train_indices.len());
        println!("VALIDATION_SAMPLES={}", validation_indices.len());
        println!("TEST_EVALUATION=SKIPPED");
        println!("BEST_VALIDATION_MACRO_ACCURACY={best_accuracy:.6}");
        println!("BEST_VALIDATION_MACRO_LOSS={best_loss:.6}");
        print_selection_bias(selection.as_ref(), validation_indices.len());
        println!("SELECTED_VALIDATION_ACCURACY={:.6}", validation.accuracy);
        println!("SELECTED_VALIDATION_LOSS={:.6}", validation.loss);
        println!(
            "NEAREST_CENTROID_VALIDATION_ACCURACY={:.6}",
            prototype.accuracy
        );
        println!(
            "NEAREST_CENTROID_VALIDATION_MACRO_ACCURACY={:.6}",
            prototype.macro_accuracy
        );
        print_interval(
            "VALIDATION_SELECTED_ACCURACY_CI95_NOMINAL",
            validation.correct_count,
            validation_indices.len(),
        );
        println!("VALIDATION_CONFUSION_MATRIX=rows_actual_columns_predicted");
        println!("ACTUAL\\PREDICTED\t{}", LABELS.join("\t"));
        for (class_id, row) in validation.confusion.iter().enumerate() {
            print!("{}\t", LABELS[class_id]);
            for (column, count) in row.iter().enumerate() {
                if column > 0 {
                    print!("\t");
                }
                print!("{count}");
            }
            println!();
        }
        if args.logreg_diagnostic {
            // Training/evaluation diagnostic only: it sees training and validation
            // samples (never test samples), exports nothing and changes no MLP state.
            let (logreg_training, logreg_validation) = logreg_inputs(&samples, &feature_rows)?;
            let spec = logreg::Spec {
                labels: &LABELS,
                feature_count: INPUTS,
                lambdas: &logreg::REGULARIZATION_GRID,
            };
            let diagnostic = logreg::run_diagnostic(&logreg_training, &logreg_validation, &spec)?;
            logreg::print_report(&diagnostic);
        }
        println!("LEARNING_CURVE_FILE={}", learning_curve_path.display());
        if args.validation_candidate_export {
            let calibration = calibrate_rejection_thresholds(
                &best_model,
                &samples,
                &validation_indices,
                &mean,
                &inverse_std,
            )?;
            best_model.reject_margin_threshold = calibration.standard;
            best_model.destructive_reject_margin_threshold = calibration.destructive;
            let calibrated_validation = evaluate_detailed(
                &best_model,
                &samples,
                &validation_indices,
                &mean,
                &inverse_std,
            )?;
            let manifest_sha256_after = sha256_hex(&fs::read(&args.manifest)?);
            if manifest_sha256_after != manifest_sha256_before {
                return Err(
                    "dataset manifest changed during validation-only candidate export".into(),
                );
            }
            write_model(&args.output, &best_model, &mean, &inverse_std)?;
            let normalization_path = PathBuf::from(format!("{}.norm.f32le", args.output.display()));
            write_normalization(&normalization_path, &mean, &inverse_std)?;
            let mlir_path = args.output.with_extension("mlir");
            write_mlir(&mlir_path, &best_model, &mean, &inverse_std)?;
            let metrics_path = PathBuf::from(format!("{}.metrics.tsv", args.output.display()));
            write_metrics(
                &metrics_path,
                &calibrated_validation,
                selection.as_ref(),
                validation_indices.len(),
            )?;
            let integrity_path = PathBuf::from(format!("{}.integrity.tsv", args.output.display()));
            let integrity_sha256 = write_artifact_integrity(
                &integrity_path,
                &[
                    ("model", args.output.as_path()),
                    ("normalization", normalization_path.as_path()),
                    ("mlir", mlir_path.as_path()),
                    ("metrics", metrics_path.as_path()),
                    ("learning_curve", learning_curve_path.as_path()),
                    ("dataset_manifest", args.manifest.as_path()),
                ],
                &samples,
            )?;
            let candidate_path = PathBuf::from(format!(
                "{}.validation-candidate.txt",
                args.output.display()
            ));
            fs::write(
                &candidate_path,
                format!(
                    "candidate_type=validation_only\nfeature_contract={FEATURE_CONTRACT_VERSION}\nselection_metric=validation_macro_accuracy_then_loss\nrejection_calibration=validation_only\ntest_audio=not_read\ntest_evaluation=skipped\nmodel_acceptance=not_claimed\nseed={}\nepoch_limit={}\nhidden_size={}\nweight_decay={:.8}\ntraining_augmentation={}\nmanifest_sha256={}\nintegrity_sha256={}\nvalidation_calibrated_accuracy={:.8}\nvalidation_calibrated_false_accept_rate={:.8}\nvalidation_calibrated_false_reject_rate={:.8}\nvalidation_unintended_destructive_activations={}\n",
                    args.seed,
                    args.epochs,
                    args.hidden_size,
                    args.weight_decay,
                    args.augment_training,
                    manifest_sha256_after,
                    integrity_sha256,
                    calibrated_validation.accuracy,
                    calibrated_validation.false_accept_rate,
                    calibrated_validation.false_reject_rate,
                    unintended_destructive_activations(&calibrated_validation.confusion),
                ),
            )?;
            println!(
                "VALIDATION_REJECT_MARGIN_THRESHOLD={:.8}",
                best_model.reject_margin_threshold
            );
            println!(
                "VALIDATION_DESTRUCTIVE_REJECT_MARGIN_THRESHOLD={:.8}",
                best_model.destructive_reject_margin_threshold
            );
            println!("MODEL_FILE={}", args.output.display());
            println!("NORMALIZATION_FILE={}", normalization_path.display());
            println!("MLIR_FILE={}", mlir_path.display());
            println!("METRICS_FILE={}", metrics_path.display());
            println!("INTEGRITY_FILE={}", integrity_path.display());
            println!("INTEGRITY_SHA256={integrity_sha256}");
            println!("VALIDATION_CANDIDATE_FILE={}", candidate_path.display());
            println!("MODEL_EXPORT=VALIDATION_ONLY_CANDIDATE");
        } else {
            println!("MODEL_EXPORT=SKIPPED");
        }
        println!("NPU_INFERENCE=NOT_RUN");
        println!("MODEL_ACCEPTANCE=NOT_CLAIMED");
        println!("ZERO_MODEL_VALIDATION_EXPERIMENT=PASS");
        return Ok(());
    }

    let calibration = calibrate_rejection_thresholds(
        &best_model,
        &samples,
        &validation_indices,
        &mean,
        &inverse_std,
    )?;
    best_model.reject_margin_threshold = calibration.standard;
    best_model.destructive_reject_margin_threshold = calibration.destructive;
    let report = evaluate_detailed(&best_model, &samples, &test_indices, &mean, &inverse_std)?;
    write_model(&args.output, &best_model, &mean, &inverse_std)?;
    let normalization_path = PathBuf::from(format!("{}.norm.f32le", args.output.display()));
    write_normalization(&normalization_path, &mean, &inverse_std)?;
    let mlir_path = args.output.with_extension("mlir");
    write_mlir(&mlir_path, &best_model, &mean, &inverse_std)?;
    let metrics_path = PathBuf::from(format!("{}.metrics.tsv", args.output.display()));
    write_metrics(
        &metrics_path,
        &report,
        selection.as_ref(),
        validation_indices.len(),
    )?;
    let release_manifest_path = args.output.with_extension("manifest.md");
    let manifest_sha256_after = sha256_hex(&fs::read(&args.manifest)?);
    if manifest_sha256_after != manifest_sha256_before {
        return Err(
            "dataset manifest changed during training; refusing to emit release artifacts".into(),
        );
    }
    let integrity_path = PathBuf::from(format!("{}.integrity.tsv", args.output.display()));
    let integrity_sha256 = write_artifact_integrity(
        &integrity_path,
        &[
            ("model", args.output.as_path()),
            ("normalization", normalization_path.as_path()),
            ("mlir", mlir_path.as_path()),
            ("metrics", metrics_path.as_path()),
            ("learning_curve", learning_curve_path.as_path()),
            ("dataset_manifest", args.manifest.as_path()),
        ],
        &samples,
    )?;
    write_release_manifest(ReleaseManifestInput {
        path: &release_manifest_path,
        model: &best_model,
        report: &report,
        rows: &rows,
        max_epochs: args.epochs,
        seed: args.seed,
        split_mode: args.split_mode,
        weight_decay: args.weight_decay,
        augment_training: args.augment_training,
        integrity_path: &integrity_path,
        integrity_sha256: &integrity_sha256,
        selection: selection.as_ref(),
        validation_samples: validation_indices.len(),
    })?;

    println!("TRAIN_SAMPLES={}", train_indices.len());
    println!("VALIDATION_SAMPLES={}", validation_indices.len());
    println!("TEST_SAMPLES={}", test_indices.len());
    println!("BEST_VALIDATION_MACRO_ACCURACY={best_accuracy:.6}");
    println!("TEST_ACCURACY={:.6}", report.accuracy);
    print_interval(
        "TEST_ACCURACY_CI95",
        report.correct_count,
        report.sample_count,
    );
    print_selection_bias(selection.as_ref(), validation_indices.len());
    println!(
        "REJECT_MARGIN_THRESHOLD={:.8}",
        best_model.reject_margin_threshold
    );
    println!(
        "DESTRUCTIVE_REJECT_MARGIN_THRESHOLD={:.8}",
        best_model.destructive_reject_margin_threshold
    );
    println!(
        "VALIDATION_LARGEST_WRONG_DESTRUCTIVE_MARGIN={:.8}",
        calibration.largest_wrong_destructive_margin
    );
    println!(
        "TEST_UNINTENDED_DESTRUCTIVE_ACTIVATIONS={}",
        unintended_destructive_activations(&report.confusion)
    );
    println!("TEST_FALSE_ACCEPT_RATE={:.6}", report.false_accept_rate);
    print_interval(
        "TEST_FALSE_ACCEPT_CI95",
        report.false_accept_count,
        report.unknown_total,
    );
    println!("TEST_FALSE_REJECT_RATE={:.6}", report.false_reject_rate);
    print_interval(
        "TEST_FALSE_REJECT_CI95",
        report.false_reject_count,
        report.known_total,
    );
    print_interval(
        "TEST_UNINTENDED_DESTRUCTIVE_ACTIVATION_CI95",
        unintended_destructive_activations(&report.confusion),
        report.sample_count,
    );
    println!("MODEL_FILE={}", args.output.display());
    println!("NORMALIZATION_FILE={}", normalization_path.display());
    println!("MLIR_FILE={}", mlir_path.display());
    println!("METRICS_FILE={}", metrics_path.display());
    println!("LEARNING_CURVE_FILE={}", learning_curve_path.display());
    println!("RELEASE_MANIFEST={}", release_manifest_path.display());
    println!("INTEGRITY_FILE={}", integrity_path.display());
    println!("INTEGRITY_SHA256={integrity_sha256}");
    println!("MODEL_SHA256_REQUIRED=YES");
    println!("NPU_INFERENCE=NOT_RUN");
    println!("MODEL_ACCEPTANCE=NOT_CLAIMED");
    println!("ZERO_MODEL_TRAINING=PASS");
    Ok(())
}

fn parse_args() -> Result<Args, Box<dyn Error>> {
    let mut values = env::args().skip(1);
    let mut dataset_root = None;
    let mut manifest = None;
    let mut labels = None;
    let mut output = None;
    let mut epochs = 100usize;
    let mut seed = 20_261_205_u64;
    let mut split_mode = SplitMode::SpeakerIndependent;
    let mut validation_session_id = None;
    let mut weight_decay = 0.0_f32;
    let mut validation_only = false;
    let mut validation_candidate_export = false;
    let mut hidden_size = DEFAULT_HIDDEN;
    let mut augment_training = false;
    let mut logreg_diagnostic = false;

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--dataset-root" => dataset_root = Some(PathBuf::from(value)),
            "--manifest" => manifest = Some(PathBuf::from(value)),
            "--labels" => labels = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            "--epochs" => epochs = value.parse()?,
            "--seed" => seed = value.parse()?,
            "--weight-decay" => weight_decay = value.parse()?,
            "--hidden-size" => hidden_size = value.parse()?,
            "--augment-training" => {
                augment_training = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("--augment-training must be true or false".into()),
                }
            }
            "--logreg-diagnostic" => {
                logreg_diagnostic = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("--logreg-diagnostic must be true or false".into()),
                }
            }
            "--validation-only" => {
                validation_only = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("--validation-only must be true or false".into()),
                }
            }
            "--validation-candidate-export" => {
                validation_candidate_export = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("--validation-candidate-export must be true or false".into()),
                }
            }
            "--validation-session-id" => {
                if value.is_empty()
                    || value.len() > 64
                    || !value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Err("--validation-session-id must be a non-empty safe session ID (max 64 chars)".into());
                }
                validation_session_id = Some(value);
            }
            "--split-mode" => {
                split_mode = match value.as_str() {
                    "speaker-independent" => SplitMode::SpeakerIndependent,
                    "session-independent" => SplitMode::SessionIndependent,
                    _ => {
                        return Err(
                            "--split-mode must be speaker-independent or session-independent"
                                .into(),
                        )
                    }
                }
            }
            _ => return Err(format!("unknown argument: {flag}").into()),
        }
    }

    if epochs == 0 || epochs > 2_000 {
        return Err("--epochs must be in 1..=2000".into());
    }
    if !(4..=128).contains(&hidden_size) {
        return Err("--hidden-size must be in 4..=128".into());
    }
    if validation_candidate_export && !validation_only {
        return Err("--validation-candidate-export requires --validation-only true".into());
    }
    validate_logreg_flag(logreg_diagnostic, validation_only)?;
    if !weight_decay.is_finite() || !(0.0..=1.0).contains(&weight_decay) {
        return Err("--weight-decay must be finite and in 0..=1".into());
    }
    Ok(Args {
        dataset_root: dataset_root.ok_or("--dataset-root is required")?,
        manifest: manifest.ok_or("--manifest is required")?,
        labels: labels.ok_or("--labels is required")?,
        output: output.ok_or("--output is required")?,
        epochs,
        seed,
        split_mode,
        validation_session_id,
        weight_decay,
        validation_only,
        validation_candidate_export,
        hidden_size,
        augment_training,
        logreg_diagnostic,
    })
}

fn validate_label_file(path: &Path) -> Result<(), Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    let rows: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if rows.len() != CLASSES {
        return Err(format!("label file must contain exactly {CLASSES} rows").into());
    }
    for (expected_id, (line, expected_label)) in rows.iter().zip(LABELS.iter()).enumerate() {
        let (id, label) = line
            .split_once('\t')
            .ok_or("label rows must be <id><TAB><label>")?;
        if id.parse::<usize>()? != expected_id || label != *expected_label {
            return Err(format!(
                "label file mismatch at class {expected_id}: expected {expected_label}"
            )
            .into());
        }
    }
    Ok(())
}

fn read_manifest(
    root: &Path,
    path: &Path,
    split_mode: SplitMode,
    validation_session_id: Option<&str>,
    validation_only: bool,
) -> Result<Vec<Row>, Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines();
    let expected_header = "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope";
    if lines.next() != Some(expected_header) {
        return Err("manifest header does not match the documented ten-column TSV schema".into());
    }

    let mut rows = Vec::new();
    let mut sample_ids = HashSet::new();
    let mut speaker_splits: HashMap<String, Split> = HashMap::new();
    let mut session_splits: HashMap<String, Split> = HashMap::new();
    let mut transcript_splits: HashMap<String, Split> = HashMap::new();
    let mut audio_paths = HashSet::new();

    for (line_index, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10 {
            return Err(format!(
                "manifest line {} must have ten tab-separated fields",
                line_index + 2
            )
            .into());
        }
        let [sample_id, speaker_id, session_id, split_text, label_text, transcript, audio_path, source_id, license_id, consent_scope] =
            <[&str; 10]>::try_from(fields).map_err(|_| "invalid manifest row")?;

        // A validation-only run must not inspect held-out test metadata or
        // touch its audio path. The manifest row is skipped as soon as its
        // split field is identified.
        if validation_only && split_text == "test" {
            continue;
        }

        if [
            sample_id,
            speaker_id,
            session_id,
            split_text,
            label_text,
            audio_path,
            source_id,
            license_id,
            consent_scope,
        ]
        .iter()
        .any(|value| value.trim().is_empty())
        {
            return Err(format!(
                "manifest line {} has an empty required field",
                line_index + 2
            )
            .into());
        }
        if transcript.contains('\r') || transcript.contains('\n') || transcript.contains('\t') {
            return Err(format!(
                "manifest line {} contains an invalid transcript delimiter",
                line_index + 2
            )
            .into());
        }
        if !sample_ids.insert(sample_id.to_owned()) {
            return Err(format!("duplicate sample_id: {sample_id}").into());
        }

        let split = match split_text {
            "train" => Split::Train,
            "validation" => Split::Validation,
            "test" => Split::Test,
            _ => {
                return Err(format!("unknown split {split_text} on line {}", line_index + 2).into())
            }
        };
        if let Some(previous) = session_splits.insert(session_id.to_owned(), split) {
            if previous != split {
                return Err(format!("session {session_id} appears in more than one split").into());
            }
        }
        if split_mode == SplitMode::SessionIndependent && !transcript.trim().is_empty() {
            let normalized_transcript = transcript
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            if let Some(previous) = transcript_splits.insert(normalized_transcript, split) {
                if previous != split {
                    return Err(format!(
                        "transcript text appears in both {previous:?} and {split:?} splits"
                    )
                    .into());
                }
            }
        }
        if split_mode == SplitMode::SpeakerIndependent {
            if let Some(previous) = speaker_splits.insert(speaker_id.to_owned(), split) {
                if previous != split {
                    return Err(
                        format!("speaker {speaker_id} appears in more than one split").into(),
                    );
                }
            }
        }

        let label = LABELS
            .iter()
            .position(|candidate| *candidate == label_text)
            .ok_or_else(|| format!("unknown command label {label_text}"))?;
        let relative = PathBuf::from(audio_path);
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    std::path::Component::ParentDir | std::path::Component::RootDir
                )
            })
        {
            return Err(
                format!("audio_path must remain relative to dataset root: {audio_path}").into(),
            );
        }
        if !audio_paths.insert(relative.clone()) {
            return Err(format!("audio path is listed more than once: {audio_path}").into());
        }
        let resolved = fs::canonicalize(root.join(&relative))?;
        if !resolved.starts_with(root) || !resolved.is_file() {
            return Err(
                format!("audio path is missing or escapes dataset root: {audio_path}").into(),
            );
        }

        if !include_manifest_row(split, session_id, validation_session_id) {
            continue;
        }
        rows.push(Row {
            sample_id: sample_id.to_owned(),
            speaker_id: speaker_id.to_owned(),
            session_id: session_id.to_owned(),
            split,
            label,
            audio_path: relative,
            source_id: source_id.to_owned(),
            license_id: license_id.to_owned(),
            consent_scope: consent_scope.to_owned(),
        });
    }
    if rows.is_empty() {
        return Err(
            "manifest contains no samples after applying the validation-session filter".into(),
        );
    }
    if let Some(selected) = validation_session_id {
        let selected_rows = rows
            .iter()
            .filter(|row| row.split == Split::Validation)
            .count();
        if selected_rows == 0 {
            return Err(
                format!("validation session {selected} has no rows in the manifest").into(),
            );
        }
        println!("VALIDATION_SESSION_FILTER=APPLIED");
        println!("VALIDATION_ROWS_SELECTED={selected_rows}");
    }
    Ok(rows)
}

fn include_feature_row(split: Split, validation_only: bool) -> bool {
    !validation_only || split != Split::Test
}

fn include_manifest_row(
    split: Split,
    session_id: &str,
    validation_session_id: Option<&str>,
) -> bool {
    if split != Split::Validation {
        return true;
    }
    match validation_session_id {
        Some(selected) => session_id == selected,
        None => true,
    }
}

fn validate_splits(
    rows: &[Row],
    split_mode: SplitMode,
    validation_only: bool,
) -> Result<(), Box<dyn Error>> {
    if split_mode == SplitMode::SessionIndependent {
        let mut speaker_split_counts: HashMap<&str, HashSet<Split>> = HashMap::new();
        for row in rows {
            speaker_split_counts
                .entry(row.speaker_id.as_str())
                .or_default()
                .insert(row.split);
        }
        if !speaker_split_counts.values().any(|splits| {
            splits.contains(&Split::Train)
                && splits.contains(&Split::Validation)
                && (validation_only || splits.contains(&Split::Test))
        }) {
            return Err(if validation_only {
                "session-independent validation requires a speaker represented in train and validation splits".into()
            } else {
                "session-independent mode requires at least one speaker represented in all three splits".into()
            });
        }
    }
    let splits = if validation_only {
        &[Split::Train, Split::Validation][..]
    } else {
        &[Split::Train, Split::Validation, Split::Test][..]
    };
    for &split in splits {
        for (label_id, label) in LABELS.iter().enumerate() {
            let sample_count = rows
                .iter()
                .filter(|row| row.split == split && row.label == label_id)
                .count();
            if sample_count < MIN_SAMPLES_PER_CLASS_PER_SPLIT {
                return Err(format!(
                    "split {split:?} has {sample_count} examples for class {label}; requires at least {MIN_SAMPLES_PER_CLASS_PER_SPLIT}"
                )
                .into());
            }
        }
    }
    Ok(())
}

fn indices_for(samples: &[Sample], split: Split) -> Vec<usize> {
    samples
        .iter()
        .enumerate()
        .filter_map(|(index, sample)| (sample.split == split).then_some(index))
        .collect()
}

type LogregInputs<'a> = (Vec<logreg::LabeledSample<'a>>, Vec<logreg::LabeledSample<'a>>);

/// The logistic-regression diagnostic is a validation-only experiment: refuse it
/// whenever held-out test audio could be loaded.
fn validate_logreg_flag(
    logreg_diagnostic: bool,
    validation_only: bool,
) -> Result<(), Box<dyn Error>> {
    if logreg_diagnostic && !validation_only {
        return Err(
            "--logreg-diagnostic requires --validation-only true so held-out test audio is never read"
                .into(),
        );
    }
    Ok(())
}

/// Splits the already-loaded samples into the (training, validation) inputs of the
/// logistic-regression diagnostic, taking each sample's recording session from the
/// manifest row it was extracted from. Every sample must line up with its row (same
/// sample ID, split and label), otherwise the diagnostic refuses to run. Held-out test
/// samples are never included, whatever the caller loaded.
fn logreg_inputs<'a>(
    samples: &'a [Sample],
    rows: &[&'a Row],
) -> Result<LogregInputs<'a>, Box<dyn Error>> {
    if samples.len() != rows.len() {
        return Err(
            "logistic-regression diagnostic: manifest rows do not match the loaded samples".into(),
        );
    }
    let mut training = Vec::new();
    let mut validation = Vec::new();
    for (sample, &row) in samples.iter().zip(rows.iter()) {
        if sample.sample_id != row.sample_id
            || sample.split != row.split
            || sample.label != row.label
        {
            return Err(format!(
                "logistic-regression diagnostic: sample {} is not aligned with its manifest row",
                sample.sample_id
            )
            .into());
        }
        let labeled = logreg::LabeledSample {
            features: sample.features.as_slice(),
            label: sample.label,
            session: row.session_id.as_str(),
        };
        match sample.split {
            Split::Train => training.push(labeled),
            Split::Validation => validation.push(labeled),
            Split::Test => {}
        }
    }
    Ok((training, validation))
}

fn fit_normalization(
    samples: &[Sample],
    indices: &[usize],
) -> Result<(Vec<f32>, Vec<f32>), Box<dyn Error>> {
    if indices.is_empty() {
        return Err("training split is empty".into());
    }
    let mut mean = vec![0.0_f64; INPUTS];
    for &index in indices {
        for (slot, value) in mean.iter_mut().zip(samples[index].features.iter()) {
            *slot += *value as f64;
        }
    }
    for value in &mut mean {
        *value /= indices.len() as f64;
    }

    let mut variance = vec![0.0_f64; INPUTS];
    for &index in indices {
        for feature in 0..INPUTS {
            let delta = samples[index].features[feature] as f64 - mean[feature];
            variance[feature] += delta * delta;
        }
    }

    let means: Vec<f32> = mean.into_iter().map(|value| value as f32).collect();
    let inverse_std: Vec<f32> = variance
        .into_iter()
        .map(|value| {
            let std = (value / indices.len() as f64).sqrt().max(1.0e-4);
            (1.0 / std) as f32
        })
        .collect();
    Ok((means, inverse_std))
}

struct ForwardPass {
    normalized: Vec<f32>,
    pre_activation: Vec<f32>,
    logits: Vec<f32>,
}

#[derive(Clone)]
struct Model {
    /// Minimum top-two logit margin for an ordinary command to be accepted.
    reject_margin_threshold: f32,
    /// Stricter minimum margin when the winning class is destructive
    /// (`shutdown`, `restart`). Never below `reject_margin_threshold`.
    destructive_reject_margin_threshold: f32,
    w1: Vec<f32>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
}

/// Destructive commands: an unintended activation is the worst failure mode,
/// so these classes get a stricter rejection margin than ordinary commands.
fn is_destructive_class(class_id: usize) -> bool {
    matches!(LABELS.get(class_id), Some(&"shutdown") | Some(&"restart"))
}

/// Calibration constants for the destructive-class margin (logit units). They
/// are deliberately conservative provisional values, not owner-approved
/// thresholds: with a small validation split, "zero observed wrong activations"
/// is weak evidence, so headroom and a floor are applied on top of it.
const DESTRUCTIVE_MARGIN_HEADROOM: f32 = 1.25;
const DESTRUCTIVE_MARGIN_FLOOR: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Decision {
    /// Raw arg-max class before rejection.
    top_class: usize,
    margin: f32,
    rejected: bool,
    /// Final class after rejection (0 = unknown).
    predicted: usize,
}

impl Model {
    fn margin_threshold_for(&self, class_id: usize) -> f32 {
        if is_destructive_class(class_id) {
            self.destructive_reject_margin_threshold
                .max(self.reject_margin_threshold)
        } else {
            self.reject_margin_threshold
        }
    }

    /// Single source of truth for rejection and class selection. The exported
    /// MLIR graph implements exactly this rule.
    fn decide(&self, logits: &[f32]) -> Decision {
        let (top_class, top, second) = top_two(logits);
        let margin = top - second;
        let rejected = top_class == 0 || margin < self.margin_threshold_for(top_class);
        Decision {
            top_class,
            margin,
            rejected,
            predicted: if rejected { 0 } else { top_class },
        }
    }
}

impl Model {
    fn new(seed: u64, hidden_size: usize) -> Self {
        let mut rng = XorShift64::new(seed);
        let limit1 = (6.0_f32 / (INPUTS + hidden_size) as f32).sqrt();
        let limit2 = (6.0_f32 / (hidden_size + CLASSES) as f32).sqrt();
        Self {
            reject_margin_threshold: 0.0,
            destructive_reject_margin_threshold: 0.0,
            w1: (0..INPUTS * hidden_size)
                .map(|_| rng.range(-limit1, limit1))
                .collect(),
            b1: vec![0.0; hidden_size],
            w2: (0..hidden_size * CLASSES)
                .map(|_| rng.range(-limit2, limit2))
                .collect(),
            b2: vec![0.0; CLASSES],
        }
    }

    fn forward(
        &self,
        input: &[f32],
        mean: &[f32],
        inverse_std: &[f32],
    ) -> Result<ForwardPass, zero_audio_features::AudioError> {
        let mut normalized = input.to_vec();
        normalize_features(&mut normalized, mean, inverse_std)?;
        let mut pre_activation = self.b1.clone();
        for (input_index, &value) in normalized.iter().enumerate() {
            let row = input_index * self.b1.len();
            for (hidden_index, activation) in pre_activation.iter_mut().enumerate() {
                *activation += value * self.w1[row + hidden_index];
            }
        }
        let hidden: Vec<f32> = pre_activation.iter().map(|value| value.max(0.0)).collect();
        let mut logits = self.b2.clone();
        for (hidden_index, &value) in hidden.iter().enumerate() {
            let row = hidden_index * CLASSES;
            for (class, logit) in logits.iter_mut().enumerate() {
                *logit += value * self.w2[row + class];
            }
        }
        Ok(ForwardPass {
            normalized,
            pre_activation,
            logits,
        })
    }
}

#[derive(Default)]
struct AdamState {
    first: Vec<f32>,
    second: Vec<f32>,
    step: u64,
}

impl AdamState {
    fn new(size: usize) -> Self {
        Self {
            first: vec![0.0; size],
            second: vec![0.0; size],
            step: 0,
        }
    }

    fn update(
        &mut self,
        parameters: &mut [f32],
        gradients: &[f32],
        learning_rate: f32,
        batch_count: usize,
        weight_decay: f32,
    ) {
        self.step += 1;
        let correction1 = 1.0 - 0.9_f32.powf(self.step as f32);
        let correction2 = 1.0 - 0.999_f32.powf(self.step as f32);
        for index in 0..parameters.len() {
            let gradient = gradients[index] / batch_count as f32;
            self.first[index] = 0.9 * self.first[index] + 0.1 * gradient;
            self.second[index] = 0.999 * self.second[index] + 0.001 * gradient * gradient;
            let first_hat = self.first[index] / correction1;
            let second_hat = self.second[index] / correction2;
            parameters[index] *= 1.0 - learning_rate * weight_decay;
            parameters[index] -= learning_rate * first_hat / (second_hat.sqrt() + 1.0e-8);
        }
    }
}

struct Optimizers {
    weight_decay: f32,
    w1: AdamState,
    b1: AdamState,
    w2: AdamState,
    b2: AdamState,
}

impl Optimizers {
    fn new(model: &Model, weight_decay: f32) -> Self {
        Self {
            weight_decay,
            w1: AdamState::new(model.w1.len()),
            b1: AdamState::new(model.b1.len()),
            w2: AdamState::new(model.w2.len()),
            b2: AdamState::new(model.b2.len()),
        }
    }
}

#[derive(Clone, Copy)]
struct TrainingFeatureConfig<'a> {
    mean: &'a [f32],
    inverse_std: &'a [f32],
    augment_training: bool,
}

fn augment_training_features(
    features: &[f32],
    mean: &[f32],
    inverse_std: &[f32],
    rng: &mut XorShift64,
) -> Result<Vec<f32>, Box<dyn Error>> {
    if features.len() != INPUTS
        || mean.len() != INPUTS
        || inverse_std.len() != INPUTS
        || inverse_std
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err("training augmentation received invalid feature normalization".into());
    }

    let mut augmented = features.to_vec();

    // Small gain and feature-noise changes simulate capture-level variation.
    let gain = rng.range(-0.04, 0.04);
    for bin in 0..TEMPORAL_BINS {
        for band in 0..MEL_BANDS {
            let index = bin * FEATURE_CHANNELS + band;
            augmented[index] += gain / inverse_std[index];
        }
    }
    for (index, value) in augmented.iter_mut().enumerate() {
        *value += rng.range(-0.015, 0.015) / inverse_std[index];
        if index % FEATURE_CHANNELS >= MEL_BANDS {
            *value = value.max(0.0);
        }
    }

    // SpecAugment-style masks operate only on the training copy. A masked
    // feature is replaced by its training mean, which normalizes to zero.
    if rng.unit() < 0.5 {
        let bin = (rng.next() as usize) % TEMPORAL_BINS;
        let start = bin * FEATURE_CHANNELS;
        augmented[start..start + FEATURE_CHANNELS]
            .copy_from_slice(&mean[start..start + FEATURE_CHANNELS]);
    }
    if rng.unit() < 0.5 {
        let width = 1 + (rng.next() as usize % 3);
        let start_band = (rng.next() as usize) % (MEL_BANDS - width + 1);
        for bin in 0..TEMPORAL_BINS {
            for band in start_band..start_band + width {
                let mean_index = bin * FEATURE_CHANNELS + band;
                let std_index = bin * FEATURE_CHANNELS + MEL_BANDS + band;
                augmented[mean_index] = mean[mean_index];
                augmented[std_index] = mean[std_index];
            }
        }
    }
    if augmented.iter().any(|value| !value.is_finite()) {
        return Err("training augmentation produced non-finite features".into());
    }
    Ok(augmented)
}

fn train_epoch(
    model: &mut Model,
    samples: &[Sample],
    indices: &[usize],
    training_features: TrainingFeatureConfig<'_>,
    optimizers: &mut Optimizers,
    rng: &mut XorShift64,
) -> Result<(), Box<dyn Error>> {
    let TrainingFeatureConfig {
        mean,
        inverse_std,
        augment_training,
    } = training_features;
    if indices.is_empty() {
        return Err("training split is empty".into());
    }
    let mut order = indices.to_vec();
    rng.shuffle(&mut order);

    let mut gw1 = vec![0.0_f32; model.w1.len()];
    let mut gb1 = vec![0.0_f32; model.b1.len()];
    let mut gw2 = vec![0.0_f32; model.w2.len()];
    let mut gb2 = vec![0.0_f32; model.b2.len()];
    for (batch_number, batch) in order.chunks(BATCH_SIZE).enumerate() {
        gw1.fill(0.0);
        gb1.fill(0.0);
        gw2.fill(0.0);
        gb2.fill(0.0);

        for &sample_index in batch {
            let sample = &samples[sample_index];
            let augmented_features;
            let input_features = if augment_training {
                augmented_features =
                    augment_training_features(&sample.features, mean, inverse_std, rng)?;
                &augmented_features
            } else {
                &sample.features
            };
            let pass = model.forward(input_features, mean, inverse_std)?;
            let mut probabilities = softmax(&pass.logits);
            probabilities[sample.label] -= 1.0;

            let hidden: Vec<f32> = pass
                .pre_activation
                .iter()
                .map(|value| value.max(0.0))
                .collect();
            let mut hidden_gradient = vec![0.0_f32; model.b1.len()];
            for (hidden_index, &hidden_value) in hidden.iter().enumerate() {
                let row = hidden_index * CLASSES;
                for (class, &delta) in probabilities.iter().enumerate() {
                    gw2[row + class] += hidden_value * delta;
                    gb2[class] += delta;
                    hidden_gradient[hidden_index] += model.w2[row + class] * delta;
                }
            }
            for (hidden_index, (&activation, &gradient)) in pass
                .pre_activation
                .iter()
                .zip(hidden_gradient.iter())
                .enumerate()
            {
                let delta = if activation > 0.0 { gradient } else { 0.0 };
                gb1[hidden_index] += delta;
                for (input_index, &normalized_value) in pass.normalized.iter().enumerate() {
                    gw1[input_index * model.b1.len() + hidden_index] += normalized_value * delta;
                }
            }
        }

        let learning_rate = 0.003;
        let weight_decay = optimizers.weight_decay;
        optimizers.w1.update(
            &mut model.w1,
            &gw1,
            learning_rate,
            batch.len(),
            weight_decay,
        );
        optimizers
            .b1
            .update(&mut model.b1, &gb1, learning_rate, batch.len(), 0.0);
        optimizers.w2.update(
            &mut model.w2,
            &gw2,
            learning_rate,
            batch.len(),
            weight_decay,
        );
        optimizers
            .b2
            .update(&mut model.b2, &gb2, learning_rate, batch.len(), 0.0);

        if batch_number % 50 == 0 && !model_parameters_finite(model) {
            return Err("training produced non-finite model parameters".into());
        }
    }
    if !model_parameters_finite(model) {
        return Err("training produced non-finite model parameters".into());
    }
    Ok(())
}

fn model_parameters_finite(model: &Model) -> bool {
    model
        .w1
        .iter()
        .chain(model.b1.iter())
        .chain(model.w2.iter())
        .chain(model.b2.iter())
        .all(|value| value.is_finite())
}

struct ValidationReport {
    accuracy: f32,
    correct_count: usize,
    loss: f32,
    macro_accuracy: f32,
    macro_loss: f32,
    /// Rows are actual classes; columns are predicted classes.
    confusion: Vec<Vec<usize>>,
}

struct PrototypeValidationReport {
    accuracy: f32,
    macro_accuracy: f32,
}

#[derive(Clone, Copy)]
struct EpochMetrics {
    epoch: usize,
    train_accuracy: f32,
    train_loss: f32,
    train_macro_accuracy: f32,
    train_macro_loss: f32,
    validation_accuracy: f32,
    validation_loss: f32,
    validation_macro_accuracy: f32,
    validation_macro_loss: f32,
}

fn evaluate(
    model: &Model,
    samples: &[Sample],
    indices: &[usize],
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<ValidationReport, Box<dyn Error>> {
    if indices.is_empty() {
        return Err("evaluation split is empty".into());
    }
    let mut correct_by_class = [0usize; CLASSES];
    let mut count_by_class = [0usize; CLASSES];
    let mut loss_by_class = [0.0_f64; CLASSES];
    let mut correct = 0usize;
    let mut loss = 0.0_f64;
    let mut confusion = vec![vec![0usize; CLASSES]; CLASSES];
    for &index in indices {
        let sample = &samples[index];
        let pass = model.forward(&sample.features, mean, inverse_std)?;
        let logits = pass.logits;
        let probabilities = softmax(&logits);
        let sample_loss = -(probabilities[sample.label] as f64).max(1.0e-12).ln();
        let predicted = argmax(&logits);
        confusion[sample.label][predicted] += 1;
        if predicted == sample.label {
            correct += 1;
            correct_by_class[sample.label] += 1;
        }
        count_by_class[sample.label] += 1;
        loss += sample_loss;
        loss_by_class[sample.label] += sample_loss;
    }
    let mut class_accuracies = Vec::with_capacity(CLASSES);
    let mut class_losses = Vec::with_capacity(CLASSES);
    for class_id in 0..CLASSES {
        if count_by_class[class_id] == 0 {
            return Err(format!(
                "validation split has no examples for class {}",
                LABELS[class_id]
            )
            .into());
        }
        class_accuracies.push(correct_by_class[class_id] as f32 / count_by_class[class_id] as f32);
        class_losses.push((loss_by_class[class_id] / count_by_class[class_id] as f64) as f32);
    }
    Ok(ValidationReport {
        accuracy: correct as f32 / indices.len() as f32,
        correct_count: correct,
        loss: (loss / indices.len() as f64) as f32,
        macro_accuracy: macro_average(&class_accuracies),
        macro_loss: macro_average(&class_losses),
        confusion,
    })
}

fn evaluate_nearest_centroid(
    samples: &[Sample],
    train_indices: &[usize],
    validation_indices: &[usize],
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<PrototypeValidationReport, Box<dyn Error>> {
    if train_indices.is_empty() || validation_indices.is_empty() {
        return Err("nearest-centroid evaluation requires train and validation samples".into());
    }
    let mut centroids = vec![0.0_f64; CLASSES * INPUTS];
    let mut train_counts = [0usize; CLASSES];
    for &index in train_indices {
        let sample = &samples[index];
        train_counts[sample.label] += 1;
        for feature in 0..INPUTS {
            let normalized = (sample.features[feature] - mean[feature]) * inverse_std[feature];
            centroids[sample.label * INPUTS + feature] += normalized as f64;
        }
    }
    for class in 0..CLASSES {
        if train_counts[class] == 0 {
            return Err(format!(
                "nearest-centroid training split has no examples for {}",
                LABELS[class]
            )
            .into());
        }
        for feature in 0..INPUTS {
            centroids[class * INPUTS + feature] /= train_counts[class] as f64;
        }
    }

    let mut correct_by_class = [0usize; CLASSES];
    let mut validation_counts = [0usize; CLASSES];
    let mut correct = 0usize;
    for &index in validation_indices {
        let sample = &samples[index];
        let mut best_class = 0usize;
        let mut best_distance = f64::INFINITY;
        for class in 0..CLASSES {
            let mut distance = 0.0_f64;
            for feature in 0..INPUTS {
                let normalized = (sample.features[feature] - mean[feature]) * inverse_std[feature];
                let delta = normalized as f64 - centroids[class * INPUTS + feature];
                distance += delta * delta;
            }
            if distance < best_distance {
                best_distance = distance;
                best_class = class;
            }
        }
        validation_counts[sample.label] += 1;
        if best_class == sample.label {
            correct += 1;
            correct_by_class[sample.label] += 1;
        }
    }
    let class_accuracies = validation_counts
        .iter()
        .enumerate()
        .filter_map(|(class, &count)| {
            (count > 0).then_some(correct_by_class[class] as f32 / count as f32)
        })
        .collect::<Vec<_>>();
    if class_accuracies.is_empty() {
        return Err("nearest-centroid validation split has no labeled samples".into());
    }
    Ok(PrototypeValidationReport {
        accuracy: correct as f32 / validation_indices.len() as f32,
        macro_accuracy: macro_average(&class_accuracies),
    })
}

fn macro_average(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f32>() / values.len() as f32
}

struct DetailedReport {
    accuracy: f32,
    false_accept_rate: f32,
    false_reject_rate: f32,
    raw_accuracy: f32,
    raw_false_accept_rate: f32,
    raw_false_reject_rate: f32,
    confusion: Vec<Vec<usize>>,
    raw_confusion: Vec<Vec<usize>>,
    // Raw counts behind the rates above, kept so confidence intervals can be
    // computed exactly instead of back-derived from rounded fractions.
    sample_count: usize,
    correct_count: usize,
    unknown_total: usize,
    false_accept_count: usize,
    known_total: usize,
    false_reject_count: usize,
}

fn top_two(logits: &[f32]) -> (usize, f32, f32) {
    let mut best_index = 0usize;
    let mut best = f32::NEG_INFINITY;
    let mut second = f32::NEG_INFINITY;
    for (index, value) in logits.iter().copied().enumerate() {
        if value > best {
            second = best;
            best = value;
            best_index = index;
        } else if value > second {
            second = value;
        }
    }
    (best_index, best, second)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CalibrationSample {
    label: usize,
    top_class: usize,
    margin: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RejectionCalibration {
    standard: f32,
    destructive: f32,
    /// Class-aware balanced accuracy of the chosen standard threshold on the
    /// calibration split (an in-sample, optimistic number).
    balanced_accuracy: f32,
    /// Largest margin among validation samples wrongly predicted as a
    /// destructive class (0.0 if there were none).
    largest_wrong_destructive_margin: f32,
}

fn next_up(value: f32) -> f32 {
    if value.is_nan() || value == f32::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f32::from_bits(1);
    }
    let bits = value.to_bits();
    f32::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

/// Class-aware balanced accuracy for a single rejection threshold.
///
/// An unknown sample is correct only if it is rejected. A known sample is
/// correct only if it is accepted **and** assigned its own class: a confident
/// wrong-class acceptance is an error, never a success.
fn calibration_objective(samples: &[CalibrationSample], threshold: f32) -> Option<f32> {
    let mut unknown_total = 0usize;
    let mut known_total = 0usize;
    let mut unknown_rejected = 0usize;
    let mut known_correct = 0usize;
    for sample in samples {
        let rejected = sample.top_class == 0 || sample.margin < threshold;
        if sample.label == 0 {
            unknown_total += 1;
            if rejected {
                unknown_rejected += 1;
            }
        } else {
            known_total += 1;
            if !rejected && sample.top_class == sample.label {
                known_correct += 1;
            }
        }
    }
    if unknown_total == 0 || known_total == 0 {
        return None;
    }
    Some(
        0.5 * (unknown_rejected as f32 / unknown_total as f32
            + known_correct as f32 / known_total as f32),
    )
}

fn derive_rejection_calibration(
    samples: &[CalibrationSample],
) -> Result<RejectionCalibration, Box<dyn Error>> {
    if samples.is_empty() {
        return Err("validation split is empty".into());
    }
    // Rejection is `margin < threshold`, so the distinct partitions are the
    // observed margins plus one value just above the largest margin (reject all).
    let mut candidates = vec![0.0_f32];
    for sample in samples.iter().filter(|sample| sample.top_class != 0) {
        candidates.push(sample.margin.max(0.0));
    }
    if let Some(maximum) = candidates.iter().copied().max_by(f32::total_cmp) {
        candidates.push(next_up(maximum));
    }
    candidates.sort_by(f32::total_cmp);
    candidates.dedup_by(|left, right| left.to_bits() == right.to_bits());

    let mut standard = 0.0_f32;
    let mut best = -1.0_f32;
    for threshold in candidates {
        let score = calibration_objective(samples, threshold)
            .ok_or("validation split must contain both unknown and known examples")?;
        if score > best || (score == best && threshold > standard) {
            best = score;
            standard = threshold;
        }
    }

    // Destructive classes: no validation sample that is *not* of the predicted
    // destructive class may be accepted, plus headroom and a floor.
    let largest_wrong_destructive_margin = samples
        .iter()
        .filter(|sample| is_destructive_class(sample.top_class) && sample.label != sample.top_class)
        .map(|sample| sample.margin.max(0.0))
        .fold(0.0_f32, f32::max);
    let zero_observed_wrong = if largest_wrong_destructive_margin > 0.0 {
        next_up(largest_wrong_destructive_margin) * DESTRUCTIVE_MARGIN_HEADROOM
    } else {
        0.0
    };
    let destructive = standard
        .max(zero_observed_wrong)
        .max(DESTRUCTIVE_MARGIN_FLOOR);
    if !standard.is_finite() || !destructive.is_finite() {
        return Err("rejection calibration produced a non-finite threshold".into());
    }
    Ok(RejectionCalibration {
        standard,
        destructive,
        balanced_accuracy: best,
        largest_wrong_destructive_margin,
    })
}

fn calibrate_rejection_thresholds(
    model: &Model,
    samples: &[Sample],
    indices: &[usize],
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<RejectionCalibration, Box<dyn Error>> {
    if indices.is_empty() {
        return Err("validation split is empty".into());
    }
    let mut calibration_samples = Vec::with_capacity(indices.len());
    for &index in indices {
        let pass = model.forward(&samples[index].features, mean, inverse_std)?;
        let (top_class, top, second) = top_two(&pass.logits);
        calibration_samples.push(CalibrationSample {
            label: samples[index].label,
            top_class,
            margin: top - second,
        });
    }
    derive_rejection_calibration(&calibration_samples)
}

fn evaluate_detailed(
    model: &Model,
    samples: &[Sample],
    indices: &[usize],
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<DetailedReport, Box<dyn Error>> {
    if indices.is_empty() {
        return Err("test split is empty".into());
    }
    let mut confusion = vec![vec![0usize; CLASSES]; CLASSES];
    let mut raw_confusion = vec![vec![0usize; CLASSES]; CLASSES];
    let mut correct = 0usize;
    let mut raw_correct = 0usize;
    let mut unknown_total = 0usize;
    let mut false_accepts = 0usize;
    let mut raw_false_accepts = 0usize;
    let mut known_total = 0usize;
    let mut false_rejects = 0usize;
    let mut raw_false_rejects = 0usize;
    for &index in indices {
        let sample = &samples[index];
        let pass = model.forward(&sample.features, mean, inverse_std)?;
        let (top_class, _, _) = top_two(&pass.logits);
        raw_confusion[sample.label][top_class] += 1;
        if top_class == sample.label {
            raw_correct += 1;
        }
        if sample.label == 0 {
            unknown_total += 1;
            if top_class != 0 {
                raw_false_accepts += 1;
            }
        } else {
            known_total += 1;
            if top_class == 0 {
                raw_false_rejects += 1;
            }
        }

        let decision = model.decide(&pass.logits);
        let rejected = decision.rejected;
        let predicted = decision.predicted;
        confusion[sample.label][predicted] += 1;
        if predicted == sample.label {
            correct += 1;
        }
        if sample.label == 0 && !rejected {
            false_accepts += 1;
        } else if sample.label != 0 && rejected {
            false_rejects += 1;
        }
    }
    Ok(DetailedReport {
        accuracy: correct as f32 / indices.len() as f32,
        false_accept_rate: ratio(false_accepts, unknown_total),
        false_reject_rate: ratio(false_rejects, known_total),
        raw_accuracy: raw_correct as f32 / indices.len() as f32,
        raw_false_accept_rate: ratio(raw_false_accepts, unknown_total),
        raw_false_reject_rate: ratio(raw_false_rejects, known_total),
        confusion,
        raw_confusion,
        sample_count: indices.len(),
        correct_count: correct,
        unknown_total,
        false_accept_count: false_accepts,
        known_total,
        false_reject_count: false_rejects,
    })
}

fn write_model(
    path: &Path,
    model: &Model,
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<(), Box<dyn Error>> {
    let hidden = model.b1.len();
    if !(4..=128).contains(&hidden)
        || model.w1.len() != INPUTS * hidden
        || model.w2.len() != hidden * CLASSES
        || model.b2.len() != CLASSES
        || mean.len() != INPUTS
        || inverse_std.len() != INPUTS
    {
        return Err("model or normalization tensors have inconsistent dimensions".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    file.write_all(MODEL_ARTIFACT_MAGIC)?;
    write_u32(&mut file, INPUTS as u32)?;
    write_u32(&mut file, model.b1.len() as u32)?;
    write_u32(&mut file, CLASSES as u32)?;
    write_u32(&mut file, FEATURE_FRAMES as u32)?;
    write_u32(&mut file, MEL_BANDS as u32)?;
    write_u32(&mut file, TEMPORAL_BINS as u32)?;
    write_u32(&mut file, FEATURE_CONTRACT_VERSION.len() as u32)?;
    file.write_all(FEATURE_CONTRACT_VERSION.as_bytes())?;
    for label in LABELS {
        write_u32(&mut file, label.len() as u32)?;
        file.write_all(label.as_bytes())?;
    }
    file.write_all(&model.reject_margin_threshold.to_le_bytes())?;
    file.write_all(&model.destructive_reject_margin_threshold.to_le_bytes())?;
    for values in [
        mean,
        inverse_std,
        &model.w1,
        &model.b1,
        &model.w2,
        &model.b2,
    ] {
        for value in values {
            file.write_all(&value.to_le_bytes())?;
        }
    }
    file.sync_all()?;
    Ok(())
}

fn write_normalization(
    path: &Path,
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<(), Box<dyn Error>> {
    if mean.len() != INPUTS || inverse_std.len() != INPUTS {
        return Err("normalization vectors have an invalid shape".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    file.write_all(NORMALIZATION_ARTIFACT_MAGIC)?;
    write_u32(&mut file, FEATURE_CONTRACT_VERSION.len() as u32)?;
    file.write_all(FEATURE_CONTRACT_VERSION.as_bytes())?;
    write_u32(&mut file, INPUTS as u32)?;
    for value in mean.iter().chain(inverse_std.iter()) {
        file.write_all(&value.to_le_bytes())?;
    }
    file.sync_all()?;
    Ok(())
}

fn write_mlir(
    path: &Path,
    model: &Model,
    mean: &[f32],
    inverse_std: &[f32],
) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let hidden = model.b1.len();
    if model.w1.len() != INPUTS * hidden
        || model.w2.len() != hidden * CLASSES
        || model.b2.len() != CLASSES
    {
        return Err("model tensors have inconsistent hidden-layer dimensions".into());
    }
    let mut mlir = String::new();
    writeln!(mlir, "// Generated by ZERO's Rust command-model trainer.")?;
    writeln!(
        mlir,
        "// Training-derived feature normalization is embedded in the NPU graph."
    )?;
    writeln!(
        mlir,
        "// Learned layers, margin rejection and final class selection execute on Phoenix NPU."
    )?;
    writeln!(mlir, "// zero-feature-contract: {FEATURE_CONTRACT_VERSION}")?;
    writeln!(mlir, "module {{")?;
    writeln!(
        mlir,
        "  func.func @zero_command_classifier(%input: tensor<{INPUTS}xf32>) -> tensor<1xi32> {{"
    )?;
    if mean.len() != INPUTS || inverse_std.len() != INPUTS {
        return Err("normalization vectors have an invalid shape".into());
    }
    if mean.iter().any(|value| !value.is_finite())
        || inverse_std
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err("normalization vectors contain invalid values".into());
    }
    write_dense_matrix(&mut mlir, "mean", mean, 1, INPUTS)?;
    write_dense_matrix(&mut mlir, "inverse_std", inverse_std, 1, INPUTS)?;
    write_dense_matrix(&mut mlir, "w1", &model.w1, INPUTS, hidden)?;
    write_dense_matrix(&mut mlir, "b1", &model.b1, 1, hidden)?;
    write_dense_matrix(&mut mlir, "w2", &model.w2, hidden, CLASSES)?;
    write_dense_matrix(&mut mlir, "b2", &model.b2, 1, CLASSES)?;

    writeln!(mlir, "    %zero = arith.constant 0.0 : f32")?;
    writeln!(mlir, "    %input_2d = tensor.expand_shape %input [[0, 1]] output_shape [1, {INPUTS}] : tensor<{INPUTS}xf32> into tensor<1x{INPUTS}xf32>")?;
    writeln!(
        mlir,
        "    %empty_normalized = tensor.empty() : tensor<1x{INPUTS}xf32>"
    )?;
    writeln!(mlir, "    %normalized_input = linalg.generic {{")?;
    writeln!(mlir, "      indexing_maps = [")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>")?;
    writeln!(mlir, "      ],")?;
    writeln!(mlir, "      iterator_types = [\"parallel\", \"parallel\"]")?;
    writeln!(mlir, "    }} ins(%input_2d, %mean, %inverse_std : tensor<1x{INPUTS}xf32>, tensor<1x{INPUTS}xf32>, tensor<1x{INPUTS}xf32>)")?;
    writeln!(
        mlir,
        "      outs(%empty_normalized : tensor<1x{INPUTS}xf32>) {{"
    )?;
    writeln!(
        mlir,
        "      ^bb0(%value: f32, %mean_value: f32, %scale: f32, %unused: f32):"
    )?;
    writeln!(
        mlir,
        "        %centered = arith.subf %value, %mean_value : f32"
    )?;
    writeln!(
        mlir,
        "        %normalized = arith.mulf %centered, %scale : f32"
    )?;
    writeln!(mlir, "        linalg.yield %normalized : f32")?;
    writeln!(mlir, "    }} -> tensor<1x{INPUTS}xf32>")?;
    writeln!(
        mlir,
        "    %empty_hidden = tensor.empty() : tensor<1x{hidden}xf32>"
    )?;
    writeln!(mlir, "    %init_hidden = linalg.fill ins(%zero : f32) outs(%empty_hidden : tensor<1x{hidden}xf32>) -> tensor<1x{hidden}xf32>")?;
    writeln!(mlir, "    %product_hidden = linalg.matmul ins(%normalized_input, %w1 : tensor<1x{INPUTS}xf32>, tensor<{INPUTS}x{hidden}xf32>) outs(%init_hidden : tensor<1x{hidden}xf32>) -> tensor<1x{hidden}xf32>")?;
    writeln!(mlir, "    %hidden = linalg.generic {{")?;
    writeln!(mlir, "      indexing_maps = [")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>")?;
    writeln!(mlir, "      ],")?;
    writeln!(mlir, "      iterator_types = [\"parallel\", \"parallel\"]")?;
    writeln!(
        mlir,
        "    }} ins(%product_hidden, %b1 : tensor<1x{hidden}xf32>, tensor<1x{hidden}xf32>)"
    )?;
    writeln!(
        mlir,
        "      outs(%empty_hidden : tensor<1x{hidden}xf32>) {{"
    )?;
    writeln!(mlir, "      ^bb0(%value: f32, %bias: f32, %unused: f32):")?;
    writeln!(mlir, "        %sum = arith.addf %value, %bias : f32")?;
    writeln!(mlir, "        %relu = arith.maximumf %sum, %zero : f32")?;
    writeln!(mlir, "        linalg.yield %relu : f32")?;
    writeln!(mlir, "    }} -> tensor<1x{hidden}xf32>")?;

    writeln!(
        mlir,
        "    %empty_scores = tensor.empty() : tensor<1x{CLASSES}xf32>"
    )?;
    writeln!(mlir, "    %init_scores = linalg.fill ins(%zero : f32) outs(%empty_scores : tensor<1x{CLASSES}xf32>) -> tensor<1x{CLASSES}xf32>")?;
    writeln!(mlir, "    %product_scores = linalg.matmul ins(%hidden, %w2 : tensor<1x{hidden}xf32>, tensor<{hidden}x{CLASSES}xf32>) outs(%init_scores : tensor<1x{CLASSES}xf32>) -> tensor<1x{CLASSES}xf32>")?;
    writeln!(mlir, "    %scores = linalg.generic {{")?;
    writeln!(mlir, "      indexing_maps = [")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>,")?;
    writeln!(mlir, "        affine_map<(d0, d1) -> (d0, d1)>")?;
    writeln!(mlir, "      ],")?;
    writeln!(mlir, "      iterator_types = [\"parallel\", \"parallel\"]")?;
    writeln!(
        mlir,
        "    }} ins(%product_scores, %b2 : tensor<1x{CLASSES}xf32>, tensor<1x{CLASSES}xf32>)"
    )?;
    writeln!(
        mlir,
        "      outs(%empty_scores : tensor<1x{CLASSES}xf32>) {{"
    )?;
    writeln!(mlir, "      ^bb0(%value: f32, %bias: f32, %unused: f32):")?;
    writeln!(mlir, "        %sum = arith.addf %value, %bias : f32")?;
    writeln!(mlir, "        linalg.yield %sum : f32")?;
    writeln!(mlir, "    }} -> tensor<1x{CLASSES}xf32>")?;

    for class in 0..CLASSES {
        writeln!(mlir, "    %idx{class} = arith.constant {class} : index")?;
        writeln!(mlir, "    %id{class} = arith.constant {class} : i32")?;
        writeln!(mlir, "    %score{class} = tensor.extract %scores[%idx0, %idx{class}] : tensor<1x{CLASSES}xf32>")?;
    }
    writeln!(mlir, "    %cmp1 = arith.cmpf ogt, %score1, %score0 : f32")?;
    writeln!(
        mlir,
        "    %top1 = arith.select %cmp1, %score1, %score0 : f32"
    )?;
    writeln!(
        mlir,
        "    %second1 = arith.select %cmp1, %score0, %score1 : f32"
    )?;
    writeln!(mlir, "    %class1 = arith.select %cmp1, %id1, %id0 : i32")?;
    for class in 2..CLASSES {
        let previous = class - 1;
        writeln!(
            mlir,
            "    %is_top{class} = arith.cmpf ogt, %score{class}, %top{previous} : f32"
        )?;
        writeln!(
            mlir,
            "    %is_second{class} = arith.cmpf ogt, %score{class}, %second{previous} : f32"
        )?;
        writeln!(mlir, "    %second_candidate{class} = arith.select %is_second{class}, %score{class}, %second{previous} : f32")?;
        writeln!(mlir, "    %second{class} = arith.select %is_top{class}, %top{previous}, %second_candidate{class} : f32")?;
        writeln!(
            mlir,
            "    %top{class} = arith.select %is_top{class}, %score{class}, %top{previous} : f32"
        )?;
        writeln!(
            mlir,
            "    %class{class} = arith.select %is_top{class}, %id{class}, %class{previous} : i32"
        )?;
    }
    writeln!(
        mlir,
        "    %margin = arith.subf %top{}, %second{} : f32",
        CLASSES - 1,
        CLASSES - 1
    )?;
    writeln!(
        mlir,
        "    %reject_threshold = arith.constant {:.8} : f32",
        model.reject_margin_threshold
    )?;
    writeln!(
        mlir,
        "    %destructive_reject_threshold = arith.constant {:.8} : f32",
        model
            .destructive_reject_margin_threshold
            .max(model.reject_margin_threshold)
    )?;
    // The winning class is destructive when it equals any destructive label id.
    let destructive_ids: Vec<usize> = (0..CLASSES)
        .filter(|id| is_destructive_class(*id))
        .collect();
    if destructive_ids.is_empty() {
        return Err("no destructive classes are defined for the margin policy".into());
    }
    for (position, id) in destructive_ids.iter().enumerate() {
        writeln!(
            mlir,
            "    %is_destructive_id{position} = arith.cmpi eq, %class{}, %id{id} : i32",
            CLASSES - 1
        )?;
    }
    let mut destructive_any = String::from("%is_destructive_id0");
    for position in 1..destructive_ids.len() {
        writeln!(
            mlir,
            "    %is_destructive_acc{position} = arith.ori {destructive_any}, %is_destructive_id{position} : i1"
        )?;
        destructive_any = format!("%is_destructive_acc{position}");
    }
    writeln!(
        mlir,
        "    %class_reject_threshold = arith.select {destructive_any}, %destructive_reject_threshold, %reject_threshold : f32"
    )?;
    writeln!(
        mlir,
        "    %low_confidence = arith.cmpf olt, %margin, %class_reject_threshold : f32"
    )?;
    writeln!(
        mlir,
        "    %top_is_unknown = arith.cmpi eq, %class{}, %id0 : i32",
        CLASSES - 1
    )?;
    writeln!(
        mlir,
        "    %reject = arith.ori %top_is_unknown, %low_confidence : i1"
    )?;
    writeln!(
        mlir,
        "    %selected_class = arith.select %reject, %id0, %class{} : i32",
        CLASSES - 1
    )?;
    writeln!(
        mlir,
        "    %result = tensor.from_elements %selected_class : tensor<1xi32>"
    )?;
    writeln!(mlir, "    return %result : tensor<1xi32>")?;
    writeln!(mlir, "  }}")?;
    writeln!(mlir, "}}")?;

    fs::write(path, mlir)?;
    Ok(())
}

fn write_dense_matrix(
    output: &mut String,
    name: &str,
    values: &[f32],
    rows: usize,
    columns: usize,
) -> Result<(), Box<dyn Error>> {
    if values.len() != rows * columns {
        return Err(format!("dense tensor {name} has an invalid element count").into());
    }
    writeln!(output, "    %{name} = arith.constant dense<[")?;
    for row in 0..rows {
        write!(output, "      [")?;
        for column in 0..columns {
            if column > 0 {
                write!(output, ", ")?;
            }
            write!(output, "{:.8}", values[row * columns + column])?;
        }
        writeln!(output, "]{}", if row + 1 < rows { "," } else { "" })?;
    }
    writeln!(output, "    ]> : tensor<{rows}x{columns}xf32>")?;
    Ok(())
}

struct ReleaseManifestInput<'a> {
    path: &'a Path,
    model: &'a Model,
    report: &'a DetailedReport,
    rows: &'a [Row],
    max_epochs: usize,
    seed: u64,
    split_mode: SplitMode,
    weight_decay: f32,
    augment_training: bool,
    integrity_path: &'a Path,
    integrity_sha256: &'a str,
    selection: Option<&'a SelectionSummary>,
    validation_samples: usize,
}

fn distribution_scope(split_mode: SplitMode) -> &'static str {
    match split_mode {
        SplitMode::SessionIndependent => "PERSONAL_ONLY",
        SplitMode::SpeakerIndependent => "REQUIRES_SOURCE_LICENCE_REVIEW",
    }
}

fn write_release_manifest(input: ReleaseManifestInput<'_>) -> Result<(), Box<dyn Error>> {
    let ReleaseManifestInput {
        path,
        model,
        report,
        rows,
        max_epochs,
        seed,
        split_mode,
        weight_decay,
        augment_training,
        integrity_path,
        integrity_sha256,
        selection,
        validation_samples,
    } = input;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let sources: BTreeSet<&str> = rows.iter().map(|row| row.source_id.as_str()).collect();
    let licenses: BTreeSet<&str> = rows.iter().map(|row| row.license_id.as_str()).collect();
    let consent_scopes: BTreeSet<&str> =
        rows.iter().map(|row| row.consent_scope.as_str()).collect();
    let train_count = rows.iter().filter(|row| row.split == Split::Train).count();
    let validation_count = rows
        .iter()
        .filter(|row| row.split == Split::Validation)
        .count();
    let test_count = rows.iter().filter(|row| row.split == Split::Test).count();
    let session_count: usize = rows
        .iter()
        .map(|row| row.session_id.as_str())
        .collect::<BTreeSet<_>>()
        .len();

    let mut file = fs::File::create(path)?;
    writeln!(file, "# ZERO command model v1 — training candidate")?;
    writeln!(file)?;
    writeln!(
        file,
        "- Status: trained candidate; Phoenix model acceptance is pending"
    )?;
    writeln!(
        file,
        "- Architecture: MLP {INPUTS} → {} → {CLASSES}",
        model.b1.len()
    )?;
    writeln!(file, "- Feature contract: {FEATURE_CONTRACT_VERSION}")?;
    writeln!(
        file,
        "- Training-derived normalization: embedded in NPU graph"
    )?;
    writeln!(
        file,
        "- Artifact/sample integrity manifest: {}",
        integrity_path.display()
    )?;
    writeln!(
        file,
        "- Artifact/sample integrity manifest SHA-256: {integrity_sha256}"
    )?;
    writeln!(file, "- Raw log-Mel bands: {MEL_BANDS}")?;
    writeln!(
        file,
        "- Temporal-moment feature shape: [{TEMPORAL_BINS}, {FEATURE_CHANNELS}]"
    )?;
    writeln!(
        file,
        "- Each bin stores 40 band means followed by 40 band standard deviations"
    )?;
    writeln!(file, "- Flattened input count: {INPUTS}")?;
    writeln!(file, "- Output: one NPU-selected i32 class ID")?;
    writeln!(
        file,
        "- NPU graph: dense + ReLU + dense + top-two margin rejection + class selection"
    )?;
    writeln!(
        file,
        "- Host inference: no learned operations, confidence, rejection or argmax"
    )?;
    writeln!(file, "- Split policy: {split_mode:?}")?;
    writeln!(
        file,
        "- Distribution scope: {}",
        distribution_scope(split_mode)
    )?;
    writeln!(file, "- Maximum training epochs: {max_epochs}")?;
    writeln!(file, "- Random seed: {seed}")?;
    writeln!(file, "- AdamW weight decay: {weight_decay:.8}")?;
    writeln!(
        file,
        "- Train-only feature augmentation: {}",
        if augment_training {
            "enabled"
        } else {
            "disabled"
        }
    )?;
    if augment_training {
        writeln!(
            file,
            "- Augmentation policy: normalized gain ±0.04, feature noise ±0.015, 50% temporal-bin mask, 50% frequency mask width 1..=3"
        )?;
    }
    writeln!(
        file,
        "- Validation-calibrated rejection margin: {:.8}",
        model.reject_margin_threshold
    )?;
    writeln!(
        file,
        "- Destructive-class (shutdown/restart) rejection margin: {:.8} (provisional conservative policy: wrong-destructive validation margin x {DESTRUCTIVE_MARGIN_HEADROOM}, floor {DESTRUCTIVE_MARGIN_FLOOR}; not an owner-approved threshold)",
        model.destructive_reject_margin_threshold
    )?;
    writeln!(file, "- Distinct recording sessions: {session_count}")?;
    let smallest_class_support = report
        .confusion
        .iter()
        .map(|row| row.iter().sum::<usize>())
        .min()
        .unwrap_or(0);
    writeln!(file, "\n## Statistical limitations\n")?;
    if let Some(interval) = stats::wilson_interval(report.correct_count, report.sample_count) {
        writeln!(
            file,
            "- Held-out accuracy {:.1}% ({}/{}), 95% Wilson interval {:.1}%..{:.1}%.",
            report.accuracy * 100.0,
            report.correct_count,
            report.sample_count,
            interval.low * 100.0,
            interval.high * 100.0
        )?;
    }
    for line in stats::sample_size_limitations(
        report.sample_count,
        validation_samples,
        smallest_class_support,
        session_count,
        selection,
    ) {
        writeln!(file, "- {line}")?;
    }
    writeln!(file)?;
    writeln!(
        file,
        "- Minimum examples per class per split: {MIN_SAMPLES_PER_CLASS_PER_SPLIT}"
    )?;
    writeln!(
        file,
        "- Train/validation/test rows: {train_count}/{validation_count}/{test_count}"
    )?;
    writeln!(
        file,
        "- Test accuracy after rejection: {:.8}",
        report.accuracy
    )?;
    writeln!(
        file,
        "- Test false-accept rate: {:.8}",
        report.false_accept_rate
    )?;
    writeln!(
        file,
        "- Test false-reject rate: {:.8}",
        report.false_reject_rate
    )?;
    writeln!(
        file,
        "- Raw test accuracy before rejection: {:.8}",
        report.raw_accuracy
    )?;
    writeln!(
        file,
        "- Raw unknown false-accept rate before rejection: {:.8}",
        report.raw_false_accept_rate
    )?;
    writeln!(
        file,
        "- Raw known false-reject rate before rejection: {:.8}",
        report.raw_false_reject_rate
    )?;
    writeln!(file)?;
    writeln!(file, "## Ordered class IDs")?;
    for (class_id, label) in LABELS.iter().enumerate() {
        writeln!(file, "- {class_id}: {label}")?;
    }
    writeln!(file)?;
    writeln!(file, "## Recorded provenance markers")?;
    writeln!(
        file,
        "Source IDs: {}",
        sources.into_iter().collect::<Vec<_>>().join(", ")
    )?;
    writeln!(
        file,
        "Licence IDs: {}",
        licenses.into_iter().collect::<Vec<_>>().join(", ")
    )?;
    writeln!(
        file,
        "Consent scopes: {}",
        consent_scopes.into_iter().collect::<Vec<_>>().join(", ")
    )?;
    writeln!(file)?;
    writeln!(file, "Licence IDs and consent markers are provenance metadata, not automated legal approval. Review source terms before redistributing this model.")?;
    writeln!(file, "NPU inference was not run by this training process. Compile and execute the generated MLIR/VMFB on Phoenix before accepting the model.")?;
    file.sync_all()?;
    Ok(())
}

fn write_artifact_integrity(
    path: &Path,
    artifacts: &[(&str, &Path)],
    samples: &[Sample],
) -> Result<String, Box<dyn Error>> {
    let mut entries = Vec::with_capacity(artifacts.len() + samples.len());
    for (name, artifact_path) in artifacts {
        let bytes = fs::read(artifact_path)?;
        entries.push(((*name).to_owned(), sha256_hex(&bytes)));
    }
    for sample in samples {
        entries.push((
            format!("sample:{}", sample.sample_id),
            sample.audio_sha256.clone(),
        ));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let mut content = String::from("artifact_or_sample_id\tsha256\n");
    for (name, digest) in entries {
        writeln!(content, "{name}\t{digest}")?;
    }
    fs::write(path, content.as_bytes())?;
    Ok(sha256_hex(content.as_bytes()))
}

fn write_learning_curve(path: &Path, epochs: &[EpochMetrics]) -> Result<(), Box<dyn Error>> {
    if epochs.is_empty() {
        return Err("learning curve cannot be empty".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    writeln!(
        file,
        "epoch\ttrain_accuracy\ttrain_loss\ttrain_macro_accuracy\ttrain_macro_loss\tvalidation_accuracy\tvalidation_loss\tvalidation_macro_accuracy\tvalidation_macro_loss"
    )?;
    for row in epochs {
        writeln!(
            file,
            "{}\t{:.8}\t{:.8}\t{:.8}\t{:.8}\t{:.8}\t{:.8}\t{:.8}\t{:.8}",
            row.epoch,
            row.train_accuracy,
            row.train_loss,
            row.train_macro_accuracy,
            row.train_macro_loss,
            row.validation_accuracy,
            row.validation_loss,
            row.validation_macro_accuracy,
            row.validation_macro_loss
        )?;
    }
    file.sync_all()?;
    Ok(())
}

fn print_interval(name: &str, successes: usize, total: usize) {
    match stats::wilson_interval(successes, total) {
        Some(interval) => println!(
            "{name}={:.6}..{:.6} ({successes}/{total}, 95% Wilson)",
            interval.low, interval.high
        ),
        None => println!("{name}=undefined (no samples)"),
    }
}

fn print_selection_bias(selection: Option<&SelectionSummary>, validation_samples: usize) {
    let Some(selection) = selection else {
        return;
    };
    println!("VALIDATION_EPOCHS_EXAMINED={}", selection.epochs_examined);
    println!(
        "VALIDATION_SELECTION_BIAS=best_of_{}_epochs_on_{}_validation_samples (median {:.6}, mean {:.6}, optimism_vs_median {:.6})",
        selection.epochs_examined,
        validation_samples,
        selection.median_over_epochs,
        selection.mean_over_epochs,
        selection.optimism_vs_median
    );
    println!("VALIDATION_SCORE_IS_OPTIMISTIC=YES (selected as the maximum on the same split; not an estimate of held-out performance)");
}

/// Writes `<metric>_ci95_low` and `<metric>_ci95_high` (Wilson) rows, or a
/// single `<metric>_ci95` row marked `undefined` when there is no denominator.
fn write_interval_rows(
    file: &mut fs::File,
    metric: &str,
    class_id: &str,
    label: &str,
    successes: usize,
    total: usize,
) -> Result<(), Box<dyn Error>> {
    match stats::wilson_interval(successes, total) {
        Some(interval) => {
            writeln!(
                file,
                "{metric}_ci95_low\t{class_id}\t{label}\t{:.8}",
                interval.low
            )?;
            writeln!(
                file,
                "{metric}_ci95_high\t{class_id}\t{label}\t{:.8}",
                interval.high
            )?;
        }
        None => writeln!(file, "{metric}_ci95\t{class_id}\t{label}\tundefined")?,
    }
    Ok(())
}

fn write_metrics(
    path: &Path,
    report: &DetailedReport,
    selection: Option<&SelectionSummary>,
    validation_samples: usize,
) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    writeln!(file, "metric\tclass_id\tlabel\tvalue")?;
    writeln!(file, "accuracy\tall\tall\t{:.8}", report.accuracy)?;
    writeln!(
        file,
        "false_accept_rate\tunknown\tunknown\t{:.8}",
        report.false_accept_rate
    )?;
    writeln!(
        file,
        "false_reject_rate\tknown\tknown\t{:.8}",
        report.false_reject_rate
    )?;
    writeln!(
        file,
        "unintended_destructive_activations\tdestructive\tdestructive\t{}",
        unintended_destructive_activations(&report.confusion)
    )?;
    write_interval_rows(
        &mut file,
        "accuracy",
        "all",
        "all",
        report.correct_count,
        report.sample_count,
    )?;
    writeln!(file, "sample_count\tall\tall\t{}", report.sample_count)?;
    writeln!(
        file,
        "false_accept_sample_count\tunknown\tunknown\t{}",
        report.unknown_total
    )?;
    write_interval_rows(
        &mut file,
        "false_accept_rate",
        "unknown",
        "unknown",
        report.false_accept_count,
        report.unknown_total,
    )?;
    writeln!(
        file,
        "false_reject_sample_count\tknown\tknown\t{}",
        report.known_total
    )?;
    write_interval_rows(
        &mut file,
        "false_reject_rate",
        "known",
        "known",
        report.false_reject_count,
        report.known_total,
    )?;
    let unintended = unintended_destructive_activations(&report.confusion);
    write_interval_rows(
        &mut file,
        "unintended_destructive_activation_rate",
        "destructive",
        "destructive",
        unintended,
        report.sample_count,
    )?;
    if let Some(selection) = selection {
        writeln!(
            file,
            "validation_sample_count\tall\tall\t{validation_samples}"
        )?;
        writeln!(
            file,
            "validation_epochs_examined\tall\tall\t{}",
            selection.epochs_examined
        )?;
        writeln!(
            file,
            "validation_selected_macro_accuracy\tall\tall\t{:.8}",
            selection.selected
        )?;
        writeln!(
            file,
            "validation_mean_macro_accuracy_over_epochs\tall\tall\t{:.8}",
            selection.mean_over_epochs
        )?;
        writeln!(
            file,
            "validation_median_macro_accuracy_over_epochs\tall\tall\t{:.8}",
            selection.median_over_epochs
        )?;
        writeln!(
            file,
            "validation_selection_optimism_vs_median\tall\tall\t{:.8}",
            selection.optimism_vs_median
        )?;
    }
    writeln!(file, "raw_accuracy\tall\tall\t{:.8}", report.raw_accuracy)?;
    writeln!(
        file,
        "raw_false_accept_rate\tunknown\tunknown\t{:.8}",
        report.raw_false_accept_rate
    )?;
    writeln!(
        file,
        "raw_false_reject_rate\tknown\tknown\t{:.8}",
        report.raw_false_reject_rate
    )?;
    for class in 0..CLASSES {
        let true_positive = report.confusion[class][class];
        let predicted_count: usize = (0..CLASSES)
            .map(|actual| report.confusion[actual][class])
            .sum();
        let actual_count: usize = report.confusion[class].iter().sum();
        let precision = ratio(true_positive, predicted_count);
        let recall = ratio(true_positive, actual_count);
        writeln!(
            file,
            "precision\t{class}\t{}\t{precision:.8}",
            LABELS[class]
        )?;
        writeln!(file, "recall\t{class}\t{}\t{recall:.8}", LABELS[class])?;
        writeln!(file, "support\t{class}\t{}\t{actual_count}", LABELS[class])?;
        write_interval_rows(
            &mut file,
            "recall",
            &class.to_string(),
            LABELS[class],
            true_positive,
            actual_count,
        )?;
        write_interval_rows(
            &mut file,
            "precision",
            &class.to_string(),
            LABELS[class],
            true_positive,
            predicted_count,
        )?;
    }
    writeln!(file, "\nconfusion_matrix\tactual\\predicted")?;
    write!(file, "actual")?;
    for label in LABELS {
        write!(file, "\t{label}")?;
    }
    writeln!(file)?;
    for (actual, row) in report.confusion.iter().enumerate() {
        write!(file, "{}", LABELS[actual])?;
        for count in row {
            write!(file, "\t{count}")?;
        }
        writeln!(file)?;
    }
    writeln!(file, "\nraw_confusion_matrix\tclassifier_before_rejection")?;
    write!(file, "actual")?;
    for label in LABELS {
        write!(file, "\t{label}")?;
    }
    writeln!(file)?;
    for (actual, row) in report.raw_confusion.iter().enumerate() {
        write!(file, "{}", LABELS[actual])?;
        for count in row {
            write!(file, "\t{count}")?;
        }
        writeln!(file)?;
    }
    file.sync_all()?;
    Ok(())
}

/// Samples whose final prediction was a destructive class that was not their
/// true label (including unknown speech accepted as `shutdown`/`restart`).
fn unintended_destructive_activations(confusion: &[Vec<usize>]) -> usize {
    (0..CLASSES)
        .filter(|class| is_destructive_class(*class))
        .map(|class| {
            (0..CLASSES)
                .filter(|actual| *actual != class)
                .map(|actual| confusion[actual][class])
                .sum::<usize>()
        })
        .sum()
}

fn ratio(numerator: usize, denominator: usize) -> f32 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f32 / denominator as f32
    }
}

fn write_u32(writer: &mut impl Write, value: u32) -> io::Result<()> {
    writer.write_all(&value.to_le_bytes())
}

fn softmax(logits: &[f32]) -> Vec<f32> {
    let maximum = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut probabilities: Vec<f32> = logits
        .iter()
        .map(|value| (*value - maximum).exp())
        .collect();
    let sum: f32 = probabilities.iter().sum();
    if sum.is_finite() && sum > 0.0 {
        for value in &mut probabilities {
            *value /= sum;
        }
    }
    probabilities
}

fn argmax(values: &[f32]) -> usize {
    let mut best_index = 0usize;
    let mut best_value = f32::NEG_INFINITY;
    for (index, value) in values.iter().enumerate() {
        if *value > best_value {
            best_value = *value;
            best_index = index;
        }
    }
    best_index
}

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u32 << 24) as f32
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for index in (1..values.len()).rev() {
            let swap = (self.next() as usize) % (index + 1);
            values.swap(index, swap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_independent_model_is_marked_personal_only() {
        assert_eq!(
            distribution_scope(SplitMode::SessionIndependent),
            "PERSONAL_ONLY"
        );
        assert_eq!(
            distribution_scope(SplitMode::SpeakerIndependent),
            "REQUIRES_SOURCE_LICENCE_REVIEW"
        );
    }

    #[test]
    fn training_augmentation_is_deterministic_and_does_not_mutate_source() {
        let features = vec![0.25_f32; INPUTS];
        let original = features.clone();
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        let mut first_rng = XorShift64::new(42);
        let mut second_rng = XorShift64::new(42);
        let first =
            augment_training_features(&features, &mean, &inverse_std, &mut first_rng).unwrap();
        let second =
            augment_training_features(&features, &mean, &inverse_std, &mut second_rng).unwrap();
        assert_eq!(first, second);
        assert_ne!(first, original);
        assert_eq!(features, original);
        assert!(first.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn training_augmentation_rejects_invalid_normalization() {
        let features = vec![0.25_f32; INPUTS];
        let mean = vec![0.0_f32; INPUTS];
        let mut inverse_std = vec![1.0_f32; INPUTS];
        inverse_std[0] = 0.0;
        let mut rng = XorShift64::new(42);
        assert!(augment_training_features(&features, &mean, &inverse_std, &mut rng).is_err());
    }

    #[test]
    fn adamw_applies_decoupled_weight_decay_to_parameters() {
        let mut optimizer = AdamState::new(1);
        let mut parameters = [2.0_f32];
        optimizer.update(&mut parameters, &[0.0], 0.1, 1, 0.5);
        assert!((parameters[0] - 1.9).abs() < 1.0e-6);
    }

    #[test]
    fn adamw_zero_decay_preserves_zero_gradient_parameters() {
        let mut optimizer = AdamState::new(1);
        let mut parameters = [2.0_f32];
        optimizer.update(&mut parameters, &[0.0], 0.1, 1, 0.0);
        assert_eq!(parameters[0], 2.0);
    }

    #[test]
    fn learning_curve_artifact_is_tab_delimited_and_preserves_epoch_metrics() {
        let path =
            std::env::temp_dir().join(format!("zero-learning-curve-{}.tsv", std::process::id()));
        let rows = [EpochMetrics {
            epoch: 3,
            train_accuracy: 0.75,
            train_loss: 0.5,
            train_macro_accuracy: 0.75,
            train_macro_loss: 0.5,
            validation_accuracy: 0.6,
            validation_loss: 0.8,
            validation_macro_accuracy: 0.6,
            validation_macro_loss: 0.8,
        }];
        write_learning_curve(&path, &rows).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        let mut lines = content.lines();
        let header = lines.next().unwrap();
        assert_eq!(header.split('\t').count(), 9);
        let values = lines.next().unwrap();
        assert_eq!(values.split('\t').count(), 9);
        assert!(values.starts_with("3\t0.75000000\t0.50000000"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn command_v1_label_order_matches_core_contract() {
        assert_eq!(LABELS[0], "unknown");
        assert_eq!(LABELS[5], "open_terminal");
        assert_eq!(LABELS[8], "restart");
    }

    #[test]
    fn softmax_is_finite_and_normalized_for_large_logits() {
        let probabilities = softmax(&[1000.0, 1001.0, 999.0]);
        let sum: f32 = probabilities.iter().sum();
        assert!(probabilities.iter().all(|value| value.is_finite()));
        assert!((sum - 1.0).abs() < 1.0e-6);
    }

    #[test]
    fn argmax_is_deterministic_on_ties() {
        assert_eq!(argmax(&[0.2, 0.7, 0.7, 0.1]), 1);
    }

    #[test]
    fn macro_average_weights_each_class_equally() {
        assert!((macro_average(&[1.0, 0.0, 0.5]) - 0.5).abs() < 1.0e-6);
        assert_eq!(macro_average(&[]), 0.0);
    }

    #[test]
    fn validation_only_training_never_reads_held_out_test_audio() {
        assert!(include_feature_row(Split::Train, true));
        assert!(include_feature_row(Split::Validation, true));
        assert!(!include_feature_row(Split::Test, true));
        assert!(include_feature_row(Split::Test, false));
    }

    #[test]
    fn nearest_centroid_baseline_uses_training_prototypes_only() {
        let mut samples = Vec::new();
        let mut train_indices = Vec::new();
        let mut validation_indices = Vec::new();
        for label in 0..CLASSES {
            for split in [Split::Train, Split::Validation] {
                let mut features = vec![0.0_f32; INPUTS];
                features[label] = 1.0;
                let index = samples.len();
                samples.push(Sample {
                    sample_id: format!("sample-{label}-{split:?}"),
                    audio_sha256: String::new(),
                    features,
                    label,
                    split,
                });
                match split {
                    Split::Train => train_indices.push(index),
                    Split::Validation => validation_indices.push(index),
                    Split::Test => unreachable!(),
                }
            }
        }
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];

        let report = evaluate_nearest_centroid(
            &samples,
            &train_indices,
            &validation_indices,
            &mean,
            &inverse_std,
        )
        .unwrap();

        assert_eq!(report.accuracy, 1.0);
        assert_eq!(report.macro_accuracy, 1.0);
    }

    #[test]
    fn validation_only_manifest_loading_skips_test_metadata_and_paths() {
        let root =
            std::env::temp_dir().join(format!("zero-validation-seal-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("train.wav"), b"").unwrap();
        fs::write(root.join("validation.wav"), b"").unwrap();
        let manifest = root.join("manifest.tsv");
        fs::write(
            &manifest,
            concat!(
                "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope\n",
                "train-1\tspeaker-1\ttrain-1\ttrain\tunknown\ttrain phrase\ttrain.wav\tsource\tlicense\tpersonal\n",
                "validation-1\tspeaker-1\tvalidation-1\tvalidation\tunknown\tvalidation phrase\tvalidation.wav\tsource\tlicense\tpersonal\n",
                "ignored-test\t\ttest-session\ttest\tNOT_A_LABEL\t\t/missing/test.wav\t\t\tplaceholder\n"
            ),
        )
        .unwrap();

        let rows =
            read_manifest(&root, &manifest, SplitMode::SessionIndependent, None, true).unwrap();

        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.split != Split::Test));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn validation_session_filter_keeps_train_test_and_only_selected_validation() {
        assert!(include_manifest_row(
            Split::Train,
            "train-a",
            Some("validation-a")
        ));
        assert!(include_manifest_row(
            Split::Test,
            "test-a",
            Some("validation-a")
        ));
        assert!(include_manifest_row(
            Split::Validation,
            "validation-a",
            Some("validation-a")
        ));
        assert!(!include_manifest_row(
            Split::Validation,
            "validation-b",
            Some("validation-a")
        ));
        assert!(include_manifest_row(
            Split::Validation,
            "validation-b",
            None
        ));
    }

    #[test]
    fn detailed_evaluation_separates_classifier_errors_from_rejection_errors() {
        let mut model = Model::new(7, DEFAULT_HIDDEN);
        model.w1.fill(0.0);
        model.b1.fill(0.0);
        model.w2.fill(0.0);
        model.b2.fill(0.0);
        model.b2[1] = 2.0;
        model.reject_margin_threshold = 3.0;
        let samples = vec![
            Sample {
                sample_id: "unknown".to_owned(),
                audio_sha256: String::new(),
                features: vec![0.0; INPUTS],
                label: 0,
                split: Split::Test,
            },
            Sample {
                sample_id: "show-time".to_owned(),
                audio_sha256: String::new(),
                features: vec![0.0; INPUTS],
                label: 1,
                split: Split::Test,
            },
        ];
        let report = evaluate_detailed(
            &model,
            &samples,
            &[0, 1],
            &vec![0.0; INPUTS],
            &vec![1.0; INPUTS],
        )
        .unwrap();
        assert!((report.raw_accuracy - 0.5).abs() < 1.0e-6);
        assert!((report.raw_false_accept_rate - 1.0).abs() < 1.0e-6);
        assert_eq!(report.raw_false_reject_rate, 0.0);
        assert_eq!(report.raw_confusion[0][1], 1);
        assert_eq!(report.raw_confusion[1][1], 1);
        assert!((report.accuracy - 0.5).abs() < 1.0e-6);
        assert_eq!(report.false_accept_rate, 0.0);
        assert_eq!(report.false_reject_rate, 1.0);
        assert_eq!(report.confusion[0][0], 1);
        assert_eq!(report.confusion[1][0], 1);

        let path =
            std::env::temp_dir().join(format!("zero-raw-metrics-{}.tsv", std::process::id()));
        write_metrics(&path, &report, None, 0).unwrap();
        let metrics = fs::read_to_string(&path).unwrap();
        assert!(metrics.contains("raw_accuracy\tall\tall\t0.50000000"));
        assert!(metrics.contains("raw_false_accept_rate\tunknown\tunknown\t1.00000000"));
        assert!(metrics.contains("raw_confusion_matrix\tclassifier_before_rejection"));
        assert!(metrics.contains("confusion_matrix\tactual\\predicted"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn top_two_returns_winner_and_margin_inputs() {
        let (class_id, top, second) = top_two(&[0.1, 0.9, 0.4, 0.2]);
        assert_eq!(class_id, 1);
        assert_eq!(top, 0.9);
        assert_eq!(second, 0.4);
    }

    #[test]
    fn generated_mlir_keeps_rejection_and_class_selection_on_device() {
        let path =
            std::env::temp_dir().join(format!("zero-command-model-{}.mlir", std::process::id()));
        let mut model = Model::new(7, DEFAULT_HIDDEN);
        model.reject_margin_threshold = 0.125;
        let mean = vec![0.25_f32; INPUTS];
        let inverse_std = vec![2.0_f32; INPUTS];
        write_mlir(&path, &model, &mean, &inverse_std).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("func.func @zero_command_classifier"));
        assert!(text.contains("linalg.matmul"));
        assert!(text.contains("%mean = arith.constant dense<["));
        assert!(text.contains("%inverse_std = arith.constant dense<["));
        assert!(text.contains("0.25000000"));
        assert!(text.contains("2.00000000"));
        assert!(text.contains("%normalized_input = linalg.generic"));
        assert!(text.contains("arith.subf %value, %mean_value"));
        assert!(text.contains("arith.mulf %centered, %scale"));
        assert!(text.contains("linalg.matmul ins(%normalized_input, %w1"));
        assert!(text.contains("tensor<32x9xf32>"));
        assert!(text.contains("tensor.extract %scores[%idx0, %idx8] : tensor<1x9xf32>"));
        assert!(!text.contains("tensor<32x16xf32>"));
        assert!(text.contains("arith.cmpf olt"));
        assert!(text.contains("arith.ori"));
        assert!(text.contains("tensor.from_elements %selected_class : tensor<1xi32>"));
        assert!(text.contains("arith.constant 0.12500000 : f32"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn configurable_hidden_width_shapes_model_and_mlir() {
        let hidden = 8;
        let model = Model::new(7, hidden);
        assert_eq!(model.w1.len(), INPUTS * hidden);
        assert_eq!(model.b1.len(), hidden);
        assert_eq!(model.w2.len(), hidden * CLASSES);
        assert_eq!(model.b2.len(), CLASSES);

        let path = std::env::temp_dir().join(format!(
            "zero-command-model-hidden-{hidden}-{}.mlir",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_mlir(&path, &model, &mean, &inverse_std).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("tensor<1x8xf32>"));
        assert!(text.contains("tensor<640x8xf32>"));
        assert!(text.contains("tensor<8x9xf32>"));
        assert!(!text.contains("tensor<1x32xf32>"));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn mlir_export_rejects_invalid_npu_normalization_constants() {
        let path = std::env::temp_dir().join(format!(
            "zero-invalid-normalization-{}.mlir",
            std::process::id()
        ));
        let model = Model::new(7, DEFAULT_HIDDEN);
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![0.0_f32; INPUTS];
        assert!(write_mlir(&path, &model, &mean, &inverse_std).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn model_artifact_records_configured_hidden_width() {
        let hidden = 8;
        let model = Model::new(11, hidden);
        let path = std::env::temp_dir().join(format!(
            "zero-command-model-hidden-{hidden}-{}.zmodel",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_model(&path, &model, &mean, &inverse_std).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"ZEROZML2");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            INPUTS as u32
        );
        assert_eq!(
            u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            hidden as u32
        );
        assert_eq!(
            u32::from_le_bytes(bytes[16..20].try_into().unwrap()),
            CLASSES as u32
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn normalization_artifact_has_fixed_header_and_shape() {
        let path = std::env::temp_dir().join(format!(
            "zero-command-normalization-{}.f32le",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_normalization(&path, &mean, &inverse_std).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"ZERONRM2");
        let contract_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!(
            std::str::from_utf8(&bytes[12..12 + contract_len]).unwrap(),
            FEATURE_CONTRACT_VERSION
        );
        let count_at = 12 + contract_len;
        assert_eq!(
            u32::from_le_bytes(bytes[count_at..count_at + 4].try_into().unwrap()) as usize,
            INPUTS
        );
        assert_eq!(bytes.len(), count_at + 4 + INPUTS * 2 * 4);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn model_artifact_embeds_the_current_feature_contract() {
        let model = Model::new(1, 4);
        let path = std::env::temp_dir().join(format!(
            "zero-command-model-contract-{}.zmodel",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_model(&path, &model, &mean, &inverse_std).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        // magic(8) + 6 x u32 dimensions, then the length-prefixed contract id.
        let length = u32::from_le_bytes(bytes[32..36].try_into().unwrap()) as usize;
        assert_eq!(
            std::str::from_utf8(&bytes[36..36 + length]).unwrap(),
            FEATURE_CONTRACT_VERSION
        );
        let retired = b"zero-logmel-temporal-moments-v1";
        assert!(!bytes.windows(retired.len()).any(|window| window == retired));
    }

    #[test]
    fn mlir_declares_the_feature_contract_it_was_exported_under() {
        let model = Model::new(1, 4);
        let path =
            std::env::temp_dir().join(format!("zero-command-contract-{}.mlir", std::process::id()));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_mlir(&path, &model, &mean, &inverse_std).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        let header = format!("// zero-feature-contract: {FEATURE_CONTRACT_VERSION}");
        let header_at = text.lines().position(|line| line == header).unwrap();
        let module_at = text.lines().position(|line| line == "module {").unwrap();
        assert!(header_at < module_at);
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("// zero-feature-contract:"))
                .count(),
            1
        );
    }

    #[test]
    fn written_normalization_round_trips_through_the_runtime_loader() {
        let path = std::env::temp_dir().join(format!(
            "zero-command-normalization-roundtrip-{}.f32le",
            std::process::id()
        ));
        let mean = vec![0.5_f32; INPUTS];
        let inverse_std = vec![2.0_f32; INPUTS];
        write_normalization(&path, &mean, &inverse_std).unwrap();
        let loaded = zero_runtime_contract::FeatureNormalization::load(&path, INPUTS);
        fs::remove_file(path).unwrap();
        assert!(loaded.is_ok(), "{:?}", loaded.err());
    }

    #[test]
    fn xorshift_is_repeatable() {
        let mut first = XorShift64::new(7);
        let mut second = XorShift64::new(7);
        assert_eq!(first.next(), second.next());
        assert_eq!(first.next(), second.next());
    }

    #[test]
    fn rejects_non_wav_input() {
        assert!(zero_model_trainer::audio::decode_wav(b"not a wav").is_err());
    }

    // ---- Patch B: class-aware, destructive-conservative rejection calibration ----

    const OPEN_TERMINAL: usize = 5;
    const SHUTDOWN: usize = 7;
    const RESTART: usize = 8;

    fn cal(label: usize, top_class: usize, margin: f32) -> CalibrationSample {
        CalibrationSample {
            label,
            top_class,
            margin,
        }
    }

    #[test]
    fn destructive_classes_are_exactly_shutdown_and_restart() {
        let destructive: Vec<&str> = (0..CLASSES)
            .filter(|id| is_destructive_class(*id))
            .map(|id| LABELS[id])
            .collect();
        assert_eq!(destructive, vec!["shutdown", "restart"]);
        assert_eq!(LABELS[SHUTDOWN], "shutdown");
        assert_eq!(LABELS[RESTART], "restart");
        assert!(!is_destructive_class(CLASSES));
    }

    #[test]
    fn objective_never_counts_a_confident_wrong_class_as_a_correct_accept() {
        // One unknown (rejected) and one known sample whose true class is
        // `shutdown` but which is confidently accepted as `open_terminal`.
        let samples = [
            cal(0, OPEN_TERMINAL, 1.0),
            cal(SHUTDOWN, OPEN_TERMINAL, 9.0),
        ];
        // Old behaviour scored this 1.0 (unknown rejected + known "accepted").
        assert_eq!(calibration_objective(&samples, 5.0), Some(0.5));
    }

    #[test]
    fn objective_rewards_correct_class_accepts_and_unknown_rejections() {
        let samples = [cal(0, 0, 0.0), cal(OPEN_TERMINAL, OPEN_TERMINAL, 4.0)];
        assert_eq!(calibration_objective(&samples, 2.0), Some(1.0));
        // Raising the threshold rejects the correct known sample.
        assert_eq!(calibration_objective(&samples, 5.0), Some(0.5));
    }

    #[test]
    fn objective_requires_both_unknown_and_known_samples() {
        assert_eq!(calibration_objective(&[cal(0, 0, 0.0)], 1.0), None);
        assert_eq!(calibration_objective(&[cal(1, 1, 3.0)], 1.0), None);
    }

    #[test]
    fn calibration_can_reject_samples_at_the_largest_observed_margin() {
        // The only way to reject the unknown sample (margin 12) is a threshold
        // just above the largest observed margin; the known sample is wrong-class.
        let samples = [cal(0, OPEN_TERMINAL, 12.0), cal(3, OPEN_TERMINAL, 10.0)];
        let calibration = derive_rejection_calibration(&samples).unwrap();
        assert!(calibration.standard > 12.0, "{calibration:?}");
        assert!(samples
            .iter()
            .all(|sample| sample.margin < calibration.standard));
    }

    #[test]
    fn destructive_margin_exceeds_every_wrong_destructive_validation_margin() {
        let samples = [
            cal(0, SHUTDOWN, 2.0),             // unknown speech heard as shutdown
            cal(OPEN_TERMINAL, SHUTDOWN, 3.5), // wrong known command heard as shutdown
            cal(SHUTDOWN, SHUTDOWN, 6.0),      // genuine shutdown
            cal(OPEN_TERMINAL, OPEN_TERMINAL, 1.0),
            cal(0, 0, 0.0),
        ];
        let calibration = derive_rejection_calibration(&samples).unwrap();
        assert_eq!(calibration.largest_wrong_destructive_margin, 3.5);
        assert!(calibration.destructive > 3.5 * DESTRUCTIVE_MARGIN_HEADROOM - 1.0e-3);
        assert!(calibration.destructive >= calibration.standard);
        // Applying the thresholds, no wrong sample is activated as destructive.
        for sample in samples
            .iter()
            .filter(|s| is_destructive_class(s.top_class) && s.label != s.top_class)
        {
            assert!(sample.margin < calibration.destructive);
        }
    }

    #[test]
    fn destructive_floor_applies_even_when_no_wrong_destructive_was_observed() {
        let samples = [cal(0, 0, 0.0), cal(OPEN_TERMINAL, OPEN_TERMINAL, 0.2)];
        let calibration = derive_rejection_calibration(&samples).unwrap();
        assert_eq!(calibration.largest_wrong_destructive_margin, 0.0);
        assert!(calibration.destructive >= DESTRUCTIVE_MARGIN_FLOOR);
    }

    #[test]
    fn destructive_margin_is_never_below_the_standard_margin() {
        let samples = [
            cal(0, OPEN_TERMINAL, 20.0),
            cal(OPEN_TERMINAL, OPEN_TERMINAL, 25.0),
        ];
        let calibration = derive_rejection_calibration(&samples).unwrap();
        assert!(calibration.destructive >= calibration.standard);
    }

    #[test]
    fn empty_or_one_sided_validation_is_refused() {
        assert!(derive_rejection_calibration(&[]).is_err());
        assert!(derive_rejection_calibration(&[cal(1, 1, 3.0)]).is_err());
    }

    fn logits_with_winner(class: usize, top: f32, second_class: usize, second: f32) -> Vec<f32> {
        let mut logits = vec![-10.0_f32; CLASSES];
        logits[class] = top;
        logits[second_class] = second;
        logits
    }

    #[test]
    fn decision_uses_the_stricter_margin_only_for_destructive_winners() {
        let mut model = Model::new(1, 4);
        model.reject_margin_threshold = 0.5;
        model.destructive_reject_margin_threshold = 2.0;
        // Margin 1.0 passes for an ordinary command ...
        let ordinary = model.decide(&logits_with_winner(OPEN_TERMINAL, 3.0, 2, 2.0));
        assert!(!ordinary.rejected);
        assert_eq!(ordinary.predicted, OPEN_TERMINAL);
        // ... but is rejected for shutdown and restart.
        for class in [SHUTDOWN, RESTART] {
            let decision = model.decide(&logits_with_winner(class, 3.0, 2, 2.0));
            assert!(
                decision.rejected,
                "class {class} should need the larger margin"
            );
            assert_eq!(decision.predicted, 0);
        }
        // A wide margin still activates a genuine destructive command.
        assert_eq!(
            model
                .decide(&logits_with_winner(SHUTDOWN, 5.0, 2, 2.0))
                .predicted,
            SHUTDOWN
        );
    }

    #[test]
    fn a_destructive_threshold_below_the_standard_one_cannot_weaken_it() {
        let mut model = Model::new(1, 4);
        model.reject_margin_threshold = 2.0;
        model.destructive_reject_margin_threshold = 0.1;
        assert_eq!(model.margin_threshold_for(SHUTDOWN), 2.0);
    }

    #[test]
    fn unknown_top_class_is_always_rejected() {
        let model = Model::new(1, 4);
        let decision = model.decide(&logits_with_winner(0, 9.0, 3, 0.0));
        assert!(decision.rejected);
        assert_eq!(decision.predicted, 0);
    }

    #[test]
    fn unintended_destructive_activations_count_only_wrong_destructive_predictions() {
        let mut confusion = vec![vec![0usize; CLASSES]; CLASSES];
        confusion[SHUTDOWN][SHUTDOWN] = 5; // intended
        confusion[RESTART][RESTART] = 4; // intended
        confusion[0][SHUTDOWN] = 2; // unknown heard as shutdown
        confusion[OPEN_TERMINAL][RESTART] = 1; // wrong command heard as restart
        confusion[SHUTDOWN][RESTART] = 1; // shutdown heard as restart: also unintended
        confusion[SHUTDOWN][0] = 3; // missed shutdown: not an activation
        assert_eq!(unintended_destructive_activations(&confusion), 4);
    }

    #[test]
    fn model_artifact_records_both_rejection_thresholds() {
        let mut model = Model::new(1, 4);
        model.reject_margin_threshold = 0.25;
        model.destructive_reject_margin_threshold = 1.5;
        let path = std::env::temp_dir().join(format!(
            "zero-command-model-thresholds-{}.zmodel",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_model(&path, &model, &mean, &inverse_std).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        let mut cursor = 32;
        let contract_length =
            u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        cursor += 4 + contract_length;
        for label in LABELS {
            let length = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
            assert_eq!(&bytes[cursor + 4..cursor + 4 + length], label.as_bytes());
            cursor += 4 + length;
        }
        let standard = f32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        let destructive = f32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap());
        assert_eq!((standard, destructive), (0.25, 1.5));
    }

    #[test]
    fn mlir_applies_the_stricter_margin_to_destructive_winners() {
        let mut model = Model::new(7, DEFAULT_HIDDEN);
        model.reject_margin_threshold = 0.125;
        model.destructive_reject_margin_threshold = 2.5;
        let path = std::env::temp_dir().join(format!(
            "zero-command-destructive-{}.mlir",
            std::process::id()
        ));
        let mean = vec![0.0_f32; INPUTS];
        let inverse_std = vec![1.0_f32; INPUTS];
        write_mlir(&path, &model, &mean, &inverse_std).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert!(text.contains("%reject_threshold = arith.constant 0.12500000 : f32"));
        assert!(text.contains("%destructive_reject_threshold = arith.constant 2.50000000 : f32"));
        assert!(text.contains("arith.cmpi eq, %class8, %id7 : i32"));
        assert!(text.contains("arith.cmpi eq, %class8, %id8 : i32"));
        assert!(text.contains("%class_reject_threshold = arith.select %is_destructive_acc1, %destructive_reject_threshold, %reject_threshold : f32"));
        assert!(text.contains("arith.cmpf olt, %margin, %class_reject_threshold : f32"));
        assert!(!text.contains("arith.cmpf olt, %margin, %reject_threshold"));
    }

    // ---- Patch C: confidence intervals and selection-bias reporting ----

    fn sample_report() -> DetailedReport {
        let mut confusion = vec![vec![0usize; CLASSES]; CLASSES];
        confusion[0][0] = 8;
        confusion[0][SHUTDOWN] = 2; // unknown accepted as shutdown
        confusion[OPEN_TERMINAL][OPEN_TERMINAL] = 6;
        confusion[OPEN_TERMINAL][0] = 4;
        DetailedReport {
            accuracy: 14.0 / 20.0,
            false_accept_rate: 0.2,
            false_reject_rate: 0.4,
            raw_accuracy: 0.0,
            raw_false_accept_rate: 0.0,
            raw_false_reject_rate: 0.0,
            raw_confusion: confusion.clone(),
            confusion,
            sample_count: 20,
            correct_count: 14,
            unknown_total: 10,
            false_accept_count: 2,
            known_total: 10,
            false_reject_count: 4,
        }
    }

    fn metric_value(metrics: &str, name: &str, class_id: &str) -> f64 {
        metrics
            .lines()
            .find_map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                (parts.len() == 4 && parts[0] == name && parts[1] == class_id)
                    .then(|| parts[3].parse::<f64>().unwrap())
            })
            .unwrap_or_else(|| panic!("metric {name}/{class_id} missing"))
    }

    #[test]
    fn metrics_report_wilson_intervals_with_their_sample_counts() {
        let report = sample_report();
        let path = std::env::temp_dir().join(format!("zero-ci-metrics-{}.tsv", std::process::id()));
        write_metrics(&path, &report, None, 0).unwrap();
        let metrics = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        let expected = stats::wilson_interval(14, 20).unwrap();
        assert!((metric_value(&metrics, "accuracy_ci95_low", "all") - expected.low).abs() < 1.0e-6);
        assert!(
            (metric_value(&metrics, "accuracy_ci95_high", "all") - expected.high).abs() < 1.0e-6
        );
        assert_eq!(metric_value(&metrics, "sample_count", "all"), 20.0);
        assert_eq!(
            metric_value(&metrics, "false_accept_sample_count", "unknown"),
            10.0
        );
        assert_eq!(
            metric_value(&metrics, "false_reject_sample_count", "known"),
            10.0
        );
        assert!(metrics.contains("false_accept_rate_ci95_high\tunknown\tunknown\t"));
        assert!(metrics.contains("false_reject_rate_ci95_low\tknown\tknown\t"));
        // Two unknown utterances were accepted as shutdown.
        assert_eq!(
            metric_value(
                &metrics,
                "unintended_destructive_activations",
                "destructive"
            ),
            2.0
        );
        assert!(
            metric_value(
                &metrics,
                "unintended_destructive_activation_rate_ci95_high",
                "destructive"
            ) > 0.1
        );
    }

    #[test]
    fn metrics_report_per_class_support_and_recall_intervals() {
        let report = sample_report();
        let path =
            std::env::temp_dir().join(format!("zero-support-metrics-{}.tsv", std::process::id()));
        write_metrics(&path, &report, None, 0).unwrap();
        let metrics = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(
            metric_value(&metrics, "support", &OPEN_TERMINAL.to_string()),
            10.0
        );
        let recall = stats::wilson_interval(6, 10).unwrap();
        assert!(
            (metric_value(&metrics, "recall_ci95_low", &OPEN_TERMINAL.to_string()) - recall.low)
                .abs()
                < 1.0e-6
        );
        // A class with no samples has an undefined, not a fabricated, interval.
        assert!(metrics.contains(&format!("recall_ci95\t{SHUTDOWN}\tshutdown\tundefined")));
    }

    #[test]
    fn metrics_report_validation_selection_bias_when_available() {
        let selection = stats::selection_summary(&[0.1, 0.4, 0.2, 0.3, 0.1]).unwrap();
        let path =
            std::env::temp_dir().join(format!("zero-selection-metrics-{}.tsv", std::process::id()));
        write_metrics(&path, &sample_report(), Some(&selection), 90).unwrap();
        let metrics = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(
            metric_value(&metrics, "validation_epochs_examined", "all"),
            5.0
        );
        assert_eq!(
            metric_value(&metrics, "validation_sample_count", "all"),
            90.0
        );
        assert!(
            (metric_value(&metrics, "validation_selection_optimism_vs_median", "all") - 0.2).abs()
                < 1.0e-6
        );
        assert!(metrics.contains("validation_selected_macro_accuracy"));
        assert!(!metrics.contains("validation_selected_accuracy_approx_ci95"));
    }

    #[test]
    fn selection_summary_comes_from_the_learning_curve_maximum() {
        // Mirrors how training derives it: the headline is the per-epoch maximum.
        let per_epoch = [0.31_f32, 0.38, 0.40, 0.36, 0.33];
        let summary = stats::selection_summary(&per_epoch).unwrap();
        assert_eq!(summary.selected, 0.40);
        assert!(summary.optimism_vs_median > 0.0);
    }

    fn logreg_sample(id: &str, label: usize, split: Split) -> Sample {
        Sample {
            sample_id: id.to_owned(),
            audio_sha256: String::new(),
            features: vec![0.0; INPUTS],
            label,
            split,
        }
    }

    fn logreg_row(id: &str, session: &str, label: usize, split: Split) -> Row {
        Row {
            sample_id: id.to_owned(),
            speaker_id: "speaker".to_owned(),
            session_id: session.to_owned(),
            split,
            label,
            audio_path: PathBuf::from("unused.wav"),
            source_id: "source".to_owned(),
            license_id: "license".to_owned(),
            consent_scope: "scope".to_owned(),
        }
    }

    #[test]
    fn logreg_inputs_exclude_held_out_test_samples_and_carry_session_ids() {
        let samples = vec![
            logreg_sample("train", 0, Split::Train),
            logreg_sample("validation", 1, Split::Validation),
            logreg_sample("test", 2, Split::Test),
        ];
        let rows = vec![
            logreg_row("train", "train-session", 0, Split::Train),
            logreg_row("validation", "validation-session", 1, Split::Validation),
            logreg_row("test", "test-session", 2, Split::Test),
        ];
        let row_refs: Vec<&Row> = rows.iter().collect();
        let (training, validation) = logreg_inputs(&samples, &row_refs).unwrap();
        assert_eq!(training.len(), 1);
        assert_eq!(validation.len(), 1);
        assert_eq!(training[0].label, 0);
        assert_eq!(training[0].session, "train-session");
        assert_eq!(training[0].features.len(), INPUTS);
        assert_eq!(validation[0].label, 1);
        assert_eq!(validation[0].session, "validation-session");
        assert!(training
            .iter()
            .chain(validation.iter())
            .all(|sample| sample.session != "test-session"));
    }

    #[test]
    fn logreg_inputs_reject_rows_that_do_not_line_up_with_the_samples() {
        let samples = vec![
            logreg_sample("a", 0, Split::Train),
            logreg_sample("b", 1, Split::Validation),
        ];
        let rows = vec![
            logreg_row("a", "train-session", 0, Split::Train),
            logreg_row("b", "validation-session", 1, Split::Validation),
        ];
        let row_refs: Vec<&Row> = rows.iter().collect();
        assert!(logreg_inputs(&samples, &row_refs).is_ok());
        // Different length.
        assert!(logreg_inputs(&samples, &row_refs[..1]).is_err());
        // Same length, rows swapped: the sample IDs no longer line up.
        let swapped = vec![row_refs[1], row_refs[0]];
        assert!(logreg_inputs(&samples, &swapped).is_err());
        // Same ID but a different split or label than the manifest row says.
        let other_split = vec![
            logreg_row("a", "train-session", 0, Split::Validation),
            logreg_row("b", "validation-session", 1, Split::Validation),
        ];
        let other_split_refs: Vec<&Row> = other_split.iter().collect();
        assert!(logreg_inputs(&samples, &other_split_refs).is_err());
        let other_label = vec![
            logreg_row("a", "train-session", 3, Split::Train),
            logreg_row("b", "validation-session", 1, Split::Validation),
        ];
        let other_label_refs: Vec<&Row> = other_label.iter().collect();
        assert!(logreg_inputs(&samples, &other_label_refs).is_err());
    }

    #[test]
    fn logreg_diagnostic_requires_validation_only_mode() {
        assert!(validate_logreg_flag(true, false).is_err());
        assert!(validate_logreg_flag(true, true).is_ok());
        assert!(validate_logreg_flag(false, false).is_ok());
        assert!(validate_logreg_flag(false, true).is_ok());
    }
}
