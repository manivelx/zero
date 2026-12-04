#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]

#[cfg(feature = "native-iree")]
include!(concat!(env!("OUT_DIR"), "/iree_bindings.rs"));

#[cfg(not(feature = "native-iree"))]
pub const NATIVE_IREE_BINDINGS_ENABLED: bool = false;

#[cfg(feature = "native-iree")]
pub const NATIVE_IREE_BINDINGS_ENABLED: bool = true;

#[cfg(feature = "link-runtime")]
pub fn runtime_link_probe() -> *const () {
    iree_runtime_instance_create as *const ()
}

#[cfg(all(test, feature = "link-runtime"))]
mod runtime_link_tests {
    #[test]
    fn resolves_shared_iree_runtime_instance_symbol() {
        assert!(!super::runtime_link_probe().is_null());
    }
}
