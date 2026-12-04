#![forbid(unsafe_op_in_unsafe_fn)]

//! Native Phoenix IREE adapter.
//!
//! The native implementation is opt-in because it requires the owner's pinned
//! IREE headers and shared runtime library. The default workspace remains
//! buildable without those local artifacts.

#[cfg(feature = "native-iree")]
mod native;

#[cfg(feature = "native-iree")]
pub use native::PhoenixIreeRuntime;

#[cfg(feature = "native-iree")]
pub const NATIVE_IREE_RUNTIME_AVAILABLE: bool = true;

#[cfg(not(feature = "native-iree"))]
pub const NATIVE_IREE_RUNTIME_AVAILABLE: bool = false;
