//! Independent, in-process verification of live-mode acceptance evidence.
//!
//! The assistant must never treat an environment variable, a flag or a text
//! marker as proof that a model was accepted. Before any live OS action the
//! executable itself:
//!
//! 1. loads the evaluation result and re-hashes every artifact it names (VMFB,
//!    normalization, integrity manifest, dataset manifest, predictions file,
//!    evaluation log and every entry of the report's `SHA256SUMS`);
//! 2. re-parses the hash-bound NPU predictions and **recomputes** the acceptance
//!    verdict with [`AcceptancePolicy::CURRENT`], instead of trusting a
//!    `MODEL_ACCEPTANCE=PASS` string.
//!
//! This establishes integrity and internal consistency, not authenticity: the
//! evidence is not signed, so a local user who can write every file and recompute
//! every hash could still forge a consistent bundle. It does close the cheap
//! bypasses (an exported variable, a hand-typed marker, a swapped artifact).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::evaluation::{self, AcceptancePolicy};
use crate::integrity::sha256_hex;

const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceError(String);

impl fmt::Display for EvidenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "live evidence rejected: {}", self.0)
    }
}

impl std::error::Error for EvidenceError {}

fn reject<T>(message: impl Into<String>) -> Result<T, EvidenceError> {
    Err(EvidenceError(message.into()))
}

#[derive(Debug, Clone, Copy)]
pub struct EvidencePaths<'a> {
    pub vmfb: &'a Path,
    pub normalization: &'a Path,
    pub evaluation_result: &'a Path,
}

/// Proof that the evidence bundle was verified by this process. It can only be
/// constructed by [`verify_live_evidence`].
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedEvidence {
    vmfb_sha256: String,
    normalization_sha256: String,
    integrity_sha256: String,
    dataset_manifest_sha256: String,
    sample_count: usize,
    _sealed: (),
}

impl VerifiedEvidence {
    pub fn vmfb_sha256(&self) -> &str {
        &self.vmfb_sha256
    }
    pub fn normalization_sha256(&self) -> &str {
        &self.normalization_sha256
    }
    pub fn integrity_sha256(&self) -> &str {
        &self.integrity_sha256
    }
    pub fn dataset_manifest_sha256(&self) -> &str {
        &self.dataset_manifest_sha256
    }
    pub fn sample_count(&self) -> usize {
        self.sample_count
    }
}

/// Verifies the evidence against the policy compiled into this binary.
pub fn verify_live_evidence(paths: &EvidencePaths<'_>) -> Result<VerifiedEvidence, EvidenceError> {
    verify_with_policy(paths, &AcceptancePolicy::CURRENT)
}

fn read_regular_file(path: &Path, limit: u64, what: &str) -> Result<Vec<u8>, EvidenceError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        EvidenceError(format!(
            "{what} {} is not readable: {error}",
            path.display()
        ))
    })?;
    if metadata.file_type().is_symlink() {
        return reject(format!("{what} {} is a symlink", path.display()));
    }
    if !metadata.is_file() {
        return reject(format!("{what} {} is not a regular file", path.display()));
    }
    if metadata.len() == 0 {
        return reject(format!("{what} {} is empty", path.display()));
    }
    if metadata.len() > limit {
        return reject(format!("{what} {} is unexpectedly large", path.display()));
    }
    fs::read(path).map_err(|error| {
        EvidenceError(format!(
            "{what} {} is not readable: {error}",
            path.display()
        ))
    })
}

fn read_text(path: &Path, what: &str) -> Result<String, EvidenceError> {
    let bytes = read_regular_file(path, MAX_TEXT_BYTES, what)?;
    String::from_utf8(bytes).map_err(|_| EvidenceError(format!("{what} is not valid UTF-8")))
}

fn is_hex_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn has_exact_line(text: &str, wanted: &str) -> bool {
    text.lines().any(|line| line == wanted)
}

/// `KEY=VALUE` lines. A key repeated with conflicting values is rejected rather
/// than resolved by "last one wins".
fn key_values(text: &str) -> Result<BTreeMap<String, String>, EvidenceError> {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            continue;
        }
        match values.get(key) {
            Some(existing) if existing != value => {
                return reject(format!(
                    "{key} appears more than once with different values"
                ))
            }
            _ => {
                values.insert(key.to_owned(), value.to_owned());
            }
        }
    }
    Ok(values)
}

fn required<'a>(values: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str, EvidenceError> {
    match values.get(key) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => reject(format!("evaluation result is missing {key}")),
    }
}

fn required_digest<'a>(
    values: &'a BTreeMap<String, String>,
    key: &str,
) -> Result<&'a str, EvidenceError> {
    let value = required(values, key)?;
    if !is_hex_digest(value) {
        return reject(format!("{key} is not a lowercase SHA-256 digest"));
    }
    Ok(value)
}

