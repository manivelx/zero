//! Pretrained speech-to-text (Parakeet, int8) on the CPU through sherpa-onnx.

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};
use zero_audio_features::{prepare_mono, AudioConfig};

pub const MODEL: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";

pub struct Stt(OfflineRecognizer);

impl Stt {
    pub fn load(directory: &Path) -> Result<Self, String> {
        let file = |name: &str| {
            let path = directory.join(name);
            path.is_file()
                .then(|| path.to_string_lossy().into_owned())
                .ok_or_else(|| {
                    format!(
                        "{} is missing; run: bash tools/zero-npu1/get-stt-model.sh",
                        path.display()
                    )
                })
        };
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.transducer.encoder = Some(file("encoder.int8.onnx")?);
        config.model_config.transducer.decoder = Some(file("decoder.int8.onnx")?);
        config.model_config.transducer.joiner = Some(file("joiner.int8.onnx")?);
        config.model_config.tokens = Some(file("tokens.txt")?);
        config.model_config.model_type = Some("nemo_transducer".into());
        config.model_config.num_threads =
            std::thread::available_parallelism().map_or(4, |n| n.get().min(8) as i32);
        OfflineRecognizer::create(&config)
            .map(Self)
            .ok_or_else(|| "cannot load the speech model".into())
    }

    /// `samples` are interleaved; any sample rate is accepted.
    pub fn transcribe(&self, samples: &[f32], rate: u32, channels: u16) -> Result<String, String> {
        // Resample here to 16 kHz mono so the C++ library does not log each clip.
        let config = AudioConfig::default();
        let mono =
            prepare_mono(samples, rate, channels, &config).map_err(|e| format!("audio: {e:?}"))?;
        let stream = self.0.create_stream();
        stream.accept_waveform(config.target_sample_rate as i32, &mono);
        self.0.decode(&stream);
        Ok(stream
            .get_result()
            .map(|r| r.text.trim().to_owned())
            .unwrap_or_default())
    }
}
