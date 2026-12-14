#![forbid(unsafe_code)]

//! Platform-neutral typed intent and confirmation boundary.
//! Recognition output is never interpreted as shell text.

use std::time::{Duration, Instant};

use zero_npu_contract::ClassId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Unknown,
    ShowTime,
    MediaPlayPause,
    VolumeUp,
    VolumeDown,
    OpenTerminal,
    LockScreen,
    Shutdown,
    Restart,
}

impl Intent {
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecognizedIntent {
    pub class_id: ClassId,
    pub intent: Intent,
}

/// Resolve a bounded English transcript into one supported ZERO intent.
///
/// This parser is intended for a future local ASR frontend. It is deliberately
/// conservative: negation, meta-questions, conflicting intents, unsupported
/// phrases and non-ASCII text are rejected as Unknown. It never returns shell
/// text or parameters.
pub fn resolve_transcript(transcript: &str) -> Intent {
    let Some(normalized) = normalize_transcript(transcript) else {
        return Intent::Unknown;
    };
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.is_empty()
        || tokens.len() > 20
        || contains_any(
            &tokens,
            &["not", "dont", "never", "cancel", "without", "avoid", "no"],
        )
        || contains_any_phrase(
            &tokens,
            &[
                "should i",
                "should we",
                "can i",
                "may i",
                "how do i",
                "how to",
                "what if",
                "what happens if",
                "do you think",
                "i wonder",
                "tell me about",
                "maybe",
            ],
        )
    {
        return Intent::Unknown;
    }

    let mut candidates = Vec::new();
    {
        let mut add = |matched: bool, intent| {
            if matched && !candidates.contains(&intent) {
                candidates.push(intent);
            }
        };

        add(
            contains_any_phrase(
                &tokens,
                &[
                    "what time is it",
                    "what is the time",
                    "whats the time",
                    "tell me time",
                    "tell me the time",
                    "show time",
                    "show me the time",
                    "current time",
                    "time please",
                    "do you know what time it is",
                    "can you tell me the time",
                    "could you tell me the time",
                    "check the time for me now",
                    "read the clock",
                    "exact current time",
                    "how late is it now",
                    "need the current time",
                    "would like to see the time",
                    "display the clock time",
                    "show todays current time",
                    "time at the moment",
                    "what does the clock show",
                ],
            ),
            Intent::ShowTime,
        );
        add(
            contains_any_phrase(
                &tokens,
                &[
                    "toggle media",
                    "toggle playback",
                    "toggle music",
                    "play pause",
                    "play or pause",
                    "continue the media",
                    "pause the current song",
                    "pause the player",
                    "play the current music",
                    "pause my audio",
                    "play my audio",
                    "resume my music",
                    "start playback again",
                    "stop the current track",
                    "toggle the song playback",
                ],
            ),
            Intent::MediaPlayPause,
        );
        add(
            contains_any_phrase(
                &tokens,
                &[
                    "volume up",
                    "increase volume",
                    "turn up volume",
                    "turn volume up",
                    "turn up the volume",
                    "raise volume",
                    "make it louder",
                    "louder",
                    "bring the volume higher",
                    "increase speaker output",
                    "increase system volume",
                    "make the music louder",
                    "make the output sound louder",
                    "raise the sound slightly",
                    "set my audio louder",
                    "turn the speakers up",
                    "amplify the audio level",
                ],
            ),
            Intent::VolumeUp,
        );
        add(
            contains_any_phrase(
                &tokens,
                &[
                    "volume down",
                    "decrease volume",
                    "turn down volume",
                    "turn volume down",
                    "turn down the volume",
                    "lower volume",
                    "make it quieter",
                    "quieter",
                    "bring the volume lower",
                    "decrease system volume",
                    "lower the sound slightly",
                    "make my speakers quieter",
                    "make the output sound softer",
                    "reduce speaker output",
                    "reduce the audio level",
                    "set my audio quieter",
                    "turn the speakers down",
                ],
            ),
            Intent::VolumeDown,
        );
        add(
            contains_any_phrase(
                &tokens,
                &[
                    "open terminal",
                    "open the terminal",
                    "open my terminal",
                    "launch terminal",
                    "launch the terminal",
                    "start terminal",
                    "bring up my terminal",
                    "display the command line",
                    "want a shell window",
                    "launch a shell for me",
                    "open a command line session",
                    "open the system terminal",
                    "launch the console",
                    "show a terminal window",
                    "start the command console",
                    "start the console application",
                ],
            ),
            Intent::OpenTerminal,
        );
        add(
            contains_any_phrase(
                &tokens,
                &[
                    "lock screen",
                    "lock the screen",
                    "lock my screen",
                    "lock computer",
                    "lock my computer",
                    "lock session",
                    "lock my session",
                    "enable screen locking",
                    "lock the active desktop",
                    "lock the workstation screen",
                    "lock this machine",
                    "lock the display",
                    "protect my session by locking it",
                    "secure the current session",
                    "secure this computer",
                    "start the desktop lock",
                    "switch to the lock screen",
                ],
            ),
            Intent::LockScreen,
        );
        add(
            normalized == "shutdown"
                || normalized == "shut down"
                || normalized == "power off"
                || contains_any_phrase(
                    &tokens,
                    &[
                        "shut down computer",
                        "shut down the computer",
                        "power off computer",
                        "power off the computer",
                        "turn off computer",
                        "turn off the computer",
                        "end computer operation and power off",
                        "shut the pc down",
                        "want the computer switched off",
                        "shut down the system now",
                        "shut down this computer",
                        "shut this machine off",
                        "power down the workstation",
                        "power off my workstation",
                        "switch my pc off",
                        "turn off the system now",
                    ],
                ),
            Intent::Shutdown,
        );
        add(
            normalized == "restart"
                || normalized == "reboot"
                || contains_any_phrase(
                    &tokens,
                    &[
                        "restart computer",
                        "restart the computer",
                        "restart my computer",
                        "restart system",
                        "restart the system",
                        "reboot computer",
                        "reboot the computer",
                        "reboot system",
                        "reboot the system",
                        "need a system reboot",
                        "power cycle the computer",
                        "power cycle my computer",
                        "reboot my pc",
                        "restart this system",
                        "restart my machine",
                        "restart the workstation",
                        "start the computer again",
                    ],
                ),
            Intent::Restart,
        );
    }

    if candidates.len() == 1 {
        candidates[0]
    } else {
        Intent::Unknown
    }
}

fn normalize_transcript(input: &str) -> Option<String> {
    if input.len() > 256 {
        return None;
    }
    let mut normalized = String::with_capacity(input.len());
    for character in input.chars() {
        if character.is_ascii_alphanumeric() {
            normalized.push(character.to_ascii_lowercase());
        } else if character == '\'' || matches!(character, '’' | '‘') {
            continue;
        } else if character.is_ascii_whitespace()
            || character.is_ascii_punctuation()
            || matches!(character, '–' | '—' | '…')
        {
            if !normalized.ends_with(' ') {
                normalized.push(' ');
            }
        } else {
            return None;
        }
    }
    let normalized = normalized.trim();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.to_owned())
    }
}

