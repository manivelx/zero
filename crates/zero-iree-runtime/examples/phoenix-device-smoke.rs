use std::process::ExitCode;

use zero_iree_runtime::PhoenixIreeRuntime;
use zero_runtime_contract::{IreeNpuRuntime, RuntimeConfig};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ZERO_PHOENIX_DEVICE_INIT=FAIL");
            eprintln!("ERROR={error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut runtime = PhoenixIreeRuntime::new();
    let identity = runtime
        .initialize(&RuntimeConfig::phoenix())
        .map_err(|error| format!("Phoenix amdxdna device initialization failed: {error}"))?;

    println!("ZERO_PHOENIX_DEVICE_INIT=PASS");
    println!("NPU_VENDOR_ID={:04x}", identity.vendor_id);
    println!("NPU_DEVICE_ID={:04x}", identity.device_id);
    println!("NPU_DEVICE_NODE={}", identity.device_node);
    println!("NPU_ARCHITECTURE={}", identity.architecture);
    println!("NPU_RUNTIME={}", identity.runtime_name);
    println!(
        "NPU_CORE_GEOMETRY={}x{}",
        identity.usable_rows.unwrap_or(0),
        identity.usable_columns.unwrap_or(0)
    );
    println!("NPU_BACKEND=amdxdna");
    println!("MODEL_LOADED=NO");
    println!("NPU_INFERENCE=NOT_RUN");

    // Explicitly drop the runtime to exercise session/device/driver/instance
    // teardown after a successful device open. No model is loaded or dispatched.
    drop(runtime);
    println!("NPU_DEVICE_CLEANUP=PASS");
    Ok(())
}
