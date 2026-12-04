//! Host-only parser for the pinned IREE AMD-AIE Phoenix NPU1 dispatch ABI.
//!
//! Source reference: nod-ai/iree-amd-aie commit
//! fddfec1be6ceefbdb890079d957947dfa1fe0848. This module does not execute the
//! C++ runtime or submit any accelerator command.

use crate::ert::{
    validate_start_cu_packet, DeviceBufferRange, StartCuValidationError,
    ERT_START_CU_FIXED_PAYLOAD_WORDS,
};

pub const IREE_NPU1_EXEC_BUFFER_KERNEL_OP_TXN: u64 = 3;
pub const IREE_NPU1_EXEC_COMMAND_BO_BYTES: usize = 4096;
const START_CU_HEADER_AND_MASK_BYTES: usize = 8;
const IREE_START_CU_FIXED_WORDS_BEFORE_BINDINGS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IreeNpu1StartCuInfo {
    pub cu_index: u32,
    pub control_code_address: u64,
    pub control_code_size_words: u32,
    pub control_code_size_bytes: u64,
    /// Includes the control-code BO itself, followed by I/O binding BO addresses.
    pub binding_address_count: usize,
    /// I/O operand addresses in packet order (the ctrlcode address is separate).
    pub operand_addresses: Vec<u64>,
    pub payload_words: usize,
    pub command_bytes: usize,
}

/// Address range for one SHMEM operand BO retained by the IREE NPU1
/// EXEC_CMD argument list. The address must use the same address space as the
/// packet's operand address (the shim's GET_BO_INFO XDNA address or VA fallback).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IreeNpu1OperandBufferRange {
    pub base_address: u64,
    pub size_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IreeNpu1StartCuError {
    InvalidBasePacket(StartCuValidationError),
    CommandBufferSizeMismatch,
    PayloadTooShort,
    InvalidPayloadWordLayout,
    TruncatedField,
    WrongKernelOpcode,
    ZeroControlCodeAddress,
    ZeroControlCodeSize,
    ControlCodeRangeOverflow,
    InvalidBufferRange,
    ControlCodeNotBackedByArgumentBo,
    ZeroOperandAddress,
    OperandAddressNotBackedByArgumentBo,
}

/// Parse the default IREE AMD-AIE NPU1 ERT_START_CU register-map packet.
///
/// The pinned IREE path emits (after the mandatory CU-mask word):
/// - u64 AIE2_EXEC_BUFFER_KERNEL_OP_TXN selector (3);
/// - u64 ctrlcode DEV-BO address;
/// - u32 ctrlcode size in 32-bit words;
/// - one u64 address for each I/O binding.
///
/// The driver copies a fixed 19-word payload after the CU mask. IREE allocates
/// a 4096-byte command BO and zero-initializes it; the base validator checks
/// that the complete 76-byte fixed-copy region exists and that the undeclared
/// tail is zero-filled.
pub fn parse_iree_npu1_start_cu_packet(
    command_bo: &[u8],
    configured_cu_count: u32,
) -> Result<IreeNpu1StartCuInfo, IreeNpu1StartCuError> {
    if command_bo.len() != IREE_NPU1_EXEC_COMMAND_BO_BYTES {
        return Err(IreeNpu1StartCuError::CommandBufferSizeMismatch);
    }

    let base = validate_start_cu_packet(command_bo, configured_cu_count)
        .map_err(IreeNpu1StartCuError::InvalidBasePacket)?;

    let payload_words = base.payload_bytes / 4;
    if payload_words < IREE_START_CU_FIXED_WORDS_BEFORE_BINDINGS {
        return Err(IreeNpu1StartCuError::PayloadTooShort);
    }
    if (payload_words - IREE_START_CU_FIXED_WORDS_BEFORE_BINDINGS) % 2 != 0 {
        return Err(IreeNpu1StartCuError::InvalidPayloadWordLayout);
    }
    if payload_words > ERT_START_CU_FIXED_PAYLOAD_WORDS {
        return Err(IreeNpu1StartCuError::InvalidPayloadWordLayout);
    }

    let payload_offset = START_CU_HEADER_AND_MASK_BYTES;
    let kernel_opcode =
        read_u64(command_bo, payload_offset).ok_or(IreeNpu1StartCuError::TruncatedField)?;
    if kernel_opcode != IREE_NPU1_EXEC_BUFFER_KERNEL_OP_TXN {
        return Err(IreeNpu1StartCuError::WrongKernelOpcode);
    }

    let control_code_address =
        read_u64(command_bo, payload_offset + 8).ok_or(IreeNpu1StartCuError::TruncatedField)?;
    if control_code_address == 0 {
        return Err(IreeNpu1StartCuError::ZeroControlCodeAddress);
    }

    let control_code_size_words =
        read_u32(command_bo, payload_offset + 16).ok_or(IreeNpu1StartCuError::TruncatedField)?;
    if control_code_size_words == 0 {
        return Err(IreeNpu1StartCuError::ZeroControlCodeSize);
    }
    let control_code_size_bytes = u64::from(control_code_size_words)
        .checked_mul(4)
        .ok_or(IreeNpu1StartCuError::ControlCodeRangeOverflow)?;

    let operand_count = (payload_words - IREE_START_CU_FIXED_WORDS_BEFORE_BINDINGS) / 2;
    let mut operand_addresses = Vec::with_capacity(operand_count);
    for index in 0..operand_count {
        let offset = payload_offset + 20 + index * 8;
        let address = read_u64(command_bo, offset).ok_or(IreeNpu1StartCuError::TruncatedField)?;
        if address == 0 {
            return Err(IreeNpu1StartCuError::ZeroOperandAddress);
        }
        operand_addresses.push(address);
    }
    let binding_address_count = 1 + operand_count;

    Ok(IreeNpu1StartCuInfo {
        cu_index: base.cu_index,
        control_code_address,
        control_code_size_words,
        control_code_size_bytes,
        binding_address_count,
        operand_addresses,
        payload_words,
        command_bytes: base.command_bytes,
    })
}

