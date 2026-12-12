#![forbid(unsafe_code)]

//! Stable, fail-closed contract between ZERO Core and the native IREE adapter.
//!
//! This crate deliberately contains no FFI. The concrete native adapter lives
//! in zero-iree-runtime behind opt-in features and must continue to be validated
//! against the pinned IREE headers, installed runtime and Phoenix hardware.

use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

use zero_npu_contract::{
    BackendError, ClassId, DeviceIdentity, NpuModelRunner, PHOENIX_ACCEL_NODE,
};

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
    pub normalization_on_npu: bool,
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
        if !self.entry_point.contains('.')
            || self.entry_point.starts_with('.')
            || self.entry_point.ends_with('.')
        {
            return Err(ModelContractError::UnqualifiedEntryPoint);
        }
        if self.input_feature_count == 0 || self.class_count < 2 {
            return Err(ModelContractError::InvalidDimensions);
        }
        if self.output != ModelOutput::NpuSelectedClassId {
            return Err(ModelContractError::HostSelectionForbidden);
        }
        if !self.learned_ops_on_npu
            || !self.normalization_on_npu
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
    UnqualifiedEntryPoint,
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
            Self::UnqualifiedEntryPoint => write!(
                f,
                "model entry point must be fully qualified as module.function"
            ),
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

/// Training-derived per-feature normalization sidecar. Production inference
/// embeds these constants in the NPU graph; this type validates the artifact
/// and provides a CPU reference for parity tests only.
/// Current normalization artifact magic. v2 embeds the feature-contract id.
pub const NORMALIZATION_MAGIC: &[u8; 8] = b"ZERONRM2";
/// Retired v1 magic (no contract id; produced under the v1 feature extractor).
pub const NORMALIZATION_LEGACY_MAGIC: &[u8; 8] = b"ZERONRM1";

#[derive(Debug, Clone, PartialEq)]
pub struct FeatureNormalization {
    mean: Vec<f32>,
    inverse_std: Vec<f32>,
}

