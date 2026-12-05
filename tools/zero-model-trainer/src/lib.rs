#![forbid(unsafe_code)]

pub mod audio;
pub mod integrity;

#[cfg(all(feature = "native-api", target_os = "linux"))]
pub mod npu_ipc;
