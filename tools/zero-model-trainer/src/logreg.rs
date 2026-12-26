//! Deterministic multinomial logistic-regression diagnostic.
//!
//! This module is a training-time evaluation diagnostic only. It is not a product
//! inference path: it exports no model, writes no artifact, never touches rejection
//! thresholds or model-acceptance state, and is never linked into the NPU runtime.
//!
//! Objective, with `W` the weight matrix and `b` the bias vector:
//!
//! ```text
//! J(W, b) = mean_i( softmax cross-entropy ) + 0.5 * lambda * sum(W^2)
//! ```
//!
//! The bias is not regularized, and softmax is invariant to adding one constant to every
//! class score. `J` is therefore convex and strongly convex in the weights, but exactly
//! flat along one direction: shifting all class biases by the same amount. The set of
//! minimizers is a line, not a point. The representation is made canonical by fixing the
//! biases to sum to zero: the bias gradient is projected onto that subspace and the fitted
//! biases are centred. Predictions and loss do not depend on this choice, and within the
//! subspace the minimizer is unique. It is found by full-batch L-BFGS started from zero,
//! so the fit contains no randomness and no seed dependence.
//!
//! Protocol (every step sees only the data it is allowed to see):
//!
//! 1. Leave-one-training-session-out cross-validation. Each fold re-fits the feature
//!    normalization and the model on the remaining training sessions only, then scores the
//!    held-out session. The normalization uses the same formula and `1e-4` standard
//!    deviation floor as the MLP trainer's `fit_normalization`, but is kept in `f64`; the
//!    MLP path computes in `f64` and then rounds the mean and inverse deviation to `f32`.
//! 2. `lambda` is the grid value with the lowest mean held-out macro cross-entropy
//!    (ties prefer the larger `lambda`). The validation split is not an input to steps 1-2.
//!    Every fit must converge: a fit that misses the gradient tolerance within the
//!    iteration cap is an error, so no `lambda` is ever selected from, or scored with, an
//!    unconverged fit.
//! 3. The selected configuration is re-fitted on all training samples.
//! 4. [`FinalFit::evaluate_validation_once`] consumes the final fit, so the validation
//!    split can be scored exactly once. The score is not held-out test performance.
//!
//! The training and validation slices are separate parameters of every function that
//! fits or selects, so held-out test samples cannot reach this module unless a caller
//! passes them explicitly. The trainer's `logreg_inputs` never does.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

/// Regularization strengths swept by the diagnostic, in decade steps.
///
/// `lambda` multiplies `0.5 * sum(W^2)` next to a *mean* (per-sample) cross-entropy, so
/// values are comparable across training-set sizes.
///
/// The grid deliberately stops at 100. For very large `lambda` (about `1e5` and above) the
/// objective changes by less than one unit in the last place while the gradient is still
/// above the `1e-6` tolerance, so a fit can stall there. Such a fit is an error, never
/// silently accepted; the tolerance is not relaxed to make extreme values pass.
pub const REGULARIZATION_GRID: [f64; 7] = [1.0e-4, 1.0e-3, 1.0e-2, 1.0e-1, 1.0, 10.0, 100.0];

/// Every training session must hold at least this many samples of every class, so that
/// each leave-one-session-out fold both trains on and scores every class.
pub const MIN_SAMPLES_PER_CLASS_PER_SESSION: usize = 5;

const STANDARD_DEVIATION_FLOOR: f64 = 1.0e-4;
const MAX_ITERATIONS: usize = 500;
const HISTORY_LENGTH: usize = 10;
const GRADIENT_TOLERANCE: f64 = 1.0e-6;
const ARMIJO_CONSTANT: f64 = 1.0e-4;
const MAX_BACKTRACKS: usize = 60;
const CURVATURE_SKIP_RATIO: f64 = 1.0e-10;
const SELECTION_TIE_TOLERANCE: f64 = 1.0e-12;
const LARGE_STANDARDIZED_MAGNITUDE: f64 = 10.0;
const PER_CLASS_HEADER: &str = "label\tsupport\tpredicted\trecall\tprecision\tf1";

/// Failure of the diagnostic. The message always says which requirement was not met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogregError {
    message: String,
}

impl LogregError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    fn with_context(self, context: &str) -> Self {
        Self::new(format!("{context}: {}", self.message))
    }
}

impl fmt::Display for LogregError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "logistic-regression diagnostic: {}",
            self.message
        )
    }
}

impl Error for LogregError {}

/// One labelled feature vector together with the recording session it came from.
#[derive(Clone, Copy, Debug)]
pub struct LabeledSample<'a> {
    pub features: &'a [f32],
    pub label: usize,
    pub session: &'a str,
}

/// Fixed experiment shape. `labels` defines the class count and printing order.
#[derive(Clone, Copy, Debug)]
pub struct Spec<'a> {
    pub labels: &'a [&'a str],
    pub feature_count: usize,
    pub lambdas: &'a [f64],
}

/// Per-class results on one evaluation set.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassMetrics {
    pub support: usize,
    pub predicted: usize,
    pub true_positive: usize,
    pub recall: f64,
    pub precision: f64,
    pub f1: f64,
    pub mean_cross_entropy: f64,
}

/// Metrics for one model on one evaluation set. `confusion` has actual classes as rows
/// and predicted classes as columns.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluationReport {
    pub samples: usize,
    pub accuracy: f64,
    pub macro_accuracy: f64,
    pub macro_f1: f64,
    pub cross_entropy: f64,
    pub macro_cross_entropy: f64,
    pub per_class: Vec<ClassMetrics>,
    pub confusion: Vec<Vec<usize>>,
    pub max_abs_standardized_feature: f64,
    pub fraction_abs_standardized_over_10: f64,
}

impl EvaluationReport {
    fn from_counts(
        confusion: Vec<Vec<usize>>,
        loss_sums: &[f64],
        max_abs_standardized_feature: f64,
        fraction_abs_standardized_over_10: f64,
    ) -> Self {
        let samples: usize = confusion.iter().map(|row| row.iter().sum::<usize>()).sum();
        let mut per_class = Vec::with_capacity(confusion.len());
        let mut correct = 0usize;
        let mut populated = 0usize;
        let mut recall_total = 0.0_f64;
        let mut f1_total = 0.0_f64;
        let mut macro_loss_total = 0.0_f64;
        for (class, row) in confusion.iter().enumerate() {
            let support: usize = row.iter().sum();
            let predicted: usize = confusion.iter().map(|other| other[class]).sum();
            let true_positive = row[class];
            let recall = ratio(true_positive, support);
            let precision = ratio(true_positive, predicted);
            let f1 = if precision + recall > 0.0 {
                2.0 * precision * recall / (precision + recall)
            } else {
                0.0
            };
            let mean_cross_entropy = if support > 0 {
                loss_sums[class] / support as f64
            } else {
                0.0
            };
            correct += true_positive;
            if support > 0 {
                populated += 1;
                recall_total += recall;
                f1_total += f1;
                macro_loss_total += mean_cross_entropy;
            }
            per_class.push(ClassMetrics {
                support,
                predicted,
                true_positive,
                recall,
                precision,
                f1,
                mean_cross_entropy,
            });
        }
        let populated_count = populated.max(1) as f64;
        Self {
            samples,
            accuracy: ratio(correct, samples),
            macro_accuracy: recall_total / populated_count,
            macro_f1: f1_total / populated_count,
            cross_entropy: loss_sums.iter().sum::<f64>() / samples.max(1) as f64,
            macro_cross_entropy: macro_loss_total / populated_count,
            per_class,
            confusion,
            max_abs_standardized_feature,
            fraction_abs_standardized_over_10,
        }
    }
}

/// One leave-one-session-out fold for one `lambda`.
#[derive(Clone, Debug, PartialEq)]
pub struct FoldResult {
    pub held_out_session: String,
    pub training_sessions: Vec<String>,
    pub training_samples: usize,
    pub held_out_samples: usize,
    pub iterations: usize,
    pub converged: bool,
    pub model_fingerprint: u64,
    pub report: EvaluationReport,
}

/// All folds for one `lambda`, with equal weight per held-out session.
#[derive(Clone, Debug, PartialEq)]
pub struct LambdaResult {
    pub lambda: f64,
    pub folds: Vec<FoldResult>,
    pub mean_accuracy: f64,
    pub mean_macro_accuracy: f64,
    pub mean_macro_cross_entropy: f64,
}

