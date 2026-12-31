//! Spoken replies. The clips are generated once by the setup script, so no
//! speech model runs while ZERO is in use.

use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub enum Reply {
    Done,
    Opening,
    Unknown,
    ConfirmShutdown,
    ConfirmRestart,
    Cancelled,
    Time,
    Failed,
    Confirm,
    TimerDone,
}

pub const PHRASES: [(Reply, &str, &str); 10] = [
    (Reply::Done, "done", "Done."),
    (Reply::Opening, "opening", "Opening it now."),
    (Reply::Unknown, "unknown", "Sorry, I did not catch that."),
    (
        Reply::ConfirmShutdown,
        "confirm-shutdown",
        "Say confirm to shut down.",
    ),
    (
        Reply::ConfirmRestart,
        "confirm-restart",
        "Say confirm to restart.",
    ),
    (Reply::Cancelled, "cancelled", "Cancelled."),
    (Reply::Time, "time", "Here is the time."),
    (Reply::Failed, "failed", "Something went wrong."),
    (Reply::Confirm, "confirm", "Say confirm to go ahead."),
    (Reply::TimerDone, "timer-done", "Your time is up."),
];

pub fn say(data: &Path, reply: Reply) {
    let Some((_, name, _)) = PHRASES.iter().find(|p| p.0 as u8 == reply as u8) else {
        return;
    };
    let clip = data.join("voice").join(format!("{name}.wav"));
    if clip.is_file() {
        crate::audio::play(&clip);
    }
}
