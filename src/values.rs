//! Reads the value of an action from the request itself. The model only chooses
//! the tool: a small model copies numbers and names badly, and a value it made
//! up must never be acted on.

use crate::commands::words;

/// Words that end a spoken name when read backwards from its extension.
const BEFORE_NAME: &str = "open find show me the my a an called named file files document \
    image photo script bring up i want to read need load visit go take navigate straight at of \
    website site please can you could would lets let get see on put this that launch in from \
    spreadsheet screenshot notes documents downloads folder folders folder's downloaded";
const ENDINGS: &str = "com org net io co edu in dev ai cc gov";
const EXTENSIONS: &str = "pdf docx doc txt md py rs c cpp sh sql json yaml toml xlsx csv tsv \
    pptx odp odt ods zip tar gz jpg jpeg png webp svg mp3 mp4 wav log ini epub";

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

fn small(word: &str) -> Option<u64> {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    if let Some(n) = SMALL.iter().position(|s| *s == word) {
        return Some(n as u64);
    }
    TENS.iter()
        .position(|t| *t == word)
        .map(|n| (n as u64 + 2) * 10)
}

/// The words of a request with spoken numbers written as digits.
fn numbered(text: &str) -> Vec<String> {
    let said = words(text);
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < said.len() {
        let word = said[at].as_str();
        let next = said.get(at + 1).map(String::as_str);
        let Some(mut n) = small(word) else {
            out.push(word.to_owned());
            at += 1;
            continue;
        };
        at += 1;
        if next == Some("hundred") {
            n *= 100;
            at += 1;
            let skip = usize::from(said.get(at).is_some_and(|w| w == "and"));
            if let Some(rest) = said.get(at + skip).and_then(|w| small(w)) {
                n += rest;
                at += skip + 1;
            }
        }
        if n % 10 == 0 && n >= 20 {
            if let Some(unit) = said
                .get(at)
                .and_then(|w| small(w))
                .filter(|u| (1..10).contains(u))
            {
                n += unit;
                at += 1;
            }
        }
        out.push(n.to_string());
    }
    out
}

/// A percentage named in the request.
fn percentage(said: &[String]) -> Option<u64> {
    let text = format!(" {} ", said.join(" "));
    let any = |phrases: &[&str]| phrases.iter().any(|p| text.contains(p));
    if any(&[" 3 quarters ", " 3 quarter "]) {
        return Some(75);
    }
    if any(&[" quarter "]) {
        return Some(25);
    }
    if let Some(n) = said
        .iter()
        .find_map(|w| w.parse().ok().filter(|n| *n <= 100))
    {
        return Some(n);
    }
    if any(&[" half "]) {
        return Some(50);
    }
    any(&[
        " max ",
        " maximum ",
        " full ",
        " fully ",
        " brightest ",
        " all the way up ",
    ])
    .then_some(100)
}

fn level(tool: &str, text: &str, model: &str) -> Option<String> {
    let said = numbered(text);
    let any = |list: &str| said.iter().any(|w| has(list, w));
    if tool == "volume" {
        if any("unmute") {
            return Some("unmute".into());
        }
        if any("mute silent silence") && !any("almost barely") {
            return Some("mute".into());
        }
        if model == "unmute" {
            return Some(model.into());
        }
    }
    let joined = format!(" {} ", said.join(" "));
    // "blasting at full force" and "louder than it needs" name no target.
    let complaint = any("too than blasting");
    // A bare "up" or "down" is a direction, except in a complaint ("up too high").
    let up = any("increase raise boost add")
        || joined.contains(" turn up ")
        || (!complaint && any("up"));
    let down = any("decrease reduce lower")
        || joined.contains(" turn down ")
        || said.first().is_some_and(|w| w == "dim")
        || (!complaint && any("down"));
    let proposed = model.chars().next().filter(|c| matches!(c, '+' | '-'));
    let direction = match (up, down) {
        (true, false) => Some('+'),
        (false, true) => Some('-'),
        _ => proposed,
    };
    let relative = any("by louder quieter brighter dimmer more less");
    match percentage(&said).filter(|_| !complaint) {
        Some(n) if relative && !any("to at") => direction.map(|d| format!("{d}{n}")),
        Some(n) => Some(n.to_string()),
        // No amount was said, so only a small step is safe.
        None => direction.map(|d| format!("{d}10")),
    }
}

