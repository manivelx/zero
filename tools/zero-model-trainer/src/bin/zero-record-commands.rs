use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use zero_audio_capture::{CaptureConfig, PipeWireCapture};
use zero_audio_features::{SpeechSegment, VadConfig, VoiceActivityDetector};

const SAMPLE_RATE: u32 = 48_000;
const LABELS: [&str; 9] = [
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
const PROMPTS: [[&str; 10]; 9] = [
    [
        "I have a lecture this afternoon.",
        "The bus is arriving in ten minutes.",
        "I need to finish my assignment.",
        "It is raining outside today.",
        "My laptop is running quietly.",
        "I will call my friend later.",
        "The library closes in the evening.",
        "I am learning artificial intelligence.",
        "The train is delayed this morning.",
        "Please keep this notebook on the table.",
    ],
    [
        "What time is it?",
        "Tell me the current time.",
        "Can you show the time?",
        "What is the time right now?",
        "Please tell me the time.",
        "Check the current time.",
        "I want to know the time.",
        "Display the clock.",
        "Show me the current time.",
        "Give me the time.",
    ],
    [
        "Play my music.",
        "Pause the music.",
        "Toggle media playback.",
        "Start playing the song.",
        "Stop the music for now.",
        "Resume the audio.",
        "Pause media playback.",
        "Continue playing music.",
        "Play or pause the media.",
        "Toggle the music player.",
    ],
    [
        "Increase the volume.",
        "Turn the sound up.",
        "Make it louder.",
        "Raise the audio level.",
        "Set the volume higher.",
        "Boost the sound.",
        "Increase audio output.",
        "Turn up my speakers.",
        "Make the audio louder.",
        "Raise the volume a little.",
    ],
    [
        "Decrease the volume.",
        "Turn the sound down.",
        "Make it quieter.",
        "Lower the audio level.",
        "Set the volume lower.",
        "Reduce the sound.",
        "Decrease audio output.",
        "Turn down my speakers.",
        "Make the audio quieter.",
        "Lower the volume a little.",
    ],
    [
        "Open the terminal.",
        "Launch a terminal window.",
        "Start the command line.",
        "Bring up the terminal.",
        "Open a shell window.",
        "Show me the terminal.",
        "Launch the command prompt.",
        "Start a terminal session.",
        "Open the console.",
        "Bring up a shell.",
    ],
    [
        "Lock the screen.",
        "Lock my computer.",
        "Please lock the session.",
        "Secure the desktop.",
        "Lock this workstation.",
        "Activate the lock screen.",
        "Lock the desktop now.",
        "Secure my session.",
        "Put the screen on lock.",
        "Lock the display.",
    ],
    [
        "Shut down the computer.",
        "Power off the system.",
        "Turn off my computer.",
        "Please shut down the PC.",
        "Power down the machine.",
        "Shut the system down.",
        "I want to power off.",
        "Turn the computer off.",
        "Please power off the PC.",
        "Shutdown the system.",
    ],
    [
        "Restart the computer.",
        "Reboot the system.",
        "Restart my PC.",
        "Please reboot the computer.",
        "Reboot this machine.",
        "Restart the system now.",
        "I want to restart.",
        "Power cycle the computer.",
        "Please restart the PC.",
        "Reboot my system.",
    ],
];
const MANIFEST_HEADER: &str =
    "sample_id\tspeaker_id\tsession_id\tsplit\tlabel\ttranscript\taudio_path\tsource_id\tlicense_id\tconsent_scope";

struct Args {
    dataset_root: PathBuf,
    speaker_id: String,
    session_id: String,
    split: String,
    samples_per_class: usize,
    license_id: String,
    consent_scope: String,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_COMMAND_RECORDING=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    fs::create_dir_all(&args.dataset_root)
        .map_err(|error| format!("cannot create dataset root: {error}"))?;
    let root = fs::canonicalize(&args.dataset_root)
        .map_err(|error| format!("cannot resolve dataset root: {error}"))?;
    let manifest = root.join("manifest.tsv");
    ensure_manifest(&manifest)?;

    println!("ZERO_COMMAND_RECORDING=START");
    println!("DATASET_ROOT={}", root.display());
    println!("SPEAKER_ID={}", args.speaker_id);
    println!("SESSION_ID={}", args.session_id);
    println!("SPLIT={}", args.split);
    println!("SAMPLES_PER_CLASS={}", args.samples_per_class);
    println!("LOCAL_ONLY=YES");
    println!("SYNTHETIC_AUDIO=NO");
    println!("IMPORTANT=Only record your own voice or voices with explicit consent.");

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut recorded = 0usize;

    for (label_id, label) in LABELS.iter().enumerate() {
        println!();
        println!("CLASS {label_id}: {label}");
        for sample_index in 0..args.samples_per_class {
            println!(
                "Recording {}/{} for {label}.",
                sample_index + 1,
                args.samples_per_class
            );
            println!("Say this phrase naturally: {}", PROMPTS[label_id][sample_index]);
            println!("Press Enter when ready; the microphone will stop after speech and trailing silence.");
            let mut start = String::new();
            input
                .read_line(&mut start)
                .map_err(|error| format!("stdin read failed: {error}"))?;

            let segment = record_one_utterance()?;
            let transcript = PROMPTS[label_id][sample_index].to_owned();
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| format!("system clock error: {error}"))?
                .as_nanos();
            let sample_id = format!(
                "{}-{:02}-{:03}-{timestamp}",
                args.session_id, label_id, sample_index
            );
            let relative_path = PathBuf::from("audio")
                .join(&args.session_id)
                .join(label)
                .join(format!("{sample_id}.wav"));
            let output_path = root.join(&relative_path);
            if !output_path.starts_with(&root) {
                return Err("generated audio path escapes dataset root".into());
            }
            write_wav(&output_path, &segment)?;
            append_manifest(
                &manifest,
                &sample_id,
                &args.speaker_id,
                &args.session_id,
                &args.split,
                label,
                &transcript,
                &relative_path,
                &format!("owner-recording-{}", args.session_id),
                &args.license_id,
                &args.consent_scope,
            )?;
            recorded += 1;
            println!("SAVED_SAMPLE={sample_id}");
        }
    }

    println!("RECORDED_SAMPLES={recorded}");
    println!("MANIFEST={}", manifest.display());
    println!("ZERO_COMMAND_RECORDING=PASS");
    println!("NEXT=Repeat with separate session IDs for train, validation and test; then run the Rust trainer in session-independent mode.");
    Ok(())
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut dataset_root = None;
    let mut speaker_id = None;
    let mut session_id = None;
    let mut split = None;
    let mut samples_per_class = 10usize;
    let mut license_id = "owner-recording-consent".to_owned();
    let mut consent_scope = "personal-use-only".to_owned();

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--dataset-root" => dataset_root = Some(PathBuf::from(value)),
            "--speaker-id" => speaker_id = Some(value),
            "--session-id" => session_id = Some(value),
            "--split" => split = Some(value),
            "--samples-per-class" => {
                samples_per_class = value
                    .parse()
                    .map_err(|_| "--samples-per-class must be an integer".to_owned())?
            }
            "--license-id" => license_id = value,
            "--consent-scope" => consent_scope = value,
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    if !(1..=10).contains(&samples_per_class) {
        return Err("--samples-per-class must be in 1..=10 so every recording uses a distinct prompted phrase".into());
    }
    let speaker_id = safe_id(speaker_id.ok_or("missing --speaker-id")?)?;
    let session_id = safe_id(session_id.ok_or("missing --session-id")?)?;
    let split = split.ok_or("missing --split")?;
    if !["train", "validation", "test"].contains(&split.as_str()) {
        return Err("--split must be train, validation or test".into());
    }
    let license_id = clean_field(&license_id);
    let consent_scope = clean_field(&consent_scope);
    if license_id.is_empty() || consent_scope.is_empty() {
        return Err("licence ID and consent scope must be non-empty".into());
    }

    Ok(Args {
        dataset_root: dataset_root.ok_or("missing --dataset-root")?,
        speaker_id,
        session_id,
        split,
        samples_per_class,
        license_id,
        consent_scope,
    })
}

