#![forbid(unsafe_code)]

//! Bounded, read-only decoding of the Phoenix AIE2 TXN v0.1 subset for which
//! record layouts are grounded in the pinned MLIR-AIE TxnEncoding.h builders.
//!
//! This parser is deliberately not a firmware validator, transaction writer,
//! command submitter, or generic ERT ctrlcode parser. Unknown opcodes and
//! unsupported versions fail closed. Opaque payloads remain borrowed bytes.

use std::{error::Error, fmt};

pub const TXN_HEADER_SIZE: usize = 16;
pub const TXN_MAJOR: u8 = 0;
pub const TXN_MINOR: u8 = 1;
pub const TXN_DEVICE_GENERATION: u8 = 3;

const OP_WRITE: u32 = 0;
const OP_BLOCKWRITE: u32 = 1;
const OP_MASKWRITE: u32 = 3;
const OP_TCT: u32 = 128;
const OP_DDR_PATCH: u32 = 129;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TxnError {
    Truncated {
        record_index: Option<usize>,
        offset: usize,
        needed: usize,
        file_size: usize,
    },
    InvalidHeader(&'static str),
    InvalidHexWord {
        line: usize,
    },
    UnsupportedVersion {
        major: u8,
        minor: u8,
        device_generation: u8,
    },
    UnsupportedOpcode {
        record_index: usize,
        offset: usize,
        opcode_word: u32,
    },
    InvalidRecord {
        record_index: usize,
        field: &'static str,
        value: u32,
    },
    InvalidRecordSize {
        record_index: usize,
        expected: usize,
        actual: u32,
    },
    TrailingBytes {
        offset: usize,
        file_size: usize,
    },
    SizeOverflow,
    AllocationFailed,
}

impl fmt::Display for TxnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { record_index, offset, needed, file_size } => {
                if let Some(index) = record_index {
                    write!(f, "truncated TXN record {index}: {offset}+{needed} exceeds {file_size}")
                } else {
                    write!(f, "truncated TXN header: {offset}+{needed} exceeds {file_size}")
                }
            }
            Self::InvalidHeader(field) => write!(f, "invalid TXN header {field}"),
            Self::InvalidHexWord { line } => write!(f, "invalid hexadecimal u32 on line {line}"),
            Self::UnsupportedVersion { major, minor, device_generation } => write!(
                f,
                "unsupported TXN target/version: devGen={device_generation}, version={major}.{minor}"
            ),
            Self::UnsupportedOpcode { record_index, offset, opcode_word } => write!(
                f,
                "unsupported TXN opcode word {opcode_word:#010x} at record {record_index}, offset {offset:#x}"
            ),
            Self::InvalidRecord { record_index, field, value } => write!(
                f,
                "invalid TXN record {record_index} field {field}: {value:#010x}"
            ),
            Self::InvalidRecordSize { record_index, expected, actual } => write!(
                f,
                "invalid TXN record {record_index} size: expected {expected} bytes, got {actual}"
            ),
            Self::TrailingBytes { offset, file_size } => write!(
                f,
                "TXN stream ended at {offset}, but file size is {file_size}"
            ),
            Self::SizeOverflow => write!(f, "TXN encoded size exceeds supported limits"),
            Self::AllocationFailed => write!(f, "unable to reserve TXN output buffer"),
        }
    }
}
impl Error for TxnError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxnHeader {
    pub rows: u8,
    pub device_generation: u8,
    pub minor: u8,
    pub major: u8,
    pub memory_tile_rows: u8,
    pub columns: u8,
    pub operation_count: u32,
    pub total_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TxnOperation<'a> {
    /// Source-defined 24-byte WRITE32 record. `op_header` preserves the
    /// XAie opcode/column/row bytes exactly; the high alignment byte is zero.
    Write {
        op_header: u32,
        address: u64,
        value: u32,
    },
    /// BLOCKWRITE payload is retained verbatim; tile/address semantics are not inferred.
    /// `op_header` preserves the XAie opcode/column/row bytes exactly.
    BlockWrite {
        record_offset: usize,
        payload_offset: usize,
        op_header: u32,
        tile_coordinates: u32,
        address: u32,
        payload: &'a [u8],
    },
    /// Source-defined 28-byte MASKWRITE32 record. `op_header` preserves the
    /// XAie opcode/column/row bytes exactly; the high alignment byte is zero.
    MaskWrite {
        op_header: u32,
        address: u64,
        value: u32,
        mask: u32,
    },
    /// Source-defined NPU sync/TCT wait fields. Direction values are the
    /// pinned DMAChannelDir ABI: 0=S2MM, 1=MM2S, 2=ControlMM2S, 3=TraceS2MM.
    Tct {
        column: u8,
        row: u8,
        direction: u8,
        channel: u8,
        column_count: u8,
        row_count: u8,
    },
    /// DDR patch action and arguments are retained; firmware effects are not interpreted.
    DdrPatch {
        record_offset: usize,
        action: u32,
        register_address: u32,
        argument_index: u32,
        argument_plus: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxnStream<'a> {
    pub header: TxnHeader,
    pub operations: Vec<TxnOperation<'a>>,
}
/// Decode the compiler's one-hex-u32-per-line `.npu_inst.txt` intermediate
/// into the little-endian byte stream consumed by `TxnStream::parse`.
///
/// Blank lines, non-hex tokens, and values wider than u32 are rejected.
pub fn decode_hex_words(text: &str) -> Result<Vec<u8>, TxnError> {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for (index, line) in text.lines().enumerate() {
        let token = line.trim();
        let token = token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
            .unwrap_or(token);
        if token.is_empty()
            || token.len() > 8
            || !token.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(TxnError::InvalidHexWord { line: index + 1 });
        }
        let word = u32::from_str_radix(token, 16)
            .map_err(|_| TxnError::InvalidHexWord { line: index + 1 })?;
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    if bytes.is_empty() {
        return Err(TxnError::InvalidHexWord { line: 1 });
    }
    Ok(bytes)
}

impl<'a> TxnStream<'a> {
    /// Parse exactly the supported Phoenix TXN v0.1 record subset.
    ///
    /// The header's declared byte size and operation count must match the
    /// supplied slice exactly. Unsupported opcodes/versions are rejected.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, TxnError> {
        if bytes.len() < TXN_HEADER_SIZE {
            return Err(TxnError::Truncated {
                record_index: None,
                offset: 0,
                needed: TXN_HEADER_SIZE,
                file_size: bytes.len(),
            });
        }

