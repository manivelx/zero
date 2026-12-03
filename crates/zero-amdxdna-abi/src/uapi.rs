//! AMD XDNA UAPI declarations from Linux v6.18.66:
//! include/uapi/drm/amdxdna_accel.h
//!
//! Fixed-width pointer fields are represented as u64 because this crate is
//! intentionally limited to the Linux x86_64 userspace ABI. These declarations
//! are not a promise of compatibility with other kernel versions or platforms.

use std::mem::{align_of, size_of};

pub const DRM_COMMAND_BASE: u32 = 0x40;
pub const DRM_AMDXDNA_CREATE_HWCTX: u32 = 0;
pub const DRM_AMDXDNA_DESTROY_HWCTX: u32 = 1;
pub const DRM_AMDXDNA_CONFIG_HWCTX: u32 = 2;
pub const DRM_AMDXDNA_CREATE_BO: u32 = 3;
pub const DRM_AMDXDNA_GET_BO_INFO: u32 = 4;
pub const DRM_AMDXDNA_SYNC_BO: u32 = 5;
pub const DRM_AMDXDNA_EXEC_CMD: u32 = 6;
pub const DRM_AMDXDNA_GET_INFO: u32 = 7;

pub const AMDXDNA_BO_INVALID: u32 = 0;
pub const AMDXDNA_BO_SHMEM: u32 = 1;
pub const AMDXDNA_BO_DEV_HEAP: u32 = 2;
pub const AMDXDNA_BO_DEV: u32 = 3;
pub const AMDXDNA_BO_CMD: u32 = 4;

pub const DRM_AMDXDNA_HWCTX_CONFIG_CU: u32 = 0;
pub const AMDXDNA_CMD_SUBMIT_EXEC_BUF: u32 = 0;
pub const DRM_AMDXDNA_QUERY_AIE_METADATA: u32 = 1;
pub const DRM_AMDXDNA_QUERY_HW_CONTEXTS: u32 = 5;
pub const AMDXDNA_INVALID_ADDR: u64 = u64::MAX;

const IOC_READ_WRITE: u64 = 3;
const DRM_IOCTL_TYPE: u64 = b'd' as u64;

