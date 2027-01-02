//! Settings: `~/.config/zero/config`, written only when one is changed. A
//! `ZERO_<NAME>` variable, when set, wins over the file.

use std::path::PathBuf;

/// What the settings app may change, with the value used when unset.
pub const SETTINGS: [(&str, &str); 7] = [
    ("WAKE_DEVICE", ""),
    ("WAKE_THRESHOLD", "0.25"),
    ("WAKE_HOLD_MS", "2000"),
    ("AWAKE_SECONDS", "0"),
    ("START_AWAKE", "0"),
    ("REPLIES", "1"),
    ("OVERLAY", "1"),
];

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/zero/config"))
}

fn find<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim())
}

pub fn get(name: &str) -> Option<String> {
    std::env::var(format!("ZERO_{name}"))
        .ok()
        .or_else(|| {
            let text = std::fs::read_to_string(path()?).ok()?;
            find(&text, name).map(str::to_owned)
        })
        .filter(|value| !value.is_empty())
}

pub fn number(name: &str, default: u64) -> u64 {
    get(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

pub fn on(name: &str, default: bool) -> bool {
    number(name, u64::from(default)) == 1
}

/// The file with one setting changed; an empty value removes it.
fn changed(text: &str, name: &str, value: &str) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            line.split_once('=')
                .is_none_or(|(key, _)| key.trim() != name)
        })
        .map(str::to_owned)
        .collect();
    if !value.is_empty() {
        lines.push(format!("{name}={value}"));
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

pub fn set(name: &str, value: &str) -> Result<(), String> {
    if !SETTINGS.iter().any(|(key, _)| *key == name) {
        return Err(format!("no such setting: {name}"));
    }
    if value.chars().any(char::is_control) {
        return Err("a setting is one line".into());
    }
    let path = path().ok_or("HOME is not set")?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, changed(&old, name, value)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_setting_changes_at_a_time() {
        let text = changed("# mine\nREPLIES=0\n", "OVERLAY", "0");
        assert_eq!(text, "# mine\nREPLIES=0\nOVERLAY=0\n");
        assert_eq!(find(&text, "REPLIES"), Some("0"));
        assert_eq!(changed(&text, "REPLIES", ""), "# mine\nOVERLAY=0\n");
    }
}
