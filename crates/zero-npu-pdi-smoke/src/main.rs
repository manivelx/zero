#![deny(unsafe_op_in_unsafe_fn)]

//! One-shot Phoenix PDI context-configuration smoke test.
//!
//! This is a lab-only hardware test for the already-generated NPU1 PDI
//! fixture. It creates a 64 MiB DEV_HEAP, maps it at a 64 MiB-aligned address,
//! creates one KMQ hardware context, configures one CU with the supplied PDI,
//! then destroys the context. It never creates a command BO or issues
//! EXEC_CMD; no AIE instruction stream is submitted and no inference occurs.

use std::error::Error;
use std::fs;
use std::io;
use std::mem::{size_of, MaybeUninit};
use std::os::fd::{AsRawFd, RawFd};
use std::os::raw::{c_int, c_long, c_ulong, c_void};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr;
use std::fs::OpenOptions;

use zero_amdxdna_abi::uapi::{
    AieMetadata, ConfigHwctx, CreateBo, CreateHwctx, CuConfigEntry, CuConfigHeader,
    DestroyHwctx, GetBoInfo, GetInfo, QosInfo, SyncBo, AMDXDNA_BO_DEV,
    AMDXDNA_BO_DEV_HEAP, AMDXDNA_INVALID_ADDR, DRM_AMDXDNA_HWCTX_CONFIG_CU,
    DRM_AMDXDNA_QUERY_AIE_METADATA, DRM_IOCTL_AMDXDNA_CONFIG_HWCTX,
    DRM_IOCTL_AMDXDNA_CREATE_BO, DRM_IOCTL_AMDXDNA_CREATE_HWCTX,
    DRM_IOCTL_AMDXDNA_DESTROY_HWCTX, DRM_IOCTL_AMDXDNA_GET_BO_INFO,
    DRM_IOCTL_AMDXDNA_GET_INFO, DRM_IOCTL_AMDXDNA_SYNC_BO,
};

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("zero-npu-pdi-smoke currently supports Linux x86_64 only");

const DEVICE_NODE: &str = "/dev/accel/accel0";
const SYSFS_DEVICE: &str = "/sys/bus/pci/devices/0000:14:00.1";
const EXPECTED_KERNEL: &str = "6.18.66-1-cachyos-lts";
const EXPECTED_VENDOR: u16 = 0x1022;
const EXPECTED_DEVICE: u16 = 0x1502;
const EXPECTED_DRIVER: &str = "amdxdna";
const EXPECTED_PDI_BYTES: usize = 43_216;
const EXPECTED_PDI_ID_CODE: u32 = 0x14ca_8093;
const EXPECTED_PDI_MARKER: &[u8; 4] = b"IDPP";
const HEAP_SIZE: usize = 64 * 1024 * 1024;
const HEAP_ALIGNMENT: usize = 64 * 1024 * 1024;
const DEFAULT_MAX_OPC: u32 = 2048;
const CONFIRM_FLAG: &str = "--confirm-pdi-load";

const O_CLOEXEC: c_int = 0x80000;
const PROT_READ: c_int = 0x1;
const PROT_WRITE: c_int = 0x2;
const MAP_SHARED: c_int = 0x01;
const MAP_PRIVATE: c_int = 0x02;
const MAP_FIXED: c_int = 0x10;
const MAP_ANONYMOUS: c_int = 0x20;
const MAP_LOCKED: c_int = 0x2000;
const RLIMIT_MEMLOCK: c_int = 8;
const INVALID_HANDLE: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RLimit {
    current: u64,
    maximum: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CuConfigParam {
    header: CuConfigHeader,
    entry: CuConfigEntry,
}

const _: [(); 16] = [(); size_of::<CuConfigParam>()];

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> c_int;
    fn getrlimit(resource: c_int, limit: *mut RLimit) -> c_int;
}

