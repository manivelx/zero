//! Fixed allowlist of desktop actions. No text is ever passed to a shell.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Set(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Volume(Step),
    Brightness(Step),
    Open(String),
    MediaPlayPause,
    Time,
    Lock,
    Shutdown,
    Restart,
}

impl Action {
    pub fn is_power(&self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart)
    }
}

/// Parses a typed command. Anything unrecognised returns `None`.
pub fn parse(text: &str) -> Option<Action> {
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let step = |value: &str| match value {
        "up" => Some(Step::Up),
        "down" => Some(Step::Down),
        other => other
            .trim_end_matches('%')
            .parse::<u8>()
            .ok()
            .filter(|percent| *percent <= 100)
            .map(Step::Set),
    };
    match words.as_slice() {
        ["volume", value] => step(value).map(Action::Volume),
        ["brightness", value] => step(value).map(Action::Brightness),
        ["open", name @ ..] if !name.is_empty() => Some(Action::Open(name.join(" "))),
        ["play"] | ["pause"] => Some(Action::MediaPlayPause),
        ["time"] => Some(Action::Time),
        ["lock"] => Some(Action::Lock),
        ["shutdown"] => Some(Action::Shutdown),
        ["restart"] | ["reboot"] => Some(Action::Restart),
        _ => None,
    }
}

/// Maps a model class label to an action. `unknown` maps to nothing.
pub fn from_label(label: &str) -> Option<Action> {
    if let Some(app) = label.strip_prefix("open:") {
        return (!app.is_empty()).then(|| Action::Open(app.to_owned()));
    }
    match label {
        "show_time" => Some(Action::Time),
        "media_play_pause" => Some(Action::MediaPlayPause),
        "volume_up" => Some(Action::Volume(Step::Up)),
        "volume_down" => Some(Action::Volume(Step::Down)),
        "brightness_up" => Some(Action::Brightness(Step::Up)),
        "brightness_down" => Some(Action::Brightness(Step::Down)),
        "open_terminal" => Some(Action::Open("terminal".into())),
        "lock_screen" => Some(Action::Lock),
        "shutdown" => Some(Action::Shutdown),
        "restart" => Some(Action::Restart),
        _ => None,
    }
}

fn key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Reads `Name=` from the main group of a desktop entry, skipping hidden ones.
pub fn desktop_name(contents: &str) -> Option<String> {
    let mut in_entry = false;
    let mut name = None;
    for line in contents.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry {
            if line == "NoDisplay=true" || line == "Hidden=true" {
                return None;
            }
            if let Some(value) = line.strip_prefix("Name=") {
                name.get_or_insert_with(|| value.to_owned());
            }
        }
    }
    name
}

/// Installed applications: display name to desktop file. User entries win.
pub fn installed_apps() -> BTreeMap<String, PathBuf> {
    let mut directories = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let mut apps = BTreeMap::new();
    for directory in directories {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "desktop") {
                if let Ok(contents) = std::fs::read_to_string(&path) {
                    if let Some(name) = desktop_name(&contents) {
                        apps.insert(name, path);
                    }
                }
            }
        }
    }
    apps
}

/// Exact match first, then a single unambiguous prefix or substring match.
pub fn match_app<'a>(wanted: &str, names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let wanted = key(wanted);
    if wanted.len() < 2 {
        return None;
    }
    let names: Vec<&String> = names.collect();
    if let Some(exact) = names.iter().find(|name| key(name) == wanted) {
        return Some(exact);
    }
    for test in [
        (|name: &str, wanted: &str| name.starts_with(wanted)) as fn(&str, &str) -> bool,
        |name, wanted| name.contains(wanted),
    ] {
        let found: Vec<&&String> = names.iter().filter(|n| test(&key(n), &wanted)).collect();
        match found.as_slice() {
            [only] => return Some(only),
            [] => {}
            _ => return None,
        }
    }
    None
}

pub fn exists(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(program).is_file()))
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} failed: {status}"))
}

/// Starts a long-lived program in its own process group.
fn detach(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|error| format!("cannot start {program}: {error}"))
}

