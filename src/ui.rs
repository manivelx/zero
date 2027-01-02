//! What ZERO shows: its own floating pill, or a desktop notification when that
//! is off or not installed.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use crate::{actions, config};

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Listening,
    Thinking,
    Result,
    Ask,
    Error,
}

#[derive(Default)]
struct Overlay {
    child: Option<Child>,
    /// It failed to run; notifications from then on.
    broken: bool,
}

static OVERLAY: Mutex<Overlay> = Mutex::new(Overlay {
    child: None,
    broken: false,
});

pub fn program() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let program = PathBuf::from(home).join(".local/share/zero/ui/zero-ui");
    program.is_file().then_some(program)
}

/// One line per message: kind, time in milliseconds (0 stays), text.
fn line(kind: Kind, time: Duration, text: &str) -> String {
    let kind = format!("{kind:?}").to_lowercase();
    let text = text.replace(['\t', '\r'], " ").replace('\n', "\u{2028}");
    format!("{kind}\t{}\t{text}\n", time.as_millis())
}

fn overlay(message: &str) -> bool {
    let Ok(mut state) = OVERLAY.lock() else {
        return false;
    };
    if let Some(child) = &mut state.child {
        if let Ok(Some(status)) = child.try_wait() {
            state.broken |= !status.success();
            state.child = None;
        }
    }
    if state.broken || !config::on("OVERLAY", true) {
        state.child = None;
        return false;
    }
    if state.child.is_none() {
        let Some(program) = program() else {
            return false;
        };
        let file = program.with_file_name("overlay.qml");
        state.child = Command::new(&program)
            .arg(file)
            // A small pill needs no GPU, and this keeps its memory low.
            .env("QT_QUICK_BACKEND", "software")
            .env("QT_QPA_PLATFORM", "xcb")
            .env_remove("LD_LIBRARY_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
    }
    state
        .child
        .as_mut()
        .and_then(|child| child.stdin.as_mut())
        .is_some_and(|input| input.write_all(message.as_bytes()).is_ok())
}

/// Closes the pill, as when ZERO goes to sleep (its input ending quits it).
pub fn close() {
    if let Ok(mut state) = OVERLAY.lock() {
        if let Some(mut child) = state.child.take() {
            drop(child.stdin.take());
            std::thread::spawn(move || child.wait());
        }
    }
}

pub fn show(kind: Kind, time: Duration, text: &str) {
    if !overlay(&line(kind, time, text)) && !matches!(kind, Kind::Thinking) {
        notification(text, time);
    }
}

fn notification(message: &str, time: Duration) {
    if actions::exists("notify-send") {
        // 0 would keep it on screen for good.
        let time = time.max(Duration::from_millis(2500));
        let child = Command::new("notify-send")
            .arg("-t")
            .arg(time.as_millis().to_string())
            .args(["-h", "string:x-canonical-private-synchronous:zero"])
            .args(["--", "ZERO", message])
            .stdin(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            std::thread::spawn(move || child.wait());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_one_line() {
        let sent = line(
            Kind::Ask,
            Duration::from_secs(15),
            "shut down\nSay\t\"confirm\"",
        );
        assert_eq!(sent, "ask\t15000\tshut down\u{2028}Say \"confirm\"\n");
    }
}
