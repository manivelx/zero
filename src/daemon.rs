//! The persistent part: keys in, actions, typing and replies out. Audio and
//! transcripts stay in memory; nothing is written to disk.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::actions::{self, Action};
use crate::agent::{self, Task};
use crate::audio::{Recorder, MAX_SECONDS};
use crate::hotkey::{self, Key, KeyEvent};
use crate::intent::{Guess, Intent};
use crate::voice::{self, Reply};
use crate::{commands, engine::SAMPLE_RATE};

const ENGINE_TIMEOUT: Duration = Duration::from_secs(60);
const CONFIRM_WINDOW: Duration = Duration::from_secs(15);
/// How long the speech model stays in RAM with nothing to do, unless
/// `ZERO_IDLE_SECONDS` says otherwise. 0 keeps it loaded.
const IDLE_SECONDS: u64 = 120;
/// How long a closing engine gets before it is killed.
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long F8 is held to wake ZERO, so a stray press does nothing.
/// `ZERO_WAKE_HOLD_MS` changes it.
const WAKE_HOLD_MS: u64 = 2000;
/// Unused for this long, ZERO sleeps and the long hold is needed again.
/// `ZERO_AWAKE_SECONDS` changes it.
const AWAKE_SECONDS: u64 = 600;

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
    /// `None` once closed, which asks the engine to exit.
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Drop for Engine {
    /// Lets the engine leave by itself, so the NPU is released in order.
    fn drop(&mut self) {
        self.input = None;
        let started = Instant::now();
        while started.elapsed() < EXIT_TIMEOUT {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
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
            input: Some(input),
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
        let input = self.input.as_mut().ok_or("the speech engine is closed")?;
        input
            .write_all(&request)
            .and_then(|()| input.flush())
            .map_err(|e| format!("speech engine: {e}"))?;
        match self.answer()? {
            (true, text) => Ok(text),
            (false, reason) => Err(reason),
        }
    }
}

fn notify(message: &str) {
    notify_for(message, Duration::from_millis(2500));
}

fn notify_for(message: &str, time: Duration) {
    if actions::exists("notify-send") {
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
    Broken(String),
}

enum Job {
    /// Sent when a key goes down, so the model loads while the user speaks.
    Load,
    Transcribe(u64, Key, Vec<f32>),
}

/// Holds the engine for as long as it is in use. After `idle` without a job it
/// is dropped, and the next job loads it again. A failed load ends the loop:
/// a failed NPU is never retried.
fn keep<E>(
    queue: Receiver<Job>,
    idle: Option<Duration>,
    mut engine: Option<E>,
    mut load: impl FnMut() -> Result<E, String>,
    mut run: impl FnMut(&mut E, u64, Key, Vec<f32>) -> bool,
    mut failed: impl FnMut(String),
) {
    loop {
        let job = match idle.filter(|_| engine.is_some()) {
            Some(idle) => match queue.recv_timeout(idle) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    engine = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match queue.recv() {
                Ok(job) => job,
                Err(_) => break,
            },
        };
        let mut ready = match engine.take() {
            Some(ready) => ready,
            None => match load() {
                Ok(loaded) => loaded,
                Err(reason) => return failed(reason),
            },
        };
        if let Job::Transcribe(generation, key, audio) = job {
            if !run(&mut ready, generation, key, audio) {
                return;
            }
        }
        engine = Some(ready);
    }
}

fn idle_time(setting: Option<&str>) -> Option<Duration> {
    let seconds = setting.and_then(|s| s.parse().ok()).unwrap_or(IDLE_SECONDS);
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

struct Daemon {
    data: PathBuf,
    recording: Option<(Key, Recorder, Instant)>,
    /// The recording ends by itself when the speaker stops.
    hands_free: bool,
    /// F8 is down while asleep: since when, and whether loading has begun.
    waking: Option<(Instant, bool)>,
    wake_hold: Duration,
    awake_for: Duration,
    used: Option<Instant>,
    /// Bumped by cancel, so a transcript still on its way is ignored.
    generation: u64,
    confirm: Option<(Task, Instant)>,
    /// What brings back the last thing done.
    undo: Option<Action>,
    /// Agent mode's classifier, loaded the first time it is needed.
    intent: Option<Intent>,
    last: String,
    broken: Option<String>,
    jobs: Sender<Job>,
}

impl Daemon {
    fn report(&mut self, message: &str, reply: Option<Reply>) {
        self.last = message.to_owned();
        notify(message);
        if let Some(reply) = reply {
            voice::say(&self.data, reply);
        }
    }

    fn awake(&self) -> bool {
        self.used.is_some_and(|at| at.elapsed() < self.awake_for)
    }

    fn press(&mut self, key: Key) {
        if key == Key::Command && !self.awake() {
            self.waking = Some((Instant::now(), false));
        } else {
            self.start(key);
        }
    }

    fn release(&mut self, key: Key) {
        if key == Key::Command && self.waking.take().is_some() {
            return; // let go too soon: a stray press
        }
        let Some((held, _, since)) = &self.recording else {
            return;
        };
        // Letting go right after the greeting leaves ZERO listening.
        if *held == key && !(self.hands_free && since.elapsed() < Duration::from_secs(1)) {
            self.finish();
        }
    }

    /// Wakes ZERO, says hello and listens until the speaker stops.
    fn wake(&mut self) {
        self.waking = None;
        if self.recording.is_some() {
            return;
        }
        let _ = self.jobs.send(Job::Load);
        notify("Hi, I'm listening");
        voice::greet(&self.data);
        self.start(Key::Command);
        self.hands_free = self.recording.is_some();
    }

    /// Called often: finishes a long hold, and hands-free listening.
    fn tick(&mut self) {
        if let Some((since, loading)) = self.waking {
            if since.elapsed() >= self.wake_hold {
                self.wake();
            } else if !loading && since.elapsed() >= self.wake_hold / 2 {
                // A head start on the model, and a sign that the hold counts.
                let _ = self.jobs.send(Job::Load);
                notify("Keep holding to wake ZERO");
                self.waking = Some((since, true));
            }
        }
        let Some((_, recorder, since)) = &self.recording else {
            return;
        };
        if since.elapsed() >= Duration::from_secs(MAX_SECONDS as u64)
            || (self.hands_free && recorder.done_speaking())
        {
            self.finish();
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
                    self.hands_free = false;
                    self.used = Some(Instant::now());
                    let _ = self.jobs.send(Job::Load);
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
        } else if self
            .jobs
            .send(Job::Transcribe(self.generation, key, audio))
            .is_err()
        {
            self.broken = Some("the engine thread ended".into());
        }
    }

    fn cancel(&mut self) {
        self.generation += 1;
        self.recording = None;
        self.waking = None;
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
        if let Some((task, _)) = pending {
            if words == ["confirm"] || words == ["yes", "confirm"] {
                return self.perform(task, heard);
            }
        }
        if words == ["undo"] || words == ["undo", "that"] {
            return match self.undo.take() {
                Some(action) => match actions::execute(&action) {
                    Ok(()) => self.report("Undone", Some(Reply::Done)),
                    Err(error) => self.report(&error, Some(Reply::Failed)),
                },
                None => self.report("Nothing to undo", None),
            };
        }
        let apps = actions::installed_apps();
        let find = |name: &str| actions::match_app(name, apps.keys()).cloned();
        match commands::understand(heard, find) {
            // A fixed command is exact, so only power waits for "confirm".
            Some(action) if action.is_power() => self.request(Task::Act(action), heard, true),
            Some(action) => self.perform(Task::Act(action), heard),
            None => self.ask_agent(heard, &apps),
        }
    }

    /// Anything outside the fixed commands.
    fn ask_agent(&mut self, heard: &str, apps: &BTreeMap<String, PathBuf>) {
        let data = &self.data;
        let intent = &mut self.intent;
        let found = agent::decide(heard, apps, |text| {
            if intent.is_none() && data.join("intent").is_dir() {
                *intent = Some(Intent::load(data)?);
            }
            intent
                .as_mut()
                .map_or_else(|| Ok(Guess::none()), |model| model.label(text))
        });
        match found {
            Err(error) => self.report(&error, Some(Reply::Failed)),
            Ok(found) => match agent::task(&found) {
                Some(task) => {
                    let what = format!("{} {}", found.tool.replace('_', " "), found.argument);
                    let shown = if found.sure {
                        format!("{heard} → {what}")
                    } else {
                        format!("{heard}\nDid you mean: {}?", what.trim_end())
                    };
                    let ask = !found.sure || task.needs_confirm();
                    self.request(task, &shown, ask);
                }
                None => self.report(&format!("Not a command: {heard}"), Some(Reply::Unknown)),
            },
        }
    }

    /// Does the task now, or first asks for "confirm": for what is hard to take
    /// back, and for a guess.
    fn request(&mut self, task: Task, shown: &str, ask: bool) {
        if !ask {
            return self.perform(task, shown);
        }
        let reply = match &task {
            Task::Act(Action::Shutdown) => Reply::ConfirmShutdown,
            Task::Act(Action::Restart) => Reply::ConfirmRestart,
            _ => Reply::Confirm,
        };
        self.confirm = Some((task, Instant::now()));
        self.last = shown.to_owned();
        // The question stays on screen as long as it can be answered.
        notify_for(
            &format!("{shown}\nSay \"confirm\" within 15 seconds"),
            CONFIRM_WINDOW,
        );
        voice::say(&self.data, reply);
    }

    fn perform(&mut self, task: Task, shown: &str) {
        let action = match task {
            Task::Act(action) => action,
            Task::Type(text) => {
                return match type_text(&clean_dictation(&text)) {
                    Ok(()) => self.last = "text typed".into(),
                    Err(error) => self.report(&error, Some(Reply::Failed)),
                };
            }
            Task::Timer(time) => {
                let data = self.data.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(time);
                    notify("Time is up");
                    voice::say(&data, Reply::TimerDone);
                });
                return self.report(shown, Some(Reply::Done));
            }
        };
        let undo = actions::undo(&action);
        if let Err(error) = actions::execute(&action) {
            return self.report(&error, Some(Reply::Failed));
        }
        self.undo = undo;
        match action {
            Action::Time => {
                let now = Command::new("date").arg("+%H:%M").output();
                let now = now.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
                self.report(
                    &format!("It is {}", now.unwrap_or_default()),
                    Some(Reply::Time),
                );
            }
            Action::Open(_) | Action::Url(_) | Action::Search(_) | Action::File(_) => {
                self.report(shown, Some(Reply::Opening));
            }
            // A reply would talk over the music being controlled.
            Action::Media(_) => self.report(shown, None),
            _ => self.report(shown, Some(Reply::Done)),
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
            // For a headset button or any other shortcut.
            "wake" => {
                self.wake();
                "ok".into()
            }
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

    let (events, inbox) = mpsc::channel();
    let keys = hotkey::listen(events.clone(), Message::Key)?;
    accept(listener, events.clone());
    let broken = events.clone();
    let (jobs, queue) = mpsc::channel();
    let idle = idle_time(std::env::var("ZERO_IDLE_SECONDS").ok().as_deref());
    std::thread::spawn(move || {
        keep(
            queue,
            idle,
            None, // asleep: nothing is loaded until it is woken
            Engine::start,
            |engine, generation, key, audio| {
                let result = engine.transcribe(&audio);
                let good = result.is_ok();
                events.send(Message::Heard(generation, key, result)).is_ok() && good
            },
            |reason| {
                let _ = broken.send(Message::Broken(reason));
            },
        );
    });

    println!("Ready and asleep. Hold F8 to wake: {keys}");
    let mut daemon = Daemon {
        data,
        recording: None,
        hands_free: false,
        waking: None,
        wake_hold: Duration::from_millis(setting("ZERO_WAKE_HOLD_MS", WAKE_HOLD_MS)),
        awake_for: Duration::from_secs(setting("ZERO_AWAKE_SECONDS", AWAKE_SECONDS)),
        used: None,
        generation: 0,
        confirm: None,
        undo: None,
        intent: None,
        last: "nothing yet".into(),
        broken: None,
        jobs,
    };
    loop {
        let pause = if daemon.waking.is_some() || daemon.recording.is_some() {
            50
        } else {
            500
        };
        match inbox.recv_timeout(Duration::from_millis(pause)) {
            Ok(Message::Key((Key::Cancel, pressed))) => {
                if pressed {
                    daemon.cancel();
                }
            }
            Ok(Message::Key((key, true))) => daemon.press(key),
            Ok(Message::Key((key, false))) => daemon.release(key),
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
            Ok(Message::Broken(reason)) => {
                daemon.broken = Some(reason.clone());
                daemon.report(
                    &format!("Speech engine stopped: {reason}"),
                    Some(Reply::Failed),
                );
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        daemon.tick();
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
    fn an_idle_engine_is_dropped_and_loaded_again() {
        let (jobs, queue) = mpsc::channel();
        let (done, seen) = mpsc::channel();
        let loads = done.clone();
        let worker = std::thread::spawn(move || {
            let mut count = 0;
            keep(
                queue,
                Some(Duration::from_millis(50)),
                None::<u32>,
                move || {
                    count += 1;
                    loads.send(("load", count)).unwrap();
                    Ok(count)
                },
                |engine, _, _, _| done.send(("run", *engine)).is_ok(),
                |reason| panic!("{reason}"),
            );
        });
        let speak = || Job::Transcribe(0, Key::Command, Vec::new());
        jobs.send(Job::Load).unwrap();
        jobs.send(speak()).unwrap();
        assert_eq!(seen.recv(), Ok(("load", 1)));
        assert_eq!(seen.recv(), Ok(("run", 1)));
        std::thread::sleep(Duration::from_millis(200));
        jobs.send(speak()).unwrap();
        assert_eq!(seen.recv(), Ok(("load", 2)));
        assert_eq!(seen.recv(), Ok(("run", 2)));
        drop(jobs);
        worker.join().unwrap();
    }

    #[test]
    fn idle_time_can_be_changed_or_turned_off() {
        assert_eq!(idle_time(None), Some(Duration::from_secs(IDLE_SECONDS)));
        assert_eq!(idle_time(Some("30")), Some(Duration::from_secs(30)));
        assert_eq!(idle_time(Some("0")), None);
    }

    #[test]
    fn dictation_cannot_press_enter() {
        assert_eq!(
            clean_dictation("Um, list\nthe files\r uh."),
            "list the files"
        );
    }
}
