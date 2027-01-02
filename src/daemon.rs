//! The persistent part: keys in, actions, typing and replies out. Audio and
//! transcripts stay in memory; nothing is written to disk.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::actions::{self, Action};
use crate::agent::{self, Task};
use crate::audio::{self, Recorder, MAX_SECONDS};
use crate::config;
use crate::extras::{self, Extra};
use crate::hotkey::{self, Key, KeyEvent};
use crate::intent::{Guess, Intent};
use crate::ui::{self, Kind};
use crate::voice::{self, Reply};
use crate::wake::{self, Listener};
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
/// `ZERO_AWAKE_SECONDS` sets it; 0 stays awake until told to sleep.
const AWAKE_SECONDS: u64 = 0;
/// How long nobody need speak before listening gives up.
const PATIENCE: Duration = Duration::from_secs(6);
/// After a spoken request, another may follow without "Hey Zero".
const FOLLOW_PATIENCE: Duration = Duration::from_secs(8);
/// Time for the reply to finish before the microphone is used again.
const REPLY_TIME: Duration = Duration::from_millis(1700);
/// Longest request when nothing but silence ends it.
const HANDS_FREE_LIMIT: Duration = Duration::from_secs(20);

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
    ui::show(Kind::Result, Duration::from_millis(3500), message);
}

fn listening() {
    ui::show(Kind::Listening, Duration::ZERO, "Listening…");
}

