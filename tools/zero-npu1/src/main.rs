#![forbid(unsafe_code)]

mod actions;
mod model;
mod npu;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use zero_audio_capture::{CaptureConfig, PipeWireCapture};
use zero_audio_features::{VadConfig, VoiceActivityDetector};
use zero_model_trainer::audio::decode_wav;

const SAMPLE_RATE: u32 = 48_000;
const USAGE: &str = "usage:
  zero do <command>          volume up|down|N, brightness up|down|N, open <app>,
                             play, pause, time, lock, shutdown, restart
  zero apps                  list apps that 'open' can start
  zero record <label> [n]    add voice samples (brightness_up, open:firefox, unknown ...)
  zero train [dataset-dir]   train, compile for the NPU and verify on it
  zero listen [--run]        hear one command; without --run nothing is executed
  zero doctor                check what is missing";

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".into())
}

fn data_dir() -> Result<PathBuf, String> {
    Ok(home()?.join(".local/share/zero"))
}

const LAB: &str = "Downloads/zero-npu-lab/phoenix";

/// Looks in the environment, then the Phoenix lab directory, then `PATH`.
fn tool(env: &str, name: &str) -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Some(root) = std::env::var_os(env) {
        candidates.push(PathBuf::from(root).join("bin").join(name));
    }
    let lab = home()?.join(LAB);
    for directory in [
        "iree-install/bin",
        "source/iree-install/bin",
        "source/iree-build/tools",
    ] {
        candidates.push(lab.join(directory).join(name));
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join(name)));
    }
    candidates
        .into_iter()
        .find(|f| f.is_file())
        .ok_or_else(|| format!("{name} not found; set {env} to your IREE install directory"))
}

fn peano_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("PEANO_INSTALL_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let lab = home()?.join(LAB);
    ["peano/llvm-aie", "peano"]
        .iter()
        .map(|d| lab.join(d))
        .find(|d| d.join("bin").is_dir())
        .ok_or_else(|| "Peano not found; set PEANO_INSTALL_DIR".into())
}

fn iree_dir(compiler: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("IREE_INSTALL_DIR") {
        return Ok(PathBuf::from(dir));
    }
    compiler
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate the IREE install directory".into())
}

/// The settings written by `zero train`, so `listen` works from a keybind.
fn saved(name: &str) -> Result<PathBuf, String> {
    let file = data_dir()?.join(name);
    std::fs::read_to_string(&file)
        .map(|s| PathBuf::from(s.trim()))
        .map_err(|_| "not trained yet; run: zero train".into())
}

fn capture() -> Result<Vec<f32>, String> {
    let capture = PipeWireCapture::start(CaptureConfig {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        queue_chunks: 32,
    })
    .map_err(|e| format!("microphone: {e}"))?;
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
    .map_err(|e| format!("voice detection: {e}"))?;
    println!("Listening...");
    let started = Instant::now();
    let mut found = None;
    while found.is_none() && started.elapsed() < Duration::from_secs(10) {
        if let Some(chunk) = capture
            .read_chunk_timeout(Duration::from_millis(250))
            .map_err(|e| format!("microphone: {e}"))?
        {
            found = vad
                .push_samples(&chunk)
                .map_err(|e| format!("voice detection: {e}"))?
                .into_iter()
                .next();
        }
    }
    capture.stop().map_err(|e| format!("microphone: {e}"))?;
    found
        .map(|s| s.samples)
        .ok_or_else(|| "no speech heard".into())
}

fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for v in [
        16_u32,
        0x0001_0001,
        SAMPLE_RATE,
        SAMPLE_RATE * 2,
        0x0010_0002,
    ] {
        wav.extend_from_slice(&v.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    wav
}

fn record(label: &str, count: usize) -> Result<(), String> {
    if label != "unknown" && actions::from_label(label).is_none() {
        return Err(format!("unsupported label: {label}"));
    }
    if label.contains('/') {
        return Err("label must not contain '/'".into());
    }
    let directory = data_dir()?.join("samples").join(label);
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    for index in 1..=count {
        println!("Sample {index}/{count} for {label}: press Enter, then speak.");
        std::io::stdin()
            .read_line(&mut String::new())
            .map_err(|e| e.to_string())?;
        let path = directory.join(format!("{stamp}-{index}.wav"));
        std::fs::write(path, wav_bytes(&capture()?)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Clip {
    path: PathBuf,
    label: String,
    validation: bool,
}

/// Train and validation rows of the recorder manifest. Test rows are never read.
fn manifest_clips(root: &Path) -> Result<Vec<Clip>, String> {
    let Ok(text) = std::fs::read_to_string(root.join("manifest.tsv")) else {
        return Ok(Vec::new());
    };
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|h| *h == name)
            .ok_or_else(|| format!("manifest has no {name} column"))
    };
    let (split, label, path) = (column("split")?, column("label")?, column("audio_path")?);
    let mut clips = Vec::new();
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        let (Some(&split), Some(&label), Some(&path)) =
            (cells.get(split), cells.get(label), cells.get(path))
        else {
            continue;
        };
        if split == "train" || split == "validation" {
            clips.push(Clip {
                path: root.join(path),
                label: label.to_owned(),
                validation: split == "validation",
            });
        }
    }
    Ok(clips)
}

/// Samples added with `zero record`: every fifth one is held back for validation.
fn extra_clips() -> Result<Vec<Clip>, String> {
    let mut clips = Vec::new();
    let Ok(labels) = std::fs::read_dir(data_dir()?.join("samples")) else {
        return Ok(clips);
    };
    for label in labels.flatten() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(label.path())
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|f| f.path())
            .collect();
        files.sort();
        for (index, path) in files.into_iter().enumerate() {
            clips.push(Clip {
                path,
                label: label.file_name().to_string_lossy().into_owned(),
                validation: index % 5 == 4,
            });
        }
    }
    Ok(clips)
}

fn load(clip: &Clip) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(&clip.path).map_err(|e| format!("{}: {e}", clip.path.display()))?;
    let (rate, channels, samples) = decode_wav(&bytes).map_err(|e| e.to_string())?;
    model::features(&samples, rate, channels)
}

