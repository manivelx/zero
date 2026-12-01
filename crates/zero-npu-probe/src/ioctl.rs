use std::io;
use std::mem::size_of;
use std::os::fd::RawFd;
use std::os::raw::{c_int, c_ulong};

const IOC_READ: u32 = 2;
const IOC_WRITE: u32 = 1;
const DRM_IOCTL_TYPE: u32 = b'd' as u32;
const DRM_COMMAND_BASE: u32 = 0x40;
const DRM_AMDXDNA_GET_INFO: u32 = 7;

const QUERY_AIE_METADATA: u32 = 1;
const QUERY_FIRMWARE_VERSION: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GetInfo {
    param: u32,
    buffer_size: u32,
    buffer: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AieVersion {
    pub major: u32,
    pub minor: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AieTileMetadata {
    pub row_count: u16,
    pub row_start: u16,
    pub dma_channel_count: u16,
    pub lock_count: u16,
    pub event_reg_count: u16,
    pub padding: [u16; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AieMetadata {
    pub column_size: u32,
    pub columns: u16,
    pub rows: u16,
    pub version: AieVersion,
    pub core: AieTileMetadata,
    pub memory: AieTileMetadata,
    pub shim: AieTileMetadata,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct FirmwareVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub build: u32,
}

const _: [(); 16] = [(); size_of::<GetInfo>()];
const _: [(); 8] = [(); size_of::<AieVersion>()];
const _: [(); 16] = [(); size_of::<AieTileMetadata>()];
const _: [(); 64] = [(); size_of::<AieMetadata>()];
const _: [(); 16] = [(); size_of::<FirmwareVersion>()];

const fn ioc(direction: u32, kind: u32, number: u32, size: usize) -> u32 {
    (direction << 30) | ((size as u32) << 16) | (kind << 8) | number
}

const fn drm_iowr(number: u32, size: usize) -> c_ulong {
    ioc(IOC_READ | IOC_WRITE, DRM_IOCTL_TYPE, number, size) as c_ulong
}

const DRM_IOCTL_AMDXDNA_GET_INFO_REQUEST: c_ulong =
    drm_iowr(DRM_COMMAND_BASE + DRM_AMDXDNA_GET_INFO, size_of::<GetInfo>());

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

fn query<T: Default>(fd: RawFd, parameter: u32) -> io::Result<T> {
    let mut output = T::default();
    let buffer_size = u32::try_from(size_of::<T>())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "query buffer is too large"))?;

    let mut request = GetInfo {
        param: parameter,
        buffer_size,
        buffer: (&mut output as *mut T) as usize as u64,
    };

    // SAFETY: The request number and GetInfo layout match the pinned Linux
    // v6.18.65 UAPI. The output buffer is a live, correctly sized repr(C)
    // value for the duration of the ioctl call.
    let result = unsafe {
        ioctl(
            fd,
            DRM_IOCTL_AMDXDNA_GET_INFO_REQUEST,
            &mut request as *mut GetInfo,
        )
    };

    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(output)
    }
}

/// Query cached AIE geometry/metadata. The kernel GET_INFO handler may
/// temporarily resume the NPU before returning this information.
pub fn query_aie_metadata(fd: RawFd) -> io::Result<AieMetadata> {
    query(fd, QUERY_AIE_METADATA)
}

/// Query the firmware version. This also passes through the kernel GET_INFO
/// power-management path and may temporarily resume the NPU.
pub fn query_firmware_version(fd: RawFd) -> io::Result<FirmwareVersion> {
    query(fd, QUERY_FIRMWARE_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uapi_struct_sizes_match_linux_6_18_65() {
        assert_eq!(size_of::<GetInfo>(), 16);
        assert_eq!(size_of::<AieVersion>(), 8);
        assert_eq!(size_of::<AieTileMetadata>(), 16);
        assert_eq!(size_of::<AieMetadata>(), 64);
        assert_eq!(size_of::<FirmwareVersion>(), 16);
    }

    #[test]
    fn get_info_ioctl_number_matches_x86_64_drm_uapi() {
        assert_eq!(DRM_IOCTL_AMDXDNA_GET_INFO_REQUEST as u32, 0xC010_6447);
    }

    #[test]
    fn query_parameter_ids_match_linux_6_18_65() {
        assert_eq!(QUERY_AIE_METADATA, 1);
        assert_eq!(QUERY_FIRMWARE_VERSION, 8);
    }
}
