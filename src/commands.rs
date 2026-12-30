//! Turns a transcript into an allowlisted action. It is deliberately strict: one
//! word outside a command's vocabulary rejects the whole sentence.

use crate::actions::{Action, Media, Step};

/// Words that may appear in any command without changing its meaning.
const FILLER: &str = "please can could would you the a an my me i want need to now \
    zero hey ok okay this that it of for on at is some just right away";
/// Things that can be locked, shut down or restarted.
const MACHINE: &str = "computer computers pc system machine workstation desktop session";

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

pub fn words(text: &str) -> Vec<String> {
    text.to_ascii_lowercase()
        .replace(['\'', '\u{2019}'], "")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `apps` are installed application names; `find` picks one of them or nothing.
pub fn understand(text: &str, find: impl Fn(&str) -> Option<String>) -> Option<Action> {
    let all = words(text);
    if all.iter().any(|w| has("not dont never no unlock", w)) {
        return None;
    }
    let said: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|w| !has(FILLER, w))
        .collect();
    let any = |list: &str| said.iter().any(|w| has(list, w));
    let only = |lists: &[&str]| said.iter().all(|w| lists.iter().any(|l| has(l, w)));
    let pair = |a: &str, b: &str| all.windows(2).any(|w| w[0] == a && w[1] == b);

    workspace(&said)
        .or_else(|| media_step(&said))
        .or_else(|| level(&said))
        .or_else(|| {
            let verb = "lock locking locked secure";
            let other = "screen display activate start enable put switch mode into \
                current active immediately protect by";
            (any(verb) && only(&[verb, other, MACHINE])).then_some(Action::Lock)
        })
        .or_else(|| {
            let other = "what whats current tell show check display give read out know let \
                see say present exact does do we have how late screen says todays \
                moment once aloud like before class";
            (any("time clock late") && only(&["time clock", other, MACHINE]))
                .then_some(Action::Time)
        })
        .or_else(|| {
            let verb = "play pause resume toggle continue stop start playing";
            let noun = "music media song track audio playback playlist player";
            let other = "current whatever again from here moment or and";
            let bare = matches!(said.as_slice(), ["play" | "pause" | "resume"]);
            (any(verb) && (bare || any(noun)) && only(&[verb, noun, other]))
                .then_some(Action::Media(Media::PlayPause))
        })
        .or_else(|| {
            let restart = any("restart reboot") || pair("power", "cycle");
            let other = "restart reboot power cycle start again";
            (restart && only(&[other, MACHINE])).then_some(Action::Restart)
        })
        .or_else(|| {
            let off = any("shutdown")
                || (any("shut") && any("down off"))
                || (any("power turn switch switched") && any("off"));
            let other = "shutdown shut down off power turn switch switched end stop completely";
            (off && only(&[other, MACHINE])).then_some(Action::Shutdown)
        })
        .or_else(|| terminal(&all, &said))
        .or_else(|| {
            let (verb, name) = said.split_first()?;
            if !has("open launch start", verb) || name.is_empty() {
                return None;
            }
            let name: Vec<&str> = name.iter().copied().filter(|w| *w != "app").collect();
            find(&name.join(" ")).map(Action::Open)
        })
}

/// "workspace 3", "change to workspace three".
fn workspace(said: &[&str]) -> Option<Action> {
    const NAMES: [&str; 9] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    let (number, rest) = said.split_last()?;
    let number = NAMES
        .iter()
        .position(|n| n == number)
        .map(|i| i as u8 + 1)
        .or_else(|| number.parse().ok().filter(|n| (1..=9).contains(n)))?;
    let rest = rest.strip_suffix(&["number"]).unwrap_or(rest);
    let (last, before) = rest.split_last()?;
    let verb = "switch change go jump move show open";
    (*last == "workspace" && before.iter().all(|w| has(verb, w)))
        .then_some(Action::Workspace(number))
}

/// Track changes and mute.
fn media_step(said: &[&str]) -> Option<Action> {
    let only = |list: &str| said.iter().all(|w| has(list, w));
    let any = |list: &str| said.iter().any(|w| has(list, w));
    let noun = "song track music media video";
    if any(noun) && only("next skip song track music media video go to play") && any("next skip") {
        return Some(Action::Media(Media::Next));
    }
    if any(noun) && only("previous last song track music media video go to play") && any("previous")
    {
        return Some(Action::Media(Media::Previous));
    }
    (any("mute unmute") && only("mute unmute volume sound audio speaker speakers"))
        .then_some(Action::Mute)
}

