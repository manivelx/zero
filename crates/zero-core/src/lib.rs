#![forbid(unsafe_code)]

//! Platform-neutral typed intent and confirmation boundary.
//! Recognition output is never interpreted as shell text.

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
pub enum DispatchDecision {
    Dispatch(Intent),
    NeedsConfirmation(Intent),
    RejectedUnknown,
    ConfirmationMismatch,
    NoPendingConfirmation,
    Cancelled,
}

/// Confirmation is tied to the exact pending intent. A mismatch clears the
/// pending action so a later unrelated utterance cannot authorize it.
#[derive(Debug, Default)]
pub struct ConfirmationGate {
    pending: Option<Intent>,
}

impl ConfirmationGate {
    pub fn request(&mut self, intent: Intent) -> DispatchDecision {
        if intent == Intent::Unknown {
            self.pending = None;
            return DispatchDecision::RejectedUnknown;
        }
        if intent.requires_confirmation() {
            self.pending = Some(intent);
            return DispatchDecision::NeedsConfirmation(intent);
        }
        self.pending = None;
        DispatchDecision::Dispatch(intent)
    }

    pub fn confirm(&mut self, confirmed_intent: Intent) -> DispatchDecision {
        match self.pending.take() {
            Some(expected) if expected == confirmed_intent => DispatchDecision::Dispatch(expected),
            Some(_) => DispatchDecision::ConfirmationMismatch,
            None => DispatchDecision::NoPendingConfirmation,
        }
    }

    pub fn cancel(&mut self) -> DispatchDecision {
        self.pending = None;
        DispatchDecision::Cancelled
    }

    pub fn pending(&self) -> Option<Intent> {
        self.pending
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
        self.confirmation.request(resolve_class(class_id).intent)
    }

    pub fn confirm(&mut self, intent: Intent) -> DispatchDecision {
        self.confirmation.confirm(intent)
    }

    pub fn cancel(&mut self) -> DispatchDecision {
        self.confirmation.cancel()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_only_bounded_class_ids_to_typed_intents() {
        assert_eq!(resolve_class(ClassId(1)).intent, Intent::ShowTime);
        assert_eq!(resolve_class(ClassId(5)).intent, Intent::OpenTerminal);
        assert_eq!(resolve_class(ClassId(65535)).intent, Intent::Unknown);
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
            DispatchDecision::Dispatch(Intent::Restart)
        );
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
            DispatchDecision::Dispatch(Intent::Shutdown)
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