fn expect_digest(label: &str, actual: &str, expected: &str) -> Result<(), EvidenceError> {
    if actual != expected {
        return reject(format!(
            "{label} SHA-256 does not match the evaluated artifact"
        ));
    }
    Ok(())
}

fn safe_relative_path(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.starts_with('/')
        && relative
            .split('/')
            .all(|component| !component.is_empty() && component != "." && component != "..")
}

/// Verifies every entry of `<report_dir>/SHA256SUMS` against the files on disk.
fn verify_checksum_manifest(report_dir: &Path) -> Result<(), EvidenceError> {
    let directory_metadata = fs::symlink_metadata(report_dir)
        .map_err(|error| EvidenceError(format!("report directory is not readable: {error}")))?;
    if directory_metadata.file_type().is_symlink() || !directory_metadata.is_dir() {
        return reject("report directory is not a regular directory");
    }
    let manifest = read_text(&report_dir.join("SHA256SUMS"), "report checksum manifest")?;
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0usize;
    for line in manifest.lines() {
        if line.len() < 67 || line.starts_with('\\') {
            return reject("report checksum manifest has a malformed line");
        }
        // `get` returns None off a UTF-8 boundary, so a non-ASCII line is rejected
        // as malformed instead of panicking on a byte-index slice.
        let (Some(digest), Some(separator), Some(relative)) =
            (line.get(..64), line.get(64..66), line.get(66..))
        else {
            return reject("report checksum manifest has a malformed line");
        };
        if !is_hex_digest(digest) || (separator != "  " && separator != " *") {
            return reject("report checksum manifest has a malformed line");
        }
        if !safe_relative_path(relative) {
            return reject(format!(
                "report checksum manifest has an unsafe path: {relative}"
            ));
        }
        if !seen.insert(relative.to_owned()) {
            return reject(format!("report checksum manifest repeats {relative}"));
        }
        let mut current = PathBuf::from(report_dir);
        for component in Path::new(relative).components() {
            let Component::Normal(part) = component else {
                return reject(format!(
                    "report checksum manifest has an unsafe path: {relative}"
                ));
            };
            current.push(part);
            let metadata = fs::symlink_metadata(&current).map_err(|_| {
                EvidenceError(format!("report checksum entry is missing: {relative}"))
            })?;
            if metadata.file_type().is_symlink() {
                return reject(format!(
                    "report checksum entry traverses a symlink: {relative}"
                ));
            }
        }
        let bytes = read_regular_file(&current, MAX_ARTIFACT_BYTES, "report checksum entry")?;
        if sha256_hex(&bytes) != digest {
            return reject(format!("report checksum entry does not match: {relative}"));
        }
        count += 1;
    }
    if count == 0 {
        return reject("report checksum manifest has no entries");
    }
    Ok(())
}

/// The single tab-separated `<key>\t<digest>` entry for `key`.
/// Parses the trainer's canonical ten-column dataset manifest and returns the
/// exact test-split sample IDs with their expected class IDs. Acceptance must be
/// tied to this set, not to labels supplied by the predictions file itself.
fn test_split_membership(manifest: &str) -> Result<BTreeMap<String, usize>, EvidenceError> {
    const HEADER: &str = "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope";
    if manifest.lines().next() != Some(HEADER) {
        return reject("dataset manifest has a missing or unexpected ten-column header");
    }

    let mut seen = std::collections::BTreeSet::new();
    let mut test_samples = BTreeMap::new();
    for (index, line) in manifest.lines().skip(1).enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10 {
            return reject(format!(
                "dataset manifest row {} does not have ten columns",
                index + 2
            ));
        }
        let sample_id = fields[0];
        let split = fields[3];
        let label = fields[4];
        if [
            fields[0], fields[1], fields[2], fields[3], fields[4], fields[6], fields[7], fields[8],
            fields[9],
        ]
        .iter()
        .any(|value| value.trim().is_empty())
        {
            return reject(format!(
                "dataset manifest row {} has an empty required field",
                index + 2
            ));
        }
        if sample_id.chars().any(char::is_whitespace) {
            return reject(format!(
                "dataset manifest row {} has an invalid sample ID",
                index + 2
            ));
        }
        if !seen.insert(sample_id.to_owned()) {
            return reject(format!("dataset manifest repeats sample ID {sample_id}"));
        }
        let class_id = evaluation::COMMAND_LABELS
            .iter()
            .position(|candidate| *candidate == label)
            .ok_or_else(|| {
                EvidenceError(format!(
                    "dataset manifest row {} has an unknown command label {label:?}",
                    index + 2
                ))
            })?;
        match split {
            "train" | "validation" => {}
            "test" => {
                test_samples.insert(sample_id.to_owned(), class_id);
            }
            other => {
                return reject(format!(
                    "dataset manifest row {} has an unknown split {other:?}",
                    index + 2
                ));
            }
        }
    }
    if test_samples.is_empty() {
        return reject("dataset manifest has no test-split samples");
    }
    Ok(test_samples)
}