fn workspace(text: &str, model: &str) -> Option<String> {
    const ORDINALS: [&str; 9] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
    ];
    let said = numbered(text);
    let number = said.iter().find_map(|w| {
        w.parse::<usize>()
            .ok()
            .or_else(|| ORDINALS.iter().position(|o| o == w).map(|i| i + 1))
            .filter(|n| (1..=9).contains(n))
    });
    let any = |list: &str| said.iter().any(|w| has(list, w));
    // "far right" and "far left" are the two ends of the row.
    let joined = said.join(" ");
    if joined.contains("far right") {
        return Some("9".into());
    }
    if joined.contains("far left") {
        return Some("1".into());
    }
    let next = any("next forward ahead right");
    let previous = any("previous back before behind left last");
    // "one workspace back" is a direction, not workspace 1.
    match number {
        Some(n) if n != 1 || !(next || previous) => Some(n.to_string()),
        _ if next && !previous => Some("next".into()),
        _ if previous && !next => Some("previous".into()),
        _ => matches!(model, "next" | "previous").then(|| model.to_owned()),
    }
}

/// A length of time, such as "two and a half hours", as "2h30m".
pub fn duration(text: &str) -> Option<String> {
    let said = numbered(text);
    let word = |at: usize| said.get(at).map_or("", String::as_str);
    let size = |unit: &str| match unit.trim_end_matches('s') {
        "hour" | "hr" => Some(3600),
        "minute" | "min" => Some(60),
        "second" | "sec" => Some(1),
        "day" => Some(86_400),
        _ => None,
    };
    let mut total = 0_u64;
    for at in 0..said.len() {
        let Some(unit) = size(word(at)) else { continue };
        let number = |w: &str| w.parse::<u64>().ok();
        // "half an hour", "3 quarters of an hour": the small words say nothing.
        let mut before: Vec<&str> = said[..at].iter().map(String::as_str).collect();
        while before
            .last()
            .is_some_and(|w| matches!(*w, "a" | "an" | "of"))
        {
            before.pop();
        }
        let back = |n: usize| before.len().checked_sub(n).map_or("", |i| before[i]);
        let whole = |from: usize| match (back(from), number(back(from + 1))) {
            ("and", Some(n)) => n,
            _ => 0,
        };
        let amount = if let Some(n) = number(back(1)) {
            Some(n * unit)
        } else if back(1) == "half" {
            // "2 and a half hours" puts the fraction before the unit.
            let whole = if back(2) == "a" { whole(3) } else { whole(2) };
            Some(whole * unit + unit / 2)
        } else if matches!(back(1), "quarter" | "quarters") {
            let count = number(back(2));
            let skip = if count.is_some() || back(2) == "a" {
                3
            } else {
                2
            };
            Some(whole(skip) * unit + count.unwrap_or(1) * unit / 4)
        } else if matches!(word(at.wrapping_sub(1)), "a" | "an") {
            Some(unit)
        } else {
            None
        };
        total += amount.unwrap_or(0);
        // "1 hour and a half" puts the fraction after the unit.
        if word(at + 1) == "and" && word(at + 2) == "a" && word(at + 3) == "half" {
            total += unit / 2;
        }
    }
    if total == 0 || total > 86_400 {
        return None;
    }
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    let mut out = String::new();
    for (n, unit) in [(hours, 'h'), (minutes, 'm'), (seconds, 's')] {
        if n > 0 {
            out.push_str(&format!("{n}{unit}"));
        }
    }
    Some(out)
}

struct Word {
    text: String,
    /// Written from a spoken "dot" or "dash".
    spoken: bool,
    /// A comma or colon followed it.
    ends: bool,
}

