//! Spoken replies. The clips are generated once by the setup script, so no
//! speech model runs while ZERO is in use.

use std::path::{Path, PathBuf};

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
    Hello,
    Reminder,
}

pub const PHRASES: [(Reply, &str, &str); 12] = [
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
    (Reply::Hello, "hello", "Hi, I'm listening."),
    (Reply::Reminder, "reminder", "You have a reminder."),
];

pub fn say(data: &Path, reply: Reply) {
    if let Some(clip) = clip(data, reply) {
        crate::audio::play(&clip);
    }
}

/// The greeting: finished before the microphone opens.
pub fn greet(data: &Path) {
    if let Some(clip) = clip(data, Reply::Hello) {
        crate::audio::play_and_wait(&clip);
    }
}

fn clip(data: &Path, reply: Reply) -> Option<PathBuf> {
    if !crate::config::on("REPLIES", true) {
        return None;
    }
    let (_, name, _) = PHRASES.iter().find(|p| p.0 as u8 == reply as u8)?;
    let clip = data.join("voice").join(format!("{name}.wav"));
    clip.is_file().then_some(clip)
}
