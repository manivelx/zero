use std::error::Error;
use std::fmt;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub queue_chunks: usize,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            channels: 2,
            queue_chunks: 32,
        }
    }
}

impl CaptureConfig {
    pub fn validate(&self) -> Result<(), CaptureError> {
        if !(8_000..=192_000).contains(&self.sample_rate)
            || !(1..=8).contains(&self.channels)
            || !(1..=256).contains(&self.queue_chunks)
        {
            return Err(CaptureError::InvalidConfig);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    InvalidConfig,
    PipeWireUnavailable,
    Spawn(String),
    Read(String),
    NonFiniteSample,
    QueueOverflow,
    StreamEnded,
    UnexpectedExit(Option<i32>),
    ReaderPanicked,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig => write!(f, "invalid PipeWire capture configuration"),
            Self::PipeWireUnavailable => {
                write!(f, "pw-cat was not found; install the PipeWire utilities")
            }
            Self::Spawn(detail) => write!(f, "failed to start pw-cat: {detail}"),
            Self::Read(detail) => write!(f, "failed to read PipeWire audio: {detail}"),
            Self::NonFiniteSample => write!(f, "PipeWire produced a non-finite audio sample"),
            Self::QueueOverflow => {
                write!(f, "audio capture queue overflowed; capture was rejected")
            }
            Self::StreamEnded => write!(f, "PipeWire capture stream ended unexpectedly"),
            Self::UnexpectedExit(code) => {
                write!(f, "pw-cat exited unexpectedly with status {code:?}")
            }
            Self::ReaderPanicked => write!(f, "PipeWire capture reader thread panicked"),
        }
    }
}

impl Error for CaptureError {}

/// Persistent PipeWire capture process. Samples are native-endian f32 and
/// interleaved according to CaptureConfig::channels.
pub struct PipeWireCapture {
    child: Option<Child>,
    receiver: Receiver<Result<Vec<f32>, CaptureError>>,
    reader: Option<JoinHandle<()>>,
    overflowed: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    config: CaptureConfig,
}