/// The request's words with "a dot b" and "a dash b" written as "a.b" and "a-b".
fn spoken_names(text: &str) -> Vec<Word> {
    let edge = |c: char| ".,;:!?\"'".contains(c);
    let mut raw = text.split_whitespace();
    let mut out: Vec<Word> = Vec::new();
    while let Some(word) = raw.next() {
        let ends = word.ends_with([',', ':', ';']);
        let word = word.trim_matches(edge);
        let joint = match word.to_ascii_lowercase().as_str() {
            "" => continue,
            "dot" => '.',
            "dash" => '-',
            _ => {
                out.push(Word {
                    text: word.to_owned(),
                    spoken: false,
                    ends,
                });
                continue;
            }
        };
        if let (Some(last), Some(next)) = (out.last_mut(), raw.next()) {
            last.text.push(joint);
            last.text.push_str(next.trim_matches(edge));
            last.spoken = true;
        }
    }
    out
}

/// The words before `end` that belong to the name ending there.
fn name_before(all: &[Word], end: usize) -> Vec<&str> {
    let mut start = end;
    while start > 0 {
        let word = &all[start - 1];
        let lower = word.text.to_ascii_lowercase();
        if word.ends
            || has(BEFORE_NAME, &lower)
            || (lower.contains('.') && !lower.starts_with("www."))
        {
            break;
        }
        start -= 1;
    }
    all[start..end].iter().map(|w| w.text.as_str()).collect()
}

/// A web address named in the request.
pub fn address(text: &str) -> Option<String> {
    let all = spoken_names(text);
    let bare = |w: &str| {
        w.to_ascii_lowercase()
            .trim_start_matches("https://")
            .to_owned()
    };
    let (at, found) = all.iter().enumerate().find(|(_, word)| {
        let word = bare(&word.text);
        let host = word.split('/').next().unwrap_or_default();
        host.rsplit_once('.')
            .is_some_and(|(name, end)| !name.is_empty() && has(ENDINGS, end))
    })?;
    let mut host = bare(&found.text);
    if found.spoken {
        // "linux foundation dot org": the words before belong to the name.
        let before = name_before(&all, at);
        let mut joined = String::new();
        for (i, word) in before.iter().enumerate() {
            let word = word.to_ascii_lowercase();
            match small(&word) {
                // "w three schools"
                Some(n) if i > 0 && before[i - 1].len() == 1 => joined.push_str(&n.to_string()),
                _ => joined.push_str(&word),
            }
        }
        // "www dot fedora project dot org"
        if let Some(first) = joined.strip_prefix("www.") {
            joined = first.to_owned();
        }
        host.insert_str(0, &joined);
    }
    let host = host.strip_prefix("www.").unwrap_or(&host);
    Some(format!("https://{host}"))
}

fn url(text: &str, model: &str) -> Option<String> {
    if let Some(found) = address(text) {
        return Some(found);
    }
    // A site named without its address: the model's answer must share a name
    // with what was said.
    let said = words(text);
    let spoken = said.join("");
    let host = model.strip_prefix("https://")?.split('/').next()?;
    let (names, _) = host.rsplit_once('.')?;
    let ordinary = "the open visit website site page official web my take load";
    names
        .split(['.', '-'])
        .filter(|n| n.len() > 2 && *n != "www")
        .any(|name| {
            spoken.contains(name)
                || said
                    .iter()
                    .any(|w| w.len() > 2 && !has(ordinary, w) && name.contains(w.as_str()))
        })
        .then(|| model.to_owned())
}

