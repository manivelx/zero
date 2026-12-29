#![forbid(unsafe_code)]

mod actions;
mod intent;
mod m0;
mod model;
mod npu;
mod recipe;
mod stt;
mod tune;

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
  zero tune [dataset-dir]    pick the best audio recipe, then train (a few minutes)
  zero train [dataset-dir]   retrain with the chosen recipe and verify on the NPU
  zero listen [--run]        hear one command; without --run nothing is executed
  zero stt-eval [dataset]    test speech-to-text on the validation clips (runs nothing)
  zero export-clips <dir>    write the validation clips as 16 kHz WAVs plus CPU transcripts
  zero score <dir> <tsv>     score another engine's transcripts of those clips (runs nothing)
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
    let mut loudest = 0.0_f32;
    while found.is_none() && started.elapsed() < Duration::from_secs(10) {
        if let Some(chunk) = capture
            .read_chunk_timeout(Duration::from_millis(250))
            .map_err(|e| format!("microphone: {e}"))?
        {
            for frame in chunk.chunks(480) {
                let power = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
                loudest = loudest.max(power.sqrt());
            }
            found = vad
                .push_samples(&chunk)
                .map_err(|e| format!("voice detection: {e}"))?
                .into_iter()
                .next();
        }
    }
    capture.stop().map_err(|e| format!("microphone: {e}"))?;
    println!("Mic level {loudest:.3} (speech starts at 0.020)");
    found
        .map(|s| s.samples)
        .ok_or_else(|| "no speech heard".into())
}

fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for v in [16_u32, 0x0001_0001, rate, rate * 2, 0x0010_0002] {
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
        std::fs::write(path, wav_bytes(&capture()?, SAMPLE_RATE)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Clip {
    path: PathBuf,
    label: String,
    validation: bool,
    /// The sentence he was asked to say, when the recorder saved one.
    said: Option<String>,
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
    let transcript = header.iter().position(|h| *h == "transcript");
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
                said: transcript
                    .and_then(|i| cells.get(i))
                    .map(|s| (*s).to_owned()),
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
                said: None,
            });
        }
    }
    Ok(clips)
}

fn read_audio(clip: &Clip) -> Result<(u32, u16, Vec<f32>), String> {
    let bytes = std::fs::read(&clip.path).map_err(|e| format!("{}: {e}", clip.path.display()))?;
    decode_wav(&bytes).map_err(|e| e.to_string())
}

struct Settings {
    recipe: recipe::Recipe,
    decay: f64,
    threshold: f64,
}

/// What `zero tune` chose, or the version 1 defaults.
fn settings() -> Result<Settings, String> {
    let text = std::fs::read_to_string(data_dir()?.join("config.txt")).unwrap_or_default();
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
    };
    Ok(Settings {
        recipe: recipe::by_name(value("recipe").unwrap_or("v1")).ok_or("bad config.txt")?,
        decay: value("decay").and_then(|v| v.parse().ok()).unwrap_or(0.05),
        threshold: value("threshold")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.8),
    })
}

struct Data {
    labels: Vec<String>,
    training: Vec<tune::Example>,
    validation: Vec<tune::Example>,
}

fn load(dataset: &Path) -> Result<Data, String> {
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
    println!("Reading {} clips...", clips.len());
    let (mut training, mut validation) = (Vec::new(), Vec::new());
    for (number, clip) in clips.iter().enumerate() {
        let (rate, channels, samples) = read_audio(clip)?;
        // Speed changes need one channel; other layouts are used as recorded.
        let copies = if clip.validation || channels != 1 {
            vec![samples]
        } else {
            recipe::augmented(&samples, number as u64 + 1)
        };
        let example = tune::Example {
            label: labels.iter().position(|l| *l == clip.label).unwrap_or(0),
            copies: copies
                .iter()
                .map(|c| recipe::log_mel(c, rate, channels))
                .collect::<Result<_, _>>()?,
        };
        if clip.validation {
            validation.push(example);
        } else {
            training.push(example);
        }
    }
    Ok(Data {
        labels,
        training,
        validation,
    })
}

fn tune_and_train(dataset: &Path) -> Result<(), String> {
    let data = load(dataset)?;
    let unknown = data.labels.iter().position(|l| l == "unknown");
    println!("Trying recipes on training clips only (a few minutes)...");
    let choice = tune::search(&data.training, data.labels.len(), unknown)?;
    println!(
        "Chosen: {} (confidence needed {:.2})",
        choice.recipe, choice.threshold
    );
    if !choice.reliable {
        println!("WARNING: no confidence level was 90% right in training. Keep to dry runs.");
    }
    let settings = Settings {
        recipe: recipe::by_name(choice.recipe).ok_or("unknown recipe")?,
        decay: choice.decay,
        threshold: choice.threshold,
    };
    fit(&data, &settings)
}