impl LambdaResult {
    fn from_folds(lambda: f64, folds: Vec<FoldResult>) -> Self {
        let count = folds.len().max(1) as f64;
        let mean_accuracy = folds.iter().map(|fold| fold.report.accuracy).sum::<f64>() / count;
        let mean_macro_accuracy = folds
            .iter()
            .map(|fold| fold.report.macro_accuracy)
            .sum::<f64>()
            / count;
        let mean_macro_cross_entropy = folds
            .iter()
            .map(|fold| fold.report.macro_cross_entropy)
            .sum::<f64>()
            / count;
        Self {
            lambda,
            folds,
            mean_accuracy,
            mean_macro_accuracy,
            mean_macro_cross_entropy,
        }
    }
}

/// Cross-validation results for every `lambda` in the grid. `sessions` is sorted.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossValidation {
    pub sessions: Vec<String>,
    pub results: Vec<LambdaResult>,
}

/// The regularization strength chosen from cross-validation alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub lambda: f64,
    pub mean_macro_cross_entropy: f64,
    pub on_grid_boundary: bool,
}

/// Optimizer outcome and identity of a fitted model.
#[derive(Clone, Debug, PartialEq)]
pub struct FitSummary {
    pub lambda: f64,
    pub training_samples: usize,
    pub iterations: usize,
    pub converged: bool,
    pub gradient_norm: f64,
    pub objective: f64,
    pub fingerprint: u64,
}

/// Everything the diagnostic reports.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticReport {
    pub labels: Vec<String>,
    pub feature_count: usize,
    pub grid: Vec<f64>,
    pub training_sessions: Vec<String>,
    pub cross_validation: CrossValidation,
    pub selection: Selection,
    pub final_fit: FitSummary,
    pub validation_samples: usize,
    pub validation: EvaluationReport,
}

#[derive(Clone, Debug, PartialEq)]
struct Normalization {
    mean: Vec<f64>,
    inverse_std: Vec<f64>,
}

impl Normalization {
    /// Population mean and standard deviation of `samples`, with the trainer's `1e-4` floor.
    fn fit(samples: &[LabeledSample<'_>], feature_count: usize) -> Self {
        let count = samples.len() as f64;
        let mut mean = vec![0.0_f64; feature_count];
        for sample in samples {
            for (slot, &value) in mean.iter_mut().zip(sample.features.iter()) {
                *slot += f64::from(value);
            }
        }
        for slot in &mut mean {
            *slot /= count;
        }
        let mut variance = vec![0.0_f64; feature_count];
        for sample in samples {
            for ((slot, &value), &centre) in variance
                .iter_mut()
                .zip(sample.features.iter())
                .zip(mean.iter())
            {
                let delta = f64::from(value) - centre;
                *slot += delta * delta;
            }
        }
        let inverse_std = variance
            .iter()
            .map(|sum| 1.0 / (sum / count).sqrt().max(STANDARD_DEVIATION_FLOOR))
            .collect();
        Self { mean, inverse_std }
    }

    fn standardize(&self, features: &[f32]) -> Vec<f64> {
        features
            .iter()
            .zip(self.mean.iter())
            .zip(self.inverse_std.iter())
            .map(|((&value, &centre), &inverse)| (f64::from(value) - centre) * inverse)
            .collect()
    }
}

/// Convex training problem over one standardized design matrix. Parameters are laid out
/// as `features * classes` row-major weights followed by `classes` biases.
struct Problem<'a> {
    inputs: &'a [f64],
    labels: &'a [usize],
    samples: usize,
    features: usize,
    classes: usize,
    lambda: f64,
}

impl Problem<'_> {
    fn parameter_count(&self) -> usize {
        self.features * self.classes + self.classes
    }

    /// Objective value; the gradient is written into `gradient`.
    fn objective(&self, parameters: &[f64], gradient: &mut [f64]) -> f64 {
        let classes = self.classes;
        let weight_count = self.features * classes;
        let (weights, bias) = parameters.split_at(weight_count);
        gradient.fill(0.0);
        let inverse_count = 1.0 / self.samples as f64;
        let mut loss = 0.0_f64;
        let mut scores = vec![0.0_f64; classes];
        for sample in 0..self.samples {
            let row = &self.inputs[sample * self.features..(sample + 1) * self.features];
            let label = self.labels[sample];
            scores.copy_from_slice(bias);
            for (feature, &value) in row.iter().enumerate() {
                let base = feature * classes;
                for (class, score) in scores.iter_mut().enumerate() {
                    *score += value * weights[base + class];
                }
            }
            let label_score = scores[label];
            let maximum = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut total = 0.0_f64;
            for score in scores.iter_mut() {
                *score = (*score - maximum).exp();
                total += *score;
            }
            loss += maximum + total.ln() - label_score;
            for (class, score) in scores.iter_mut().enumerate() {
                let mut delta = *score / total;
                if class == label {
                    delta -= 1.0;
                }
                *score = delta * inverse_count;
            }
            for (slot, &delta) in gradient[weight_count..].iter_mut().zip(scores.iter()) {
                *slot += delta;
            }
            for (feature, &value) in row.iter().enumerate() {
                let base = feature * classes;
                for (class, &delta) in scores.iter().enumerate() {
                    gradient[base + class] += value * delta;
                }
            }
        }
        // The exact bias gradient sums to zero (softmax shift invariance). Projecting it
        // removes rounding drift and keeps every iterate in the sum-zero bias subspace.
        let bias_gradient = &mut gradient[weight_count..];
        let mean_bias_gradient = bias_gradient.iter().sum::<f64>() / classes as f64;
        for slot in bias_gradient.iter_mut() {
            *slot -= mean_bias_gradient;
        }
        let mut penalty = 0.0_f64;
        for (slot, &weight) in gradient[..weight_count].iter_mut().zip(weights.iter()) {
            *slot += self.lambda * weight;
            penalty += weight * weight;
        }
        loss * inverse_count + 0.5 * self.lambda * penalty
    }
}

struct CurvaturePair {
    step: Vec<f64>,
    change: Vec<f64>,
    rho: f64,
}

struct Optimum {
    parameters: Vec<f64>,
    objective: f64,
    gradient_norm: f64,
    iterations: usize,
    converged: bool,
}

fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| a * b)
        .sum::<f64>()
}

fn add_scaled(target: &mut [f64], scale: f64, source: &[f64]) {
    for (slot, &value) in target.iter_mut().zip(source.iter()) {
        *slot += scale * value;
    }
}

/// Largest absolute component, or NaN when any component is not finite.
fn infinity_norm(values: &[f64]) -> f64 {
    if values.iter().any(|value| !value.is_finite()) {
        return f64::NAN;
    }
    values
        .iter()
        .fold(0.0_f64, |maximum, value| maximum.max(value.abs()))
}

/// Standard two-loop recursion; returns the quasi-Newton descent direction `-H * gradient`.
fn lbfgs_direction(history: &[CurvaturePair], gradient: &[f64]) -> Vec<f64> {
    let mut direction = gradient.to_vec();
    let mut alphas = vec![0.0_f64; history.len()];
    for (index, pair) in history.iter().enumerate().rev() {
        let alpha = pair.rho * dot(&pair.step, &direction);
        alphas[index] = alpha;
        add_scaled(&mut direction, -alpha, &pair.change);
    }
    if let Some(last) = history.last() {
        let scale = dot(&last.step, &last.change) / dot(&last.change, &last.change);
        for slot in &mut direction {
            *slot *= scale;
        }
    }
    for (index, pair) in history.iter().enumerate() {
        let beta = pair.rho * dot(&pair.change, &direction);
        add_scaled(&mut direction, alphas[index] - beta, &pair.step);
    }
    for slot in &mut direction {
        *slot = -*slot;
    }
    direction
}