fn main() {
    if let Err(error) = run() {
        eprintln!("zero-npu-pdi-smoke: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let Some(pdi_path) = arguments.next() else {
        print_usage();
        return Ok(());
    };
    let confirm = arguments.next().as_deref() == Some(CONFIRM_FLAG);
    if arguments.next().is_some() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "unexpected argument").into());
    }

    let pdi = fs::read(&pdi_path)?;
    validate_pdi_fixture(&pdi)?;
    println!("ZERO Phoenix NPU1 PDI context smoke test");
    println!("PDI: {}", pdi_path);
    println!("PDI bytes: {}", pdi.len());
    println!("PDI id_code: {EXPECTED_PDI_ID_CODE:#010x}");
    println!("PDI marker: {}", String::from_utf8_lossy(EXPECTED_PDI_MARKER));

    if !confirm {
        println!();
        println!("DRY RUN: no device was opened and no ioctl/mmap was issued.");
        println!("To create a hardware context and configure this PDI, rerun with {CONFIRM_FLAG}.");
        return Ok(());
    }

    verify_host_identity()?;
    verify_memlock_limit()?;

    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_CLOEXEC)
        .open(DEVICE_NODE)?;
    let fd = device.as_raw_fd();

    let metadata = query_metadata(fd)?;
    let num_tiles = derive_phoenix_num_tiles(&metadata)?;
    println!(
        "NPU: {:04x}:{:04x}, AIE {}.{}, core rows={}, columns={}, tiles={}",
        EXPECTED_VENDOR,
        EXPECTED_DEVICE,
        metadata.version.major,
        metadata.version.minor,
        metadata.core.row_count,
        metadata.cols,
        num_tiles
    );

    let heap_handle = create_bo(fd, HEAP_SIZE as u64, AMDXDNA_BO_DEV_HEAP)?;
    let heap_info = get_bo_info(fd, heap_handle)?;
    if heap_info.map_offset == AMDXDNA_INVALID_ADDR {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "DEV_HEAP returned an invalid mmap offset").into());
    }
    let heap_mapping = HeapMapping::new(fd, heap_info.map_offset, HEAP_SIZE)?;
    println!("DEV_HEAP: 64 MiB mapped at 64 MiB alignment");

    let qos = QosInfo::default();
    let mut create_context = CreateHwctx {
        ext: 0,
        ext_flags: 0,
        qos_p: (&qos as *const QosInfo) as usize as u64,
        umq_bo: INVALID_HANDLE,
        log_buf_bo: INVALID_HANDLE,
        max_opc: DEFAULT_MAX_OPC,
        num_tiles,
        mem_size: 0,
        umq_doorbell: 0,
        handle: INVALID_HANDLE,
        syncobj_handle: INVALID_HANDLE,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_CREATE_HWCTX, &mut create_context, "CREATE_HWCTX")?;
    if create_context.handle == INVALID_HANDLE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "CREATE_HWCTX returned an invalid context handle").into());
    }
    let mut context = HardwareContext {
        fd,
        handle: create_context.handle,
    };
    println!("CREATE_HWCTX: context {}", context.handle);

    let pdi_handle = create_bo(fd, pdi.len() as u64, AMDXDNA_BO_DEV)?;
    let mut pdi_info = get_bo_info(fd, pdi_handle)?;
    if pdi_info.vaddr == 0 || pdi_info.vaddr == AMDXDNA_INVALID_ADDR {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "PDI DEV BO did not return a usable host mapping").into());
    }
    if pdi_info.xdna_addr == AMDXDNA_INVALID_ADDR || pdi_info.xdna_addr % (1 << 15) != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "PDI DEV BO returned an invalid or unaligned XDNA address").into());
    }

    // SAFETY: GET_BO_INFO returned the mapped host address for this DEV BO.
    // The PDI allocation is at least pdi.len() bytes and remains live until
    // the file descriptor is closed after context teardown.
    unsafe {
        ptr::copy_nonoverlapping(
            pdi.as_ptr(),
            pdi_info.vaddr as usize as *mut u8,
            pdi.len(),
        );
    }

    let mut sync = SyncBo {
        handle: pdi_handle,
        direction: 0,
        offset: 0,
        size: pdi.len() as u64,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_SYNC_BO, &mut sync, "SYNC_BO(PDI)")?;

    let mut cu_param = CuConfigParam {
        header: CuConfigHeader {
            num_cus: 1,
            pad: [0; 3],
        },
        entry: CuConfigEntry {
            cu_bo: pdi_handle,
            cu_func: 0,
            pad: [0; 3],
        },
    };
    let mut config = ConfigHwctx {
        handle: context.handle,
        param_type: DRM_AMDXDNA_HWCTX_CONFIG_CU,
        param_val: (&mut cu_param as *mut CuConfigParam) as usize as u64,
        param_val_size: size_of::<CuConfigParam>() as u32,
        pad: 0,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_CONFIG_HWCTX, &mut config, "CONFIG_HWCTX(CU)")?;
    println!("CONFIG_HWCTX(CU): one PDI configured, function index 0");

    context.destroy()?;
    drop(heap_mapping);
    drop(device);

    println!();
    println!("PDI_CONTEXT_CONFIGURED_AND_DESTROYED");
    println!("No command BO, EXEC_CMD, instruction dispatch, DMA, or inference was performed.");
    Ok(())
}

