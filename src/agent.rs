//! Agent mode: what a request outside the fixed commands asks for. A few
//! fixed rules come first, then the intent classifier names the action and code
//! reads every value from the request itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::actions::{self, Action, Media, Step};
use crate::commands::words;
use crate::intent::{Guess, Intent};
use crate::values;

#[derive(Debug, PartialEq, Eq)]
pub struct Choice {
    pub tool: String,
    pub argument: String,
    /// False for the model's weaker guesses, which are only offered.
    pub sure: bool,
}

fn choice(tool: &str, argument: &str) -> Choice {
    Choice {
        tool: tool.to_owned(),
        argument: argument.to_owned(),
        sure: true,
    }
}

/// The request holds a refusal. A bare "not" is left alone, and so is a
/// complaint: "I don't like this one" asks for something.
fn refused(said: &[String]) -> bool {
    let text = format!(" {} ", said.join(" "))
        .replace(" dont like ", " ")
        .replace(" dont want to hear ", " ");
    said.first().is_some_and(|w| w == "no")
        || [
            " dont ",
            " never ",
            " do not ",
            " no need ",
            " not asking ",
            " not requesting ",
        ]
        .iter()
        .any(|phrase| text.contains(phrase))
}

/// The request talks about something instead of asking for it.
fn only_mentioned(said: &[String]) -> bool {
    let text = format!(" {} ", said.join(" "));
    [
        " i was ",
        " i remember ",
        " i used to ",
        " yesterday ",
        " last night ",
        " last week ",
        " thinking about ",
        " maybe ",
        " can you explain ",
        " what does ",
        " what happens ",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

/// Requests that need no model: the words to type or search for are already in
/// the sentence, and a few phrases have only one meaning.
fn direct(text: &str) -> Option<Choice> {
    let text = text.trim();
    let said = words(text);
    let starts = |list: &[&str]| {
        list.iter().any(|start| {
            text.get(..start.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(start))
        })
    };
    // Words to be typed are text, whatever they say.
    if starts(&["type ", "type:", "write out", "put the words"]) {
        if let Some(typed) = values::dictation(text) {
            return Some(choice("type_text", &typed));
        }
    }
    let asked = text.trim_end_matches(['.', '!']).to_ascii_lowercase();
    if starts(&["search the web for ", "search for ", "look up ", "google "])
        || asked.ends_with("search it up")
        || asked.ends_with("look it up")
    {
        return values::query(text).map(|q| choice("web_search", &q));
    }
    if refused(&said) || only_mentioned(&said) {
        return None;
    }
    let has = |word: &str| said.iter().any(|w| w == word);
    let joined = said.join(" ");
    if starts(&["open ", "visit ", "go to ", "take me to ", "load "]) {
        if let Some(url) = values::address(text) {
            return Some(choice("open_url", &url));
        }
    }
    if has("timer") || has("countdown") || has("remind") {
        if let Some(time) = values::duration(text) {
            return Some(choice("timer", &time));
        }
    }
    if has("skip") && (has("song") || has("track")) {
        return Some(choice("media", "next"));
    }
    for tool in ["volume", "brightness"] {
        let full = said.len() <= 4 && (has("full") || has("max") || has("maximum"));
        if has(tool) && (full || joined.contains("all the way up")) {
            return Some(choice(tool, "100"));
        }
    }
    None
}

/// Sites people name without an address.
const SITES: [(&str, &str); 10] = [
    ("youtube", "youtube.com"),
    ("gmail", "mail.google.com"),
    ("google maps", "maps.google.com"),
    ("google", "google.com"),
    ("wikipedia", "wikipedia.org"),
    ("github", "github.com"),
    ("whatsapp", "web.whatsapp.com"),
    ("chatgpt", "chatgpt.com"),
    ("linkedin", "linkedin.com"),
    ("instagram", "instagram.com"),
];

/// "open <something known>": an installed app, a well-known site or one of the
/// home folders, said in full. Nothing is guessed.
fn named(text: &str, installed: &BTreeMap<String, PathBuf>) -> Option<Choice> {
    let said = words(text);
    if refused(&said) || only_mentioned(&said) {
        return None;
    }
    let mut rest = said.join(" ");
    for start in ["please ", "can you ", "could you "] {
        rest = rest.strip_prefix(start).unwrap_or(&rest).to_owned();
    }
    let verb = [
        "open up ",
        "open ",
        "launch ",
        "start ",
        "visit ",
        "go to ",
        "take me to ",
        "bring up ",
        "show me ",
    ]
    .iter()
    .find(|verb| rest.starts_with(**verb))?;
    let mut rest = rest[verb.len()..].to_owned();
    for end in [
        " please",
        " for me",
        " in the browser",
        " website",
        " site",
        " app",
    ] {
        rest = rest.strip_suffix(end).unwrap_or(&rest).to_owned();
    }
    let rest = rest.strip_prefix("the ").unwrap_or(&rest);
    let rest = rest.strip_prefix("my ").unwrap_or(rest);
    if actions::exact_app(rest, installed) {
        return Some(choice("open_app", rest));
    }
    if let Some((_, site)) = SITES.iter().find(|(name, _)| *name == rest) {
        return Some(choice("open_url", &format!("https://{site}")));
    }
    let folder = rest.strip_suffix(" folder").unwrap_or(rest);
    actions::FOLDERS
        .iter()
        .find(|f| !f.is_empty() && f.eq_ignore_ascii_case(folder))
        .map(|f| choice("open_file", &format!("~/{f}")))
}

/// Words that ask for something and so never name an app.
const ASKING: &str = "open launch start bring show run get fire pull up the a an my me \
    please can could would you for to i need want some app application program";

/// Kinds of app and the words that ask for one without naming it.
const KINDS: [(&str, &str); 12] = [
    ("file manager", "file_manager"),
    ("terminal", "terminal"),
    ("command line", "terminal"),
    ("calculator", "calculator"),
    ("text editor", "text_editor"),
    ("music player", "music_player"),
    ("video player", "video_player"),
    ("settings", "settings"),
    ("system monitor", "system_monitor"),
    ("task manager", "system_monitor"),
    ("browser", "browser"),
    ("vs code", "code"),
];

/// The app a request names: an installed one, or a kind of app.
fn app(text: &str, installed: &BTreeMap<String, PathBuf>) -> Option<String> {
    let said = words(text);
    let asking = |w: &String| ASKING.split_whitespace().any(|a| a == w);
    let line = format!(" {} ", said.join(" "));
    if let Some((_, kind)) = KINDS.iter().find(|(k, _)| line.contains(&format!(" {k} "))) {
        return Some((*kind).to_owned());
    }
    // The longest run of words that finds one installed app. Of two equally
    // long runs the longer name wins: "check mail in Evolution".
    (1..=3).rev().find_map(|size| {
        said.windows(size)
            // "fire fox" holds a word of asking and is still an app's full name.
            .map(|run| (run, run.join(" ")))
            .filter(|(run, name)| {
                !run.iter().any(asking) || (run.len() > 1 && actions::exact_app(name, installed))
            })
            .map(|(_, name)| name)
            .filter(|name| name.len() > 2 && actions::find_app(name, installed).is_some())
            .max_by_key(String::len)
    })
}

/// Turns the classifier's action into a tool and a value the request holds.
fn interpret(text: &str, label: &str, installed: &BTreeMap<String, PathBuf>) -> Choice {
    let nothing = || choice("none", "");
    let said = words(text);
    let (tool, detail) = match label.split_once('_') {
        Some((tool @ ("volume" | "brightness" | "media" | "power"), detail)) => (tool, detail),
        _ => (label, ""),
    };
    // A search or typed words may be about anything, a mention included.
    let free = matches!(tool, "web_search" | "type_text");
    if tool == "none" || refused(&said) || (!free && only_mentioned(&said)) {
        return nothing();
    }
    let value = match (tool, detail) {
        ("volume", "mute" | "unmute") | ("media" | "power", _) => Some(detail.to_owned()),
        ("lock", _) => Some(String::new()),
        ("open_app", _) => app(text, installed),
        _ => {
            let hint = match detail {
                "up" => "+10",
                "down" => "-10",
                _ => "",
            };
            values::read(tool, text, hint)
        }
    };
    value.map_or_else(nothing, |value| choice(tool, &value))
}

/// `classify` names the action and says whether it is sure of it; it is only
/// asked when no fixed rule applies.
pub fn decide(
    text: &str,
    installed: &BTreeMap<String, PathBuf>,
    classify: impl FnOnce(&str) -> Result<Guess, String>,
) -> Result<Choice, String> {
    match direct(text).or_else(|| named(text, installed)) {
        Some(found) => Ok(found),
        None => {
            let guess = classify(text)?;
            let mut found = interpret(text, &guess.label, installed);
            found.sure = guess.sure || found.tool == "none";
            Ok(found)
        }
    }
}

/// What ZERO has to do for a choice.
#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    Act(Action),
    Type(String),
    Timer(Duration),
}

impl Task {
    /// Hard to take back, so it waits for "confirm".
    pub fn needs_confirm(&self) -> bool {
        match self {
            Self::Act(action) => action.is_power() || *action == Action::Lock,
            Self::Type(_) => true,
            Self::Timer(_) => false,
        }
    }
}

fn step(value: &str) -> Option<Step> {
    match value.strip_prefix('+') {
        Some(up) => up.parse().ok().map(Step::By),
        None if value.starts_with('-') => value.parse().ok().map(Step::By),
        None => value.parse().ok().filter(|p| *p <= 100).map(Step::Set),
    }
}

pub fn task(found: &Choice) -> Option<Task> {
    let value = found.argument.as_str();
    let action = match found.tool.as_str() {
        "volume" if value == "mute" => Action::SetMute(true),
        "volume" if value == "unmute" => Action::SetMute(false),
        "volume" => Action::Volume(step(value)?),
        "brightness" => Action::Brightness(step(value)?),
        "media" => Action::Media(match value {
            "play" => Media::Play,
            "pause" => Media::Pause,
            "next" => Media::Next,
            "previous" => Media::Previous,
            _ => return None,
        }),
        "workspace" => match value {
            "next" => Action::WorkspaceStep(true),
            "previous" => Action::WorkspaceStep(false),
            number => Action::Workspace(number.parse().ok()?),
        },
        "open_app" => Action::Open(value.to_owned()),
        "open_url" => Action::Url(value.to_owned()),
        "web_search" => Action::Search(value.to_owned()),
        "open_file" => Action::File(value.to_owned()),
        "lock" => Action::Lock,
        "power" => match value {
            "shutdown" => Action::Shutdown,
            "reboot" => Action::Restart,
            "suspend" => Action::Suspend,
            _ => return None,
        },
        "type_text" => return Some(Task::Type(value.to_owned())),
        "timer" => return seconds(value).map(|s| Task::Timer(Duration::from_secs(s))),
        _ => return None,
    };
    Some(Task::Act(action))
}

pub fn seconds(text: &str) -> Option<u64> {
    let (mut total, mut number) = (0_u64, 0_u64);
    let mut any = false;
    for c in text.trim().chars() {
        match c {
            '0'..='9' => number = number.checked_mul(10)? + u64::from(c as u8 - b'0'),
            'h' | 'm' | 's' => {
                let unit = match c {
                    'h' => 3600,
                    'm' => 60,
                    _ => 1,
                };
                total = total.checked_add(number.checked_mul(unit)?)?;
                number = 0;
                any = true;
            }
            _ => return None,
        }
    }
    (any && number == 0).then_some(total)
}

fn address(url: &str) -> String {
    let url = url.trim().to_ascii_lowercase();
    let url = url.strip_prefix("https://").unwrap_or(&url);
    let url = url.strip_prefix("www.").unwrap_or(url);
    url.trim_end_matches('/').to_owned()
}

/// Whether two arguments would do the same thing. The size of a relative step
/// ("a bit louder") is a matter of taste, so only its direction counts.
fn same_argument(tool: &str, got: &str, want: &str) -> bool {
    let (got, want) = (got.trim(), want.trim());
    match tool {
        "none" | "lock" => true,
        "volume" | "brightness" => {
            let sign = |s: &str| s.chars().next().filter(|c| matches!(c, '+' | '-'));
            match sign(want) {
                Some(direction) => sign(got) == Some(direction),
                None => got.trim_end_matches('%').eq_ignore_ascii_case(want),
            }
        }
        "timer" => seconds(got).is_some() && seconds(got) == seconds(want),
        "open_url" => address(got) == address(want),
        "open_app" => {
            let name = |s: &str| {
                let joined = words(s).join("");
                match joined.as_str() {
                    "vscode" | "visualstudiocode" => "code".to_owned(),
                    "files" => "filemanager".to_owned(),
                    _ => joined,
                }
            };
            name(got) == name(want)
        }
        "open_file" => words(got) == words(want),
        "web_search" => {
            // Wording may differ; most of the words must be shared.
            let (got, want) = (words(got), words(want));
            let shared = want.iter().filter(|w| got.contains(w)).count();
            !want.is_empty() && shared * 4 >= want.len() * 3 && got.len() <= want.len() * 2
        }
        "type_text" => words(got) == words(want),
        _ => got.eq_ignore_ascii_case(want),
    }
}

/// Test rows: request, expected tool, argument. The first line is a header.
fn cases(text: &str) -> Vec<(&str, &str, &str)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.split('\t');
            Some((
                cells.next()?,
                cells.next()?,
                cells.next().unwrap_or_default(),
            ))
        })
        .collect()
}

