#![forbid(unsafe_code)]

//! Allowlisted Linux skill execution.
//!
//! Commands are fixed by typed Intent values. No recognized audio, model output
//! or caller-provided text is ever interpreted as a shell command.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use zero_core::{AuthorizedIntent, Intent, SkillError, SkillExecutor};

pub trait ProcessRunner {
    fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError>;
    fn spawn(&mut self, program: &str, args: &[&str]) -> Result<(), SkillError>;
    fn program_exists(&self, program: &str) -> bool;
}

/// Wall-clock limit for one subprocess. A hung `playerctl` or `wpctl` must not
/// freeze the assistant.
pub const DEFAULT_PROCESS_TIMEOUT: Duration = Duration::from_secs(10);
/// Captured stdout/stderr is truncated here; the pipe is still drained so the
/// child can never block on a full pipe.
pub const MAX_CAPTURED_BYTES: usize = 64 * 1024;
const TIMEOUT_POLL_INTERVAL: Duration = Duration::from_millis(10);
const READER_GRACE: Duration = Duration::from_millis(250);
const MAX_ERROR_DETAIL_CHARS: usize = 512;

/// Programs that control the machine. They are resolved only from fixed system
/// directories, never from the inherited `PATH`, so a poisoned `PATH` cannot
/// substitute them.
const TRUSTED_SYSTEM_PROGRAMS: &[&str] = &["systemctl", "loginctl"];
const TRUSTED_SYSTEM_DIRECTORIES: &[&str] = &["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
/// Dynamic-loader injection variables removed from trusted system programs.
const LOADER_ENVIRONMENT: &[&str] = &["LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessLimits {
    pub timeout: Duration,
    pub max_output_bytes: usize,
}

impl Default for ProcessLimits {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_PROCESS_TIMEOUT,
            max_output_bytes: MAX_CAPTURED_BYTES,
        }
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn is_trusted_system_program(program: &str) -> bool {
    TRUSTED_SYSTEM_PROGRAMS.contains(&program)
}

/// Resolves a bare program name to an executable file.
///
/// System-control programs are looked up only in `trusted_directories`; every
/// other program is looked up in `path_directories`. Relative `PATH` entries
/// (including the empty "current directory" entry) are ignored.
pub fn resolve_program(
    program: &str,
    path_directories: &[PathBuf],
    trusted_directories: &[PathBuf],
) -> Result<PathBuf, SkillError> {
    if program.is_empty() || program.contains('/') {
        return Err(SkillError {
            message: format!("refusing to run non-bare program name {program:?}"),
        });
    }
    let trusted = is_trusted_system_program(program);
    let directories = if trusted {
        trusted_directories
    } else {
        path_directories
    };
    directories
        .iter()
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(program))
        .find(|candidate| is_executable_file(candidate))
        .ok_or_else(|| SkillError {
            message: if trusted {
                format!(
                    "{program} was not found in the trusted system directories (PATH is never consulted for system-control programs)"
                )
            } else {
                format!("{program} was not found in PATH")
            },
        })
}

/// Output captured on a background thread. The buffer is shared so that whatever
/// was read is still available if a grandchild keeps the pipe open past the
/// child's exit.
struct Capture {
    buffer: Arc<Mutex<Vec<u8>>>,
    finished: mpsc::Receiver<()>,
    reader: Option<thread::JoinHandle<()>>,
}

impl Capture {
    fn start<R: Read + Send + 'static>(pipe: Option<R>, max_bytes: usize) -> Self {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let (sender, finished) = mpsc::channel();
        let reader = match pipe {
            Some(mut pipe) => {
                let shared = Arc::clone(&buffer);
                Some(thread::spawn(move || {
                    let mut chunk = [0_u8; 4096];
                    loop {
                        match pipe.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(count) => {
                                if let Ok(mut kept) = shared.lock() {
                                    let room = max_bytes.saturating_sub(kept.len());
                                    kept.extend_from_slice(&chunk[..count.min(room)]);
                                }
                            }
                        }
                    }
                    let _ = sender.send(());
                }))
            }
            None => {
                let _ = sender.send(());
                None
            }
        };
        Self {
            buffer,
            finished,
            reader,
        }
    }

    /// Waits briefly for end-of-stream, then returns what has been read.
    fn finish(self, process_group: u32) -> Vec<u8> {
        let reader_finished = if self.finished.recv_timeout(READER_GRACE).is_ok() {
            true
        } else {
            // A grandchild may have inherited a pipe. Kill the remaining group
            // before returning so the reader can observe EOF and exit.
            signal_process_group(process_group, "-KILL");
            self.finished.recv_timeout(READER_GRACE).is_ok()
        };
        if reader_finished {
            if let Some(reader) = self.reader {
                let _ = reader.join();
            }
        }
        self.buffer
            .lock()
            .map(|kept| kept.clone())
            .unwrap_or_default()
    }
}