fn print_usage() {
    println!("Usage: zero-npu-pdi-smoke <design.pdi> [{CONFIRM_FLAG}]");
    println!("Without {CONFIRM_FLAG}, this validates the fixture only and does not open the NPU.");
}

fn validate_pdi_fixture(pdi: &[u8]) -> io::Result<()> {
    if pdi.len() != EXPECTED_PDI_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("PDI size mismatch: expected {EXPECTED_PDI_BYTES}, got {}", pdi.len()),
        ));
    }
    if pdi.get(0x28..0x2c) != Some(&EXPECTED_PDI_ID_CODE.to_le_bytes()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "PDI id_code does not match the Phoenix fixture"));
    }
    if pdi.get(0x38..0x3c) != Some(EXPECTED_PDI_MARKER.as_slice()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "PDI marker does not match the Phoenix PPDI fixture"));
    }
    Ok(())
}

fn verify_host_identity() -> io::Result<()> {
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    if kernel.trim() != EXPECTED_KERNEL {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("kernel mismatch: expected {EXPECTED_KERNEL}, found {}", kernel.trim()),
        ));
    }

    let device_path = Path::new(SYSFS_DEVICE);
    let vendor = parse_hex_id(&fs::read_to_string(device_path.join("vendor"))?)?;
    let device = parse_hex_id(&fs::read_to_string(device_path.join("device"))?)?;
    let driver_path = fs::canonicalize(device_path.join("driver"))?;
    let driver = driver_path.file_name().and_then(|name| name.to_str()).unwrap_or_default();

    if vendor != EXPECTED_VENDOR || device != EXPECTED_DEVICE || driver != EXPECTED_DRIVER {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("NPU identity mismatch: found {vendor:04x}:{device:04x} bound to {driver}"),
        ));
    }
    Ok(())
}

fn parse_hex_id(value: &str) -> io::Result<u16> {
    u16::from_str_radix(value.trim().trim_start_matches("0x"), 16)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn verify_memlock_limit() -> io::Result<()> {
    let mut limit = MaybeUninit::<RLimit>::uninit();
    // SAFETY: getrlimit writes one RLimit value to the valid output pointer.
    let result = unsafe { getrlimit(RLIMIT_MEMLOCK, limit.as_mut_ptr()) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful getrlimit initialized the output value.
    let limit = unsafe { limit.assume_init() };
    if limit.current != u64::MAX && limit.current < HEAP_SIZE as u64 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "RLIMIT_MEMLOCK is {} bytes; this test requires at least {} bytes. No limit changes will be made.",
                limit.current, HEAP_SIZE
            ),
        ));
    }
    Ok(())
}

