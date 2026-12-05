use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use zero_audio_capture::{CaptureConfig, PipeWireCapture};
use zero_audio_features::{VadConfig, VoiceActivityDetector};
use zero_core::{execute_decision, CommandRouter, DispatchDecision, ExecutionOutcome, Intent};
use zero_iree_runtime::PhoenixIreeRuntime;
use zero_linux_skills::{LinuxSkillExecutor, ProcessRunner, SystemProcessRunner};
use zero_model_trainer::audio::extract_fixed_features_from_capture;
use zero_npu_contract::NpuModelRunner;
use zero_runtime_contract::{ModelContract, ModelOutput, PhoenixIreeBackend, PHOENIX_TARGET};

const SAMPLE_RATE: u32 = 48_000;
const INPUT_FEATURES: usize = 1_280;
const CLASS_COUNT: u16 = 9;

struct Args {
    vmfb: PathBuf,
    normalization: PathBuf,
    entry_point: String,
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
    let contract = ModelContract {
        target: PHOENIX_TARGET.to_owned(),
        entry_point: args.entry_point,
        input_feature_count: INPUT_FEATURES as u32,
        class_count: CLASS_COUNT,
        output: ModelOutput::NpuSelectedClassId,
        learned_ops_on_npu: true,
        normalization_on_npu: true,
        confidence_and_rejection_on_npu: true,
        argmax_on_npu: true,
    };
    let mut backend = PhoenixIreeBackend::initialize_with_normalization(
        PhoenixIreeRuntime::new(),
        args.vmfb
            .to_str()
            .ok_or_else(|| "VMFB path is not valid UTF-8".to_owned())?,
        &contract,
        &args.normalization,
    )
    .map_err(|error| format!("Phoenix model initialization failed: {error}"))?;

    let capture = PipeWireCapture::start(CaptureConfig {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        queue_chunks: 512,
    })
    .map_err(|error| format!("PipeWire capture could not start: {error}"))?;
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
    let mut router = CommandRouter::default();
    let mut executor = LinuxSkillExecutor::new(SystemProcessRunner);
    let mut ignore_audio_until = Instant::now();

    println!("ZERO_ASSISTANT=READY");
    println!("NPU_TARGET=Phoenix_XDNA1");
    println!("ENTRY_POINT={}", contract.entry_point);
    println!("INPUT_FEATURES={INPUT_FEATURES}");
    println!("CLASS_COUNT={CLASS_COUNT}");
    println!("HOST_ARGMAX=NOT_PERFORMED");
    println!("HOST_CONFIDENCE=NOT_PERFORMED");
    println!("POWER_ACTIONS_REQUIRE_SPOKEN_CONFIRMATION=YES");
    println!("Press Ctrl+C to stop.");

    loop {
        let chunk = capture
            .read_chunk_timeout(Duration::from_millis(500))
            .map_err(|error| format!("PipeWire capture failed: {error}"))?;
        let Some(chunk) = chunk else {
            continue;
        };
        if Instant::now() < ignore_audio_until {
            continue;
        }
        let segments = vad
            .push_samples(&chunk)
            .map_err(|error| format!("voice activity detection failed: {error}"))?;
        for segment in segments {
            if Instant::now() < ignore_audio_until {
                break;
            }
            process_segment(
                &segment.samples,
                segment.sample_rate,
                &mut backend,
                &mut router,
                &mut executor,
                &mut ignore_audio_until,
            )?;
        }
    }
}