fn safe_id(value: String) -> Result<String, String> {
    if value.is_empty()
        || value.len() > 64
        || !value.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
    {
        return Err("speaker and session IDs may contain only ASCII letters, digits, '-' and '_' (max 64 chars)".into());
    }
    Ok(value)
}

fn clean_field(value: &str) -> String {
    value
        .trim()
        .replace('\t', " ")
        .replace('\r', " ")
        .replace('\n', " ")
}

fn record_one_utterance() -> Result<SpeechSegment, String> {
    let config = CaptureConfig {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        queue_chunks: 32,
    };
    let capture = PipeWireCapture::start(config)
        .map_err(|error| format!("PipeWire capture could not start: {error}"))?;
    let mut capture = Some(capture);
    let mut vad = VoiceActivityDetector::new(VadConfig {
        sample_rate: SAMPLE_RATE,
        frame_samples: 480,
        start_rms_threshold: 0.02,
        continue_rms_threshold: 0.012,
        min_speech_frames: 8,
        trailing_silence_frames: 25,
        pre_roll_frames: 16,
        max_segment_seconds: 3,
    })
    .map_err(|error| format!("VAD configuration failed: {error}"))?;

    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(15) {
            if let Some(capture) = capture.take() {
                let _ = capture.stop();
            }
            return Err(
                "no complete speech segment detected within 15 seconds; rerun this sample".into(),
            );
        }
        let chunk = capture
            .as_ref()
            .expect("capture remains active")
            .read_chunk_timeout(Duration::from_millis(250))
            .map_err(|error| format!("PipeWire capture read failed: {error}"))?;
        if let Some(chunk) = chunk {
            let segments = vad
                .push_samples(&chunk)
                .map_err(|error| format!("VAD failed: {error}"))?;
            if let Some(segment) = segments.into_iter().next() {
                if let Some(capture) = capture.take() {
                    capture
                        .stop()
                        .map_err(|error| format!("PipeWire stop failed: {error}"))?;
                }
                if segment.samples.len() > (SAMPLE_RATE as usize * 255 / 100) {
                    return Err(
                        "utterance exceeded the 2.55-second model window; repeat more briefly"
                            .into(),
                    );
                }
                return Ok(segment);
            }
        }
        thread::yield_now();
    }
}

