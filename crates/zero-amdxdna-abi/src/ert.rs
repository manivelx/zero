//! Source-private NPU1 ERT packet definitions from Linux v6.18.66:
//! drivers/accel/amdxdna/amdxdna_ctx.h
//!
//! These are driver-internal packet definitions, not stable UAPI. They are
//! recorded for host-side modelling only; no packet builder or submit path is
//! enabled by this module.

use std::mem::size_of;

pub const ERT_CMD_CHAIN_OPCODE: u32 = 19;
pub const ERT_START_NPU_OPCODE: u32 = 20;

pub const CMD_STATE_SHIFT: u32 = 0;
pub const CMD_STATE_MASK: u32 = 0x0f << CMD_STATE_SHIFT;
pub const CMD_EXTRA_CU_MASK_SHIFT: u32 = 10;
pub const CMD_EXTRA_CU_MASK_MASK: u32 = 0x03 << CMD_EXTRA_CU_MASK_SHIFT;
pub const CMD_COUNT_SHIFT: u32 = 12;
pub const CMD_COUNT_MASK: u32 = 0x7ff << CMD_COUNT_SHIFT;
pub const CMD_OPCODE_SHIFT: u32 = 23;
pub const CMD_OPCODE_MASK: u32 = 0x1f << CMD_OPCODE_SHIFT;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartNpuPrefix {
    pub instruction_buffer: u64,
    pub instruction_size_bytes: u32,
    pub property_count: u32,
}

const _: [(); 16] = [(); size_of::<StartNpuPrefix>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ert_opcodes_match_linux_6_18_66_driver_header() {
        assert_eq!(ERT_CMD_CHAIN_OPCODE, 19);
        assert_eq!(ERT_START_NPU_OPCODE, 20);
    }

    #[test]
    fn ert_header_fields_do_not_overlap() {
        assert_eq!(CMD_STATE_MASK & CMD_EXTRA_CU_MASK_MASK, 0);
        assert_eq!(CMD_EXTRA_CU_MASK_MASK & CMD_COUNT_MASK, 0);
        assert_eq!(CMD_COUNT_MASK & CMD_OPCODE_MASK, 0);
        assert_eq!(CMD_OPCODE_MASK & CMD_STATE_MASK, 0);
        assert_eq!(size_of::<StartNpuPrefix>(), 16);
    }
}