fn query_metadata(fd: RawFd) -> io::Result<AieMetadata> {
    let mut metadata = AieMetadata::default();
    let mut request = GetInfo {
        param: DRM_AMDXDNA_QUERY_AIE_METADATA,
        buffer_size: size_of::<AieMetadata>() as u32,
        buffer: (&mut metadata as *mut AieMetadata) as usize as u64,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_GET_INFO, &mut request, "GET_INFO(AIE_METADATA)")?;
    Ok(metadata)
}

fn derive_phoenix_num_tiles(metadata: &AieMetadata) -> io::Result<u32> {
    if metadata.cols != 5 || metadata.core.row_count != 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "metadata geometry mismatch for the npu1_4col fixture: expected 5 total columns and 4 core rows, found {} columns and {} core rows",
                metadata.cols, metadata.core.row_count
            ),
        ));
    }
    let core_columns = u32::from(metadata.cols - 1);
    u32::from(metadata.core.row_count)
        .checked_mul(core_columns)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "tile count overflow"))
}

fn create_bo(fd: RawFd, size: u64, bo_type: u32) -> io::Result<u32> {
    let mut request = CreateBo {
        flags: 0,
        vaddr: 0,
        size,
        bo_type,
        handle: INVALID_HANDLE,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_CREATE_BO, &mut request, "CREATE_BO")?;
    if request.handle == INVALID_HANDLE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "CREATE_BO returned an invalid handle"));
    }
    Ok(request.handle)
}

fn get_bo_info(fd: RawFd, handle: u32) -> io::Result<GetBoInfo> {
    let mut request = GetBoInfo {
        ext: 0,
        ext_flags: 0,
        handle,
        pad: 0,
        map_offset: 0,
        vaddr: 0,
        xdna_addr: 0,
    };
    ioctl_call(fd, DRM_IOCTL_AMDXDNA_GET_BO_INFO, &mut request, "GET_BO_INFO")?;
    Ok(request)
}

fn ioctl_call<T>(fd: RawFd, request: u64, argument: &mut T, operation: &str) -> io::Result<()> {
    // SAFETY: each call site supplies the exact repr(C) UAPI structure and
    // request number pinned to Linux v6.18.66 x86_64. The pointer remains live
    // for the duration of the synchronous ioctl call.
    let result = unsafe {
        ioctl(
            fd,
            request as c_ulong,
            argument as *mut T,
        )
    };
    if result < 0 {
        Err(io::Error::new(
            io::Error::last_os_error().kind(),
            format!("{operation}: {}", io::Error::last_os_error()),
        ))
    } else {
        Ok(())
    }
}

struct HeapMapping {
    parent: *mut c_void,
    parent_size: usize,
    mapped: *mut c_void,
    size: usize,
}

impl HeapMapping {
    fn new(fd: RawFd, map_offset: u64, size: usize) -> io::Result<Self> {
        if size != HEAP_SIZE || size % HEAP_ALIGNMENT != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "unexpected heap size/alignment"));
        }
        let offset = i64::try_from(map_offset)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "heap mmap offset exceeds off_t"))?;
        let parent_size = size
            .checked_mul(2)
            .and_then(|value| value.checked_sub(1))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "heap reservation size overflow"))?;

        // SAFETY: anonymous private reservation; no existing mapping is replaced.
        let parent = unsafe {
            mmap(
                ptr::null_mut(),
                parent_size,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if parent == map_failed() {
            return Err(io::Error::last_os_error());
        }

        let base = parent as usize;
        let aligned = match base.checked_add(HEAP_ALIGNMENT - 1) {
            Some(value) => value & !(HEAP_ALIGNMENT - 1),
            None => {
                // SAFETY: parent is a successful mapping of parent_size bytes.
                unsafe { munmap(parent, parent_size) };
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "heap address alignment overflow"));
            }
        };

        // SAFETY: aligned lies inside the reserved parent range. MAP_FIXED
        // replaces only that reserved subrange with the DEV_HEAP mapping.
        let mapped = unsafe {
            mmap(
                aligned as *mut c_void,
                size,
                PROT_READ | PROT_WRITE,
                MAP_SHARED | MAP_FIXED | MAP_LOCKED,
                fd,
                offset,
            )
        };
        if mapped == map_failed() {
            let error = io::Error::last_os_error();
            // SAFETY: parent remains the original valid reservation.
            unsafe { munmap(parent, parent_size) };
            return Err(error);
        }
        if mapped as usize % HEAP_ALIGNMENT != 0 {
            // SAFETY: both mappings are valid and owned by this constructor.
            unsafe {
                munmap(mapped, size);
                munmap(parent, parent_size);
            }
            return Err(io::Error::new(io::ErrorKind::InvalidData, "DEV_HEAP mapping is not 64 MiB aligned"));
        }

        Ok(Self {
            parent,
            parent_size,
            mapped,
            size,
        })
    }
}

