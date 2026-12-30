//! Speech to text: Parakeet TDT 0.6B v2. The encoder runs on the NPU; audio
//! features, the first downsampling step and the decoder run on the CPU.
//!
//! It is its own process, so a stuck NPU cannot freeze the daemon. Protocol:
//! prints `ready`, then answers each request (u32 sample count, then 16 kHz
//! f32 samples) with one line, `ok<TAB>text` or `err<TAB>reason`.

use std::io::{Read, Write};
use std::path::Path;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::npu::{Npu, MAX_FRAMES, WIDTH};

pub const SAMPLE_RATE: usize = 16_000;
/// Longest piece given to the encoder.
const PIECE: usize = 10 * SAMPLE_RATE;
const MAX_TOKENS_PER_FRAME: usize = 10;

type Failure = Box<dyn std::error::Error + Send + Sync>;

struct Model {
    features: Session,
    prefix: Session,
    decoder: Session,
    npu: Npu,
    vocabulary: Vec<String>,
    blank: usize,
}

fn session(environment: &Environment, path: &Path) -> Result<Session, Failure> {
    Ok(Session::builder(environment)?
        .commit_from_file(path)
        .map_err(|e| format!("{}: {e}", path.display()))?)
}

fn load(data: &Path) -> Result<Model, Failure> {
    let library = data.join("lib/libonnxruntime.so");
    let environment = ort::init_from(&library)
        .map_err(|e| format!("{}: {e}", library.display()))?
        .build()?;
    let model = data.join("model");
    let text = std::fs::read_to_string(model.join("vocab.txt"))?;
    let vocabulary: Vec<String> = text
        .lines()
        .map(|l| {
            l.split(' ')
                .next()
                .unwrap_or_default()
                .replace('\u{2581}', " ")
        })
        .collect();
    let blank = vocabulary
        .iter()
        .position(|t| t == "<blk>")
        .ok_or("vocab.txt has no blank token")?;
    Ok(Model {
        features: session(&environment, &model.join("nemo128.onnx"))?,
        prefix: session(&environment, &model.join("encoder_prefix.onnx"))?,
        decoder: session(&environment, &model.join("decoder_joint-model.onnx"))?,
        npu: Npu::load(&model)?,
        vocabulary,
        blank,
    })
}

/// Where to end a piece of a long recording: the quietest tenth of a second in
/// the last three seconds, so a word is rarely cut in half.
fn split_point(audio: &[f32]) -> usize {
    if audio.len() <= PIECE {
        return audio.len();
    }
    let step = SAMPLE_RATE / 10;
    let energy = |start: &usize| {
        audio[*start..*start + step]
            .iter()
            .map(|s| s * s)
            .sum::<f32>()
    };
    (PIECE - 3 * SAMPLE_RATE..=PIECE - step)
        .step_by(step)
        .min_by(|a, b| energy(a).total_cmp(&energy(b)))
        .map_or(PIECE, |start| start + step / 2)
}

/// Removes the space before punctuation that token joining leaves behind.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        let before_word = chars
            .peek()
            .is_some_and(|n| n.is_alphanumeric() || *n == '_');
        if !c.is_whitespace() || before_word {
            out.push(c);
        }
    }
    out
}

fn largest(values: &[f32]) -> usize {
    (1..values.len()).fold(0, |best, i| if values[i] > values[best] { i } else { best })
}

impl Model {
    fn transcribe(&mut self, mut audio: &[f32]) -> Result<String, Failure> {
        let mut pieces = Vec::new();
        while !audio.is_empty() {
            let (piece, rest) = audio.split_at(split_point(audio));
            audio = rest;
            // Under a tenth of a second holds no word.
            if piece.len() >= SAMPLE_RATE / 10 {
                let text = self.piece(piece)?;
                if !text.is_empty() {
                    pieces.push(text);
                }
            }
        }
        Ok(pieces.join(" "))
    }

    fn piece(&mut self, audio: &[f32]) -> Result<String, Failure> {
        let encoded = self.encode(audio)?;
        self.decode(&encoded)
    }

