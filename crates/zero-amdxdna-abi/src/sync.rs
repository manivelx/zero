#![forbid(unsafe_code)]

//! Host-only planning for AMD XDNA buffer cache synchronisation.
//!
//! The range rules mirror Linux v6.18.66 amdxdna_gem.c. This module does not
//! issue SYNC_BO ioctls or perform cache maintenance.

use crate::uapi::SyncBo;

/// Linux v6.18.66 UAPI direction value: host data is made visible to the device.
pub const SYNC_DIRECT_TO_DEVICE: u32 = 0;
/// Linux v6.18.66 UAPI direction value: device data is made visible to the host.
pub const SYNC_DIRECT_FROM_DEVICE: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncDirection {
    HostToDevice,
    DeviceToHost,
}

impl SyncDirection {
    pub const fn as_uapi(self) -> u32 {
        match self {
            Self::HostToDevice => SYNC_DIRECT_TO_DEVICE,
            Self::DeviceToHost => SYNC_DIRECT_FROM_DEVICE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncPlanError {
    InvalidDirection,
    OffsetOutsideBuffer,
    RangeOverflow,
}

impl std::fmt::Display for SyncPlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDirection => write!(f, "unsupported SYNC_BO direction"),
            Self::OffsetOutsideBuffer => write!(f, "SYNC_BO offset is outside the buffer"),
            Self::RangeOverflow => write!(f, "SYNC_BO offset plus size overflows u64"),
        }
    }
}

impl std::error::Error for SyncPlanError {}

/// Build a checked SYNC_BO request without issuing it.
///
/// Linux v6.18.66 rejects offset >= BO size and arithmetic overflow, then
/// clamps a range extending past the BO to the end of the allocation. A zero
/// size is accepted as a no-op after the offset check.
///
/// The pinned driver's SYNC_BO implementation currently performs the same
/// cache-flush operation for both direction values; the direction is retained
/// here for UAPI compatibility, not as a claim of distinct kernel behaviour.
pub fn plan_sync_bo(
    handle: u32,
    direction: SyncDirection,
    bo_size_bytes: u64,
    offset_bytes: u64,
    requested_size_bytes: u64,
) -> Result<SyncBo, SyncPlanError> {
    if bo_size_bytes == 0 || offset_bytes >= bo_size_bytes {
        return Err(SyncPlanError::OffsetOutsideBuffer);
    }

    let requested_end = offset_bytes
        .checked_add(requested_size_bytes)
        .ok_or(SyncPlanError::RangeOverflow)?;
    let effective_end = requested_end.min(bo_size_bytes);

    Ok(SyncBo {
        handle,
        direction: direction.as_uapi(),
        offset: offset_bytes,
        size: effective_end - offset_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_exact_range_and_preserves_direction_value() {
        let request = plan_sync_bo(7, SyncDirection::HostToDevice, 4096, 512, 1024).unwrap();
        assert_eq!(
            request,
            SyncBo {
                handle: 7,
                direction: SYNC_DIRECT_TO_DEVICE,
                offset: 512,
                size: 1024,
            }
        );

        let output = plan_sync_bo(8, SyncDirection::DeviceToHost, 4096, 0, 4096).unwrap();
        assert_eq!(output.direction, SYNC_DIRECT_FROM_DEVICE);
        assert_eq!(output.size, 4096);
    }

    #[test]
    fn clamps_range_to_buffer_end_like_pinned_kernel() {
        let request = plan_sync_bo(3, SyncDirection::DeviceToHost, 4096, 3072, 2048).unwrap();
        assert_eq!(request.offset, 3072);
        assert_eq!(request.size, 1024);
    }

    #[test]
    fn accepts_zero_length_as_noop_when_offset_is_valid() {
        let request = plan_sync_bo(3, SyncDirection::HostToDevice, 4096, 4095, 0).unwrap();
        assert_eq!(request.size, 0);
    }

    #[test]
    fn rejects_offset_at_or_beyond_buffer_end() {
        assert_eq!(
            plan_sync_bo(1, SyncDirection::HostToDevice, 4096, 4096, 0),
            Err(SyncPlanError::OffsetOutsideBuffer)
        );
        assert_eq!(
            plan_sync_bo(1, SyncDirection::HostToDevice, 4096, 4097, 1),
            Err(SyncPlanError::OffsetOutsideBuffer)
        );
        assert_eq!(
            plan_sync_bo(1, SyncDirection::HostToDevice, 0, 0, 0),
            Err(SyncPlanError::OffsetOutsideBuffer)
        );
    }

    #[test]
    fn rejects_offset_and_size_overflow() {
        assert_eq!(
            plan_sync_bo(1, SyncDirection::HostToDevice, u64::MAX, u64::MAX - 1, 4),
            Err(SyncPlanError::RangeOverflow)
        );
    }
}