impl Drop for HeapMapping {
    fn drop(&mut self) {
        // SAFETY: these are the two mappings created by HeapMapping::new.
        unsafe {
            munmap(self.mapped, self.size);
            munmap(self.parent, self.parent_size);
        }
    }
}

fn map_failed() -> *mut c_void {
    (-1isize) as *mut c_void
}

struct HardwareContext {
    fd: RawFd,
    handle: u32,
}

impl HardwareContext {
    fn destroy(&mut self) -> io::Result<()> {
        if self.handle == INVALID_HANDLE {
            return Ok(());
        }
        let mut request = DestroyHwctx {
            handle: self.handle,
            pad: 0,
        };
        ioctl_call(
            self.fd,
            DRM_IOCTL_AMDXDNA_DESTROY_HWCTX,
            &mut request,
            "DESTROY_HWCTX",
        )?;
        self.handle = INVALID_HANDLE;
        Ok(())
    }
}

impl Drop for HardwareContext {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE {
            let _ = self.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phoenix_npu1_four_column_fixture_maps_to_sixteen_core_tiles() {
        let mut metadata = AieMetadata::default();
        metadata.cols = 5;
        metadata.core.row_count = 4;
        assert_eq!(derive_phoenix_num_tiles(&metadata).unwrap(), 16);
    }

    #[test]
    fn rejects_unexpected_npu_geometry() {
        let mut metadata = AieMetadata::default();
        metadata.cols = 5;
        metadata.core.row_count = 3;
        assert!(derive_phoenix_num_tiles(&metadata).is_err());
    }

    #[test]
    fn validates_pdi_header_markers_and_size() {
        let mut pdi = vec![0u8; EXPECTED_PDI_BYTES];
        pdi[0x28..0x2c].copy_from_slice(&EXPECTED_PDI_ID_CODE.to_le_bytes());
        pdi[0x38..0x3c].copy_from_slice(EXPECTED_PDI_MARKER);
        assert!(validate_pdi_fixture(&pdi).is_ok());
        pdi[0x38] = 0;
        assert!(validate_pdi_fixture(&pdi).is_err());
    }

    #[test]
    fn cu_configuration_parameter_is_exactly_sixteen_bytes() {
        let param = CuConfigParam {
            header: CuConfigHeader {
                num_cus: 1,
                pad: [0; 3],
            },
            entry: CuConfigEntry {
                cu_bo: 7,
                cu_func: 0,
                pad: [0; 3],
            },
        };
        assert_eq!(size_of::<CuConfigParam>(), 16);
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&param as *const CuConfigParam) as *const u8,
                size_of::<CuConfigParam>(),
            )
        };
        assert_eq!(&bytes[0..2], &1u16.to_ne_bytes());
        assert_eq!(&bytes[8..12], &7u32.to_ne_bytes());
        assert_eq!(bytes[12], 0);
    }
}