    fn encode(&mut self, audio: &[f32]) -> Result<Vec<f32>, Failure> {
        let samples = audio.len() as i64;
        let features = self.features.run(ort::inputs![
            "waveforms" => Tensor::from_array(([1, audio.len()], audio.to_vec()))?,
            "waveforms_lens" => Tensor::from_array(([1], vec![samples]))?,
        ])?;
        let (shape, mel) = features["features"].try_extract_tensor::<f32>()?;
        let (_, mel_length) = features["features_lens"].try_extract_tensor::<i64>()?;
        let shape: Vec<i64> = shape.to_vec();
        let prefix = self.prefix.run(ort::inputs![
            "audio_signal" => Tensor::from_array((shape, mel.to_vec()))?,
            "length" => Tensor::from_array(([1], mel_length.to_vec()))?,
        ])?;
        let (_, hidden) = prefix["hidden"].try_extract_tensor::<f32>()?;
        if hidden.len() > MAX_FRAMES * WIDTH {
            return Err("audio piece is longer than the NPU program allows".into());
        }
        Ok(self.npu.encode(hidden)?)
    }

    /// Greedy TDT decoding, the same loop as onnx-asr.
    fn decode(&mut self, encoded: &[f32]) -> Result<String, Failure> {
        let size = self.vocabulary.len();
        let (layers, hidden) = (2_usize, 640_usize);
        let mut states = (
            vec![0.0_f32; layers * hidden],
            vec![0.0_f32; layers * hidden],
        );
        let frames = encoded.len() / WIDTH;
        let (mut frame, mut emitted) = (0, 0);
        let mut last = self.blank;
        let mut text = String::new();
        while frame < frames {
            let input = encoded[frame * WIDTH..(frame + 1) * WIDTH].to_vec();
            let out = self.decoder.run(ort::inputs![
                "encoder_outputs" => Tensor::from_array(([1, WIDTH, 1], input))?,
                "targets" => Tensor::from_array(([1, 1], vec![last as i32]))?,
                "target_length" => Tensor::from_array(([1], vec![1_i32]))?,
                "input_states_1" => Tensor::from_array(([layers, 1, hidden], states.0.clone()))?,
                "input_states_2" => Tensor::from_array(([layers, 1, hidden], states.1.clone()))?,
            ])?;
            let (_, scores) = out["outputs"].try_extract_tensor::<f32>()?;
            if scores.len() <= size {
                return Err("decoder output does not match the vocabulary".into());
            }
            let token = largest(&scores[..size]);
            let step = largest(&scores[size..]);
            if token != self.blank {
                states.0 = out["output_states_1"]
                    .try_extract_tensor::<f32>()?
                    .1
                    .to_vec();
                states.1 = out["output_states_2"]
                    .try_extract_tensor::<f32>()?
                    .1
                    .to_vec();
                text.push_str(&self.vocabulary[token]);
                last = token;
                emitted += 1;
            }
            if step > 0 {
                frame += step;
                emitted = 0;
            } else if token == self.blank || emitted == MAX_TOKENS_PER_FRAME {
                frame += 1;
                emitted = 0;
            }
        }
        Ok(tidy(&text))
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// Serves requests until the input closes or anything fails.
pub fn serve(data: &Path) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    let mut say = |line: String| {
        writeln!(out, "{line}")
            .and_then(|()| out.flush())
            .map_err(|e| format!("engine output: {e}"))
    };
    let mut model = match load(data) {
        Ok(model) => model,
        Err(error) => {
            say(format!("err\t{}", one_line(&error.to_string())))?;
            return Ok(());
        }
    };
    // One run on silence proves the whole path before anyone speaks.
    if let Err(error) = model.transcribe(&vec![0.0; SAMPLE_RATE]) {
        say(format!("err\t{}", one_line(&error.to_string())))?;
        return Ok(());
    }
    say("ready".into())?;
    let mut input = std::io::stdin().lock();
    loop {
        let mut count = [0; 4];
        if input.read_exact(&mut count).is_err() {
            return Ok(());
        }
        let count = u32::from_le_bytes(count) as usize;
        if count > 600 * SAMPLE_RATE {
            return Err("request is too long".into());
        }
        let mut bytes = vec![0; count * 4];
        input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        let audio: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        match model.transcribe(&audio) {
            Ok(text) => say(format!("ok\t{}", one_line(&text)))?,
            Err(error) => {
                // No retries: after a failure this process is finished.
                say(format!("err\t{}", one_line(&error.to_string())))?;
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_text_is_tidied() {
        assert_eq!(tidy(" Hello , it 's me ."), "Hello, it's me.");
    }

    #[test]
    fn long_audio_is_split_at_the_quiet_part() {
        let mut audio = vec![0.5; 15 * SAMPLE_RATE];
        audio[8 * SAMPLE_RATE..8 * SAMPLE_RATE + 1600].fill(0.0);
        assert_eq!(split_point(&audio), 8 * SAMPLE_RATE + 800);
        assert_eq!(split_point(&audio[..SAMPLE_RATE]), SAMPLE_RATE);
    }
}
