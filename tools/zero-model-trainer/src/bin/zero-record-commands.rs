use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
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
const PROMPTS: [[&str; 40]; 9] = [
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
        "My class starts at nine in the morning.",
        "The notebook is beside the keyboard.",
        "I enjoy learning new programming languages.",
        "The weather changed during the afternoon.",
        "I left my water bottle in the room.",
        "The campus library has many computers.",
        "I need to review the lecture notes.",
        "The train station is crowded today.",
        "My project deadline is next week.",
        "I am preparing for the semester exams.",
        "The coffee shop is near the bus stop.",
        "A small bird is sitting outside the window.",
        "I will finish this assignment after dinner.",
        "The classroom is quiet this morning.",
        "My friend is studying machine learning.",
        "The internet connection is stable today.",
        "I have a meeting after the lecture.",
        "The computer lab closes at six.",
        "I am reading a book about robotics.",
        "The road is busy during the evening.",
        "Tomorrow's lecture begins after breakfast.",
        "The printer is beside the entrance.",
        "I watched a documentary last night.",
        "My assignment has three sections.",
        "The campus road is under repair.",
        "I prefer studying in the library.",
        "A new semester begins next month.",
        "The classroom windows are open.",
        "I left my charger at home.",
        "The afternoon sky looks cloudy.",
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
        "Could you tell me what time it is?",
        "Read out the time for me.",
        "Show the time on the screen.",
        "What time do we have now?",
        "Check what the clock says.",
        "Tell me the present time.",
        "I need to know the time now.",
        "Can you display the current time?",
        "Please check the clock.",
        "Let me know the time.",
        "How late is it now?",
        "Give me the exact current time.",
        "What does the clock show?",
        "I would like to see the time.",
        "Could you read the clock?",
        "Show today's current time.",
        "Tell me the time at the moment.",
        "Please display the clock time.",
        "Check the time for me now.",
        "I need the current time.",
        "Could you check the clock for me?",
        "Tell me the time before class.",
        "I need to know the exact time now.",
        "What time does the clock show now?",
        "Please read the time aloud.",
        "Show me the time on my desktop.",
        "Check the time once.",
        "Let me see the clock.",
        "What is the exact time?",
        "Display the time right now.",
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
        "Start my music player.",
        "Pause whatever is playing.",
        "Resume the current track.",
        "Toggle the audio playback.",
        "Play the next audio session.",
        "Stop playback for a moment.",
        "Continue the song.",
        "Pause the current media.",
        "Start the audio again.",
        "Toggle music playback now.",
        "Please play my audio.",
        "Please pause my audio.",
        "Resume my music.",
        "Stop the current track.",
        "Start playback again.",
        "Pause the player.",
        "Continue the media.",
        "Toggle the song playback.",
        "Play the current music.",
        "Pause the current song.",
        "Resume the music playback.",
        "Pause whatever song is playing.",
        "Start the media player.",
        "Stop playback now.",
        "Continue the current track.",
        "Toggle play and pause.",
        "Play the audio again.",
        "Pause my current playlist.",
        "Resume the song from here.",
        "Stop the media playback.",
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
        "Please increase the sound.",
        "Add more volume.",
        "Make my speakers louder.",
        "Raise the playback volume.",
        "Turn the audio higher.",
        "Boost my speaker level.",
        "Increase the media volume.",
        "I need more sound.",
        "Set a louder volume level.",
        "Turn up the audio output.",
        "Raise the sound slightly.",
        "Make the music louder.",
        "Increase speaker output.",
        "Please turn up the volume.",
        "Bring the volume higher.",
        "Amplify the audio level.",
        "Set my audio louder.",
        "Turn the speakers up a little.",
        "Increase system volume.",
        "Make the output sound louder.",
        "Make the speakers a bit louder.",
        "Increase my computer's sound.",
        "Raise the media volume.",
        "Turn the volume higher now.",
        "Give the audio more volume.",
        "Increase the speaker sound.",
        "Make the playback louder.",
        "Set the sound level up.",
        "Raise my system volume.",
        "Turn up the media sound.",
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
        "Please decrease the sound.",
        "Reduce my speaker volume.",
        "Make the music quieter.",
        "Lower the playback volume.",
        "Turn the audio down slightly.",
        "Reduce the speaker level.",
        "Decrease the media volume.",
        "I need less sound.",
        "Set a quieter volume level.",
        "Turn down the audio output.",
        "Lower the sound slightly.",
        "Make my speakers quieter.",
        "Reduce speaker output.",
        "Please turn down the volume.",
        "Bring the volume lower.",
        "Reduce the audio level.",
        "Set my audio quieter.",
        "Turn the speakers down a little.",
        "Decrease system volume.",
        "Make the output sound softer.",
        "Make the speakers a bit quieter.",
        "Decrease my computer's sound.",
        "Lower the media volume.",
        "Turn the volume lower now.",
        "Reduce the system audio level.",
        "Decrease the speaker sound.",
        "Make the playback quieter.",
        "Set the sound level down.",
        "Lower my system volume.",
        "Turn down the media sound.",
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
        "Please open a terminal.",
        "I need a terminal window.",
        "Launch the system console.",
        "Start a shell session.",
        "Show the command line window.",
        "Open my command terminal.",
        "Bring the console to the front.",
        "Start the terminal application.",
        "Display a shell window.",
        "Launch the terminal app.",
        "Open a command line session.",
        "Please launch the console.",
        "I want a shell window.",
        "Start the command console.",
        "Bring up my terminal.",
        "Open the system terminal.",
        "Show a terminal window.",
        "Launch a shell for me.",
        "Start the console application.",
        "Display the command line.",
        "Open a terminal on the desktop.",
        "Bring up the command line now.",
        "Start a new terminal window.",
        "Launch my shell application.",
        "Show the system terminal.",
        "Open the command console now.",
        "Start a command line window.",
        "Bring up the shell terminal.",
        "Launch a new console window.",
        "Display the terminal on screen.",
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
        "Please lock my computer now.",
        "Start the screen lock.",
        "Lock this desktop session.",
        "Secure the workstation.",
        "Activate session locking.",
        "Put my computer on the lock screen.",
        "Lock the current session.",
        "Please secure the display.",
        "Lock my desktop now.",
        "Enable the lock screen.",
        "Secure this computer.",
        "Lock the workstation screen.",
        "Start the desktop lock.",
        "Please lock the display.",
        "Protect my session by locking it.",
        "Switch to the lock screen.",
        "Lock the active desktop.",
        "Secure the current session.",
        "Enable screen locking.",
        "Lock this machine.",
        "Please lock my desktop session.",
        "Put my workstation into locked mode.",
        "Lock the computer display now.",
        "Secure the screen immediately.",
        "Start the session lock screen.",
        "Lock the desktop display.",
        "Please secure my workstation.",
        "Switch my computer to the lock screen.",
        "Lock the active session now.",
        "Enable the screen lock.",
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
        "Shut my computer down now.",
        "Power off this machine.",
        "Please turn off the system.",
        "I want to shut down the PC.",
        "Stop the computer by powering it off.",
        "Shut down my workstation.",
        "Turn this system off.",
        "Please power down my computer.",
        "End the session and shut down.",
        "Switch off the computer.",
        "Power down the workstation.",
        "I need to shut the PC down.",
        "Please shut this machine off.",
        "Turn off the system now.",
        "Shut down this computer.",
        "Power off my workstation.",
        "I want the computer switched off.",
        "Please shut down the system now.",
        "Switch my PC off.",
        "End computer operation and power off.",
        "Please switch off the computer.",
        "I want to shut down this machine.",
        "Power off my workstation now.",
        "Shut down my desktop system.",
        "Turn the PC off completely.",
        "Please stop and power down the system.",
        "Switch the machine off now.",
        "I want to power down my PC.",
        "Shut the workstation down.",
        "Turn off this desktop.",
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
        "Restart my computer now.",
        "Please reboot this machine.",
        "I need to restart the PC.",
        "Reboot the workstation.",
        "Restart the computer system.",
        "Please restart my machine.",
        "Power cycle this system.",
        "Reboot my computer now.",
        "I want to reboot the PC.",
        "Restart this workstation.",
        "Please power cycle the computer.",
        "Start the computer again.",
        "Reboot the system now.",
        "Restart my machine.",
        "Please restart this system.",
        "I need a system reboot.",
        "Reboot the computer for me.",
        "Restart the workstation now.",
        "Please reboot my PC.",
        "Power cycle my computer.",
        "Please reboot my workstation.",
        "Restart the desktop system now.",
        "I want to reboot this machine.",
        "Power cycle my workstation now.",
        "Please restart the computer system.",
        "Reboot the PC right away.",
        "Start my computer again.",
        "Restart the desktop now.",
        "Please reboot my machine.",
        "Power cycle the system.",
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
    prompt_offset: usize,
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
    println!("HUMAN_AUDIO_REVIEW_REQUIRED=YES");
    println!("IMPORTANT=Only record your own voice or voices with explicit consent.");

    let mut recorded = 0usize;

    for (label_id, label) in LABELS.iter().enumerate() {
        println!();
        println!("CLASS {label_id}: {label}");
        let completed = completed_samples_for_label(
            &manifest,
            &args.speaker_id,
            &args.session_id,
            &args.split,
            label,
            label_id,
            args.samples_per_class,
        )?;
        if completed > 0 {
            println!("RESUME_SKIPPED={completed} already accepted samples for {label}");
        }
        for sample_index in completed..args.samples_per_class {
            println!(
                "Recording {}/{} for {label}.",
                sample_index + 1,
                args.samples_per_class
            );
            let prompt = PROMPTS[label_id][args.prompt_offset + sample_index];
            println!("Say this phrase naturally: {prompt}");
            let mut accepted_sample = None;
            for attempt in 1..=3 {
                let segment = match record_one_utterance() {
                    Ok(segment) => segment,
                    Err(error)
                        if error.contains("no complete speech segment")
                            || error.contains("utterance exceeded") =>
                    {
                        eprintln!("RETRY={attempt}/3 ERROR={error}");
                        continue;
                    }
                    Err(error) => return Err(error),
                };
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
                write_wav(&output_path, &segment, &root)?;
                let approved = match review_recording(&output_path) {
                    Ok(approved) => approved,
                    Err(error) => {
                        let _ = fs::remove_file(&output_path);
                        return Err(error);
                    }
                };
                match approved {
                    true => {
                        accepted_sample = Some((sample_id, relative_path));
                        break;
                    }
                    false => {
                        let _ = fs::remove_file(&output_path);
                        eprintln!("RETAKE={attempt}/3 The recording was not approved.");
                    }
                }
            }
            let (sample_id, relative_path) = accepted_sample.ok_or_else(|| {
                "three recording attempts were not accepted; resume the corpus collector".to_owned()
            })?;
            let transcript = prompt.to_owned();
            if let Err(error) = append_manifest(
                &manifest,
                ManifestEntry {
                    sample_id: &sample_id,
                    speaker_id: &args.speaker_id,
                    session_id: &args.session_id,
                    split: &args.split,
                    label,
                    transcript: &transcript,
                    audio_path: &relative_path,
                    source_id: &format!("owner-recording-{}", args.session_id),
                    license_id: &args.license_id,
                    consent_scope: &args.consent_scope,
                },
            ) {
                let _ = fs::remove_file(root.join(&relative_path));
                return Err(error);
            }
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

fn completed_samples_for_label(
    manifest: &Path,
    speaker_id: &str,
    session_id: &str,
    split: &str,
    label: &str,
    label_id: usize,
    samples_per_class: usize,
) -> Result<usize, String> {
    let contents = fs::read_to_string(manifest)
        .map_err(|error| format!("cannot inspect manifest for resume: {error}"))?;
    let mut seen = vec![false; samples_per_class];
    let prefix = format!("{session_id}-{label_id:02}-");
    for (line_number, line) in contents.lines().enumerate().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10
            || fields[1] != speaker_id
            || fields[2] != session_id
            || fields[3] != split
            || fields[4] != label
        {
            continue;
        }
        let suffix = fields[0].strip_prefix(&prefix).ok_or_else(|| {
            format!(
                "manifest line {} has an invalid sample ID for this session",
                line_number + 1
            )
        })?;
        let index_text = suffix.split('-').next().ok_or_else(|| {
            format!(
                "manifest line {} has a malformed sample ID",
                line_number + 1
            )
        })?;
        let index: usize = index_text.parse().map_err(|_| {
            format!(
                "manifest line {} has a malformed sample index",
                line_number + 1
            )
        })?;
        if index >= samples_per_class || seen[index] {
            return Err(format!(
                "manifest contains an out-of-range or duplicate sample for {label}"
            ));
        }
        seen[index] = true;
    }
    let completed = seen.iter().take_while(|present| **present).count();
    if seen.iter().skip(completed).any(|present| *present) {
        return Err(format!(
            "manifest samples for {label} are not contiguous; refusing unsafe resume"
        ));
    }
    Ok(completed)
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut dataset_root = None;
    let mut speaker_id = None;
    let mut session_id = None;
    let mut split = None;
    let mut samples_per_class = 10usize;
    let mut prompt_offset = None;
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
            "--prompt-offset" => {
                prompt_offset = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--prompt-offset must be an integer".to_owned())?,
                )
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
    let prompt_offset = prompt_offset.unwrap_or(match split.as_str() {
        "train" => 0,
        "validation" => 20,
        "test" => 30,
        _ => unreachable!("split was validated"),
    });
    if ![0, 10, 20, 30].contains(&prompt_offset)
        || prompt_offset + samples_per_class > PROMPTS[0].len()
    {
        return Err(
            "--prompt-offset must be 0, 10, 20 or 30 and fit the 40-phrase prompt bank".into(),
        );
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
        prompt_offset,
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
    value.trim().replace(['\t', '\r', '\n'], " ")
}

fn record_one_utterance() -> Result<SpeechSegment, String> {
    let config = CaptureConfig {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        queue_chunks: 32,
    };
    let capture = PipeWireCapture::start(config)
        .map_err(|error| format!("PipeWire capture could not start: {error}"))?;
    println!("LISTENING=YES");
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
                    println!("LISTENING=NO");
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

fn parse_review_response(response: &str) -> Result<bool, String> {
    match response.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(true),
        "r" | "retry" => Ok(false),
        _ => Err("recording review requires y/yes or r/retry; no sample was accepted".into()),
    }
}

fn review_recording(path: &Path) -> Result<bool, String> {
    let status = Command::new("pw-play")
        .arg(path)
        .status()
        .map_err(|error| format!("cannot play recording for review with pw-play: {error}"))?;
    if !status.success() {
        return Err(format!("pw-play failed during recording review: {status}"));
    }
    println!("REVIEW_REQUIRED=Listen to the playback and verify it matches the displayed phrase.");
    println!("Type y to accept this real recording, or r to record it again:");
    let mut response = String::new();
    io::stdin()
        .read_line(&mut response)
        .map_err(|error| format!("cannot read recording review decision: {error}"))?;
    parse_review_response(&response)
}

fn ensure_manifest(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(
                    "manifest must be a regular file, not a symlink or special file".into(),
                );
            }
            let text = fs::read_to_string(path)
                .map_err(|error| format!("cannot read existing manifest: {error}"))?;
            if text.lines().next() != Some(MANIFEST_HEADER) {
                return Err(
                    "existing manifest header does not match the current ten-column schema".into(),
                );
            }
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("cannot secure existing manifest: {error}"))?;
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
                .map_err(|error| format!("cannot securely create manifest: {error}"))?;
            file.write_all(format!("{MANIFEST_HEADER}\n").as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|error| format!("cannot write manifest: {error}"))
        }
        Err(error) => Err(format!("cannot inspect manifest: {error}")),
    }
}

