//! Small, dependency-free statistics helpers for model reports.
//!
//! Small evaluation sets make raw accuracies look more precise than they are.
//! These helpers put an uncertainty interval next to every reported rate and
//! quantify how optimistic a validation-selected number is. They are
//! descriptive aids: no threshold in ZERO is derived from them.

/// Two-sided 95% standard-normal quantile.
pub const Z_95: f64 = 1.959_963_984_540_054;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub low: f64,
    pub high: f64,
}

impl Interval {
    pub fn half_width(&self) -> f64 {
        (self.high - self.low) / 2.0
    }
}

/// Wilson score interval for a binomial proportion at 95% confidence.
///
/// Returns `None` when `total == 0` or `successes > total`. Unlike the normal
/// approximation it stays inside [0, 1] and is informative at 0/n and n/n.
pub fn wilson_interval(successes: usize, total: usize) -> Option<Interval> {
    if total == 0 || successes > total {
        return None;
    }
    let n = total as f64;
    let p = successes as f64 / n;
    let z2 = Z_95 * Z_95;
    let denominator = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denominator;
    let spread = Z_95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denominator;
    Some(Interval {
        low: (centre - spread).max(0.0),
        high: (centre + spread).min(1.0),
    })
}

/// Half-width of the 95% Wilson interval in the worst case (observed rate 0.5):
/// the best precision any rate measured on `total` samples can have.
pub fn worst_case_half_width(total: usize) -> Option<f64> {
    if total == 0 {
        return None;
    }
    let n = total as f64;
    let z2 = Z_95 * Z_95;
    Some(Z_95 * (0.25 / n + z2 / (4.0 * n * n)).sqrt() / (1.0 + z2 / n))
}

/// Approximate samples needed to measure a rate near `rate` to `+- half_width`
/// (normal approximation; use only to size an evaluation set).
pub fn samples_for_half_width(rate: f64, half_width: f64) -> Option<usize> {
    if !(0.0..=1.0).contains(&rate) || half_width <= 0.0 || !half_width.is_finite() {
        return None;
    }
    Some((Z_95 * Z_95 * rate * (1.0 - rate) / (half_width * half_width)).ceil() as usize)
}

/// How optimistic the validation score of a checkpoint chosen as the best
/// epoch on that same validation split is likely to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionSummary {
    pub epochs_examined: usize,
    /// Best validation macro accuracy over all epochs (what training reports).
    pub selected: f32,
    pub mean_over_epochs: f32,
    pub median_over_epochs: f32,
    /// `selected - median_over_epochs`: a heuristic indicator of how much of
    /// the headline number comes from picking the maximum of noisy
    /// measurements. It is **not** an unbiased estimate of the bias.
    pub optimism_vs_median: f32,
}

pub fn selection_summary(validation_macro_accuracy_per_epoch: &[f32]) -> Option<SelectionSummary> {
    if validation_macro_accuracy_per_epoch.is_empty()
        || validation_macro_accuracy_per_epoch
            .iter()
            .any(|value| !value.is_finite())
    {
        return None;
    }
    let mut sorted = validation_macro_accuracy_per_epoch.to_vec();
    sorted.sort_by(f32::total_cmp);
    let count = sorted.len();
    let selected = sorted[count - 1];
    let median = if count % 2 == 1 {
        sorted[count / 2]
    } else {
        0.5 * (sorted[count / 2 - 1] + sorted[count / 2])
    };
    let mean = sorted.iter().sum::<f32>() / count as f32;
    Some(SelectionSummary {
        epochs_examined: count,
        selected,
        mean_over_epochs: mean,
        median_over_epochs: median,
        optimism_vs_median: selected - median,
    })
}