/// Full-batch L-BFGS with Armijo backtracking, started from the zero vector.
fn minimize(problem: &Problem<'_>, max_iterations: usize) -> Result<Optimum, LogregError> {
    let count = problem.parameter_count();
    let mut parameters = vec![0.0_f64; count];
    let mut gradient = vec![0.0_f64; count];
    let mut value = problem.objective(&parameters, &mut gradient);
    let mut candidate = vec![0.0_f64; count];
    let mut candidate_gradient = vec![0.0_f64; count];
    let mut history: Vec<CurvaturePair> = Vec::with_capacity(HISTORY_LENGTH + 1);
    let mut iterations = 0usize;
    let mut converged = false;

    while iterations < max_iterations {
        let gradient_norm = infinity_norm(&gradient);
        if !value.is_finite() || !gradient_norm.is_finite() {
            return Err(LogregError::new("objective or gradient became non-finite"));
        }
        if gradient_norm <= GRADIENT_TOLERANCE {
            converged = true;
            break;
        }

        let mut direction = lbfgs_direction(&history, &gradient);
        let mut slope = dot(&direction, &gradient);
        if slope >= 0.0 {
            history.clear();
            direction = gradient.iter().map(|component| -component).collect();
            slope = -dot(&gradient, &gradient);
        }
        let mut step = if history.is_empty() {
            1.0 / dot(&gradient, &gradient).sqrt()
        } else {
            1.0
        };

        let mut accepted = false;
        let mut candidate_value = value;
        for _ in 0..MAX_BACKTRACKS {
            for ((slot, &base), &delta) in candidate
                .iter_mut()
                .zip(parameters.iter())
                .zip(direction.iter())
            {
                *slot = base + step * delta;
            }
            candidate_value = problem.objective(&candidate, &mut candidate_gradient);
            if candidate_value.is_finite()
                && candidate_value <= value + ARMIJO_CONSTANT * step * slope
            {
                accepted = true;
                break;
            }
            step *= 0.5;
        }
        if !accepted {
            if history.is_empty() {
                break;
            }
            history.clear();
            continue;
        }

        let step_vector: Vec<f64> = candidate
            .iter()
            .zip(parameters.iter())
            .map(|(new, old)| new - old)
            .collect();
        let change: Vec<f64> = candidate_gradient
            .iter()
            .zip(gradient.iter())
            .map(|(new, old)| new - old)
            .collect();
        let curvature = dot(&step_vector, &change);
        let scale = dot(&step_vector, &step_vector).sqrt() * dot(&change, &change).sqrt();
        if curvature > CURVATURE_SKIP_RATIO * scale {
            history.push(CurvaturePair {
                step: step_vector,
                change,
                rho: 1.0 / curvature,
            });
            if history.len() > HISTORY_LENGTH {
                history.remove(0);
            }
        }
        std::mem::swap(&mut parameters, &mut candidate);
        std::mem::swap(&mut gradient, &mut candidate_gradient);
        value = candidate_value;
        iterations += 1;
    }

    let gradient_norm = infinity_norm(&gradient);
    if !value.is_finite() || !gradient_norm.is_finite() {
        return Err(LogregError::new("objective or gradient became non-finite"));
    }
    Ok(Optimum {
        parameters,
        objective: value,
        gradient_norm,
        iterations,
        converged: converged || gradient_norm <= GRADIENT_TOLERANCE,
    })
}