        let word0 = read_word(bytes, 0, None)?;
        let word1 = read_word(bytes, 4, None)?;
        let operation_count = read_word(bytes, 8, None)?;
        let total_size = read_word(bytes, 12, None)?;

        let header = TxnHeader {
            rows: (word0 >> 24) as u8,
            device_generation: (word0 >> 16) as u8,
            minor: (word0 >> 8) as u8,
            major: word0 as u8,
            memory_tile_rows: (word1 >> 8) as u8,
            columns: word1 as u8,
            operation_count,
            total_size,
        };

        if header.major != TXN_MAJOR
            || header.minor != TXN_MINOR
            || header.device_generation != TXN_DEVICE_GENERATION
        {
            return Err(TxnError::UnsupportedVersion {
                major: header.major,
                minor: header.minor,
                device_generation: header.device_generation,
            });
        }
        if word1 & 0xffff_0000 != 0 {
            return Err(TxnError::InvalidHeader("reserved geometry bits"));
        }
        if header.rows == 0 || header.columns == 0 || header.memory_tile_rows > header.rows {
            return Err(TxnError::InvalidHeader("geometry"));
        }
        if usize::try_from(total_size).ok() != Some(bytes.len()) {
            return Err(TxnError::InvalidHeader("declared total size"));
        }

        let remaining = bytes.len() - TXN_HEADER_SIZE;
        let maximum_records = remaining / 16;
        let count = usize::try_from(operation_count)
            .map_err(|_| TxnError::InvalidHeader("operation count"))?;
        if count > maximum_records {
            return Err(TxnError::InvalidHeader(
                "operation count exceeds minimum record capacity",
            ));
        }

        let mut operations = Vec::with_capacity(count);
        let mut offset = TXN_HEADER_SIZE;

