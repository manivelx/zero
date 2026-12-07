#![forbid(unsafe_code)]

pub mod audio;
pub mod integrity;

#[cfg(all(feature = "native-api", target_os = "linux"))]
pub mod npu_ipc;

pub mod execution_mode {
    /// Safe default for direct binary invocation.
    pub const fn default_dry_run() -> bool {
        true
    }

    /// Prevents the assistant binary from entering live mode unless its
    /// verified launcher has explicitly authorized the current process.
    pub fn validate_live_gate(dry_run: bool, gate_verified: bool) -> Result<(), &'static str> {
        if dry_run || gate_verified {
            Ok(())
        } else {
            Err("live mode requires the verified ZERO acceptance launcher")
        }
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
        fn live_mode_requires_the_verified_launcher_gate() {
            assert!(super::validate_live_gate(true, false).is_ok());
            assert!(super::validate_live_gate(false, false).is_err());
            assert!(super::validate_live_gate(false, true).is_ok());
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
