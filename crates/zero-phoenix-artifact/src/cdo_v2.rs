//! Strict, host-only parser for the Phoenix CDO v2 command subset observed in
//! the IREE/Bootgen fixture. Unknown opcodes fail closed; this is not a
//! general-purpose CDO implementation and never accesses an NPU device.

use std::{error::Error, fmt};

pub const CDO_V2_ID: u32 = 0x004f_4443;
pub const CDO_V2_VERSION: u32 = 0x0000_0200;

const CMD_WRITE: u16 = 0x0103;
const CMD_MASK_WRITE: u16 = 0x0102;
const CMD_DMA_WRITE: u16 = 0x0105;
const CMD_MASK_WRITE64: u16 = 0x0107;
const CMD_WRITE64: u16 = 0x0108;
const CMD_NOP: u16 = 0x0111;
const CMD_END_MARK: u16 = 0x0100;
const CMD_END_SENTINEL: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CdoParseError {
    NotWordAligned {
        byte_len: usize,
    },
    HeaderTooShort {
        word_count: usize,
    },
    InvalidHeaderWords {
        actual: u32,
    },
    InvalidIdentifier {
        actual: u32,
    },
    UnsupportedVersion {
        actual: u32,
    },
    LengthMismatch {
        declared_words: u32,
        actual_words: usize,
    },
    HeaderChecksumMismatch {
        expected: u32,
        actual: u32,
    },
    TruncatedExtendedLength {
        offset_words: usize,
    },
    TruncatedCommand {
        offset_words: usize,
        declared_args: usize,
        remaining: usize,
    },
    UnsupportedOpcode {
        opcode: u16,
        offset_words: usize,
    },
    InvalidArgumentCount {
        opcode: u16,
        offset_words: usize,
        expected: &'static str,
        actual: usize,
    },
    IntegerOverflow,
}

impl fmt::Display for CdoParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWordAligned { byte_len } => write!(f, "CDO byte length {byte_len} is not word-aligned"),
            Self::HeaderTooShort { word_count } => write!(f, "CDO has {word_count} words; five-word header required"),
            Self::InvalidHeaderWords { actual } => write!(f, "CDO header declares {actual} words after the length field; expected 4"),
            Self::InvalidIdentifier { actual } => write!(f, "invalid CDO identifier {actual:#010x}"),
            Self::UnsupportedVersion { actual } => write!(f, "unsupported CDO version {actual:#010x}; expected v2.0"),
            Self::LengthMismatch { declared_words, actual_words } => write!(f, "CDO declares {declared_words} payload words but contains {actual_words}"),
            Self::HeaderChecksumMismatch { expected, actual } => write!(f, "CDO header checksum mismatch: expected {expected:#010x}, got {actual:#010x}"),
            Self::TruncatedExtendedLength { offset_words } => write!(f, "truncated extended command length at word {offset_words}"),
            Self::TruncatedCommand { offset_words, declared_args, remaining } => write!(f, "command at word {offset_words} declares {declared_args} arguments but only {remaining} remain"),
            Self::UnsupportedOpcode { opcode, offset_words } => write!(f, "unsupported CDO opcode {opcode:#06x} at word {offset_words}"),
            Self::InvalidArgumentCount { opcode, offset_words, expected, actual } => write!(f, "opcode {opcode:#06x} at word {offset_words} expects {expected} arguments, got {actual}"),
            Self::IntegerOverflow => write!(f, "CDO length arithmetic overflow"),
        }
    }
}