fn file(text: &str) -> Option<String> {
    let all = spoken_names(text);
    let lower: Vec<String> = all.iter().map(|w| w.text.to_ascii_lowercase()).collect();
    let said = words(text);
    // A folder counts only when the file is said to be in it.
    let folder = ["Documents", "Downloads", "Pictures", "Desktop", "Projects"]
        .into_iter()
        .find(|folder| {
            let folder = folder.to_ascii_lowercase();
            said.iter().enumerate().any(|(i, w)| {
                let before = |n: usize| i.checked_sub(n).map_or("", |i| said[i].as_str());
                *w == folder
                    && (matches!(before(1), "in" | "from")
                        || matches!(before(2), "in" | "from")
                        || said.get(i + 1).is_some_and(|w| w.starts_with("folder")))
            })
        });
    let home = said
        .windows(2)
        .any(|w| w[0] == "home" && matches!(w[1].as_str(), "folder" | "directory"));
    let prefix = match folder {
        Some(folder) => format!("~/{folder}/"),
        None if home => "~/".to_owned(),
        None => String::new(),
    };
    let place = |name: String| {
        if name.starts_with("~/") {
            name
        } else {
            format!("{prefix}{name}")
        }
    };
    let extension = |w: &str| w.rsplit_once('.').is_some_and(|(_, e)| has(EXTENSIONS, e));
    if let Some(at) = lower.iter().position(|w| extension(w)) {
        // A name written out in full needs nothing added.
        if !all[at].spoken {
            return Some(place(all[at].text.clone()));
        }
        let mut name = name_before(&all, at);
        // "config file dot toml", "shell script dot sh"
        if name.is_empty() && lower[at].starts_with('.') || all[at].text.starts_with("file.") {
            let back = at.checked_sub(1)?;
            let stem = all[back].text.as_str();
            let ending = all[at].text.rsplit_once('.')?.1;
            return Some(place(format!("{stem}.{ending}")));
        }
        name.push(&all[at].text);
        return Some(place(name.join("-")));
    }
    // "my resume PDF", "the budget spreadsheet", "the notes file"
    let kind = lower.iter().position(|w| {
        matches!(
            w.as_str(),
            "pdf" | "file" | "document" | "spreadsheet" | "photo" | "presentation"
        )
    });
    // "my resume from Documents"
    let end = kind.or_else(|| {
        folder?;
        lower.iter().position(|w| w == "from")
    })?;
    let mut name = name_before(&all, end);
    if name.is_empty() {
        let after = lower.iter().position(|w| w == "called" || w == "named")?;
        name = all[after + 1..]
            .iter()
            .map(|w| w.text.as_str())
            .take_while(|w| !matches!(*w, "in" | "from" | "on"))
            .collect();
    }
    if name.is_empty() {
        return None;
    }
    let ending = if lower.get(end).is_some_and(|w| w == "pdf") {
        ".pdf"
    } else {
        ""
    };
    Some(place(format!("{}{ending}", name.join("-"))))
}

/// What to search for: the request without the words that ask for a search.
pub fn query(text: &str) -> Option<String> {
    let mut rest = text.trim().trim_end_matches(['.', '!', '?']);
    let strip = |rest: &str, start: &str| -> Option<usize> {
        let head = rest.get(..start.len())?;
        head.eq_ignore_ascii_case(start).then_some(start.len())
    };
    for start in [
        "bro ",
        "hey ",
        "please ",
        "can you ",
        "could you ",
        "search the web for ",
        "search online for ",
        "search for ",
        "search ",
        "look online for ",
        "look up ",
        "look for ",
        "google ",
        "find information about ",
        "find information on ",
        "find out ",
        "find me ",
        "find ",
    ] {
        if let Some(cut) = strip(rest, start) {
            rest = &rest[cut..];
        }
    }
    for end in ["check online", "search it up", "look it up", "online"] {
        let cut = rest.len().checked_sub(end.len());
        if let Some(cut) =
            cut.filter(|&c| rest.get(c..).is_some_and(|t| t.eq_ignore_ascii_case(end)))
        {
            rest = rest[..cut].trim_end_matches([' ', '.', '?', ',']);
        }
    }
    (!rest.is_empty()).then(|| rest.to_owned())
}