impl FeatureNormalization {
    pub fn load(path: &Path, expected_count: usize) -> Result<Self, BackendError> {
        let bytes = fs::read(path).map_err(|error| BackendError {
            code: "MODEL_NORMALIZATION_READ".into(),
            message: format!("cannot read normalization artifact: {error}"),
        })?;
        let format_error = |message: &str| BackendError {
            code: "MODEL_NORMALIZATION_FORMAT".into(),
            message: message.into(),
        };
        if bytes.len() >= 8 && &bytes[..8] == NORMALIZATION_LEGACY_MAGIC {
            return Err(BackendError {
                code: "MODEL_ARTIFACT_LEGACY_FEATURE_CONTRACT".into(),
                message: format!(
                    "normalization artifact is a retired v1 artifact (feature contract {}); it is incompatible with {} and must be retrained",
                    zero_audio_features::LEGACY_FEATURE_CONTRACT_VERSIONS.join(", "),
                    zero_audio_features::FEATURE_CONTRACT_VERSION
                ),
            });
        }
        if bytes.len() < 12 || &bytes[..8] != NORMALIZATION_MAGIC {
            return Err(format_error("normalization artifact has an invalid header"));
        }
        let contract_length = u32::from_le_bytes(
            bytes[8..12]
                .try_into()
                .map_err(|_| format_error("invalid feature-contract length"))?,
        ) as usize;
        if contract_length == 0 || contract_length > 256 {
            return Err(format_error(
                "feature-contract identifier has an invalid length",
            ));
        }
        let contract_end = 12usize
            .checked_add(contract_length)
            .ok_or_else(|| format_error("normalization artifact size overflows"))?;
        if bytes.len() < contract_end + 4 {
            return Err(format_error("normalization artifact is truncated"));
        }
        let declared_contract = std::str::from_utf8(&bytes[12..contract_end])
            .map_err(|_| format_error("feature-contract identifier is not UTF-8"))?;
        zero_audio_features::check_feature_contract(declared_contract).map_err(|error| {
            let code = match error {
                zero_audio_features::FeatureContractError::Legacy(_) => {
                    "MODEL_ARTIFACT_LEGACY_FEATURE_CONTRACT"
                }
                zero_audio_features::FeatureContractError::Mismatch { .. } => {
                    "MODEL_FEATURE_CONTRACT_MISMATCH"
                }
            };
            BackendError {
                code: code.into(),
                message: format!("normalization artifact rejected: {error}"),
            }
        })?;
        let count = u32::from_le_bytes(
            bytes[contract_end..contract_end + 4]
                .try_into()
                .map_err(|_| format_error("normalization artifact has an invalid feature count"))?,
        ) as usize;
        let data_start = contract_end + 4;
        let expected_length = data_start
            .checked_add(
                count
                    .checked_mul(8)
                    .ok_or_else(|| format_error("normalization artifact size overflows"))?,
            )
            .ok_or_else(|| format_error("normalization artifact size overflows"))?;
        if count != expected_count || bytes.len() != expected_length {
            return Err(BackendError {
                code: "MODEL_NORMALIZATION_SHAPE".into(),
                message: format!(
                    "expected {expected_count} features and {expected_length} bytes, found {count} features and {} bytes",
                    bytes.len()
                ),
            });
        }
        let mut mean = Vec::with_capacity(count);
        let mut inverse_std = Vec::with_capacity(count);
        let mut cursor = data_start;
        for _ in 0..count {
            mean.push(f32::from_le_bytes(
                bytes[cursor..cursor + 4]
                    .try_into()
                    .map_err(|_| BackendError {
                        code: "MODEL_NORMALIZATION_FORMAT".into(),
                        message: "invalid mean vector encoding".into(),
                    })?,
            ));
            cursor += 4;
        }
        for _ in 0..count {
            inverse_std.push(f32::from_le_bytes(
                bytes[cursor..cursor + 4]
                    .try_into()
                    .map_err(|_| BackendError {
                        code: "MODEL_NORMALIZATION_FORMAT".into(),
                        message: "invalid inverse-standard-deviation encoding".into(),
                    })?,
            ));
            cursor += 4;
        }
        if mean.iter().any(|value| !value.is_finite())
            || inverse_std
                .iter()
                .any(|value| !value.is_finite() || *value <= 0.0)
        {
            return Err(BackendError {
                code: "MODEL_NORMALIZATION_VALUES".into(),
                message: "normalization vectors contain non-finite or non-positive values".into(),
            });
        }
        Ok(Self { mean, inverse_std })
    }

    pub fn normalize(&self, input: &[f32]) -> Result<Vec<f32>, BackendError> {
        if input.len() != self.mean.len() {
            return Err(BackendError {
                code: "INPUT_SHAPE".into(),
                message: format!(
                    "normalization expects {} features, received {}",
                    self.mean.len(),
                    input.len()
                ),
            });
        }
        if input.iter().any(|value| !value.is_finite()) {
            return Err(BackendError {
                code: "INPUT_NON_FINITE".into(),
                message: "model input contains NaN or infinity".into(),
            });
        }
        let normalized: Vec<f32> = input
            .iter()
            .zip(self.mean.iter().zip(self.inverse_std.iter()))
            .map(|(value, (mean, inverse_std))| (value - mean) * inverse_std)
            .collect();
        if normalized.iter().any(|value| !value.is_finite()) {
            return Err(BackendError {
                code: "INPUT_NORMALIZATION".into(),
                message: "normalization produced a non-finite model input".into(),
            });
        }
        Ok(normalized)
    }
}