impl Error for CdoParseError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdoCommandKind {
    Write { address: u64, value: u32 },
    MaskWrite { address: u64, mask: u32, value: u32 },
    DmaWrite { address: u64 },
    Nop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdoCommand {
    /// Offset of the command header relative to the beginning of this CDO.
    pub offset_words: usize,
    /// Original opcode, including whether the address used the 32- or 64-bit form.
    pub opcode: u16,
    /// Raw command argument words, preserved exactly as decoded little-endian u32s.
    pub raw_arguments: Vec<u32>,
    /// Canonical command fields for the supported observed subset.
    pub kind: CdoCommandKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdoV2 {
    pub declared_payload_words: u32,
    pub checksum: u32,
    pub commands: Vec<CdoCommand>,
}

fn read_words(bytes: &[u8]) -> Result<Vec<u32>, CdoParseError> {
    if bytes.len() % 4 != 0 {
        return Err(CdoParseError::NotWordAligned {
            byte_len: bytes.len(),
        });
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect())
}

/// Parse a CDO v2.0 file using the little-endian representation emitted by
/// the retained Phoenix fixture. Only WRITE, MASK_WRITE, DMA_WRITE and NOP
/// families are admitted. Any other command is rejected rather than skipped.
pub fn parse_cdo_v2(bytes: &[u8]) -> Result<CdoV2, CdoParseError> {
    let words = read_words(bytes)?;
    if words.len() < 5 {
        return Err(CdoParseError::HeaderTooShort {
            word_count: words.len(),
        });
    }
    if words[0] != 4 {
        return Err(CdoParseError::InvalidHeaderWords { actual: words[0] });
    }
    if words[1] != CDO_V2_ID {
        return Err(CdoParseError::InvalidIdentifier { actual: words[1] });
    }
    if words[2] != CDO_V2_VERSION {
        return Err(CdoParseError::UnsupportedVersion { actual: words[2] });
    }
    let declared_payload_words = words[3];
    let actual_payload_words = words
        .len()
        .checked_sub(5)
        .ok_or(CdoParseError::IntegerOverflow)?;
    if declared_payload_words as usize != actual_payload_words {
        return Err(CdoParseError::LengthMismatch {
            declared_words: declared_payload_words,
            actual_words: actual_payload_words,
        });
    }
    let expected_checksum = !(words[0]
        .wrapping_add(words[1])
        .wrapping_add(words[2])
        .wrapping_add(words[3]));
    if words[4] != expected_checksum {
        return Err(CdoParseError::HeaderChecksumMismatch {
            expected: expected_checksum,
            actual: words[4],
        });
    }

    let mut commands = Vec::new();
    let mut cursor = 5usize;
    while cursor < words.len() {
        let command_offset = cursor;
        let header = words[cursor];
        cursor += 1;
        if header == CMD_END_SENTINEL {
            break;
        }
        let opcode = (header & 0xffff) as u16;
        let mut argument_count = ((header >> 16) & 0xff) as usize;
        if opcode == CMD_END_MARK {
            if argument_count != 0 {
                return Err(CdoParseError::InvalidArgumentCount {
                    opcode,
                    offset_words: command_offset,
                    expected: "zero",
                    actual: argument_count,
                });
            }
            break;
        }
        if argument_count == 0xff {
            let Some(&extended) = words.get(cursor) else {
                return Err(CdoParseError::TruncatedExtendedLength {
                    offset_words: command_offset,
                });
            };
            argument_count =
                usize::try_from(extended).map_err(|_| CdoParseError::IntegerOverflow)?;
            cursor += 1;
        }
        let end = cursor
            .checked_add(argument_count)
            .ok_or(CdoParseError::IntegerOverflow)?;
        if end > words.len() {
            return Err(CdoParseError::TruncatedCommand {
                offset_words: command_offset,
                declared_args: argument_count,
                remaining: words.len() - cursor,
            });
        }
        let args = words[cursor..end].to_vec();
        let kind = match opcode {
            CMD_WRITE if args.len() == 2 => CdoCommandKind::Write {
                address: args[0] as u64,
                value: args[1],
            },
            CMD_WRITE64 if args.len() == 3 => CdoCommandKind::Write {
                address: ((args[0] as u64) << 32) | args[1] as u64,
                value: args[2],
            },
            CMD_MASK_WRITE if args.len() == 3 => CdoCommandKind::MaskWrite {
                address: args[0] as u64,
                mask: args[1],
                value: args[2],
            },
            CMD_MASK_WRITE64 if args.len() == 4 => CdoCommandKind::MaskWrite {
                address: ((args[0] as u64) << 32) | args[1] as u64,
                mask: args[2],
                value: args[3],
            },
            CMD_DMA_WRITE if args.len() >= 2 => CdoCommandKind::DmaWrite {
                address: ((args[0] as u64) << 32) | args[1] as u64,
            },
            CMD_NOP => CdoCommandKind::Nop,
            CMD_WRITE | CMD_WRITE64 => {
                return Err(CdoParseError::InvalidArgumentCount {
                    opcode,
                    offset_words: command_offset,
                    expected: if opcode == CMD_WRITE { "2" } else { "3" },
                    actual: args.len(),
                });
            }
            CMD_MASK_WRITE | CMD_MASK_WRITE64 => {
                return Err(CdoParseError::InvalidArgumentCount {
                    opcode,
                    offset_words: command_offset,
                    expected: if opcode == CMD_MASK_WRITE { "3" } else { "4" },
                    actual: args.len(),
                });
            }
            CMD_DMA_WRITE => {
                return Err(CdoParseError::InvalidArgumentCount {
                    opcode,
                    offset_words: command_offset,
                    expected: "at least 2",
                    actual: args.len(),
                });
            }
            _ => {
                return Err(CdoParseError::UnsupportedOpcode {
                    opcode,
                    offset_words: command_offset,
                })
            }
        };
        commands.push(CdoCommand {
            offset_words: command_offset,
            opcode,
            raw_arguments: args,
            kind,
        });
        cursor = end;
    }

    if cursor != words.len() {
        // A terminator is accepted only when it is the final word. This keeps
        // unexplained trailing data from silently disappearing.
        return Err(CdoParseError::LengthMismatch {
            declared_words: declared_payload_words,
            actual_words: cursor.saturating_sub(5),
        });
    }

    Ok(CdoV2 {
        declared_payload_words,
        checksum: words[4],
        commands,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdoSemanticDifference {
    pub semantic_index: usize,
    pub input_file_index: Option<usize>,
    pub input_offset_words: Option<usize>,
    pub output_offset_words: Option<usize>,
    pub input_kind: Option<CdoCommandKind>,
    pub output_kind: Option<CdoCommandKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdoSemanticComparison {
    pub input_semantic_commands: usize,
    pub output_semantic_commands: usize,
    pub first_difference: Option<CdoSemanticDifference>,
}

impl CdoSemanticComparison {
    pub fn is_equivalent(&self) -> bool {
        self.first_difference.is_none()
            && self.input_semantic_commands == self.output_semantic_commands
    }
}

fn command_semantics_match(input: &CdoCommand, output: &CdoCommand) -> bool {
    if input.kind != output.kind {
        return false;
    }
    match input.kind {
        CdoCommandKind::DmaWrite { .. } => {
            input.raw_arguments.get(2..) == output.raw_arguments.get(2..)
        }
        _ => true,
    }
}

/// Compare the semantic command stream from multiple source CDOs, in caller
/// supplied BIF order, with one merged output CDO. NOP records are omitted
/// from the semantic stream because this comparison does not attribute
/// padding or prove alignment. DMA payload words are compared byte-for-byte.
pub fn compare_cdo_semantics(inputs: &[&CdoV2], output: &CdoV2) -> CdoSemanticComparison {
    let input_commands: Vec<(usize, &CdoCommand)> = inputs
        .iter()
        .enumerate()
        .flat_map(|(file_index, cdo)| {
            cdo.commands
                .iter()
                .filter(|command| command.kind != CdoCommandKind::Nop)
                .map(move |command| (file_index, command))
        })
        .collect();
    let output_commands: Vec<&CdoCommand> = output
        .commands
        .iter()
        .filter(|command| command.kind != CdoCommandKind::Nop)
        .collect();

    let shared = input_commands.len().min(output_commands.len());
    let mut first_difference = None;
    for index in 0..shared {
        let (file_index, input) = input_commands[index];
        let actual = output_commands[index];
        if !command_semantics_match(input, actual) {
            first_difference = Some(CdoSemanticDifference {
                semantic_index: index,
                input_file_index: Some(file_index),
                input_offset_words: Some(input.offset_words),
                output_offset_words: Some(actual.offset_words),
                input_kind: Some(input.kind.clone()),
                output_kind: Some(actual.kind.clone()),
            });
            break;
        }
    }
    if first_difference.is_none() && input_commands.len() != output_commands.len() {
        let index = shared;
        let (input_file_index, input_offset_words, input_kind) = input_commands
            .get(index)
            .map(|(file, command)| {
                (
                    Some(*file),
                    Some(command.offset_words),
                    Some(command.kind.clone()),
                )
            })
            .unwrap_or((None, None, None));
        let (output_offset_words, output_kind) = output_commands
            .get(index)
            .map(|command| (Some(command.offset_words), Some(command.kind.clone())))
            .unwrap_or((None, None));
        first_difference = Some(CdoSemanticDifference {
            semantic_index: index,
            input_file_index,
            input_offset_words,
            output_offset_words,
            input_kind,
            output_kind,
        });
    }

    CdoSemanticComparison {
        input_semantic_commands: input_commands.len(),
        output_semantic_commands: output_commands.len(),
        first_difference,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(payload: &[u32]) -> Vec<u8> {
        let mut words = vec![4, CDO_V2_ID, CDO_V2_VERSION, payload.len() as u32, 0];
        words[4] = !(words[0]
            .wrapping_add(words[1])
            .wrapping_add(words[2])
            .wrapping_add(words[3]));
        words.extend_from_slice(payload);
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    #[test]
    fn semantic_comparison_ignores_nop_growth_and_normalises_write_width() {
        let input_a = parse_cdo_v2(&fixture(&[
            (3 << 16) | CMD_WRITE64 as u32,
            0,
            0x1234,
            0x55,
            (0 << 16) | CMD_NOP as u32,
        ]))
        .unwrap();
        let input_b = parse_cdo_v2(&fixture(&[
            (4 << 16) | CMD_MASK_WRITE64 as u32,
            0,
            0x5678,
            0xff,
            0x11,
        ]))
        .unwrap();
        let output = parse_cdo_v2(&fixture(&[
            (1 << 16) | CMD_NOP as u32,
            0,
            (2 << 16) | CMD_WRITE as u32,
            0x1234,
            0x55,
            (3 << 16) | CMD_MASK_WRITE as u32,
            0x5678,
            0xff,
            0x11,
        ]))
        .unwrap();
        let comparison = compare_cdo_semantics(&[&input_a, &input_b], &output);
        assert!(comparison.is_equivalent());
        assert_eq!(comparison.input_semantic_commands, 2);
        assert_eq!(comparison.output_semantic_commands, 2);
    }

    #[test]
    fn semantic_comparison_detects_dma_payload_changes() {
        let input = parse_cdo_v2(&fixture(&[
            (4 << 16) | CMD_DMA_WRITE as u32,
            0,
            0xf600_1000,
            0x1111,
            0x2222,
        ]))
        .unwrap();
        let output = parse_cdo_v2(&fixture(&[
            (4 << 16) | CMD_DMA_WRITE as u32,
            0,
            0xf600_1000,
            0x1111,
            0x3333,
        ]))
        .unwrap();
        let comparison = compare_cdo_semantics(&[&input], &output);
        assert!(!comparison.is_equivalent());
        assert_eq!(comparison.first_difference.unwrap().semantic_index, 0);
    }

    #[test]
    fn parses_64_bit_write_and_compact_32_bit_write_as_same_semantics() {
        let wide = parse_cdo_v2(&fixture(&[
            (3 << 16) | CMD_WRITE64 as u32,
            1,
            0x2345_6789,
            0xaabb_ccdd,
        ]))
        .unwrap();
        let compact = parse_cdo_v2(&fixture(&[
            (2 << 16) | CMD_WRITE as u32,
            0x2345_6789,
            0xaabb_ccdd,
        ]))
        .unwrap();
        assert_eq!(wide.commands[0].kind, compact.commands[0].kind);
        assert_eq!(
            wide.commands[0].kind,
            CdoCommandKind::Write {
                address: 0x2345_6789,
                value: 0xaabb_ccdd
            }
        );
    }

    #[test]
    fn parses_64_bit_mask_write_and_compact_form() {
        let wide = parse_cdo_v2(&fixture(&[
            (4 << 16) | CMD_MASK_WRITE64 as u32,
            0,
            0x1234,
            0xffff,
            0x55,
        ]))
        .unwrap();
        let compact = parse_cdo_v2(&fixture(&[
            (3 << 16) | CMD_MASK_WRITE as u32,
            0x1234,
            0xffff,
            0x55,
        ]))
        .unwrap();
        assert_eq!(wide.commands[0].kind, compact.commands[0].kind);
    }

    #[test]
    fn parses_dma_write_and_preserves_payload_words() {
        let parsed = parse_cdo_v2(&fixture(&[
            (4 << 16) | CMD_DMA_WRITE as u32,
            0,
            0xf600_1000,
            0x1111,
            0x2222,
        ]))
        .unwrap();
        assert_eq!(
            parsed.commands[0].kind,
            CdoCommandKind::DmaWrite {
                address: 0xf600_1000
            }
        );
        assert_eq!(&parsed.commands[0].raw_arguments[2..], &[0x1111, 0x2222]);
    }

    #[test]
    fn parses_nop_payload_without_assuming_generated_padding() {
        let parsed = parse_cdo_v2(&fixture(&[(2 << 16) | CMD_NOP as u32, 0, 0])).unwrap();
        assert_eq!(parsed.commands[0].kind, CdoCommandKind::Nop);
        assert_eq!(parsed.commands[0].raw_arguments, vec![0, 0]);
    }

    #[test]
    fn rejects_unknown_opcodes_fail_closed() {
        assert!(matches!(
            parse_cdo_v2(&fixture(&[(0 << 16) | 0x777 as u32])),
            Err(CdoParseError::UnsupportedOpcode { opcode: 0x777, .. })
        ));
    }

    #[test]
    fn rejects_truncated_command_payload() {
        assert!(matches!(
            parse_cdo_v2(&fixture(&[(3 << 16) | CMD_WRITE64 as u32, 0, 0])),
            Err(CdoParseError::TruncatedCommand { .. })
        ));
    }

    #[test]
    fn parses_extended_argument_count_without_losing_raw_words() {
        let mut payload = vec![(0xff << 16) | CMD_NOP as u32, 255];
        payload.extend(vec![0x5a5a_5a5a; 255]);
        let parsed = parse_cdo_v2(&fixture(&payload)).unwrap();
        assert_eq!(parsed.commands.len(), 1);
        assert_eq!(parsed.commands[0].raw_arguments.len(), 255);
        assert!(parsed.commands[0]
            .raw_arguments
            .iter()
            .all(|word| *word == 0x5a5a_5a5a));
    }

    #[test]
    fn rejects_declared_payload_length_mismatch() {
        let mut bytes = fixture(&[]);
        bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            parse_cdo_v2(&bytes),
            Err(CdoParseError::LengthMismatch { .. })
        ));
    }

    #[test]
    fn rejects_bad_header_checksum() {
        let mut bytes = fixture(&[]);
        bytes[16] ^= 1;
        assert!(matches!(
            parse_cdo_v2(&bytes),
            Err(CdoParseError::HeaderChecksumMismatch { .. })
        ));
    }

    #[test]
    fn rejects_trailing_words_after_terminator() {
        assert!(matches!(
            parse_cdo_v2(&fixture(&[(0 << 16) | CMD_END_MARK as u32, 0])),
            Err(CdoParseError::LengthMismatch { .. })
        ));
    }
}
