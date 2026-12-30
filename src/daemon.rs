//! The persistent part: keys in, actions, typing and replies out. Audio and
//! transcripts stay in memory; nothing is written to disk.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::actions::{self, Action};
use crate::audio::{Recorder, MAX_SECONDS};
use crate::hotkey::{self, Key, KeyEvent};
use crate::voice::{self, Reply};
use crate::{commands, engine::SAMPLE_RATE};

const ENGINE_TIMEOUT: Duration = Duration::from_secs(60);
const CONFIRM_WINDOW: Duration = Duration::from_secs(15);

pub fn socket() -> Result<PathBuf, String> {
    let directory = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    Ok(Path::new(&directory).join("zero.sock"))
}

/// Sends one word to the running daemon and returns its answer.
pub fn send(word: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket()?).map_err(|_| "ZERO is not running")?;
    let mut answer = String::new();
    writeln!(stream, "{word}")
        .and_then(|()| stream.read_to_string(&mut answer))
        .map_err(|e| format!("ZERO: {e}"))?;
    Ok(answer)
}

struct Engine {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

impl Engine {
    pub fn start() -> Result<Self, String> {
        let myself = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new(myself)
            .arg("engine")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the speech engine: {e}"))?;
        let input = child.stdin.take().ok_or("engine has no input")?;
        let output = child.stdout.take().ok_or("engine has no output")?;
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut engine = Self {
            child,
            input,
            lines,
        };
        match engine.answer()? {
            (true, _) => Ok(engine),
            (false, reason) => Err(reason),
        }
    }

    /// The next protocol line: success and its text. Libraries in the engine
    /// may print their own messages, which are passed over.
    fn answer(&mut self) -> Result<(bool, String), String> {
        loop {
            let line = self
                .lines
                .recv_timeout(ENGINE_TIMEOUT)
                .map_err(|_| "the speech engine stopped answering")?;
            if line == "ready" {
                return Ok((true, String::new()));
            }
            match line.split_once('\t') {
                Some(("ok", text)) => return Ok((true, text.to_owned())),
                Some(("err", reason)) => return Ok((false, reason.to_owned())),
                _ => eprintln!("engine: {line}"),
            }
        }
    }

    pub fn transcribe(&mut self, audio: &[f32]) -> Result<String, String> {
        let mut request = (audio.len() as u32).to_le_bytes().to_vec();
        request.extend(audio.iter().flat_map(|s| s.to_le_bytes()));
        self.input
            .write_all(&request)
            .and_then(|()| self.input.flush())
            .map_err(|e| format!("speech engine: {e}"))?;
        match self.answer()? {
            (true, text) => Ok(text),
            (false, reason) => Err(reason),
        }
    }
}

fn notify(message: &str) {
    if actions::exists("notify-send") {
        let child = Command::new("notify-send")
            .args([
                "-t",
                "2500",
                "-h",
                "string:x-canonical-private-synchronous:zero",
            ])
            .args(["--", "ZERO", message])
            .stdin(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            std::thread::spawn(move || child.wait());
        }
    }
}

/// Filler sounds are dropped and control characters (newlines above all) never
/// reach the keyboard, so dictation cannot press Enter.
fn clean_dictation(text: &str) -> String {
    text.split_whitespace()
        .filter(|w| {
            let bare = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            !matches!(bare.as_str(), "um" | "uh" | "umm" | "uhh" | "erm")
        })
        .map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

fn type_text(text: &str) -> Result<(), String> {
    let status = Command::new("xdotool")
        .args(["type", "--clearmodifiers", "--delay", "1", "--", text])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cannot run xdotool: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "xdotool failed".into())
}

enum Message {
    Key(KeyEvent),
    Client(UnixStream, String),
    Heard(u64, Key, Result<String, String>),
}

struct Daemon {
    data: PathBuf,
    recording: Option<(Key, Recorder, Instant)>,
    /// Bumped by cancel, so a transcript still on its way is ignored.
    generation: u64,
    confirm: Option<(Action, Instant)>,
    last: String,
    broken: Option<String>,
    jobs: Sender<(u64, Key, Vec<f32>)>,
}

impl Daemon {
    fn report(&mut self, message: &str, reply: Option<Reply>) {
        self.last = message.to_owned();
        notify(message);
        if let Some(reply) = reply {
            voice::say(&self.data, reply);
        }
    }

