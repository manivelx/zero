//! Fixed allowlist of desktop actions. No text is ever passed to a shell.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::mrx;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    /// A step the request sized, in percent.
    By(i8),
    Set(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Volume(Step),
    Mute,
    SetMute(bool),
    Brightness(Step),
    Media(Media),
    Workspace(u8),
    WorkspaceStep(bool),
    Open(String),
    Url(String),
    Search(String),
    File(String),
    Time,
    Lock,
    Shutdown,
    Restart,
    Suspend,
}

impl Action {
    /// These need a second, spoken "confirm".
    pub fn is_power(&self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart | Self::Suspend)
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

/// App names the speech model is known to get wrong, and what was meant.
const MISHEARD: [(&str, &str); 2] = [("firefighter", "firefox"), ("firefighters", "firefox")];

/// Exact match first, then a single unambiguous prefix or substring match.
pub fn match_app<'a>(wanted: &str, names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let mut wanted = key(wanted);
    if let Some((_, app)) = MISHEARD.iter().find(|(heard, _)| *heard == wanted) {
        wanted = (*app).to_owned();
    }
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
        // ZERO's NPU libraries are its own; apps it opens must not get them.
        .env_remove("LD_LIBRARY_PATH")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|error| format!("cannot start {program}: {error}"))
}

/// Whether the words are the whole name of an installed app.
pub fn exact_app(wanted: &str, apps: &BTreeMap<String, PathBuf>) -> bool {
    let wanted = key(wanted);
    wanted.len() > 1
        && apps.iter().any(|(name, path)| {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            key(name) == wanted || key(stem.rsplit('.').next().unwrap_or_default()) == wanted
        })
}

/// An installed app by its desktop file's name ("gimp", "org.gnome.Evolution")
/// or else by its display name.
pub fn find_app<'a>(wanted: &str, apps: &'a BTreeMap<String, PathBuf>) -> Option<&'a PathBuf> {
    let short = key(wanted);
    let by_file = apps.values().find(|path| {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        key(stem.rsplit('.').next().unwrap_or_default()) == short
    });
    by_file.or_else(|| match_app(wanted, apps.keys()).map(|name| &apps[name]))
}

/// The programs that serve a kind of app, best first.
fn programs(kind: &str) -> &'static [&'static str] {
    match kind {
        "browser" => &["firefox", "chromium", "google-chrome"],
        "filemanager" => &["thunar", "dolphin", "nautilus", "nemo", "pcmanfm"],
        "calculator" => &["galculator", "gnome-calculator", "kcalc", "qalculate-gtk"],
        "texteditor" => &["gedit", "mousepad", "kate", "gnome-text-editor"],
        "musicplayer" => &["spotify", "rhythmbox", "elisa", "audacious"],
        "videoplayer" => &["vlc", "mpv", "totem", "celluloid"],
        "settings" => &[
            "gnome-control-center",
            "systemsettings",
            "xfce4-settings-manager",
        ],
        "systemmonitor" => &[
            "gnome-system-monitor",
            "plasma-systemmonitor",
            "htop",
            "btop",
        ],
        _ => &[],
    }
}

fn open(wanted: &str) -> Result<(), String> {
    let kind = key(wanted);
    if kind == "terminal" {
        let terminal = ["kitty", "alacritty", "konsole", "foot", "xterm"]
            .into_iter()
            .find(|t| exists(t))
            .ok_or("no terminal found")?;
        return detach(terminal, &[]);
    }
    let apps = installed_apps();
    let path = programs(&kind)
        .iter()
        .find_map(|p| find_app(p, &apps))
        .or_else(|| find_app(wanted, &apps))
        .ok_or_else(|| format!("no single app matches '{wanted}'"))?;
    detach(
        "gio",
        &["launch", path.to_str().ok_or("app path is not UTF-8")?],
    )
}

/// Only web pages over https.
fn browse(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("not a web address: {url}"));
    }
    detach("xdg-open", &[url])
}

