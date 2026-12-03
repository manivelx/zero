//! Source-private NPU1 ERT packet definitions and validation limits from
//! Linux v6.18.66 amdxdna driver sources.
//!
//! ERT fields and limits are driver-private, not stable UAPI. This module is a
//! host-side structural validator only; it does not build packets, open the
//! accelerator, issue ioctls, or submit work.

use std::mem::size_of;

pub const ERT_START_CU_OPCODE: u32 = 0;
pub const ERT_CMD_CHAIN_OPCODE: u32 = 19;
pub const ERT_START_NPU_OPCODE: u32 = 20;
pub const ERT_CMD_STATE_NEW: u32 = 1;

pub const CMD_STATE_SHIFT: u32 = 0;
pub const CMD_STATE_MASK: u32 = 0x0f << CMD_STATE_SHIFT;
pub const CMD_EXTRA_CU_MASK_SHIFT: u32 = 10;
pub const CMD_EXTRA_CU_MASK_MASK: u32 = 0x03 << CMD_EXTRA_CU_MASK_SHIFT;
pub const CMD_COUNT_SHIFT: u32 = 12;
pub const CMD_COUNT_MASK: u32 = 0x7ff << CMD_COUNT_SHIFT;
pub const CMD_OPCODE_SHIFT: u32 = 23;
pub const CMD_OPCODE_MASK: u32 = 0x1f << CMD_OPCODE_SHIFT;
pub const CMD_HEADER_DEFINED_MASK: u32 =
    CMD_STATE_MASK | CMD_EXTRA_CU_MASK_MASK | CMD_COUNT_MASK | CMD_OPCODE_MASK;

pub const MAX_EXEC_ARG_BO_COUNT: u32 = 4095;
pub const MAX_EXEC_COMMAND_BO_COUNT: u32 = 1;
pub const MAX_CONFIGURED_CUS: u32 = 32;
pub const MAX_USER_COMMAND_BO_BYTES: usize = 32 * 1024;
pub const ERT_START_CU_FIXED_PAYLOAD_WORDS: usize = 19;
pub const ERT_START_CU_FIXED_PAYLOAD_BYTES: usize =
    ERT_START_CU_FIXED_PAYLOAD_WORDS * size_of::<u32>();
pub const ERT_START_NPU_ARGUMENT_WORDS: usize = 35;
pub const ERT_START_NPU_MIN_PAYLOAD_BYTES: usize =
    16 + ERT_START_NPU_ARGUMENT_WORDS * size_of::<u32>();
pub const ERT_COUNT_MAX_WORDS: usize = 0x7ff;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartNpuPrefix {
    pub instruction_buffer: u64,
    pub instruction_size_bytes: u32,
    pub property_count: u32,
}

