#![forbid(unsafe_code)]

pub mod acceptance;
pub mod audio;
pub mod evaluation;
pub mod integrity;
pub mod logreg;
pub mod stats;

#[cfg(all(feature = "native-api", target_os = "linux"))]
pub mod npu_ipc;

pub mod execution_mode {
    use crate::acceptance::{verify_live_evidence, EvidencePaths, VerifiedEvidence};

    /// Safe default for direct binary invocation.
    pub const fn default_dry_run() -> bool {
        true
    }

    /// Decides whether this process may execute live OS actions.
    ///
    /// Dry-run needs no evidence. Live mode requires the acceptance evidence
    /// itself, which this process verifies and re-derives
    /// ([`crate::acceptance::verify_live_evidence`]). There is deliberately no
    /// boolean, environment variable or flag that can stand in for that
    /// verification.
    pub fn authorize_execution(
        dry_run: bool,
        evidence: Option<EvidencePaths<'_>>,
    ) -> Result<Option<VerifiedEvidence>, String> {
        if dry_run {
            return Ok(None);
        }
        let paths = evidence.ok_or_else(|| {
            "live mode requires --evaluation-result so the executable can verify the acceptance evidence itself"
                .to_owned()
        })?;
        verify_live_evidence(&paths)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    /// Parses an explicit assistant execution-mode flag.
    ///
    /// The assistant itself defaults to dry-run; this helper only accepts a
    /// single explicit mode selection.
    pub fn parse_flag(flag: &str, selected: &mut bool) -> Result<bool, String> {
        if *selected {
            return Err(
                "--dry-run and --live are mutually exclusive and may appear only once".into(),
            );
        }
        *selected = true;
        match flag {
            "--dry-run" => Ok(true),
            "--live" => Ok(false),
            _ => Err(format!("unknown execution mode: {flag}")),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::parse_flag;

        #[test]
        fn default_execution_mode_never_runs_live_actions() {
            assert!(super::default_dry_run());
        }

        #[test]
        fn dry_run_needs_no_evidence() {
            assert_eq!(super::authorize_execution(true, None), Ok(None));
            let bogus = super::EvidencePaths {
                vmfb: std::path::Path::new("/nonexistent/a"),
                normalization: std::path::Path::new("/nonexistent/b"),
                evaluation_result: std::path::Path::new("/nonexistent/c"),
            };
            assert_eq!(super::authorize_execution(true, Some(bogus)), Ok(None));
        }

        #[test]
        fn live_mode_without_evidence_is_refused() {
            let error = super::authorize_execution(false, None).unwrap_err();
            assert!(error.contains("--evaluation-result"), "{error}");
        }

        #[test]
        fn live_mode_with_unverifiable_evidence_is_refused() {
            let bogus = super::EvidencePaths {
                vmfb: std::path::Path::new("/nonexistent/a"),
                normalization: std::path::Path::new("/nonexistent/b"),
                evaluation_result: std::path::Path::new("/nonexistent/c"),
            };
            let error = super::authorize_execution(false, Some(bogus)).unwrap_err();
            assert!(error.contains("live evidence rejected"), "{error}");
        }

        #[test]
        fn an_environment_variable_cannot_stand_in_for_evidence() {
            std::env::set_var("ZERO_LIVE_GATE_VERIFIED", "1");
            let refused = super::authorize_execution(false, None);
            std::env::remove_var("ZERO_LIVE_GATE_VERIFIED");
            assert!(refused.is_err());
        }

        #[test]
        fn nothing_in_the_assistant_or_launcher_still_trusts_the_old_environment_gate() {
            let assistant = include_str!("bin/zero-assistant.rs");
            assert!(!assistant.contains("ZERO_LIVE_GATE_VERIFIED"));
            assert!(!assistant.contains("validate_live_gate"));
            let launcher = include_str!("../../../scripts/model/run-zero-assistant.sh");
            assert!(!launcher.contains("export ZERO_LIVE_GATE_VERIFIED"));
        }

        #[test]
        fn dry_run_is_explicit_and_safe() {
            let mut selected = false;
            assert!(parse_flag("--dry-run", &mut selected).unwrap());
            assert!(selected);
        }

        #[test]
        fn live_mode_requires_an_explicit_flag() {
            let mut selected = false;
            assert!(!parse_flag("--live", &mut selected).unwrap());
            assert!(selected);
        }

        #[test]
        fn duplicate_mode_selection_is_rejected() {
            let mut selected = false;
            assert!(parse_flag("--dry-run", &mut selected).unwrap());
            assert!(parse_flag("--live", &mut selected).is_err());
        }
    }
}
