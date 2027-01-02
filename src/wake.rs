//! "Hey Zero": one microphone is watched by a small detector on the CPU. The
//! last two seconds stay in RAM, so a request said in the same breath is not
//! lost. Nothing is written anywhere.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::audio::{self, MAX_SECONDS};
use crate::engine::SAMPLE_RATE;

/// Sound kept from before the phrase was noticed.
const KEPT: usize = SAMPLE_RATE * 4 * 2;
/// `ZERO_WAKE_THRESHOLD` changes it: higher is harder to wake.
const THRESHOLD: &str = "0.25";

#[derive(Default)]
struct Tap {
    ring: VecDeque<u8>,
    /// Where a request being spoken is collected.
    sink: Option<Arc<Mutex<Vec<u8>>>>,
}

impl Tap {
    fn add(&mut self, bytes: &[u8]) {
        self.ring.extend(bytes);
        let extra = self.ring.len().saturating_sub(KEPT);
        self.ring.drain(..extra);
        if let Some(sink) = &self.sink {
            if let Ok(mut sink) = sink.lock() {
                if sink.len() < MAX_SECONDS * SAMPLE_RATE * 4 {
                    sink.extend_from_slice(bytes);
                }
            }
        }
    }
}

pub struct Listener {
    microphone: Child,
    detector: Child,
    tap: Arc<Mutex<Tap>>,
}

impl Listener {
    /// `heard` is called each time the phrase is noticed, `lost` if the
    /// microphone or detector stops.
    pub fn start(
        data: &Path,
        source: &str,
        heard: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let directory = data.join("wake");
        let threshold = std::env::var("ZERO_WAKE_THRESHOLD").unwrap_or_else(|_| THRESHOLD.into());
        let mut detector = Command::new(directory.join("zero-wake"))
            .arg(&directory)
            .arg(threshold)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the wake-word detector: {e}"))?;
        let mut input = detector.stdin.take().ok_or("detector has no input")?;
        let output = detector.stdout.take().ok_or("detector has no output")?;
        let mut microphone = match audio::capture(Some(source)) {
            Ok(child) => child,
            Err(error) => {
                let _ = detector.kill();
                let _ = detector.wait();
                return Err(error);
            }
        };
        let mut sound = microphone.stdout.take().ok_or("pw-cat has no output")?;
        let tap = Arc::new(Mutex::new(Tap::default()));
        let shared = tap.clone();
        std::thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(read @ 1..) = sound.read(&mut chunk) {
                let Ok(mut tap) = shared.lock() else { break };
                tap.add(&chunk[..read]);
                drop(tap);
                if input.write_all(&chunk[..read]).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            for _ in BufReader::new(output).lines().map_while(Result::ok) {
                heard();
            }
        });
        Ok(Self {
            microphone,
            detector,
            tap,
        })
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.microphone.try_wait(), Ok(None))
            && matches!(self.detector.try_wait(), Ok(None))
    }

    /// Starts collecting a request, with or without the sound just before.
    pub fn collect(&self, with_recent: bool) -> Arc<Mutex<Vec<u8>>> {
        let sink = Arc::new(Mutex::new(Vec::new()));
        if let Ok(mut tap) = self.tap.lock() {
            if with_recent {
                // Whole samples only.
                let skip = tap.ring.len() % 4;
                if let Ok(mut bytes) = sink.lock() {
                    bytes.extend(tap.ring.iter().skip(skip));
                }
            }
            tap.sink = Some(sink.clone());
        }
        sink
    }

    pub fn stop_collecting(&self) {
        if let Ok(mut tap) = self.tap.lock() {
            tap.sink = None;
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        for child in [&mut self.microphone, &mut self.detector] {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The microphone to watch. A Bluetooth headset is left alone unless asked
/// for: watching it would hold it in call quality all the time.
/// `ZERO_WAKE_DEVICE` names a source, and `off` turns the phrase off.
pub fn source() -> Option<String> {
    match std::env::var("ZERO_WAKE_DEVICE") {
        Ok(name) if name == "off" => None,
        Ok(name) if !name.is_empty() => Some(name),
        _ => {
            let listing = Command::new("pw-cli").args(["ls", "Node"]).output().ok()?;
            pick(&String::from_utf8_lossy(&listing.stdout))
        }
    }
}

/// From `pw-cli ls Node`: a USB microphone first, then any wired one.
fn pick(listing: &str) -> Option<String> {
    let value = |block: &str, key: &str| {
        block.lines().find_map(|line| {
            let (name, value) = line.trim().split_once(" = ")?;
            (name == key).then(|| value.trim_matches('"').to_owned())
        })
    };
    let mut found: Vec<String> = listing
        .split("\tid ")
        .filter(|block| value(block, "media.class").as_deref() == Some("Audio/Source"))
        .filter_map(|block| value(block, "node.name"))
        .filter(|name| !name.starts_with("bluez"))
        .collect();
    found.sort_by_key(|name| !name.contains("usb"));
    found.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wired_microphone_is_chosen_over_a_headset() {
        let node = |id: u8, name: &str, class: &str| {
            format!("\tid {id}, type PipeWire:Interface:Node/3\n \t\tnode.name = \"{name}\"\n \t\tmedia.class = \"{class}\"\n")
        };
        let headset = node(64, "bluez_input.AA", "Audio/Source");
        let speaker = node(51, "alsa_output.pci", "Audio/Sink");
        let built_in = node(52, "alsa_input.pci", "Audio/Source");
        let usb = node(70, "alsa_input.usb-mic", "Audio/Source");
        assert_eq!(pick(&format!("{headset}{speaker}")), None);
        assert_eq!(
            pick(&format!("{headset}{built_in}")).as_deref(),
            Some("alsa_input.pci")
        );
        assert_eq!(
            pick(&format!("{built_in}{usb}")).as_deref(),
            Some("alsa_input.usb-mic")
        );
    }

    #[test]
    fn only_the_last_seconds_are_kept() {
        let mut tap = Tap::default();
        tap.add(&vec![0; KEPT]);
        tap.add(&[1; 8]);
        assert_eq!(tap.ring.len(), KEPT);
        assert_eq!(tap.ring.back(), Some(&1));
    }
}