        for record_index in 0..count {
            let opcode_word = read_word(bytes, offset, Some(record_index))?;
            let opcode = opcode_word & 0xff;
            let operation = match opcode {
                OP_WRITE => {
                    if opcode_word & 0xff00_0000 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "WRITE alignment byte",
                            value: opcode_word,
                        });
                    }
                    require_record(bytes, offset, 24, record_index)?;
                    expect_zero(bytes, offset + 4, record_index, "WRITE reserved word 1")?;
                    let size = read_word(bytes, offset + 20, Some(record_index))?;
                    check_fixed_size(record_index, 24, size)?;
                    let value = TxnOperation::Write {
                        op_header: opcode_word,
                        address: read_u64(bytes, offset + 8, Some(record_index))?,
                        value: read_word(bytes, offset + 16, Some(record_index))?,
                    };
                    offset += 24;
                    value
                }
                OP_BLOCKWRITE => {
                    if opcode_word & 0xff00_0000 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "BLOCKWRITE alignment byte",
                            value: opcode_word,
                        });
                    }
                    require_record(bytes, offset, 16, record_index)?;
                    let size = read_word(bytes, offset + 12, Some(record_index))?;
                    if size < 16 || size % 4 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "BLOCKWRITE size (must be >=16 and divisible by 4)",
                            value: size,
                        });
                    }
                    let record_size =
                        usize::try_from(size).map_err(|_| TxnError::InvalidRecord {
                            record_index,
                            field: "BLOCKWRITE size conversion",
                            value: size,
                        })?;
                    require_record(bytes, offset, record_size, record_index)?;
                    let payload_start = offset + 16;
                    let payload_end = offset + record_size;
                    let tile_coordinates = read_word(bytes, offset + 4, Some(record_index))?;
                    if tile_coordinates & 0xffff_0000 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "BLOCKWRITE reserved coordinate bits",
                            value: tile_coordinates,
                        });
                    }
                    let value = TxnOperation::BlockWrite {
                        record_offset: offset,
                        payload_offset: payload_start,
                        op_header: opcode_word,
                        tile_coordinates,
                        address: read_word(bytes, offset + 8, Some(record_index))?,
                        payload: &bytes[payload_start..payload_end],
                    };
                    offset = payload_end;
                    value
                }
                OP_MASKWRITE => {
                    if opcode_word & 0xff00_0000 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "MASKWRITE alignment byte",
                            value: opcode_word,
                        });
                    }
                    require_record(bytes, offset, 28, record_index)?;
                    expect_zero(bytes, offset + 4, record_index, "MASKWRITE reserved word 1")?;
                    let size = read_word(bytes, offset + 24, Some(record_index))?;
                    check_fixed_size(record_index, 28, size)?;
                    let value = TxnOperation::MaskWrite {
                        op_header: opcode_word,
                        address: read_u64(bytes, offset + 8, Some(record_index))?,
                        value: read_word(bytes, offset + 16, Some(record_index))?,
                        mask: read_word(bytes, offset + 20, Some(record_index))?,
                    };
                    offset += 28;
                    value
                }
                OP_TCT => {
                    if opcode_word != OP_TCT {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "TCT opcode header reserved bits",
                            value: opcode_word,
                        });
                    }
                    require_record(bytes, offset, 16, record_index)?;
                    let size = read_word(bytes, offset + 4, Some(record_index))?;
                    check_fixed_size(record_index, 16, size)?;
                    let coordinates = read_word(bytes, offset + 8, Some(record_index))?;
                    let route = read_word(bytes, offset + 12, Some(record_index))?;
                    if coordinates & 0xff00_0000 != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "TCT reserved coordinate bits",
                            value: coordinates,
                        });
                    }
                    if route & 0x0000_00ff != 0 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "TCT reserved route bits",
                            value: route,
                        });
                    }
                    let direction = (coordinates & 0xff) as u8;
                    if direction > 3 {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "TCT direction (DMAChannelDir must be 0..=3)",
                            value: direction as u32,
                        });
                    }
                    let value = TxnOperation::Tct {
                        direction,
                        row: (coordinates >> 8) as u8,
                        column: (coordinates >> 16) as u8,
                        row_count: (route >> 8) as u8,
                        column_count: (route >> 16) as u8,
                        channel: (route >> 24) as u8,
                    };
                    offset += 16;
                    value
                }
                OP_DDR_PATCH => {
                    if opcode_word != OP_DDR_PATCH {
                        return Err(TxnError::InvalidRecord {
                            record_index,
                            field: "DDR_PATCH opcode header reserved bits",
                            value: opcode_word,
                        });
                    }
                    require_record(bytes, offset, 48, record_index)?;
                    let size = read_word(bytes, offset + 4, Some(record_index))?;
                    check_fixed_size(record_index, 48, size)?;
                    for (word_index, field) in [
                        (2usize, "DDR_PATCH reserved word 2"),
                        (3, "DDR_PATCH reserved word 3"),
                        (5, "DDR_PATCH reserved word 5"),
                        (7, "DDR_PATCH reserved word 7"),
                        (9, "DDR_PATCH reserved word 9"),
                    ] {
                        expect_zero(bytes, offset + word_index * 4, record_index, field)?;
                    }
                    let low = read_word(bytes, offset + 40, Some(record_index))? as u64;
                    let high = read_word(bytes, offset + 44, Some(record_index))? as u64;
                    let value = TxnOperation::DdrPatch {
                        record_offset: offset,
                        action: read_word(bytes, offset + 16, Some(record_index))?,
                        register_address: read_word(bytes, offset + 24, Some(record_index))?,
                        argument_index: read_word(bytes, offset + 32, Some(record_index))?,
                        argument_plus: low | (high << 32),
                    };
                    offset += 48;
                    value
                }
                _ => {
                    return Err(TxnError::UnsupportedOpcode {
                        record_index,
                        offset,
                        opcode_word,
                    });
                }
            };
            operations.push(operation);
        }

        if offset != bytes.len() {
            return Err(TxnError::TrailingBytes {
                offset,
                file_size: bytes.len(),
            });
        }

        Ok(Self { header, operations })
    }
}