fn search_address(query: &str) -> String {
    let mut url = String::from("https://duckduckgo.com/?q=");
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// Where a spoken file name is looked for. Folders are not searched deeper.
pub const FOLDERS: [&str; 6] = [
    "",
    "Documents",
    "Downloads",
    "Desktop",
    "Pictures",
    "Projects",
];

/// Opening one of these could run it.
fn runs_code(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let kind = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    ["desktop", "sh", "appimage", "run", "jar"].contains(&kind.to_ascii_lowercase().as_str())
        || std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

/// An existing document under `home`: the folder that was said, or the usual
/// ones; the exact name, or the only one that differs in its ending.
fn find_file(name: &str, home: &std::path::Path) -> Option<PathBuf> {
    if name.split('/').any(|part| part == "..") {
        return None;
    }
    let (folders, name): (Vec<PathBuf>, &str) = match name.strip_prefix("~/") {
        Some(rest) => {
            let (folder, file) = rest.rsplit_once('/').unwrap_or(("", rest));
            (vec![home.join(folder)], file)
        }
        None => (FOLDERS.iter().map(|f| home.join(f)).collect(), name),
    };
    let files: Vec<PathBuf> = folders
        .iter()
        .flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    let named = |part: Option<&std::ffi::OsStr>| {
        part.and_then(|p| p.to_str())
            .is_some_and(|p| p.eq_ignore_ascii_case(name))
    };
    if let Some(exact) = files.iter().find(|p| named(p.file_name())) {
        return Some(exact.clone());
    }
    let mut close = files.iter().filter(|p| named(p.file_stem()));
    close.next().filter(|_| close.next().is_none()).cloned()
}

fn open_file(name: &str) -> Result<(), String> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    // One of the usual folders, asked for by name.
    let folder = name
        .strip_prefix("~/")
        .filter(|f| FOLDERS.contains(f))
        .map(|f| home.join(f))
        .filter(|path| path.is_dir());
    if let Some(folder) = folder {
        return detach(
            "xdg-open",
            &[folder.to_str().ok_or("folder path is not UTF-8")?],
        );
    }
    let path = find_file(name, &home).ok_or_else(|| format!("no file found: {name}"))?;
    if runs_code(&path) {
        return Err(format!("ZERO does not open programs: {name}"));
    }
    detach(
        "xdg-open",
        &[path.to_str().ok_or("file path is not UTF-8")?],
    )
}

/// The output volume in percent.
pub fn volume() -> Option<u8> {
    let out = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let level: f32 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some((level * 100.0).round().clamp(0.0, 100.0) as u8)
}

/// What brings things back after `action`, where that is known.
pub fn undo(action: &Action) -> Option<Action> {
    let back = |step: &Step| match step {
        Step::Up => Some(Step::Down),
        Step::Down => Some(Step::Up),
        Step::By(n) => Some(Step::By(n.saturating_neg())),
        Step::Set(_) => None,
    };
    Some(match action {
        Action::Volume(Step::Set(_)) => Action::Volume(Step::Set(volume()?)),
        Action::Volume(step) => Action::Volume(back(step)?),
        Action::Brightness(step) => Action::Brightness(back(step)?),
        Action::Mute => Action::Mute,
        Action::SetMute(muted) => Action::SetMute(!muted),
        Action::Media(Media::Play) => Action::Media(Media::Pause),
        Action::Media(Media::Pause) => Action::Media(Media::Play),
        Action::Media(Media::PlayPause) => Action::Media(Media::PlayPause),
        Action::Media(Media::Next) => Action::Media(Media::Previous),
        Action::Media(Media::Previous) => Action::Media(Media::Next),
        Action::WorkspaceStep(forward) => Action::WorkspaceStep(!forward),
        _ => return None,
    })
}

fn brightness(step: &Step) -> Result<(), String> {
    // Desktop monitors use DDC/CI (VCP 0x10); laptops use a backlight device.
    let laptop =
        std::fs::read_dir("/sys/class/backlight").is_ok_and(|mut entries| entries.next().is_some());
    if laptop && exists("brightnessctl") {
        let value = match step {
            Step::Up => "10%+".to_owned(),
            Step::Down => "10%-".to_owned(),
            Step::By(n) => format!("{}%{}", n.unsigned_abs(), if *n < 0 { '-' } else { '+' }),
            Step::Set(p) => format!("{p}%"),
        };
        return run("brightnessctl", &["set", &value]);
    }
    let value = match step {
        Step::Up => vec!["+".to_owned(), "10".to_owned()],
        Step::Down => vec!["-".to_owned(), "10".to_owned()],
        Step::By(n) => vec![
            if *n < 0 { "-" } else { "+" }.to_owned(),
            n.unsigned_abs().to_string(),
        ],
        Step::Set(p) => vec![p.to_string()],
    };
    let mut args = vec!["setvcp", "10"];
    args.extend(value.iter().map(String::as_str));
    run("ddcutil", &args)
}

fn workspace(number: u8) -> Result<(), String> {
    if let Some(result) = mrx::switch_workspace(number) {
        return result;
    }
    if exists("bspc") && run("bspc", &["desktop", "-f", &format!("^{number}")]).is_ok() {
        return Ok(());
    }
    run("xdotool", &["set_desktop", &(number - 1).to_string()])
}

fn workspace_step(forward: bool) -> Result<(), String> {
    let desktop = if forward { "next.local" } else { "prev.local" };
    if exists("bspc") && run("bspc", &["desktop", "-f", desktop]).is_ok() {
        return Ok(());
    }
    let by = if forward { "1" } else { "-1" };
    run("xdotool", &["set_desktop", "--relative", "--", by])
}

/// The caller has already confirmed power actions.
pub fn execute(action: &Action) -> Result<(), String> {
    match action {
        Action::Volume(step) => {
            let value = match step {
                Step::Up => "5%+".to_owned(),
                Step::Down => "5%-".to_owned(),
                Step::By(n) => format!("{}%{}", n.unsigned_abs(), if *n < 0 { '-' } else { '+' }),
                Step::Set(p) => format!("{p}%"),
            };
            run(
                "wpctl",
                &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &value],
            )
        }
        Action::Mute => run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
        Action::SetMute(muted) => {
            let value = if *muted { "1" } else { "0" };
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", value])
        }
        Action::Brightness(step) => brightness(step),
        Action::Media(media) => {
            let verb = match media {
                Media::PlayPause => "play-pause",
                Media::Play => "play",
                Media::Pause => "pause",
                Media::Next => "next",
                Media::Previous => "previous",
            };
            run("playerctl", &[verb])
        }
        Action::Workspace(number) => workspace(*number),
        Action::WorkspaceStep(forward) => workspace_step(*forward),
        Action::Open(name) => open(name),
        Action::Url(url) => browse(url),
        Action::Search(query) => browse(&search_address(query)),
        Action::File(name) => open_file(name),
        Action::Time => Ok(()), // answered by the reply itself
        Action::Lock => run("loginctl", &["lock-session"]),
        Action::Shutdown => run("systemctl", &["poweroff"]),
        Action::Restart => run("systemctl", &["reboot"]),
        Action::Suspend => run("systemctl", &["suspend"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_matching_never_guesses_between_two() {
        let apps: Vec<String> = ["Firefox", "Files", "Visual Studio Code"]
            .map(String::from)
            .into();
        assert_eq!(match_app("fire fox", apps.iter()), Some(&apps[0]));
        assert_eq!(match_app("firefighters", apps.iter()), Some(&apps[0]));
        assert_eq!(match_app("studio", apps.iter()), Some(&apps[2]));
        assert_eq!(match_app("fi", apps.iter()), None);
    }

    #[test]
    fn apps_are_found_by_file_name_or_shown_name() {
        let apps: BTreeMap<String, PathBuf> = [
            ("GNU Image Manipulation Program", "/a/gimp.desktop"),
            ("Mail", "/a/org.gnome.Evolution.desktop"),
        ]
        .map(|(n, p)| (n.to_owned(), PathBuf::from(p)))
        .into();
        assert!(find_app("gimp", &apps).is_some());
        assert!(find_app("evolution", &apps).is_some());
        assert!(find_app("blender", &apps).is_none());
    }

    #[test]
    fn a_search_is_encoded_into_the_address() {
        assert_eq!(
            search_address("a&b c"),
            "https://duckduckgo.com/?q=a%26b%20c"
        );
    }

    #[test]
    fn only_existing_documents_inside_home_are_found() {
        let home = std::env::temp_dir().join(format!("zero-test-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::write(home.join("Documents/resume.pdf"), "x").unwrap();
        let found = Some(home.join("Documents/resume.pdf"));
        assert_eq!(find_file("Resume.pdf", &home), found);
        assert_eq!(find_file("~/Documents/resume", &home), found);
        assert_eq!(find_file("missing.txt", &home), None);
        assert_eq!(find_file("~/../resume.pdf", &home), None);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn hidden_desktop_entries_are_skipped() {
        assert_eq!(desktop_name("[Desktop Entry]\nName=A\n"), Some("A".into()));
        assert_eq!(
            desktop_name("[Desktop Entry]\nName=A\nNoDisplay=true\n"),
            None
        );
    }
}
