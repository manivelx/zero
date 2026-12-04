#![forbid(unsafe_code)]

//! Fail-closed policy boundary for ZERO neural inference.
//!
//! This crate deliberately defines one permitted hardware target: AMD XDNA1
//! Phoenix (PCI vendor 0x1022, device 0x1502). It contains no CPU/GPU provider
//! selection and no fallback path. A concrete Rust-only `amdxdna` backend must
//! implement [`NpuModelRunner`] and prove device placement independently.

use std::error::Error;
use std::fmt;

pub const AMD_VENDOR_ID: u16 = 0x1022;
pub const PHOENIX_XDNA1_DEVICE_ID: u16 = 0x1502;
pub const PHOENIX_ACCEL_NODE: &str = "/dev/accel/accel0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub vendor_id: u16,
    pub device_id: u16,
    pub device_node: String,
    pub architecture: String,
    pub runtime_name: String,
    pub usable_rows: Option<u8>,
    pub usable_columns: Option<u8>,
}

impl DeviceIdentity {
    /// Accept only the AMD Phoenix XDNA1 device reported by this project's
    /// current hardware baseline. Runtime architecture/geometry are retained
    /// for evidence and can be tightened after local enumeration is proven.
    pub fn validate_phoenix_xdna1(&self) -> Result<(), IdentityError> {
        if self.vendor_id != AMD_VENDOR_ID || self.device_id != PHOENIX_XDNA1_DEVICE_ID {
            return Err(IdentityError::UnexpectedPciDevice {
                vendor_id: self.vendor_id,
                device_id: self.device_id,
            });
        }
        if self.device_node != PHOENIX_ACCEL_NODE {
            return Err(IdentityError::UnexpectedDeviceNode(
                self.device_node.clone(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    UnexpectedPciDevice { vendor_id: u16, device_id: u16 },
    UnexpectedDeviceNode(String),
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedPciDevice { vendor_id, device_id } => write!(
                f,
                "refusing inference: expected AMD XDNA1 PCI 1022:1502, found {vendor_id:04x}:{device_id:04x}"
            ),
            Self::UnexpectedDeviceNode(node) => write!(
                f,
                "refusing inference: expected {PHOENIX_ACCEL_NODE}, found {node}"
            ),
        }
    }
}

impl Error for IdentityError {}

/// The only classification value allowed across the NPU boundary. Logits,
/// confidence, rejection and argmax must already have been processed on-device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassId(pub u16);

/// A backend error is opaque to the policy layer. The adapter must preserve
/// the original kernel/runtime error and must never retry on a different provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError {
    pub code: String,
    pub message: String,
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for BackendError {}

/// The only inference interface exposed to ZERO Core.
/// Implementations must execute every model operation on the validated NPU.
pub trait NpuModelRunner {
    fn identity(&self) -> Result<DeviceIdentity, BackendError>;
    /// Execute the complete model and final classification on the NPU.
    /// Only the final NPU-selected class ID may be returned to the CPU.
    fn run_model(&mut self, input: &[f32]) -> Result<ClassId, BackendError>;
}

#[derive(Debug)]
pub enum InferenceError {
    DeviceUnavailable(BackendError),
    IdentityRejected(IdentityError),
    ExecutionFailed(BackendError),
}

impl fmt::Display for InferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceUnavailable(e) => write!(f, "NPU unavailable: {e}"),
            Self::IdentityRejected(e) => write!(f, "NPU identity rejected: {e}"),
            Self::ExecutionFailed(e) => write!(f, "NPU inference failed: {e}"),
        }
    }
}

impl Error for InferenceError {}

/// A fail-closed inference engine. It has one backend and no fallback provider.
pub struct NpuOnlyEngine<B: NpuModelRunner> {
    backend: B,
    identity: DeviceIdentity,
}

impl<B: NpuModelRunner> NpuOnlyEngine<B> {
    pub fn initialize(backend: B) -> Result<Self, InferenceError> {
        let identity = backend
            .identity()
            .map_err(InferenceError::DeviceUnavailable)?;
        identity
            .validate_phoenix_xdna1()
            .map_err(InferenceError::IdentityRejected)?;
        Ok(Self { backend, identity })
    }

    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    /// Dispatch once to the configured XDNA backend. Any failure is returned
    /// to the caller; this method intentionally contains no retry/fallback.
    pub fn infer(&mut self, input: &[f32]) -> Result<ClassId, InferenceError> {
        self.backend
            .run_model(input)
            .map_err(InferenceError::ExecutionFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeRunner {
        identity: Result<DeviceIdentity, BackendError>,
        output: Result<ClassId, BackendError>,
        calls: usize,
    }

    impl NpuModelRunner for FakeRunner {
        fn identity(&self) -> Result<DeviceIdentity, BackendError> {
            self.identity.clone()
        }

        fn run_model(&mut self, _input: &[f32]) -> Result<ClassId, BackendError> {
            self.calls += 1;
            self.output.clone()
        }
    }

    fn phoenix_identity() -> DeviceIdentity {
        DeviceIdentity {
            vendor_id: AMD_VENDOR_ID,
            device_id: PHOENIX_XDNA1_DEVICE_ID,
            device_node: PHOENIX_ACCEL_NODE.to_string(),
            architecture: "aie2".to_string(),
            runtime_name: "RyzenAI-npu1".to_string(),
            usable_rows: Some(4),
            usable_columns: Some(4),
        }
    }

    fn ok_runner() -> FakeRunner {
        FakeRunner {
            identity: Ok(phoenix_identity()),
            output: Ok(ClassId(3)),
            calls: 0,
        }
    }

    #[test]
    fn accepts_only_expected_phoenix_pci_identity() {
        assert!(phoenix_identity().validate_phoenix_xdna1().is_ok());
        let mut other = phoenix_identity();
        other.device_id = 0x17f0;
        assert!(matches!(
            other.validate_phoenix_xdna1(),
            Err(IdentityError::UnexpectedPciDevice { .. })
        ));
    }

    #[test]
    fn refuses_wrong_device_before_any_inference() {
        let mut identity = phoenix_identity();
        identity.device_id = 0x17f0;
        let runner = FakeRunner {
            identity: Ok(identity),
            output: Ok(ClassId(9)),
            calls: 0,
        };
        assert!(matches!(
            NpuOnlyEngine::initialize(runner),
            Err(InferenceError::IdentityRejected(_))
        ));
    }

    #[test]
    fn propagates_npu_execution_failure_without_fallback() {
        let mut runner = ok_runner();
        runner.output = Err(BackendError {
            code: "ERT_CMD_STATE_ABORT".to_string(),
            message: "device command aborted".to_string(),
        });
        let mut engine = NpuOnlyEngine::initialize(runner).unwrap();
        assert!(matches!(
            engine.infer(&[0.0]),
            Err(InferenceError::ExecutionFailed(_))
        ));
        assert_eq!(
            engine.backend.calls, 1,
            "must dispatch once and never retry elsewhere"
        );
    }

    #[test]
    fn returns_npu_output_on_success() {
        let mut engine = NpuOnlyEngine::initialize(ok_runner()).unwrap();
        assert_eq!(engine.infer(&[0.0, 1.0]).unwrap(), ClassId(3));
    }
}