const fn drm_iowr(command: u32, size: usize) -> u64 {
    (IOC_READ_WRITE << 30) | ((size as u64) << 16) | (DRM_IOCTL_TYPE << 8) | command as u64
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QosInfo {
    pub gops: u32,
    pub fps: u32,
    pub dma_bandwidth: u32,
    pub latency: u32,
    pub frame_exec_time: u32,
    pub priority: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CreateHwctx {
    pub ext: u64,
    pub ext_flags: u64,
    pub qos_p: u64,
    pub umq_bo: u32,
    pub log_buf_bo: u32,
    pub max_opc: u32,
    pub num_tiles: u32,
    pub mem_size: u32,
    pub umq_doorbell: u32,
    pub handle: u32,
    pub syncobj_handle: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DestroyHwctx {
    pub handle: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CuConfigEntry {
    pub cu_bo: u32,
    pub cu_func: u8,
    pub pad: [u8; 3],
}

/// Fixed header preceding the flexible CU-config entry array.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CuConfigHeader {
    pub num_cus: u16,
    pub pad: [u16; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConfigHwctx {
    pub handle: u32,
    pub param_type: u32,
    pub param_val: u64,
    pub param_val_size: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CreateBo {
    pub flags: u64,
    pub vaddr: u64,
    pub size: u64,
    pub bo_type: u32,
    pub handle: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GetBoInfo {
    pub ext: u64,
    pub ext_flags: u64,
    pub handle: u32,
    pub pad: u32,
    pub map_offset: u64,
    pub vaddr: u64,
    pub xdna_addr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncBo {
    pub handle: u32,
    pub direction: u32,
    pub offset: u64,
    pub size: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExecCmd {
    pub ext: u64,
    pub ext_flags: u64,
    pub hwctx: u32,
    pub command_type: u32,
    pub cmd_handles: u64,
    pub args: u64,
    pub cmd_count: u32,
    pub arg_count: u32,
    pub seq: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GetInfo {
    pub param: u32,
    pub buffer_size: u32,
    pub buffer: u64,
}

/// Read-only firmware/runtime counters for one hardware context.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueryHwctx {
    pub context_id: u32,
    pub start_col: u32,
    pub num_col: u32,
    pub pad: u32,
    pub pid: i64,
    pub command_submissions: u64,
    pub command_completions: u64,
    pub migrations: u64,
    pub preemptions: u64,
    pub errors: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AieVersion {
    pub major: u32,
    pub minor: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AieTileMetadata {
    pub row_count: u16,
    pub row_start: u16,
    pub dma_channel_count: u16,
    pub lock_count: u16,
    pub event_reg_count: u16,
    pub pad: [u16; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AieMetadata {
    pub col_size: u32,
    pub cols: u16,
    pub rows: u16,
    pub version: AieVersion,
    pub core: AieTileMetadata,
    pub mem: AieTileMetadata,
    pub shim: AieTileMetadata,
}

pub const DRM_IOCTL_AMDXDNA_CREATE_HWCTX: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_CREATE_HWCTX,
    size_of::<CreateHwctx>(),
);
pub const DRM_IOCTL_AMDXDNA_DESTROY_HWCTX: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_DESTROY_HWCTX,
    size_of::<DestroyHwctx>(),
);
pub const DRM_IOCTL_AMDXDNA_CONFIG_HWCTX: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_CONFIG_HWCTX,
    size_of::<ConfigHwctx>(),
);
pub const DRM_IOCTL_AMDXDNA_CREATE_BO: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_CREATE_BO,
    size_of::<CreateBo>(),
);
pub const DRM_IOCTL_AMDXDNA_GET_BO_INFO: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_GET_BO_INFO,
    size_of::<GetBoInfo>(),
);
pub const DRM_IOCTL_AMDXDNA_SYNC_BO: u64 =
    drm_iowr(DRM_COMMAND_BASE + DRM_AMDXDNA_SYNC_BO, size_of::<SyncBo>());
pub const DRM_IOCTL_AMDXDNA_EXEC_CMD: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_EXEC_CMD,
    size_of::<ExecCmd>(),
);
pub const DRM_IOCTL_AMDXDNA_GET_INFO: u64 = drm_iowr(
    DRM_COMMAND_BASE + DRM_AMDXDNA_GET_INFO,
    size_of::<GetInfo>(),
);

// Compile-time guards against accidental layout drift on the supported ABI.
const _: [(); 24] = [(); size_of::<QosInfo>()];
const _: [(); 56] = [(); size_of::<CreateHwctx>()];
const _: [(); 8] = [(); size_of::<DestroyHwctx>()];
const _: [(); 8] = [(); size_of::<CuConfigEntry>()];
const _: [(); 8] = [(); size_of::<CuConfigHeader>()];
const _: [(); 24] = [(); size_of::<ConfigHwctx>()];
const _: [(); 32] = [(); size_of::<CreateBo>()];
const _: [(); 48] = [(); size_of::<GetBoInfo>()];
const _: [(); 24] = [(); size_of::<SyncBo>()];
const _: [(); 56] = [(); size_of::<ExecCmd>()];
const _: [(); 16] = [(); size_of::<GetInfo>()];
const _: [(); 8] = [(); size_of::<AieVersion>()];
const _: [(); 16] = [(); size_of::<AieTileMetadata>()];
const _: [(); 64] = [(); size_of::<AieMetadata>()];
const _: [(); 64] = [(); size_of::<QueryHwctx>()];
const _: [(); 8] = [(); align_of::<CreateHwctx>()];
const _: [(); 8] = [(); align_of::<ExecCmd>()];
const _: [(); 8] = [(); align_of::<GetInfo>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uapi_structure_sizes_match_linux_6_18_66_x86_64() {
        assert_eq!(size_of::<QosInfo>(), 24);
        assert_eq!(size_of::<CreateHwctx>(), 56);
        assert_eq!(size_of::<DestroyHwctx>(), 8);
        assert_eq!(size_of::<CuConfigEntry>(), 8);
        assert_eq!(size_of::<CuConfigHeader>(), 8);
        assert_eq!(size_of::<ConfigHwctx>(), 24);
        assert_eq!(size_of::<CreateBo>(), 32);
        assert_eq!(size_of::<GetBoInfo>(), 48);
        assert_eq!(size_of::<SyncBo>(), 24);
        assert_eq!(size_of::<ExecCmd>(), 56);
        assert_eq!(size_of::<GetInfo>(), 16);
        assert_eq!(size_of::<AieVersion>(), 8);
        assert_eq!(size_of::<AieTileMetadata>(), 16);
        assert_eq!(size_of::<AieMetadata>(), 64);
        assert_eq!(size_of::<QueryHwctx>(), 64);
    }

    #[test]
    fn ioctl_request_numbers_match_linux_6_18_66_x86_64() {
        assert_eq!(DRM_IOCTL_AMDXDNA_CREATE_HWCTX, 0xC038_6440);
        assert_eq!(DRM_IOCTL_AMDXDNA_DESTROY_HWCTX, 0xC008_6441);
        assert_eq!(DRM_IOCTL_AMDXDNA_CONFIG_HWCTX, 0xC018_6442);
        assert_eq!(DRM_IOCTL_AMDXDNA_CREATE_BO, 0xC020_6443);
        assert_eq!(DRM_IOCTL_AMDXDNA_GET_BO_INFO, 0xC030_6444);
        assert_eq!(DRM_IOCTL_AMDXDNA_SYNC_BO, 0xC018_6445);
        assert_eq!(DRM_IOCTL_AMDXDNA_EXEC_CMD, 0xC038_6446);
        assert_eq!(DRM_IOCTL_AMDXDNA_GET_INFO, 0xC010_6447);
    }

    #[test]
    fn enum_values_match_linux_6_18_66_uapi() {
        assert_eq!(AMDXDNA_BO_SHMEM, 1);
        assert_eq!(AMDXDNA_BO_DEV_HEAP, 2);
        assert_eq!(AMDXDNA_BO_DEV, 3);
        assert_eq!(AMDXDNA_BO_CMD, 4);
        assert_eq!(DRM_AMDXDNA_HWCTX_CONFIG_CU, 0);
        assert_eq!(AMDXDNA_CMD_SUBMIT_EXEC_BUF, 0);
        assert_eq!(DRM_AMDXDNA_QUERY_AIE_METADATA, 1);
        assert_eq!(DRM_AMDXDNA_QUERY_HW_CONTEXTS, 5);
        assert_eq!(AMDXDNA_INVALID_ADDR, u64::MAX);
    }
}