/// Drops "Hey Zero" and anything said before it.
fn after_name(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let name = words.iter().take(8).rposition(|word| {
        let bare = word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        matches!(bare.as_str(), "zero" | "0" | "zeros" | "ziro")
    });
    match name {
        // "zero" as part of a request, as in "set volume to zero", stays.
        Some(at)
            if at == 0
                || matches!(
                    words[at - 1]
                        .trim_matches(|c: char| !c.is_alphanumeric())
                        .to_lowercase()
                        .as_str(),
                    "hey" | "hay" | "a" | "hi" | "okay" | "ok"
                ) =>
        {
            words[at + 1..].join(" ")
        }
        _ => text.to_owned(),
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

/// What started a recording.
#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    /// A key is held, or a shortcut toggles it.
    Held,
    /// Woken with a long press.
    Greeted,
    /// "Hey Zero".
    Called,
    /// Just after an earlier request.
    Follow,
}

/// One recording on its way to words.
#[derive(Clone, Copy)]
struct Take {
    generation: u64,
    key: Key,
    how: How,
}

enum Message {
    Key(KeyEvent),
    Client(UnixStream, String),
    Called,
    Heard(Take, Result<String, String>),
    Broken(String),
}

enum Job {
    /// Sent when a key goes down, so the model loads while the user speaks.
    Load,
    Transcribe(Take, Vec<f32>),
    /// Frees the model at once.
    Unload,
}

/// Holds the engine for as long as it is in use. After `idle` without a job it
/// is dropped, and the next job loads it again. A failed load ends the loop:
/// a failed NPU is never retried.
fn keep<E>(
    queue: Receiver<Job>,
    idle: Option<Duration>,
    mut engine: Option<E>,
    mut load: impl FnMut() -> Result<E, String>,
    mut run: impl FnMut(&mut E, Take, Vec<f32>) -> bool,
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
        if matches!(job, Job::Unload) {
            engine = None;
            continue;
        }
        let mut ready = match engine.take() {
            Some(ready) => ready,
            None => match load() {
                Ok(loaded) => loaded,
                Err(reason) => return failed(reason),
            },
        };
        if let Job::Transcribe(take, audio) = job {
            if !run(&mut ready, take, audio) {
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

struct Daemon {
    data: PathBuf,
    recording: Option<(Key, Recorder, Instant, How)>,
    /// Watches a microphone for "Hey Zero" while awake.
    listener: Option<Listener>,
    /// The last request came through that microphone.
    by_name: bool,
    /// When to listen for a follow-up.
    follow: Option<Instant>,
    /// A song ZERO itself is playing.
    song: Option<Child>,
    /// Bumped to drop every reminder still waiting.
    reminders: Arc<AtomicU64>,
    /// When the wake-word microphone was last looked after.
    checked: Instant,
    events: Sender<Message>,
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
        if matches!(reply, Some(Reply::Failed)) {
            ui::show(Kind::Error, Duration::from_secs(6), message);
        } else {
            notify(message);
        }
        if let Some(reply) = reply {
            voice::say(&self.data, reply);
        }
    }

    fn awake(&self) -> bool {
        self.used
            .is_some_and(|at| self.awake_for.is_zero() || at.elapsed() < self.awake_for)
    }

    /// Starts watching for "Hey Zero", if there is a microphone for it.
    fn listen_for_name(&mut self) {
        if self.listener.as_mut().is_some_and(Listener::alive) {
            return;
        }
        self.listener = None;
        if !self.data.join("wake/zero-wake").is_file() {
            return;
        }
        let Some(source) = wake::source() else {
            return;
        };
        let events = self.events.clone();
        match Listener::start(&self.data, &source, move || {
            let _ = events.send(Message::Called);
        }) {
            Ok(listener) => self.listener = Some(listener),
            Err(error) => self.last = error,
        }
    }

    fn configure(&mut self) {
        self.wake_hold = Duration::from_millis(config::number("WAKE_HOLD_MS", WAKE_HOLD_MS));
        self.awake_for = Duration::from_secs(config::number("AWAKE_SECONDS", AWAKE_SECONDS));
        // Restarted with the new microphone and strictness.
        self.listener = None;
        if self.awake() {
            self.listen_for_name();
        }
        if !config::on("OVERLAY", true) {
            ui::close();
        }
    }

    fn sleep(&mut self) {
        self.listener = None;
        self.follow = None;
        self.confirm = None;
        self.used = None;
        let _ = self.jobs.send(Job::Unload);
        ui::close();
        self.report("Sleeping. Hold F8 to wake me", Some(Reply::Done));
    }

    /// "Hey Zero" was heard.
    fn called(&mut self) {
        // While something is being recorded, its words are enough.
        if !self.awake() || self.recording.is_some() || self.broken.is_some() {
            return;
        }
        let Some(listener) = &self.listener else {
            return;
        };
        let recorder = Recorder::shared(listener.collect(true));
        self.follow = None;
        self.by_name = true;
        self.used = Some(Instant::now());
        let _ = self.jobs.send(Job::Load);
        self.recording = Some((Key::Command, recorder, Instant::now(), How::Called));
        audio::chime();
        listening();
    }

    fn follow_up(&mut self) {
        self.follow = None;
        if self.recording.is_some() || !self.awake() {
            return;
        }
        match self.listener.as_ref().filter(|_| self.by_name) {
            Some(listener) => {
                let recorder = Recorder::shared(listener.collect(false));
                self.recording = Some((Key::Command, recorder, Instant::now(), How::Follow));
                let _ = self.jobs.send(Job::Load);
                listening();
            }
            None => self.start(Key::Command, How::Follow),
        }
    }

    fn press(&mut self, key: Key) {
        if key == Key::Command && !self.awake() {
            self.waking = Some((Instant::now(), false));
            return;
        }
        // A key press takes over from hands-free listening.
        if self
            .recording
            .as_ref()
            .is_some_and(|(_, _, _, how)| *how != How::Held)
        {
            self.drop_recording();
        }
        self.by_name = false;
        self.start(key, How::Held);
    }

    fn release(&mut self, key: Key) {
        if key == Key::Command && self.waking.take().is_some() {
            return; // let go too soon: a stray press
        }
        let Some((held, _, _, how)) = &self.recording else {
            return;
        };
        // Letting go after the greeting leaves ZERO listening.
        if *held == key && *how == How::Held {
            self.finish();
        }
    }

    fn drop_recording(&mut self) {
        self.recording = None;
        self.follow = None;
        if let Some(listener) = &self.listener {
            listener.stop_collecting();
        }
    }

    /// Wakes ZERO, says hello and listens until the speaker stops. Already
    /// awake, a chime is enough.
    fn wake(&mut self) {
        self.waking = None;
        if self.recording.is_some() {
            return;
        }
        let _ = self.jobs.send(Job::Load);
        self.by_name = false;
        self.follow = None;
        if self.awake() {
            self.start(Key::Command, How::Greeted);
            audio::chime();
        } else {
            notify("Hi, I'm listening");
            voice::greet(&self.data);
            self.start(Key::Command, How::Greeted);
        }
        self.listen_for_name();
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
        // A restarted sound server or a newly plugged microphone is picked up.
        if self.recording.is_none() && self.checked.elapsed() >= Duration::from_secs(10) {
            self.checked = Instant::now();
            if self.awake() {
                self.listen_for_name();
            } else {
                self.listener = None;
            }
        }
        if self.follow.is_some_and(|at| Instant::now() >= at) {
            self.follow_up();
        }
        let Some((_, recorder, since, how)) = &self.recording else {
            return;
        };
        let patience = if *how == How::Follow {
            FOLLOW_PATIENCE
        } else {
            PATIENCE
        };
        let limit = if *how == How::Held {
            Duration::from_secs(MAX_SECONDS as u64)
        } else {
            HANDS_FREE_LIMIT
        };
        if since.elapsed() >= limit || (*how != How::Held && recorder.done_speaking(patience)) {
            self.finish();
        }
    }

    fn start(&mut self, key: Key, how: How) {
        if let Some(reason) = self.broken.clone() {
            self.report(
                &format!("Speech engine stopped: {reason}"),
                Some(Reply::Failed),
            );
        } else if self.recording.is_none() {
            match Recorder::start() {
                Ok(recorder) => {
                    self.recording = Some((key, recorder, Instant::now(), how));
                    self.follow = None;
                    self.used = Some(Instant::now());
                    let _ = self.jobs.send(Job::Load);
                    listening();
                }
                Err(error) => self.report(&error, Some(Reply::Failed)),
            }
        }
    }

    fn finish(&mut self) {
        let Some((key, recorder, _, how)) = self.recording.take() else {
            return;
        };
        if let Some(listener) = &self.listener {
            listener.stop_collecting();
        }
        // Nothing said hands-free: go quiet. After "Hey Zero" the request may
        // already be in the sound from before, so that is always read.
        let silent = matches!(how, How::Greeted | How::Follow) && !recorder.spoke();
        let audio = recorder.finish();
        let take = Take {
            generation: self.generation,
            key,
            how,
        };
        if silent {
            notify("Say \"Hey Zero\" or hold F8");
        } else if audio.len() < SAMPLE_RATE / 4 {
            // A tap shorter than a quarter second is not speech.
            self.report("Hold the key while you speak", None);
        } else if self.jobs.send(Job::Transcribe(take, audio)).is_err() {
            self.broken = Some("the engine thread ended".into());
        } else {
            ui::show(Kind::Thinking, Duration::from_secs(60), "");
        }
    }

    fn cancel(&mut self) {
        self.generation += 1;
        self.drop_recording();
        self.waking = None;
        self.confirm = None;
        self.report("Cancelled", Some(Reply::Cancelled));
    }

    /// True if another request may well follow.
    fn command(&mut self, heard: &str, how: How) -> bool {
        let pending = self
            .confirm
            .take()
            .filter(|(_, asked)| asked.elapsed() < CONFIRM_WINDOW);
        let words = commands::words(heard);
        if words == ["cancel"] || words == ["never", "mind"] {
            self.cancel();
            return false;
        }
        if words == ["go", "to", "sleep"] || words == ["stop", "listening"] {
            self.sleep();
            return false;
        }
        if let Some((task, _)) = pending {
            if words == ["confirm"] || words == ["yes", "confirm"] {
                return self.perform(task, heard);
            }
        }
        if words == ["undo"] || words == ["undo", "that"] {
            match self.undo.take() {
                Some(action) => match actions::execute(&action) {
                    Ok(()) => self.report("Undone", Some(Reply::Done)),
                    Err(error) => self.report(&error, Some(Reply::Failed)),
                },
                None => self.report("Nothing to undo", None),
            }
            return true;
        }
        if let Some(extra) = extras::understand(heard) {
            return self.extra(extra, heard);
        }
        let apps = actions::installed_apps();
        let find = |name: &str| actions::match_app(name, apps.keys()).cloned();
        match commands::understand(heard, find) {
            // A fixed command is exact, so only power waits for "confirm".
            Some(action) if action.is_power() => self.request(Task::Act(action), heard, true),
            Some(action) => self.perform(Task::Act(action), heard),
            None => self.ask_agent(heard, &apps, how),
        }
    }

    /// Anything outside the fixed commands.
    fn ask_agent(&mut self, heard: &str, apps: &BTreeMap<String, PathBuf>, how: How) -> bool {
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
            Err(error) => {
                self.report(&error, Some(Reply::Failed));
                false
            }
            Ok(found) => match agent::task(&found) {
                Some(task) => {
                    let what = format!("{} {}", found.tool.replace('_', " "), found.argument);
                    let shown = if found.sure {
                        format!("{heard} → {what}")
                    } else {
                        format!("{heard}\nDid you mean: {}?", what.trim_end())
                    };
                    let ask = !found.sure || task.needs_confirm();
                    self.request(task, &shown, ask)
                }
                None => {
                    // Talk in the room reaches a follow-up: no reply to that.
                    let reply = (how != How::Follow).then_some(Reply::Unknown);
                    self.report(&format!("Not a command: {heard}"), reply);
                    false
                }
            },
        }
    }

    /// Does the task now, or first asks for "confirm": for what is hard to take
    /// back, and for a guess.
    fn request(&mut self, task: Task, shown: &str, ask: bool) -> bool {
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
        ui::show(
            Kind::Ask,
            CONFIRM_WINDOW,
            &format!("{shown}\nSay \"confirm\" within 15 seconds"),
        );
        voice::say(&self.data, reply);
        true // so "confirm" needs no "Hey Zero"
    }

    fn perform(&mut self, task: Task, shown: &str) -> bool {
        let action = match task {
            Task::Act(action) => action,
            Task::Type(text) => {
                match type_text(&clean_dictation(&text)) {
                    Ok(()) => self.last = "text typed".into(),
                    Err(error) => self.report(&error, Some(Reply::Failed)),
                }
                return true;
            }
            Task::Timer(time) => {
                let data = self.data.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(time);
                    notify("Time is up");
                    voice::say(&data, Reply::TimerDone);
                });
                self.report(shown, Some(Reply::Done));
                return true;
            }
        };
        let undo = actions::undo(&action);
        if let Err(error) = actions::execute(&action) {
            self.report(&error, Some(Reply::Failed));
            return false;
        }
        self.undo = undo;
        // Music or a video may start now, and would be taken for a request.
        let quiet = !matches!(
            action,
            Action::Media(_) | Action::Url(_) | Action::Search(_) | Action::File(_) | Action::Lock
        ) && !action.is_power();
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
        quiet
    }

    /// Reminders and songs.
    fn extra(&mut self, extra: Extra, heard: &str) -> bool {
        match extra {
            Extra::Remind(what, when) => {
                let Some(at) = extras::due(&when, heard) else {
                    self.report("Could not work out the time", Some(Reply::Failed));
                    return false;
                };
                let mut all = extras::load(&self.data);
                all.push((at, what.clone()));
                if let Err(error) = extras::save(&self.data, &all) {
                    self.report(&error, Some(Reply::Failed));
                }
                self.remind(at, what);
                self.report(heard, Some(Reply::Done));
            }
            Extra::Reminders => {
                let now = extras::epoch();
                let list: Vec<String> = extras::load(&self.data)
                    .iter()
                    .map(|(at, what)| format!("{what}: in {} min", (at - now).div_ceil(60)))
                    .collect();
                let text = if list.is_empty() {
                    "No reminders".into()
                } else {
                    list.join("\n")
                };
                self.last = text.clone();
                ui::show(Kind::Result, Duration::from_secs(10), &text);
            }
            Extra::Forget => {
                self.reminders.fetch_add(1, Ordering::SeqCst);
                match extras::save(&self.data, &[]) {
                    Ok(()) => self.report("Reminders cleared", Some(Reply::Done)),
                    Err(error) => self.report(&error, Some(Reply::Failed)),
                }
            }
            Extra::Play(name) => {
                self.stop_song();
                self.song = extras::play(&name);
                if self.song.is_some() {
                    self.report(&format!("Playing {name}"), Some(Reply::Opening));
                } else {
                    let url = Action::Url(extras::search_url(&name));
                    match actions::execute(&url) {
                        Ok(()) => self.report(heard, Some(Reply::Opening)),
                        Err(error) => self.report(&error, Some(Reply::Failed)),
                    }
                }
                return false; // the song would be taken for a request
            }
            Extra::Stop => {
                if !self.stop_song() {
                    // Something else is playing: ask the player to pause.
                    return self.perform(Task::Act(Action::Media(actions::Media::Pause)), heard);
                }
                self.report("Stopped", None);
            }
        }
        true
    }

    fn stop_song(&mut self) -> bool {
        let Some(mut song) = self.song.take() else {
            return false;
        };
        let playing = matches!(song.try_wait(), Ok(None));
        let _ = song.kill();
        let _ = song.wait();
        playing
    }

    fn remind(&self, at: u64, what: String) {
        let data = self.data.clone();
        let current = self.reminders.clone();
        let mine = current.load(Ordering::SeqCst);
        std::thread::spawn(move || {
            // Short naps by the clock, so a suspended computer is not late.
            while extras::epoch() < at {
                let left = at - extras::epoch().min(at);
                std::thread::sleep(Duration::from_secs(left.min(20)));
            }
            if current.load(Ordering::SeqCst) == mine {
                ui::show(Kind::Ask, Duration::from_secs(30), &what);
                voice::say(&data, Reply::Reminder);
            }
        });
    }

    fn heard(&mut self, take: Take, result: Result<String, String>) {
        let Take { key, how, .. } = take;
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
            Ok(text) => {
                let text = match how {
                    How::Called | How::Follow => after_name(&text),
                    _ => text,
                };
                if commands::words(&text).is_empty() {
                    // Only the name: wait for the request.
                    if how == How::Called {
                        self.follow = Some(Instant::now());
                    }
                } else if self.command(&text, how) && how != How::Held {
                    self.follow = Some(Instant::now() + REPLY_TIME);
                }
            }
        }
    }

    fn client(&mut self, mut stream: UnixStream, word: &str) -> bool {
        let mut keep = true;
        let answer = match word {
            "status" => match &self.broken {
                Some(reason) => format!("speech engine stopped: {reason}"),
                None => format!(
                    "{}; \"Hey Zero\": {}; last: {}",
                    if self.awake() { "awake" } else { "asleep" },
                    if self.listener.is_some() { "on" } else { "off" },
                    self.last
                ),
            },
            // For a headset button or any other shortcut.
            "wake" => {
                self.wake();
                "ok".into()
            }
            // A setting changed: take it up now.
            "reload" => {
                self.configure();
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
                    self.by_name = false;
                    let key = if word == "toggle" {
                        Key::Command
                    } else {
                        Key::Dictate
                    };
                    self.start(key, How::Held);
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
    let heard = events.clone();
    std::thread::spawn(move || {
        keep(
            queue,
            idle,
            None, // asleep: nothing is loaded until it is woken
            Engine::start,
            |engine, take, audio| {
                let result = engine.transcribe(&audio);
                let good = result.is_ok();
                heard.send(Message::Heard(take, result)).is_ok() && good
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
        listener: None,
        by_name: false,
        follow: None,
        song: None,
        reminders: Arc::new(AtomicU64::new(0)),
        checked: Instant::now(),
        events,
        waking: None,
        wake_hold: Duration::from_millis(config::number("WAKE_HOLD_MS", WAKE_HOLD_MS)),
        awake_for: Duration::from_secs(config::number("AWAKE_SECONDS", AWAKE_SECONDS)),
        used: None,
        generation: 0,
        confirm: None,
        undo: None,
        intent: None,
        last: "nothing yet".into(),
        broken: None,
        jobs,
    };
    for (at, what) in extras::load(&daemon.data) {
        daemon.remind(at, what);
    }
    if config::on("START_AWAKE", false) {
        daemon.used = Some(Instant::now());
        daemon.listen_for_name();
    }
    loop {
        let busy = daemon.waking.is_some() || daemon.recording.is_some() || daemon.follow.is_some();
        let pause = if busy { 50 } else { 500 };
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
            Ok(Message::Called) => daemon.called(),
            Ok(Message::Heard(take, result)) => {
                if take.generation == daemon.generation {
                    daemon.heard(take, result);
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
    daemon.stop_song();
    ui::close();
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
                |engine, _, _| done.send(("run", *engine)).is_ok(),
                |reason| panic!("{reason}"),
            );
        });
        let take = Take {
            generation: 0,
            key: Key::Command,
            how: How::Held,
        };
        let speak = || Job::Transcribe(take, Vec::new());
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
    fn the_name_is_not_part_of_the_request() {
        assert_eq!(after_name("Hey Zero, open Firefox."), "open Firefox.");
        assert_eq!(after_name("so anyway hey, Zero. Pause"), "Pause");
        assert_eq!(after_name("Hey Zero."), "");
        assert_eq!(after_name("set volume to zero"), "set volume to zero");
    }

    #[test]
    fn dictation_cannot_press_enter() {
        assert_eq!(
            clean_dictation("Um, list\nthe files\r uh."),
            "list the files"
        );
    }
}