    fn start(&mut self, key: Key) {
        if let Some(reason) = self.broken.clone() {
            self.report(
                &format!("Speech engine stopped: {reason}"),
                Some(Reply::Failed),
            );
        } else if self.recording.is_none() {
            match Recorder::start() {
                Ok(recorder) => {
                    self.recording = Some((key, recorder, Instant::now()));
                    notify("Listening…");
                }
                Err(error) => self.report(&error, Some(Reply::Failed)),
            }
        }
    }

    fn finish(&mut self) {
        let Some((key, recorder, _)) = self.recording.take() else {
            return;
        };
        let audio = recorder.finish();
        // A tap shorter than a quarter second is not speech.
        if audio.len() < SAMPLE_RATE / 4 {
            self.report("Hold the key while you speak", None);
        } else if self.jobs.send((self.generation, key, audio)).is_err() {
            self.broken = Some("the engine thread ended".into());
        }
    }

    fn cancel(&mut self) {
        self.generation += 1;
        self.recording = None;
        self.confirm = None;
        self.report("Cancelled", Some(Reply::Cancelled));
    }

    fn command(&mut self, heard: &str) {
        let pending = self
            .confirm
            .take()
            .filter(|(_, asked)| asked.elapsed() < CONFIRM_WINDOW);
        let words = commands::words(heard);
        if words == ["cancel"] || words == ["never", "mind"] {
            return self.cancel();
        }
        if let Some((action, _)) = pending {
            if words == ["confirm"] || words == ["yes", "confirm"] {
                return self.perform(&action, heard);
            }
        }
        let apps = actions::installed_apps();
        let find = |name: &str| actions::match_app(name, apps.keys()).cloned();
        match commands::understand(heard, find) {
            Some(action) if action.is_power() => {
                let reply = if action == Action::Shutdown {
                    Reply::ConfirmShutdown
                } else {
                    Reply::ConfirmRestart
                };
                self.confirm = Some((action, Instant::now()));
                self.report("Say \"confirm\" within 15 seconds", Some(reply));
            }
            Some(action) => self.perform(&action, heard),
            None => self.report(&format!("Not a command: {heard}"), Some(Reply::Unknown)),
        }
    }

    fn perform(&mut self, action: &Action, heard: &str) {
        if let Err(error) = actions::execute(action) {
            return self.report(&error, Some(Reply::Failed));
        }
        match action {
            Action::Time => {
                let now = Command::new("date").arg("+%H:%M").output();
                let now = now.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
                self.report(
                    &format!("It is {}", now.unwrap_or_default()),
                    Some(Reply::Time),
                );
            }
            Action::Open(_) => self.report(heard, Some(Reply::Opening)),
            // A reply would talk over the music being controlled.
            Action::Media(_) => self.report(heard, None),
            _ => self.report(heard, Some(Reply::Done)),
        }
    }

    fn heard(&mut self, key: Key, result: Result<String, String>) {
        match result {
            Err(reason) => {
                self.broken = Some(reason.clone());
                self.report(
                    &format!("Speech engine stopped: {reason}"),
                    Some(Reply::Failed),
                );
            }
            Ok(text) if text.is_empty() => self.report("Heard nothing", None),
            Ok(text) if key == Key::Dictate => {
                if let Err(error) = type_text(&clean_dictation(&text)) {
                    self.report(&error, Some(Reply::Failed));
                } else {
                    self.last = "dictation typed".into();
                }
            }
            Ok(text) => self.command(&text),
        }
    }