/// Volume and brightness: exactly one direction, or one target percentage.
fn level(said: &[&str]) -> Option<Action> {
    let up = "up increase raise rise boost add amplify louder higher more brighter brighten";
    let down = "down decrease lower reduce reduced quieter softer less dimmer dim";
    let sound = "volume sound audio speaker speakers playback music media output \
        louder quieter softer";
    let light = "brightness brighter brighten dimmer dim";
    let other = "turn make set bring give increase little bit slightly level system \
        computer computers screen display monitor percent volume brightness";
    let any = |list: &str| said.iter().any(|w| has(list, w));
    let number: Vec<u8> = said
        .iter()
        .filter_map(|w| w.parse::<u8>().ok().filter(|n| *n <= 100))
        .collect();
    let allowed = said.iter().all(|w| {
        w.parse::<u8>().is_ok() || [up, down, sound, light, other].iter().any(|l| has(l, w))
    });
    let step = match (any(up), any(down), number.as_slice()) {
        (true, false, []) => Step::Up,
        (false, true, []) => Step::Down,
        (false, false, [n]) if any("set volume brightness") => Step::Set(*n),
        _ => return None,
    };
    let (is_sound, is_light) = (any(sound), any(light));
    match (allowed, is_sound, is_light) {
        (true, true, false) => Some(Action::Volume(step)),
        (true, false, true) => Some(Action::Brightness(step)),
        _ => None,
    }
}

fn terminal(all: &[String], said: &[&str]) -> Option<Action> {
    let line = all
        .windows(2)
        .any(|w| w[0] == "command" && (w[1] == "line" || w[1] == "prompt"));
    let named = line || said.iter().any(|w| has("terminal shell console", w));
    let verb = "open launch start bring show display";
    let other = "terminal shell console command line prompt window session up new \
        application app front screen";
    let fits = said
        .iter()
        .all(|w| [verb, other, MACHINE].iter().any(|l| has(l, w)));
    let asked = said.iter().any(|w| has(verb, w)) || said.len() == 1 || said.contains(&"window");
    (named && fits && asked).then(|| Action::Open("terminal".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Option<Action> {
        understand(text, |name| (name == "firefox").then(|| "Firefox".into()))
    }

    #[test]
    fn everyday_commands_are_understood() {
        for (text, action) in [
            ("Volume up.", Action::Volume(Step::Up)),
            ("Make it quieter.", Action::Volume(Step::Down)),
            ("Set volume to 30%.", Action::Volume(Step::Set(30))),
            ("Increase the brightness.", Action::Brightness(Step::Up)),
            ("Brightness down", Action::Brightness(Step::Down)),
            ("Lock the screen.", Action::Lock),
            ("What time is it?", Action::Time),
            ("Pause the music.", Action::Media(Media::PlayPause)),
            ("Next song.", Action::Media(Media::Next)),
            ("Previous track", Action::Media(Media::Previous)),
            ("Mute the volume.", Action::Mute),
            ("Switch to workspace two.", Action::Workspace(2)),
            ("Workspace 3", Action::Workspace(3)),
            ("Open Firefox.", Action::Open("Firefox".into())),
            ("Change the workspace to 4.", Action::Workspace(4)),
            ("Workspace number 6", Action::Workspace(6)),
            ("Rise the sound slightly.", Action::Volume(Step::Up)),
            ("Reduced audio level.", Action::Volume(Step::Down)),
            ("I want the computer switched off.", Action::Shutdown),
            ("Open the terminal.", Action::Open("terminal".into())),
            ("Please shut down the PC.", Action::Shutdown),
            ("Reboot the system.", Action::Restart),
        ] {
            assert_eq!(run(text), Some(action), "{text}");
        }
    }

    #[test]
    fn ordinary_speech_and_negations_do_nothing() {
        for text in [
            "Don't shut down the computer.",
            "Unlock the screen.",
            "The computer lab closes at six.",
            "My laptop is running quietly.",
            "I need to finish my assignment.",
            "The train is delayed this morning.",
            "Open the window.",
            "Turn it up and down.",
            "Screen down.",
            "Change workspace to 654.",
            "",
        ] {
            assert_eq!(run(text), None, "{text}");
        }
    }
}