pub fn eval(data: &Path, file: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let cases = cases(&text);
    if cases.is_empty() {
        return Err("no test requests".into());
    }
    let mut intent = Intent::load(data)?;
    let apps = actions::installed_apps();
    let (mut right, mut wrong) = (0, 0);
    let (mut asked, mut asked_right) = (0, 0);
    let (mut total, mut slowest) = (Duration::ZERO, Duration::ZERO);
    for &(request, tool, argument) in &cases {
        let started = Instant::now();
        let got = decide(request, &apps, |text| intent.label(text))?;
        let took = started.elapsed();
        total += took;
        slowest = slowest.max(took);
        let matches = got.tool == tool && same_argument(tool, &got.argument, argument);
        if !got.sure {
            // Only offered: nothing happens unless "confirm" is said.
            asked += 1;
            asked_right += usize::from(matches);
            println!(
                "ask   {request}\n      expected {tool} {argument}\n      offered  {} {}",
                got.tool, got.argument
            );
        } else if matches {
            right += 1;
        } else {
            // Doing nothing by mistake is a miss; doing something else is wrong.
            let harmful = got.tool != "none";
            wrong += usize::from(harmful);
            println!(
                "{} {request}\n      expected {tool} {argument}\n      got      {} {}",
                if harmful { "WRONG" } else { "miss " },
                got.tool,
                got.argument
            );
        }
    }
    println!("\nRight: {right}/{}\nWrong action: {wrong}", cases.len());
    println!("Would ask: {asked}, of which {asked_right} right");
    println!(
        "Time per request: {:.1} s average, {:.1} s slowest",
        total.as_secs_f64() / cases.len() as f64,
        slowest.as_secs_f64()
    );
    let pass = right * 10 >= cases.len() * 9 && wrong == 0 && slowest < Duration::from_secs(5);
    println!("{}", if pass { "PASS" } else { "NOT YET" });
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_names_need_no_model() {
        let apps = std::collections::BTreeMap::from([(
            "Google Chrome".to_owned(),
            std::path::PathBuf::from("/usr/share/applications/google-chrome.desktop"),
        )]);
        let is = |text, tool: &str, argument: &str| {
            let found = super::named(text, &apps).expect(text);
            assert_eq!(
                (found.tool.as_str(), found.argument.as_str()),
                (tool, argument)
            );
        };
        is("Open Google Chrome.", "open_app", "google chrome");
        is("take me to Gmail", "open_url", "https://mail.google.com");
        is("show me my downloads folder", "open_file", "~/Downloads");
        assert!(super::named("don't open google chrome", &apps).is_none());
        assert!(super::named("open something else", &apps).is_none());
    }

    use super::*;

    #[test]
    fn arguments_match_by_what_they_do() {
        assert!(same_argument("volume", "+5", "+10"));
        assert!(!same_argument("volume", "-10", "+10"));
        assert!(!same_argument("volume", "10", "+10"));
        assert!(same_argument("brightness", "50%", "50"));
        assert!(same_argument("timer", "90m", "1h30m"));
        assert!(!same_argument("timer", "90", "90s"));
        assert!(same_argument(
            "open_url",
            "https://www.youtube.com/",
            "https://youtube.com"
        ));
        assert!(same_argument("open_app", "VS Code", "code"));
        assert!(!same_argument("type_text", "hello", "hello world"));
    }

    #[test]
    fn words_to_type_or_search_are_taken_from_the_request() {
        let found = |text| direct(text).map(|c| (c.tool, c.argument));
        let is = |tool: &str, value: &str| Some((tool.to_owned(), value.to_owned()));
        assert_eq!(
            found("Type the words shut down the computer."),
            is("type_text", "shut down the computer")
        );
        assert_eq!(
            found("Look up why wifi is not working"),
            is("web_search", "why wifi is not working")
        );
        assert_eq!(
            found("How do I mount a disk? Look it up."),
            is("web_search", "How do I mount a disk")
        );
        assert_eq!(found("Skip this track"), is("media", "next"));
        assert_eq!(found("Don't skip this track"), None);
        assert_eq!(found("What type of CPU is this"), None);
    }

    #[test]
    fn values_come_from_the_request_and_refusals_do_nothing() {
        let apps = BTreeMap::new();
        let found = |text, label: &str| {
            let c = interpret(text, label, &apps);
            (c.tool, c.argument)
        };
        let is = |tool: &str, value: &str| (tool.to_owned(), value.to_owned());
        assert_eq!(
            found("Nudge the loudness up by five", "volume_up"),
            is("volume", "+5")
        );
        assert_eq!(
            found("Fix that, I muted it earlier", "volume_unmute"),
            is("volume", "unmute")
        );
        assert_eq!(
            found("That update needs a reboot", "power_reboot"),
            is("power", "reboot")
        );
        assert_eq!(found("Don't lock it", "lock"), is("none", ""));
        assert_eq!(found("Go to that site", "open_url"), is("none", ""));
        assert_eq!(
            found("Start the file manager", "open_app"),
            is("open_app", "file_manager")
        );
        assert_eq!(found("Open the thing", "open_app"), is("none", ""));
    }

    #[test]
    fn only_risky_tasks_wait_for_confirm() {
        let risky = |tool, value| task(&choice(tool, value)).map(|t| t.needs_confirm());
        assert_eq!(risky("power", "suspend"), Some(true));
        assert_eq!(risky("lock", ""), Some(true));
        assert_eq!(risky("type_text", "hello"), Some(true));
        assert_eq!(risky("volume", "-5"), Some(false));
        assert_eq!(risky("open_app", "gimp"), Some(false));
        assert_eq!(risky("timer", "8m"), Some(false));
        assert_eq!(risky("none", ""), None);
    }

    #[test]
    fn the_shipped_test_list_is_readable() {
        assert_eq!(cases(include_str!("../tests/agent_requests.tsv")).len(), 60);
    }
}