fn contains_any(tokens: &[&str], candidates: &[&str]) -> bool {
    tokens.iter().any(|token| candidates.contains(token))
}

fn contains_any_phrase(tokens: &[&str], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let phrase_tokens: Vec<&str> = phrase.split_whitespace().collect();
        tokens
            .windows(phrase_tokens.len())
            .any(|window| window == phrase_tokens.as_slice())
    })
}

/// Initial development-fixture mapping only. It is not a trained model label
/// map; production IDs must be versioned with the trained model manifest.
pub fn resolve_class(class_id: ClassId) -> RecognizedIntent {
    let intent = match class_id.0 {
        0 => Intent::Unknown,
        1 => Intent::ShowTime,
        2 => Intent::MediaPlayPause,
        3 => Intent::VolumeUp,
        4 => Intent::VolumeDown,
        5 => Intent::OpenTerminal,
        6 => Intent::LockScreen,
        7 => Intent::Shutdown,
        8 => Intent::Restart,
        _ => Intent::Unknown,
    };
    RecognizedIntent { class_id, intent }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorizedIntent {
    intent: Intent,
}

impl AuthorizedIntent {
    pub const fn intent(self) -> Intent {
        self.intent
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDecision {
    Dispatch(AuthorizedIntent),
    NeedsConfirmation(Intent),
    RejectedUnknown,
    ConfirmationMismatch,
    ConfirmationExpired,
    NoPendingConfirmation,
    Cancelled,
}

/// Confirmation is tied to the exact pending intent. A mismatch clears the
/// pending action so a later unrelated utterance cannot authorize it.
#[derive(Debug, Default)]
pub struct ConfirmationGate {
    pending: Option<(Intent, Instant)>,
}

const CONFIRMATION_TIMEOUT: Duration = Duration::from_secs(15);

impl ConfirmationGate {
    pub fn request(&mut self, intent: Intent) -> DispatchDecision {
        if intent == Intent::Unknown {
            self.pending = None;
            return DispatchDecision::RejectedUnknown;
        }
        if intent.requires_confirmation() {
            self.pending = Some((intent, Instant::now()));
            return DispatchDecision::NeedsConfirmation(intent);
        }
        self.pending = None;
        DispatchDecision::Dispatch(AuthorizedIntent { intent })
    }

    pub fn confirm(&mut self, confirmed_intent: Intent) -> DispatchDecision {
        match self.pending.take() {
            Some((expected, requested_at))
                if requested_at.elapsed() <= CONFIRMATION_TIMEOUT
                    && expected == confirmed_intent =>
            {
                DispatchDecision::Dispatch(AuthorizedIntent { intent: expected })
            }
            Some((_, requested_at)) if requested_at.elapsed() > CONFIRMATION_TIMEOUT => {
                DispatchDecision::ConfirmationExpired
            }
            Some(_) => DispatchDecision::ConfirmationMismatch,
            None => DispatchDecision::NoPendingConfirmation,
        }
    }

    pub fn cancel(&mut self) -> DispatchDecision {
        self.pending = None;
        DispatchDecision::Cancelled
    }

    pub fn pending(&mut self) -> Option<Intent> {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, requested_at)| requested_at.elapsed() > CONFIRMATION_TIMEOUT)
        {
            self.pending = None;
        }
        self.pending.map(|(intent, _)| intent)
    }
}

/// Converts a final NPU class ID into a typed decision and applies the
/// confirmation gate before any platform skill is allowed to receive it.
#[derive(Debug, Default)]
pub struct CommandRouter {
    confirmation: ConfirmationGate,
}

impl CommandRouter {
    pub fn route_class_id(&mut self, class_id: ClassId) -> DispatchDecision {
        self.route_intent(resolve_class(class_id).intent)
    }

    /// Routes a typed intent from a future transcript/ASR frontend through
    /// the same confirmation gate used by the NPU class-ID path.
    pub fn route_transcript(&mut self, transcript: &str) -> DispatchDecision {
        let intent = resolve_transcript(transcript);
        if self.pending_intent().is_some() {
            self.confirm(intent)
        } else {
            self.route_intent(intent)
        }
    }

    pub fn route_intent(&mut self, intent: Intent) -> DispatchDecision {
        self.confirmation.request(intent)
    }

    pub fn confirm(&mut self, intent: Intent) -> DispatchDecision {
        self.confirmation.confirm(intent)
    }

    pub fn cancel(&mut self) -> DispatchDecision {
        self.confirmation.cancel()
    }

    /// Returns the unexpired intent awaiting a spoken, same-intent confirmation.
    pub fn pending_intent(&mut self) -> Option<Intent> {
        self.confirmation.pending()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionOutcome {
    Executed(Intent),
    AwaitingConfirmation(Intent),
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillError {
    pub message: String,
}

pub trait SkillExecutor {
    /// Receives an unforgeable intent token created only by ConfirmationGate.
    fn execute(&mut self, authorized: AuthorizedIntent) -> Result<(), SkillError>;
}

/// Platform adapters accept only authorized typed intents; arbitrary shell
/// strings and unconfirmed power actions never cross this boundary.
pub fn execute_decision<E: SkillExecutor>(
    decision: DispatchDecision,
    executor: &mut E,
) -> Result<ExecutionOutcome, SkillError> {
    match decision {
        DispatchDecision::Dispatch(authorized) => {
            let intent = authorized.intent();
            executor.execute(authorized)?;
            Ok(ExecutionOutcome::Executed(intent))
        }
        DispatchDecision::NeedsConfirmation(intent) => {
            Ok(ExecutionOutcome::AwaitingConfirmation(intent))
        }
        DispatchDecision::RejectedUnknown
        | DispatchDecision::ConfirmationMismatch
        | DispatchDecision::ConfirmationExpired
        | DispatchDecision::NoPendingConfirmation
        | DispatchDecision::Cancelled => Ok(ExecutionOutcome::Rejected),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RecordingExecutor {
        executed: Vec<Intent>,
    }

    impl SkillExecutor for RecordingExecutor {
        fn execute(&mut self, authorized: AuthorizedIntent) -> Result<(), SkillError> {
            self.executed.push(authorized.intent());
            Ok(())
        }
    }

    #[test]
    fn maps_only_bounded_class_ids_to_typed_intents() {
        assert_eq!(resolve_class(ClassId(1)).intent, Intent::ShowTime);
        assert_eq!(resolve_class(ClassId(5)).intent, Intent::OpenTerminal);
        assert_eq!(resolve_class(ClassId(65535)).intent, Intent::Unknown);
    }

    #[test]
    fn transcript_parser_resolves_supported_direct_commands() {
        assert_eq!(resolve_transcript("What's the time?"), Intent::ShowTime);
        assert_eq!(
            resolve_transcript("please turn up the volume"),
            Intent::VolumeUp
        );
        assert_eq!(resolve_transcript("make it quieter"), Intent::VolumeDown);
        assert_eq!(
            resolve_transcript("could you open the terminal"),
            Intent::OpenTerminal
        );
        assert_eq!(resolve_transcript("lock my screen"), Intent::LockScreen);
        assert_eq!(
            resolve_transcript("toggle playback"),
            Intent::MediaPlayPause
        );
        assert_eq!(
            resolve_transcript("shut down the computer"),
            Intent::Shutdown
        );
        assert_eq!(resolve_transcript("reboot"), Intent::Restart);
        assert_eq!(
            resolve_transcript("Please display the clock time"),
            Intent::ShowTime
        );
        assert_eq!(
            resolve_transcript("Pause the current song"),
            Intent::MediaPlayPause
        );
        assert_eq!(
            resolve_transcript("Make the output sound louder"),
            Intent::VolumeUp
        );
        assert_eq!(
            resolve_transcript("Reduce the audio level"),
            Intent::VolumeDown
        );
        assert_eq!(
            resolve_transcript("Display the command line"),
            Intent::OpenTerminal
        );
        assert_eq!(
            resolve_transcript("Secure the current session"),
            Intent::LockScreen
        );
        assert_eq!(
            resolve_transcript("Shut down this computer"),
            Intent::Shutdown
        );
        assert_eq!(
            resolve_transcript("Power cycle my computer"),
            Intent::Restart
        );
    }

    #[test]
    fn transcript_route_uses_the_existing_confirmation_gate() {
        let mut router = CommandRouter::default();
        assert_eq!(
            router.route_transcript("shut down the computer"),
            DispatchDecision::NeedsConfirmation(Intent::Shutdown)
        );
        assert_eq!(
            router.route_transcript("shutdown"),
            DispatchDecision::Dispatch(AuthorizedIntent {
                intent: Intent::Shutdown,
            })
        );
    }

    #[test]
    fn transcript_route_cancels_when_confirmation_does_not_match() {
        let mut router = CommandRouter::default();
        assert_eq!(
            router.route_transcript("shutdown"),
            DispatchDecision::NeedsConfirmation(Intent::Shutdown)
        );
        assert_eq!(
            router.route_transcript("restart"),
            DispatchDecision::ConfirmationMismatch
        );
        assert_eq!(router.pending_intent(), None);
    }

    #[test]
    fn transcript_route_rejects_negated_destructive_commands() {
        let mut router = CommandRouter::default();
        assert_eq!(
            router.route_transcript("do not restart"),
            DispatchDecision::RejectedUnknown
        );
        assert_eq!(router.pending_intent(), None);
    }

    #[test]
    fn transcript_parser_rejects_negation_and_meta_questions() {
        assert_eq!(resolve_transcript("do not restart"), Intent::Unknown);
        assert_eq!(resolve_transcript("don't shut down"), Intent::Unknown);
        assert_eq!(
            resolve_transcript("should I lock my screen"),
            Intent::Unknown
        );
        assert_eq!(
            resolve_transcript("what happens if I restart"),
            Intent::Unknown
        );
        assert_eq!(resolve_transcript("tell me about restart"), Intent::Unknown);
    }

    #[test]
    fn transcript_parser_rejects_conflicting_or_unrecognized_phrases() {
        assert_eq!(
            resolve_transcript("increase volume and open terminal"),
            Intent::Unknown
        );
        assert_eq!(resolve_transcript("play music"), Intent::Unknown);
        assert_eq!(resolve_transcript(""), Intent::Unknown);
        assert_eq!(resolve_transcript("தமிழ்"), Intent::Unknown);
        assert_eq!(resolve_transcript(&"restart ".repeat(40)), Intent::Unknown);
    }

    #[test]
    fn preserves_original_class_id_for_audit() {
        let resolved = resolve_class(ClassId(42));
        assert_eq!(resolved.class_id, ClassId(42));
        assert_eq!(resolved.intent, Intent::Unknown);
    }

    #[test]
    fn destructive_intents_require_exact_confirmation() {
        let mut gate = ConfirmationGate::default();
        assert_eq!(
            gate.request(Intent::Shutdown),
            DispatchDecision::NeedsConfirmation(Intent::Shutdown)
        );
        assert_eq!(
            gate.confirm(Intent::Restart),
            DispatchDecision::ConfirmationMismatch
        );
        assert_eq!(gate.pending(), None);
        assert_eq!(
            gate.confirm(Intent::Shutdown),
            DispatchDecision::NoPendingConfirmation
        );
    }

    #[test]
    fn exact_confirmation_dispatches_only_the_pending_action() {
        let mut gate = ConfirmationGate::default();
        assert_eq!(
            gate.request(Intent::Restart),
            DispatchDecision::NeedsConfirmation(Intent::Restart)
        );
        assert_eq!(
            gate.confirm(Intent::Restart),
            DispatchDecision::Dispatch(AuthorizedIntent {
                intent: Intent::Restart,
            })
        );
    }

    #[test]
    fn expired_confirmation_cannot_authorize_a_destructive_action() {
        let mut gate = ConfirmationGate {
            pending: Some((
                Intent::Shutdown,
                Instant::now() - CONFIRMATION_TIMEOUT - Duration::from_secs(1),
            )),
        };
        assert_eq!(
            gate.confirm(Intent::Shutdown),
            DispatchDecision::ConfirmationExpired
        );
        assert_eq!(gate.pending(), None);
    }

    #[test]
    fn skill_executor_receives_only_authorized_typed_intents() {
        let mut router = CommandRouter::default();
        let mut executor = RecordingExecutor {
            executed: Vec::new(),
        };
        let pending = router.route_class_id(ClassId(7));
        assert_eq!(
            execute_decision(pending, &mut executor).unwrap(),
            ExecutionOutcome::AwaitingConfirmation(Intent::Shutdown)
        );
        assert!(executor.executed.is_empty());

        let authorized = router.confirm(Intent::Shutdown);
        assert_eq!(
            execute_decision(authorized, &mut executor).unwrap(),
            ExecutionOutcome::Executed(Intent::Shutdown)
        );
        assert_eq!(executor.executed, vec![Intent::Shutdown]);
    }

    #[test]
    fn router_routes_npu_class_through_confirmation_gate() {
        let mut router = CommandRouter::default();
        assert_eq!(
            router.route_class_id(ClassId(7)),
            DispatchDecision::NeedsConfirmation(Intent::Shutdown)
        );
        assert_eq!(
            router.confirm(Intent::Shutdown),
            DispatchDecision::Dispatch(AuthorizedIntent {
                intent: Intent::Shutdown,
            })
        );
    }

    #[test]
    fn router_rejects_unknown_and_can_cancel_pending_power_action() {
        let mut router = CommandRouter::default();
        assert_eq!(
            router.route_class_id(ClassId(65535)),
            DispatchDecision::RejectedUnknown
        );
        assert_eq!(
            router.route_class_id(ClassId(8)),
            DispatchDecision::NeedsConfirmation(Intent::Restart)
        );
        assert_eq!(router.cancel(), DispatchDecision::Cancelled);
    }

    #[test]
    fn unknown_and_cancelled_actions_never_dispatch() {
        let mut gate = ConfirmationGate::default();
        assert_eq!(
            gate.request(Intent::Unknown),
            DispatchDecision::RejectedUnknown
        );
        assert_eq!(
            gate.request(Intent::Shutdown),
            DispatchDecision::NeedsConfirmation(Intent::Shutdown)
        );
        assert_eq!(gate.cancel(), DispatchDecision::Cancelled);
        assert_eq!(gate.pending(), None);
    }
}