/// FNV-1a over the exact bit patterns, so two fits are "the same" only if bit-identical.
fn fingerprint(groups: &[&[f64]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for group in groups {
        for value in group.iter() {
            for byte in value.to_bits().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    hash
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

/// Numerically stable softmax cross-entropy of `label` given raw scores.
fn cross_entropy(scores: &[f64], label: usize) -> f64 {
    let maximum = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let total: f64 = scores.iter().map(|score| (score - maximum).exp()).sum();
    maximum + total.ln() - scores[label]
}

/// Index of the first maximum, matching the trainer's tie behaviour.
fn first_argmax(values: &[f64]) -> usize {
    let mut best_index = 0usize;
    let mut best_value = f64::NEG_INFINITY;
    for (index, &value) in values.iter().enumerate() {
        if value > best_value {
            best_value = value;
            best_index = index;
        }
    }
    best_index
}

#[derive(Clone, Debug)]
struct FittedModel {
    normalization: Normalization,
    weights: Vec<f64>,
    bias: Vec<f64>,
    classes: usize,
    feature_count: usize,
    lambda: f64,
    training_samples: usize,
    iterations: usize,
    converged: bool,
    objective: f64,
    gradient_norm: f64,
}

impl FittedModel {
    fn scores(&self, standardized: &[f64]) -> Vec<f64> {
        let mut scores = self.bias.clone();
        for (feature, &value) in standardized.iter().enumerate() {
            let base = feature * self.classes;
            for (class, score) in scores.iter_mut().enumerate() {
                *score += value * self.weights[base + class];
            }
        }
        scores
    }

    fn fingerprint(&self) -> u64 {
        fingerprint(&[
            self.normalization.mean.as_slice(),
            self.normalization.inverse_std.as_slice(),
            self.weights.as_slice(),
            self.bias.as_slice(),
        ])
    }

    fn summary(&self) -> FitSummary {
        FitSummary {
            lambda: self.lambda,
            training_samples: self.training_samples,
            iterations: self.iterations,
            converged: self.converged,
            gradient_norm: self.gradient_norm,
            objective: self.objective,
            fingerprint: self.fingerprint(),
        }
    }
}

/// Fits normalization and model parameters on `samples` only.
fn fit_model(
    samples: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    lambda: f64,
    max_iterations: usize,
) -> Result<FittedModel, LogregError> {
    let features = spec.feature_count;
    let classes = spec.labels.len();
    let normalization = Normalization::fit(samples, features);
    let mut inputs = vec![0.0_f64; samples.len() * features];
    for (row, sample) in inputs.chunks_exact_mut(features).zip(samples.iter()) {
        row.copy_from_slice(&normalization.standardize(sample.features));
    }
    let labels: Vec<usize> = samples.iter().map(|sample| sample.label).collect();
    let problem = Problem {
        inputs: &inputs,
        labels: &labels,
        samples: samples.len(),
        features,
        classes,
        lambda,
    };
    let optimum = minimize(&problem, max_iterations)?;
    if !optimum.converged {
        return Err(LogregError::new(format!(
            "L-BFGS did not converge for lambda {lambda:e}: {} iterations, gradient inf-norm {:e} (tolerance {GRADIENT_TOLERANCE:e})",
            optimum.iterations, optimum.gradient_norm
        )));
    }
    let (weights, bias) = optimum.parameters.split_at(features * classes);
    let bias_mean = bias.iter().sum::<f64>() / classes as f64;
    Ok(FittedModel {
        normalization,
        weights: weights.to_vec(),
        bias: bias.iter().map(|value| value - bias_mean).collect(),
        classes,
        feature_count: features,
        lambda,
        training_samples: samples.len(),
        iterations: optimum.iterations,
        converged: optimum.converged,
        objective: optimum.objective,
        gradient_norm: optimum.gradient_norm,
    })
}

fn evaluate_model(model: &FittedModel, samples: &[LabeledSample<'_>]) -> EvaluationReport {
    let classes = model.classes;
    let mut confusion = vec![vec![0usize; classes]; classes];
    let mut loss_sums = vec![0.0_f64; classes];
    let mut max_abs = 0.0_f64;
    let mut large = 0usize;
    let mut total = 0usize;
    for sample in samples {
        let standardized = model.normalization.standardize(sample.features);
        for value in &standardized {
            let magnitude = value.abs();
            max_abs = max_abs.max(magnitude);
            if magnitude > LARGE_STANDARDIZED_MAGNITUDE {
                large += 1;
            }
        }
        total += standardized.len();
        let scores = model.scores(&standardized);
        confusion[sample.label][first_argmax(&scores)] += 1;
        loss_sums[sample.label] += cross_entropy(&scores, sample.label);
    }
    EvaluationReport::from_counts(confusion, &loss_sums, max_abs, ratio(large, total))
}

fn validate_spec(spec: &Spec<'_>) -> Result<(), LogregError> {
    if spec.labels.len() < 2 {
        return Err(LogregError::new("at least two classes are required"));
    }
    if spec.feature_count == 0 {
        return Err(LogregError::new("feature count must be positive"));
    }
    if spec.lambdas.is_empty() {
        return Err(LogregError::new("the regularization grid is empty"));
    }
    if spec
        .lambdas
        .iter()
        .any(|lambda| !lambda.is_finite() || *lambda <= 0.0)
    {
        return Err(LogregError::new(
            "every regularization value must be finite and strictly positive",
        ));
    }
    Ok(())
}

fn validate_samples(
    samples: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    role: &str,
) -> Result<(), LogregError> {
    if samples.is_empty() {
        return Err(LogregError::new(format!("the {role} set is empty")));
    }
    for (index, sample) in samples.iter().enumerate() {
        let found = sample.features.len();
        let expected = spec.feature_count;
        if found != expected {
            return Err(LogregError::new(format!(
                "{role} sample {index} has {found} features; the contract requires {expected}"
            )));
        }
        if sample.features.iter().any(|value| !value.is_finite()) {
            return Err(LogregError::new(format!(
                "{role} sample {index} contains a non-finite feature"
            )));
        }
        if sample.label >= spec.labels.len() {
            return Err(LogregError::new(format!(
                "{role} sample {index} has an out-of-range class label"
            )));
        }
        if sample.session.is_empty() {
            return Err(LogregError::new(format!(
                "{role} sample {index} has no session identifier"
            )));
        }
    }
    Ok(())
}

fn session_names(samples: &[LabeledSample<'_>]) -> Vec<String> {
    let names: BTreeSet<&str> = samples.iter().map(|sample| sample.session).collect();
    names.into_iter().map(str::to_owned).collect()
}

/// Requires at least two training sessions and, in every session, enough samples of
/// every class that each leave-one-session-out fold covers all classes on both sides.
fn validate_training_sessions(
    training: &[LabeledSample<'_>],
    spec: &Spec<'_>,
) -> Result<Vec<String>, LogregError> {
    let sessions = session_names(training);
    if sessions.len() < 2 {
        let found = sessions.len();
        return Err(LogregError::new(format!(
            "leave-one-session-out cross-validation needs at least two training sessions; found {found}"
        )));
    }
    for session in &sessions {
        let mut counts = vec![0usize; spec.labels.len()];
        for sample in training
            .iter()
            .filter(|sample| sample.session == session.as_str())
        {
            counts[sample.label] += 1;
        }
        for (class, &count) in counts.iter().enumerate() {
            if count < MIN_SAMPLES_PER_CLASS_PER_SESSION {
                let label = spec.labels[class];
                return Err(LogregError::new(format!(
                    "training session {session} has {count} samples of class {class} ({label}); at least {MIN_SAMPLES_PER_CLASS_PER_SESSION} per class per session are required"
                )));
            }
        }
    }
    Ok(sessions)
}

fn ensure_disjoint_sessions(
    training: &[LabeledSample<'_>],
    validation: &[LabeledSample<'_>],
) -> Result<(), LogregError> {
    let training_sessions: BTreeSet<&str> = training.iter().map(|sample| sample.session).collect();
    if let Some(shared) = validation
        .iter()
        .map(|sample| sample.session)
        .find(|session| training_sessions.contains(*session))
    {
        return Err(LogregError::new(format!(
            "validation session {shared} is also a training session"
        )));
    }
    Ok(())
}

fn ensure_validation_covers_every_class(
    validation: &[LabeledSample<'_>],
    spec: &Spec<'_>,
) -> Result<(), LogregError> {
    let mut counts = vec![0usize; spec.labels.len()];
    for sample in validation {
        counts[sample.label] += 1;
    }
    if let Some(class) = counts.iter().position(|&count| count == 0) {
        let label = spec.labels[class];
        return Err(LogregError::new(format!(
            "the validation set has no sample of class {class} ({label}); macro metrics are undefined"
        )));
    }
    Ok(())
}

/// Leave-one-training-session-out cross-validation over the whole grid. Only training
/// samples are accepted, so validation or test data cannot influence this step.
pub fn cross_validate(
    training: &[LabeledSample<'_>],
    spec: &Spec<'_>,
) -> Result<CrossValidation, LogregError> {
    cross_validate_with_budget(training, spec, MAX_ITERATIONS)
}

fn cross_validate_with_budget(
    training: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    max_iterations: usize,
) -> Result<CrossValidation, LogregError> {
    validate_spec(spec)?;
    validate_samples(training, spec, "training")?;
    let sessions = validate_training_sessions(training, spec)?;
    let mut results = Vec::with_capacity(spec.lambdas.len());
    for &lambda in spec.lambdas {
        let mut folds = Vec::with_capacity(sessions.len());
        for held_out in &sessions {
            let fold_training: Vec<LabeledSample<'_>> = training
                .iter()
                .copied()
                .filter(|sample| sample.session != held_out.as_str())
                .collect();
            let held_out_samples: Vec<LabeledSample<'_>> = training
                .iter()
                .copied()
                .filter(|sample| sample.session == held_out.as_str())
                .collect();
            let model =
                fit_model(&fold_training, spec, lambda, max_iterations).map_err(|error| {
                    error.with_context(&format!(
                        "cross-validation fold (held-out session {held_out}, lambda {lambda:e}) failed"
                    ))
                })?;
            folds.push(FoldResult {
                held_out_session: held_out.clone(),
                training_sessions: sessions
                    .iter()
                    .filter(|session| *session != held_out)
                    .cloned()
                    .collect(),
                training_samples: fold_training.len(),
                held_out_samples: held_out_samples.len(),
                iterations: model.iterations,
                converged: model.converged,
                model_fingerprint: model.fingerprint(),
                report: evaluate_model(&model, &held_out_samples),
            });
        }
        results.push(LambdaResult::from_folds(lambda, folds));
    }
    Ok(CrossValidation { sessions, results })
}

/// Picks the lowest mean held-out macro cross-entropy; exact ties prefer larger `lambda`.
pub fn select_lambda(cross_validation: &CrossValidation) -> Result<Selection, LogregError> {
    if cross_validation.results.is_empty() {
        return Err(LogregError::new(
            "no cross-validation results to select from",
        ));
    }
    if cross_validation
        .results
        .iter()
        .any(|result| !result.mean_macro_cross_entropy.is_finite())
    {
        return Err(LogregError::new(
            "a cross-validation result is not finite; refusing to select",
        ));
    }
    let mut best = &cross_validation.results[0];
    for result in &cross_validation.results[1..] {
        let difference = result.mean_macro_cross_entropy - best.mean_macro_cross_entropy;
        let strictly_better = difference < -SELECTION_TIE_TOLERANCE;
        let tied_and_larger =
            difference.abs() <= SELECTION_TIE_TOLERANCE && result.lambda > best.lambda;
        if strictly_better || tied_and_larger {
            best = result;
        }
    }
    let smallest = cross_validation
        .results
        .iter()
        .map(|result| result.lambda)
        .fold(f64::INFINITY, f64::min);
    let largest = cross_validation
        .results
        .iter()
        .map(|result| result.lambda)
        .fold(f64::NEG_INFINITY, f64::max);
    Ok(Selection {
        lambda: best.lambda,
        mean_macro_cross_entropy: best.mean_macro_cross_entropy,
        on_grid_boundary: best.lambda <= smallest || best.lambda >= largest,
    })
}

/// A model fitted on all training samples. It is deliberately neither `Clone` nor
/// reusable: evaluating it on the validation split consumes it, so the validation split
/// can be scored exactly once per fit.
#[derive(Debug)]
pub struct FinalFit {
    model: FittedModel,
}

/// Re-fits the selected configuration on every training sample.
pub fn fit_final(
    training: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    lambda: f64,
) -> Result<FinalFit, LogregError> {
    fit_final_with_budget(training, spec, lambda, MAX_ITERATIONS)
}

fn fit_final_with_budget(
    training: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    lambda: f64,
    max_iterations: usize,
) -> Result<FinalFit, LogregError> {
    validate_spec(spec)?;
    validate_samples(training, spec, "training")?;
    if !lambda.is_finite() || lambda <= 0.0 {
        return Err(LogregError::new(
            "the regularization value must be finite and strictly positive",
        ));
    }
    Ok(FinalFit {
        model: fit_model(training, spec, lambda, max_iterations)
            .map_err(|error| error.with_context("final fit on all training samples failed"))?,
    })
}

impl FinalFit {
    pub fn summary(&self) -> FitSummary {
        self.model.summary()
    }

    /// Scores the validation split. Consumes the fit, so it cannot be scored twice.
    pub fn evaluate_validation_once(
        self,
        validation: &[LabeledSample<'_>],
    ) -> Result<(FitSummary, EvaluationReport), LogregError> {
        if validation.is_empty() {
            return Err(LogregError::new("the validation set is empty"));
        }
        for (index, sample) in validation.iter().enumerate() {
            if sample.features.len() != self.model.feature_count
                || sample.label >= self.model.classes
                || sample.features.iter().any(|value| !value.is_finite())
            {
                return Err(LogregError::new(format!(
                    "validation sample {index} does not match the trained feature contract"
                )));
            }
        }
        let mut counts = vec![0usize; self.model.classes];
        for sample in validation {
            counts[sample.label] += 1;
        }
        if let Some(class) = counts.iter().position(|&count| count == 0) {
            return Err(LogregError::new(format!(
                "the validation set has no sample of class {class}; macro metrics are undefined"
            )));
        }
        let report = evaluate_model(&self.model, validation);
        Ok((self.model.summary(), report))
    }
}

/// Runs the whole protocol. `training` and `validation` must come from different sessions.
pub fn run_diagnostic(
    training: &[LabeledSample<'_>],
    validation: &[LabeledSample<'_>],
    spec: &Spec<'_>,
) -> Result<DiagnosticReport, LogregError> {
    run_diagnostic_with_budget(training, validation, spec, MAX_ITERATIONS)
}

fn run_diagnostic_with_budget(
    training: &[LabeledSample<'_>],
    validation: &[LabeledSample<'_>],
    spec: &Spec<'_>,
    max_iterations: usize,
) -> Result<DiagnosticReport, LogregError> {
    validate_spec(spec)?;
    validate_samples(training, spec, "training")?;
    validate_samples(validation, spec, "validation")?;
    ensure_disjoint_sessions(training, validation)?;
    ensure_validation_covers_every_class(validation, spec)?;
    let cross_validation = cross_validate_with_budget(training, spec, max_iterations)?;
    let selection = select_lambda(&cross_validation)?;
    let final_fit = fit_final_with_budget(training, spec, selection.lambda, max_iterations)?;
    let (final_summary, validation_report) = final_fit.evaluate_validation_once(validation)?;
    Ok(DiagnosticReport {
        labels: spec
            .labels
            .iter()
            .map(|label| (*label).to_owned())
            .collect(),
        feature_count: spec.feature_count,
        grid: spec.lambdas.to_vec(),
        training_sessions: cross_validation.sessions.clone(),
        cross_validation,
        selection,
        final_fit: final_summary,
        validation_samples: validation.len(),
        validation: validation_report,
    })
}

fn join_numbers(values: &[f64]) -> String {
    values
        .iter()
        .map(|value| format!("{value:e}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Renders the report in the trainer's `KEY=value` log style.
pub fn format_report(report: &DiagnosticReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    let classes = report.labels.len();
    lines.push("LOGREG_DIAGNOSTIC=START".to_owned());
    lines.push(
        "LOGREG_SCOPE=TRAINING_EVALUATION_DIAGNOSTIC_ONLY (not exported, not a product inference path)"
            .to_owned(),
    );
    lines.push(format!("LOGREG_FEATURE_COUNT={}", report.feature_count));
    lines.push(format!("LOGREG_CLASSES={classes}"));
    lines.push(
        "LOGREG_OBJECTIVE=mean_softmax_cross_entropy + 0.5*lambda*sum(weights^2); bias not regularized"
            .to_owned(),
    );
    lines.push(format!(
        "LOGREG_OPTIMIZER=lbfgs history={HISTORY_LENGTH} armijo_backtracking max_iterations={MAX_ITERATIONS} gradient_inf_tolerance={GRADIENT_TOLERANCE:e} start=zero deterministic=true nonconvergence=fatal"
    ));
    lines.push(format!(
        "LOGREG_NORMALIZATION=refit_on_each_fit_from_its_own_training_rows population_std floor={STANDARD_DEVIATION_FLOOR:e} same_formula_as_mlp_but_f64_throughout (mlp rounds mean and inverse_std to f32)"
    ));
    lines.push(
        "LOGREG_BIAS_REPRESENTATION=sum_to_zero (softmax is invariant to a common bias shift; minimizer is unique only in this subspace)"
            .to_owned(),
    );
    lines.push(format!("LOGREG_LAMBDA_GRID={}", join_numbers(&report.grid)));
    lines.push(
        "LOGREG_SELECTION_RULE=minimum mean held-out macro cross-entropy over leave-one-training-session-out folds; ties prefer larger lambda; validation split not used"
            .to_owned(),
    );
    lines.push(format!(
        "LOGREG_TRAINING_SESSIONS={} ids={}",
        report.training_sessions.len(),
        report.training_sessions.join(",")
    ));
    if let Some(first) = report.cross_validation.results.first() {
        for (index, fold) in first.folds.iter().enumerate() {
            lines.push(format!(
                "LOGREG_CV_FOLD={} HELD_OUT_SESSION={} TRAINING_SESSIONS={} TRAINING_SAMPLES={} HELD_OUT_SAMPLES={}",
                index + 1,
                fold.held_out_session,
                fold.training_sessions.join(","),
                fold.training_samples,
                fold.held_out_samples
            ));
        }
    }
    for result in &report.cross_validation.results {
        for (index, fold) in result.folds.iter().enumerate() {
            lines.push(format!(
                "LOGREG_CV_RESULT lambda={:e} fold={} held_out_session={} accuracy={:.6} macro_accuracy={:.6} cross_entropy={:.6} macro_cross_entropy={:.6} iterations={} converged={}",
                result.lambda,
                index + 1,
                fold.held_out_session,
                fold.report.accuracy,
                fold.report.macro_accuracy,
                fold.report.cross_entropy,
                fold.report.macro_cross_entropy,
                fold.iterations,
                fold.converged
            ));
        }
        lines.push(format!(
            "LOGREG_CV_SUMMARY lambda={:e} mean_accuracy={:.6} mean_macro_accuracy={:.6} mean_macro_cross_entropy={:.6} all_folds_converged={}",
            result.lambda,
            result.mean_accuracy,
            result.mean_macro_accuracy,
            result.mean_macro_cross_entropy,
            result.folds.iter().all(|fold| fold.converged)
        ));
    }
    lines.push(format!(
        "LOGREG_SELECTED_LAMBDA={:e}",
        report.selection.lambda
    ));
    lines.push(format!(
        "LOGREG_SELECTED_MEAN_HELD_OUT_MACRO_CROSS_ENTROPY={:.6}",
        report.selection.mean_macro_cross_entropy
    ));
    lines.push(format!(
        "LOGREG_SELECTED_ON_GRID_BOUNDARY={}",
        report.selection.on_grid_boundary
    ));
    lines.push(format!(
        "LOGREG_FINAL_FIT training_samples={} iterations={} converged={} gradient_inf_norm={:.3e} objective={:.6} fingerprint={:016x}",
        report.final_fit.training_samples,
        report.final_fit.iterations,
        report.final_fit.converged,
        report.final_fit.gradient_norm,
        report.final_fit.objective,
        report.final_fit.fingerprint
    ));
    let validation = &report.validation;
    lines.push(format!(
        "LOGREG_VALIDATION_SAMPLES={}",
        report.validation_samples
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_ACCURACY={:.6}",
        validation.accuracy
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_MACRO_ACCURACY={:.6}",
        validation.macro_accuracy
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_MACRO_F1={:.6}",
        validation.macro_f1
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_CROSS_ENTROPY={:.6}",
        validation.cross_entropy
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_MACRO_CROSS_ENTROPY={:.6}",
        validation.macro_cross_entropy
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_MAX_ABS_STANDARDIZED_FEATURE={:.3}",
        validation.max_abs_standardized_feature
    ));
    lines.push(format!(
        "LOGREG_VALIDATION_FRACTION_ABS_STANDARDIZED_OVER_10={:.6}",
        validation.fraction_abs_standardized_over_10
    ));
    lines.push(format!("LOGREG_VALIDATION_PER_CLASS={PER_CLASS_HEADER}"));
    for (class, metrics) in validation.per_class.iter().enumerate() {
        lines.push(format!(
            "{}\t{}\t{}\t{:.6}\t{:.6}\t{:.6}",
            report.labels[class],
            metrics.support,
            metrics.predicted,
            metrics.recall,
            metrics.precision,
            metrics.f1
        ));
    }
    lines.push("LOGREG_VALIDATION_CONFUSION_MATRIX=rows_actual_columns_predicted".to_owned());
    lines.push(format!("ACTUAL\\PREDICTED\t{}", report.labels.join("\t")));
    for (class, row) in validation.confusion.iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|count| count.to_string()).collect();
        lines.push(format!("{}\t{}", report.labels[class], cells.join("\t")));
    }
    lines.push(
        "LOGREG_VALIDATION_SCORE_IS_NOT_HELD_OUT_TEST_PERFORMANCE=YES (the validation split was scored once, after selection on training sessions only; the held-out test split was not read)"
            .to_owned(),
    );
    lines.push(
        "LOGREG_COMPARISON_NOTE=no confidence interval or significance test is computed; comparing this model with another on the same validation examples requires paired per-sample outcomes"
            .to_owned(),
    );
    lines.push("LOGREG_MODEL_EXPORT=NONE".to_owned());
    lines.push("LOGREG_NPU_INFERENCE=NOT_RUN".to_owned());
    lines.push("LOGREG_MODEL_ACCEPTANCE=NOT_CLAIMED".to_owned());
    lines.push("LOGREG_DIAGNOSTIC=PASS".to_owned());
    lines.join("\n")
}

/// Prints [`format_report`] to standard output.
pub fn print_report(report: &DiagnosticReport) {
    println!("{}", format_report(report));
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LABELS: [&str; 4] = ["alpha", "bravo", "charlie", "delta"];
    static TEST_GRID: [f64; 3] = [1.0e-3, 1.0e-2, 1.0e-1];

    fn spec(classes: usize, features: usize) -> Spec<'static> {
        Spec {
            labels: &TEST_LABELS[..classes],
            feature_count: features,
            lambdas: &TEST_GRID,
        }
    }

    struct OwnedSample {
        features: Vec<f32>,
        label: usize,
        session: String,
    }

    fn borrow(owned: &[OwnedSample]) -> Vec<LabeledSample<'_>> {
        owned
            .iter()
            .map(|sample| LabeledSample {
                features: sample.features.as_slice(),
                label: sample.label,
                session: sample.session.as_str(),
            })
            .collect()
    }

    /// Small deterministic generator so the tests need no dependency and no seed file.
    struct TestRng(u64);

    impl TestRng {
        fn new(seed: u64) -> Self {
            Self(seed)
        }

        fn unit(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Each class is a bump of height `separation` on its own coordinate plus uniform noise.
    fn synthetic(
        rng: &mut TestRng,
        sessions: &[&str],
        per_class: usize,
        classes: usize,
        features: usize,
        separation: f64,
        noise: f64,
    ) -> Vec<OwnedSample> {
        let mut samples = Vec::new();
        for session in sessions {
            for class in 0..classes {
                for _ in 0..per_class {
                    let mut values = vec![0.0_f32; features];
                    for value in &mut values {
                        *value = ((rng.unit() - 0.5) * 2.0 * noise) as f32;
                    }
                    values[class] += separation as f32;
                    samples.push(OwnedSample {
                        features: values,
                        label: class,
                        session: (*session).to_owned(),
                    });
                }
            }
        }
        samples
    }

    #[test]
    fn separable_multiclass_data_is_classified_perfectly() {
        let mut rng = TestRng::new(7);
        let training = synthetic(&mut rng, &["a", "b"], 8, 4, 8, 4.0, 0.5);
        let validation = synthetic(&mut rng, &["v"], 8, 4, 8, 4.0, 0.5);
        let report = run_diagnostic(&borrow(&training), &borrow(&validation), &spec(4, 8)).unwrap();
        assert_eq!(report.validation_samples, 32);
        assert!((report.validation.accuracy - 1.0).abs() < 1.0e-12);
        assert!((report.validation.macro_accuracy - 1.0).abs() < 1.0e-12);
        assert!((report.validation.macro_f1 - 1.0).abs() < 1.0e-12);
        assert!(report.validation.cross_entropy < 0.5);
        assert!(report.final_fit.converged);
        for (class, row) in report.validation.confusion.iter().enumerate() {
            assert_eq!(row[class], 8);
        }
    }

    #[test]
    fn analytic_gradient_matches_central_finite_differences() {
        let mut rng = TestRng::new(11);
        let (samples, features, classes) = (7usize, 5usize, 3usize);
        let inputs: Vec<f64> = (0..samples * features)
            .map(|_| rng.unit() * 2.0 - 1.0)
            .collect();
        let labels: Vec<usize> = (0..samples).map(|index| index % classes).collect();
        let problem = Problem {
            inputs: &inputs,
            labels: &labels,
            samples,
            features,
            classes,
            lambda: 0.37,
        };
        let parameters: Vec<f64> = (0..problem.parameter_count())
            .map(|_| (rng.unit() - 0.5) * 0.6)
            .collect();
        let mut gradient = vec![0.0_f64; parameters.len()];
        let value = problem.objective(&parameters, &mut gradient);
        assert!(value.is_finite());
        let mut scratch = vec![0.0_f64; parameters.len()];
        for (index, &analytic) in gradient.iter().enumerate() {
            let mut plus = parameters.clone();
            plus[index] += 1.0e-6;
            let mut minus = parameters.clone();
            minus[index] -= 1.0e-6;
            let numeric = (problem.objective(&plus, &mut scratch)
                - problem.objective(&minus, &mut scratch))
                / 2.0e-6;
            assert!(
                (numeric - analytic).abs() <= 1.0e-6 * analytic.abs().max(1.0),
                "parameter {index}: numeric {numeric} analytic {analytic}"
            );
        }
    }

    #[test]
    fn objective_loss_agrees_with_the_evaluation_cross_entropy() {
        let inputs = [0.5_f64, -1.0, 2.0, 0.25];
        let labels = [2usize, 0];
        let problem = Problem {
            inputs: &inputs,
            labels: &labels,
            samples: 2,
            features: 2,
            classes: 3,
            lambda: 0.0,
        };
        let parameters = [0.3_f64, -0.2, 0.1, 0.5, 0.4, -0.6, 0.05, -0.05, 0.0];
        let mut gradient = [0.0_f64; 9];
        let value = problem.objective(&parameters, &mut gradient);
        let mut expected = 0.0_f64;
        for sample in 0..2 {
            let row = &inputs[sample * 2..sample * 2 + 2];
            let mut scores = parameters[6..9].to_vec();
            for (feature, &input) in row.iter().enumerate() {
                for (class, score) in scores.iter_mut().enumerate() {
                    *score += input * parameters[feature * 3 + class];
                }
            }
            expected += cross_entropy(&scores, labels[sample]);
        }
        assert!((value - expected / 2.0).abs() < 1.0e-12);
    }

    #[test]
    fn stronger_regularization_shrinks_weights_and_never_penalizes_the_bias() {
        let mut rng = TestRng::new(5);
        let mut owned = Vec::new();
        for (label, count, shift) in [(0usize, 30usize, 1.0_f32), (1, 10, -1.0)] {
            for _ in 0..count {
                let features: Vec<f32> = (0..6)
                    .map(|_| ((rng.unit() - 0.5) * 2.0) as f32 + shift)
                    .collect();
                owned.push(OwnedSample {
                    features,
                    label,
                    session: "s".to_owned(),
                });
            }
        }
        let samples = borrow(&owned);
        let spec = spec(2, 6);
        let mut previous_norm = f64::INFINITY;
        let mut bias_gap = 0.0_f64;
        // The sweep stops at 1e3 on purpose: for much larger lambda (about 1e5 and above)
        // the objective changes by less than one unit in its last place near the 1e-6
        // gradient tolerance, so a fit can stall just above it. The production grid stops
        // at 100; the tolerance is never relaxed to accommodate extreme values.
        for lambda in [1.0e-3, 1.0e-1, 1.0e1, 1.0e3] {
            let model = fit_model(&samples, &spec, lambda, MAX_ITERATIONS).unwrap();
            assert!(model.converged, "lambda {lambda} did not converge");
            assert!(model.bias.iter().sum::<f64>().abs() < 1.0e-12);
            let norm = model
                .weights
                .iter()
                .map(|weight| weight * weight)
                .sum::<f64>()
                .sqrt();
            assert!(
                norm < previous_norm,
                "lambda {lambda}: {norm} >= {previous_norm}"
            );
            previous_norm = norm;
            bias_gap = model.bias[0] - model.bias[1];
        }
        // With the weights driven close to 0 the unpenalized bias must reproduce the 30:10
        // class prior, i.e. a log-odds gap of ln 3.
        assert!(previous_norm < 1.0e-2, "weight norm {previous_norm}");
        assert!(
            (bias_gap - 3.0_f64.ln()).abs() < 1.0e-3,
            "bias gap {bias_gap}"
        );
    }

    #[test]
    fn the_common_bias_shift_is_the_only_flat_direction_and_fits_are_canonical() {
        let inputs = [0.5_f64, -1.0, 2.0, 0.25];
        let labels = [2usize, 0];
        let problem = Problem {
            inputs: &inputs,
            labels: &labels,
            samples: 2,
            features: 2,
            classes: 3,
            lambda: 0.37,
        };
        let parameters = [0.3_f64, -0.2, 0.1, 0.5, 0.4, -0.6, 0.05, -0.05, 0.0];
        let mut shifted = parameters;
        for bias in &mut shifted[6..] {
            *bias += 7.5;
        }
        let mut gradient = [0.0_f64; 9];
        let mut shifted_gradient = [0.0_f64; 9];
        let value = problem.objective(&parameters, &mut gradient);
        let shifted_value = problem.objective(&shifted, &mut shifted_gradient);
        // Adding one constant to every bias changes neither the loss nor the gradient ...
        assert!((value - shifted_value).abs() < 1.0e-12);
        for (plain, moved) in gradient.iter().zip(shifted_gradient.iter()) {
            assert!((plain - moved).abs() < 1.0e-12);
        }
        // ... so the bias gradient has no component along that direction.
        assert!(gradient[6..].iter().sum::<f64>().abs() < 1.0e-15);

        // A fitted model is reported in the canonical sum-zero representation.
        let mut rng = TestRng::new(13);
        let owned = synthetic(&mut rng, &["s"], 10, 3, 6, 2.0, 1.0);
        let model = fit_model(&borrow(&owned), &spec(3, 6), 1.0e-2, MAX_ITERATIONS).unwrap();
        assert!(model.bias.iter().sum::<f64>().abs() < 1.0e-12);
    }

    #[test]
    fn a_fit_that_does_not_converge_is_an_error_and_is_never_selected() {
        let mut rng = TestRng::new(17);
        let training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        let validation = synthetic(&mut rng, &["v"], 6, 3, 6, 2.0, 1.0);

        let single = fit_model(&borrow(&training), &spec(3, 6), 1.0e-2, 1).unwrap_err();
        assert!(single.to_string().contains("did not converge"), "{single}");

        // A fold that cannot converge aborts the whole cross-validation: no table is
        // produced, so there is nothing to select a lambda from.
        let folds = cross_validate_with_budget(&borrow(&training), &spec(3, 6), 1).unwrap_err();
        let message = folds.to_string();
        assert!(message.contains("held-out session a"), "{message}");
        assert!(message.contains("did not converge"), "{message}");

        let whole =
            run_diagnostic_with_budget(&borrow(&training), &borrow(&validation), &spec(3, 6), 1)
                .unwrap_err();
        assert!(whole.to_string().contains("did not converge"), "{whole}");

        let last = fit_final_with_budget(&borrow(&training), &spec(3, 6), 0.1, 1).unwrap_err();
        let message = last.to_string();
        assert!(message.contains("final fit"), "{message}");
        assert!(message.contains("did not converge"), "{message}");
    }

    #[test]
    fn objective_is_exact_and_finite_for_extreme_scores() {
        let inputs = [1.0_f64];
        let labels = [1usize];
        let problem = Problem {
            inputs: &inputs,
            labels: &labels,
            samples: 1,
            features: 1,
            classes: 2,
            lambda: 0.0,
        };
        let parameters = [1000.0_f64, -1000.0, 0.0, 0.0];
        let mut gradient = [0.0_f64; 4];
        let value = problem.objective(&parameters, &mut gradient);
        assert!((value - 2000.0).abs() < 1.0e-9, "loss {value}");
        assert!((gradient[0] - 1.0).abs() < 1.0e-12);
        assert!((gradient[1] + 1.0).abs() < 1.0e-12);
        assert!((gradient[2] - 1.0).abs() < 1.0e-12);
        assert!((gradient[3] + 1.0).abs() < 1.0e-12);
    }

    #[test]
    fn badly_scaled_and_constant_features_leave_the_fit_finite() {
        let mut rng = TestRng::new(2);
        let mut owned = synthetic(&mut rng, &["a", "b"], 8, 4, 8, 0.5, 0.3);
        for sample in &mut owned {
            for value in &mut sample.features {
                *value *= 1.0e6;
            }
            sample.features[0] = 7.0;
        }
        let model = fit_model(&borrow(&owned), &spec(4, 8), 1.0e-2, MAX_ITERATIONS).unwrap();
        assert!(model.converged);
        assert!(model
            .weights
            .iter()
            .chain(model.bias.iter())
            .all(|value| value.is_finite()));
        assert!((model.normalization.inverse_std[0] - 1.0e4).abs() < 1.0e-6);

        // A validation session that drifts on the constant feature standardizes to 1e4
        // sigma; the report must stay finite and expose the magnitude.
        for sample in &mut owned {
            sample.features[0] = 8.0;
        }
        let report = evaluate_model(&model, &borrow(&owned));
        assert!(report.cross_entropy.is_finite());
        assert!(report.max_abs_standardized_feature >= 9.0e3);
        assert!(report.fraction_abs_standardized_over_10 > 0.0);
    }

    #[test]
    fn normalization_uses_population_deviation_with_a_floor_from_its_own_rows() {
        let rows = [vec![1.0_f32, 5.0], vec![3.0, 5.0]];
        let samples: Vec<LabeledSample<'_>> = rows
            .iter()
            .map(|features| LabeledSample {
                features: features.as_slice(),
                label: 0,
                session: "s",
            })
            .collect();
        let normalization = Normalization::fit(&samples, 2);
        assert_eq!(normalization.mean, vec![2.0, 5.0]);
        assert!((normalization.inverse_std[0] - 1.0).abs() < 1.0e-12);
        assert!((normalization.inverse_std[1] - 1.0e4).abs() < 1.0e-6);
        let standardized = normalization.standardize(&[3.0, 6.0]);
        assert!((standardized[0] - 1.0).abs() < 1.0e-12);
        assert!((standardized[1] - 1.0e4).abs() < 1.0e-6);
    }

    #[test]
    fn a_single_training_session_is_rejected() {
        let mut rng = TestRng::new(3);
        let training = synthetic(&mut rng, &["only"], 8, 3, 6, 2.0, 1.0);
        let error = cross_validate(&borrow(&training), &spec(3, 6)).unwrap_err();
        assert!(
            error.to_string().contains("at least two training sessions"),
            "{error}"
        );
    }

    #[test]
    fn a_class_missing_from_one_training_session_is_rejected() {
        let mut rng = TestRng::new(4);
        let mut training = synthetic(&mut rng, &["a", "b"], 8, 3, 6, 2.0, 1.0);
        training.retain(|sample| !(sample.session == "b" && sample.label == 2));
        let error = cross_validate(&borrow(&training), &spec(3, 6)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("training session b has 0 samples of class 2"),
            "{error}"
        );
    }

    #[test]
    fn a_validation_session_that_is_also_a_training_session_is_rejected() {
        let mut rng = TestRng::new(6);
        let training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        let validation = synthetic(&mut rng, &["a"], 6, 3, 6, 2.0, 1.0);
        let error =
            run_diagnostic(&borrow(&training), &borrow(&validation), &spec(3, 6)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("validation session a is also a training session"),
            "{error}"
        );
    }

    #[test]
    fn malformed_samples_are_rejected_with_a_clear_message() {
        let mut rng = TestRng::new(8);
        let mut training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        let wrong_width = cross_validate(&borrow(&training), &spec(3, 7)).unwrap_err();
        assert!(
            wrong_width.to_string().contains("the contract requires 7"),
            "{wrong_width}"
        );
        training[0].features[2] = f32::NAN;
        let non_finite = cross_validate(&borrow(&training), &spec(3, 6)).unwrap_err();
        assert!(
            non_finite.to_string().contains("non-finite"),
            "{non_finite}"
        );
        let validation = synthetic(&mut rng, &["v"], 6, 2, 6, 2.0, 1.0);
        training[0].features[2] = 0.0;
        let missing_class =
            run_diagnostic(&borrow(&training), &borrow(&validation), &spec(3, 6)).unwrap_err();
        assert!(
            missing_class.to_string().contains("no sample of class 2"),
            "{missing_class}"
        );
    }

    #[test]
    fn cross_validation_holds_out_each_training_session_exactly_once() {
        let mut rng = TestRng::new(9);
        let training = synthetic(&mut rng, &["alpha", "beta"], 6, 3, 6, 2.0, 1.0);
        let cv = cross_validate(&borrow(&training), &spec(3, 6)).unwrap();
        assert_eq!(cv.sessions, vec!["alpha".to_owned(), "beta".to_owned()]);
        assert_eq!(cv.results.len(), TEST_GRID.len());
        for (result, &lambda) in cv.results.iter().zip(TEST_GRID.iter()) {
            assert_eq!(result.lambda, lambda);
            assert_eq!(result.folds.len(), 2);
            assert_eq!(result.folds[0].held_out_session, "alpha");
            assert_eq!(result.folds[0].training_sessions, vec!["beta".to_owned()]);
            assert_eq!(result.folds[1].held_out_session, "beta");
            assert_eq!(result.folds[1].training_sessions, vec!["alpha".to_owned()]);
            for fold in &result.folds {
                assert_eq!(fold.training_samples, 18);
                assert_eq!(fold.held_out_samples, 18);
                assert_eq!(fold.report.samples, 18);
            }
        }
    }

    #[test]
    fn validation_data_cannot_influence_selection_or_the_final_fit() {
        let mut rng = TestRng::new(21);
        let training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        let clean = synthetic(&mut rng, &["v"], 6, 3, 6, 2.0, 1.0);
        let poisoned: Vec<OwnedSample> = clean
            .iter()
            .map(|sample| OwnedSample {
                features: sample.features.iter().map(|value| value * 1.0e6).collect(),
                label: (sample.label + 1) % 3,
                session: sample.session.clone(),
            })
            .collect();
        let first = run_diagnostic(&borrow(&training), &borrow(&clean), &spec(3, 6)).unwrap();
        let second = run_diagnostic(&borrow(&training), &borrow(&poisoned), &spec(3, 6)).unwrap();
        assert_eq!(first.cross_validation, second.cross_validation);
        assert_eq!(first.selection, second.selection);
        assert_eq!(first.final_fit, second.final_fit);
        assert_ne!(first.validation, second.validation);
    }

    #[test]
    fn a_held_out_session_never_enters_the_model_trained_without_it() {
        let mut rng = TestRng::new(31);
        let base = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        // Per-sample noise on session "b" only. (A constant shift would be absorbed by
        // the per-fit normalization and prove nothing.)
        let changed: Vec<OwnedSample> = base
            .iter()
            .map(|sample| OwnedSample {
                features: sample
                    .features
                    .iter()
                    .map(|value| {
                        if sample.session == "b" {
                            value + ((rng.unit() - 0.5) * 4.0) as f32
                        } else {
                            *value
                        }
                    })
                    .collect(),
                label: sample.label,
                session: sample.session.clone(),
            })
            .collect();
        let before = cross_validate(&borrow(&base), &spec(3, 6)).unwrap();
        let after = cross_validate(&borrow(&changed), &spec(3, 6)).unwrap();
        for (old, new) in before.results.iter().zip(after.results.iter()) {
            // folds[0] holds out "a" and trains on "b"; folds[1] holds out "b" and trains on "a".
            assert_ne!(
                old.folds[0].model_fingerprint,
                new.folds[0].model_fingerprint
            );
            assert_eq!(
                old.folds[1].model_fingerprint,
                new.folds[1].model_fingerprint
            );
        }
    }

    #[test]
    fn the_diagnostic_is_deterministic() {
        let mut rng = TestRng::new(41);
        let training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 1.0, 1.0);
        let validation = synthetic(&mut rng, &["v"], 6, 3, 6, 1.0, 1.0);
        let first = run_diagnostic(&borrow(&training), &borrow(&validation), &spec(3, 6)).unwrap();
        let second = run_diagnostic(&borrow(&training), &borrow(&validation), &spec(3, 6)).unwrap();
        assert_eq!(first, second);
        assert_eq!(format_report(&first), format_report(&second));
    }

    #[test]
    fn metrics_match_hand_computed_confusion_matrices() {
        let report =
            EvaluationReport::from_counts(vec![vec![2, 1], vec![0, 3]], &[1.5, 0.6], 0.0, 0.0);
        assert_eq!(report.samples, 6);
        assert!((report.accuracy - 5.0 / 6.0).abs() < 1.0e-12);
        assert!((report.per_class[0].recall - 2.0 / 3.0).abs() < 1.0e-12);
        assert!((report.per_class[1].recall - 1.0).abs() < 1.0e-12);
        assert!((report.per_class[0].precision - 1.0).abs() < 1.0e-12);
        assert!((report.per_class[1].precision - 0.75).abs() < 1.0e-12);
        assert!((report.per_class[0].f1 - 0.8).abs() < 1.0e-12);
        assert!((report.per_class[1].f1 - 6.0 / 7.0).abs() < 1.0e-12);
        assert!((report.macro_accuracy - 5.0 / 6.0).abs() < 1.0e-12);
        assert!((report.macro_f1 - (0.8 + 6.0 / 7.0) / 2.0).abs() < 1.0e-12);
        assert!((report.cross_entropy - 0.35).abs() < 1.0e-12);

        // Unequal supports separate the micro and macro averages.
        let skewed =
            EvaluationReport::from_counts(vec![vec![1, 0], vec![1, 3]], &[0.2, 2.0], 0.0, 0.0);
        assert!((skewed.accuracy - 0.8).abs() < 1.0e-12);
        assert!((skewed.macro_accuracy - 0.875).abs() < 1.0e-12);
        assert!((skewed.cross_entropy - 0.44).abs() < 1.0e-12);
        assert!((skewed.macro_cross_entropy - 0.35).abs() < 1.0e-12);
    }

    fn lambda_result(lambda: f64, macro_cross_entropy: f64) -> LambdaResult {
        LambdaResult {
            lambda,
            folds: Vec::new(),
            mean_accuracy: 0.0,
            mean_macro_accuracy: 0.0,
            mean_macro_cross_entropy: macro_cross_entropy,
        }
    }

    #[test]
    fn selection_prefers_the_lowest_cross_entropy_then_the_larger_lambda() {
        let interior = CrossValidation {
            sessions: Vec::new(),
            results: vec![
                lambda_result(0.1, 1.0),
                lambda_result(1.0, 0.5),
                lambda_result(10.0, 0.9),
            ],
        };
        let chosen = select_lambda(&interior).unwrap();
        assert_eq!(chosen.lambda, 1.0);
        assert!(!chosen.on_grid_boundary);

        let tied = CrossValidation {
            sessions: Vec::new(),
            results: vec![
                lambda_result(0.1, 1.0),
                lambda_result(1.0, 0.9),
                lambda_result(10.0, 0.9),
            ],
        };
        let chosen = select_lambda(&tied).unwrap();
        assert_eq!(chosen.lambda, 10.0);
        assert!(chosen.on_grid_boundary);

        let broken = CrossValidation {
            sessions: Vec::new(),
            results: vec![lambda_result(1.0, f64::NAN)],
        };
        assert!(select_lambda(&broken).is_err());
    }

    #[test]
    fn the_grid_is_positive_and_strictly_increasing() {
        assert!(REGULARIZATION_GRID.iter().all(|lambda| *lambda > 0.0));
        assert!(REGULARIZATION_GRID.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn the_final_fit_rejects_validation_samples_that_break_the_feature_contract() {
        let mut rng = TestRng::new(51);
        let training = synthetic(&mut rng, &["a", "b"], 6, 3, 6, 2.0, 1.0);
        let wrong_width = synthetic(&mut rng, &["v"], 6, 3, 5, 2.0, 1.0);
        let fit = fit_final(&borrow(&training), &spec(3, 6), 0.1).unwrap();
        assert!(fit.summary().converged);
        let error = fit
            .evaluate_validation_once(&borrow(&wrong_width))
            .unwrap_err();
        assert!(
            error.to_string().contains("trained feature contract"),
            "{error}"
        );
    }
}
