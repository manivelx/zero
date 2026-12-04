#![forbid(unsafe_code)]

//! Platform-neutral typed intent boundary. Recognition output is never shell text.

use zero_npu_contract::ClassId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Unknown,
    ShowTime,
    MediaPlayPause,
    VolumeUp,
    VolumeDown,
    OpenTerminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecognizedIntent {
    pub class_id: ClassId,
    pub intent: Intent,
    pub requires_confirmation: bool,
}

/// Initial stable class map for the synthetic model fixture.
/// It is not a trained model label map; production IDs must be versioned with
/// the trained model manifest before any real command can be enabled.
pub fn resolve_class(class_id: ClassId) -> RecognizedIntent {
    let intent = match class_id.0 {
        0 => Intent::Unknown,
        1 => Intent::ShowTime,
        2 => Intent::MediaPlayPause,
        3 => Intent::VolumeUp,
        4 => Intent::VolumeDown,
        5 => Intent::OpenTerminal,
        _ => Intent::Unknown,
    };
    RecognizedIntent {
        class_id,
        intent,
        // All current intents are non-destructive. Any future destructive or
        // privileged intent must be added with explicit confirmation policy.
        requires_confirmation: false,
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
}