    fn client(&mut self, mut stream: UnixStream, word: &str) -> bool {
        let mut keep = true;
        let answer = match word {
            "status" => match &self.broken {
                Some(reason) => format!("speech engine stopped: {reason}"),
                None => format!("running; last: {}", self.last),
            },
            "cancel" => {
                self.cancel();
                "cancelled".into()
            }
            // For desktop shortcuts, which only report a press.
            "toggle" | "dictate" => {
                if self.recording.is_some() {
                    self.finish();
                } else {
                    self.start(if word == "toggle" {
                        Key::Command
                    } else {
                        Key::Dictate
                    });
                }
                "ok".into()
            }
            "quit" => {
                keep = false;
                "bye".into()
            }
            _ => "unknown request".into(),
        };
        let _ = writeln!(stream, "{answer}");
        keep
    }
}

fn accept(listener: UnixListener, events: Sender<Message>) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut word = String::new();
            let read = BufReader::new((&mut stream).take(64)).read_line(&mut word);
            if read.is_ok()
                && events
                    .send(Message::Client(stream, word.trim().into()))
                    .is_err()
            {
                break;
            }
        }
    });
}

pub fn run(data: PathBuf) -> Result<(), String> {
    let path = socket()?;
    if UnixStream::connect(&path).is_ok() {
        return Err("ZERO is already running".into());
    }
    let _ = std::fs::remove_file(&path); // left by a run that was killed
    let listener = UnixListener::bind(&path).map_err(|e| format!("{}: {e}", path.display()))?;

    println!("Loading the speech model on the NPU...");
    let mut engine = Engine::start()?;

    let (events, inbox) = mpsc::channel();
    let keys = hotkey::listen(events.clone(), Message::Key)?;
    accept(listener, events.clone());
    let (jobs, queue) = mpsc::channel::<(u64, Key, Vec<f32>)>();
    std::thread::spawn(move || {
        for (generation, key, audio) in queue {
            let result = engine.transcribe(&audio);
            let failed = result.is_err();
            if events
                .send(Message::Heard(generation, key, result))
                .is_err()
                || failed
            {
                break;
            }
        }
    });

    println!("Ready. Hold a key and speak: {keys}");
    notify("Ready");
    let mut daemon = Daemon {
        data,
        recording: None,
        generation: 0,
        confirm: None,
        last: "nothing yet".into(),
        broken: None,
        jobs,
    };
    loop {
        match inbox.recv_timeout(Duration::from_millis(500)) {
            Ok(Message::Key((Key::Cancel, pressed))) => {
                if pressed {
                    daemon.cancel();
                }
            }
            Ok(Message::Key((key, true))) => daemon.start(key),
            Ok(Message::Key((key, false))) => {
                if daemon.recording.as_ref().is_some_and(|r| r.0 == key) {
                    daemon.finish();
                }
            }
            Ok(Message::Client(stream, word)) => {
                if !daemon.client(stream, &word) {
                    break;
                }
            }
            Ok(Message::Heard(generation, key, result)) => {
                if generation == daemon.generation {
                    daemon.heard(key, result);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let too_long = Duration::from_secs(MAX_SECONDS as u64);
        if daemon
            .recording
            .as_ref()
            .is_some_and(|r| r.2.elapsed() >= too_long)
        {
            daemon.finish();
        }
    }
    let _ = std::fs::remove_file(path);
    Ok(())
}

/// Transcribes files through the same engine process the daemon uses.
pub fn transcribe_files(
    files: &[PathBuf],
    mut each: impl FnMut(&Path, String),
) -> Result<(), String> {
    let mut engine = Engine::start()?;
    for file in files {
        let audio = crate::audio::read_wav(file)?;
        each(file, engine.transcribe(&audio)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictation_cannot_press_enter() {
        assert_eq!(
            clean_dictation("Um, list\nthe files\r uh."),
            "list the files"
        );
    }
}
