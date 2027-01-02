//! Requests that need no model: reminders and songs.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{actions, commands, values};

#[derive(Debug, PartialEq)]
pub enum When {
    In(Duration),
    /// Hour (0-23) and minute, the next time the clock shows it.
    At(u32, u32),
}

#[derive(Debug, PartialEq)]
pub enum Extra {
    Remind(String, When),
    Reminders,
    Forget,
    Play(String),
    Stop,
}

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

pub fn understand(text: &str) -> Option<Extra> {
    let all = commands::words(text);
    let mut said: Vec<&str> = all.iter().map(String::as_str).collect();
    while said
        .first()
        .is_some_and(|w| has("please can could you would hey ok okay zero", w))
    {
        said.remove(0);
    }
    let joined = said.join(" ");
    match joined.as_str() {
        "what are my reminders" | "show my reminders" | "list my reminders" => {
            return Some(Extra::Reminders)
        }
        "cancel my reminders"
        | "delete my reminders"
        | "clear my reminders"
        | "cancel all reminders" => return Some(Extra::Forget),
        "stop the song" | "stop song" | "stop the music" | "stop music" | "stop playing" => {
            return Some(Extra::Stop)
        }
        _ => {}
    }
    if said.first() == Some(&"remind") {
        return reminder(text);
    }
    if said.first() == Some(&"play") {
        return song(&said[1..]);
    }
    None
}

fn song(rest: &[&str]) -> Option<Extra> {
    // Controlling what already plays is for the fixed commands.
    let control = "next previous last pause resume it this that again video";
    let plain = "a an the some any me my music media song songs track audio playback \
        playlist player something please current now";
    if rest.is_empty() || rest.iter().any(|w| has(control, w)) {
        return None;
    }
    if rest.iter().all(|w| has(plain, w)) {
        let anything = rest.iter().any(|w| has("a some any something songs", w));
        return anything.then(|| Extra::Play("popular songs".into()));
    }
    let mut name: &[&str] = rest;
    while name.first().is_some_and(|w| has("me the song a", w)) {
        name = &name[1..];
    }
    while name.last().is_some_and(|w| has("song please now", w)) {
        name = &name[..name.len() - 1];
    }
    (!name.is_empty()).then(|| Extra::Play(name.join(" ")))
}

/// "remind me to call mum in ten minutes", "remind me at 5 30 pm to stretch".
fn reminder(text: &str) -> Option<Extra> {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, ',' | '.' | '?' | '!')))
        .collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let start = lower.iter().position(|w| w == "remind")? + 1;
    // Where the time begins: the last "in" or "at" that reads as one.
    let (at, end, when) = (start..words.len()).rev().find_map(|at| {
        if lower[at] != "in" && lower[at] != "at" {
            return None;
        }
        // The shortest run of words that reads as the whole time.
        let end = lower[at + 1..]
            .iter()
            .position(|w| has("to about that", w))
            .map_or(words.len(), |n| at + 1 + n);
        let phrase = lower[at + 1..end].join(" ");
        let when = if lower[at] == "in" {
            let time = values::duration(&phrase)?;
            When::In(Duration::from_secs(crate::agent::seconds(&time)?))
        } else {
            clock(&phrase)?
        };
        Some((at, end, when))
    })?;
    let mut what: Vec<&str> = words[start..at].to_vec();
    what.extend(&words[end..]);
    while what
        .first()
        .is_some_and(|w| has("me to that about", &w.to_lowercase()))
    {
        what.remove(0);
    }
    let what = what.join(" ");
    let what = if what.is_empty() {
        "your reminder".into()
    } else {
        what
    };
    Some(Extra::Remind(what, when))
}

/// "5 pm", "5:30 p.m.", "17 45".
fn clock(phrase: &str) -> Option<When> {
    let phrase = phrase.replace("p.m", "pm").replace("a.m", "am");
    let mut numbers = Vec::new();
    let mut half = None;
    for word in phrase.split([' ', ':', '.']).filter(|w| !w.is_empty()) {
        let (digits, suffix) = word.split_at(
            word.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(word.len()),
        );
        if !digits.is_empty() {
            numbers.push(digits.parse::<u32>().ok()?);
        }
        match suffix {
            "" | "oclock" | "o'clock" => {}
            "am" => half = Some(0),
            "pm" => half = Some(12),
            _ => return None,
        }
    }
    let (mut hour, minute) = match numbers[..] {
        [hour] => (hour, 0),
        [hour, minute] => (hour, minute),
        _ => return None,
    };
    if let Some(half) = half {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + half;
    }
    (hour < 24 && minute < 60).then_some(When::At(hour, minute))
}