const _: [(); 16] = [(); size_of::<StartNpuPrefix>()];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartCuPacketInfo {
    pub cu_index: u32,
    pub payload_bytes: usize,
    pub command_bytes: usize,
    pub fixed_copy_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartCuValidationError {
    CommandBufferTooSmall,
    CommandBufferTooLarge,
    ReservedHeaderBitsSet,
    WrongOpcode,
    ExtraCuMasksUnsupported,
    InvalidConfiguredCuCount,
    InvalidWordCount,
    TruncatedCommand,
    TruncatedFixedPayload,
    InvalidCuMask,
    CuIndexOutOfRange,
    PayloadTooLarge,
    NonZeroFixedCopyPadding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartNpuPacketInfo {
    pub cu_index: u32,
    pub instruction_buffer: u64,
    pub instruction_size_bytes: u32,
    pub property_count: u32,
    pub command_bytes: usize,
    pub payload_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceBufferRange {
    pub base_address: u64,
    pub size_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartNpuValidationError {
    CommandBufferTooSmall,
    CommandBufferTooLarge,
    ReservedHeaderBitsSet,
    WrongOpcode,
    ExtraCuMasksUnsupported,
    InvalidConfiguredCuCount,
    InvalidWordCount,
    TruncatedCommand,
    InvalidCuMask,
    CuIndexOutOfRange,
    PayloadLengthMismatch,
    ZeroInstructionBuffer,
    ZeroInstructionSize,
    PropertyCountTooLarge,
    InvalidDeviceBufferRange,
    InstructionBufferRangeOverflow,
    InstructionBufferNotPinned,
}

/// Validate the fixed-copy shape of an ERT_START_CU command consumed by the
/// pinned 6.18.66 AIE2 driver. The command BO slice must cover the full mapped
/// BO, not merely the number of words declared in the header.
///
/// The driver copies 19 u32 words (76 bytes) after the CU-mask word even when
/// the ERT count declares fewer bytes. Any undeclared tail read by that fixed
/// copy must therefore be present and zero-filled.
pub fn validate_start_cu_packet(
    command_bo: &[u8],
    configured_cu_count: u32,
) -> Result<StartCuPacketInfo, StartCuValidationError> {
    if command_bo.len() < size_of::<u32>() {
        return Err(StartCuValidationError::CommandBufferTooSmall);
    }
    if command_bo.len() > MAX_USER_COMMAND_BO_BYTES {
        return Err(StartCuValidationError::CommandBufferTooLarge);
    }
    if configured_cu_count == 0 || configured_cu_count > MAX_CONFIGURED_CUS {
        return Err(StartCuValidationError::InvalidConfiguredCuCount);
    }

    let header = read_u32(command_bo, 0).map_err(|_| StartCuValidationError::TruncatedCommand)?;
    if header & !CMD_HEADER_DEFINED_MASK != 0 {
        return Err(StartCuValidationError::ReservedHeaderBitsSet);
    }
    let opcode = (header & CMD_OPCODE_MASK) >> CMD_OPCODE_SHIFT;
    if opcode != ERT_START_CU_OPCODE {
        return Err(StartCuValidationError::WrongOpcode);
    }
    let extra_cu_masks = (header & CMD_EXTRA_CU_MASK_MASK) >> CMD_EXTRA_CU_MASK_SHIFT;
    if extra_cu_masks != 0 {
        return Err(StartCuValidationError::ExtraCuMasksUnsupported);
    }

    let count_words = ((header & CMD_COUNT_MASK) >> CMD_COUNT_SHIFT) as usize;
    if count_words <= 1 || count_words > ERT_COUNT_MAX_WORDS {
        return Err(StartCuValidationError::InvalidWordCount);
    }
    let command_bytes = size_of::<u32>()
        .checked_add(
            count_words
                .checked_mul(size_of::<u32>())
                .ok_or(StartCuValidationError::InvalidWordCount)?,
        )
        .ok_or(StartCuValidationError::InvalidWordCount)?;
    if command_bytes > command_bo.len() {
        return Err(StartCuValidationError::TruncatedCommand);
    }

    let cu_mask = read_u32(command_bo, size_of::<u32>())
        .map_err(|_| StartCuValidationError::TruncatedCommand)?;
    if cu_mask.count_ones() != 1 {
        return Err(StartCuValidationError::InvalidCuMask);
    }
    let cu_index = cu_mask.trailing_zeros();
    if cu_index >= configured_cu_count {
        return Err(StartCuValidationError::CuIndexOutOfRange);
    }

    let payload_bytes = (count_words - 1) * size_of::<u32>();
    if payload_bytes > ERT_START_CU_FIXED_PAYLOAD_BYTES {
        return Err(StartCuValidationError::PayloadTooLarge);
    }
    let payload_offset = 2 * size_of::<u32>();
    let fixed_copy_end = payload_offset + ERT_START_CU_FIXED_PAYLOAD_BYTES;
    if fixed_copy_end > command_bo.len() {
        return Err(StartCuValidationError::TruncatedFixedPayload);
    }
    if command_bo[payload_offset + payload_bytes..fixed_copy_end]
        .iter()
        .any(|byte| *byte != 0)
    {
        return Err(StartCuValidationError::NonZeroFixedCopyPadding);
    }

    Ok(StartCuPacketInfo {
        cu_index,
        payload_bytes,
        command_bytes,
        fixed_copy_bytes: ERT_START_CU_FIXED_PAYLOAD_BYTES,
    })
}

/// Validate the single-CU ERT_START_NPU command shape consumed by the pinned
/// 6.18.66 kernel. The command BO slice starts at the 32-bit ERT header.
///
/// This deliberately validates only structure and bounds. It does not prove
/// that the instruction address is backed by a live DEV BO or that firmware
/// accepts the model/artifact. Use validate_instruction_buffer_backing for the
/// separate live-buffer range check.
pub fn validate_start_npu_packet(
    command_bo: &[u8],
    configured_cu_count: u32,
) -> Result<StartNpuPacketInfo, StartNpuValidationError> {
    if command_bo.len() < size_of::<u32>() {
        return Err(StartNpuValidationError::CommandBufferTooSmall);
    }
    if command_bo.len() > MAX_USER_COMMAND_BO_BYTES {
        return Err(StartNpuValidationError::CommandBufferTooLarge);
    }
    if configured_cu_count == 0 || configured_cu_count > MAX_CONFIGURED_CUS {
        return Err(StartNpuValidationError::InvalidConfiguredCuCount);
    }

    let header = read_u32(command_bo, 0)?;
    if header & !CMD_HEADER_DEFINED_MASK != 0 {
        return Err(StartNpuValidationError::ReservedHeaderBitsSet);
    }

    let opcode = (header & CMD_OPCODE_MASK) >> CMD_OPCODE_SHIFT;
    if opcode != ERT_START_NPU_OPCODE {
        return Err(StartNpuValidationError::WrongOpcode);
    }

    let extra_cu_masks = (header & CMD_EXTRA_CU_MASK_MASK) >> CMD_EXTRA_CU_MASK_SHIFT;
    if extra_cu_masks != 0 {
        return Err(StartNpuValidationError::ExtraCuMasksUnsupported);
    }

    let count_words = ((header & CMD_COUNT_MASK) >> CMD_COUNT_SHIFT) as usize;
    if count_words <= 1 || count_words > ERT_COUNT_MAX_WORDS {
        return Err(StartNpuValidationError::InvalidWordCount);
    }

    let command_bytes = size_of::<u32>()
        .checked_add(
            count_words
                .checked_mul(size_of::<u32>())
                .ok_or(StartNpuValidationError::InvalidWordCount)?,
        )
        .ok_or(StartNpuValidationError::InvalidWordCount)?;
    if command_bytes > command_bo.len() {
        return Err(StartNpuValidationError::TruncatedCommand);
    }

    // The first data word is the single CU mask; the driver then treats the
    // remaining words as the START_NPU payload.
    let cu_mask = read_u32(command_bo, size_of::<u32>())?;
    if cu_mask.count_ones() != 1 {
        return Err(StartNpuValidationError::InvalidCuMask);
    }
    let cu_index = cu_mask.trailing_zeros();
    if cu_index >= configured_cu_count {
        return Err(StartNpuValidationError::CuIndexOutOfRange);
    }

    let payload_bytes = (count_words - 1) * size_of::<u32>();
    if payload_bytes != ERT_START_NPU_MIN_PAYLOAD_BYTES {
        return Err(StartNpuValidationError::PayloadLengthMismatch);
    }

    let payload_offset = 2 * size_of::<u32>();
    let instruction_buffer = read_u64(command_bo, payload_offset)?;
    let instruction_size_bytes = read_u32(command_bo, payload_offset + 8)?;
    let property_count = read_u32(command_bo, payload_offset + 12)?;

    if instruction_buffer == 0 {
        return Err(StartNpuValidationError::ZeroInstructionBuffer);
    }
    if instruction_size_bytes == 0 {
        return Err(StartNpuValidationError::ZeroInstructionSize);
    }
    if property_count as usize > ERT_START_NPU_ARGUMENT_WORDS {
        return Err(StartNpuValidationError::PropertyCountTooLarge);
    }

    Ok(StartNpuPacketInfo {
        cu_index,
        instruction_buffer,
        instruction_size_bytes,
        property_count,
        command_bytes,
        payload_bytes,
    })
}

/// Verify that the START_NPU ctrlcode range is covered by one of the live DEV BO
/// ranges retained by this job. The caller must pass ranges corresponding to
/// the DEV BO handles supplied in the EXEC_CMD argument list.
pub fn validate_instruction_buffer_backing(
    packet: &StartNpuPacketInfo,
    argument_buffers: &[DeviceBufferRange],
) -> Result<(), StartNpuValidationError> {
    let required_end = packet
        .instruction_buffer
        .checked_add(u64::from(packet.instruction_size_bytes))
        .ok_or(StartNpuValidationError::InstructionBufferRangeOverflow)?;

    for buffer in argument_buffers {
        if buffer.size_bytes == 0 {
            return Err(StartNpuValidationError::InvalidDeviceBufferRange);
        }
        let buffer_end = buffer
            .base_address
            .checked_add(buffer.size_bytes)
            .ok_or(StartNpuValidationError::InvalidDeviceBufferRange)?;
        if packet.instruction_buffer >= buffer.base_address && required_end <= buffer_end {
            return Ok(());
        }
    }

    Err(StartNpuValidationError::InstructionBufferNotPinned)
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, StartNpuValidationError> {
    let end = offset
        .checked_add(size_of::<u32>())
        .ok_or(StartNpuValidationError::TruncatedCommand)?;
    let value = bytes
        .get(offset..end)
        .ok_or(StartNpuValidationError::TruncatedCommand)?;
    Ok(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, StartNpuValidationError> {
    let end = offset
        .checked_add(size_of::<u64>())
        .ok_or(StartNpuValidationError::TruncatedCommand)?;
    let value = bytes
        .get(offset..end)
        .ok_or(StartNpuValidationError::TruncatedCommand)?;
    Ok(u64::from_le_bytes([
        value[0], value[1], value[2], value[3], value[4], value[5], value[6], value[7],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_packet() -> Vec<u8> {
        let count_words = 1 + ERT_START_NPU_MIN_PAYLOAD_BYTES / size_of::<u32>();
        let header = (ERT_CMD_STATE_NEW << CMD_STATE_SHIFT)
            | ((count_words as u32) << CMD_COUNT_SHIFT)
            | (ERT_START_NPU_OPCODE << CMD_OPCODE_SHIFT);
        let mut packet = Vec::with_capacity(4 + count_words * 4);
        packet.extend_from_slice(&header.to_le_bytes());
        packet.extend_from_slice(&1u32.to_le_bytes());
        packet.extend_from_slice(&0x1_0000u64.to_le_bytes());
        packet.extend_from_slice(&1024u32.to_le_bytes());
        packet.extend_from_slice(&0u32.to_le_bytes());
        packet.resize(4 + count_words * 4, 0);
        packet
    }

    #[test]
    fn pinned_executor_limits_match_linux_6_18_66_sources() {
        assert_eq!(MAX_EXEC_ARG_BO_COUNT, 4095);
        assert_eq!(MAX_EXEC_COMMAND_BO_COUNT, 1);
        assert_eq!(MAX_CONFIGURED_CUS, 32);
        assert_eq!(MAX_USER_COMMAND_BO_BYTES, 32 * 1024);
        assert_eq!(ERT_START_CU_OPCODE, 0);
        assert_eq!(ERT_START_CU_FIXED_PAYLOAD_WORDS, 19);
        assert_eq!(ERT_START_CU_FIXED_PAYLOAD_BYTES, 76);
        assert_eq!(ERT_START_NPU_ARGUMENT_WORDS, 35);
        assert_eq!(ERT_START_NPU_MIN_PAYLOAD_BYTES, 156);
        assert_eq!(ERT_COUNT_MAX_WORDS, 2047);
    }

    fn valid_start_cu_packet() -> Vec<u8> {
        let count_words = 1 + 15;
        let header = (ERT_CMD_STATE_NEW << CMD_STATE_SHIFT)
            | ((count_words as u32) << CMD_COUNT_SHIFT)
            | (ERT_START_CU_OPCODE << CMD_OPCODE_SHIFT);
        let mut packet = Vec::with_capacity(4096);
        packet.extend_from_slice(&header.to_le_bytes());
        packet.extend_from_slice(&1u32.to_le_bytes());
        for word in 0..15u32 {
            packet.extend_from_slice(&(word + 1).to_le_bytes());
        }
        packet.resize(4096, 0);
        packet
    }

    #[test]
    fn validates_start_cu_fixed_copy_with_zero_filled_tail() {
        let packet = valid_start_cu_packet();
        let info = validate_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(info.cu_index, 0);
        assert_eq!(info.payload_bytes, 60);
        assert_eq!(info.command_bytes, 68);
        assert_eq!(info.fixed_copy_bytes, 76);
    }

    #[test]
    fn rejects_start_cu_nonzero_tail_and_truncated_fixed_copy() {
        let mut packet = valid_start_cu_packet();
        packet[68] = 1;
        assert_eq!(
            validate_start_cu_packet(&packet, 1),
            Err(StartCuValidationError::NonZeroFixedCopyPadding)
        );

        let mut packet = valid_start_cu_packet();
        packet.truncate(80);
        assert_eq!(
            validate_start_cu_packet(&packet, 1),
            Err(StartCuValidationError::TruncatedFixedPayload)
        );
    }

    #[test]
    fn rejects_start_cu_payload_larger_than_fixed_driver_copy() {
        let mut packet = valid_start_cu_packet();
        let count_words = 1 + ERT_START_CU_FIXED_PAYLOAD_WORDS + 1;
        let header = (ERT_CMD_STATE_NEW << CMD_STATE_SHIFT)
            | ((count_words as u32) << CMD_COUNT_SHIFT)
            | (ERT_START_CU_OPCODE << CMD_OPCODE_SHIFT);
        packet[0..4].copy_from_slice(&header.to_le_bytes());
        assert_eq!(
            validate_start_cu_packet(&packet, 1),
            Err(StartCuValidationError::PayloadTooLarge)
        );
    }

    #[test]
    fn validates_minimal_single_cu_start_npu_structure() {
        let packet = valid_packet();
        let info = validate_start_npu_packet(&packet, 1).unwrap();
        assert_eq!(info.cu_index, 0);
        assert_eq!(info.instruction_buffer, 0x1_0000);
        assert_eq!(info.instruction_size_bytes, 1024);
        assert_eq!(info.property_count, 0);
        assert_eq!(info.command_bytes, 164);
        assert_eq!(info.payload_bytes, 156);
    }

    #[test]
    fn validates_instruction_buffer_range_against_job_argument_bos() {
        let packet = valid_packet();
        let info = validate_start_npu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_instruction_buffer_backing(
                &info,
                &[DeviceBufferRange {
                    base_address: 0x0f000,
                    size_bytes: 0x3000,
                }],
            ),
            Ok(())
        );
    }

    #[test]
    fn rejects_unpinned_and_overflowing_instruction_ranges() {
        let packet = valid_packet();
        let info = validate_start_npu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_instruction_buffer_backing(
                &info,
                &[DeviceBufferRange {
                    base_address: 0x2_0000,
                    size_bytes: 0x1000,
                }],
            ),
            Err(StartNpuValidationError::InstructionBufferNotPinned)
        );

        let mut packet = valid_packet();
        packet[8..16].copy_from_slice(&(u64::MAX - 100).to_le_bytes());
        let info = validate_start_npu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_instruction_buffer_backing(
                &info,
                &[DeviceBufferRange {
                    base_address: u64::MAX - 200,
                    size_bytes: 100,
                }],
            ),
            Err(StartNpuValidationError::InstructionBufferRangeOverflow)
        );
    }

    #[test]
    fn rejects_short_header_and_truncated_command() {
        assert_eq!(
            validate_start_npu_packet(&[0, 0, 0], 1),
            Err(StartNpuValidationError::CommandBufferTooSmall)
        );
        let mut packet = valid_packet();
        packet.truncate(64);
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::TruncatedCommand)
        );
    }

    #[test]
    fn rejects_oversized_command_bo() {
        let mut packet = valid_packet();
        packet.resize(MAX_USER_COMMAND_BO_BYTES + 1, 0);
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::CommandBufferTooLarge)
        );
    }

    #[test]
    fn rejects_wrong_opcode_and_reserved_bits() {
        let mut packet = valid_packet();
        let wrong_opcode = ERT_CMD_CHAIN_OPCODE << CMD_OPCODE_SHIFT;
        packet[0..4].copy_from_slice(&wrong_opcode.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::WrongOpcode)
        );

        let mut packet = valid_packet();
        let header = u32::from_le_bytes(packet[0..4].try_into().unwrap()) | (1 << 4);
        packet[0..4].copy_from_slice(&header.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::ReservedHeaderBitsSet)
        );
    }

    #[test]
    fn rejects_extra_masks_and_invalid_cu_masks() {
        let mut packet = valid_packet();
        let header =
            u32::from_le_bytes(packet[0..4].try_into().unwrap()) | (1 << CMD_EXTRA_CU_MASK_SHIFT);
        packet[0..4].copy_from_slice(&header.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::ExtraCuMasksUnsupported)
        );

        let mut packet = valid_packet();
        packet[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::InvalidCuMask)
        );

        let mut packet = valid_packet();
        packet[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 2),
            Err(StartNpuValidationError::InvalidCuMask)
        );
    }

    #[test]
    fn rejects_out_of_range_cu_and_invalid_cu_count() {
        let mut packet = valid_packet();
        packet[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::CuIndexOutOfRange)
        );
        assert_eq!(
            validate_start_npu_packet(&valid_packet(), 0),
            Err(StartNpuValidationError::InvalidConfiguredCuCount)
        );
        assert_eq!(
            validate_start_npu_packet(&valid_packet(), MAX_CONFIGURED_CUS + 1),
            Err(StartNpuValidationError::InvalidConfiguredCuCount)
        );
    }

    #[test]
    fn rejects_payload_shorter_than_kernel_fixed_copy() {
        let mut packet = valid_packet();
        let count_words = 1 + (ERT_START_NPU_MIN_PAYLOAD_BYTES / 4) - 1;
        let header = (ERT_CMD_STATE_NEW << CMD_STATE_SHIFT)
            | ((count_words as u32) << CMD_COUNT_SHIFT)
            | (ERT_START_NPU_OPCODE << CMD_OPCODE_SHIFT);
        packet[0..4].copy_from_slice(&header.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::PayloadLengthMismatch)
        );
    }

    #[test]
    fn rejects_invalid_instruction_and_property_fields() {
        let mut packet = valid_packet();
        packet[8..16].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::ZeroInstructionBuffer)
        );

        let mut packet = valid_packet();
        packet[16..20].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::ZeroInstructionSize)
        );

        let mut packet = valid_packet();
        packet[20..24].copy_from_slice(&36u32.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::PropertyCountTooLarge)
        );
    }

    #[test]
    fn rejects_payload_word_count_that_exceeds_declared_buffer() {
        let mut packet = valid_packet();
        let header = u32::from_le_bytes(packet[0..4].try_into().unwrap());
        let count_words = ((header & CMD_COUNT_MASK) >> CMD_COUNT_SHIFT) + 1;
        let larger_header = (header & !CMD_COUNT_MASK) | (count_words << CMD_COUNT_SHIFT);
        packet[0..4].copy_from_slice(&larger_header.to_le_bytes());
        assert_eq!(
            validate_start_npu_packet(&packet, 1),
            Err(StartNpuValidationError::TruncatedCommand)
        );
    }
}