/// Requires predictions to cover exactly the manifest's held-out test split,
/// with the expected class derived from the manifest rather than the prediction
/// file. This prevents a self-consistent bundle for an easier subset or another
/// split from satisfying the acceptance policy.
fn verify_prediction_test_split(
    rows: &[evaluation::PredictionRow],
    manifest: &str,
) -> Result<(), EvidenceError> {
    let expected = test_split_membership(manifest)?;
    let mut observed = std::collections::BTreeSet::new();
    for row in rows {
        let Some(&expected_class) = expected.get(&row.sample_id) else {
            return reject(format!(
                "prediction sample {} is not in the dataset manifest test split",
                row.sample_id
            ));
        };
        if row.expected != expected_class {
            return reject(format!(
                "prediction sample {} expected class does not match the dataset manifest",
                row.sample_id
            ));
        }
        observed.insert(row.sample_id.as_str());
    }
    if observed.len() != expected.len() {
        if let Some(missing) = expected
            .keys()
            .find(|sample_id| !observed.contains(sample_id.as_str()))
        {
            return reject(format!(
                "predictions are missing dataset manifest test sample {missing}"
            ));
        }
        return reject("predictions do not cover the exact dataset manifest test split");
    }
    Ok(())
}

fn integrity_entry<'a>(manifest: &'a str, key: &str) -> Result<&'a str, EvidenceError> {
    let mut matches = manifest
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(name, _)| *name == key);
    let Some((_, digest)) = matches.next() else {
        return reject(format!("integrity manifest has no {key} entry"));
    };
    if matches.next().is_some() {
        return reject(format!("integrity manifest has more than one {key} entry"));
    }
    if !is_hex_digest(digest) {
        return reject(format!("integrity manifest {key} digest is malformed"));
    }
    Ok(digest)
}

