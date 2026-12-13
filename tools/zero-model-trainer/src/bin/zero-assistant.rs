use std::env;
use std::fs::OpenOptions;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use zero_audio_capture::{CaptureConfig, PipeWireCapture};
use zero_audio_features::{SpeechSegment, VadConfig, VoiceActivityDetector};
use zero_core::{execute_decision, CommandRouter, DispatchDecision, ExecutionOutcome, Intent};
use zero_linux_skills::{LinuxSkillExecutor, ProcessRunner, SystemProcessRunner};
use zero_model_trainer::acceptance::{EvidencePaths, VerifiedEvidence};
use zero_model_trainer::audio::{extract_fixed_features_from_capture, INPUTS};
use zero_model_trainer::execution_mode::{
    authorize_execution, default_dry_run, parse_flag as parse_execution_mode_flag,
};
use zero_model_trainer::npu_ipc::NpuWorkerClient;

const SAMPLE_RATE: u32 = 48_000;
const INPUT_FEATURES: usize = INPUTS;
const CLASS_COUNT: u16 = 9;

struct Args {
    vmfb: PathBuf,
    normalization: PathBuf,
    entry_point: String,
    dry_run: bool,
    /// Present only in live mode: proof that this process verified the
    /// acceptance evidence itself.
    live_evidence: Option<VerifiedEvidence>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_ASSISTANT=FAIL_CLOSED");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let worker_executable = env::current_exe()
        .map_err(|error| format!("cannot locate ZERO assistant executable: {error}"))?
        .with_file_name("zero-npu-worker");
    // In live mode, pass the exact already-verified open inodes to the worker
    // through the assistant's procfs fd links. Do not resolve the original
    // artifact path a second time after authorization.
    let (worker_vmfb, worker_normalization) = match &args.live_evidence {
        Some(evidence) => evidence.worker_artifact_paths(),
        None => (args.vmfb.clone(), args.normalization.clone()),
    };
    let mut backend = NpuWorkerClient::spawn(
        &worker_executable,
        &worker_vmfb,
        &worker_normalization,
        &args.entry_point,
        INPUT_FEATURES,
        CLASS_COUNT,
        args.live_evidence
            .as_ref()
            .map(|evidence| (evidence.vmfb_sha256(), evidence.normalization_sha256())),
    )
    .map_err(|error| format!("Phoenix NPU worker initialization failed: {error}"))?;

    let mut router = CommandRouter::default();
    let mut executor = LinuxSkillExecutor::new(SystemProcessRunner);
    let stdin = io::stdin();
    let mut input = stdin.lock();

    println!("ZERO_ASSISTANT=READY");
    println!("NPU_TARGET=Phoenix_XDNA1");
    println!("NPU_WORKER=READY");
    println!("ENTRY_POINT={}", args.entry_point);
    println!("INPUT_FEATURES={INPUT_FEATURES}");
    println!("CLASS_COUNT={CLASS_COUNT}");
    println!("HOST_ARGMAX=NOT_PERFORMED");
    println!("HOST_CONFIDENCE=NOT_PERFORMED");
    println!("POWER_ACTIONS_REQUIRE_SPOKEN_CONFIRMATION=YES");
    println!("INPUT_MODE=PUSH_TO_TALK");
    println!(
        "EXECUTION_MODE={}",
        if args.dry_run { "DRY_RUN" } else { "LIVE" }
    );
    if let Some(evidence) = &args.live_evidence {
        println!("LIVE_EVIDENCE=VERIFIED_IN_PROCESS");
        println!("LIVE_EVIDENCE_VMFB_SHA256={}", evidence.vmfb_sha256());
        println!(
            "LIVE_EVIDENCE_NORMALIZATION_SHA256={}",
            evidence.normalization_sha256()
        );
        println!("LIVE_EVIDENCE_SAMPLE_COUNT={}", evidence.sample_count());
    }
    println!("Press Enter, then speak one command. Type q and Enter to stop.");

    loop {
        print!("ZERO> ");
        io::stdout()
            .flush()
            .map_err(|error| format!("cannot flush command prompt: {error}"))?;
        let mut trigger = String::new();
        if input
            .read_line(&mut trigger)
            .map_err(|error| format!("cannot read push-to-talk trigger: {error}"))?
            == 0
        {
            break;
        }
        if matches!(
            trigger.trim().to_ascii_lowercase().as_str(),
            "q" | "quit" | "exit"
        ) {
            break;
        }
        let Some(segment) = capture_command()? else {
            println!("VOICE_COMMAND=NO_SPEECH_DETECTED");
            continue;
        };
        process_segment(
            &segment.samples,
            segment.sample_rate,
            &mut backend,
            &mut router,
            &mut executor,
            args.dry_run,
        )?;
    }
    println!("ZERO_ASSISTANT=STOPPED");
    Ok(())
}

