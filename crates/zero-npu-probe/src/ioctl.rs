use std::io;
use std::mem::size_of;
use std::os::fd::RawFd;
use std::os::raw::{c_int, c_ulong};

use zero_amdxdna_abi::uapi::{
    AieMetadata, GetInfo, DRM_IOCTL_AMDXDNA_GET_INFO, DRM_AMDXDNA_QUERY_AIE_METADATA,
};

#[cfg(not(target_arch = "x86_64"))]
compile_error!("zero-npu-probe currently supports the x86_64 DRM ioctl ABI only");

const DRM_IOCTL_AMDXDNA_GET_INFO_REQUEST: c_ulong = DRM_IOCTL_AMDXDNA_GET_INFO as c_ulong;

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

    // SAFETY: The request number and GetInfo layout are pinned to the Linux
    // v6.18.66 x86_64 amdxdna UAPI. The output buffer is a live, correctly sized
    // repr(C) value for the duration of the ioctl call.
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
    query(fd, DRM_AMDXDNA_QUERY_AIE_METADATA)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_info_ioctl_number_matches_linux_6_18_66_x86_64_drm_uapi() {
        assert_eq!(DRM_IOCTL_AMDXDNA_GET_INFO_REQUEST as u32, 0xC010_6447);
    }

    #[test]
    fn metadata_query_parameter_matches_linux_6_18_66_uapi() {
        assert_eq!(DRM_AMDXDNA_QUERY_AIE_METADATA, 1);
    }
}
