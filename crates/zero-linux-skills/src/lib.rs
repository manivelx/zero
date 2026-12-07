#![forbid(unsafe_code)]

//! Allowlisted Linux skill execution.
//!
//! Commands are fixed by typed Intent values. No recognized audio, model output
//! or caller-provided text is ever interpreted as a shell command.

use std::thread;
use std::time::Duration;

use zero_core::{AuthorizedIntent, Intent, SkillError, SkillExecutor};

pub trait ProcessRunner {
    fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError>;
    fn spawn(&mut self, program: &str, args: &[&str]) -> Result<(), SkillError>;
    fn program_exists(&self, program: &str) -> bool;
}

#[derive(Debug, Default)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .map_err(|error| SkillError {
                message: format!("failed to start {program}: {error}"),
            })?;
        if !output.status.success() {
            return Err(SkillError {
                message: format!(
                    "{program} exited with {}: {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    fn spawn(&mut self, program: &str, args: &[&str]) -> Result<(), SkillError> {
        std::process::Command::new(program)
            .args(args)
            .spawn()
            .map(|_| ())
            .map_err(|error| SkillError {
                message: format!("failed to launch {program}: {error}"),
            })
    }

    fn program_exists(&self, program: &str) -> bool {
        if program.contains('/') {
            return false;
        }
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .map(|directory| directory.join(program))
            .any(|path| {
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
            })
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
    let can_lock = runner.run(
        "loginctl",
        &["show-session", "self", "--property=CanLock", "--value"],
    )?;
    if !parse_systemd_boolean(&can_lock, "CanLock")? {
        return Err(SkillError {
            message: "current login session does not advertise screen-lock support".into(),
        });
    }

    runner.run("loginctl", &["lock-session"])?;
    for attempt in 0..5 {
        let locked = runner.run(
            "loginctl",
            &["show-session", "self", "--property=LockedHint", "--value"],
        )?;
        if parse_systemd_boolean(&locked, "LockedHint")? {
            return Ok(());
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(50));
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
            LinuxSkill::Shutdown => self.runner.run("systemctl", &["poweroff"]).map(|_| None),
            LinuxSkill::Restart => self.runner.run("systemctl", &["reboot"]).map(|_| None),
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
    }

    impl ProcessRunner for MockRunner {
        fn run(&mut self, program: &str, args: &[&str]) -> Result<String, SkillError> {
            self.calls.borrow_mut().push((
                program.to_owned(),
                args.iter().map(|arg| (*arg).to_owned()).collect(),
                false,
            ));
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
    fn lock_screen_requires_can_lock_and_verified_locked_hint() {
        let runner = MockRunner {
            lock_status: VecDeque::from([
                "yes".to_owned(),
                "no".to_owned(),
                "yes".to_owned(),
            ]),
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        execute_decision(router.route_class_id(ClassId(6)), &mut executor).unwrap();
        assert_eq!(
            calls.borrow().as_slice(),
            &[
                (
                    "loginctl".into(),
                    vec![
                        "show-session".into(),
                        "self".into(),
                        "--property=CanLock".into(),
                        "--value".into()
                    ],
                    false
                ),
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
    fn lock_screen_fails_closed_when_session_cannot_lock() {
        let runner = MockRunner {
            lock_status: VecDeque::from(["no".to_owned()]),
            ..MockRunner::default()
        };
        let calls = Rc::clone(&runner.calls);
        let mut executor = LinuxSkillExecutor::new(runner);
        let mut router = CommandRouter::default();
        assert!(execute_decision(router.route_class_id(ClassId(6)), &mut executor).is_err());
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(calls.borrow()[0].1[0], "show-session");
    }

    #[test]
    fn lock_screen_fails_if_locked_hint_never_becomes_true() {
        let runner = MockRunner {
            lock_status: VecDeque::from(["yes".to_owned()]),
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
            &[("systemctl".into(), vec!["poweroff".into()], false)]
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
            &[("systemctl".into(), vec!["reboot".into()], false)]
        );
    }
}
