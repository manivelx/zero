#![forbid(unsafe_code)]

//! Stable, fail-closed contract between ZERO Core and the native IREE adapter.
//!
//! This crate deliberately contains no FFI and does not pretend to be a working
//! IREE adapter. The adapter must be implemented against the exact installed
//! IREE headers/libraries and prove dispatch on Phoenix before it is accepted.

use std::error::Error;
use std::fmt;

use zero_npu_contract::{ClassId, PHOENIX_ACCEL_NODE};

pub const PHOENIX_TARGET: &str = "npu1_4col";
pub const IREE_DRIVER: &str = "amdxdna";
pub const PHOENIX_ROWS: u8 = 4;
pub const PHOENIX_COLUMNS: u8 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeConfig {
    pub driver: String,
    pub target: String,
    pub device_path: String,
    pub core_rows: u8,
    pub core_columns: u8,
    /// Kept explicit so a future adapter cannot quietly enable another HAL.
    pub allow_fallback: bool,
}

impl RuntimeConfig {
    pub fn phoenix() -> Self {
        Self {
            driver: IREE_DRIVER.to_string(),
            target: PHOENIX_TARGET.to_string(),
            device_path: PHOENIX_ACCEL_NODE.to_string(),
            core_rows: PHOENIX_ROWS,
            core_columns: PHOENIX_COLUMNS,
            allow_fallback: false,
        }
    }

    pub fn validate(&self) -> Result<(), RuntimeConfigError> {
        if self.driver != IREE_DRIVER {
            return Err(RuntimeConfigError::WrongDriver(self.driver.clone()));
        }
        if self.target != PHOENIX_TARGET {
            return Err(RuntimeConfigError::WrongTarget(self.target.clone()));
        }
        if self.device_path != PHOENIX_ACCEL_NODE {
            return Err(RuntimeConfigError::WrongDevicePath(
                self.device_path.clone(),
            ));
        }
        if self.core_rows != PHOENIX_ROWS || self.core_columns != PHOENIX_COLUMNS {
            return Err(RuntimeConfigError::WrongGeometry {
                rows: self.core_rows,
                columns: self.core_columns,
            });
        }
        if self.allow_fallback {
            return Err(RuntimeConfigError::FallbackForbidden);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeConfigError {
    WrongDriver(String),
    WrongTarget(String),
    WrongDevicePath(String),
    WrongGeometry { rows: u8, columns: u8 },
    FallbackForbidden,
}

impl fmt::Display for RuntimeConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongDriver(value) => {
                write!(f, "only {IREE_DRIVER} is permitted, got {value}")
            }
            Self::WrongTarget(value) => {
                write!(f, "only {PHOENIX_TARGET} is permitted, got {value}")
            }
            Self::WrongDevicePath(value) => write!(f, "unexpected NPU device path: {value}"),
            Self::WrongGeometry { rows, columns } => {
                write!(f, "Phoenix geometry must be 4x4, got {rows}x{columns}")
            }
            Self::FallbackForbidden => {
                write!(f, "CPU/GPU/software inference fallback is forbidden")
            }
        }
    }
}

impl Error for RuntimeConfigError {}

/// Output contract: host receives only a final class ID, never logits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelOutput {
    NpuSelectedClassId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelContract {
    pub target: String,
    pub entry_point: String,
    pub input_feature_count: u32,
    pub class_count: u16,
    pub output: ModelOutput,
    pub learned_ops_on_npu: bool,
    pub confidence_and_rejection_on_npu: bool,
    pub argmax_on_npu: bool,
}

impl ModelContract {
    pub fn validate(&self) -> Result<(), ModelContractError> {
        if self.target != PHOENIX_TARGET {
            return Err(ModelContractError::WrongTarget(self.target.clone()));
        }
        if self.entry_point.trim().is_empty() {
            return Err(ModelContractError::MissingEntryPoint);
        }
        if self.input_feature_count == 0 || self.class_count < 2 {
            return Err(ModelContractError::InvalidDimensions);
        }
        if self.output != ModelOutput::NpuSelectedClassId {
            return Err(ModelContractError::HostSelectionForbidden);
        }
        if !self.learned_ops_on_npu
            || !self.confidence_and_rejection_on_npu
            || !self.argmax_on_npu
        {
            return Err(ModelContractError::LearnedOperationOutsideNpu);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelContractError {
    WrongTarget(String),
    MissingEntryPoint,
    InvalidDimensions,
    HostSelectionForbidden,
    LearnedOperationOutsideNpu,
}

impl fmt::Display for ModelContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongTarget(value) => {
                write!(f, "model target must be {PHOENIX_TARGET}, got {value}")
            }
            Self::MissingEntryPoint => write!(f, "model entry point is empty"),
            Self::InvalidDimensions => write!(f, "model dimensions/class count are invalid"),
            Self::HostSelectionForbidden => write!(f, "model must return an NPU-selected class ID"),
            Self::LearnedOperationOutsideNpu => write!(
                f,
                "all learned, confidence, rejection and argmax operations must execute on the NPU"
            ),
        }
    }
}

impl Error for ModelContractError {}

/// Implemented only by the concrete IREE C-API adapter after its ABI is pinned.
pub trait IreeNpuRuntime {
    fn load_vmfb(&mut self, path: &str, contract: &ModelContract) -> Result<(), RuntimeError>;
    fn infer_class_id(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub stage: &'static str,
    pub detail: String,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.stage, self.detail)
    }
}

impl Error for RuntimeError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> ModelContract {
        ModelContract {
            target: PHOENIX_TARGET.into(),
            entry_point: "zero_command_classifier".into(),
            input_feature_count: 40 * 96,
            class_count: 12,
            output: ModelOutput::NpuSelectedClassId,
            learned_ops_on_npu: true,
            confidence_and_rejection_on_npu: true,
            argmax_on_npu: true,
        }
    }

    #[test]
    fn accepts_only_explicit_phoenix_runtime() {
        assert!(RuntimeConfig::phoenix().validate().is_ok());
        let mut config = RuntimeConfig::phoenix();
        config.driver = "local-task".into();
        assert_eq!(
            config.validate(),
            Err(RuntimeConfigError::WrongDriver("local-task".into()))
        );
    }

    #[test]
    fn rejects_fallback_and_wrong_geometry() {
        let mut config = RuntimeConfig::phoenix();
        config.allow_fallback = true;
        assert_eq!(
            config.validate(),
            Err(RuntimeConfigError::FallbackForbidden)
        );
        let mut config = RuntimeConfig::phoenix();
        config.core_columns = 5;
        assert!(matches!(
            config.validate(),
            Err(RuntimeConfigError::WrongGeometry { .. })
        ));
    }

    #[test]
    fn accepts_complete_npu_side_model_contract() {
        assert!(model().validate().is_ok());
    }

    #[test]
    fn rejects_host_side_classification_or_postprocessing() {
        let mut spec = model();
        spec.argmax_on_npu = false;
        assert_eq!(
            spec.validate(),
            Err(ModelContractError::LearnedOperationOutsideNpu)
        );
    }
}
