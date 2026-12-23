//! Held-out evaluation framework: parses NPU prediction files, computes class
//! metrics with confidence intervals and judges them against an acceptance
//! policy.
//!
//! The policy in force is **provisional and unapproved**. The framework reports
//! what a result would mean under the proposed targets, but it never establishes
//! model acceptance by itself: `AcceptanceReport::live_authorization` refuses
//! while the policy is unapproved, and nothing here ever prints
//! `MODEL_ACCEPTANCE=PASS`. Approving thresholds is an owner decision made by a
//! reviewed change to [`AcceptancePolicy::CURRENT`].

use std::collections::HashSet;
use std::fmt;

use crate::stats::{self, Interval};

/// Canonical class order (matches `zero-core`'s command contract).
pub const COMMAND_LABELS: [&str; 9] = [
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
pub const CLASS_COUNT: usize = COMMAND_LABELS.len();
pub const PREDICTIONS_HEADER: &str = "sample_id\texpected_class_id\tpredicted_class_id\tmatch";

pub fn is_destructive_class(class_id: usize) -> bool {
    matches!(
        COMMAND_LABELS.get(class_id),
        Some(&"shutdown") | Some(&"restart")
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationError(pub String);

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EvaluationError {}

fn error<T>(message: impl Into<String>) -> Result<T, EvaluationError> {
    Err(EvaluationError(message.into()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionRow {
    pub sample_id: String,
    pub expected: usize,
    pub predicted: usize,
}

/// Parses the evaluator's `npu-test-predictions.tsv`. `#` lines (trailing
/// metadata) and blank lines are ignored; everything else is validated strictly.
pub fn parse_predictions(text: &str) -> Result<Vec<PredictionRow>, EvaluationError> {
    let mut lines = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    match lines.next() {
        Some(header) if header == PREDICTIONS_HEADER => {}
        _ => return error("predictions file has a missing or unexpected header"),
    }
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for (index, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 4 {
            return error(format!("prediction row {} must have 4 columns", index + 1));
        }
        let sample_id = fields[0];
        if sample_id.is_empty() || sample_id.chars().any(char::is_whitespace) {
            return error(format!(
                "prediction row {} has an invalid sample id",
                index + 1
            ));
        }
        if !seen.insert(sample_id.to_owned()) {
            return error(format!("duplicate sample id in predictions: {sample_id}"));
        }
        let class = |value: &str, what: &str| -> Result<usize, EvaluationError> {
            let parsed: usize = value.parse().map_err(|_| {
                EvaluationError(format!("{sample_id}: {what} class id is not a number"))
            })?;
            if parsed >= CLASS_COUNT {
                return error(format!(
                    "{sample_id}: {what} class id {parsed} is out of range"
                ));
            }
            Ok(parsed)
        };
        let expected = class(fields[1], "expected")?;
        let predicted = class(fields[2], "predicted")?;
        let declared_match = match fields[3] {
            "true" => true,
            "false" => false,
            other => return error(format!("{sample_id}: invalid match column {other:?}")),
        };
        if declared_match != (expected == predicted) {
            return error(format!(
                "{sample_id}: match column contradicts the class ids"
            ));
        }
        rows.push(PredictionRow {
            sample_id: sample_id.to_owned(),
            expected,
            predicted,
        });
    }
    if rows.is_empty() {
        return error("predictions file contains no samples");
    }
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfusionMatrix {
    /// `counts[expected][predicted]`
    pub counts: [[usize; CLASS_COUNT]; CLASS_COUNT],
    pub total: usize,
}

impl ConfusionMatrix {
    pub fn from_rows(rows: &[PredictionRow]) -> Self {
        let mut counts = [[0usize; CLASS_COUNT]; CLASS_COUNT];
        for row in rows {
            counts[row.expected][row.predicted] += 1;
        }
        Self {
            counts,
            total: rows.len(),
        }
    }

    pub fn support(&self, class: usize) -> usize {
        self.counts[class].iter().sum()
    }

    pub fn predicted(&self, class: usize) -> usize {
        (0..CLASS_COUNT)
            .map(|actual| self.counts[actual][class])
            .sum()
    }

    pub fn correct(&self) -> usize {
        (0..CLASS_COUNT)
            .map(|class| self.counts[class][class])
            .sum()
    }

    /// Samples finally assigned to a destructive class that were not of that class.
    pub fn unintended_destructive_activations(&self) -> usize {
        (0..CLASS_COUNT)
            .filter(|class| is_destructive_class(*class))
            .map(|class| {
                (0..CLASS_COUNT)
                    .filter(|actual| *actual != class)
                    .map(|actual| self.counts[actual][class])
                    .sum::<usize>()
            })
            .sum()
    }

    pub fn unknown_false_accepts(&self) -> usize {
        self.support(0) - self.counts[0][0]
    }

    pub fn smallest_support(&self) -> usize {
        (0..CLASS_COUNT)
            .map(|class| self.support(class))
            .min()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassMetrics {
    pub class_id: usize,
    pub label: &'static str,
    pub support: usize,
    pub predicted: usize,
    pub true_positive: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
    pub recall_interval: Option<Interval>,
}

pub fn class_metrics(matrix: &ConfusionMatrix) -> Vec<ClassMetrics> {
    (0..CLASS_COUNT)
        .map(|class| {
            let support = matrix.support(class);
            let predicted = matrix.predicted(class);
            let true_positive = matrix.counts[class][class];
            let precision = if predicted == 0 {
                0.0
            } else {
                true_positive as f64 / predicted as f64
            };
            let recall = if support == 0 {
                0.0
            } else {
                true_positive as f64 / support as f64
            };
            let f1 = if precision + recall == 0.0 {
                0.0
            } else {
                2.0 * precision * recall / (precision + recall)
            };
            ClassMetrics {
                class_id: class,
                label: COMMAND_LABELS[class],
                support,
                predicted,
                true_positive,
                precision,
                recall,
                f1,
                recall_interval: stats::wilson_interval(true_positive, support),
            }
        })
        .collect()
}

/// Mean F1 over classes that have at least one test sample.
pub fn macro_f1(metrics: &[ClassMetrics]) -> f64 {
    let present: Vec<&ClassMetrics> = metrics.iter().filter(|m| m.support > 0).collect();
    if present.is_empty() {
        return 0.0;
    }
    present.iter().map(|m| m.f1).sum::<f64>() / present.len() as f64
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptancePolicy {
    /// `false` until the owner approves the thresholds. While `false`, live
    /// authorization is refused no matter how good the metrics are.
    pub approved: bool,
    pub min_accuracy: f64,
    pub min_macro_f1: f64,
    pub min_class_recall: f64,
    pub max_unknown_false_accept_rate: f64,
    pub max_unintended_destructive_activations: usize,
    /// Upper 95% bound on the unintended-destructive-activation rate.
    pub max_destructive_activation_rate_upper_bound: f64,
}

impl AcceptancePolicy {
    /// Proposed targets, **not approved**. 90% accuracy, 0.90 macro F1 and zero
    /// unintended destructive activations come from the owner's proposal; the
    /// per-class recall floor (0.80), unknown false-accept ceiling (5%) and
    /// destructive-rate bound (5%) are provisional interpretations of "strong"
    /// and "very low" that the owner has not yet fixed.
    pub const PROVISIONAL: Self = Self {
        approved: false,
        min_accuracy: 0.90,
        min_macro_f1: 0.90,
        min_class_recall: 0.80,
        max_unknown_false_accept_rate: 0.05,
        max_unintended_destructive_activations: 0,
        max_destructive_activation_rate_upper_bound: 0.05,
    };

    /// The policy the live gate enforces. Approving thresholds means changing
    /// this constant in a reviewed commit.
    pub const CURRENT: Self = Self::PROVISIONAL;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriterionStatus {
    /// Requirement met and supported by the 95% interval.
    Met,
    /// Point estimate satisfies the requirement but the interval does not:
    /// the sample is too small to establish it.
    NotEstablished,
    Failed,
}

impl CriterionStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Met => "MET",
            Self::NotEstablished => "NOT_ESTABLISHED",
            Self::Failed => "FAILED",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Criterion {
    pub name: String,
    pub requirement: String,
    pub observed: String,
    pub status: CriterionStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    InsufficientEvidence,
    Fail,
}

impl Verdict {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::InsufficientEvidence => "INSUFFICIENT_EVIDENCE",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AcceptanceReport {
    pub policy: AcceptancePolicy,
    pub sample_count: usize,
    pub criteria: Vec<Criterion>,
    pub verdict: Verdict,
    pub limitations: Vec<String>,
}

fn percent(value: f64) -> String {
    format!("{:.1}%", value * 100.0)
}

fn interval_text(interval: Option<Interval>) -> String {
    match interval {
        Some(interval) => format!("[{}, {}]", percent(interval.low), percent(interval.high)),
        None => "undefined".to_string(),
    }
}

/// "At least `minimum`" rates: Met only if the interval's lower bound clears it.
fn at_least(point: f64, interval: Option<Interval>, minimum: f64) -> CriterionStatus {
    if point < minimum {
        CriterionStatus::Failed
    } else if interval.is_some_and(|interval| interval.low >= minimum) {
        CriterionStatus::Met
    } else {
        CriterionStatus::NotEstablished
    }
}

/// "At most `maximum`" rates: Met only if the interval's upper bound is within it.
fn at_most(point: f64, interval: Option<Interval>, maximum: f64) -> CriterionStatus {
    if point > maximum {
        CriterionStatus::Failed
    } else if interval.is_some_and(|interval| interval.high <= maximum) {
        CriterionStatus::Met
    } else {
        CriterionStatus::NotEstablished
    }
}

pub fn evaluate_acceptance(
    rows: &[PredictionRow],
    policy: &AcceptancePolicy,
) -> Result<AcceptanceReport, EvaluationError> {
    if rows.is_empty() {
        return error("no predictions to evaluate");
    }
    let matrix = ConfusionMatrix::from_rows(rows);
    let metrics = class_metrics(&matrix);
    let total = matrix.total;
    let mut criteria = Vec::new();

    let missing: Vec<&str> = metrics
        .iter()
        .filter(|m| m.support == 0)
        .map(|m| m.label)
        .collect();
    criteria.push(Criterion {
        name: "class_coverage".into(),
        requirement: "every class has at least one test sample".into(),
        observed: if missing.is_empty() {
            "all classes present".into()
        } else {
            format!("no samples for: {}", missing.join(", "))
        },
        status: if missing.is_empty() {
            CriterionStatus::Met
        } else {
            CriterionStatus::Failed
        },
    });

    let accuracy = matrix.correct() as f64 / total as f64;
    let accuracy_interval = stats::wilson_interval(matrix.correct(), total);
    criteria.push(Criterion {
        name: "accuracy".into(),
        requirement: format!(
            "accuracy >= {} (95% lower bound must clear it)",
            percent(policy.min_accuracy)
        ),
        observed: format!(
            "{} ({}/{}) 95% interval {}",
            percent(accuracy),
            matrix.correct(),
            total,
            interval_text(accuracy_interval)
        ),
        status: at_least(accuracy, accuracy_interval, policy.min_accuracy),
    });

    let f1 = macro_f1(&metrics);
    criteria.push(Criterion {
        name: "macro_f1".into(),
        requirement: format!(
            "macro F1 >= {:.2} (point estimate; no interval computed)",
            policy.min_macro_f1
        ),
        observed: format!("{f1:.4}"),
        status: if f1 >= policy.min_macro_f1 {
            CriterionStatus::Met
        } else {
            CriterionStatus::Failed
        },
    });

    for class in metrics.iter().filter(|m| m.support > 0) {
        criteria.push(Criterion {
            name: format!("recall:{}", class.label),
            requirement: format!(
                "recall >= {} (95% lower bound must clear it)",
                percent(policy.min_class_recall)
            ),
            observed: format!(
                "{} ({}/{}) 95% interval {}",
                percent(class.recall),
                class.true_positive,
                class.support,
                interval_text(class.recall_interval)
            ),
            status: at_least(class.recall, class.recall_interval, policy.min_class_recall),
        });
    }

    let unknown_total = matrix.support(0);
    let false_accepts = matrix.unknown_false_accepts();
    let false_accept_interval = stats::wilson_interval(false_accepts, unknown_total);
    criteria.push(Criterion {
        name: "unknown_false_accept_rate".into(),
        requirement: format!(
            "unknown speech accepted as a command <= {} (95% upper bound must stay within it)",
            percent(policy.max_unknown_false_accept_rate)
        ),
        observed: if unknown_total == 0 {
            "no unknown samples".into()
        } else {
            format!(
                "{} ({}/{}) 95% interval {}",
                percent(false_accepts as f64 / unknown_total as f64),
                false_accepts,
                unknown_total,
                interval_text(false_accept_interval)
            )
        },
        status: if unknown_total == 0 {
            CriterionStatus::Failed
        } else {
            at_most(
                false_accepts as f64 / unknown_total as f64,
                false_accept_interval,
                policy.max_unknown_false_accept_rate,
            )
        },
    });

    let activations = matrix.unintended_destructive_activations();
    let activation_interval = stats::wilson_interval(activations, total);
    criteria.push(Criterion {
        name: "unintended_destructive_activations".into(),
        requirement: format!(
            "at most {} unintended shutdown/restart activations; 95% upper bound on the rate <= {}",
            policy.max_unintended_destructive_activations,
            percent(policy.max_destructive_activation_rate_upper_bound)
        ),
        observed: format!(
            "{activations} of {total} samples, 95% interval {}",
            interval_text(activation_interval)
        ),
        status: if activations > policy.max_unintended_destructive_activations {
            CriterionStatus::Failed
        } else {
            at_most(
                activations as f64 / total as f64,
                activation_interval,
                policy.max_destructive_activation_rate_upper_bound,
            )
        },
    });

    let verdict = if criteria.iter().any(|c| c.status == CriterionStatus::Failed) {
        Verdict::Fail
    } else if criteria.iter().all(|c| c.status == CriterionStatus::Met) {
        Verdict::Pass
    } else {
        Verdict::InsufficientEvidence
    };

    let mut limitations = Vec::new();
    if !policy.approved {
        limitations.push(
            "The acceptance policy is provisional and has not been approved by the owner; this verdict cannot authorize live execution.".to_string(),
        );
    }
    if let Some(half_width) = stats::worst_case_half_width(total) {
        limitations.push(format!(
            "{total} test samples bound any measured rate to about +/-{:.1} percentage points at best; the smallest class has {} samples.",
            half_width * 100.0,
            matrix.smallest_support()
        ));
    }
    limitations.push(
        "Intervals assume independent samples; utterances from the same recording session are correlated, so true uncertainty is larger.".to_string(),
    );

    Ok(AcceptanceReport {
        policy: *policy,
        sample_count: total,
        criteria,
        verdict,
        limitations,
    })
}

impl AcceptanceReport {
    /// Whether this report may authorize live OS actions. Requires an approved
    /// policy **and** a `Pass` verdict.
    pub fn live_authorization(&self) -> Result<(), String> {
        if !self.policy.approved {
            return Err(
                "the acceptance policy is provisional and has not been approved by the owner"
                    .into(),
            );
        }
        match self.verdict {
            Verdict::Pass => Ok(()),
            Verdict::InsufficientEvidence => Err(
                "held-out evidence is insufficient to establish every acceptance criterion".into(),
            ),
            Verdict::Fail => {
                Err("the held-out results fail at least one acceptance criterion".into())
            }
        }
    }

    /// Line-oriented report for logs. It deliberately never prints
    /// `MODEL_ACCEPTANCE=`: that marker is owned by the (future) approval step.
    pub fn render(&self) -> String {
        let mut text = String::new();
        text.push_str(if self.policy.approved {
            "ACCEPTANCE_POLICY=APPROVED\n"
        } else {
            "ACCEPTANCE_POLICY=PROVISIONAL_NOT_APPROVED\n"
        });
        text.push_str(&format!("ACCEPTANCE_SAMPLE_COUNT={}\n", self.sample_count));
        for criterion in &self.criteria {
            text.push_str(&format!(
                "ACCEPTANCE_CRITERION name={} status={} requirement=\"{}\" observed=\"{}\"\n",
                criterion.name,
                criterion.status.label(),
                criterion.requirement,
                criterion.observed
            ));
        }
        for limitation in &self.limitations {
            text.push_str(&format!("ACCEPTANCE_LIMITATION={limitation}\n"));
        }
        let key = if self.policy.approved {
            "POLICY_VERDICT"
        } else {
            "PROVISIONAL_POLICY_VERDICT"
        };
        text.push_str(&format!("{key}={}\n", self.verdict.label()));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_for(counts: &[(usize, usize, usize)]) -> Vec<PredictionRow> {
        // (expected, predicted, how many)
        let mut rows = Vec::new();
        for (expected, predicted, n) in counts {
            for _ in 0..*n {
                rows.push(PredictionRow {
                    sample_id: format!("s{}", rows.len()),
                    expected: *expected,
                    predicted: *predicted,
                });
            }
        }
        rows
    }

    fn perfect(per_class: usize) -> Vec<PredictionRow> {
        let counts: Vec<(usize, usize, usize)> = (0..CLASS_COUNT)
            .map(|class| (class, class, per_class))
            .collect();
        rows_for(&counts)
    }

    fn approved() -> AcceptancePolicy {
        AcceptancePolicy {
            approved: true,
            ..AcceptancePolicy::PROVISIONAL
        }
    }

    fn status(report: &AcceptanceReport, name: &str) -> CriterionStatus {
        report
            .criteria
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .status
    }

    fn tsv(rows: &[&str]) -> String {
        format!("{PREDICTIONS_HEADER}\n{}\n", rows.join("\n"))
    }

    // ---- parsing ----

    #[test]
    fn parses_the_evaluator_format_and_ignores_trailing_metadata() {
        let text = format!(
            "{}# sample_count=2\n# accuracy=0.5\n",
            tsv(&["a\t1\t1\ttrue", "b\t7\t0\tfalse"])
        );
        let rows = parse_predictions(&text).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[1].expected, rows[1].predicted), (7, 0));
    }

    #[test]
    fn rejects_malformed_prediction_files() {
        let cases = [
            (
                "sample_id\texpected\tpredicted\tmatch\na\t1\t1\ttrue\n",
                "header",
            ),
            (&tsv(&["a\t1\t1"]), "4 columns"),
            (&tsv(&["a\t9\t1\tfalse"]), "out of range"),
            (&tsv(&["a\t1\t12\tfalse"]), "out of range"),
            (&tsv(&["a\tx\t1\tfalse"]), "not a number"),
            (&tsv(&["a\t1\t1\tfalse"]), "contradicts"),
            (&tsv(&["a\t1\t2\ttrue"]), "contradicts"),
            (&tsv(&["a\t1\t1\tyes"]), "invalid match"),
            (&tsv(&["a\t1\t1\ttrue", "a\t2\t2\ttrue"]), "duplicate"),
            (&tsv(&["a b\t1\t1\ttrue"]), "invalid sample id"),
            (&tsv(&[]), "no samples"),
            ("", "header"),
        ];
        for (text, expected) in cases {
            let message = parse_predictions(text).unwrap_err().to_string();
            assert!(
                message.contains(expected),
                "{expected:?} not in {message:?}"
            );
        }
    }

    // ---- metrics ----

    #[test]
    fn class_metrics_match_hand_computed_values() {
        // class 1: 3 true, 1 predicted-as-2 ; class 2: 2 true, 1 predicted-as-1
        let rows = rows_for(&[(1, 1, 3), (1, 2, 1), (2, 2, 2), (2, 1, 1)]);
        let matrix = ConfusionMatrix::from_rows(&rows);
        let metrics = class_metrics(&matrix);
        let one = &metrics[1];
        assert_eq!((one.support, one.predicted, one.true_positive), (4, 4, 3));
        assert!((one.precision - 0.75).abs() < 1e-12);
        assert!((one.recall - 0.75).abs() < 1e-12);
        let two = &metrics[2];
        assert!((two.precision - 2.0 / 3.0).abs() < 1e-12);
        assert!((two.recall - 2.0 / 3.0).abs() < 1e-12);
        let expected_macro = (one.f1 + two.f1) / 2.0; // only classes with support
        assert!((macro_f1(&metrics) - expected_macro).abs() < 1e-12);
    }

    #[test]
    fn unpredicted_class_has_zero_precision_and_f1() {
        let rows = rows_for(&[(3, 1, 4), (1, 1, 4)]);
        let metrics = class_metrics(&ConfusionMatrix::from_rows(&rows));
        assert_eq!(metrics[3].precision, 0.0);
        assert_eq!(metrics[3].f1, 0.0);
    }

    #[test]
    fn destructive_activation_counting_matches_the_trainer_definition() {
        let rows = rows_for(&[
            (7, 7, 5),
            (8, 8, 4),
            (0, 7, 2),
            (5, 8, 1),
            (7, 8, 1),
            (7, 0, 3),
        ]);
        let matrix = ConfusionMatrix::from_rows(&rows);
        assert_eq!(matrix.unintended_destructive_activations(), 4);
        assert_eq!(matrix.unknown_false_accepts(), 2);
    }

    // ---- policy / verdict ----

    // Deliberate constant assertions: approving the policy must be a conscious,
    // reviewed change that also updates this test.
    #[allow(clippy::assertions_on_constants)]
    #[test]
    fn provisional_policy_is_unapproved_and_is_the_enforced_policy() {
        assert!(!AcceptancePolicy::PROVISIONAL.approved);
        assert_eq!(AcceptancePolicy::CURRENT, AcceptancePolicy::PROVISIONAL);
        assert_eq!(AcceptancePolicy::CURRENT.min_accuracy, 0.90);
        assert_eq!(AcceptancePolicy::CURRENT.min_macro_f1, 0.90);
        assert_eq!(
            AcceptancePolicy::CURRENT.max_unintended_destructive_activations,
            0
        );
    }

    #[test]
    fn a_perfect_result_still_cannot_authorize_live_mode_while_unapproved() {
        let report = evaluate_acceptance(&perfect(100), &AcceptancePolicy::CURRENT).unwrap();
        assert_eq!(report.verdict, Verdict::Pass);
        let refusal = report.live_authorization().unwrap_err();
        assert!(refusal.contains("provisional"), "{refusal}");
    }

    #[test]
    fn a_perfect_large_result_passes_only_under_an_approved_policy() {
        let report = evaluate_acceptance(&perfect(100), &approved()).unwrap();
        assert_eq!(report.verdict, Verdict::Pass);
        assert!(report.live_authorization().is_ok());
    }

    #[test]
    fn sixty_flawless_unknown_samples_cannot_establish_a_five_percent_ceiling() {
        // 0/60 false accepts still has a 95% upper bound of about 6.0%; roughly
        // 73 unknown samples are needed before 5% can be supported.
        let sixty = evaluate_acceptance(&perfect(60), &approved()).unwrap();
        assert_eq!(
            status(&sixty, "unknown_false_accept_rate"),
            CriterionStatus::NotEstablished
        );
        assert_eq!(sixty.verdict, Verdict::InsufficientEvidence);
        let eighty = evaluate_acceptance(&perfect(80), &approved()).unwrap();
        assert_eq!(
            status(&eighty, "unknown_false_accept_rate"),
            CriterionStatus::Met
        );
    }

    #[test]
    fn perfect_results_on_ten_samples_per_class_are_insufficient_evidence() {
        // 90/90 correct, but 10/10 per class cannot show recall >= 80% at 95% confidence.
        let report = evaluate_acceptance(&perfect(10), &approved()).unwrap();
        assert_eq!(status(&report, "accuracy"), CriterionStatus::Met);
        assert_eq!(
            status(&report, "recall:shutdown"),
            CriterionStatus::NotEstablished
        );
        assert_eq!(report.verdict, Verdict::InsufficientEvidence);
        assert!(report.live_authorization().is_err());
    }

    #[test]
    fn low_accuracy_fails() {
        // 36/90 correct, like the validation experiment's headline.
        let mut counts = Vec::new();
        for class in 0..CLASS_COUNT {
            counts.push((class, class, 4));
            counts.push((class, (class + 1) % CLASS_COUNT, 6));
        }
        let report = evaluate_acceptance(&rows_for(&counts), &approved()).unwrap();
        assert_eq!(status(&report, "accuracy"), CriterionStatus::Failed);
        assert_eq!(report.verdict, Verdict::Fail);
    }

    #[test]
    fn unknown_speech_accepted_as_a_command_fails_the_false_accept_criterion() {
        let mut counts: Vec<(usize, usize, usize)> = (1..CLASS_COUNT).map(|c| (c, c, 60)).collect();
        counts.push((0, 0, 50));
        counts.push((0, 1, 10)); // 10 of 60 unknown accepted as show_time
        let report = evaluate_acceptance(&rows_for(&counts), &approved()).unwrap();
        assert_eq!(
            status(&report, "unknown_false_accept_rate"),
            CriterionStatus::Failed
        );
        assert_eq!(report.verdict, Verdict::Fail);
    }

    #[test]
    fn a_single_unintended_destructive_activation_fails_regardless_of_accuracy() {
        let mut counts: Vec<(usize, usize, usize)> =
            (0..CLASS_COUNT).map(|c| (c, c, 200)).collect();
        counts[0] = (0, 0, 199);
        counts.push((0, 7, 1)); // one unknown heard as shutdown
        let report = evaluate_acceptance(&rows_for(&counts), &approved()).unwrap();
        assert!(report.sample_count > 1_000);
        assert_eq!(
            status(&report, "unintended_destructive_activations"),
            CriterionStatus::Failed
        );
        assert_eq!(report.verdict, Verdict::Fail);
        assert!(report.live_authorization().is_err());
    }

    #[test]
    fn missing_classes_fail_coverage() {
        let counts: Vec<(usize, usize, usize)> = (0..CLASS_COUNT - 1).map(|c| (c, c, 60)).collect();
        let report = evaluate_acceptance(&rows_for(&counts), &approved()).unwrap();
        assert_eq!(status(&report, "class_coverage"), CriterionStatus::Failed);
        assert_eq!(report.verdict, Verdict::Fail);
    }

    #[test]
    fn empty_input_is_an_error_not_a_pass() {
        assert!(evaluate_acceptance(&[], &approved()).is_err());
    }

    // ---- reporting ----

    #[test]
    fn rendered_report_includes_counts_intervals_and_limitations() {
        let report = evaluate_acceptance(&perfect(10), &AcceptancePolicy::CURRENT).unwrap();
        let text = report.render();
        assert!(text.contains("ACCEPTANCE_POLICY=PROVISIONAL_NOT_APPROVED"));
        assert!(text.contains("ACCEPTANCE_SAMPLE_COUNT=90"));
        assert!(text.contains("(90/90) 95% interval ["));
        assert!(text.contains("name=recall:restart status=NOT_ESTABLISHED"));
        assert!(text.contains("ACCEPTANCE_LIMITATION=90 test samples"));
        assert!(text.contains("PROVISIONAL_POLICY_VERDICT=INSUFFICIENT_EVIDENCE"));
    }

    #[test]
    fn the_report_never_prints_the_model_acceptance_marker() {
        for rows in [perfect(10), perfect(100)] {
            for policy in [AcceptancePolicy::PROVISIONAL, approved()] {
                let text = evaluate_acceptance(&rows, &policy).unwrap().render();
                assert!(!text.contains("MODEL_ACCEPTANCE"), "{text}");
            }
        }
    }

    // ---- drift guard ----

    fn labels_in(source: &str) -> Vec<String> {
        let start = source.find("const LABELS: [&str; 9] = [").expect("LABELS");
        let body = &source[start..];
        let end = body.find("];").unwrap();
        body[..end]
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                line.strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix("\","))
                    .map(str::to_owned)
            })
            .collect()
    }

    #[test]
    fn every_label_list_in_the_trainer_matches_the_canonical_order() {
        let canonical: Vec<String> = COMMAND_LABELS.iter().map(|s| s.to_string()).collect();
        for (name, source) in [
            ("main.rs", include_str!("main.rs")),
            (
                "zero-evaluate-phoenix.rs",
                include_str!("bin/zero-evaluate-phoenix.rs"),
            ),
            (
                "zero-record-commands.rs",
                include_str!("bin/zero-record-commands.rs"),
            ),
        ] {
            assert_eq!(labels_in(source), canonical, "{name} drifted");
        }
    }
}
