//! Runs the matmul on Phoenix through `iree-run-module` with the `amdxdna` HAL.
//! There is no other device option, so a missing NPU fails instead of falling back.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::model::SIDE;

pub const MLIR: &str = r#"func.func @main(%a: tensor<256x256xbf16>, %b: tensor<256x256xbf16>) -> tensor<256x256xf32> {
  %zero = arith.constant 0.0 : f32
  %empty = tensor.empty() : tensor<256x256xf32>
  %init = linalg.fill ins(%zero : f32) outs(%empty : tensor<256x256xf32>) -> tensor<256x256xf32>
  %out = linalg.matmul ins(%a, %b : tensor<256x256xbf16>, tensor<256x256xbf16>)
    outs(%init : tensor<256x256xf32>) -> tensor<256x256xf32>
  return %out : tensor<256x256xf32>
}
"#;

fn memlock_kib() -> Option<u64> {
    let limits = std::fs::read_to_string("/proc/self/limits").ok()?;
    let line = limits
        .lines()
        .find(|l| l.starts_with("Max locked memory"))?;
    let soft = line.split_whitespace().nth(3)?;
    if soft == "unlimited" {
        return Some(u64::MAX);
    }
    soft.parse::<u64>().ok().map(|bytes| bytes / 1024)
}

/// Accepts a `.npy` file or raw bytes and returns the f32 payload.
pub fn payload(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let data = if bytes.starts_with(b"\x93NUMPY") && bytes.len() > 10 {
        let header = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        bytes.get(10 + header..).ok_or("truncated npy header")?
    } else {
        bytes
    };
    if data.len() != SIDE * SIDE * 4 {
        return Err(format!("unexpected NPU output size: {} bytes", data.len()));
    }
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect())
}

/// Returns the first `classes` scores of row 0. Scratch files live in RAM only.
pub fn run(
    runner: &Path,
    module: &Path,
    weights: &Path,
    input: &[u8],
    classes: usize,
) -> Result<Vec<f32>, String> {
    let runtime =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?);
    let in_path = runtime.join(format!("zero-in-{}.bin", std::process::id()));
    let out_path = runtime.join(format!("zero-out-{}.npy", std::process::id()));
    std::fs::write(&in_path, input).map_err(|e| format!("cannot write NPU input: {e}"))?;

    // XRT locks 64 MiB; older shells only allow 8 MiB.
    let mut command = if memlock_kib().is_some_and(|k| k < 65536) {
        let mut c = Command::new("systemd-run");
        c.args([
            "--user",
            "--pipe",
            "--wait",
            "--quiet",
            "-p",
            "LimitMEMLOCK=64M",
        ]);
        c.arg(runner);
        c
    } else {
        Command::new(runner)
    };
    let status = command
        .arg("--device=amdxdna")
        .arg(format!("--module={}", module.display()))
        .arg("--function=main")
        .arg(format!("--input=256x256xbf16=@{}", in_path.display()))
        .arg(format!("--input=256x256xbf16=@{}", weights.display()))
        .arg(format!("--output=@{}", out_path.display()))
        .arg("--amdxdna_n_core_rows=4")
        .arg("--amdxdna_n_core_cols=4")
        .output();
    let result = status
        .map_err(|e| format!("cannot start iree-run-module: {e}"))
        .and_then(|out| {
            if !out.status.success() {
                return Err(format!(
                    "NPU run failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            std::fs::read(&out_path).map_err(|e| format!("no NPU output: {e}"))
        })
        .and_then(|bytes| payload(&bytes));
    let _ = std::fs::remove_file(in_path);
    let _ = std::fs::remove_file(out_path);
    Ok(result?[..classes].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_npy_and_raw_outputs() {
        let raw = vec![0_u8; SIDE * SIDE * 4];
        assert_eq!(payload(&raw).unwrap().len(), SIDE * SIDE);
        let mut npy = b"\x93NUMPY\x01\x00\x02\x00{}".to_vec();
        npy.extend_from_slice(&raw);
        assert_eq!(payload(&npy).unwrap().len(), SIDE * SIDE);
        assert!(payload(&raw[..8]).is_err());
    }
}