fn truncate_detail(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= MAX_ERROR_DETAIL_CHARS {
        trimmed.to_owned()
    } else {
        let mut shortened: String = trimmed.chars().take(MAX_ERROR_DETAIL_CHARS).collect();
        shortened.push('…');
        shortened
    }
}

/// Signal a dedicated child process group using the system `kill` utility.
/// The helper is resolved only from fixed system locations, never PATH.
fn signal_process_group(process_group: u32, signal: &str) {
    let group = format!("-{process_group}");
    for executable in ["/usr/bin/kill", "/bin/kill"] {
        if Path::new(executable).is_file() {
            let result = Command::new(executable)
                .arg(signal)
                .arg("--")
                .arg(&group)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if result.is_ok() {
                return;
            }
        }
    }
}

/// Runs one program with stdin closed, bounded output and a hard deadline. On
/// timeout the child is killed **and reaped**, so no process or zombie is left.
fn run_bounded(
    executable: &Path,
    name: &str,
    args: &[&str],
    limits: ProcessLimits,
    scrub_environment: &[&str],
) -> Result<String, SkillError> {
    let mut command = Command::new(executable);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Every descendant inherits this group unless it deliberately detaches.
        .process_group(0);
    for variable in scrub_environment {
        command.env_remove(variable);
    }
    let mut child = command.spawn().map_err(|error| SkillError {
        message: format!("failed to start {name}: {error}"),
    })?;
    let stdout = Capture::start(child.stdout.take(), limits.max_output_bytes);
    let stderr = Capture::start(child.stderr.take(), limits.max_output_bytes);

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= limits.timeout => {
                let process_group = child.id();
                signal_process_group(process_group, "-KILL");
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout.finish(process_group);
                let _ = stderr.finish(process_group);
                return Err(SkillError {
                    message: format!(
                        "{name} did not finish within {} ms and was terminated; its outcome is unknown",
                        limits.timeout.as_millis()
                    ),
                });
            }
            Ok(None) => thread::sleep(TIMEOUT_POLL_INTERVAL),
            Err(error) => {
                signal_process_group(child.id(), "-KILL");
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout.finish(child.id());
                let _ = stderr.finish(child.id());
                return Err(SkillError {
                    message: format!("failed to wait for {name}: {error}"),
                });
            }
        }
    };
    // A descendant that retained stdout/stderr must not leak a reader thread.
    // If the pipe does not close promptly, terminate the command's process group.
    let process_group = child.id();
    let stdout = stdout.finish(process_group);
    let stderr = stderr.finish(process_group);
    if !status.success() {
        return Err(SkillError {
            message: format!(
                "{name} exited with {status}: {}",
                truncate_detail(&String::from_utf8_lossy(&stderr))
            ),
        });
    }
    Ok(String::from_utf8_lossy(&stdout).trim().to_owned())
}

/// Launches a long-lived program (a terminal) detached from the assistant's
/// stdio and reaps it in the background, so it never becomes a zombie.
fn spawn_reaped(executable: &Path, name: &str, args: &[&str]) -> Result<u32, SkillError> {
    let mut child = Command::new(executable)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| SkillError {
            message: format!("failed to launch {name}: {error}"),
        })?;
    let pid = child.id();
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

#[derive(Debug, Default)]
pub struct SystemProcessRunner;

impl SystemProcessRunner {
    fn path_directories() -> Vec<PathBuf> {
        std::env::var_os("PATH")
            .map(|paths| std::env::split_paths(&paths).collect())
            .unwrap_or_default()
    }

