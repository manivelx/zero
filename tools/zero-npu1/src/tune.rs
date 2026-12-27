//! Chooses a recipe and confidence threshold by cross-validation on training
//! clips. Validation clips are only scored afterwards, and nothing is written.

use zero_audio_features::FeatureTensor;

use crate::model;
use crate::recipe::{Recipe, RECIPES};

pub const FOLDS: usize = 5;
const DECAYS: [f64; 2] = [0.05, 0.5];
const PRECISION: f64 = 0.9;

/// One training clip: its class and the log-mel of it and its augmented copies.
pub struct Example {
    pub label: usize,
    pub copies: Vec<FeatureTensor>,
}

#[derive(Debug, Clone, Copy)]
pub struct Choice {
    pub recipe: &'static str,
    pub decay: f64,
    pub threshold: f64,
    /// False when no threshold reached the target precision.
    pub reliable: bool,
    pub correct: usize,
}

/// Feature rows for training, including the augmented copies.
pub fn rows(recipe: Recipe, examples: &[&Example]) -> Result<Vec<(Vec<f32>, usize)>, String> {
    let mut rows = Vec::new();
    for example in examples {
        for copy in &example.copies {
            rows.push((recipe.apply(copy)?, example.label));
        }
    }
    Ok(rows)
}

/// Fold number per example, spreading each class evenly.
fn folds(labels: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut seen = std::collections::BTreeMap::new();
    labels
        .map(|label| {
            let count = seen.entry(label).or_insert(0_usize);
            *count += 1;
            (*count - 1) % FOLDS
        })
        .collect()
}

/// Lowest threshold at which answered commands are right often enough.
/// `outcomes` holds (predicted, actual, confidence).
pub fn threshold(outcomes: &[(usize, usize, f64)], unknown: Option<usize>) -> (f64, bool) {
    for step in 50..100 {
        let t = f64::from(step) / 100.0;
        let acted: Vec<bool> = outcomes
            .iter()
            .filter(|(p, _, c)| *c >= t && Some(*p) != unknown)
            .map(|(p, a, _)| p == a)
            .collect();
        let right = acted.iter().filter(|ok| **ok).count();
        if acted.len() >= 5 && right as f64 >= PRECISION * acted.len() as f64 {
            return (t, true);
        }
    }
    (0.99, false)
}

fn evaluate(
    recipe: Recipe,
    decay: f64,
    examples: &[Example],
    classes: usize,
    unknown: Option<usize>,
) -> Result<Choice, String> {
    let fold_of = folds(examples.iter().map(|e| e.label));
    let mut outcomes = Vec::new();
    for fold in 0..FOLDS {
        let (held, kept): (Vec<_>, Vec<_>) = examples
            .iter()
            .zip(&fold_of)
            .partition(|(_, f)| **f == fold);
        let kept: Vec<&Example> = kept.into_iter().map(|(e, _)| e).collect();
        if held.is_empty() || kept.is_empty() {
            continue;
        }
        let weights = model::weight_bytes(&model::train(&rows(recipe, &kept)?, classes, decay));
        for (example, _) in held {
            let input = model::input_bytes(&recipe.apply(&example.copies[0])?);
            let (class, p) = model::pick(&model::reference(&input, &weights, classes));
            outcomes.push((class, example.label, p));
        }
    }
    let (threshold, reliable) = threshold(&outcomes, unknown);
    Ok(Choice {
        recipe: recipe.name,
        decay,
        threshold,
        reliable,
        correct: outcomes.iter().filter(|(p, a, _)| p == a).count(),
    })
}

/// Tries every recipe in parallel and returns the most accurate one.
pub fn search(
    examples: &[Example],
    classes: usize,
    unknown: Option<usize>,
) -> Result<Choice, String> {
    let results: Vec<Result<Choice, String>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = RECIPES
            .into_iter()
            .map(|recipe| {
                scope.spawn(move || {
                    let mut best: Option<Choice> = None;
                    for decay in DECAYS {
                        let next = evaluate(recipe, decay, examples, classes, unknown)?;
                        if best.is_none_or(|b| next.correct > b.correct) {
                            best = Some(next);
                        }
                    }
                    best.ok_or_else(|| "no result".to_owned())
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap_or_else(|_| Err("tuning failed".into())))
            .collect()
    });
    let mut best: Option<Choice> = None;
    for result in results {
        let next = result?;
        println!(
            "  {:<16} {}/{} correct",
            next.recipe,
            next.correct,
            examples.len()
        );
        if best.is_none_or(|b| next.correct > b.correct) {
            best = Some(next);
        }
    }
    best.ok_or_else(|| "no recipes".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_balance_classes_and_threshold_is_strict() {
        let f = folds([0, 0, 1, 0, 1].into_iter());
        assert_eq!(f, [0, 1, 0, 2, 1]);
        let good = vec![(1, 1, 0.95); 6];
        assert_eq!(threshold(&good, Some(0)), (0.5, true));
        let bad = vec![(1, 2, 0.95); 6];
        assert_eq!(threshold(&bad, Some(0)), (0.99, false));
    }
}
