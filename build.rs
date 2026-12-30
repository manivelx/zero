//! Compiles the XRT shim. XRT is a C++ library; this is the only non-Rust code.

fn main() {
    let root = std::env::var("XRT_ROOT").unwrap_or_else(|_| "/usr".into());
    println!("cargo:rerun-if-env-changed=XRT_ROOT");
    println!("cargo:rerun-if-changed=npu/shim.cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("npu/shim.cpp")
        .include(format!("{root}/include"))
        .compile("zero_xrt_shim");
    println!("cargo:rustc-link-search=native={root}/lib");
    println!("cargo:rustc-link-lib=dylib=xrt_coreutil");
}