/// Implemented by the concrete IREE C-API adapter after its ABI is pinned.
pub trait IreeNpuRuntime {
    /// Initialize only the explicitly requested Phoenix device and return its
    /// identity as observed by the native runtime.
    fn initialize(&mut self, config: &RuntimeConfig) -> Result<DeviceIdentity, RuntimeError>;
    fn load_vmfb(&mut self, path: &str, contract: &ModelContract) -> Result<(), RuntimeError>;
    fn infer_class_id(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError>;
}

/// Bridges the concrete IREE runtime into ZERO's single-provider inference
/// contract. It performs no retries and exposes no logits to ZERO Core.
pub struct PhoenixIreeBackend<R: IreeNpuRuntime> {
    runtime: R,
    identity: DeviceIdentity,
    input_feature_count: usize,
    class_count: u16,
}

impl<R: IreeNpuRuntime> PhoenixIreeBackend<R> {
    pub fn initialize_with_normalization(
        runtime: R,
        model_path: &str,
        contract: &ModelContract,
        normalization_path: &Path,
    ) -> Result<Self, BackendError> {
        // Validate the retained sidecar for release integrity/parity tooling. The
        // deployed graph embeds normalization and receives raw deterministic DSP
        // features, so no learned preprocessing runs on the host.
        let _normalization =
            FeatureNormalization::load(normalization_path, contract.input_feature_count as usize)?;
        Self::initialize(runtime, model_path, contract)
    }

    pub fn initialize(
        mut runtime: R,
        model_path: &str,
        contract: &ModelContract,
    ) -> Result<Self, BackendError> {
        if model_path.trim().is_empty() {
            return Err(BackendError {
                code: "MODEL_PATH".into(),
                message: "model VMFB path must not be empty".into(),
            });
        }
        let config = RuntimeConfig::phoenix();
        config.validate().map_err(|error| BackendError {
            code: "RUNTIME_POLICY".into(),
            message: error.to_string(),
        })?;
        contract.validate().map_err(|error| BackendError {
            code: "MODEL_POLICY".into(),
            message: error.to_string(),
        })?;
        let identity = runtime.initialize(&config).map_err(|error| BackendError {
            code: error.stage.into(),
            message: error.detail,
        })?;
        identity
            .validate_phoenix_xdna1()
            .map_err(|error| BackendError {
                code: "DEVICE_IDENTITY".into(),
                message: error.to_string(),
            })?;
        runtime
            .load_vmfb(model_path, contract)
            .map_err(|error| BackendError {
                code: error.stage.into(),
                message: error.detail,
            })?;
        Ok(Self {
            runtime,
            identity,
            input_feature_count: contract.input_feature_count as usize,
            class_count: contract.class_count,
        })
    }
}

impl<R: IreeNpuRuntime> NpuModelRunner for PhoenixIreeBackend<R> {
    fn identity(&self) -> Result<DeviceIdentity, BackendError> {
        Ok(self.identity.clone())
    }

    fn run_model(&mut self, input: &[f32]) -> Result<ClassId, BackendError> {
        if input.len() != self.input_feature_count {
            return Err(BackendError {
                code: "INPUT_SHAPE".into(),
                message: format!(
                    "expected {} input features, received {}",
                    self.input_feature_count,
                    input.len()
                ),
            });
        }
        if input.iter().any(|value| !value.is_finite()) {
            return Err(BackendError {
                code: "INPUT_NON_FINITE".into(),
                message: "model input contains NaN or infinity".into(),
            });
        }
        let class_id = self
            .runtime
            .infer_class_id(input)
            .map_err(|error| BackendError {
                code: error.stage.into(),
                message: error.detail,
            })?;
        if class_id.0 >= self.class_count {
            return Err(BackendError {
                code: "INVALID_CLASS_ID".into(),
                message: format!(
                    "NPU returned class ID {} outside model class count {}",
                    class_id.0, self.class_count
                ),
            });
        }
        Ok(class_id)
    }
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
            entry_point: "module.zero_command_classifier".into(),
            input_feature_count: 2,
            class_count: 9,
            output: ModelOutput::NpuSelectedClassId,
            learned_ops_on_npu: true,
            normalization_on_npu: true,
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
    fn rejects_unqualified_iree_entry_point() {
        let mut spec = model();
        spec.entry_point = "zero_command_classifier".into();
        assert_eq!(
            spec.validate(),
            Err(ModelContractError::UnqualifiedEntryPoint)
        );
    }

