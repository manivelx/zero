#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod ioctl;

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

const DEVICE_NODE: &str = "/dev/accel/accel0";
const SYSFS_DEVICE: &str = "/sys/class/accel/accel0/device";
const EXPECTED_BDF: &str = "0000:14:00.1";
const EXPECTED_VENDOR_ID: u16 = 0x1022;
const EXPECTED_DEVICE_ID: u16 = 0x1502;
const EXPECTED_DRIVER: &str = "amdxdna";
const ACK_FLAG: &str = "--allow-transient-npu-resume";

struct DeviceIdentity {
    bdf: String,
    vendor_id: u16,
    device_id: u16,
    driver: String,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("zero-npu-probe: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut allow_transient_resume = false;

    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            ACK_FLAG => allow_transient_resume = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unknown argument: {other}"),
                )
                .into());
            }
        }
    }

    let identity = read_device_identity()?;
    println!("ZERO XDNA1 metadata probe");
    println!("Device node: {DEVICE_NODE}");
    println!("PCI BDF: {}", identity.bdf);
    println!(
        "PCI ID: {:04x}:{:04x}",
        identity.vendor_id, identity.device_id
    );
    println!("Driver: {}", identity.driver);

    if !allow_transient_resume {
        println!();
        println!("No ioctl was issued.");
        println!(
            "To query AIE/firmware metadata, rerun with {ACK_FLAG}."
        );
        println!("That query may temporarily resume the NPU, but it does not");
        println!("create buffers/contexts, submit commands, or change power policy.");
        return Ok(());
    }

    println!();
    println!("Notice: GET_INFO may temporarily resume the NPU.");
    println!("This probe performs metadata queries only; it does not submit work.");

    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .open(DEVICE_NODE)?;

    let metadata = ioctl::query_aie_metadata(device.as_raw_fd())?;
    let firmware = ioctl::query_firmware_version(device.as_raw_fd())?;

    println!();
    println!("AIE metadata:");
    println!("  array: {} columns × {} rows", metadata.columns, metadata.rows);
    println!("  column size: {} bytes", metadata.column_size);
    println!(
        "  AIE version: {}.{}",
        metadata.version.major, metadata.version.minor
    );
    print_tile("core", metadata.core);
    print_tile("memory", metadata.memory);
    print_tile("shim", metadata.shim);

    println!(
        "Firmware: {}.{}.{}+{}",
        firmware.major, firmware.minor, firmware.patch, firmware.build
    );
    println!();
    println!("Completed metadata queries only; no BO, HWCTX, or EXEC_CMD ioctl was issued.");

    Ok(())
}

fn read_device_identity() -> Result<DeviceIdentity, Box<dyn Error>> {
    let device_path = fs::canonicalize(Path::new(SYSFS_DEVICE))?;
    let bdf = device_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid PCI sysfs path"))?
        .to_owned();

    let vendor_id = parse_hex_id(&fs::read_to_string(device_path.join("vendor"))?)?;
    let device_id = parse_hex_id(&fs::read_to_string(device_path.join("device"))?)?;

    let driver_path = fs::canonicalize(device_path.join("driver"))?;
    let driver = driver_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid driver symlink"))?
        .to_owned();

    if bdf != EXPECTED_BDF
        || vendor_id != EXPECTED_VENDOR_ID
        || device_id != EXPECTED_DEVICE_ID
        || driver != EXPECTED_DRIVER
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "refusing probe: expected {EXPECTED_BDF} 1022:1502 bound to {EXPECTED_DRIVER}; found {bdf} {:04x}:{:04x} bound to {driver}",
                vendor_id, device_id
            ),
        )
        .into());
    }

    Ok(DeviceIdentity {
        bdf,
        vendor_id,
        device_id,
        driver,
    })
}

fn parse_hex_id(value: &str) -> Result<u16, std::num::ParseIntError> {
    u16::from_str_radix(value.trim().trim_start_matches("0x"), 16)
}

fn print_tile(name: &str, tile: ioctl::AieTileMetadata) {
    println!(
        "  {name}: rows={} start={} DMA={} locks={} events={}",
        tile.row_count,
        tile.row_start,
        tile.dma_channel_count,
        tile.lock_count,
        tile.event_reg_count
    );
}

fn print_usage() {
    println!("Usage: zero-npu-probe [{ACK_FLAG}]");
    println!();
    println!("Without the acknowledgement flag, the program only reads PCI sysfs.");
    println!("With the flag, it opens {DEVICE_NODE} and issues GET_INFO metadata");
    println!("queries that may temporarily resume the NPU.");
    println!("It never creates BOs/contexts, submits commands, or changes power policy.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sysfs_pci_ids() {
        assert_eq!(parse_hex_id("0x1022\n").unwrap(), EXPECTED_VENDOR_ID);
        assert_eq!(parse_hex_id("0x1502").unwrap(), EXPECTED_DEVICE_ID);
    }
}