/// The words to type: what follows the command that asks for typing.
pub fn dictation(text: &str) -> Option<String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    // The command has to open the sentence: "he told me to type" is not one.
    let mut at = 0;
    for start in [
        "hey ",
        "bro, ",
        "bro ",
        "please ",
        "just ",
        "now ",
        "can you ",
        "could you ",
        "please ",
    ] {
        if lower[at..].starts_with(start) {
            at += start.len();
        }
    }
    let rest = &lower[at..];
    let verb = ["type", "write", "enter", "put"].into_iter().find(|v| {
        rest.strip_prefix(v)
            .is_some_and(|r| r.starts_with([' ', ':']))
    })?;
    let mut from = at + verb.len();
    let mut to = text.len();
    if let Some(colon) = lower[from..].find(':') {
        from += colon + 1;
    } else {
        for filler in [
            " out",
            " the words",
            " these words",
            " the following",
            " down",
            " in",
        ] {
            if lower[from..].starts_with(filler) && lower[from + filler.len()..].starts_with(' ') {
                from += filler.len();
            }
        }
        if let Some(name) = lower[from..].strip_prefix(" my name as ") {
            from = text.len() - name.len();
        }
        if verb == "put" {
            // "put the words open terminal into this box"
            to = from
                + [" into ", " in the ", " in this "]
                    .iter()
                    .find_map(|end| lower[from..].rfind(end))
                    .unwrap_or(lower.len() - from);
        }
    }
    let typed = text.get(from..to)?.trim().trim_end_matches(['.', '!']);
    (!typed.is_empty() && !typed.to_ascii_lowercase().starts_with("of ")).then(|| typed.to_owned())
}

/// The value for `tool`, or `None` when the request does not hold one: then
/// nothing may be done. `model` is what the model proposed.
pub fn read(tool: &str, text: &str, model: &str) -> Option<String> {
    match tool {
        "volume" | "brightness" => level(tool, text, model),
        "workspace" => workspace(text, model),
        "timer" => duration(text),
        "open_url" => url(text, model),
        "open_file" => file(text),
        "web_search" => query(text),
        "type_text" => dictation(text),
        "lock" | "none" => Some(String::new()),
        _ => Some(model.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_come_from_the_request() {
        let is = |tool, text, model, want: &str| {
            assert_eq!(read(tool, text, model).as_deref(), Some(want), "{text}");
        };
        is("volume", "Put the sound at sixty five percent", "20", "65");
        is("volume", "Raise it by twenty", "+10", "+20");
        // The words beat a model that guessed the other direction.
        is("volume", "Nudge it up by five", "-10", "+5");
        is("brightness", "Take the screen down by five", "+10", "-5");
        is("volume", "It is up too high", "-10", "-10");
        is("volume", "Speakers to three quarters", "+10", "75");
        is("volume", "A bit softer", "-10", "-10");
        is("brightness", "Screen at full", "+10", "100");
        is("workspace", "Jump to the third desktop", "next", "3");
        is("workspace", "Shift one desktop back", "next", "previous");
        // Neither an amount nor a direction was said.
        assert_eq!(read("volume", "Do something with the sound", "30"), None);
    }

    #[test]
    fn durations_are_understood() {
        let is = |text, want: &str| assert_eq!(duration(text).as_deref(), Some(want), "{text}");
        is("timer for twenty five minutes", "25m");
        is("half an hour please", "30m");
        is("two and a half hours", "2h30m");
        is("an hour and a half", "1h30m");
        is("three quarters of an hour", "45m");
        is("one and a quarter hours", "1h15m");
        is("one hundred and twenty seconds", "2m");
        is("one minute and forty seconds", "1m40s");
        assert_eq!(duration("a timer for the tea"), None);
    }

    #[test]
    fn names_are_rebuilt_from_speech() {
        let web = |text| address(text);
        assert_eq!(
            web("visit linux mint dot com").as_deref(),
            Some("https://linuxmint.com")
        );
        assert_eq!(
            web("open wiki dot gnome dot org").as_deref(),
            Some("https://wiki.gnome.org")
        );
        assert_eq!(
            web("go to example.net please").as_deref(),
            Some("https://example.net")
        );
        assert_eq!(web("open the thing"), None);
        assert_eq!(
            file("open the file called trip plan dot pdf").as_deref(),
            Some("trip-plan.pdf")
        );
        assert_eq!(
            file("show me the todo file in Downloads").as_deref(),
            Some("~/Downloads/todo")
        );
        assert_eq!(file("open something"), None);
    }

    #[test]
    fn typed_words_follow_the_command() {
        let is = |text, want: &str| assert_eq!(dictation(text).as_deref(), Some(want), "{text}");
        is("Please enter: see you soon.", "see you soon");
        is("Put the words good night into the box", "good night");
        is("Type out I am late", "I am late");
        assert_eq!(dictation("She asked me to type it"), None);
    }
}
