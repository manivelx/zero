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
use std::fs::OpenOptions;
use std::io;
use std::mem::{size_of, MaybeUninit};
use std::os::fd::{AsRawFd, RawFd};
use std::os::raw::{c_int, c_ulong, c_void};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr;

use zero_amdxdna_abi::sync::{plan_sync_bo, SyncDirection};
use zero_amdxdna_abi::uapi::{
    AieMetadata, ConfigHwctx, CreateBo, CreateHwctx, CuConfigEntry, CuConfigHeader, DestroyHwctx,
    GetBoInfo, GetInfo, QosInfo, AMDXDNA_BO_DEV, AMDXDNA_BO_DEV_HEAP, AMDXDNA_INVALID_ADDR,
    DRM_AMDXDNA_HWCTX_CONFIG_CU, DRM_AMDXDNA_QUERY_AIE_METADATA, DRM_IOCTL_AMDXDNA_CONFIG_HWCTX,
    DRM_IOCTL_AMDXDNA_CREATE_BO, DRM_IOCTL_AMDXDNA_CREATE_HWCTX, DRM_IOCTL_AMDXDNA_DESTROY_HWCTX,
    DRM_IOCTL_AMDXDNA_GET_BO_INFO, DRM_IOCTL_AMDXDNA_GET_INFO, DRM_IOCTL_AMDXDNA_SYNC_BO,
};

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("zero-npu-pdi-smoke currently supports Linux x86_64 only");

const DEVICE_NODE: &str = "/dev/accel/accel0";
const SYSFS_DEVICE: &str = "/sys/bus/pci/devices/0000:14:00.1";
const EXPECTED_KERNEL_BASE: &str = "6.18.66";
const EXPECTED_VENDOR: u16 = 0x1022;
const EXPECTED_DEVICE: u16 = 0x1502;
const EXPECTED_DRIVER: &str = "amdxdna";
const EXPECTED_PDI_BYTES: usize = 43_216;
const EXPECTED_PDI_SHA256: &str =
    "22fcdb16999da3cfdc76c9cb9c0d3ebbc30fcbdafef982e0259190a261b471c0";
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

extern "C" {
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
    println!("PDI SHA-256: {EXPECTED_PDI_SHA256}");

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
    if heap_info.map_offset == AMDXDNA_INVALID_ADDR || heap_info.map_offset % 4096 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "DEV_HEAP returned an invalid or unaligned mmap offset",
        )
        .into());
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
    ioctl_call(
        fd,
        DRM_IOCTL_AMDXDNA_CREATE_HWCTX,
        &mut create_context,
        "CREATE_HWCTX",
    )?;
    if create_context.handle == INVALID_HANDLE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "CREATE_HWCTX returned an invalid context handle",
        )
        .into());
    }
    let mut context = HardwareContext {
        fd,
        handle: create_context.handle,
    };
    println!("CREATE_HWCTX: context {}", context.handle);

    let pdi_handle = create_bo(fd, pdi.len() as u64, AMDXDNA_BO_DEV)?;
    let pdi_info = get_bo_info(fd, pdi_handle)?;
    if pdi_info.vaddr == 0 || pdi_info.vaddr == AMDXDNA_INVALID_ADDR {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "PDI DEV BO did not return a usable host mapping",
        )
        .into());
    }
    if pdi_info.xdna_addr == AMDXDNA_INVALID_ADDR || pdi_info.xdna_addr % (1 << 15) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "PDI DEV BO returned an invalid or unaligned XDNA address",
        )
        .into());
    }
    if !heap_mapping.contains(pdi_info.vaddr, pdi.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "PDI DEV BO host range is outside the mapped DEV_HEAP",
        )
        .into());
    }

    // SAFETY: GET_BO_INFO returned a host range wholly contained in the live
    // DEV_HEAP mapping; the PDI allocation is at least pdi.len() bytes.
    unsafe {
        ptr::copy_nonoverlapping(pdi.as_ptr(), pdi_info.vaddr as usize as *mut u8, pdi.len());
    }

    let mut sync = plan_sync_bo(
        pdi_handle,
        SyncDirection::HostToDevice,
        pdi.len() as u64,
        0,
        pdi.len() as u64,
    )?;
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
    ioctl_call(
        fd,
        DRM_IOCTL_AMDXDNA_CONFIG_HWCTX,
        &mut config,
        "CONFIG_HWCTX(CU)",
    )?;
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
            format!(
                "PDI size mismatch: expected {EXPECTED_PDI_BYTES}, got {}",
                pdi.len()
            ),
        ));
    }
    let actual_hash = sha256_hex(pdi);
    if actual_hash != EXPECTED_PDI_SHA256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("PDI SHA-256 mismatch: expected {EXPECTED_PDI_SHA256}, got {actual_hash}"),
        ));
    }
    Ok(())
}

fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state = [
        0x6a09e667_u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((input.len() + 72) & !63);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut words = [0_u32; 64];
        for (index, word) in words[..16].iter_mut().enumerate() {
            let offset = index * 4;
            *word = u32::from_be_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }
        for index in 16..64 {
            let x = words[index - 15];
            let y = words[index - 2];
            let sigma0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let sigma1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            words[index] = words[index - 16]
                .wrapping_add(sigma0)
                .wrapping_add(words[index - 7])
                .wrapping_add(sigma1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut output = String::with_capacity(64);
    for word in state {
        output.push_str(&format!("{word:08x}"));
    }
    output
}

fn is_compatible_kernel_release(release: &str) -> bool {
    let mut components = release.split('-');
    components.next() == Some(EXPECTED_KERNEL_BASE)
        && components.next().is_some_and(|revision| {
            !revision.is_empty() && revision.bytes().all(|byte| byte.is_ascii_digit())
        })
        && components.next() == Some("cachyos")
        && components.next() == Some("lts")
        && components.next().is_none()
}

fn verify_host_identity() -> io::Result<()> {
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let kernel = kernel.trim();
    if !is_compatible_kernel_release(kernel) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "kernel mismatch: expected {EXPECTED_KERNEL_BASE}-<revision>-cachyos-lts, found {kernel}"
            ),
        ));
    }

    let device_path = Path::new(SYSFS_DEVICE);
    let accel_device = fs::canonicalize("/sys/class/accel/accel0/device")?;
    if accel_device.file_name().and_then(|name| name.to_str()) != Some("0000:14:00.1") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "accel0 does not resolve to the expected Phoenix PCI function",
        ));
    }
    let vendor = parse_hex_id(&fs::read_to_string(device_path.join("vendor"))?)?;
    let device = parse_hex_id(&fs::read_to_string(device_path.join("device"))?)?;
    let driver_path = fs::canonicalize(device_path.join("driver"))?;
    let driver = driver_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();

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
    ioctl_call(
        fd,
        DRM_IOCTL_AMDXDNA_GET_INFO,
        &mut request,
        "GET_INFO(AIE_METADATA)",
    )?;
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
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "CREATE_BO returned an invalid handle",
        ));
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
    ioctl_call(
        fd,
        DRM_IOCTL_AMDXDNA_GET_BO_INFO,
        &mut request,
        "GET_BO_INFO",
    )?;
    Ok(request)
}

fn ioctl_call<T>(fd: RawFd, request: u64, argument: &mut T, operation: &str) -> io::Result<()> {
    // SAFETY: each call site supplies the exact repr(C) UAPI structure and
    // request number pinned to Linux v6.18.66 x86_64. The pointer remains live
    // for the duration of the synchronous ioctl call.
    let result = unsafe { ioctl(fd, request as c_ulong, argument as *mut T) };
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
    fn contains(&self, address: u64, length: usize) -> bool {
        let Ok(start) = usize::try_from(address) else {
            return false;
        };
        let Some(end) = start.checked_add(length) else {
            return false;
        };
        let Some(mapping_end) = (self.mapped as usize).checked_add(self.size) else {
            return false;
        };
        start >= self.mapped as usize && end <= mapping_end
    }

    fn new(fd: RawFd, map_offset: u64, size: usize) -> io::Result<Self> {
        if size != HEAP_SIZE || size % HEAP_ALIGNMENT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unexpected heap size/alignment",
            ));
        }
        let offset = i64::try_from(map_offset).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "heap mmap offset exceeds off_t",
            )
        })?;
        let parent_size = size
            .checked_mul(2)
            .and_then(|value| value.checked_sub(1))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "heap reservation size overflow",
                )
            })?;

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
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "heap address alignment overflow",
                ));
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
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "DEV_HEAP mapping is not 64 MiB aligned",
            ));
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
    use zero_amdxdna_abi::uapi::AieTileMetadata;

    #[test]
    fn accepts_compatible_cachyos_lts_rebuilds() {
        assert!(is_compatible_kernel_release("6.18.66-1-cachyos-lts"));
        assert!(is_compatible_kernel_release("6.18.66-2-cachyos-lts"));
        assert!(is_compatible_kernel_release("6.18.66-123-cachyos-lts"));
    }

    #[test]
    fn rejects_unverified_kernel_families_and_versions() {
        assert!(!is_compatible_kernel_release("6.18.65-2-cachyos-lts"));
        assert!(!is_compatible_kernel_release("6.18.66-cachyos-lts"));
        assert!(!is_compatible_kernel_release("6.18.66-2-cachyos-zen"));
        assert!(!is_compatible_kernel_release("6.18.66-2-generic"));
        assert!(!is_compatible_kernel_release("6.18.66-rc1-cachyos-lts"));
        assert!(!is_compatible_kernel_release("6.18.66-2-cachyos-lts-extra"));
    }

    #[test]
    fn phoenix_npu1_four_column_fixture_maps_to_sixteen_core_tiles() {
        let metadata = AieMetadata {
            cols: 5,
            core: AieTileMetadata {
                row_count: 4,
                ..AieTileMetadata::default()
            },
            ..AieMetadata::default()
        };
        assert_eq!(derive_phoenix_num_tiles(&metadata).unwrap(), 16);
    }

    #[test]
    fn rejects_unexpected_npu_geometry() {
        let metadata = AieMetadata {
            cols: 5,
            core: AieTileMetadata {
                row_count: 3,
                ..AieTileMetadata::default()
            },
            ..AieMetadata::default()
        };
        assert!(derive_phoenix_num_tiles(&metadata).is_err());
    }

    #[test]
    fn sha256_matches_standard_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_a_pdi_with_the_wrong_fixture_hash() {
        let pdi = vec![0u8; EXPECTED_PDI_BYTES];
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
        assert_eq!(param.header.num_cus, 1);
        assert_eq!(param.header.pad, [0; 3]);
        assert_eq!(param.entry.cu_bo, 7);
        assert_eq!(param.entry.cu_func, 0);
        assert_eq!(param.entry.pad, [0; 3]);
    }
}
