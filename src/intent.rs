//! The intent classifier: a small BERT-style model that names the action a
//! request asks for. It runs on the CPU, inside this process, with no server.

use std::collections::HashMap;
use std::path::Path;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

/// The longest request the model reads, in tokens.
const MOST: usize = 64;

pub struct Intent {
    session: Session,
    _environment: Environment,
    vocabulary: HashMap<String, i64>,
    labels: Vec<String>,
    /// Below this certainty the request does nothing.
    cut: f32,
}

/// BERT's uncased tokenizer: words and punctuation, then the longest known
/// pieces of each word.
fn encode(text: &str, vocabulary: &HashMap<String, i64>) -> Vec<i64> {
    let id = |token: &str| vocabulary.get(token).copied();
    let unknown = id("[UNK]").unwrap_or(0);
    let mut spaced = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_punctuation() {
            spaced.extend([' ', c, ' ']);
        } else {
            spaced.push(c);
        }
    }
    let mut ids = vec![id("[CLS]").unwrap_or(0)];
    for word in spaced.split_whitespace() {
        let ends: Vec<usize> = word
            .char_indices()
            .map(|(at, c)| at + c.len_utf8())
            .collect();
        let mut pieces = Vec::new();
        let mut start = 0;
        while start < word.len() {
            let found = ends
                .iter()
                .rev()
                .filter(|&&end| end > start)
                .find_map(|&end| {
                    let mark = if start > 0 { "##" } else { "" };
                    id(&format!("{mark}{}", &word[start..end])).map(|i| (i, end))
                });
            let Some((piece, end)) = found else {
                pieces = vec![unknown];
                break;
            };
            pieces.push(piece);
            start = end;
        }
        ids.extend(pieces);
    }
    ids.truncate(MOST - 1);
    ids.push(id("[SEP]").unwrap_or(0));
    ids
}

/// The most likely label and how sure the model is of it, from its raw scores.
fn best(scores: &[f32]) -> (usize, f32) {
    let top = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let total: f32 = scores.iter().map(|s| (s - top).exp()).sum();
    let index = scores.iter().position(|s| *s == top).unwrap_or(0);
    (index, 1.0 / total)
}

impl Intent {
    /// Reads `intent/` in ZERO's data folder, made by `training/zero_intent.ipynb`.
    pub fn load(data: &Path) -> Result<Self, String> {
        let folder = data.join("intent");
        let read = |name: &str| {
            let path = folder.join(name);
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let settings: serde_json::Value =
            serde_json::from_str(&read("intent.json")?).map_err(|e| format!("intent.json: {e}"))?;
        let labels: Vec<String> = settings["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        let cut = settings["cut"].as_f64().ok_or("intent.json has no cut")? as f32;
        let vocabulary = read("vocab.txt")?
            .lines()
            .zip(0..)
            .map(|(token, id)| (token.to_owned(), id))
            .collect();
        let library = data.join("lib/libonnxruntime.so");
        let environment = ort::init_from(&library)
            .map_err(|e| format!("{}: {e}", library.display()))?
            .build()
            .map_err(|e| e.to_string())?;
        let session = Session::builder(&environment)
            .and_then(|mut b| b.commit_from_file(folder.join("intent.onnx")))
            .map_err(|e| format!("intent.onnx: {e}"))?;
        Ok(Self {
            session,
            _environment: environment,
            vocabulary,
            labels,
            cut,
        })
    }

    /// The action the request asks for. Below `ASK` it is "none"; between
    /// there and the model's cut-off it is a guess to be confirmed.
    pub fn label(&mut self, text: &str) -> Result<Guess, String> {
        let failed = |e: ort::Error| format!("intent model: {e}");
        let ids = encode(text, &self.vocabulary);
        let length = ids.len();
        let outputs = self
            .session
            .run(ort::inputs![
                "input_ids" => Tensor::from_array(([1, length], ids)).map_err(failed)?,
                "attention_mask" => Tensor::from_array(([1, length], vec![1_i64; length]))
                    .map_err(failed)?,
            ])
            .map_err(failed)?;
        let (_, scores) = outputs["logits"]
            .try_extract_tensor::<f32>()
            .map_err(failed)?;
        if scores.len() != self.labels.len() {
            return Err("intent model and intent.json do not match".into());
        }
        let (index, certainty) = best(scores);
        Ok(weigh(&self.labels[index], certainty, self.cut))
    }
}

/// A guess less certain than this is not even offered.
const ASK: f32 = 0.5;

#[derive(Debug, PartialEq, Eq)]
pub struct Guess {
    pub label: String,
    pub sure: bool,
}

impl Guess {
    pub fn none() -> Self {
        Self {
            label: "none".into(),
            sure: true,
        }
    }
}

fn weigh(label: &str, certainty: f32, cut: f32) -> Guess {
    if certainty < ASK.min(cut) {
        return Guess::none();
    }
    Guess {
        label: label.to_owned(),
        sure: certainty >= cut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_split_like_bert_splits_them() {
        let tokens = ["[UNK]", "[CLS]", "[SEP]", "un", "##mute", "it", ",", "now"];
        let vocabulary = tokens
            .iter()
            .zip(0..)
            .map(|(t, i)| ((*t).to_owned(), i))
            .collect();
        assert_eq!(
            encode("Unmute it, now zzz", &vocabulary),
            [1, 3, 4, 5, 6, 7, 0, 2]
        );
    }

    #[test]
    fn certainty_comes_from_the_scores() {
        let (index, certainty) = best(&[0.0, 2.0, 0.0]);
        assert_eq!(index, 1);
        assert!((certainty - 0.787).abs() < 0.001);
    }

    #[test]
    fn a_weaker_guess_is_only_offered() {
        assert_eq!(weigh("lock", 0.4, 0.8), Guess::none());
        assert!(!weigh("lock", 0.6, 0.8).sure);
        assert!(weigh("lock", 0.9, 0.8).sure);
    }
}