fn capture_command() -> Result<Option<SpeechSegment>, String> {
    let mut capture = Some(
        PipeWireCapture::start(CaptureConfig {
            sample_rate: SAMPLE_RATE,
            channels: 1,
            queue_chunks: 32,
        })
        .map_err(|error| format!("PipeWire capture could not start: {error}"))?,
    );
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
    let started = Instant::now();
    println!("LISTENING=YES");

    loop {
        if started.elapsed() > Duration::from_secs(10) {
            if let Some(capture) = capture.take() {
                capture
                    .stop()
                    .map_err(|error| format!("PipeWire stop failed: {error}"))?;
            }
            println!("LISTENING=NO");
            return Ok(None);
        }
        let chunk = capture
            .as_ref()
            .expect("capture remains active")
            .read_chunk_timeout(Duration::from_millis(250))
            .map_err(|error| format!("PipeWire capture failed: {error}"))?;
        let Some(chunk) = chunk else {
            continue;
        };
        let segments = vad
            .push_samples(&chunk)
            .map_err(|error| format!("voice activity detection failed: {error}"))?;
        if let Some(segment) = segments.into_iter().next() {
            if let Some(capture) = capture.take() {
                capture
                    .stop()
                    .map_err(|error| format!("PipeWire stop failed: {error}"))?;
            }
            println!("LISTENING=NO");
            return Ok(Some(segment));
        }
    }
}

fn process_segment(
    samples: &[f32],
    sample_rate: u32,
    backend: &mut NpuWorkerClient,
    router: &mut CommandRouter,
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    dry_run: bool,
) -> Result<(), String> {
    let features = match extract_fixed_features_from_capture(samples, sample_rate, 1) {
        Ok(features) => features,
        Err(error) => {
            println!("AUDIO_REJECTED={error}");
            play_feedback_beep(executor, "Please repeat that command.");
            return Ok(());
        }
    };
    if features.len() != INPUT_FEATURES {
        return Err("fixed audio feature contract returned an invalid vector".into());
    }

    let class_id = backend
        .infer(&features)
        .map_err(|error| format!("Phoenix NPU inference failed: {error}"))?;
    println!("NPU_CLASS_ID={}", class_id.0);
    let decision = if router.pending_intent().is_some() {
        let recognized_intent = zero_core::resolve_class(class_id).intent;
        println!("SPOKEN_CONFIRMATION_CLASS={:?}", recognized_intent);
        router.confirm(recognized_intent)
    } else {
        router.route_class_id(class_id)
    };

    match decision {
        DispatchDecision::NeedsConfirmation(intent) => {
            let prompt = match intent {
                Intent::Shutdown => "Say shutdown again within 15 seconds to confirm power off. Any other command cancels.",
                Intent::Restart => "Say restart again within 15 seconds to confirm reboot. Any other command cancels.",
                _ => "Say the exact action again within 15 seconds to confirm.",
            };
            println!("CONFIRMATION_REQUIRED={intent:?}");
            play_feedback_beep(executor, prompt);
        }
        DispatchDecision::ConfirmationMismatch => {
            println!("ACTION_CANCELLED=CONFIRMATION_MISMATCH");
            play_feedback_beep(executor, "Confirmation did not match. Action cancelled.");
        }
        DispatchDecision::ConfirmationExpired => {
            println!("ACTION_CANCELLED=CONFIRMATION_EXPIRED");
            play_feedback_beep(executor, "Confirmation expired. Please repeat the command.");
        }
        other => dispatch(other, executor, dry_run),
    }
    Ok(())
}