fn fit(data: &Data, settings: &Settings) -> Result<(), String> {
    let labels = &data.labels;
    let compiler = tool("IREE_INSTALL_DIR", "iree-compile")?;
    let runner = tool("IREE_INSTALL_DIR", "iree-run-module")?;
    let peano = peano_dir()?;
    let iree = iree_dir(&compiler)?;

    let examples: Vec<&tune::Example> = data.training.iter().collect();
    let rows = tune::rows(settings.recipe, &examples)?;
    println!(
        "Training on {} clips, {} classes...",
        examples.len(),
        labels.len()
    );
    let weights = model::weight_bytes(&model::train(&rows, labels.len(), settings.decay));

    let directory = data_dir()?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(directory.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    write("matmul.mlir", npu::MLIR.as_bytes())?;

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

    let Some((first, _)) = rows.first() else {
        return Err("no training clips".into());
    };
    let input = model::input_bytes(first);
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    let scratch = PathBuf::from(runtime).join("zero-weights.bin");
    std::fs::write(&scratch, &weights).map_err(|e| e.to_string())?;
    let scores = npu::run(&runner, &module, &scratch, &input, labels.len());
    let _ = std::fs::remove_file(&scratch);
    let worst = scores?
        .iter()
        .zip(&model::reference(&input, &weights, labels.len()))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    if !worst.is_finite() || worst > 0.5 {
        return Err(format!(
            "NPU result differs from reference by {worst}; model not saved"
        ));
    }
    println!("NPU check passed (largest difference {worst:.4}).");

    // Saved only after the NPU check, so a failed run keeps the old model.
    write("weights.bin", &weights)?;
    write("labels.txt", labels.join("\n").as_bytes())?;
    write("runner.path", runner.to_string_lossy().as_bytes())?;
    let config = format!(
        "recipe={}\ndecay={}\nthreshold={}\n",
        settings.recipe.name, settings.decay, settings.threshold
    );
    write("config.txt", config.as_bytes())?;

    let unknown = labels.iter().position(|l| l == "unknown");
    let (mut right, mut acted, mut wrong) = (0, 0, 0);
    for example in &data.validation {
        let x = settings.recipe.apply(&example.copies[0])?;
        let scores = model::reference(&model::input_bytes(&x), &weights, labels.len());
        let (class, p) = model::pick(&scores);
        right += usize::from(class == example.label);
        if p >= settings.threshold && Some(class) != unknown {
            acted += 1;
            wrong += usize::from(class != example.label);
        }
    }
    println!(
        "Validation: {right}/{} correct. At {:.2} it would act {acted} times, {wrong} wrong.",
        data.validation.len(),
        settings.threshold
    );
    Ok(())
}

fn listen(execute: bool) -> Result<(), String> {
    let directory = data_dir()?;
    let labels = std::fs::read_to_string(directory.join("labels.txt"))
        .map_err(|_| "not trained yet; run: zero train")?;
    let labels: Vec<&str> = labels.lines().collect();
    let runner = saved("runner.path")?;
    let settings = settings()?;
    let mel = recipe::log_mel(&capture()?, SAMPLE_RATE, 1)?;
    let x = settings.recipe.apply(&mel)?;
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
    let Some(action) = actions::from_label(label).filter(|_| confidence >= settings.threshold)
    else {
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

enum Verdict {
    Right,
    Wrong,
    Missed,
}

/// What the command rules do with `heard`, compared with the clip's label.
fn judge(label: &str, heard: &str, find: impl Fn(&str) -> Option<String> + Copy) -> Verdict {
    // `open:firefox` and the installed "Firefox" are the same app.
    let expected = actions::from_label(label).map(|a| match a {
        actions::Action::Open(app) if app != "terminal" => {
            actions::Action::Open(find(&app).unwrap_or(app))
        }
        other => other,
    });
    let got = intent::understand(heard, find);
    if got == expected {
        Verdict::Right
    } else if got.is_some() {
        Verdict::Wrong
    } else {
        Verdict::Missed
    }
}

/// Reports what the speech model hears and which command that becomes. Executes
/// nothing and writes nothing.
fn stt_eval(dataset: &Path) -> Result<(), String> {
    let mut clips = manifest_clips(dataset)?;
    clips.extend(extra_clips()?);
    clips.retain(|c| c.validation);
    if clips.is_empty() {
        return Err(format!("no validation clips in {}", dataset.display()));
    }
    println!("Loading the speech model...");
    let stt = stt::Stt::load(&data_dir()?.join("stt").join(stt::MODEL))?;
    let apps = actions::installed_apps();
    let find = |name: &str| actions::match_app(name, apps.keys()).cloned();

    let (mut right, mut wrong, mut missed) = (0, 0, 0);
    let (mut exact, mut scripted) = (0, 0);
    let mut busy = Duration::ZERO;
    for clip in &clips {
        let (rate, channels, samples) = read_audio(clip)?;
        let started = Instant::now();
        let heard = stt.transcribe(&samples, rate, channels)?;
        busy += started.elapsed();
        if let Some(said) = &clip.said {
            scripted += 1;
            exact += usize::from(intent::words(said) == intent::words(&heard));
        }
        let mark = match judge(&clip.label, &heard, find) {
            Verdict::Right => {
                right += 1;
                "ok   "
            }
            Verdict::Wrong => {
                wrong += 1;
                "WRONG"
            }
            Verdict::Missed => {
                missed += 1;
                "miss "
            }
        };
        println!("{mark} {:<17} heard: {heard}", clip.label);
    }
    println!();
    println!("Right: {right}/{}", clips.len());
    println!("Missed (did nothing): {missed}");
    println!("Wrong action: {wrong}");
    println!("Sentences heard word for word: {exact}/{scripted}");
    println!(
        "Average time per clip: {:.2} s",
        busy.as_secs_f64() / clips.len() as f64
    );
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
    check("Peano (llvm-aie)", peano_dir().is_ok());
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
        ["tune"] => tune_and_train(&home()?.join("zero-speech-data")),
        ["tune", dataset] => tune_and_train(Path::new(dataset)),
        ["train"] => fit(&load(&home()?.join("zero-speech-data"))?, &settings()?),
        ["train", dataset] => fit(&load(Path::new(dataset))?, &settings()?),
        ["listen"] => listen(false),
        ["listen", "--run"] => listen(true),
        ["stt-eval"] => stt_eval(&home()?.join("zero-speech-data")),
        ["stt-eval", dataset] => stt_eval(Path::new(dataset)),
        ["export-clips", out] => m0::export(&home()?.join("zero-speech-data"), Path::new(out)),
        ["score", out, transcripts] => m0::score(Path::new(out), Path::new(transcripts)),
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
