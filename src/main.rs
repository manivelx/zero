//! ZERO: hold a key, speak, and it acts or types.

mod actions;
mod agent;
mod audio;
mod commands;
mod config;
mod daemon;
mod engine;
mod extras;
mod hotkey;
mod intent;
mod mrx;
mod npu;
mod ui;
mod values;
mod voice;
mod wake;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage:
  zero daemon          load the speech model and wait for the keys
  zero toggle          start or finish a spoken command (for a desktop shortcut)
  zero dictate         start or finish dictation (for a desktop shortcut)
  zero wake            wake it and listen (for a headset button)
  zero cancel          stop listening and drop whatever is pending
  zero status          is it running, and what did it do last
  zero quit            stop the daemon
  zero settings        open the settings app
  zero set <NAME> [value]    change a setting (no value: back to normal)
  zero transcribe <wav>...   print what the model hears
  zero eval <dataset>        score the recorded validation clips (runs nothing)
  zero agent <words>   show what agent mode would do (runs nothing)
  zero agent-eval <tsv>      score agent mode on test requests";

fn data_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(PathBuf::from(home).join(".local/share/zero"))
}

/// Label and file of every validation row in the recorder's manifest.
fn validation_clips(dataset: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let manifest = dataset.join("manifest.tsv");
    let text =
        std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|h| *h == name)
            .ok_or_else(|| format!("manifest has no {name} column"))
    };
    let (split, label, path) = (column("split")?, column("label")?, column("audio_path")?);
    Ok(lines
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            (cells.get(split) == Some(&"validation"))
                .then(|| {
                    Some((
                        cells.get(label)?.to_string(),
                        dataset.join(cells.get(path)?),
                    ))
                })
                .flatten()
        })
        .collect())
}

fn eval(dataset: &Path) -> Result<(), String> {
    let clips = validation_clips(dataset)?;
    let files: Vec<PathBuf> = clips.iter().map(|c| c.1.clone()).collect();
    if files.is_empty() {
        return Err("no validation clips".into());
    }
    let apps = actions::installed_apps();
    let find = |name: &str| actions::match_app(name, apps.keys()).cloned();
    let expected = |label: &str| {
        // The recorder's labels.
        let phrase = match label {
            "show_time" => "what time is it",
            "media_play_pause" => "pause the music",
            "volume_up" => "volume up",
            "volume_down" => "volume down",
            "open_terminal" => "open terminal",
            "lock_screen" => "lock the screen",
            "shutdown" => "shut down",
            "restart" => "restart",
            _ => "",
        };
        commands::understand(phrase, find)
    };
    let (mut index, mut right, mut wrong) = (0, 0, 0);
    let started = std::time::Instant::now();
    daemon::transcribe_files(&files, |_, heard| {
        let label = &clips[index].0;
        let (got, want) = (commands::understand(&heard, find), expected(label));
        index += 1;
        if got == want {
            right += 1;
        } else {
            wrong += usize::from(got.is_some());
            println!(
                "{} {label:<17} heard: {heard}",
                if got.is_some() { "WRONG" } else { "miss " }
            );
        }
    })?;
    println!("\nRight: {right}/{}\nWrong action: {wrong}", files.len());
    println!("Total time: {:.0} s", started.elapsed().as_secs_f64());
    Ok(())
}

fn settings() -> Result<(), String> {
    let window = ui::program().ok_or("the settings app is not installed; run scripts/setup.sh")?;
    let myself = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(&window)
        .arg(window.with_file_name("settings.qml"))
        .arg(myself)
        .env_remove("LD_LIBRARY_PATH")
        .status()
        .map_err(|e| format!("cannot open settings: {e}"))?;
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["daemon"] => daemon::run(data_dir()?),
        ["engine"] => engine::serve(&data_dir()?),
        [word @ ("toggle" | "dictate" | "wake" | "cancel" | "status" | "quit")] => {
            print!("{}", daemon::send(word)?);
            Ok(())
        }
        ["settings"] => settings(),
        ["set", name, value @ ..] if value.len() <= 1 => {
            config::set(name, value.first().copied().unwrap_or_default())?;
            let _ = daemon::send("reload"); // not running is fine
            Ok(())
        }
        // Read by the settings app.
        ["settings-list"] => {
            for (name, default) in config::SETTINGS {
                println!(
                    "{name}={}",
                    config::get(name).unwrap_or_else(|| default.into())
                );
            }
            let status = daemon::send("status").unwrap_or_else(|e| e);
            println!("STATUS={}", status.trim().replace('\n', " "));
            let headset = std::process::Command::new("systemctl")
                .args(["is-active", "zero-headset.service"])
                .output();
            let headset = headset.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            println!("HEADSET={}", headset.unwrap_or_default());
            Ok(())
        }
        ["transcribe", files @ ..] if !files.is_empty() => {
            let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            daemon::transcribe_files(&files, |file, text| println!("{}\t{text}", file.display()))
        }
        ["eval", dataset] => eval(Path::new(dataset)),
        ["agent", words @ ..] if !words.is_empty() => {
            let mut intent = intent::Intent::load(&data_dir()?)?;
            let apps = actions::installed_apps();
            let found = agent::decide(&words.join(" "), &apps, |text| intent.label(text))?;
            let ask = if found.sure {
                ""
            } else {
                "  (would ask first)"
            };
            println!("{} {}{ask}", found.tool, found.argument);
            Ok(())
        }
        ["agent-eval", file] => agent::eval(&data_dir()?, Path::new(file)),
        // Used by the setup script to generate the reply clips.
        ["phrases"] => {
            voice::PHRASES
                .iter()
                .for_each(|(_, name, text)| println!("{name}\t{text}"));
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