/// Human-readable limitations that follow from the size and structure of the
/// data. Every line is computed from the inputs; none is boilerplate that
/// would be printed regardless of the numbers.
pub fn sample_size_limitations(
    test_samples: usize,
    validation_samples: usize,
    smallest_class_support: usize,
    session_count: usize,
    selection: Option<&SelectionSummary>,
) -> Vec<String> {
    let mut lines = Vec::new();
    match worst_case_half_width(test_samples) {
        Some(half_width) => lines.push(format!(
            "Held-out test set has {test_samples} samples: even in the best case a rate measured on it is only known to about +/-{:.1} percentage points (95% Wilson).",
            half_width * 100.0
        )),
        None => lines.push("No held-out test samples were evaluated.".to_string()),
    }
    if let Some(needed) = samples_for_half_width(0.9, 0.05) {
        if test_samples < needed {
            lines.push(format!(
                "Resolving a 90% accuracy to +/-5 points needs roughly {needed} independent test samples; this test set has {test_samples}, so a 90% claim cannot be statistically supported."
            ));
        }
    }
    if smallest_class_support > 0 {
        lines.push(format!(
            "The smallest class has only {smallest_class_support} test samples; its recall is known to roughly +/-{:.0} points or worse.",
            worst_case_half_width(smallest_class_support).unwrap_or(0.0) * 100.0
        ));
    } else {
        lines.push("At least one class has no test samples; its recall is undefined.".to_string());
    }
    lines.push(format!(
        "Samples come from {session_count} recording session(s). The intervals assume independent samples, but utterances recorded in the same session are correlated, so the true uncertainty is larger and results do not extend to other speakers, microphones or rooms."
    ));
    if let Some(selection) = selection {
        lines.push(format!(
            "The checkpoint and rejection thresholds were chosen on the same {validation_samples} validation samples. The headline validation score ({:.1}%) is the best of {} epochs (median {:.1}%, mean {:.1}%), so it is optimistically biased; do not quote it as expected performance.",
            selection.selected * 100.0,
            selection.epochs_examined,
            selection.median_over_epochs * 100.0,
            selection.mean_over_epochs * 100.0
        ));
    }
    lines.push(
        "Observing zero unintended destructive activations only bounds the true rate from above (see the reported 95% upper bound); it does not prove safety."
            .to_string(),
    );
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1.0e-5,
            "expected {expected}, got {actual}"
        );
    }

    // Reference values were computed independently from the Wilson formula.
    #[test]
    fn wilson_matches_independent_reference_values() {
        let cases = [
            (36, 90, 0.30489, 0.503297),
            (0, 10, 0.0, 0.277533),
            (10, 10, 0.722467, 1.0),
            (0, 90, 0.0, 0.040936),
            (5, 10, 0.236593, 0.763407),
            (81, 90, 0.820758, 0.946493),
            (1, 1, 0.206549, 1.0),
        ];
        for (successes, total, low, high) in cases {
            let interval = wilson_interval(successes, total).unwrap();
            close(interval.low, low);
            close(interval.high, high);
        }
    }

    #[test]
    fn wilson_rejects_invalid_inputs() {
        assert_eq!(wilson_interval(0, 0), None);
        assert_eq!(wilson_interval(5, 4), None);
    }

    #[test]
    fn wilson_always_stays_inside_the_unit_interval_and_contains_the_estimate() {
        for total in 1..=60usize {
            for successes in 0..=total {
                let interval = wilson_interval(successes, total).unwrap();
                let estimate = successes as f64 / total as f64;
                assert!(interval.low >= 0.0 && interval.high <= 1.0);
                assert!(interval.low <= estimate + 1.0e-12 && estimate <= interval.high + 1.0e-12);
            }
        }
    }

    #[test]
    fn intervals_narrow_as_samples_grow() {
        let small = wilson_interval(9, 10).unwrap().half_width();
        let large = wilson_interval(90, 100).unwrap().half_width();
        assert!(large < small);
    }

    #[test]
    fn worst_case_half_width_matches_the_half_rate_interval() {
        close(worst_case_half_width(90).unwrap(), 0.101163);
        close(
            worst_case_half_width(90).unwrap(),
            wilson_interval(45, 90).unwrap().half_width(),
        );
        assert_eq!(worst_case_half_width(0), None);
    }

    #[test]
    fn sample_size_for_five_point_precision_at_ninety_percent_is_139() {
        assert_eq!(samples_for_half_width(0.9, 0.05), Some(139));
        assert_eq!(samples_for_half_width(1.5, 0.05), None);
        assert_eq!(samples_for_half_width(0.9, 0.0), None);
    }

    #[test]
    fn selection_summary_quantifies_picking_the_maximum() {
        let summary = selection_summary(&[0.1, 0.3, 0.4, 0.2]).unwrap();
        assert_eq!(summary.epochs_examined, 4);
        assert_eq!(summary.selected, 0.4);
        assert!((summary.median_over_epochs - 0.25).abs() < 1.0e-6);
        assert!((summary.mean_over_epochs - 0.25).abs() < 1.0e-6);
        assert!((summary.optimism_vs_median - 0.15).abs() < 1.0e-6);
        let odd = selection_summary(&[0.2, 0.5, 0.3]).unwrap();
        assert_eq!(odd.median_over_epochs, 0.3);
    }

    #[test]
    fn selection_summary_rejects_empty_or_non_finite_input() {
        assert_eq!(selection_summary(&[]), None);
        assert_eq!(selection_summary(&[0.1, f32::NAN]), None);
    }

    #[test]
    fn limitations_are_computed_from_the_actual_sample_sizes() {
        let selection = selection_summary(&[0.2, 0.4, 0.3]).unwrap();
        let lines = sample_size_limitations(90, 90, 10, 3, Some(&selection)).join("\n");
        assert!(lines.contains("90 samples"));
        assert!(lines.contains("+/-10.1 percentage points"));
        assert!(lines.contains("roughly 139 independent test samples"));
        assert!(lines.contains("3 recording session(s)"));
        assert!(lines.contains("optimistically biased"));
        assert!(lines.contains("best of 3 epochs"));
        assert!(lines.contains("does not prove safety"));
    }

    #[test]
    fn a_large_test_set_does_not_print_the_too_small_warning() {
        let lines = sample_size_limitations(500, 90, 50, 5, None).join("\n");
        assert!(!lines.contains("cannot be statistically supported"));
        assert!(!lines.contains("optimistically biased"));
    }

    #[test]
    fn empty_class_support_is_reported_as_undefined() {
        let lines = sample_size_limitations(90, 90, 0, 1, None).join("\n");
        assert!(lines.contains("no test samples"));
    }
}