fn open(wanted: &str) -> Result<(), String> {
    if key(wanted) == "terminal" {
        let terminal = ["kitty", "alacritty", "konsole", "foot", "xterm"]
            .into_iter()
            .find(|t| exists(t))
            .ok_or("no terminal found")?;
        return detach(terminal, &[]);
    }
    let apps = installed_apps();
    let name = match_app(wanted, apps.keys())
        .ok_or_else(|| format!("no single app matches '{wanted}' (see: zero apps)"))?;
    let path = apps[name].to_str().ok_or("app path is not UTF-8")?;
    detach("gio", &["launch", path])
}

fn brightness(step: &Step) -> Result<(), String> {
    // Desktop monitors use DDC/CI (VCP 0x10); laptops use a backlight device.
    let laptop =
        std::fs::read_dir("/sys/class/backlight").is_ok_and(|mut entries| entries.next().is_some());
    if laptop && exists("brightnessctl") {
        let value = match step {
            Step::Up => "10%+".to_owned(),
            Step::Down => "10%-".to_owned(),
            Step::Set(p) => format!("{p}%"),
        };
        return run("brightnessctl", &["set", &value]);
    }
    let value = match step {
        Step::Up => vec!["+".to_owned(), "10".to_owned()],
        Step::Down => vec!["-".to_owned(), "10".to_owned()],
        Step::Set(p) => vec![p.to_string()],
    };
    let mut args = vec!["setvcp", "10"];
    args.extend(value.iter().map(String::as_str));
    run("ddcutil", &args)
}

fn confirmed() -> Result<bool, String> {
    print!("Type yes to confirm: ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(line.trim() == "yes")
}

pub fn execute(action: &Action) -> Result<(), String> {
    if action.is_power() && !confirmed()? {
        return Err("cancelled".into());
    }
    match action {
        Action::Volume(step) => {
            let value = match step {
                Step::Up => "5%+".to_owned(),
                Step::Down => "5%-".to_owned(),
                Step::Set(p) => format!("{p}%"),
            };
            run(
                "wpctl",
                &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &value],
            )
        }
        Action::Brightness(step) => brightness(step),
        Action::Open(name) => open(name),
        Action::MediaPlayPause => run("playerctl", &["play-pause"]),
        Action::Time => run("date", &["+%H:%M"]),
        Action::Lock => run("loginctl", &["lock-session"]),
        Action::Shutdown => run("systemctl", &["poweroff"]),
        Action::Restart => run("systemctl", &["reboot"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_commands_parse_and_reject_junk() {
        assert_eq!(parse("Volume 30%"), Some(Action::Volume(Step::Set(30))));
        assert_eq!(parse("brightness up"), Some(Action::Brightness(Step::Up)));
        assert_eq!(
            parse("open visual studio code"),
            Some(Action::Open("visual studio code".into()))
        );
        for junk in [
            "volume 101",
            "brightness",
            "open",
            "do not shutdown",
            "rm -rf /",
        ] {
            assert_eq!(parse(junk), None, "{junk}");
        }
    }

    #[test]
    fn app_matching_never_guesses_between_two() {
        let apps: Vec<String> = ["Firefox", "Files", "Visual Studio Code"]
            .map(String::from)
            .into();
        assert_eq!(match_app("fire fox", apps.iter()), Some(&apps[0]));
        assert_eq!(match_app("studio", apps.iter()), Some(&apps[2]));
        assert_eq!(match_app("fi", apps.iter()), None);
    }

    #[test]
    fn hidden_desktop_entries_are_skipped() {
        assert_eq!(desktop_name("[Desktop Entry]\nName=A\n"), Some("A".into()));
        assert_eq!(
            desktop_name("[Desktop Entry]\nName=A\nNoDisplay=true\n"),
            None
        );
    }

    #[test]
    fn unknown_label_has_no_action() {
        assert_eq!(from_label("unknown"), None);
        assert_eq!(
            from_label("open:firefox"),
            Some(Action::Open("firefox".into()))
        );
    }
}