struct ManifestEntry<'a> {
    sample_id: &'a str,
    speaker_id: &'a str,
    session_id: &'a str,
    split: &'a str,
    label: &'a str,
    transcript: &'a str,
    audio_path: &'a Path,
    source_id: &'a str,
    license_id: &'a str,
    consent_scope: &'a str,
}

fn append_manifest(manifest: &Path, entry: ManifestEntry<'_>) -> Result<(), String> {
    let ManifestEntry {
        sample_id,
        speaker_id,
        session_id,
        split,
        label,
        transcript,
        audio_path,
        source_id,
        license_id,
        consent_scope,
    } = entry;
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

fn write_wav(path: &Path, segment: &SpeechSegment, dataset_root: &Path) -> Result<(), String> {
    if segment.sample_rate == 0 || segment.samples.is_empty() {
        return Err("VAD returned an empty or invalid speech segment".into());
    }
    if let Some(parent) = path.parent() {
        let relative_parent = parent
            .strip_prefix(dataset_root)
            .map_err(|_| "audio path is not inside the dataset root")?;
        let mut cursor = dataset_root.to_path_buf();
        for component in relative_parent.components() {
            cursor.push(component.as_os_str());
            match fs::symlink_metadata(&cursor) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err("audio directory must not contain symlinks".into());
                }
                Ok(metadata) if !metadata.is_dir() => {
                    return Err("audio path component is not a directory".into());
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                Err(error) => return Err(format!("cannot inspect audio path: {error}")),
            }
        }
        let mut directory_builder = fs::DirBuilder::new();
        directory_builder
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .map_err(|error| format!("cannot create private audio directory: {error}"))?;
        let canonical_parent = fs::canonicalize(parent)
            .map_err(|error| format!("cannot resolve audio directory: {error}"))?;
        if !canonical_parent.starts_with(dataset_root) {
            return Err("audio directory resolves outside the private dataset root".into());
        }
        let audio_root = dataset_root.join("audio");
        let mut directory = parent.to_path_buf();
        loop {
            if !directory.starts_with(&audio_root) {
                break;
            }
            let metadata = fs::symlink_metadata(&directory)
                .map_err(|error| format!("cannot inspect audio directory: {error}"))?;
            if metadata.file_type().is_symlink() {
                return Err("audio directory must not contain symlinks".into());
            }
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                .map_err(|error| format!("cannot secure audio directory: {error}"))?;
            if directory == audio_root {
                break;
            }
            if !directory.pop() {
                return Err("audio directory hierarchy is invalid".into());
            }
        }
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
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("cannot securely create WAV: {error}"))?;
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{ensure_manifest, parse_review_response, write_wav, PROMPTS};
    use zero_audio_features::SpeechSegment;

    #[test]
    fn recording_prompt_blocks_are_disjoint_for_every_class() {
        for class_prompts in PROMPTS {
            let blocks = [
                &class_prompts[0..10],
                &class_prompts[10..20],
                &class_prompts[20..30],
                &class_prompts[30..40],
            ];
            for (left, left_block) in blocks.iter().enumerate() {
                let left_set: HashSet<&str> = left_block.iter().copied().collect();
                for right_block in blocks.iter().skip(left + 1) {
                    assert!(right_block.iter().all(|phrase| !left_set.contains(phrase)));
                }
            }
        }
    }

    #[test]
    fn recording_review_requires_explicit_acceptance_or_retry() {
        assert!(parse_review_response("y").unwrap());
        assert!(parse_review_response(" YES ").unwrap());
        assert!(!parse_review_response("r").unwrap());
        assert!(!parse_review_response("retry").unwrap());
        assert!(parse_review_response("maybe").is_err());
    }

    #[test]
    fn recordings_and_manifest_are_private_and_reject_symlink_paths() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("zero-recorder-test-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();

        let manifest = root.join("manifest.tsv");
        ensure_manifest(&manifest).unwrap();
        assert_eq!(
            fs::metadata(&manifest).unwrap().permissions().mode() & 0o777,
            0o600
        );

        let segment = SpeechSegment {
            sample_rate: 16_000,
            samples: vec![0.0; 160],
        };
        let audio = root.join("audio/session/show_time/sample.wav");
        write_wav(&audio, &segment, &root).unwrap();
        assert_eq!(
            fs::metadata(&audio).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(root.join("audio"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );

        let outside = root.join("outside");
        fs::create_dir(&outside).unwrap();
        symlink(&outside, root.join("audio/escape")).unwrap();
        let escaped_audio = root.join("audio/escape/label/escape.wav");
        assert!(write_wav(&escaped_audio, &segment, &root).is_err());
        assert!(!outside.join("label").exists());

        let target = root.join("manifest-target.tsv");
        fs::write(&target, format!("{}\n", super::MANIFEST_HEADER)).unwrap();
        let manifest_link = root.join("manifest-link.tsv");
        symlink(&target, &manifest_link).unwrap();
        assert!(ensure_manifest(&manifest_link).is_err());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_command_class_has_forty_unique_prompt_phrases() {
        assert!(PROMPTS.iter().all(|phrases| phrases.len() == 40));
        let all_phrases: HashSet<&str> = PROMPTS
            .iter()
            .flat_map(|class_prompts| class_prompts.iter().copied())
            .collect();
        assert_eq!(all_phrases.len(), 360);
    }
}
