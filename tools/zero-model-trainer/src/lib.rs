#![forbid(unsafe_code)]

pub mod audio;
pub mod integrity;

#[cfg(feature = "native-api")]
pub mod npu_ipc;