impl PipeWireCapture {
    pub fn start(config: CaptureConfig) -> Result<Self, CaptureError> {
        config.validate()?;
        let mut child = Command::new("pw-cat")
            .arg("--record")
            .arg("--raw")
            .arg("--rate")
            .arg(config.sample_rate.to_string())
            .arg("--channels")
            .arg(config.channels.to_string())
            .arg("--format")
            .arg("f32")
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    CaptureError::PipeWireUnavailable
                } else {
                    CaptureError::Spawn(error.to_string())
                }
            })?;

        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CaptureError::Spawn(
                    "pw-cat stdout pipe was unavailable".into(),
                ));
            }
        };
        let (sender, receiver) = mpsc::sync_channel(config.queue_chunks);
        let overflowed = Arc::new(AtomicBool::new(false));
        let reader_overflowed = Arc::clone(&overflowed);
        let stopping = Arc::new(AtomicBool::new(false));
        let reader_stopping = Arc::clone(&stopping);
        let channels = config.channels as usize;
        let reader = match thread::Builder::new()
            .name("zero-pipewire-reader".into())
            .spawn(move || {
                read_pipewire_stream(stdout, sender, reader_overflowed, reader_stopping, channels);
            }) {
            Ok(reader) => reader,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CaptureError::Spawn(error.to_string()));
            }
        };

        Ok(Self {
            child: Some(child),
            receiver,
            reader: Some(reader),
            overflowed,
            stopping,
            config,
        })
    }

    pub fn config(&self) -> &CaptureConfig {
        &self.config
    }

    /// Returns a chunk, None on timeout, or an error if capture ended or
    /// the bounded queue overflowed. Chunks contain complete interleaved frames.
    pub fn read_chunk_timeout(&self, timeout: Duration) -> Result<Option<Vec<f32>>, CaptureError> {
        if self.overflowed.load(Ordering::Acquire) {
            return Err(CaptureError::QueueOverflow);
        }
        match self.receiver.recv_timeout(timeout) {
            Ok(Ok(samples)) => {
                if self.overflowed.load(Ordering::Acquire) {
                    Err(CaptureError::QueueOverflow)
                } else {
                    Ok(Some(samples))
                }
            }
            Ok(Err(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) if self.overflowed.load(Ordering::Acquire) => {
                Err(CaptureError::QueueOverflow)
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) if self.overflowed.load(Ordering::Acquire) => {
                Err(CaptureError::QueueOverflow)
            }
            Err(RecvTimeoutError::Disconnected) => Err(CaptureError::StreamEnded),
        }
    }

    /// Stops pw-cat and returns chunks still queued but not yet consumed.
    pub fn stop(mut self) -> Result<Vec<Vec<f32>>, CaptureError> {
        if let Some(child) = self.child.as_mut() {
            let was_running = child
                .try_wait()
                .map_err(|error| CaptureError::Spawn(error.to_string()))?
                .is_none();
            if was_running {
                // Only suppress partial-frame EOF when we deliberately stop a
                // still-running capture process. Unexpected prior exits must
                // retain their truncation diagnostics.
                self.stopping.store(true, Ordering::Release);
                let _ = child.kill();
            }
            let status = child
                .wait()
                .map_err(|error| CaptureError::Spawn(error.to_string()))?;
            if !was_running && !status.success() {
                return Err(CaptureError::UnexpectedExit(status.code()));
            }
        }
        self.child.take();

        if let Some(reader) = self.reader.take() {
            reader.join().map_err(|_| CaptureError::ReaderPanicked)?;
        }
        if self.overflowed.load(Ordering::Acquire) {
            return Err(CaptureError::QueueOverflow);
        }

        let mut remaining = Vec::new();
        loop {
            match self.receiver.try_recv() {
                Ok(Ok(samples)) => remaining.push(samples),
                Ok(Err(error)) => return Err(error),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        Ok(remaining)
    }
}

impl Drop for PipeWireCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(mut child) = self.child.take() {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn decode_complete_f32(bytes: &[u8]) -> Result<Vec<f32>, CaptureError> {
    if bytes.len() % std::mem::size_of::<f32>() != 0 {
        return Err(CaptureError::Read("unaligned f32 byte stream".into()));
    }
    let mut samples = Vec::with_capacity(bytes.len() / 4);
    for sample in bytes.chunks_exact(4) {
        let value = f32::from_ne_bytes([sample[0], sample[1], sample[2], sample[3]]);
        if !value.is_finite() {
            return Err(CaptureError::NonFiniteSample);
        }
        samples.push(value);
    }
    Ok(samples)
}

fn send_reader_error(
    sender: &SyncSender<Result<Vec<f32>, CaptureError>>,
    error: CaptureError,
    overflowed: &AtomicBool,
) {
    if let Err(TrySendError::Full(_)) = sender.try_send(Err(error)) {
        overflowed.store(true, Ordering::Release);
    }
}

fn read_pipewire_stream(
    mut stdout: impl Read,
    sender: SyncSender<Result<Vec<f32>, CaptureError>>,
    overflowed: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    channels: usize,
) {
    let mut pending_bytes = Vec::new();
    let mut pending_samples = Vec::new();
    let mut buffer = [0_u8; 8192];

    loop {
        let count = match stdout.read(&mut buffer) {
            Ok(0) => {
                if !stopping.load(Ordering::Acquire) {
                    if !pending_bytes.is_empty() {
                        send_reader_error(
                            &sender,
                            CaptureError::Read(
                                "PipeWire stream ended with a partial f32 sample".into(),
                            ),
                            &overflowed,
                        );
                        return;
                    }
                    if !pending_samples.is_empty() {
                        send_reader_error(
                            &sender,
                            CaptureError::Read(
                                "PipeWire stream ended with an incomplete interleaved frame".into(),
                            ),
                            &overflowed,
                        );
                        return;
                    }
                }
                break;
            }
            Ok(count) => count,
            Err(error) => {
                send_reader_error(
                    &sender,
                    CaptureError::Read(error.to_string()),
                    &overflowed,
                );
                return;
            }
        };
        pending_bytes.extend_from_slice(&buffer[..count]);

        let usable_bytes = pending_bytes.len() / 4 * 4;
        match decode_complete_f32(&pending_bytes[..usable_bytes]) {
            Ok(samples) => pending_samples.extend(samples),
            Err(error) => {
                send_reader_error(&sender, error, &overflowed);
                return;
            }
        }
        pending_bytes.drain(..usable_bytes);

        let usable_samples = pending_samples.len() / channels * channels;
        if usable_samples > 0 {
            let chunk = pending_samples.drain(..usable_samples).collect();
            if sender.try_send(Ok(chunk)).is_err() {
                overflowed.store(true, Ordering::Release);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_audio_is_rejected_after_capture_overflow() {
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(Ok(vec![0.25, -0.25])).unwrap();
        let capture = PipeWireCapture {
            child: None,
            receiver,
            reader: None,
            overflowed: Arc::new(AtomicBool::new(true)),
            stopping: Arc::new(AtomicBool::new(false)),
            config: CaptureConfig::default(),
        };
        assert_eq!(
            capture.read_chunk_timeout(Duration::ZERO),
            Err(CaptureError::QueueOverflow)
        );
    }

    #[test]
    fn reader_error_with_a_full_queue_marks_capture_overflowed() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        sender.send(Ok(vec![0.25])).unwrap();
        let overflowed = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        read_pipewire_stream(
            std::io::Cursor::new(vec![0_u8; 3]),
            sender,
            Arc::clone(&overflowed),
            stopping,
            1,
        );
        assert!(overflowed.load(Ordering::Acquire));
    }

    #[test]
    fn unexpected_eof_rejects_partial_f32_samples() {
        let (sender, receiver) = mpsc::sync_channel(2);
        let overflowed = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        read_pipewire_stream(
            std::io::Cursor::new(vec![0_u8; 3]),
            sender,
            overflowed,
            stopping,
            1,
        );
        assert!(matches!(
            receiver.try_recv(),
            Ok(Err(CaptureError::Read(message))) if message.contains("partial f32")
        ));
    }

    #[test]
    fn unexpected_eof_rejects_incomplete_interleaved_frames() {
        let (sender, receiver) = mpsc::sync_channel(2);
        let overflowed = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        read_pipewire_stream(
            std::io::Cursor::new(0.25_f32.to_ne_bytes().to_vec()),
            sender,
            overflowed,
            stopping,
            2,
        );
        assert!(matches!(
            receiver.try_recv(),
            Ok(Err(CaptureError::Read(message))) if message.contains("incomplete interleaved")
        ));
    }

    #[test]
    fn default_config_matches_pipewire_desktop_capture() {
        let config = CaptureConfig::default();
        assert_eq!(config.sample_rate, 48_000);
        assert_eq!(config.channels, 2);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn rejects_invalid_capture_configuration() {
        let config = CaptureConfig {
            sample_rate: 48_000,
            channels: 0,
            queue_chunks: 32,
        };
        assert_eq!(config.validate(), Err(CaptureError::InvalidConfig));
    }

    #[test]
    fn decodes_native_f32_samples_and_preserves_order() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.25_f32.to_ne_bytes());
        bytes.extend_from_slice(&(-0.5_f32).to_ne_bytes());
        assert_eq!(decode_complete_f32(&bytes).unwrap(), vec![0.25, -0.5]);
    }

    #[test]
    fn rejects_non_finite_pipewire_samples() {
        let bytes = f32::NAN.to_ne_bytes();
        assert_eq!(
            decode_complete_f32(&bytes),
            Err(CaptureError::NonFiniteSample)
        );
    }
}
