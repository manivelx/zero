#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]

#[cfg(feature = "native-iree")]
include!(concat!(env!("OUT_DIR"), "/iree_bindings.rs"));

#[cfg(not(feature = "native-iree"))]
pub const NATIVE_IREE_BINDINGS_ENABLED: bool = false;

#[cfg(feature = "native-iree")]
pub const NATIVE_IREE_BINDINGS_ENABLED: bool = true;