/// Seconds from `now` (seconds after midnight) to the next `hour:minute`.
/// Without "am" or "pm" the nearer of the two is meant.
fn wait(hour: u32, minute: u32, now: u32, either: bool) -> u32 {
    let to = |hour: u32| (hour * 3600 + minute * 60 + 86_400 - now - 1) % 86_400 + 1;
    if either && (1..=12).contains(&hour) {
        to(hour % 12).min(to(hour % 12 + 12))
    } else {
        to(hour)
    }
}

pub fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// When a reminder is due, as seconds since 1970.
pub fn due(when: &When, heard: &str) -> Option<u64> {
    let seconds = match *when {
        When::In(time) => time.as_secs(),
        When::At(hour, minute) => {
            let now = Command::new("date").arg("+%H %M %S").output().ok()?;
            let now: Vec<u32> = String::from_utf8_lossy(&now.stdout)
                .split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect();
            let [h, m, s] = now[..] else { return None };
            let heard = heard.to_lowercase().replace('.', "");
            let said = commands::words(&heard);
            let either = !said.iter().any(|w| w.ends_with("am") || w.ends_with("pm"));
            u64::from(wait(hour, minute, h * 3600 + m * 60 + s, either))
        }
    };
    Some(epoch() + seconds)
}

/// Reminders still ahead, from the file. Past ones are left out.
pub fn load(data: &Path) -> Vec<(u64, String)> {
    let text = std::fs::read_to_string(data.join("reminders.tsv")).unwrap_or_default();
    let now = epoch();
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(at, what)| Some((at.parse().ok()?, what.to_owned())))
        .filter(|(at, _)| *at > now)
        .collect()
}

/// Written only when a reminder is added or they are cleared.
pub fn save(data: &Path, reminders: &[(u64, String)]) -> Result<(), String> {
    let text: String = reminders
        .iter()
        .map(|(at, what)| format!("{at}\t{}\n", what.replace(['\t', '\n'], " ")))
        .collect();
    std::fs::write(data.join("reminders.tsv"), text).map_err(|e| format!("reminders: {e}"))
}

/// Plays the first match: in the background with mpv and yt-dlp when both are
/// there, otherwise `None` so that the browser can show the search.
pub fn play(name: &str) -> Option<Child> {
    if !actions::exists("mpv") || !actions::exists("yt-dlp") {
        return None;
    }
    Command::new("mpv")
        .args([
            "--no-video",
            "--really-quiet",
            "--ytdl-raw-options=no-cache-dir=",
        ])
        .arg(format!("ytdl://ytsearch1:{name}"))
        .env_remove("LD_LIBRARY_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

pub fn search_url(name: &str) -> String {
    let query: String = commands::words(name).join("+");
    format!("https://www.youtube.com/results?search_query={query}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(name: &str) -> Option<Extra> {
        Some(Extra::Play(name.into()))
    }

    #[test]
    fn songs_are_told_apart_from_controls() {
        assert_eq!(understand("Play Despacito."), play("despacito"));
        assert_eq!(
            understand("please play the song Vaathi Coming"),
            play("vaathi coming")
        );
        assert_eq!(understand("play a song"), play("popular songs"));
        assert_eq!(understand("play"), None);
        assert_eq!(understand("play the music"), None);
        assert_eq!(understand("play the next song"), None);
        assert_eq!(understand("stop the music"), Some(Extra::Stop));
    }

    #[test]
    fn reminders_have_words_and_a_time() {
        let is = |text, what: &str, when| {
            assert_eq!(
                understand(text),
                Some(Extra::Remind(what.into(), when)),
                "{text}"
            );
        };
        let minutes = |n: u64| When::In(Duration::from_secs(n * 60));
        is(
            "Remind me to call Mum in ten minutes.",
            "call Mum",
            minutes(10),
        );
        is("remind me in 2 hours to stretch", "stretch", minutes(120));
        is(
            "remind me to join the class at 5:30 p.m.",
            "join the class",
            When::At(17, 30),
        );
        is(
            "remind me at 9 am about the exam",
            "the exam",
            When::At(9, 0),
        );
        assert_eq!(understand("remind me to look at the logs"), None);
    }

    #[test]
    fn the_next_matching_time_is_chosen() {
        let now = 14 * 3600; // 14:00
        assert_eq!(wait(15, 0, now, false), 3600);
        assert_eq!(wait(9, 0, now, false), 19 * 3600);
        assert_eq!(wait(5, 0, now, true), 3 * 3600);
        assert_eq!(wait(14, 0, now, false), 86_400);
    }
}
