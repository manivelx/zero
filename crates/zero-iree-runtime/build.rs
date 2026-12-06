use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=ZERO_IREE_LIB_DIR");
    println!("cargo:rerun-if-env-changed=ZERO_IREE_TYPECHECK_ONLY");

    if env::var_os("CARGO_FEATURE_NATIVE_IREE").is_none() {
        return;
    }

    if env::var_os("ZERO_IREE_TYPECHECK_ONLY").is_some() {
        println!("cargo:warning=ZERO_IREE_TYPECHECK_ONLY is set; native runtime linking is not being tested");
        return;
    }

    let lib_dir = env::var_os("ZERO_IREE_LIB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("native-iree requires ZERO_IREE_LIB_DIR"));
    let library = lib_dir.join("libiree_runtime_unified.so");
    if !library.is_file() {
        panic!(
            "native-iree requires the installed shared IREE runtime: {}",
            library.display()
        );
    }

    // This build script belongs to zero-iree-runtime, the package that owns
    // the final example/binary target. A rustc-link-arg emitted by the
    // transitive zero-iree-sys dependency is not propagated to this target.
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
}