fn ensure_manifest(path: &Path) -> Result<(), String> {
    if path.exists() {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("cannot read existing manifest: {error}"))?;
        if text.lines().next() != Some(MANIFEST_HEADER) {
            return Err(
                "existing manifest header does not match the current ten-column schema".into(),
            );
        }
        return Ok(());
    }
    fs::write(path, format!("{MANIFEST_HEADER}\n"))
        .map_err(|error| format!("cannot create manifest: {error}"))
}

fn append_manifest(
    manifest: &Path,
    sample_id: &str,
    speaker_id: &str,
    session_id: &str,
    split: &str,
    label: &str,
    transcript: &str,
    audio_path: &Path,
    source_id: &str,
    license_id: &str,
    consent_scope: &str,
) -> Result<(), String> {
    let audio_path = audio_path
        .to_str()
        .ok_or_else(|| "audio path is not valid UTF-8".to_owned())?;
    let mut file = OpenOptions::new()
        .append(true)
        .open(manifest)
        .map_err(|error| format!("cannot append manifest: {error}"))?;
    writeln!(
        file,
        "{sample_id}\t{speaker_id}\t{session_id}\t{split}\t{label}\t{transcript}\t{audio_path}\t{source_id}\t{license_id}\t{consent_scope}"
    )
    .map_err(|error| format!("cannot append manifest row: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("cannot sync manifest: {error}"))
}

fn write_wav(path: &Path, segment: &SpeechSegment) -> Result<(), String> {
    if segment.sample_rate == 0 || segment.samples.is_empty() {
        return Err("VAD returned an empty or invalid speech segment".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create audio directory: {error}"))?;
    }
    let data_size = segment
        .samples
        .len()
        .checked_mul(2)
        .ok_or("WAV size overflow")?;
    let data_size_u32 = u32::try_from(data_size).map_err(|_| "WAV is too large")?;
    let byte_rate = segment
        .sample_rate
        .checked_mul(2)
        .ok_or("WAV byte rate overflow")?;
    let mut file = fs::File::create(path).map_err(|error| format!("cannot create WAV: {error}"))?;
    file.write_all(b"RIFF")
        .and_then(|_| file.write_all(&(36_u32 + data_size_u32).to_le_bytes()))
        .and_then(|_| file.write_all(b"WAVEfmt "))
        .and_then(|_| file.write_all(&16_u32.to_le_bytes()))
        .and_then(|_| file.write_all(&1_u16.to_le_bytes()))
        .and_then(|_| file.write_all(&1_u16.to_le_bytes()))
        .and_then(|_| file.write_all(&segment.sample_rate.to_le_bytes()))
        .and_then(|_| file.write_all(&byte_rate.to_le_bytes()))
        .and_then(|_| file.write_all(&2_u16.to_le_bytes()))
        .and_then(|_| file.write_all(&16_u16.to_le_bytes()))
        .and_then(|_| file.write_all(b"data"))
        .and_then(|_| file.write_all(&data_size_u32.to_le_bytes()))
        .map_err(|error| format!("cannot write WAV header: {error}"))?;
    for sample in &segment.samples {
        let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        file.write_all(&pcm.to_le_bytes())
            .map_err(|error| format!("cannot write WAV samples: {error}"))?;
    }
    file.sync_all()
        .map_err(|error| format!("cannot sync WAV: {error}"))
}
