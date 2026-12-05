#![forbid(unsafe_op_in_unsafe_fn)]

//! Native Phoenix IREE adapter.
//!
//! The native implementation is opt-in because it requires the owner's pinned
//! IREE headers and shared runtime library. The default workspace remains
//! buildable without those local artifacts.

#[cfg(feature = "native-api")]
mod native;

#[cfg(all(feature = "native-api", target_os = "linux"))]
mod peercred;

#[cfg(feature = "native-api")]
pub use native::PhoenixIreeRuntime;

#[cfg(all(feature = "native-api", target_os = "linux"))]
pub use peercred::{unix_current_uid, unix_parent_pid, unix_peer_credentials, UnixPeerCredentials};

pub const NATIVE_IREE_API_COMPILED: bool = cfg!(feature = "native-api");
pub const NATIVE_IREE_RUNTIME_LINKED: bool = cfg!(feature = "native-iree");
