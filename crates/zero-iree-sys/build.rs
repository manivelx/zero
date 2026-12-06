use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=ZERO_IREE_INCLUDE_DIRS");
    println!("cargo:rerun-if-env-changed=ZERO_IREE_LIB_DIR");
    println!("cargo:rerun-if-env-changed=ZERO_IREE_TYPECHECK_ONLY");

    if env::var_os("CARGO_FEATURE_NATIVE_IREE").is_none() {
        return;
    }

    if env::var_os("CARGO_FEATURE_LINK_RUNTIME").is_some()
        && env::var_os("ZERO_IREE_TYPECHECK_ONLY").is_none()
    {
        let lib_dir = env::var_os("ZERO_IREE_LIB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| panic!("link-runtime requires ZERO_IREE_LIB_DIR"));
        let library = lib_dir.join("libiree_runtime_unified.so");
        if !library.is_file() {
            panic!(
                "link-runtime requires the shared IREE runtime library: {}",
                library.display()
            );
        }
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
        println!("cargo:rustc-link-lib=dylib=iree_runtime_unified");
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
    }

    let include_dirs = env::var_os("ZERO_IREE_INCLUDE_DIRS")
        .unwrap_or_else(|| panic!("native-iree requires ZERO_IREE_INCLUDE_DIRS"));
    let include_dirs = env::split_paths(&include_dirs).collect::<Vec<_>>();
    if include_dirs.is_empty() {
        panic!("ZERO_IREE_INCLUDE_DIRS must contain at least one include directory");
    }
    for directory in &include_dirs {
        if !directory.is_dir() {
            panic!(
                "IREE include directory does not exist: {}",
                directory.display()
            );
        }
    }

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo must set OUT_DIR"));
    let wrapper = out_dir.join("iree_wrapper.h");
    let bindings = out_dir.join("iree_bindings.rs");
    let wrapper_contents = r#"
#include "iree/base/allocator.h"
#include "iree/base/status.h"
#include "iree/base/string_view.h"
#include "iree/async/util/proactor_pool.h"
#include "iree/runtime/api.h"
#include "iree/runtime/call.h"
#include "iree/runtime/instance.h"
#include "iree/runtime/session.h"
#include "iree/hal/driver_registry.h"
#include "iree/hal/driver.h"
#include "iree/hal/device.h"
#include "iree/hal/buffer_view_util.h"
#include "iree/hal/buffer_view.h"
#include "iree/hal/buffer_transfer.h"
#include "iree/hal/buffer.h"
iree_status_t iree_hal_amdxdna_driver_module_register(iree_hal_driver_registry_t* registry);
"#;
    let wrapper_contents = format!(
        "{}\niree_status_t iree_allocator_libc_ctl(void* self, iree_allocator_command_t command, const void* params, void** inout_ptr);\n",
        wrapper_contents
    );
    fs::write(&wrapper, wrapper_contents).expect("write generated IREE wrapper header");

    let mut command = Command::new("bindgen");
    command
        .arg(&wrapper)
        .arg("--output")
        .arg(&bindings)
        .arg("--no-layout-tests")
        .arg("--allowlist-function")
        .arg("^iree_.*")
        .arg("--allowlist-type")
        .arg("^iree_.*")
        .arg("--allowlist-var")
        .arg("^IREE_.*")
        .arg("--")
        .arg("-x")
        .arg("c");
    for directory in &include_dirs {
        command.arg(format!("-I{}", directory.display()));
    }

    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to start bindgen CLI: {error}"));
    if !status.success() {
        panic!("bindgen failed while generating bindings from the pinned IREE headers");
    }

    println!("cargo:rerun-if-changed={}", wrapper.display());
}