fn train(dataset: &Path) -> Result<(), String> {
    let mut clips = manifest_clips(dataset)?;
    clips.extend(extra_clips()?);
    let mut labels: Vec<String> = clips.iter().map(|c| c.label.clone()).collect();
    labels.sort();
    labels.dedup();
    if labels.len() < 2 || labels.len() > model::SIDE {
        return Err(format!(
            "need 2..256 labels, found {} (dataset: {})",
            labels.len(),
            dataset.display()
        ));
    }
    let compiler = tool("IREE_INSTALL_DIR", "iree-compile")?;
    let runner = tool("IREE_INSTALL_DIR", "iree-run-module")?;
    let peano = peano_dir()?;
    let iree = iree_dir(&compiler)?;

    println!("Reading {} clips...", clips.len());
    let index = |label: &str| labels.iter().position(|l| l == label).unwrap_or(0);
    let (mut training, mut validation) = (Vec::new(), Vec::new());
    for clip in &clips {
        let item = (load(clip)?, index(&clip.label));
        if clip.validation {
            validation.push(item)
        } else {
            training.push(item)
        }
    }
    println!(
        "Training on {} clips, {} classes...",
        training.len(),
        labels.len()
    );
    let weights = model::weight_bytes(&model::train(&training, labels.len()));

    let directory = data_dir()?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(directory.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    write("weights.bin", &weights)?;
    write("labels.txt", labels.join("\n").as_bytes())?;
    write("matmul.mlir", npu::MLIR.as_bytes())?;
    write("runner.path", runner.to_string_lossy().as_bytes())?;

    println!("Compiling for Phoenix (npu1_4col)...");
    let module = directory.join("matmul.vmfb");
    let status = Command::new(compiler)
        .arg(directory.join("matmul.mlir"))
        .args([
            "--iree-hal-target-backends=amd-aie",
            "--iree-amdaie-target-device=npu1_4col",
            "--iree-amdaie-lower-to-aie-pipeline=air",
            "--iree-amdaie-tile-pipeline=pack-peel",
            "--iree-amdaie-device-hal=amdxdna",
            "--iree-hal-memoization=false",
            "--iree-hal-indirect-command-buffers=false",
        ])
        .arg(format!(
            "--iree-amd-aie-peano-install-dir={}",
            peano.display()
        ))
        .arg(format!("--iree-amd-aie-install-dir={}", iree.display()))
        .arg("-o")
        .arg(&module)
        .status()
        .map_err(|e| format!("cannot start iree-compile: {e}"))?;
    if !status.success() {
        return Err("iree-compile failed".into());
    }

    let Some((first, _)) = validation.first().or(training.first()) else {
        return Err("no clips".into());
    };
    let input = model::input_bytes(first);
    let npu_scores = npu::run(
        &runner,
        &module,
        &directory.join("weights.bin"),
        &input,
        labels.len(),
    )?;
    let cpu_scores = model::reference(&input, &weights, labels.len());
    let worst = npu_scores
        .iter()
        .zip(&cpu_scores)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    if !worst.is_finite() || worst > 0.5 {
        let _ = std::fs::remove_file(&module);
        return Err(format!(
            "NPU result differs from reference by {worst}; model removed"
        ));
    }
    println!("NPU check passed (largest difference {worst:.4}).");

    for threshold in [0.0, 0.5, 0.8] {
        let (mut accepted, mut right) = (0, 0);
        for (x, label) in &validation {
            let (class, p) = model::pick(&model::reference(
                &model::input_bytes(x),
                &weights,
                labels.len(),
            ));
            if p >= threshold {
                accepted += 1;
                right += usize::from(class == *label);
            }
        }
        println!(
            "confidence >= {threshold}: answered {accepted}/{}, correct {right}",
            validation.len()
        );
    }
    Ok(())
}

fn listen(execute: bool) -> Result<(), String> {
    let directory = data_dir()?;
    let labels = std::fs::read_to_string(directory.join("labels.txt"))
        .map_err(|_| "not trained yet; run: zero train")?;
    let labels: Vec<&str> = labels.lines().collect();
    let runner = saved("runner.path")?;
    let x = model::features(&capture()?, SAMPLE_RATE, 1)?;
    let scores = npu::run(
        &runner,
        &directory.join("matmul.vmfb"),
        &directory.join("weights.bin"),
        &model::input_bytes(&x),
        labels.len(),
    )?;
    let (class, confidence) = model::pick(&scores);
    let label = labels[class];
    let report = |message: &str| {
        println!("{message}");
        if actions::exists("notify-send") {
            let _ = Command::new("notify-send")
                .args(["-t", "2000", "ZERO", message])
                .status();
        }
    };
    let Some(action) = actions::from_label(label).filter(|_| confidence >= 0.8) else {
        report(&format!("Not understood ({label}, {confidence:.2})"));
        return Ok(());
    };
    if action.is_power() {
        report("Power commands are disabled by voice. Use: zero do shutdown");
        return Ok(());
    }
    report(&format!(
        "{label} ({confidence:.2}){}",
        if execute { "" } else { " [dry run]" }
    ));
    if execute {
        actions::execute(&action)?;
    }
    Ok(())
}

fn doctor() {
    let check =
        |name: &str, ok: bool| println!("{} {name}", if ok { "OK     " } else { "MISSING" });
    for program in [
        "wpctl",
        "playerctl",
        "gio",
        "pw-cat",
        "notify-send",
        "systemd-run",
    ] {
        check(program, actions::exists(program));
    }
    check(
        "ddcutil or brightnessctl",
        actions::exists("ddcutil") || actions::exists("brightnessctl"),
    );
    check(
        "NPU /dev/accel/accel0",
        Path::new("/dev/accel/accel0").exists(),
    );
    check(
        "iree-compile",
        tool("IREE_INSTALL_DIR", "iree-compile").is_ok(),
    );
    check(
        "iree-run-module",
        tool("IREE_INSTALL_DIR", "iree-run-module").is_ok(),
    );
    check(
        "PEANO_INSTALL_DIR",
        std::env::var_os("PEANO_INSTALL_DIR").is_some(),
    );
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["do", words @ ..] => {
            let action = actions::parse(&words.join(" ")).ok_or(USAGE)?;
            actions::execute(&action)
        }
        ["apps"] => {
            actions::installed_apps()
                .keys()
                .for_each(|name| println!("{name}"));
            Ok(())
        }
        ["record", label] => record(label, 10),
        ["record", label, n] => record(label, n.parse().map_err(|_| USAGE)?),
        ["train"] => train(&home()?.join("zero-speech-data")),
        ["train", dataset] => train(Path::new(dataset)),
        ["listen"] => listen(false),
        ["listen", "--run"] => listen(true),
        ["doctor"] => {
            doctor();
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
