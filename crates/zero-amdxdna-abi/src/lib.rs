#![forbid(unsafe_code)]

//! Source-pinned AMD XDNA1 userspace ABI declarations.
//!
//! This crate contains data layouts and constants only. It does not open the
//! accelerator, issue ioctls, allocate buffers, create contexts, or submit work.
//! The declarations are pinned to the Linux v6.18.66 amdxdna UAPI used by the
//! current CachyOS host.

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("zero-amdxdna-abi currently targets the Linux x86_64 DRM ioctl ABI");

pub mod aie2;
pub mod ert;
pub mod iree;
pub mod sync;
pub mod uapi;