    #[test]
    fn rejects_host_side_feature_normalization() {
        let mut spec = model();
        spec.normalization_on_npu = false;
        assert_eq!(
            spec.validate(),
            Err(ModelContractError::LearnedOperationOutsideNpu)
        );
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

#[cfg(test)]
mod adapter_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use zero_npu_contract::NpuOnlyEngine;

    struct FakeRuntime {
        identity: DeviceIdentity,
        loads: Rc<Cell<usize>>,
        inferences: Rc<Cell<usize>>,
        result_class_id: ClassId,
    }

    impl IreeNpuRuntime for FakeRuntime {
        fn initialize(&mut self, config: &RuntimeConfig) -> Result<DeviceIdentity, RuntimeError> {
            config.validate().map_err(|error| RuntimeError {
                stage: "CONFIG",
                detail: error.to_string(),
            })?;
            Ok(self.identity.clone())
        }

        fn load_vmfb(&mut self, _path: &str, contract: &ModelContract) -> Result<(), RuntimeError> {
            contract.validate().map_err(|error| RuntimeError {
                stage: "MODEL",
                detail: error.to_string(),
            })?;
            self.loads.set(self.loads.get() + 1);
            Ok(())
        }

        fn infer_class_id(&mut self, _input: &[f32]) -> Result<ClassId, RuntimeError> {
            self.inferences.set(self.inferences.get() + 1);
            Ok(self.result_class_id)
        }
    }

    fn identity() -> DeviceIdentity {
        DeviceIdentity {
            vendor_id: 0x1022,
            device_id: 0x1502,
            device_node: PHOENIX_ACCEL_NODE.into(),
            architecture: "aie2".into(),
            runtime_name: "RyzenAI-npu1".into(),
            usable_rows: Some(4),
            usable_columns: Some(4),
        }
    }

    fn contract() -> ModelContract {
        ModelContract {
            target: PHOENIX_TARGET.into(),
            entry_point: "module.zero_command_classifier".into(),
            input_feature_count: 2,
            class_count: 9,
            output: ModelOutput::NpuSelectedClassId,
            learned_ops_on_npu: true,
            normalization_on_npu: true,
            confidence_and_rejection_on_npu: true,
            argmax_on_npu: true,
        }
    }

    struct RecordingRuntime {
        last_input: Rc<RefCell<Vec<f32>>>,
    }

    impl IreeNpuRuntime for RecordingRuntime {
        fn initialize(&mut self, _config: &RuntimeConfig) -> Result<DeviceIdentity, RuntimeError> {
            Ok(identity())
        }

        fn load_vmfb(
            &mut self,
            _path: &str,
            _contract: &ModelContract,
        ) -> Result<(), RuntimeError> {
            Ok(())
        }

        fn infer_class_id(&mut self, input: &[f32]) -> Result<ClassId, RuntimeError> {
            *self.last_input.borrow_mut() = input.to_vec();
            Ok(ClassId(2))
        }
    }

    fn normalization_header(contract: &str, count: u32) -> Vec<u8> {
        let mut bytes = NORMALIZATION_MAGIC.to_vec();
        bytes.extend_from_slice(&(contract.len() as u32).to_le_bytes());
        bytes.extend_from_slice(contract.as_bytes());
        bytes.extend_from_slice(&count.to_le_bytes());
        bytes
    }

    fn load_bytes(name: &str, bytes: Vec<u8>) -> Result<FeatureNormalization, BackendError> {
        let path = std::env::temp_dir().join(format!(
            "zero-normalization-{name}-{}.f32le",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        let result = FeatureNormalization::load(&path, 2);
        std::fs::remove_file(path).unwrap();
        result
    }

    fn two_feature_payload() -> Vec<u8> {
        [1.0_f32, 2.0, 0.5, 0.25]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    #[test]
    fn legacy_v1_normalization_artifact_is_rejected_as_incompatible() {
        let mut bytes = b"ZERONRM1".to_vec();
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        bytes.extend_from_slice(&two_feature_payload());
        let error = load_bytes("legacy-magic", bytes).unwrap_err();
        assert_eq!(error.code, "MODEL_ARTIFACT_LEGACY_FEATURE_CONTRACT");
        assert!(error.message.contains("must be retrained"));
    }

    #[test]
    fn v2_artifact_declaring_the_retired_contract_is_rejected() {
        let mut bytes = normalization_header("zero-logmel-temporal-moments-v1", 2);
        bytes.extend_from_slice(&two_feature_payload());
        let error = load_bytes("legacy-contract", bytes).unwrap_err();
        assert_eq!(error.code, "MODEL_ARTIFACT_LEGACY_FEATURE_CONTRACT");
    }

    #[test]
    fn artifact_declaring_an_unknown_contract_is_rejected() {
        let mut bytes = normalization_header("some-other-extractor", 2);
        bytes.extend_from_slice(&two_feature_payload());
        let error = load_bytes("unknown-contract", bytes).unwrap_err();
        assert_eq!(error.code, "MODEL_FEATURE_CONTRACT_MISMATCH");
    }

    #[test]
    fn truncated_or_malformed_normalization_headers_fail_closed() {
        assert_eq!(
            load_bytes("empty", Vec::new()).unwrap_err().code,
            "MODEL_NORMALIZATION_FORMAT"
        );
        let mut zero_length = NORMALIZATION_MAGIC.to_vec();
        zero_length.extend_from_slice(&0_u32.to_le_bytes());
        assert_eq!(
            load_bytes("zero-length", zero_length).unwrap_err().code,
            "MODEL_NORMALIZATION_FORMAT"
        );
        let mut oversized = NORMALIZATION_MAGIC.to_vec();
        oversized.extend_from_slice(&1_000_000_u32.to_le_bytes());
        assert_eq!(
            load_bytes("oversized", oversized).unwrap_err().code,
            "MODEL_NORMALIZATION_FORMAT"
        );
        let truncated = normalization_header(zero_audio_features::FEATURE_CONTRACT_VERSION, 2);
        let error = load_bytes("truncated", truncated).unwrap_err();
        assert_eq!(error.code, "MODEL_NORMALIZATION_SHAPE");
    }

    #[test]
    fn production_runtime_passes_raw_features_for_npu_side_normalization() {
        let path = std::env::temp_dir().join(format!(
            "zero-normalization-runtime-{}.f32le",
            std::process::id()
        ));
        let mut bytes = normalization_header(zero_audio_features::FEATURE_CONTRACT_VERSION, 2);
        for value in [1.0_f32, 2.0, 0.5, 0.25] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();

        let last_input = Rc::new(RefCell::new(Vec::new()));
        let runtime = RecordingRuntime {
            last_input: Rc::clone(&last_input),
        };
        let mut backend = PhoenixIreeBackend::initialize_with_normalization(
            runtime,
            "model.vmfb",
            &contract(),
            &path,
        )
        .unwrap();
        assert_eq!(backend.run_model(&[2.0, 4.0]).unwrap(), ClassId(2));
        assert_eq!(*last_input.borrow(), vec![2.0, 4.0]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn normalization_reference_matches_training_formula() {
        let path =
            std::env::temp_dir().join(format!("zero-normalization-{}.f32le", std::process::id()));
        let mut bytes = normalization_header(zero_audio_features::FEATURE_CONTRACT_VERSION, 2);
        for value in [1.0_f32, 2.0, 0.5, 0.25] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        let normalization = FeatureNormalization::load(&path, 2).unwrap();
        assert_eq!(
            normalization.normalize(&[2.0, 4.0]).unwrap(),
            vec![0.5, 0.5]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_normalization_artifact_with_wrong_feature_count() {
        let path = std::env::temp_dir().join(format!(
            "zero-normalization-invalid-{}.f32le",
            std::process::id()
        ));
        let mut bytes = normalization_header(zero_audio_features::FEATURE_CONTRACT_VERSION, 1);
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        bytes.extend_from_slice(&1.0_f32.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        let error = FeatureNormalization::load(&path, 2).unwrap_err();
        assert_eq!(error.code, "MODEL_NORMALIZATION_SHAPE");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn phoenix_backend_loads_once_and_returns_only_class_id() {
        let loads = Rc::new(Cell::new(0));
        let inferences = Rc::new(Cell::new(0));
        let runtime = FakeRuntime {
            identity: identity(),
            loads: Rc::clone(&loads),
            inferences: Rc::clone(&inferences),
            result_class_id: ClassId(2),
        };
        let backend = PhoenixIreeBackend::initialize(runtime, "model.vmfb", &contract()).unwrap();
        assert_eq!(loads.get(), 1);
        let mut engine = NpuOnlyEngine::initialize(backend).unwrap();
        assert_eq!(engine.infer(&[0.25, 0.5]).unwrap(), ClassId(2));
        assert_eq!(inferences.get(), 1);
    }

    #[test]
    fn rejects_wrong_input_shape_before_dispatch() {
        let runtime = FakeRuntime {
            identity: identity(),
            loads: Rc::new(Cell::new(0)),
            inferences: Rc::new(Cell::new(0)),
            result_class_id: ClassId(2),
        };
        let mut backend =
            PhoenixIreeBackend::initialize(runtime, "model.vmfb", &contract()).unwrap();
        let error = backend.run_model(&[0.5]).unwrap_err();
        assert_eq!(error.code, "INPUT_SHAPE");
    }

    #[test]
    fn rejects_non_finite_features_before_npu_dispatch() {
        let inferences = Rc::new(Cell::new(0));
        let runtime = FakeRuntime {
            identity: identity(),
            loads: Rc::new(Cell::new(0)),
            inferences: Rc::clone(&inferences),
            result_class_id: ClassId(2),
        };
        let mut backend =
            PhoenixIreeBackend::initialize(runtime, "model.vmfb", &contract()).unwrap();
        let error = backend.run_model(&[0.25, f32::NAN]).unwrap_err();
        assert_eq!(error.code, "INPUT_NON_FINITE");
        assert_eq!(inferences.get(), 0);
    }

    #[test]
    fn rejects_empty_vmfb_path_before_runtime_setup() {
        let runtime = FakeRuntime {
            identity: identity(),
            loads: Rc::new(Cell::new(0)),
            inferences: Rc::new(Cell::new(0)),
            result_class_id: ClassId(2),
        };
        let result = PhoenixIreeBackend::initialize(runtime, "  ", &contract());
        assert!(matches!(
            result,
            Err(BackendError { code, .. }) if code == "MODEL_PATH"
        ));
    }

    #[test]
    fn rejects_out_of_range_class_id_from_runtime() {
        let runtime = FakeRuntime {
            identity: identity(),
            loads: Rc::new(Cell::new(0)),
            inferences: Rc::new(Cell::new(0)),
            result_class_id: ClassId(99),
        };
        let mut backend =
            PhoenixIreeBackend::initialize(runtime, "model.vmfb", &contract()).unwrap();
        let error = backend.run_model(&[0.25, 0.5]).unwrap_err();
        assert_eq!(error.code, "INVALID_CLASS_ID");
    }

    #[test]
    fn phoenix_backend_rejects_wrong_device_before_model_load() {
        let mut wrong = identity();
        wrong.device_id = 0x9999;
        let runtime = FakeRuntime {
            identity: wrong,
            loads: Rc::new(Cell::new(0)),
            inferences: Rc::new(Cell::new(0)),
            result_class_id: ClassId(2),
        };
        let result = PhoenixIreeBackend::initialize(runtime, "model.vmfb", &contract());
        assert!(matches!(
            result,
            Err(BackendError { code, .. }) if code == "DEVICE_IDENTITY"
        ));
    }
}