    fn trusted_directories() -> Vec<PathBuf> {
        TRUSTED_SYSTEM_DIRECTORIES
            .iter()
            .map(PathBuf::from)
            .collect()
    }

    fn resolve(program: &str) -> Result<PathBuf, SkillError> {
        resolve_program(
            program,
            &Self::path_directories(),
            &Self::trusted_directories(),
        )
    }
}

impl ProcessRunner for SystemProcessRunner {
    fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError> {
        let executable = Self::resolve(program)?;
        run_bounded(
            &executable,
            program,
            args,
            ProcessLimits::default(),
            if is_trusted_system_program(program) {
                LOADER_ENVIRONMENT
            } else {
                &[]
            },
        )
    }

    fn spawn(&mut self, program: &str, args: &[&str]) -> Result<(), SkillError> {
        let executable = Self::resolve(program)?;
        spawn_reaped(&executable, program, args).map(|_| ())
    }

    fn program_exists(&self, program: &str) -> bool {
        if program.contains('/') {
            return false;
        }
        Self::path_directories()
            .iter()
            .map(|directory| directory.join(program))
            .any(|path| is_executable_file(&path))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSkill {
    ShowTime,
    MediaPlayPause,
    VolumeUp,
    VolumeDown,
    OpenTerminal,
    LockScreen,
    Shutdown,
    Restart,
}

impl TryFrom<Intent> for LinuxSkill {
    type Error = SkillError;

    fn try_from(intent: Intent) -> Result<Self, Self::Error> {
        match intent {
            Intent::ShowTime => Ok(Self::ShowTime),
            Intent::MediaPlayPause => Ok(Self::MediaPlayPause),
            Intent::VolumeUp => Ok(Self::VolumeUp),
            Intent::VolumeDown => Ok(Self::VolumeDown),
            Intent::OpenTerminal => Ok(Self::OpenTerminal),
            Intent::LockScreen => Ok(Self::LockScreen),
            Intent::Shutdown => Ok(Self::Shutdown),
            Intent::Restart => Ok(Self::Restart),
            Intent::Unknown => Err(SkillError {
                message: "unknown intent cannot execute a Linux skill".into(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillStatus {
    pub skill: LinuxSkill,
    pub output: Option<String>,
}

fn validate_time_output(output: String) -> Result<String, SkillError> {
    let value = output.trim();
    let bytes = value.as_bytes();
    let valid = bytes.len() == 5
        && bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit()
        && bytes[2] == b':'
        && bytes[3].is_ascii_digit()
        && bytes[4].is_ascii_digit()
        && value[0..2].parse::<u8>().is_ok_and(|hour| hour < 24)
        && value[3..5].parse::<u8>().is_ok_and(|minute| minute < 60);
    if !valid {
        return Err(SkillError {
            message: format!("date returned an invalid 24-hour time: {value}"),
        });
    }
    Ok(value.to_owned())
}

fn parse_wpctl_volume(output: &str) -> Result<f32, SkillError> {
    let value = output
        .trim()
        .strip_prefix("Volume:")
        .ok_or_else(|| SkillError {
            message: format!("wpctl returned an invalid volume response: {output}"),
        })?
        .split_whitespace()
        .next()
        .ok_or_else(|| SkillError {
            message: "wpctl returned an empty volume value".into(),
        })?
        .parse::<f32>()
        .map_err(|error| SkillError {
            message: format!("wpctl returned an invalid volume value: {error}"),
        })?;
    if !value.is_finite() || !(0.0..=10.0).contains(&value) {
        return Err(SkillError {
            message: format!("wpctl volume is outside the accepted range: {value}"),
        });
    }
    Ok(value)
}

fn parse_systemd_boolean(output: &str, property: &str) -> Result<bool, SkillError> {
    match output.trim() {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        value => Err(SkillError {
            message: format!("loginctl returned an invalid {property} value: {value}"),
        }),
    }
}

fn verify_session_lock<R: ProcessRunner>(runner: &mut R) -> Result<(), SkillError> {
    // lock-session returns an error when logind cannot signal this session.
    // LockedHint is then polled because the desktop lock manager updates it
    // asynchronously after handling the Lock() signal.
    runner.run("loginctl", &["lock-session"])?;
    for attempt in 0..10 {
        let locked = runner.run(
            "loginctl",
            &["show-session", "self", "--property=LockedHint", "--value"],
        )?;
        if parse_systemd_boolean(&locked, "LockedHint")? {
            return Ok(());
        }
        if attempt < 9 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err(SkillError {
        message: "login session did not report LockedHint=yes after lock request".into(),
    })
}

fn verify_volume_change(before: &str, after: &str, increase: bool) -> Result<(), SkillError> {
    let before_value = parse_wpctl_volume(before)?;
    let after_value = parse_wpctl_volume(after)?;
    let changed_as_requested = if increase {
        after_value > before_value
    } else {
        after_value < before_value
    };
    if !changed_as_requested {
        return Err(SkillError {
            message: format!(
                "volume postcondition failed: before={}, after={}, increase={increase}",
                before.trim(),
                after.trim()
            ),
        });
    }
    Ok(())
}

pub struct LinuxSkillExecutor<R: ProcessRunner> {
    runner: R,
    last_status: Option<SkillStatus>,
}

impl<R: ProcessRunner> LinuxSkillExecutor<R> {
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            last_status: None,
        }
    }

    pub fn last_status(&self) -> Option<&SkillStatus> {
        self.last_status.as_ref()
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn runner_mut(&mut self) -> &mut R {
        &mut self.runner
    }

    fn execute_skill(&mut self, skill: LinuxSkill) -> Result<Option<String>, SkillError> {
        match skill {
            LinuxSkill::ShowTime => {
                let output = self.runner.run("date", &["+%H:%M"])?;
                validate_time_output(output).map(Some)
            }
            LinuxSkill::MediaPlayPause => {
                let before = self.runner.run("playerctl", &["status"])?;
                let expected = match before.trim() {
                    "Playing" => "Paused",
                    "Paused" | "Stopped" => "Playing",
                    state => {
                        return Err(SkillError {
                            message: format!("unsupported media player state: {state}"),
                        })
                    }
                };
                self.runner.run("playerctl", &["play-pause"])?;
                let after = self.runner.run("playerctl", &["status"])?;
                if after.trim() != expected {
                    return Err(SkillError {
                        message: format!(
                            "media state verification failed: expected {expected}, received {}",
                            after.trim()
                        ),
                    });
                }
                Ok(Some(after))
            }
            LinuxSkill::VolumeUp | LinuxSkill::VolumeDown => {
                let increase = skill == LinuxSkill::VolumeUp;
                let before = self
                    .runner
                    .run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
                let adjustment = if increase { "5%+" } else { "5%-" };
                self.runner
                    .run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", adjustment])?;
                let after = self
                    .runner
                    .run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
                verify_volume_change(&before, &after, increase)?;
                Ok(Some(after))
            }
            LinuxSkill::OpenTerminal => {
                const TERMINALS: &[&str] = &["konsole", "kitty", "foot", "alacritty", "xterm"];
                let terminal = TERMINALS
                    .iter()
                    .copied()
                    .find(|candidate| self.runner.program_exists(candidate))
                    .ok_or_else(|| SkillError {
                        message: "no supported terminal emulator found in PATH".into(),
                    })?;
                self.runner.spawn(terminal, &[])?;
                Ok(None)
            }
            LinuxSkill::LockScreen => verify_session_lock(&mut self.runner).map(|_| None),
            LinuxSkill::Shutdown => self
                .runner
                .run("systemctl", &["--no-ask-password", "poweroff"])
                .map(|_| None),
            LinuxSkill::Restart => self
                .runner
                .run("systemctl", &["--no-ask-password", "reboot"])
                .map(|_| None),
        }
    }
}

impl<R: ProcessRunner> SkillExecutor for LinuxSkillExecutor<R> {
    fn execute(&mut self, authorized: AuthorizedIntent) -> Result<(), SkillError> {
        self.last_status = None;
        let skill = LinuxSkill::try_from(authorized.intent())?;
        let output = self.execute_skill(skill)?;
        self.last_status = Some(SkillStatus { skill, output });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use zero_core::{execute_decision, CommandRouter, DispatchDecision, ExecutionOutcome};
    use zero_npu_contract::ClassId;

    type RecordedCall = (String, Vec<String>, bool);
    type RecordedCalls = Rc<RefCell<Vec<RecordedCall>>>;

    #[derive(Debug, Default)]
    struct MockRunner {
        calls: RecordedCalls,
        available: Vec<String>,
        media_status: VecDeque<String>,
        volume_status: VecDeque<String>,
        lock_status: VecDeque<String>,
        fail_lock_request: bool,
    }

    impl ProcessRunner for MockRunner {
        fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError> {
            self.calls.borrow_mut().push((
                program.to_owned(),
                args.iter().map(|arg| (*arg).to_owned()).collect(),
                false,
            ));
            if program == "loginctl"
                && args.first() == Some(&"lock-session")
                && self.fail_lock_request
            {
                return Err(SkillError {
                    message: "mock lock request failed".into(),
                });
            }
            Ok(match program {
                "date" => "20:15".into(),
                "wpctl" if args.first() == Some(&"get-volume") => self
                    .volume_status
                    .pop_front()
                    .unwrap_or_else(|| "Volume: 0.55".into()),
                "playerctl" if args.first() == Some(&"status") => {
                    self.media_status.pop_front().unwrap_or_default()
                }
                "loginctl" if args.first() == Some(&"show-session") => {
                    self.lock_status.pop_front().unwrap_or_else(|| "no".into())
                }
                _ => String::new(),
            })
        }

        fn spawn(&mut self, program: &str, args: &[&str]) -> Result<(), SkillError> {
            self.calls.borrow_mut().push((
                program.to_owned(),
                args.iter().map(|arg| (*arg).to_owned()).collect(),
                true,
            ));
            Ok(())
        }

        fn program_exists(&self, program: &str) -> bool {
            self.available.iter().any(|candidate| candidate == program)
        }
    }

    #[test]
    fn show_time_uses_fixed_date_arguments() {
        let runner = MockRunner::default();
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        let decision = router.route_class_id(ClassId(1));
        assert!(matches!(decision, DispatchDecision::Dispatch(_)));
        assert_eq!(
            execute_decision(decision, &mut executor).unwrap(),
            ExecutionOutcome::Executed(Intent::ShowTime)
        );
        assert_eq!(
            calls.borrow().as_slice(),
            &[("date".into(), vec!["+%H:%M".into()], false)]
        );
        assert_eq!(
            executor.last_status().unwrap().output.as_deref(),
            Some("20:15")
        );
    }

    #[test]
    fn time_output_must_be_a_valid_24_hour_value() {
        assert_eq!(validate_time_output("20:15".into()).unwrap(), "20:15");
        assert!(validate_time_output("25:15".into()).is_err());
        assert!(validate_time_output("20:75".into()).is_err());
        assert!(validate_time_output("not-time".into()).is_err());
    }

    #[test]
    fn volume_adjustment_is_bounded_and_verified_by_query() {
        let runner = MockRunner {
            volume_status: VecDeque::from(["Volume: 0.50".to_owned(), "Volume: 0.55".to_owned()]),
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        let decision = router.route_class_id(ClassId(3));
        execute_decision(decision, &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[
                (
                    "wpctl".into(),
                    vec!["get-volume".into(), "@DEFAULT_AUDIO_SINK@".into()],
                    false
                ),
                (
                    "wpctl".into(),
                    vec![
                        "set-volume".into(),
                        "@DEFAULT_AUDIO_SINK@".into(),
                        "5%+".into()
                    ],
                    false
                ),
                (
                    "wpctl".into(),
                    vec!["get-volume".into(), "@DEFAULT_AUDIO_SINK@".into()],
                    false
                ),
            ]
        );
        assert_eq!(
            executor.last_status().unwrap().output.as_deref(),
            Some("Volume: 0.55")
        );
    }

    #[test]
    fn volume_up_fails_when_the_requested_change_did_not_happen() {
        let runner = MockRunner {
            volume_status: VecDeque::from(["Volume: 0.55".to_owned(), "Volume: 0.55".to_owned()]),
            ..MockRunner::default()
        };
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        assert!(execute_decision(router.route_class_id(ClassId(3)), &mut executor).is_err());
    }

    #[test]
    fn volume_down_requires_a_verified_decrease() {
        let runner = MockRunner {
            volume_status: VecDeque::from(["Volume: 0.55".to_owned(), "Volume: 0.50".to_owned()]),
            ..MockRunner::default()
        };
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(4)), &mut executor).unwrap();
        assert_eq!(
            executor.last_status().unwrap().output.as_deref(),
            Some("Volume: 0.50")
        );
    }

    #[test]
    fn media_toggle_reports_success_only_after_state_changes() {
        let runner = MockRunner {
            media_status: VecDeque::from(["Playing".to_owned(), "Paused".to_owned()]),
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(2)), &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[
                ("playerctl".into(), vec!["status".into()], false),
                ("playerctl".into(), vec!["play-pause".into()], false),
                ("playerctl".into(), vec!["status".into()], false),
            ]
        );
        assert_eq!(
            executor.last_status().unwrap().output.as_deref(),
            Some("Paused")
        );
    }

    #[test]
    fn media_toggle_fails_when_state_does_not_change() {
        let runner = MockRunner {
            media_status: VecDeque::from(["Playing".to_owned(), "Playing".to_owned()]),
            ..MockRunner::default()
        };
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        let decision = router.route_class_id(ClassId(2));
        assert!(execute_decision(decision, &mut executor).is_err());
    }

    #[test]
    fn failed_skill_does_not_leave_a_stale_success_status() {
        let runner = MockRunner {
            volume_status: VecDeque::from(["Volume: 0.50".to_owned(), "Volume: 0.50".to_owned()]),
            ..MockRunner::default()
        };
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(3)), &mut executor).unwrap_err();
        assert!(executor.last_status().is_none());
    }

    #[test]
    fn terminal_selection_uses_only_fixed_allowlist() {
        let runner = MockRunner {
            available: vec!["konsole".into(), "untrusted-shell".into()],
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(5)), &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[("konsole".into(), Vec::new(), true)]
        );
    }

    #[test]
    fn lock_screen_reports_success_only_after_locked_hint() {
        let runner = MockRunner {
            lock_status: VecDeque::from(["no".to_owned(), "yes".to_owned()]),
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(6)), &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[
                ("loginctl".into(), vec!["lock-session".into()], false),
                (
                    "loginctl".into(),
                    vec![
                        "show-session".into(),
                        "self".into(),
                        "--property=LockedHint".into(),
                        "--value".into()
                    ],
                    false
                ),
                (
                    "loginctl".into(),
                    vec![
                        "show-session".into(),
                        "self".into(),
                        "--property=LockedHint".into(),
                        "--value".into()
                    ],
                    false
                )
            ]
        );
    }

    #[test]
    fn lock_screen_stops_when_logind_rejects_the_lock_request() {
        let runner = MockRunner {
            fail_lock_request: true,
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        assert!(execute_decision(router.route_class_id(ClassId(6)), &mut executor).is_err());
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(calls.borrow()[0].1, vec!["lock-session"]);
    }

    #[test]
    fn lock_screen_fails_if_locked_hint_never_becomes_true() {
        let runner = MockRunner {
            lock_status: VecDeque::from(["no".to_owned()]),
            ..MockRunner::default()
        };
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        assert!(execute_decision(router.route_class_id(ClassId(6)), &mut executor).is_err());
    }

    #[test]
    fn shutdown_is_not_executed_until_exact_confirmation() {
        let runner = MockRunner::default();
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        let pending = router.route_class_id(ClassId(7));
        assert_eq!(
            execute_decision(pending, &mut executor).unwrap(),
            ExecutionOutcome::AwaitingConfirmation(Intent::Shutdown)
        );
        assert!(calls.borrow().is_empty());

        let authorized = router.confirm(Intent::Shutdown);
        execute_decision(authorized, &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[(
                "systemctl".into(),
                vec!["--no-ask-password".into(), "poweroff".into()],
                false
            )]
        );
    }

    #[test]
    fn restart_uses_systemd_and_not_a_shell() {
        let runner = MockRunner::default();
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        let pending = router.route_class_id(ClassId(8));
        let authorized = router.confirm(Intent::Restart);
        assert_eq!(
            pending,
            DispatchDecision::NeedsConfirmation(Intent::Restart)
        );
        execute_decision(authorized, &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[(
                "systemctl".into(),
                vec!["--no-ask-password".into(), "reboot".into()],
                false
            )]
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod process_hardening_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    const SH: &str = "/bin/sh";

    fn limits(timeout_ms: u64, max_output_bytes: usize) -> ProcessLimits {
        ProcessLimits {
            timeout: Duration::from_millis(timeout_ms),
            max_output_bytes,
        }
    }

    fn sh(script: &str, limits: ProcessLimits) -> Result<String, SkillError> {
        run_bounded(Path::new(SH), "sh", &["-c", script], limits, &[])
    }

    fn scratch_directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "zero-skills-{name}-{}-{:?}",
            std::process::id(),
            thread::current().id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn write_program(directory: &Path, name: &str, mode: u32) -> PathBuf {
        let path = directory.join(name);
        fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    fn process_exists(pid: u32) -> bool {
        Path::new(&format!("/proc/{pid}")).exists()
    }

    #[test]
    fn successful_command_returns_trimmed_stdout() {
        assert_eq!(
            sh("echo '  hello  '", limits(2_000, 4096)).unwrap(),
            "hello"
        );
    }

    #[test]
    fn failing_command_reports_status_and_stderr() {
        let error = sh("echo boom >&2; exit 3", limits(2_000, 4096)).unwrap_err();
        assert!(
            error.message.contains("exit status: 3"),
            "{}",
            error.message
        );
        assert!(error.message.contains("boom"), "{}", error.message);
    }

    #[test]
    fn hung_command_is_killed_reaped_and_reported() {
        let directory = scratch_directory("hung");
        let pid_file = directory.join("pid");
        let script = format!("echo $$ > '{}'; exec sleep 30", pid_file.display());
        let started = Instant::now();
        let error = sh(&script, limits(300, 4096)).unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(
            error.message.contains("was terminated"),
            "{}",
            error.message
        );
        assert!(error.message.contains("outcome is unknown"));
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(!process_exists(pid), "child {pid} survived the timeout");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn captured_output_is_capped_without_blocking_the_child() {
        let output = sh(
            "head -c 1000000 /dev/zero | tr '\\0' a",
            limits(5_000, 1000),
        )
        .unwrap();
        assert_eq!(output.len(), 1000);
    }

    #[test]
    fn stdin_is_closed_so_prompts_cannot_hang_the_assistant() {
        // `cat` would block forever if it inherited an open terminal or pipe.
        let started = Instant::now();
        let output = run_bounded(Path::new("/bin/cat"), "cat", &[], limits(2_000, 4096), &[]);
        assert_eq!(output.unwrap(), "");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_grandchild_holding_the_pipe_open_does_not_hang_and_partial_output_is_kept() {
        let started = Instant::now();
        let output = sh("sleep 3 & echo done", limits(5_000, 4096)).unwrap();
        assert_eq!(output, "done");
        assert!(started.elapsed() < Duration::from_millis(2_500));
    }

    #[test]
    fn loader_injection_variables_can_be_scrubbed_from_the_child() {
        let variable = format!("ZERO_TEST_SCRUB_{}", std::process::id());
        std::env::set_var(&variable, "present");
        let script = format!("echo \"${{{variable}-unset}}\"");
        let kept = sh(&script, limits(2_000, 4096)).unwrap();
        let scrubbed = run_bounded(
            Path::new(SH),
            "sh",
            &["-c", &script],
            limits(2_000, 4096),
            &[variable.as_str()],
        )
        .unwrap();
        std::env::remove_var(&variable);
        assert_eq!(kept, "present");
        assert_eq!(scrubbed, "unset");
        assert!(LOADER_ENVIRONMENT.contains(&"LD_PRELOAD"));
    }

    #[test]
    fn missing_executable_is_a_start_failure() {
        let error = run_bounded(
            Path::new("/nonexistent/zero-test-binary"),
            "zero-test-binary",
            &[],
            limits(1_000, 4096),
            &[],
        )
        .unwrap_err();
        assert!(error.message.contains("failed to start zero-test-binary"));
    }

    #[test]
    fn spawned_programs_are_reaped_and_leave_no_zombie() {
        let pid = spawn_reaped(Path::new("/bin/true"), "true", &[]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while process_exists(pid) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !process_exists(pid),
            "child {pid} was never reaped (zombie)"
        );
    }

    #[test]
    fn system_control_programs_ignore_a_poisoned_path() {
        let attacker = scratch_directory("attacker");
        let system = scratch_directory("system");
        write_program(&attacker, "systemctl", 0o755);
        write_program(&attacker, "loginctl", 0o755);
        // Only the attacker's directory has the program: refuse, never fall back to PATH.
        let error = resolve_program(
            "systemctl",
            std::slice::from_ref(&attacker),
            std::slice::from_ref(&system),
        )
        .unwrap_err();
        assert!(error.message.contains("trusted system directories"));
        // With a genuine system copy present, it wins even if PATH lists the attacker first.
        let genuine = write_program(&system, "systemctl", 0o755);
        assert_eq!(
            resolve_program(
                "systemctl",
                &[attacker.clone(), system.clone()],
                std::slice::from_ref(&system)
            )
            .unwrap(),
            genuine
        );
        assert!(resolve_program(
            "loginctl",
            std::slice::from_ref(&attacker),
            std::slice::from_ref(&system),
        )
        .is_err());
        let _ = fs::remove_dir_all(attacker);
        let _ = fs::remove_dir_all(system);
    }

    #[test]
    fn desktop_programs_are_still_found_through_path() {
        let user_bin = scratch_directory("user-bin");
        let terminal = write_program(&user_bin, "kitty", 0o755);
        let player = write_program(&user_bin, "playerctl", 0o755);
        assert_eq!(
            resolve_program("kitty", std::slice::from_ref(&user_bin), &[]).unwrap(),
            terminal
        );
        assert_eq!(
            resolve_program("playerctl", std::slice::from_ref(&user_bin), &[]).unwrap(),
            player
        );
        let _ = fs::remove_dir_all(user_bin);
    }

    #[test]
    fn relative_and_empty_path_entries_and_non_executables_are_ignored() {
        let relative = format!("zero-skills-relative-{}", std::process::id());
        fs::create_dir_all(&relative).unwrap();
        write_program(Path::new(&relative), "playerctl", 0o755);
        let error = resolve_program(
            "playerctl",
            &[PathBuf::from(&relative), PathBuf::new()],
            &[],
        );
        assert!(error.is_err(), "relative PATH entry was honoured");
        fs::remove_dir_all(&relative).unwrap();

        let directory = scratch_directory("not-executable");
        write_program(&directory, "wpctl", 0o644);
        assert!(resolve_program("wpctl", std::slice::from_ref(&directory), &[]).is_err());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn program_names_with_separators_or_empty_names_are_refused() {
        for name in ["", "../systemctl", "/usr/bin/systemctl", "a/b"] {
            assert!(
                resolve_program(name, &[PathBuf::from("/usr/bin")], &[]).is_err(),
                "{name:?}"
            );
        }
    }

    #[test]
    fn only_system_control_programs_are_pinned_to_system_directories() {
        assert!(is_trusted_system_program("systemctl"));
        assert!(is_trusted_system_program("loginctl"));
        for program in ["playerctl", "wpctl", "date", "konsole", "kitty", "pw-play"] {
            assert!(!is_trusted_system_program(program), "{program}");
        }
    }

    #[test]
    fn timeout_kills_descendants_in_the_command_process_group() {
        use std::os::unix::fs::PermissionsExt;
        let directory =
            std::env::temp_dir().join(format!("zero-skill-timeout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let pid_file = directory.join("child.pid");
        let script = directory.join("spawn-child.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nsleep 30 &\necho $! > '{}'\nwait\n",
                pid_file.display()
            ),
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&script).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&script, permissions).unwrap();
        let error = run_bounded(
            &script,
            "test-command",
            &[],
            ProcessLimits {
                timeout: Duration::from_secs(1),
                max_output_bytes: 1024,
            },
            &[],
        )
        .unwrap_err();
        assert!(error.message.contains("did not finish"));
        let child_pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = std::fs::read_to_string(format!("/proc/{child_pid}/stat"))
                .ok()
                .and_then(|stat| {
                    stat.rsplit_once(") ")
                        .map(|(_, rest)| rest.chars().next().unwrap_or('Z'))
                });
            let running = state.is_some_and(|state| state != 'Z');
            if !running || Instant::now() >= deadline {
                assert!(
                    !running,
                    "descendant process {child_pid} survived the timeout"
                );
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_dir_all(directory);
    }
}