fn dispatch(
    decision: DispatchDecision,
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    dry_run: bool,
) {
    if dry_run {
        match decision {
            DispatchDecision::Dispatch(authorized) => {
                println!("DRY_RUN_ACTION={:?}", authorized.intent());
                play_feedback_beep(
                    executor,
                    "Command recognized. No system action was executed.",
                );
            }
            DispatchDecision::RejectedUnknown => println!("DRY_RUN_REJECTED=UNKNOWN"),
            DispatchDecision::ConfirmationMismatch => println!("DRY_RUN_CONFIRMATION=MISMATCH"),
            DispatchDecision::ConfirmationExpired => println!("DRY_RUN_CONFIRMATION=EXPIRED"),
            DispatchDecision::NoPendingConfirmation => println!("DRY_RUN_CONFIRMATION=NONE"),
            DispatchDecision::Cancelled => println!("DRY_RUN_ACTION=CANCELLED"),
            DispatchDecision::NeedsConfirmation(intent) => {
                println!("DRY_RUN_CONFIRMATION_REQUIRED={intent:?}");
            }
        }
        return;
    }
    match execute_decision(decision, executor) {
        Ok(ExecutionOutcome::Executed(intent)) => {
            println!("ACTION_EXECUTED={intent:?}");
            let feedback = match intent {
                Intent::ShowTime => "The current time is displayed.",
                Intent::MediaPlayPause => "Media playback state changed.",
                Intent::VolumeUp => "Volume increased.",
                Intent::VolumeDown => "Volume decreased.",
                Intent::OpenTerminal => "Terminal opened.",
                Intent::LockScreen => "Locking the session.",
                Intent::Shutdown => "Shutting down.",
                Intent::Restart => "Restarting.",
                Intent::Unknown => "Unknown command.",
            };
            play_feedback_beep(executor, feedback);
        }
        Ok(ExecutionOutcome::AwaitingConfirmation(intent)) => {
            println!("ACTION_AWAITING_CONFIRMATION={intent:?}");
        }
        Ok(ExecutionOutcome::Rejected) => {
            println!("ACTION_REJECTED=YES");
            play_feedback_beep(executor, "I did not understand that command.");
        }
        Err(error) => {
            println!("ACTION_FAILED={}", error.message);
            play_feedback_beep(executor, "The command could not be completed.");
        }
    }
}

fn play_feedback_beep(executor: &mut LinuxSkillExecutor<SystemProcessRunner>, _message: &str) {
    let runner = executor.runner_mut();
    if let Ok(beep_path) = write_feedback_beep() {
        let path_text = beep_path.to_string_lossy().into_owned();
        for program in ["pw-play", "aplay"] {
            if runner.program_exists(program) && runner.run(program, &[&path_text]).is_ok() {
                let _ = std::fs::remove_file(&beep_path);
                return;
            }
        }
        let _ = std::fs::remove_file(beep_path);
    }
    println!("AUDIO_FEEDBACK=UNAVAILABLE");
}

fn write_feedback_beep() -> Result<PathBuf, String> {
    let sample_rate = 48_000u32;
    let sample_count = sample_rate / 5;
    let data_size = sample_count * 2;
    let mut wav = Vec::with_capacity(44 + data_size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());

    for index in 0..sample_count {
        let ramp = 240.0f32;
        let envelope = ((index as f32 / ramp).min(1.0))
            .min((sample_count - index) as f32 / ramp)
            .max(0.0);
        let phase = std::f32::consts::TAU * 660.0 * index as f32 / sample_rate as f32;
        let sample = (0.16 * envelope * phase.sin() * i16::MAX as f32) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    let path = std::env::temp_dir().join(format!("zero-feedback-{}.wav", std::process::id()));
    // create_new prevents following a pre-created symlink in the shared temp directory.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("cannot securely create feedback tone: {error}"))?;
    if let Err(error) = file.write_all(&wav).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(format!("cannot write feedback tone: {error}"));
    }
    Ok(path)
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut vmfb = None;
    let mut normalization = None;
    let mut evaluation_result = None;
    let mut entry_point = "module.zero_command_classifier".to_owned();
    // Safe by default: direct binary invocation never executes Linux skills.
    let mut dry_run = default_dry_run();
    let mut execution_mode_selected = false;

    while let Some(flag) = values.next() {
        if flag == "--dry-run" || flag == "--live" {
            dry_run = parse_execution_mode_flag(&flag, &mut execution_mode_selected)?;
            continue;
        }
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--normalization" => normalization = Some(PathBuf::from(value)),
            "--evaluation-result" => evaluation_result = Some(PathBuf::from(value)),
            "--entry-point" => entry_point = value,
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    let vmfb = vmfb.ok_or_else(|| "missing --vmfb".to_owned())?;
    let normalization = normalization.ok_or_else(|| "missing --normalization".to_owned())?;
    if !vmfb.is_file() || !normalization.is_file() {
        return Err("VMFB or normalization artifact does not exist".into());
    }
    if entry_point.trim().is_empty() || !entry_point.contains('.') {
        return Err("entry point must be fully qualified".into());
    }
    // Live mode is authorized only by evidence this process verifies and
    // re-derives itself; no environment variable or flag can substitute for it.
    let live_evidence = authorize_execution(
        dry_run,
        evaluation_result
            .as_deref()
            .map(|evaluation_result| EvidencePaths {
                vmfb: &vmfb,
                normalization: &normalization,
                evaluation_result,
            }),
    )?;
    Ok(Args {
        vmfb,
        normalization,
        entry_point,
        dry_run,
        live_evidence,
    })
}
