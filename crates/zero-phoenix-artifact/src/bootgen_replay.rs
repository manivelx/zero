//! Source-pinned, host-only replay of Bootgen 2024.1 CDO v2 auto-alignment.
//!
//! Scope is deliberately limited to the observed CDO command subset. Each
//! input stream is encoded independently from a five-word header position,
//! then its header is stripped and its body appended in caller-supplied BIF
//! order, matching VersalImageHeader::ParseCdos at the pinned Bootgen commit.

use crate::{CdoCommandKind, CdoV2};

const CDO_V2_ID: u32 = 0x004f_4443;
const CDO_V2_VERSION: u32 = 0x0000_0200;
const CMD_MASK_WRITE: u16 = 0x0102;
const CMD_WRITE: u16 = 0x0103;
const CMD_DMA_WRITE: u16 = 0x0105;
const CMD_MASK_WRITE64: u16 = 0x0107;
const CMD_WRITE64: u16 = 0x0108;
const CMD_NOP: u16 = 0x0111;
const NPI_START: u64 = 0xf600_0000;
const NPI_END: u64 = 0xf800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootgenPaddingEvent {
    pub input_file_index: usize,
    pub source_command_offset_words: usize,
    /// Total words in the generated NOP record (header plus zero payload).
    pub padding_words: usize,
    pub position_before_padding: usize,
    /// Position immediately after the DMA_WRITE header and its two address words.
    pub position_after_dma_header: usize,
    pub destination_word_lane: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootgenInputReplay {
    pub input_file_index: usize,
    pub source_commands: usize,
    pub source_nop_records: usize,
    pub generated_padding_records: usize,
    pub generated_padding_words: usize,
    pub encoded_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootgenReplay {
    /// Complete merged CDO v2.0 bytes, including its regenerated five-word header.
    pub merged_bytes: Vec<u8>,
    pub inputs: Vec<BootgenInputReplay>,
    pub padding_events: Vec<BootgenPaddingEvent>,
}

fn push_header(words: &mut Vec<u32>, opcode: u16, argument_count: usize) -> Result<(), String> {
    let count = u32::try_from(argument_count).map_err(|_| "CDO argument count exceeds u32")?;
    if argument_count < 255 {
        words.push((count << 16) | opcode as u32);
    } else {
        words.push((255 << 16) | opcode as u32);
        words.push(count);
    }
    Ok(())
}

fn push_write(words: &mut Vec<u32>, address: u64, value: u32) -> Result<(), String> {
    if address >> 32 == 0 {
        push_header(words, CMD_WRITE, 2)?;
        words.push(address as u32);
    } else {
        push_header(words, CMD_WRITE64, 3)?;
        words.push((address >> 32) as u32);
        words.push(address as u32);
    }
    words.push(value);
    Ok(())
}

fn push_mask_write(
    words: &mut Vec<u32>,
    address: u64,
    mask: u32,
    value: u32,
) -> Result<(), String> {
    if address >> 32 == 0 {
        push_header(words, CMD_MASK_WRITE, 3)?;
        words.push(address as u32);
    } else {
        push_header(words, CMD_MASK_WRITE64, 4)?;
        words.push((address >> 32) as u32);
        words.push(address as u32);
    }
    words.push(mask);
    words.push(value);
    Ok(())
}

fn push_generated_padding(words: &mut Vec<u32>, padding_words: usize) -> Result<(), String> {
    if padding_words == 0 || padding_words > 3 {
        return Err(format!(
            "Bootgen padding width {padding_words} is outside 1..=3"
        ));
    }
    push_header(words, CMD_NOP, padding_words - 1)?;
    let new_len = words.len() + padding_words - 1;
    words.resize(new_len, 0);
    Ok(())
}

fn encode_dma_write(
    words: &mut Vec<u32>,
    input_file_index: usize,
    source_command_offset_words: usize,
    raw_arguments: &[u32],
    padding_events: &mut Vec<BootgenPaddingEvent>,
) -> Result<(usize, usize), String> {
    if raw_arguments.len() < 2 {
        return Err("DMA_WRITE is missing its 64-bit address".into());
    }
    let address = ((raw_arguments[0] as u64) << 32) | raw_arguments[1] as u64;
    let payload = &raw_arguments[2..];
    let payload_count = payload.len();

    // decode_v2_cmd maps DMA_WRITE with one payload word to CdoCmdWrite(count=1).
    if payload_count == 1 {
        push_write(words, address, payload[0])?;
        return Ok((0, 0));
    }

    let mut destination = address;
    let mut payload_start = 0usize;
    let mut count = payload_count;
    // Bootgen's EDT-983251 workaround scalarizes leading/trailing words only
    // for writes in the NPI address window, to meet 16-byte address/size rules.
    // Non-NPI DMA_WRITE commands retain their complete payload unchanged.
    let trailing_count = if (NPI_START..NPI_END).contains(&destination) {
        while count > 0 && ((destination >> 2) & 3) != 0 {
            push_write(words, destination, payload[payload_start])?;
            destination = destination
                .checked_add(4)
                .ok_or("DMA_WRITE address overflow while scalarizing head")?;
            payload_start += 1;
            count -= 1;
        }
        let tail = count & 3;
        count -= tail;
        tail
    } else {
        0
    };
    let position_before_alignment = words.len();
    let destination_word_lane = ((destination >> 2) & 3) as usize;
    let mut padding = 0usize;
    let position_after_dma_header;

    loop {
        if padding > 0 {
            push_generated_padding(words, padding)?;
        }
        push_header(words, CMD_DMA_WRITE, 2 + count)?;
        words.push((destination >> 32) as u32);
        words.push(destination as u32);

        // auto_align is enabled by cdocmd_post_process_cdo(). The DMA payload
        // starts in the same 4-word lane as the destination word address.
        if words.len() & 3 == destination_word_lane {
            position_after_dma_header = words.len();
            break;
        }
        padding += 1;
        if padding >= 4 {
            return Err(
                "Bootgen DMA_WRITE alignment did not converge within three NOP words".into(),
            );
        }
        words.truncate(position_before_alignment);
    }

    if padding > 0 {
        padding_events.push(BootgenPaddingEvent {
            input_file_index,
            source_command_offset_words,
            padding_words: padding,
            position_before_padding: position_before_alignment,
            position_after_dma_header,
            destination_word_lane,
        });
    }

    words.extend_from_slice(&payload[payload_start..payload_start + count]);

    // Any 1..3-word NPI tail is emitted as scalar WRITE commands.
    let mut tail_address = destination
        .checked_add((count as u64) * 4)
        .ok_or("DMA_WRITE address overflow while scalarizing tail")?;
    for value in &payload[payload_start + count..] {
        push_write(words, tail_address, *value)?;
        tail_address = tail_address
            .checked_add(4)
            .ok_or("DMA_WRITE address overflow while scalarizing tail")?;
    }

    Ok((if padding > 0 { 1 } else { 0 }, padding))
}

fn encode_one_input(
    input_file_index: usize,
    input: &CdoV2,
    all_padding_events: &mut Vec<BootgenPaddingEvent>,
) -> Result<(Vec<u32>, BootgenInputReplay), String> {
    // encode_v2 starts every independently post-processed input at word 5.
    let mut words = vec![4, CDO_V2_ID, CDO_V2_VERSION, 0, 0];
    let mut generated_records = 0usize;
    let mut generated_words = 0usize;
    let mut source_nops = 0usize;

    for command in &input.commands {
        match &command.kind {
            CdoCommandKind::Write { address, value } => {
                push_write(&mut words, *address, *value)?;
            }
            CdoCommandKind::MaskWrite {
                address,
                mask,
                value,
            } => {
                push_mask_write(&mut words, *address, *mask, *value)?;
            }
            CdoCommandKind::DmaWrite { .. } => {
                let (records, padding_words) = encode_dma_write(
                    &mut words,
                    input_file_index,
                    command.offset_words,
                    &command.raw_arguments,
                    all_padding_events,
                )?;
                generated_records += records;
                generated_words += padding_words;
            }
            CdoCommandKind::Nop => {
                source_nops += 1;
                push_header(&mut words, CMD_NOP, command.raw_arguments.len())?;
                words.extend_from_slice(&command.raw_arguments);
            }
        }
    }

    let payload_words = words
        .len()
        .checked_sub(5)
        .ok_or("invalid CDO header size")?;
    let payload_words_u32 =
        u32::try_from(payload_words).map_err(|_| "merged CDO payload exceeds u32 words")?;
    words[3] = payload_words_u32;
    words[4] = !(words[0]
        .wrapping_add(words[1])
        .wrapping_add(words[2])
        .wrapping_add(words[3]));

    let report = BootgenInputReplay {
        input_file_index,
        source_commands: input.commands.len(),
        source_nop_records: source_nops,
        generated_padding_records: generated_records,
        generated_padding_words: generated_words,
        encoded_bytes: words.len() * 4,
    };
    Ok((words, report))
}

/// Replay the observed Bootgen 2024.1 CDO v2 post-processing path.
///
/// Each input is independently re-encoded with auto_align enabled and a fresh
/// five-word header position. Its header is removed; bodies are concatenated
/// in caller-provided BIF order and wrapped in one merged CDO v2.0 header.
/// Unknown command families cannot reach this function because the strict
/// parser rejects them. This function performs no device or firmware access.
pub fn replay_bootgen_cdo_v2(inputs: &[&CdoV2]) -> Result<BootgenReplay, String> {
    if inputs.is_empty() {
        return Err("at least one input CDO is required".into());
    }

    let mut merged_body = Vec::<u32>::new();
    let mut input_reports = Vec::with_capacity(inputs.len());
    let mut padding_events = Vec::new();

    for (input_file_index, input) in inputs.iter().enumerate() {
        let (encoded, report) = encode_one_input(input_file_index, input, &mut padding_events)?;
        merged_body.extend_from_slice(&encoded[5..]);
        input_reports.push(report);
    }

    let payload_words =
        u32::try_from(merged_body.len()).map_err(|_| "merged CDO payload exceeds u32 words")?;
    let mut merged_words = vec![4, CDO_V2_ID, CDO_V2_VERSION, payload_words, 0];
    merged_words[4] = !(merged_words[0]
        .wrapping_add(merged_words[1])
        .wrapping_add(merged_words[2])
        .wrapping_add(merged_words[3]));
    merged_words.extend_from_slice(&merged_body);

    let merged_bytes = merged_words
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();

    Ok(BootgenReplay {
        merged_bytes,
        inputs: input_reports,
        padding_events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_cdo_v2;

    fn fixture(payload: &[u32]) -> CdoV2 {
        let mut words = vec![4, CDO_V2_ID, CDO_V2_VERSION, payload.len() as u32, 0];
        words[4] = !(words[0]
            .wrapping_add(words[1])
            .wrapping_add(words[2])
            .wrapping_add(words[3]));
        words.extend_from_slice(payload);
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        parse_cdo_v2(&bytes).unwrap()
    }

    #[test]
    fn compacts_wide_write_forms_and_preserves_original_nops() {
        let input = fixture(&[
            (3 << 16) | CMD_WRITE64 as u32,
            0,
            0x1234,
            0x55,
            (2 << 16) | CMD_NOP as u32,
            0,
            0,
        ]);
        let replay = replay_bootgen_cdo_v2(&[&input]).unwrap();
        let parsed = parse_cdo_v2(&replay.merged_bytes).unwrap();
        assert_eq!(parsed.commands.len(), 2);
        assert_eq!(parsed.commands[0].opcode, CMD_WRITE);
        assert_eq!(parsed.commands[1].opcode, CMD_NOP);
        assert_eq!(parsed.commands[1].raw_arguments, vec![0, 0]);
        assert!(replay.padding_events.is_empty());
    }

    #[test]
    fn emits_source_exact_dma_alignment_padding() {
        // Initial position is 5. DMA header + address ends at 8, while
        // destination lane 1 requires one generated NOP word before the DMA.
        let input = fixture(&[(6 << 16) | CMD_DMA_WRITE as u32, 0, 0x1004, 1, 2, 3, 4]);
        let replay = replay_bootgen_cdo_v2(&[&input]).unwrap();
        let parsed = parse_cdo_v2(&replay.merged_bytes).unwrap();
        assert_eq!(parsed.commands[0].opcode, CMD_NOP);
        assert!(parsed.commands[0].raw_arguments.is_empty());
        assert_eq!(parsed.commands[1].opcode, CMD_DMA_WRITE);
        assert_eq!(replay.padding_events.len(), 1);
        assert_eq!(replay.padding_events[0].padding_words, 1);
        assert_eq!(replay.padding_events[0].destination_word_lane, 1);
    }

    #[test]
    fn resets_alignment_position_for_each_input_before_merging_bodies() {
        let first = fixture(&[(3 << 16) | CMD_WRITE64 as u32, 0, 0x1000, 1]);
        let second = fixture(&[(3 << 16) | CMD_WRITE64 as u32, 0, 0x2000, 2]);
        let replay = replay_bootgen_cdo_v2(&[&first, &second]).unwrap();
        let parsed = parse_cdo_v2(&replay.merged_bytes).unwrap();
        assert_eq!(parsed.commands.len(), 2);
        assert_eq!(parsed.commands[0].opcode, CMD_WRITE);
        assert_eq!(parsed.commands[1].opcode, CMD_WRITE);
        assert_eq!(replay.inputs.len(), 2);
    }

    #[test]
    fn auto_aligned_output_is_idempotent_under_a_second_postprocess_pass() {
        let input = fixture(&[(6 << 16) | CMD_DMA_WRITE as u32, 0, 0x1004, 1, 2, 3, 4]);
        let first = replay_bootgen_cdo_v2(&[&input]).unwrap();
        let first_parsed = parse_cdo_v2(&first.merged_bytes).unwrap();
        let second = replay_bootgen_cdo_v2(&[&first_parsed]).unwrap();
        assert_eq!(first.merged_bytes, second.merged_bytes);
    }

    #[test]
    fn preserves_non_npi_dma_payload_tail_without_scalarization() {
        let input = fixture(&[
            (7 << 16) | CMD_DMA_WRITE as u32,
            0,
            0x1000,
            10,
            11,
            12,
            13,
            14,
        ]);
        let replay = replay_bootgen_cdo_v2(&[&input]).unwrap();
        let parsed = parse_cdo_v2(&replay.merged_bytes).unwrap();
        assert_eq!(parsed.commands.len(), 1);
        assert_eq!(parsed.commands[0].opcode, CMD_DMA_WRITE);
        assert_eq!(parsed.commands[0].raw_arguments[2..], [10, 11, 12, 13, 14]);
    }

    #[test]
    fn scalarizes_npi_head_and_tail_words_before_alignment() {
        let input = fixture(&[
            (8 << 16) | CMD_DMA_WRITE as u32,
            0,
            0xf600_0004,
            10,
            11,
            12,
            13,
            14,
            15,
        ]);
        let replay = replay_bootgen_cdo_v2(&[&input]).unwrap();
        let parsed = parse_cdo_v2(&replay.merged_bytes).unwrap();
        assert_eq!(parsed.commands.first().unwrap().opcode, CMD_WRITE);
        assert!(parsed
            .commands
            .iter()
            .any(|command| command.opcode == CMD_DMA_WRITE));
        assert_eq!(parsed.commands.last().unwrap().opcode, CMD_WRITE);
    }
}
