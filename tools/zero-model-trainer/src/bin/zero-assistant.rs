use std::env;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use zero_audio_capture::{CaptureConfig, PipeWireCapture};
use zero_audio_features::{
    extract_log_mel, prepare_mono, AudioConfig, VadConfig, VoiceActivityDetector,
};
use zero_core::{
    execute_decision, CommandRouter, DispatchDecision, ExecutionOutcome, Intent,
};
use zero_iree_runtime::{PhoenixIreeBackend, PhoenixIreeRuntime};
use zero_linux_skills::{LinuxSkillExecutor, ProcessRunner, SystemProcessRunner};
use zero_npu_contract::ClassId;
use zero_runtime_contract::{ModelContract, ModelOutput, PHOENIX_TARGET};

const SAMPLE_RATE: u32 = 48_000;
const FEATURE_FRAMES: usize = 256;
const TEMPORAL_BINS: usize = 32;
const MEL_BANDS: usize = 40;
const INPUT_FEATURES: usize = TEMPORAL_BINS * MEL_BANDS;
const CLASS_COUNT: u16 = 9;
const SILENCE_LOG_FLOOR: f32 = -23.025_85;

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
        queue_chunks: 32,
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
    let stdin = io::stdin();
    let mut input = stdin.lock();

    println!("ZERO_ASSISTANT=READY");
    println!("NPU_TARGET=Phoenix_XDNA1");
    println!("ENTRY_POINT={}", contract.entry_point);
    println!("INPUT_FEATURES={INPUT_FEATURES}");
    println!("CLASS_COUNT={CLASS_COUNT}");
    println!("HOST_ARGMAX=NOT_PERFORMED");
    println!("HOST_CONFIDENCE=NOT_PERFORMED");
    println!("POWER_ACTIONS_REQUIRE_TYPED_CONFIRMATION=YES");
    println!("Press Ctrl+C to stop.");

    loop {
        let chunk = capture
            .read_chunk_timeout(Duration::from_millis(500))
            .map_err(|error| format!("PipeWire capture failed: {error}"))?;
        let Some(chunk) = chunk else {
            continue;
        };
        let segments = vad
            .push_samples(&chunk)
            .map_err(|error| format!("voice activity detection failed: {error}"))?;
        for segment in segments {
            process_segment(
                &segment.samples,
                segment.sample_rate,
                &mut backend,
                &mut router,
                &mut executor,
                &mut input,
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
    input: &mut impl BufRead,
) -> Result<(), String> {
    let config = AudioConfig::default();
    let mono = prepare_mono(samples, sample_rate, 1, &config)
        .map_err(|error| format!("audio preprocessing failed: {error}"))?;
    let tensor = extract_log_mel(&mono, &config)
        .map_err(|error| format!("log-Mel extraction failed: {error}"))?;
    if tensor.frames > FEATURE_FRAMES {
        println!("AUDIO_REJECTED=UTTERANCE_TOO_LONG");
        speak_feedback(executor, "Please repeat that more briefly.");
        return Ok(());
    }
    let features = tensor
        .pool_to_bins(FEATURE_FRAMES, TEMPORAL_BINS, SILENCE_LOG_FLOOR)
        .map_err(|error| format!("feature pooling failed: {error}"))?;
    if features.len() != INPUT_FEATURES {
        return Err("fixed audio feature contract returned an invalid vector".into());
    }

    let class_id = backend
        .run_model(&features)
        .map_err(|error| format!("Phoenix NPU inference failed: {error}"))?;
    println!("NPU_CLASS_ID={}", class_id.0);
    let decision = router.route_class_id(class_id);

    match decision {
        DispatchDecision::NeedsConfirmation(intent) => {
            let prompt = match intent {
                Intent::Shutdown => "Please type confirm shutdown to power off, or cancel.",
                Intent::Restart => "Please type confirm restart to reboot, or cancel.",
                _ => "This action requires confirmation. Type cancel.",
            };
            println!("CONFIRMATION_REQUIRED={intent:?}");
            speak_feedback(executor, prompt);
            println!("{prompt}");
            let mut response = String::new();
            input
                .read_line(&mut response)
                .map_err(|error| format!("confirmation input failed: {error}"))?;
            let expected = match intent {
                Intent::Shutdown => "confirm shutdown",
                Intent::Restart => "confirm restart",
                _ => "",
            };
            if response.trim() == expected {
                let confirmed = router.confirm(intent);
                dispatch(confirmed, executor);
            } else {
                router.cancel();
                println!("ACTION_CANCELLED=YES");
                speak_feedback(executor, "Action cancelled.");
            }
        }
        other => dispatch(other, executor),
    }
    Ok(())
}

fn dispatch(
    decision: DispatchDecision,
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
) {
    match execute_decision(decision, executor) {
        Ok(ExecutionOutcome::Executed(intent)) => {
            let output = executor
                .last_status()
                .and_then(|status| status.output.as_deref());
            let feedback = match intent {
                Intent::ShowTime => format!("The time is {}.", output.unwrap_or("unavailable")),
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
            if let Some(output) = output {
                println!("SKILL_OUTPUT={output}");
            }
            speak_feedback(executor, &feedback);
        }
        Ok(ExecutionOutcome::AwaitingConfirmation(intent)) => {
            println!("CONFIRMATION_REQUIRED={intent:?}");
        }
        Ok(ExecutionOutcome::Rejected) => {
            println!("COMMAND_REJECTED=YES");
            speak_feedback(executor, "I did not understand that command.");
        }
        Err(error) => {
            eprintln!("SKILL_EXECUTION=FAIL_CLOSED");
            eprintln!("SKILL_ERROR={}", error.message);
            speak_feedback(executor, "The command could not be completed.");
        }
    }
}

fn speak_feedback(
    executor: &mut LinuxSkillExecutor<SystemProcessRunner>,
    message: &str,
) {
    let runner = executor.runner_mut();
    for program in ["spd-say", "espeak-ng"] {
        if runner.program_exists(program) {
            let _ = runner.spawn(program, &[message]);
            return;
        }
    }
    println!("AUDIO_FEEDBACK=UNAVAILABLE");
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
    let _ = Path::new(&vmfb);
    Ok(Args {
        vmfb,
        normalization,
        entry_point,
    })
}