/// Encode the source-backed Phoenix TXN v0.1 record subset.
///
/// This writes only the record formats decoded by `TxnStream::parse`. It is
/// not a general XAie transaction encoder, does not synthesize AIE programs,
/// and does not build ERT ctrlcode, PDI, or submit commands.
pub fn encode_txn_stream(
    header: &TxnHeader,
    operations: &[TxnOperation<'_>],
) -> Result<Vec<u8>, TxnError> {
    if header.major != TXN_MAJOR
        || header.minor != TXN_MINOR
        || header.device_generation != TXN_DEVICE_GENERATION
    {
        return Err(TxnError::UnsupportedVersion {
            major: header.major,
            minor: header.minor,
            device_generation: header.device_generation,
        });
    }
    if header.rows == 0 || header.columns == 0 || header.memory_tile_rows > header.rows {
        return Err(TxnError::InvalidHeader("geometry"));
    }

    let operation_count = u32::try_from(operations.len()).map_err(|_| TxnError::SizeOverflow)?;
    let mut total_size = TXN_HEADER_SIZE;
    for (record_index, operation) in operations.iter().enumerate() {
        let record_size = match operation {
            TxnOperation::Write { op_header, .. } => {
                validate_op_header(*op_header, OP_WRITE, record_index, "WRITE")?;
                24usize
            }
            TxnOperation::BlockWrite {
                op_header,
                tile_coordinates,
                payload,
                ..
            } => {
                validate_op_header(*op_header, OP_BLOCKWRITE, record_index, "BLOCKWRITE")?;
                if tile_coordinates & 0xffff_0000 != 0 {
                    return Err(TxnError::InvalidRecord {
                        record_index,
                        field: "BLOCKWRITE reserved coordinate bits",
                        value: *tile_coordinates,
                    });
                }
                if payload.len() % 4 != 0 {
                    return Err(TxnError::InvalidRecord {
                        record_index,
                        field: "BLOCKWRITE payload length (must be divisible by 4)",
                        value: u32::try_from(payload.len()).unwrap_or(u32::MAX),
                    });
                }
                16usize
                    .checked_add(payload.len())
                    .ok_or(TxnError::SizeOverflow)?
            }
            TxnOperation::MaskWrite { op_header, .. } => {
                validate_op_header(*op_header, OP_MASKWRITE, record_index, "MASKWRITE")?;
                28usize
            }
            TxnOperation::Tct { direction, .. } => {
                if *direction > 3 {
                    return Err(TxnError::InvalidRecord {
                        record_index,
                        field: "TCT direction (DMAChannelDir must be 0..=3)",
                        value: u32::from(*direction),
                    });
                }
                16usize
            }
            TxnOperation::DdrPatch { .. } => 48usize,
        };
        total_size = total_size
            .checked_add(record_size)
            .ok_or(TxnError::SizeOverflow)?;
    }
    let total_size_u32 = u32::try_from(total_size).map_err(|_| TxnError::SizeOverflow)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(total_size)
        .map_err(|_| TxnError::AllocationFailed)?;

    let word0 = (u32::from(header.rows) << 24)
        | (u32::from(header.device_generation) << 16)
        | (u32::from(header.minor) << 8)
        | u32::from(header.major);
    let word1 = (u32::from(header.memory_tile_rows) << 8) | u32::from(header.columns);
    push_word(&mut bytes, word0);
    push_word(&mut bytes, word1);
    push_word(&mut bytes, operation_count);
    push_word(&mut bytes, total_size_u32);

    for operation in operations {
        match operation {
            TxnOperation::Write {
                op_header,
                address,
                value,
            } => {
                push_word(&mut bytes, *op_header);
                push_word(&mut bytes, 0);
                push_u64(&mut bytes, *address);
                push_word(&mut bytes, *value);
                push_word(&mut bytes, 24);
            }
            TxnOperation::BlockWrite {
                op_header,
                tile_coordinates,
                address,
                payload,
                ..
            } => {
                let record_size = 16usize
                    .checked_add(payload.len())
                    .ok_or(TxnError::SizeOverflow)?;
                let record_size = u32::try_from(record_size).map_err(|_| TxnError::SizeOverflow)?;
                push_word(&mut bytes, *op_header);
                push_word(&mut bytes, *tile_coordinates);
                push_word(&mut bytes, *address);
                push_word(&mut bytes, record_size);
                bytes.extend_from_slice(payload);
            }
            TxnOperation::MaskWrite {
                op_header,
                address,
                value,
                mask,
            } => {
                push_word(&mut bytes, *op_header);
                push_word(&mut bytes, 0);
                push_u64(&mut bytes, *address);
                push_word(&mut bytes, *value);
                push_word(&mut bytes, *mask);
                push_word(&mut bytes, 28);
            }
            TxnOperation::Tct {
                column,
                row,
                direction,
                channel,
                column_count,
                row_count,
            } => {
                let coordinates =
                    u32::from(*direction) | (u32::from(*row) << 8) | (u32::from(*column) << 16);
                let route = (u32::from(*row_count) << 8)
                    | (u32::from(*column_count) << 16)
                    | (u32::from(*channel) << 24);
                push_word(&mut bytes, OP_TCT);
                push_word(&mut bytes, 16);
                push_word(&mut bytes, coordinates);
                push_word(&mut bytes, route);
            }
            TxnOperation::DdrPatch {
                action,
                register_address,
                argument_index,
                argument_plus,
                ..
            } => {
                push_word(&mut bytes, OP_DDR_PATCH);
                push_word(&mut bytes, 48);
                push_word(&mut bytes, 0);
                push_word(&mut bytes, 0);
                push_word(&mut bytes, *action);
                push_word(&mut bytes, 0);
                push_word(&mut bytes, *register_address);
                push_word(&mut bytes, 0);
                push_word(&mut bytes, *argument_index);
                push_word(&mut bytes, 0);
                push_u64(&mut bytes, *argument_plus);
            }
        }
    }
    debug_assert_eq!(bytes.len(), total_size);
    Ok(bytes)
}

fn validate_op_header(
    op_header: u32,
    expected_opcode: u32,
    record_index: usize,
    name: &'static str,
) -> Result<(), TxnError> {
    if op_header & 0xff != expected_opcode || op_header & 0xff00_0000 != 0 {
        return Err(TxnError::InvalidRecord {
            record_index,
            field: match name {
                "WRITE" => "WRITE opcode/alignment byte",
                "BLOCKWRITE" => "BLOCKWRITE opcode/alignment byte",
                _ => "MASKWRITE opcode/alignment byte",
            },
            value: op_header,
        });
    }
    Ok(())
}

fn push_word(bytes: &mut Vec<u8>, word: u32) {
    bytes.extend_from_slice(&word.to_le_bytes());
}

fn push_u64(bytes: &mut Vec<u8>, value: u64) {
    push_word(bytes, value as u32);
    push_word(bytes, (value >> 32) as u32);
}

fn read_word(bytes: &[u8], offset: usize, record_index: Option<usize>) -> Result<u32, TxnError> {
    let end = offset.checked_add(4).ok_or(TxnError::Truncated {
        record_index,
        offset,
        needed: 4,
        file_size: bytes.len(),
    })?;
    let slice = bytes.get(offset..end).ok_or(TxnError::Truncated {
        record_index,
        offset,
        needed: 4,
        file_size: bytes.len(),
    })?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize, record_index: Option<usize>) -> Result<u64, TxnError> {
    let low = read_word(bytes, offset, record_index)? as u64;
    let high = read_word(bytes, offset + 4, record_index)? as u64;
    Ok(low | (high << 32))
}

fn require_record(
    bytes: &[u8],
    offset: usize,
    size: usize,
    record_index: usize,
) -> Result<(), TxnError> {
    let end = offset.checked_add(size).ok_or(TxnError::Truncated {
        record_index: Some(record_index),
        offset,
        needed: size,
        file_size: bytes.len(),
    })?;
    if end > bytes.len() {
        return Err(TxnError::Truncated {
            record_index: Some(record_index),
            offset,
            needed: size,
            file_size: bytes.len(),
        });
    }
    Ok(())
}

fn expect_zero(
    bytes: &[u8],
    offset: usize,
    record_index: usize,
    field: &'static str,
) -> Result<(), TxnError> {
    let value = read_word(bytes, offset, Some(record_index))?;
    if value != 0 {
        return Err(TxnError::InvalidRecord {
            record_index,
            field,
            value,
        });
    }
    Ok(())
}

fn check_fixed_size(record_index: usize, expected: usize, actual: u32) -> Result<(), TxnError> {
    if actual as u64 != expected as u64 {
        return Err(TxnError::InvalidRecordSize {
            record_index,
            expected,
            actual,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_word(bytes: &mut Vec<u8>, word: u32) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }

    fn header(operation_count: u32, total_size: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        // rows=6, devGen=3, minor=1, major=0; memtile rows=1, columns=4.
        push_word(&mut bytes, 0x0603_0100);
        push_word(&mut bytes, 0x0000_0104);
        push_word(&mut bytes, operation_count);
        push_word(&mut bytes, total_size as u32);
        bytes
    }

    fn fixture_subset() -> Vec<u8> {
        let mut bytes = header(5, 16 + 24 + 24 + 28 + 16 + 48);

        // WRITE32
        // RegOff is u64 in the pinned XAie ABI; non-zero upper words are valid data.
        for word in [0, 0, 0x0000_1000, 0x1234_5678, 0xfeed_beef, 24] {
            push_word(&mut bytes, word);
        }
        // BLOCKWRITE: four-word header plus two opaque payload words.
        for word in [
            0x0020_0001,
            0x0000_0201,
            0x1d000,
            24,
            0x1122_3344,
            0x5566_7788,
        ] {
            push_word(&mut bytes, word);
        }
        // MASKWRITE32
        for word in [3, 0, 0x0000_2000, 0x8765_4321, 0xa5a5_5a5a, 0xffff_0000, 28] {
            push_word(&mut bytes, word);
        }
        // TCT sync; packed fields remain opaque.
        for word in [128, 16, 0x0002_0100, 0x0304_0500] {
            push_word(&mut bytes, word);
        }
        // DDR_PATCH (action is data, not a reserved field).
        for word in [
            129,
            48,
            0,
            0,
            0,
            0,
            0x3000,
            0,
            7,
            0,
            0x89ab_cdef,
            0x0123_4567,
        ] {
            push_word(&mut bytes, word);
        }
        bytes
    }

    #[test]
    fn source_backed_txn_writer_round_trips_every_supported_record() {
        let bytes = fixture_subset();
        let parsed = TxnStream::parse(&bytes).unwrap();
        let mut stale_header = parsed.header;
        stale_header.operation_count = 0;
        stale_header.total_size = 0;
        let encoded = encode_txn_stream(&stale_header, &parsed.operations).unwrap();
        assert_eq!(encoded, bytes);
        assert_eq!(TxnStream::parse(&encoded).unwrap(), parsed);
    }

    #[test]
    fn txn_writer_rejects_unaligned_blockwrite_payload_and_invalid_tct_direction() {
        let bytes = fixture_subset();
        let parsed = TxnStream::parse(&bytes).unwrap();
        let mut operations = parsed.operations.clone();
        operations[1] = TxnOperation::BlockWrite {
            record_offset: 0,
            payload_offset: 0,
            op_header: 1,
            tile_coordinates: 0,
            address: 0,
            payload: &[1, 2, 3],
        };
        assert!(matches!(
            encode_txn_stream(&parsed.header, &operations),
            Err(TxnError::InvalidRecord {
                field: "BLOCKWRITE payload length (must be divisible by 4)",
                ..
            })
        ));

        operations[1] = parsed.operations[1].clone();
        operations[3] = TxnOperation::Tct {
            column: 0,
            row: 0,
            direction: 4,
            channel: 0,
            column_count: 1,
            row_count: 1,
        };
        assert!(matches!(
            encode_txn_stream(&parsed.header, &operations),
            Err(TxnError::InvalidRecord {
                field: "TCT direction (DMAChannelDir must be 0..=3)",
                ..
            })
        ));
    }

    #[test]
    fn txn_writer_rejects_invalid_header_and_record_fields() {
        let bytes = fixture_subset();
        let mut parsed = TxnStream::parse(&bytes).unwrap();
        let mut bad_header = parsed.header;
        bad_header.columns = 0;
        assert!(matches!(
            encode_txn_stream(&bad_header, &parsed.operations),
            Err(TxnError::InvalidHeader("geometry"))
        ));

        parsed.operations[0] = TxnOperation::Write {
            op_header: 0x0100_0000,
            address: 0,
            value: 0,
        };
        assert!(matches!(
            encode_txn_stream(&parsed.header, &parsed.operations),
            Err(TxnError::InvalidRecord {
                field: "WRITE opcode/alignment byte",
                ..
            })
        ));
    }

    #[test]
    fn decodes_hex_word_lines_as_little_endian_bytes() {
        let bytes = decode_hex_words("06030100\n00000104\n00000001\n00000020\n")
            .expect("valid compiler hex word text should decode");
        assert_eq!(
            bytes,
            [
                0x00, 0x01, 0x03, 0x06, 0x04, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x20, 0x00,
                0x00, 0x00
            ]
        );
    }

    #[test]
    fn compiler_hex_text_round_trips_into_the_supported_txn_parser() {
        let original = fixture_subset();
        let text = original
            .chunks_exact(4)
            .map(|bytes| {
                let word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                format!("{word:08x}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let decoded = decode_hex_words(&text).expect("compiler text should decode");
        assert_eq!(decoded, original);
        let parsed = TxnStream::parse(&decoded).expect("decoded stream should parse");
        assert_eq!(parsed.operations.len(), 5);
    }
    #[test]
    fn rejects_invalid_hex_word_lines() {
        for text in ["", "not-hex\n", "100000000\n", "1234\n\n5678\n"] {
            assert!(matches!(
                decode_hex_words(text),
                Err(TxnError::InvalidHexWord { .. })
            ));
        }
    }
    #[test]
    fn parses_all_five_source_backed_record_encodings() {
        let bytes = fixture_subset();
        let parsed = TxnStream::parse(&bytes).expect("synthetic TXN subset should parse");
        assert_eq!(parsed.header.operation_count, 5);
        assert_eq!(parsed.operations.len(), 5);
        assert_eq!(
            parsed.operations[0],
            TxnOperation::Write {
                op_header: 0,
                address: 0x1234_5678_0000_1000,
                value: 0xfeed_beef
            }
        );
        assert_eq!(
            parsed.operations[1],
            TxnOperation::BlockWrite {
                record_offset: 40,
                payload_offset: 56,
                op_header: 0x0020_0001,
                tile_coordinates: 0x0000_0201,
                address: 0x1d000,
                payload: &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55],
            }
        );
        assert_eq!(
            parsed.operations[2],
            TxnOperation::MaskWrite {
                op_header: 3,
                address: 0x8765_4321_0000_2000,
                value: 0xa5a5_5a5a,
                mask: 0xffff_0000,
            }
        );
        assert_eq!(
            parsed.operations[3],
            TxnOperation::Tct {
                direction: 0,
                row: 1,
                column: 2,
                row_count: 5,
                column_count: 4,
                channel: 3,
            }
        );
        assert_eq!(
            parsed.operations[4],
            TxnOperation::DdrPatch {
                record_offset: 108,
                action: 0,
                register_address: 0x3000,
                argument_index: 7,
                argument_plus: 0x0123_4567_89ab_cdef,
            }
        );
    }

    #[test]
    fn rejects_nonzero_tct_reserved_coordinate_bits() {
        let mut bytes = fixture_subset();
        let coordinates_word = TXN_HEADER_SIZE + 24 + 24 + 28 + 8;
        bytes[coordinates_word..coordinates_word + 4]
            .copy_from_slice(&0x0102_0100u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "TCT reserved coordinate bits",
                ..
            })
        ));
    }

    #[test]
    fn rejects_nonzero_tct_reserved_route_bits() {
        let mut bytes = fixture_subset();
        let route_word = TXN_HEADER_SIZE + 24 + 24 + 28 + 12;
        bytes[route_word..route_word + 4].copy_from_slice(&0x0304_0501u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "TCT reserved route bits",
                ..
            })
        ));
    }

    #[test]
    fn rejects_nonzero_blockwrite_reserved_coordinate_bits() {
        let mut bytes = fixture_subset();
        let coordinate_word = TXN_HEADER_SIZE + 24 + 4;
        bytes[coordinate_word..coordinate_word + 4].copy_from_slice(&0x0001_0201u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "BLOCKWRITE reserved coordinate bits",
                ..
            })
        ));
    }

    #[test]
    fn preserves_real_xaie_opcode_header_coordinates() {
        let mut bytes = fixture_subset();
        // XAie_OpHdr is { Op, Col, Row } followed by one alignment byte.
        // A non-zero row byte is part of the operation header, not an opcode.
        bytes[16..20].copy_from_slice(&0x0014_0000u32.to_le_bytes());
        let parsed = TxnStream::parse(&bytes).expect("coordinate-bearing WRITE should parse");
        assert_eq!(
            parsed.operations[0],
            TxnOperation::Write {
                op_header: 0x0014_0000,
                address: 0x1234_5678_0000_1000,
                value: 0xfeed_beef,
            }
        );
    }

    #[test]
    fn preserves_real_xaie_blockwrite_header_coordinates() {
        let bytes = fixture_subset();
        let parsed = TxnStream::parse(&bytes).expect("coordinate-bearing BLOCKWRITE should parse");
        assert_eq!(
            parsed.operations[1],
            TxnOperation::BlockWrite {
                record_offset: 40,
                payload_offset: 56,
                op_header: 0x0020_0001,
                tile_coordinates: 0x0000_0201,
                address: 0x1d000,
                payload: &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55],
            }
        );
    }

    #[test]
    fn rejects_nonzero_xaie_opcode_header_alignment_byte() {
        let mut bytes = fixture_subset();
        bytes[16..20].copy_from_slice(&0x0100_0000u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "WRITE alignment byte",
                ..
            })
        ));
    }

    #[test]
    fn rejects_unsupported_opcode_low_byte() {
        let mut bytes = header(1, 32);
        for word in [0x0001_0002, 0, 0, 0] {
            push_word(&mut bytes, word);
        }
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::UnsupportedOpcode { .. })
        ));
    }

    #[test]
    fn rejects_unsupported_version_and_generation() {
        let mut bytes = fixture_subset();
        bytes[2] = 4;
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn rejects_declared_size_mismatch() {
        let mut bytes = fixture_subset();
        let declared_size = (bytes.len() as u32) - 1;
        bytes[12..16].copy_from_slice(&declared_size.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidHeader("declared total size"))
        ));
    }

    #[test]
    fn rejects_count_mismatch_and_trailing_bytes() {
        let mut bytes = fixture_subset();
        bytes[8..12].copy_from_slice(&4u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::TrailingBytes { .. })
        ));
    }

    #[test]
    fn rejects_fixed_record_size_mismatch() {
        let mut bytes = fixture_subset();
        bytes[16 + 20..16 + 24].copy_from_slice(&20u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecordSize { .. })
        ));
    }

    #[test]
    fn rejects_nonzero_source_reserved_fields() {
        let mut bytes = fixture_subset();
        bytes[16 + 4..16 + 8].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord { .. })
        ));
    }

    #[test]
    fn rejects_truncated_blockwrite_payload() {
        let mut bytes = header(1, 32);
        for word in [1, 0, 0x1d000, 24] {
            push_word(&mut bytes, word);
        }
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::Truncated { .. })
        ));
    }

    #[test]
    fn rejects_misaligned_or_short_blockwrite_size() {
        for size in [12u32, 18u32] {
            let mut bytes = header(1, 16 + 16);
            for word in [1, 0, 0x1d000, size] {
                push_word(&mut bytes, word);
            }
            assert!(matches!(
                TxnStream::parse(&bytes),
                Err(TxnError::InvalidRecord { .. })
            ));
        }
    }

    #[test]
    fn decodes_ddr_patch_action_and_rejects_alignment_padding() {
        let mut bytes = fixture_subset();
        let patch_offset = TXN_HEADER_SIZE + 24 + 24 + 28 + 16;

        // XAie patch_op_t: action is word 4; word 5 is u64 alignment padding.
        bytes[patch_offset + 16..patch_offset + 20].copy_from_slice(&7u32.to_le_bytes());
        let parsed = TxnStream::parse(&bytes).expect("non-zero action should be decoded");
        assert!(matches!(
            parsed.operations[4],
            TxnOperation::DdrPatch { action: 7, .. }
        ));

        bytes[patch_offset + 20..patch_offset + 24].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "DDR_PATCH reserved word 5",
                ..
            })
        ));
    }

    #[test]
    fn rejects_tct_direction_outside_pinned_dma_channel_enum() {
        let mut bytes = header(1, 32);
        for word in [128, 16, 4, 0] {
            push_word(&mut bytes, word);
        }
        assert!(matches!(
            TxnStream::parse(&bytes),
            Err(TxnError::InvalidRecord {
                field: "TCT direction (DMAChannelDir must be 0..=3)",
                ..
            })
        ));
    }

    #[test]
    fn decodes_all_pinned_tct_direction_values() {
        for direction in 0..=3u32 {
            let mut bytes = header(1, 32);
            for word in [
                128,
                16,
                direction | (2 << 8) | (1 << 16),
                (3 << 8) | (4 << 16) | (5 << 24),
            ] {
                push_word(&mut bytes, word);
            }
            let parsed = TxnStream::parse(&bytes).expect("valid DMAChannelDir should parse");
            assert!(matches!(
                parsed.operations[0],
                TxnOperation::Tct { direction: value, column: 1, row: 2, channel: 5, column_count: 4, row_count: 3 }
                    if value == direction as u8
            ));
        }
    }
}