pub(crate) fn verify_with_policy(
    paths: &EvidencePaths<'_>,
    policy: &AcceptancePolicy,
) -> Result<VerifiedEvidence, EvidenceError> {
    let result_text = read_text(paths.evaluation_result, "evaluation result")?;
    let result = key_values(&result_text)?;
    if !has_exact_line(&result_text, "ZERO_PHOENIX_BATCH_EVAL=COMPLETE") {
        return reject("evaluation result does not record a completed NPU batch evaluation");
    }
    if !has_exact_line(&result_text, "MODEL_ACCEPTANCE=PASS") {
        return reject("evaluation result does not record MODEL_ACCEPTANCE=PASS");
    }

    let integrity_sha256 = required_digest(&result, "INTEGRITY_SHA256")?;
    let vmfb_sha256 = required_digest(&result, "VMFB_SHA256")?;
    let normalization_sha256 = required_digest(&result, "NORMALIZATION_SHA256")?;
    let manifest_sha256 = required_digest(&result, "MANIFEST_SHA256")?;
    let predictions_sha256 = required_digest(&result, "PREDICTIONS_SHA256")?;
    let evaluation_log_sha256 = required_digest(&result, "EVALUATION_LOG_SHA256")?;
    let integrity_file = PathBuf::from(required(&result, "INTEGRITY_FILE")?);
    let report_dir = PathBuf::from(required(&result, "REPORT_DIR")?);

    let integrity_bytes = read_regular_file(&integrity_file, MAX_TEXT_BYTES, "integrity manifest")?;
    expect_digest(
        "integrity manifest",
        &sha256_hex(&integrity_bytes),
        integrity_sha256,
    )?;
    let integrity_text = String::from_utf8(integrity_bytes)
        .map_err(|_| EvidenceError("integrity manifest is not valid UTF-8".into()))?;

    let vmfb = read_regular_file(paths.vmfb, MAX_ARTIFACT_BYTES, "VMFB")?;
    expect_digest("VMFB", &sha256_hex(&vmfb), vmfb_sha256)?;
    let normalization =
        read_regular_file(paths.normalization, MAX_ARTIFACT_BYTES, "normalization")?;
    expect_digest(
        "normalization",
        &sha256_hex(&normalization),
        normalization_sha256,
    )?;
    // The normalization must also be the one recorded when the model was trained,
    // not merely one that agrees with the (self-consistent) evaluation result.
    expect_digest(
        "normalization",
        &sha256_hex(&normalization),
        integrity_entry(&integrity_text, "normalization")?,
    )?;

    verify_checksum_manifest(&report_dir)?;

    let log_bytes = read_regular_file(
        &report_dir.join("evaluation.log"),
        MAX_TEXT_BYTES,
        "evaluation log",
    )?;
    expect_digest(
        "evaluation log",
        &sha256_hex(&log_bytes),
        evaluation_log_sha256,
    )?;
    let log_text = String::from_utf8(log_bytes)
        .map_err(|_| EvidenceError("evaluation log is not valid UTF-8".into()))?;
    let predictions_bytes = read_regular_file(
        &report_dir.join("npu-test-predictions.tsv"),
        MAX_TEXT_BYTES,
        "predictions file",
    )?;
    expect_digest(
        "predictions file",
        &sha256_hex(&predictions_bytes),
        predictions_sha256,
    )?;

    let manifest_lines: Vec<&str> = log_text
        .lines()
        .filter(|line| line.starts_with("MANIFEST="))
        .collect();
    if manifest_lines.len() != 1 {
        return reject("evaluation log must name exactly one dataset manifest");
    }
    let dataset_manifest = PathBuf::from(&manifest_lines[0]["MANIFEST=".len()..]);
    let dataset_bytes = read_regular_file(&dataset_manifest, MAX_TEXT_BYTES, "dataset manifest")?;
    let dataset_digest = sha256_hex(&dataset_bytes);
    let dataset_text = String::from_utf8(dataset_bytes)
        .map_err(|_| EvidenceError("dataset manifest is not valid UTF-8".into()))?;
    expect_digest(
        "dataset manifest",
        &dataset_digest,
        integrity_entry(&integrity_text, "dataset_manifest")?,
    )?;
    expect_digest("dataset manifest", &dataset_digest, manifest_sha256)?;

    for (key, expected) in [
        ("INTEGRITY_SHA256", integrity_sha256),
        ("VMFB_SHA256", vmfb_sha256),
        ("MANIFEST_SHA256", manifest_sha256),
        ("NORMALIZATION_SHA256", normalization_sha256),
    ] {
        if !has_exact_line(&log_text, &format!("{key}={expected}")) {
            return reject(format!(
                "evaluation log does not record the evaluated {key}"
            ));
        }
    }
    if !has_exact_line(&log_text, "ZERO_PHOENIX_BATCH_EVAL=COMPLETE") {
        return reject("evaluation log does not record a completed NPU batch evaluation");
    }
    if !has_exact_line(&log_text, "MODEL_ACCEPTANCE=PASS") {
        return reject("evaluation log does not record MODEL_ACCEPTANCE=PASS");
    }

    // Do not trust the PASS text: recompute acceptance from the hash-bound predictions.
    let predictions_text = String::from_utf8(predictions_bytes)
        .map_err(|_| EvidenceError("predictions file is not valid UTF-8".into()))?;
    let rows = evaluation::parse_predictions(&predictions_text)
        .map_err(|error| EvidenceError(format!("predictions are invalid: {error}")))?;
    verify_prediction_test_split(&rows, &dataset_text)?;
    let report = evaluation::evaluate_acceptance(&rows, policy)
        .map_err(|error| EvidenceError(format!("acceptance could not be evaluated: {error}")))?;
    report.live_authorization().map_err(|reason| {
        EvidenceError(format!("recomputed acceptance refuses live mode: {reason}"))
    })?;

    Ok(VerifiedEvidence {
        vmfb_sha256: vmfb_sha256.to_owned(),
        normalization_sha256: normalization_sha256.to_owned(),
        integrity_sha256: integrity_sha256.to_owned(),
        dataset_manifest_sha256: dataset_digest,
        sample_count: report.sample_count,
        _sealed: (),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation::{PredictionRow, CLASS_COUNT, PREDICTIONS_HEADER};

    fn approved() -> AcceptancePolicy {
        AcceptancePolicy {
            approved: true,
            ..AcceptancePolicy::PROVISIONAL
        }
    }

    fn predictions_text(per_class: usize, mutate: impl Fn(&mut Vec<PredictionRow>)) -> String {
        let mut rows = Vec::new();
        for class in 0..CLASS_COUNT {
            for index in 0..per_class {
                rows.push(PredictionRow {
                    sample_id: format!("c{class}-{index}"),
                    expected: class,
                    predicted: class,
                });
            }
        }
        mutate(&mut rows);
        let mut text = format!("{PREDICTIONS_HEADER}\n");
        for row in &rows {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                row.sample_id,
                row.expected,
                row.predicted,
                row.expected == row.predicted
            ));
        }
        text.push_str("# sample_count=metadata\n");
        text
    }

    struct Bundle {
        root: PathBuf,
        vmfb: PathBuf,
        normalization: PathBuf,
        result: PathBuf,
        report_dir: PathBuf,
    }

    impl Bundle {
        fn paths(&self) -> EvidencePaths<'_> {
            EvidencePaths {
                vmfb: &self.vmfb,
                normalization: &self.normalization,
                evaluation_result: &self.result,
            }
        }

        fn verify(&self) -> Result<VerifiedEvidence, EvidenceError> {
            verify_with_policy(&self.paths(), &approved())
        }

        fn rewrite_checksums(&self) {
            let mut lines = String::new();
            for name in ["evaluation.log", "npu-test-predictions.tsv"] {
                let bytes = fs::read(self.report_dir.join(name)).unwrap();
                lines.push_str(&format!("{}  {name}\n", sha256_hex(&bytes)));
            }
            fs::write(self.report_dir.join("SHA256SUMS"), lines).unwrap();
        }
    }

    impl Drop for Bundle {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn manifest_for_predictions(predictions: &str) -> String {
        let rows = crate::evaluation::parse_predictions(predictions).unwrap();
        let mut manifest = String::from(
            "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope\n",
        );
        for row in rows {
            manifest.push_str(&format!(
                "{}\tspeaker-{}\tsession-{}\ttest\t{}\tcommand\taudio/{}.wav\tsource\tlicense\ttraining\n",
                row.sample_id,
                row.sample_id,
                row.sample_id,
                crate::evaluation::COMMAND_LABELS[row.expected],
                row.sample_id,
            ));
        }
        manifest
    }

    /// Builds a complete, internally consistent evidence bundle.
    fn bundle(name: &str, predictions: &str) -> Bundle {
        bundle_with_integrity_normalization(name, predictions, &sha256_hex(b"normalization bytes"))
    }

    fn bundle_with_integrity_normalization(
        name: &str,
        predictions: &str,
        integrity_normalization: &str,
    ) -> Bundle {
        let manifest = manifest_for_predictions(predictions);
        bundle_with_manifest_and_integrity_normalization(
            name,
            predictions,
            &manifest,
            integrity_normalization,
        )
    }

    fn bundle_with_manifest(name: &str, predictions: &str, manifest: &str) -> Bundle {
        bundle_with_manifest_and_integrity_normalization(
            name,
            predictions,
            manifest,
            &sha256_hex(b"normalization bytes"),
        )
    }

    fn bundle_with_manifest_and_integrity_normalization(
        name: &str,
        predictions: &str,
        manifest: &str,
        integrity_normalization: &str,
    ) -> Bundle {
        let root =
            std::env::temp_dir().join(format!("zero-evidence-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let report_dir = root.join("report");
        fs::create_dir_all(&report_dir).unwrap();
        let vmfb = root.join("model.vmfb");
        let normalization = root.join("model.norm");
        fs::write(&vmfb, b"vmfb bytes").unwrap();
        fs::write(&normalization, b"normalization bytes").unwrap();
        let dataset_manifest = root.join("manifest.tsv");
        fs::write(&dataset_manifest, manifest).unwrap();
        let dataset_digest = sha256_hex(manifest.as_bytes());
        let integrity = root.join("integrity.tsv");
        fs::write(
            &integrity,
            format!(
                "dataset_manifest\t{dataset_digest}\nnormalization\t{integrity_normalization}\n",
            ),
        )
        .unwrap();
        fs::write(report_dir.join("npu-test-predictions.tsv"), predictions).unwrap();
        let hashes = [
            (
                "INTEGRITY_SHA256",
                sha256_hex(&fs::read(&integrity).unwrap()),
            ),
            ("VMFB_SHA256", sha256_hex(b"vmfb bytes")),
            ("MANIFEST_SHA256", dataset_digest.clone()),
            ("NORMALIZATION_SHA256", sha256_hex(b"normalization bytes")),
        ];
        let mut log = format!("MANIFEST={}\n", dataset_manifest.display());
        for (key, value) in &hashes {
            log.push_str(&format!("{key}={value}\n"));
        }
        log.push_str("ZERO_PHOENIX_BATCH_EVAL=COMPLETE\nMODEL_ACCEPTANCE=PASS\n");
        fs::write(report_dir.join("evaluation.log"), &log).unwrap();
        let result = root.join("RESULT.txt");
        let mut text = String::from("ZERO_PHOENIX_BATCH_EVAL=COMPLETE\nMODEL_ACCEPTANCE=PASS\n");
        for (key, value) in &hashes {
            text.push_str(&format!("{key}={value}\n"));
        }
        text.push_str(&format!(
            "INTEGRITY_FILE={}\nREPORT_DIR={}\nPREDICTIONS_SHA256={}\nEVALUATION_LOG_SHA256={}\n",
            integrity.display(),
            report_dir.display(),
            sha256_hex(predictions.as_bytes()),
            sha256_hex(log.as_bytes()),
        ));
        fs::write(&result, text).unwrap();
        let built = Bundle {
            root,
            vmfb,
            normalization,
            result,
            report_dir,
        };
        built.rewrite_checksums();
        built
    }

    fn good(name: &str) -> Bundle {
        bundle(name, &predictions_text(100, |_| {}))
    }

    fn message(result: Result<VerifiedEvidence, EvidenceError>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_complete_consistent_bundle_verifies_under_an_approved_policy() {
        let bundle = good("ok");
        let evidence = bundle.verify().unwrap();
        assert_eq!(evidence.sample_count(), 900);
        assert_eq!(evidence.vmfb_sha256(), sha256_hex(b"vmfb bytes"));
        assert_eq!(
            evidence.normalization_sha256(),
            sha256_hex(b"normalization bytes")
        );
    }

    #[test]
    fn predictions_must_cover_every_test_split_sample() {
        let complete_predictions = predictions_text(100, |_| {});
        let manifest = manifest_for_predictions(&complete_predictions);
        let predictions = predictions_text(100, |rows| {
            rows.pop();
        });
        let bundle = bundle_with_manifest("missing-test-sample", &predictions, &manifest);
        let error = message(bundle.verify());
        assert!(
            error.contains("predictions are missing dataset manifest test sample"),
            "{error}"
        );
    }

    #[test]
    fn validation_samples_cannot_appear_in_test_predictions() {
        let predictions = predictions_text(100, |_| {});
        let manifest = manifest_for_predictions(&predictions).replace(
            "c0-0\tspeaker-c0-0\tsession-c0-0\ttest\tunknown",
            "c0-0\tspeaker-c0-0\tsession-c0-0\tvalidation\tunknown",
        );
        let bundle = bundle_with_manifest("validation-in-predictions", &predictions, &manifest);
        let error = message(bundle.verify());
        assert!(
            error.contains("is not in the dataset manifest test split"),
            "{error}"
        );
    }

    #[test]
    fn prediction_expected_labels_must_match_the_dataset_manifest() {
        let predictions = predictions_text(100, |_| {});
        let manifest = manifest_for_predictions(&predictions).replacen(
            "\ttest\tunknown\t",
            "\ttest\tshow_time\t",
            1,
        );
        let bundle = bundle_with_manifest("wrong-manifest-label", &predictions, &manifest);
        let error = message(bundle.verify());
        assert!(
            error.contains("expected class does not match the dataset manifest"),
            "{error}"
        );
    }

    #[test]
    fn predictions_with_an_unexpected_sample_id_are_refused() {
        let complete_predictions = predictions_text(100, |_| {});
        let manifest = manifest_for_predictions(&complete_predictions);
        let predictions =
            complete_predictions.replace("c0-0\t0\t0\ttrue", "not-in-manifest\t0\t0\ttrue");
        let bundle = bundle_with_manifest("unexpected-sample", &predictions, &manifest);
        let error = message(bundle.verify());
        assert!(
            error.contains("is not in the dataset manifest test split"),
            "{error}"
        );
    }

    #[test]
    fn duplicate_sample_ids_in_the_dataset_manifest_are_refused() {
        let predictions = predictions_text(100, |_| {});
        let mut manifest = manifest_for_predictions(&predictions);
        let first_row = manifest.lines().nth(1).unwrap().to_owned();
        manifest.push_str(&first_row);
        manifest.push('\n');
        let bundle = bundle_with_manifest("duplicate-manifest-id", &predictions, &manifest);
        let error = message(bundle.verify());
        assert!(
            error.contains("dataset manifest repeats sample ID"),
            "{error}"
        );
    }

    #[test]
    fn the_enforced_policy_is_unapproved_so_even_perfect_evidence_is_refused() {
        let bundle = good("provisional");
        let error = message(verify_live_evidence(&bundle.paths()));
        assert!(
            error.contains("recomputed acceptance refuses live mode"),
            "{error}"
        );
        assert!(error.contains("provisional"), "{error}");
    }

    #[test]
    fn a_hand_typed_pass_marker_cannot_override_bad_predictions() {
        // Hashes are consistent and every file says PASS, but the predictions are poor.
        let predictions = predictions_text(100, |rows| {
            for row in rows.iter_mut().filter(|row| row.expected == 3) {
                row.predicted = 0;
            }
        });
        let bundle = bundle("fake-pass", &predictions);
        let error = message(bundle.verify());
        assert!(
            error.contains("fail at least one acceptance criterion"),
            "{error}"
        );
    }

    #[test]
    fn one_unintended_destructive_activation_in_the_evidence_is_refused() {
        let predictions = predictions_text(200, |rows| {
            rows[0].predicted = 7; // an unknown sample heard as shutdown
        });
        let bundle = bundle("destructive", &predictions);
        assert!(message(bundle.verify()).contains("fail at least one acceptance criterion"));
    }

    #[test]
    fn insufficient_sample_size_is_refused() {
        let bundle = bundle("small", &predictions_text(10, |_| {}));
        assert!(message(bundle.verify()).contains("insufficient"));
    }

    #[test]
    fn evaluation_result_without_the_pass_marker_is_refused() {
        let bundle = good("no-pass");
        let text = fs::read_to_string(&bundle.result)
            .unwrap()
            .replace("MODEL_ACCEPTANCE=PASS\n", "MODEL_ACCEPTANCE=NOT_CLAIMED\n");
        fs::write(&bundle.result, text).unwrap();
        assert!(message(bundle.verify()).contains("MODEL_ACCEPTANCE=PASS"));
    }

    #[test]
    fn a_pass_marker_that_is_only_a_substring_is_refused() {
        let bundle = good("substring");
        let text = fs::read_to_string(&bundle.result)
            .unwrap()
            .replace("MODEL_ACCEPTANCE=PASS\n", "MODEL_ACCEPTANCE=PASS_PENDING\n");
        fs::write(&bundle.result, text).unwrap();
        assert!(message(bundle.verify()).contains("MODEL_ACCEPTANCE=PASS"));
    }

    #[test]
    fn missing_incomplete_marker_is_refused() {
        let bundle = good("incomplete");
        let text = fs::read_to_string(&bundle.result)
            .unwrap()
            .replace("ZERO_PHOENIX_BATCH_EVAL=COMPLETE\n", "");
        fs::write(&bundle.result, text).unwrap();
        assert!(message(bundle.verify()).contains("completed NPU batch evaluation"));
    }

    #[test]
    fn a_swapped_vmfb_is_refused() {
        let bundle = good("vmfb");
        fs::write(&bundle.vmfb, b"different vmfb").unwrap();
        assert!(message(bundle.verify()).contains("VMFB SHA-256 does not match"));
    }

    #[test]
    fn a_swapped_normalization_is_refused() {
        let bundle = good("norm");
        fs::write(&bundle.normalization, b"different normalization").unwrap();
        assert!(message(bundle.verify()).contains("normalization SHA-256 does not match"));
    }

    #[test]
    fn tampered_predictions_are_refused() {
        let bundle = good("predictions");
        let path = bundle.report_dir.join("npu-test-predictions.tsv");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("c3-0\t3\t3\ttrue", "c3-0\t3\t3\ttrue ");
        fs::write(&path, text).unwrap();
        bundle.rewrite_checksums(); // checksum manifest alone must not be enough
        assert!(message(bundle.verify()).contains("predictions file SHA-256 does not match"));
    }

    #[test]
    fn a_tampered_evaluation_log_is_refused() {
        let bundle = good("log");
        let path = bundle.report_dir.join("evaluation.log");
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str("EXTRA=1\n");
        fs::write(&path, text).unwrap();
        bundle.rewrite_checksums();
        assert!(message(bundle.verify()).contains("evaluation log SHA-256 does not match"));
    }

    #[test]
    fn a_modified_dataset_manifest_is_refused() {
        let bundle = good("dataset");
        let log = fs::read_to_string(bundle.report_dir.join("evaluation.log")).unwrap();
        let manifest = log
            .lines()
            .next()
            .unwrap()
            .trim_start_matches("MANIFEST=")
            .to_owned();
        fs::write(&manifest, b"edited dataset manifest").unwrap();
        assert!(message(bundle.verify()).contains("dataset manifest SHA-256 does not match"));
    }

    #[test]
    fn a_modified_integrity_manifest_is_refused() {
        let bundle = good("integrity");
        let text = fs::read_to_string(&bundle.result).unwrap();
        let line = text
            .lines()
            .find(|l| l.starts_with("INTEGRITY_FILE="))
            .unwrap();
        let path = line.trim_start_matches("INTEGRITY_FILE=").to_owned();
        fs::write(
            &path,
            "dataset_manifest\t0000000000000000000000000000000000000000000000000000000000000000\n",
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("integrity manifest SHA-256 does not match"));
    }

    #[test]
    fn a_report_checksum_entry_that_no_longer_matches_is_refused() {
        let bundle = good("sums");
        fs::write(
            bundle.report_dir.join("SHA256SUMS"),
            format!("{}  evaluation.log\n", "0".repeat(64)),
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("report checksum entry does not match"));
    }

    #[test]
    fn unsafe_or_duplicate_checksum_paths_are_refused() {
        let bundle = good("paths");
        let digest = sha256_hex(&fs::read(bundle.report_dir.join("evaluation.log")).unwrap());
        for entry in [
            "../evaluation.log",
            "/etc/hostname",
            "a//b",
            "./evaluation.log",
        ] {
            fs::write(
                bundle.report_dir.join("SHA256SUMS"),
                format!("{digest}  {entry}\n"),
            )
            .unwrap();
            assert!(message(bundle.verify()).contains("unsafe path"), "{entry}");
        }
        fs::write(
            bundle.report_dir.join("SHA256SUMS"),
            format!("{digest}  evaluation.log\n{digest}  evaluation.log\n"),
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("repeats"));
        // An empty checksum manifest verifies nothing and is refused.
        fs::write(bundle.report_dir.join("SHA256SUMS"), "").unwrap();
        assert!(message(bundle.verify()).contains("is empty"));
    }

    #[test]
    fn a_symlinked_artifact_is_refused() {
        let bundle = good("symlink");
        let real = bundle.root.join("real.vmfb");
        fs::rename(&bundle.vmfb, &real).unwrap();
        std::os::unix::fs::symlink(&real, &bundle.vmfb).unwrap();
        assert!(message(bundle.verify()).contains("is a symlink"));
    }

    #[test]
    fn missing_or_conflicting_result_keys_are_refused() {
        let bundle = good("keys");
        let original = fs::read_to_string(&bundle.result).unwrap();
        let without = original
            .lines()
            .filter(|line| !line.starts_with("VMFB_SHA256="))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&bundle.result, without).unwrap();
        assert!(message(bundle.verify()).contains("missing VMFB_SHA256"));
        fs::write(
            &bundle.result,
            format!("{original}VMFB_SHA256={}\n", "f".repeat(64)),
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("more than once with different values"));
        fs::write(
            &bundle.result,
            original.replace(&sha256_hex(b"vmfb bytes"), "NOTHEX"),
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("not a lowercase SHA-256 digest"));
    }

    #[test]
    fn a_normalization_that_differs_from_the_trained_one_is_refused() {
        // Every hash in the result and log is self-consistent with the supplied
        // normalization, but the training integrity manifest recorded another one.
        let bundle = bundle_with_integrity_normalization(
            "norm-vs-training",
            &predictions_text(100, |_| {}),
            &"a".repeat(64),
        );
        assert!(message(bundle.verify()).contains("normalization SHA-256 does not match"));
    }

    #[test]
    fn an_integrity_manifest_without_a_normalization_entry_is_refused() {
        let bundle = good("no-norm-entry");
        let text = fs::read_to_string(&bundle.result).unwrap();
        let path = text
            .lines()
            .find(|l| l.starts_with("INTEGRITY_FILE="))
            .unwrap()
            .trim_start_matches("INTEGRITY_FILE=")
            .to_owned();
        let kept: String = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("normalization\t"))
            .map(|l| format!("{l}\n"))
            .collect();
        fs::write(&path, &kept).unwrap();
        // Re-bind the edited manifest in the result so only the missing entry is at fault.
        let old_digest = text
            .lines()
            .find(|l| l.starts_with("INTEGRITY_SHA256="))
            .unwrap()
            .trim_start_matches("INTEGRITY_SHA256=")
            .to_owned();
        fs::write(
            &bundle.result,
            text.replace(&old_digest, &sha256_hex(kept.as_bytes())),
        )
        .unwrap();
        assert!(message(bundle.verify()).contains("no normalization entry"));
    }

    #[test]
    fn a_non_ascii_checksum_line_is_refused_without_panicking() {
        let bundle = good("non-ascii-sums");
        // 'é' is two bytes; placing it across byte offsets 64..66 used to be a
        // char-boundary panic when the line was sliced by byte index.
        let line = format!("{}é{}\n", "0".repeat(63), "x".repeat(10));
        assert!(line.len() >= 67);
        fs::write(bundle.report_dir.join("SHA256SUMS"), line).unwrap();
        assert!(message(bundle.verify()).contains("malformed line"));
    }

    #[test]
    fn an_empty_or_missing_result_file_is_refused() {
        let bundle = good("empty");
        fs::write(&bundle.result, "").unwrap();
        assert!(message(bundle.verify()).contains("is empty"));
        fs::remove_file(&bundle.result).unwrap();
        assert!(message(bundle.verify()).contains("not readable"));
    }
}