/// Ensure the IREE ctrlcode address range is covered by a live DEV BO supplied
/// in the EXEC_CMD argument list. The caller must construct ranges from the
/// exact BO handles retained by that submission.
pub fn validate_iree_npu1_control_code_backing(
    packet: &IreeNpu1StartCuInfo,
    argument_buffers: &[DeviceBufferRange],
) -> Result<(), IreeNpu1StartCuError> {
    let required_end = packet
        .control_code_address
        .checked_add(packet.control_code_size_bytes)
        .ok_or(IreeNpu1StartCuError::ControlCodeRangeOverflow)?;

    for buffer in argument_buffers {
        if buffer.size_bytes == 0 {
            return Err(IreeNpu1StartCuError::InvalidBufferRange);
        }
        let buffer_end = buffer
            .base_address
            .checked_add(buffer.size_bytes)
            .ok_or(IreeNpu1StartCuError::InvalidBufferRange)?;
        if packet.control_code_address >= buffer.base_address && required_end <= buffer_end {
            return Ok(());
        }
    }

    Err(IreeNpu1StartCuError::ControlCodeNotBackedByArgumentBo)
}

/// Ensure each I/O operand address resolves inside one of the live SHMEM BO
/// ranges retained by the same EXEC_CMD argument list. The caller must pass
/// only operand SHMEM ranges here; ctrlcode DEV-BO backing is checked separately.
pub fn validate_iree_npu1_operand_backing(
    packet: &IreeNpu1StartCuInfo,
    operand_buffers: &[IreeNpu1OperandBufferRange],
) -> Result<(), IreeNpu1StartCuError> {
    for buffer in operand_buffers {
        if buffer.size_bytes == 0
            || buffer.base_address.checked_add(buffer.size_bytes).is_none()
        {
            return Err(IreeNpu1StartCuError::InvalidBufferRange);
        }
    }

    for address in &packet.operand_addresses {
        let backed = operand_buffers.iter().any(|buffer| {
            let end = buffer.base_address + buffer.size_bytes;
            *address >= buffer.base_address && *address < end
        });
        if !backed {
            return Err(IreeNpu1StartCuError::OperandAddressNotBackedByArgumentBo);
        }
    }
    Ok(())
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let value = bytes.get(offset..end)?;
    Some(u32::from_le_bytes(value.try_into().ok()?))
}

fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    let end = offset.checked_add(8)?;
    let value = bytes.get(offset..end)?;
    Some(u64::from_le_bytes(value.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ert::{CMD_COUNT_SHIFT, CMD_OPCODE_SHIFT, ERT_CMD_STATE_NEW, ERT_START_CU_OPCODE};

    fn packet_with_payload_words(payload_words: usize) -> Vec<u8> {
        let count_words = 1 + payload_words; // mandatory CU mask + payload
        let header = ERT_CMD_STATE_NEW
            | ((count_words as u32) << CMD_COUNT_SHIFT)
            | (ERT_START_CU_OPCODE << CMD_OPCODE_SHIFT);
        let mut packet = vec![0; IREE_NPU1_EXEC_COMMAND_BO_BYTES];
        packet[0..4].copy_from_slice(&header.to_le_bytes());
        packet[4..8].copy_from_slice(&1u32.to_le_bytes());
        if payload_words >= IREE_START_CU_FIXED_WORDS_BEFORE_BINDINGS {
            packet[8..16].copy_from_slice(&IREE_NPU1_EXEC_BUFFER_KERNEL_OP_TXN.to_le_bytes());
            packet[16..24].copy_from_slice(&0x100000u64.to_le_bytes());
            packet[24..28].copy_from_slice(&64u32.to_le_bytes());
        }
        let mut offset = 28;
        for index in 0..(payload_words.saturating_sub(5) / 2) {
            let address = 0x200000u64 + (index as u64 * 0x10000);
            packet[offset..offset + 8].copy_from_slice(&address.to_le_bytes());
            offset += 8;
        }
        packet
    }

    #[test]
    fn parses_exact_pinned_iree_npu1_start_cu_register_map() {
        let packet = packet_with_payload_words(7);
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(info.cu_index, 0);
        assert_eq!(info.control_code_address, 0x100000);
        assert_eq!(info.control_code_size_words, 64);
        assert_eq!(info.control_code_size_bytes, 256);
        assert_eq!(info.binding_address_count, 2);
        assert_eq!(info.payload_words, 7);
        assert_eq!(info.command_bytes, 36);
    }

    #[test]
    fn accepts_maximum_fixed_copy_register_map() {
        let packet = packet_with_payload_words(ERT_START_CU_FIXED_PAYLOAD_WORDS);
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(info.binding_address_count, 8);
        assert_eq!(info.payload_words, 19);
    }

    #[test]
    fn rejects_short_or_misaligned_register_maps() {
        let short = packet_with_payload_words(3);
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&short, 1),
            Err(IreeNpu1StartCuError::PayloadTooShort)
        );

        let misaligned = packet_with_payload_words(6);
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&misaligned, 1),
            Err(IreeNpu1StartCuError::InvalidPayloadWordLayout)
        );
    }

    #[test]
    fn rejects_wrong_selector_and_zero_ctrlcode_fields() {
        let mut packet = packet_with_payload_words(5);
        packet[8..16].copy_from_slice(&2u64.to_le_bytes());
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&packet, 1),
            Err(IreeNpu1StartCuError::WrongKernelOpcode)
        );

        let mut packet = packet_with_payload_words(5);
        packet[16..24].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&packet, 1),
            Err(IreeNpu1StartCuError::ZeroControlCodeAddress)
        );

        let mut packet = packet_with_payload_words(5);
        packet[24..28].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&packet, 1),
            Err(IreeNpu1StartCuError::ZeroControlCodeSize)
        );
    }

    #[test]
    fn verifies_ctrlcode_dev_bo_backing_range() {
        let packet = packet_with_payload_words(5);
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_iree_npu1_control_code_backing(
                &info,
                &[DeviceBufferRange {
                    base_address: 0x0ff000,
                    size_bytes: 0x2000,
                }],
            ),
            Ok(())
        );
        assert_eq!(
            validate_iree_npu1_control_code_backing(
                &info,
                &[DeviceBufferRange {
                    base_address: 0x200000,
                    size_bytes: 0x1000,
                }],
            ),
            Err(IreeNpu1StartCuError::ControlCodeNotBackedByArgumentBo)
        );
    }

    #[test]
    fn parses_and_validates_operand_shmem_addresses() {
        let packet = packet_with_payload_words(7);
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(info.operand_addresses, vec![0x200000]);

        assert_eq!(
            validate_iree_npu1_operand_backing(
                &info,
                &[IreeNpu1OperandBufferRange {
                    base_address: 0x1ff000,
                    size_bytes: 0x2000,
                }],
            ),
            Ok(())
        );
        assert_eq!(
            validate_iree_npu1_operand_backing(
                &info,
                &[IreeNpu1OperandBufferRange {
                    base_address: 0x300000,
                    size_bytes: 0x1000,
                }],
            ),
            Err(IreeNpu1StartCuError::OperandAddressNotBackedByArgumentBo)
        );
    }

    #[test]
    fn rejects_zero_operand_addresses_and_invalid_operand_ranges() {
        let mut packet = packet_with_payload_words(7);
        packet[28..36].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            parse_iree_npu1_start_cu_packet(&packet, 1),
            Err(IreeNpu1StartCuError::ZeroOperandAddress)
        );

        let packet = packet_with_payload_words(7);
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_iree_npu1_operand_backing(
                &info,
                &[IreeNpu1OperandBufferRange {
                    base_address: u64::MAX - 8,
                    size_bytes: 16,
                }],
            ),
            Err(IreeNpu1StartCuError::InvalidBufferRange)
        );
    }

    #[test]
    fn rejects_ctrlcode_range_overflow_and_wrong_command_bo_size() {
        let mut packet = packet_with_payload_words(5);
        packet[16..24].copy_from_slice(&(u64::MAX - 10).to_le_bytes());
        let info = parse_iree_npu1_start_cu_packet(&packet, 1).unwrap();
        assert_eq!(
            validate_iree_npu1_control_code_backing(&info, &[]),
            Err(IreeNpu1StartCuError::ControlCodeRangeOverflow)
        );

        assert_eq!(
            parse_iree_npu1_start_cu_packet(&packet[..1024], 1),
            Err(IreeNpu1StartCuError::CommandBufferSizeMismatch)
        );
    }
}