fn process_segment(
    samples: &[f32],
    sample_rate: u32,
    backend: &mut PhoenixIreeBackend<PhoenixIreeRuntime>,
    router: &mut CommandRouter,
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    ignore_audio_until: &mut Instant,
) -> Result<(), String> {
    let features = match extract_fixed_features_from_capture(samples, sample_rate, 1) {
        Ok(features) => features,
        Err(error) => {
            println!("AUDIO_REJECTED={error}");
            speak_feedback(executor, "Please repeat that command.", ignore_audio_until);
            return Ok(());
        }
    };
    if features.len() != INPUT_FEATURES {
        return Err("fixed audio feature contract returned an invalid vector".into());
    }

    let class_id = backend
        .run_model(&features)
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
            speak_feedback(executor, prompt, ignore_audio_until);
            println!("{prompt}");
        }
        DispatchDecision::ConfirmationMismatch => {
            println!("ACTION_CANCELLED=CONFIRMATION_MISMATCH");
            speak_feedback(
                executor,
                "Confirmation did not match. Action cancelled.",
                ignore_audio_until,
            );
        }
        DispatchDecision::ConfirmationExpired => {
            println!("ACTION_CANCELLED=CONFIRMATION_EXPIRED");
            speak_feedback(
                executor,
                "Confirmation expired. Please repeat the command.",
                ignore_audio_until,
            );
        }
        other => dispatch(other, executor, ignore_audio_until),
    }
    Ok(())
}

fn dispatch(
    decision: DispatchDecision,
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    ignore_audio_until: &mut Instant,
) {
    match execute_decision(decision, executor) {
        Ok(ExecutionOutcome::Executed(intent)) => {
            let output = executor
                .last_status()
                .and_then(|status| status.output.clone());
            let feedback = match intent {
                Intent::ShowTime => format!(
                    "The time is {}.",
                    output.as_deref().unwrap_or("unavailable")
                ),
                Intent::MediaPlayPause => "Media playback toggled.".into(),
                Intent::VolumeUp => "Volume increased.".into(),
                Intent::VolumeDown => "Volume decreased.".into(),
                Intent::OpenTerminal => "Opening terminal.".into(),
                Intent::LockScreen => "Locking the session.".into(),
                Intent::Shutdown => "Powering off.".into(),
                Intent::Restart => "Restarting.".into(),
                Intent::Unknown => "Unknown command.".into(),
            };
            println!("SKILL_EXECUTED={intent:?}");
            if let Some(output) = output.as_deref() {
                println!("SKILL_OUTPUT={output}");
            }
            speak_feedback(executor, &feedback, ignore_audio_until);
        }
        Ok(ExecutionOutcome::AwaitingConfirmation(intent)) => {
            println!("CONFIRMATION_REQUIRED={intent:?}");
        }
        Ok(ExecutionOutcome::Rejected) => {
            println!("COMMAND_REJECTED=YES");
            speak_feedback(
                executor,
                "I did not understand that command.",
                ignore_audio_until,
            );
        }
        Err(error) => {
            eprintln!("SKILL_EXECUTION=FAIL_CLOSED");
            eprintln!("SKILL_ERROR={}", error.message);
            speak_feedback(
                executor,
                "The command could not be completed.",
                ignore_audio_until,
            );
        }
    }
}

fn speak_feedback(
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    message: &str,
    ignore_audio_until: &mut Instant,
) {
    let runner = executor.runner_mut();
    for program in ["spd-say", "espeak-ng"] {
        if runner.program_exists(program) && runner.spawn(program, &[message]).is_ok() {
            *ignore_audio_until = Instant::now() + Duration::from_secs(4);
            return;
        }
    }

    if let Ok(beep_path) = write_feedback_beep() {
        let path_text = beep_path.to_string_lossy().into_owned();
        for program in ["pw-play", "aplay"] {
            if runner.program_exists(program) && runner.run(program, &[&path_text]).is_ok() {
                let _ = std::fs::remove_file(&beep_path);
                *ignore_audio_until = Instant::now() + Duration::from_secs(1);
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
    std::fs::write(&path, wav).map_err(|error| format!("cannot create feedback tone: {error}"))?;
    Ok(path)
}

fn parse_args() -> Result<Args, String> {
    let mut values = env::args().skip(1);
    let mut vmfb = None;
    let mut normalization = None;
    let mut entry_point = "module.zero_command_classifier".to_owned();

    while let Some(flag) = values.next() {
        let value = values
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--vmfb" => vmfb = Some(PathBuf::from(value)),
            "--normalization" => normalization = Some(PathBuf::from(value)),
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
    Ok(Args {
        vmfb,
        normalization,
        entry_point,
    })
}
