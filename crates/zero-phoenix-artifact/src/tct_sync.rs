//! Conservative, read-only matching of Phoenix NPU1 TCT waits to earlier
//! DMA queue pushes in the same TXN instruction run.
//!
//! The analyzer recognizes the pinned AIE2 NPU1 queue-register layouts and
//! expands rectangular TCT waits over their covered tiles. It reports static
//! candidates only; it does not prove firmware token delivery, BD validity,
//! channel topology, or cross-run synchronization.

use std::collections::{HashMap, VecDeque};

use zero_aie_txn::{TxnHeader, TxnOperation};

use crate::bd_descriptor::{
    decode_aie2_core_bd_words, decode_aie2_memtile_bd_words, decode_aie2_shim_bd_words,
    Aie2CoreTileBd, Aie2MemTileBd, Aie2ShimBd,
};

const TILE_LOCAL_MASK: u32 = 0x000F_FFFF;
const TILE_COLUMN_SHIFT: u32 = 25;
const TILE_ROW_SHIFT: u32 = 20;
const ISSUE_TOKEN_BIT: u32 = 1 << 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct QueueKey {
    column: u8,
    row: u8,
    direction: u8,
    channel: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QueuePush {
    operation_index: usize,
    bd_id: u8,
}

/// Static association between a queue-push BD id and its latest earlier
/// BLOCKWRITE record at the source-pinned NPU1 descriptor address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TctBdConfigurationStatus {
    Matched {
        blockwrite_operation: usize,
        payload_bytes: usize,
        descriptor_words: usize,
        raw_words: [u32; 8],
        decoded: TctBdDescriptor,
    },
    MissingPriorBlockWrite,
    InvalidPayloadSize {
        blockwrite_operation: usize,
        payload_bytes: usize,
        expected_bytes: usize,
    },
    InvalidDescriptorEncoding {
        blockwrite_operation: usize,
    },
}

/// Decoded descriptor variant selected from the TXN tile row class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TctBdDescriptor {
    Shim(Aie2ShimBd),
    MemTile(Aie2MemTileBd),
    Core(Aie2CoreTileBd),
}

/// Source-pinned AIE2 BD pool result for a queue-push candidate.
/// Pool membership is a static target-model check, not evidence that hardware
/// accepted or executed the descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TctBdPoolStatus {
    InChannelPool { first_bd: u8, end_bd_exclusive: u8 },
    OutsideChannelPool { first_bd: u8, end_bd_exclusive: u8 },
    UnsupportedChannel { channel: u8, channel_count: u8 },
}

/// One earlier queue push and its conservative descriptor-configuration
/// correlation. A match identifies a TXN record only; it is not hardware proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TctQueueCandidate {
    pub column: u8,
    pub row: u8,
    pub queue_write_operation: usize,
    pub bd_id: u8,
    pub bd_pool: TctBdPoolStatus,
    pub bd_configuration: TctBdConfigurationStatus,
}

/// A tile in a TCT rectangle for which no earlier token-requesting push was
/// recognized in this instruction run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TctMissingTile {
    pub column: u8,
    pub row: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TctSyncStatus {
    /// Per-tile candidate correlation for the complete TCT rectangle.
    /// Missing tiles and earlier pushes without the token bit are reported
    /// separately; neither is automatically an invalid executable.
    AnalyzedRange {
        candidates: Vec<TctQueueCandidate>,
        missing_tiles: Vec<TctMissingTile>,
        pushes_without_token: Vec<TctQueueCandidate>,
    },
    /// ControlMM2S and TraceS2MM are intentionally outside this decoder.
    UnsupportedDirection,
    /// A zero-sized or arithmetically unrepresentable rectangle is not
    /// interpreted as a synchronization wait.
    InvalidTileRange,
    /// At least one tile in the TCT rectangle is outside TXN header geometry.
    TileRangeOutsideHeaderGeometry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TctSyncReport {
    pub operation_index: usize,
    pub column: u8,
    pub row: u8,
    pub direction: u8,
    pub channel: u8,
    pub column_count: u8,
    pub row_count: u8,
    pub status: TctSyncStatus,
}

/// Analyze TCT operations in stream order against earlier WRITE32 DMA queue
/// pushes. A rectangular wait covers each tile in its half-open column/row
/// range, consistent with the pinned MLIR-AIE SyncCover channel expansion.
/// A token candidate is consumed independently for each covered tile/channel.
///
/// Queue addresses are decoded separately for shim row 0, the configured
/// memory-tile row(s), and core rows. No BLOCKWRITE payload is guessed to be
/// a queue push. This is a static correlation, not firmware-level proof.
pub fn analyze_npu1_tct_sync<'a>(
    header: &TxnHeader,
    operations: &[TxnOperation<'a>],
) -> Vec<TctSyncReport> {
    let mut token_pushes: HashMap<QueueKey, VecDeque<QueuePush>> = HashMap::new();
    let mut non_token_pushes: HashMap<QueueKey, VecDeque<QueuePush>> = HashMap::new();
    let mut reports = Vec::new();

    for (operation_index, operation) in operations.iter().enumerate() {
        match operation {
            TxnOperation::Write { address, value, .. } => {
                let Ok(address) = u32::try_from(*address) else {
                    continue;
                };
                let Some(key) = decode_npu1_dma_queue_address(address, header) else {
                    continue;
                };
                let push = QueuePush {
                    operation_index,
                    bd_id: decode_bd_id(*value, key.row, header),
                };
                let target = if *value & ISSUE_TOKEN_BIT != 0 {
                    &mut token_pushes
                } else {
                    &mut non_token_pushes
                };
                target.entry(key).or_default().push_back(push);
            }
            TxnOperation::Tct {
                column,
                row,
                direction,
                channel,
                column_count,
                row_count,
            } => {
                let status = if *direction > 1 {
                    TctSyncStatus::UnsupportedDirection
                } else if *column_count == 0 || *row_count == 0 {
                    TctSyncStatus::InvalidTileRange
                } else {
                    let column_end = u16::from(*column) + u16::from(*column_count);
                    let row_end = u16::from(*row) + u16::from(*row_count);
                    if column_end > u16::from(header.columns) || row_end > u16::from(header.rows) {
                        TctSyncStatus::TileRangeOutsideHeaderGeometry
                    } else {
                        let mut candidates = Vec::new();
                        let mut missing_tiles = Vec::new();
                        let mut pushes_without_token = Vec::new();

                        for tile_row in *row..row_end as u8 {
                            for tile_column in *column..column_end as u8 {
                                let key = QueueKey {
                                    column: tile_column,
                                    row: tile_row,
                                    direction: *direction,
                                    channel: *channel,
                                };

                                if let Some(push) =
                                    token_pushes.get_mut(&key).and_then(VecDeque::pop_front)
                                {
                                    candidates.push(TctQueueCandidate {
                                        column: tile_column,
                                        row: tile_row,
                                        queue_write_operation: push.operation_index,
                                        bd_id: push.bd_id,
                                        bd_pool: inspect_bd_pool(
                                            tile_row, *channel, push.bd_id, header,
                                        ),
                                        bd_configuration: inspect_prior_bd_configuration(
                                            operations,
                                            push.operation_index,
                                            tile_column,
                                            tile_row,
                                            push.bd_id,
                                            header,
                                        ),
                                    });
                                } else if let Some(push) =
                                    non_token_pushes.get(&key).and_then(|pushes| pushes.back())
                                {
                                    pushes_without_token.push(TctQueueCandidate {
                                        column: tile_column,
                                        row: tile_row,
                                        queue_write_operation: push.operation_index,
                                        bd_id: push.bd_id,
                                        bd_pool: inspect_bd_pool(
                                            tile_row, *channel, push.bd_id, header,
                                        ),
                                        bd_configuration: inspect_prior_bd_configuration(
                                            operations,
                                            push.operation_index,
                                            tile_column,
                                            tile_row,
                                            push.bd_id,
                                            header,
                                        ),
                                    });
                                } else {
                                    missing_tiles.push(TctMissingTile {
                                        column: tile_column,
                                        row: tile_row,
                                    });
                                }
                            }
                        }

                        TctSyncStatus::AnalyzedRange {
                            candidates,
                            missing_tiles,
                            pushes_without_token,
                        }
                    }
                };

                reports.push(TctSyncReport {
                    operation_index,
                    column: *column,
                    row: *row,
                    direction: *direction,
                    channel: *channel,
                    column_count: *column_count,
                    row_count: *row_count,
                    status,
                });
            }
            _ => {}
        }
    }

    reports
}

/// Decode the queue register address used by the pinned AIE2 NPU1 target
/// model. Shim row 0, memtile row(s), and core rows have distinct register
/// banks. Queue register = DMA control register + four bytes.
fn decode_npu1_dma_queue_address(address: u32, header: &TxnHeader) -> Option<QueueKey> {
    let column = ((address >> TILE_COLUMN_SHIFT) & 0x7F) as u8;
    let row = ((address >> TILE_ROW_SHIFT) & 0x1F) as u8;
    let local = address & TILE_LOCAL_MASK;

    let (s2mm_base, mm2s_base, channel_count) = if row == 0 {
        // Shim NOC DMA.
        (0x1D204, 0x1D214, 2u8)
    } else if row <= header.memory_tile_rows {
        // AIE2 memtile DMA.
        (0xA0604, 0xA0634, 6u8)
    } else {
        // AIE2 core-tile DMA. Its bank is 0x1DE00, not the shim's 0x1D200.
        (0x1DE04, 0x1DE14, 2u8)
    };

    for channel in 0..channel_count {
        if local == s2mm_base + u32::from(channel) * 0x8 {
            return Some(QueueKey {
                column,
                row,
                direction: 0,
                channel,
            });
        }
        if local == mm2s_base + u32::from(channel) * 0x8 {
            return Some(QueueKey {
                column,
                row,
                direction: 1,
                channel,
            });
        }
    }

    None
}

/// Check the AIE2 target model's channel and BD-pool limits.
///
/// AIE2 shim/core tiles expose two DMA channels per direction and one
/// 16-entry BD pool. Memtiles expose six channels per direction and split
/// their 48 BDs into two 24-entry pools: even channels use 0..24, odd
/// channels use 24..48. The AIE2 pool selection is channel parity and is
/// independent of DMA direction.
fn inspect_bd_pool(row: u8, channel: u8, bd_id: u8, header: &TxnHeader) -> TctBdPoolStatus {
    let (channel_count, first_bd, pool_size) = if row == 0 {
        (2u8, 0u8, 16u8)
    } else if row <= header.memory_tile_rows {
        (6u8, (channel & 1) * 24, 24u8)
    } else {
        (2u8, 0u8, 16u8)
    };

    if channel >= channel_count {
        return TctBdPoolStatus::UnsupportedChannel {
            channel,
            channel_count,
        };
    }

    let end_bd_exclusive = first_bd + pool_size;
    if bd_id >= first_bd && bd_id < end_bd_exclusive {
        TctBdPoolStatus::InChannelPool {
            first_bd,
            end_bd_exclusive,
        }
    } else {
        TctBdPoolStatus::OutsideChannelPool {
            first_bd,
            end_bd_exclusive,
        }
    }
}

/// Find the latest earlier BLOCKWRITE that targets the queue push's
/// exact tile/BD register block. The descriptor register layout is pinned to
/// MLIR-AIE 04e049f3; shim/memtile descriptors contain 8 words and core
/// descriptors contain 6 words. This is record correlation, not validation
/// of descriptor field semantics or hardware state.
fn inspect_prior_bd_configuration(
    operations: &[TxnOperation<'_>],
    before_operation: usize,
    column: u8,
    row: u8,
    bd_id: u8,
    header: &TxnHeader,
) -> TctBdConfigurationStatus {
    let (base, descriptor_words) = if row == 0 {
        (0x1D000u32, 8usize)
    } else if row <= header.memory_tile_rows {
        (0xA0000u32, 8usize)
    } else {
        (0x1D000u32, 6usize)
    };
    let expected_bytes = descriptor_words * 4;
    let local_offset = base + u32::from(bd_id) * 0x20;
    let expected_address = (u32::from(column) << TILE_COLUMN_SHIFT)
        | (u32::from(row) << TILE_ROW_SHIFT)
        | local_offset;

    for (operation_index, operation) in operations.iter().enumerate().take(before_operation).rev() {
        if let TxnOperation::BlockWrite {
            address, payload, ..
        } = operation
        {
            if *address == expected_address {
                return if payload.len() == expected_bytes {
                    let mut raw_words = [0u32; 8];
                    for (word, chunk) in raw_words.iter_mut().zip(payload.chunks_exact(4)) {
                        *word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    }
                    let decoded = if row == 0 {
                        decode_aie2_shim_bd_words(&raw_words).map(TctBdDescriptor::Shim)
                    } else if row <= header.memory_tile_rows {
                        decode_aie2_memtile_bd_words(&raw_words).map(TctBdDescriptor::MemTile)
                    } else {
                        decode_aie2_core_bd_words(&raw_words[..descriptor_words])
                            .map(TctBdDescriptor::Core)
                    };
                    match decoded {
                        Some(decoded) => TctBdConfigurationStatus::Matched {
                            blockwrite_operation: operation_index,
                            payload_bytes: payload.len(),
                            descriptor_words,
                            raw_words,
                            decoded,
                        },
                        None => TctBdConfigurationStatus::InvalidDescriptorEncoding {
                            blockwrite_operation: operation_index,
                        },
                    }
                } else {
                    TctBdConfigurationStatus::InvalidPayloadSize {
                        blockwrite_operation: operation_index,
                        payload_bytes: payload.len(),
                        expected_bytes,
                    }
                };
            }
        }
    }

    TctBdConfigurationStatus::MissingPriorBlockWrite
}

/// The pinned AIE2 encoder derives the command's BD-id mask from
/// ceil(log2(getNumBDs(tile_type))): 4 bits for shim/core (16 BDs), 6 bits
/// for memtiles (48 BDs). This is the global tile BD-id field, not a check
/// that the id belongs to the selected channel's pool.
fn decode_bd_id(command: u32, row: u8, header: &TxnHeader) -> u8 {
    let mask = if row > 0 && row <= header.memory_tile_rows {
        0x3F
    } else {
        0x0F
    };
    (command & mask) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> TxnHeader {
        TxnHeader {
            rows: 6,
            device_generation: 3,
            minor: 1,
            major: 0,
            memory_tile_rows: 1,
            columns: 5,
            operation_count: 0,
            total_size: 0,
        }
    }

    fn push(address: u64, value: u32) -> TxnOperation<'static> {
        TxnOperation::Write {
            op_header: 0,
            address,
            value,
        }
    }

    fn wait(
        column: u8,
        row: u8,
        direction: u8,
        channel: u8,
        column_count: u8,
        row_count: u8,
    ) -> TxnOperation<'static> {
        TxnOperation::Tct {
            column,
            row,
            direction,
            channel,
            column_count,
            row_count,
        }
    }

    fn analyzed(
        report: &TctSyncReport,
    ) -> (
        &[TctQueueCandidate],
        &[TctMissingTile],
        &[TctQueueCandidate],
    ) {
        match &report.status {
            TctSyncStatus::AnalyzedRange {
                candidates,
                missing_tiles,
                pushes_without_token,
            } => (candidates, missing_tiles, pushes_without_token),
            other => panic!("expected analyzed range, got {other:?}"),
        }
    }

    fn blockwrite(address: u32, payload_bytes: usize) -> TxnOperation<'static> {
        let payload = Box::leak(vec![0u8; payload_bytes].into_boxed_slice());
        TxnOperation::BlockWrite {
            record_offset: 0,
            payload_offset: 16,
            op_header: 1,
            tile_coordinates: 0,
            address,
            payload,
        }
    }

    #[test]
    fn validates_shim_channel_and_bd_pool() {
        assert_eq!(
            inspect_bd_pool(0, 0, 2, &header()),
            TctBdPoolStatus::InChannelPool {
                first_bd: 0,
                end_bd_exclusive: 16,
            }
        );
        assert_eq!(
            inspect_bd_pool(0, 1, 15, &header()),
            TctBdPoolStatus::InChannelPool {
                first_bd: 0,
                end_bd_exclusive: 16,
            }
        );
        assert_eq!(
            inspect_bd_pool(0, 2, 2, &header()),
            TctBdPoolStatus::UnsupportedChannel {
                channel: 2,
                channel_count: 2,
            }
        );
        assert_eq!(
            inspect_bd_pool(0, 0, 16, &header()),
            TctBdPoolStatus::OutsideChannelPool {
                first_bd: 0,
                end_bd_exclusive: 16,
            }
        );
    }

    #[test]
    fn validates_memtile_even_and_odd_channel_pools() {
        assert_eq!(
            inspect_bd_pool(1, 0, 23, &header()),
            TctBdPoolStatus::InChannelPool {
                first_bd: 0,
                end_bd_exclusive: 24,
            }
        );
        assert_eq!(
            inspect_bd_pool(1, 1, 24, &header()),
            TctBdPoolStatus::InChannelPool {
                first_bd: 24,
                end_bd_exclusive: 48,
            }
        );
        assert_eq!(
            inspect_bd_pool(1, 0, 24, &header()),
            TctBdPoolStatus::OutsideChannelPool {
                first_bd: 0,
                end_bd_exclusive: 24,
            }
        );
        assert_eq!(
            inspect_bd_pool(1, 6, 24, &header()),
            TctBdPoolStatus::UnsupportedChannel {
                channel: 6,
                channel_count: 6,
            }
        );
    }

    #[test]
    fn validates_core_channel_and_bd_pool() {
        assert_eq!(
            inspect_bd_pool(2, 1, 15, &header()),
            TctBdPoolStatus::InChannelPool {
                first_bd: 0,
                end_bd_exclusive: 16,
            }
        );
        assert_eq!(
            inspect_bd_pool(2, 2, 1, &header()),
            TctBdPoolStatus::UnsupportedChannel {
                channel: 2,
                channel_count: 2,
            }
        );
    }

    #[test]
    fn preserves_little_endian_words_from_matched_bd_blockwrite() {
        let expected = [1u32, 2, 3, 4, 5, 6, 7, 8];
        let bytes = expected
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        let payload = Box::leak(bytes.into_boxed_slice());
        let operations = vec![
            TxnOperation::BlockWrite {
                record_offset: 0,
                payload_offset: 16,
                op_header: 1,
                tile_coordinates: 0,
                address: 0x0001_D040,
                payload,
            },
            push(0x0001_D204, ISSUE_TOKEN_BIT | 2),
            wait(0, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let candidate = &analyzed(&reports[0]).0[0];
        assert!(matches!(
            candidate.bd_configuration,
            TctBdConfigurationStatus::Matched {
                blockwrite_operation: 0,
                payload_bytes: 32,
                descriptor_words: 8,
                raw_words,
                decoded: TctBdDescriptor::Shim(_),
            } if raw_words == expected
        ));
    }

    #[test]
    fn correlates_queue_push_with_exact_prior_shim_bd_blockwrite() {
        let operations = vec![
            blockwrite(0x0201_D040, 32),
            push(0x0201_D204, ISSUE_TOKEN_BIT | 2),
            wait(1, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let candidate = &analyzed(&reports[0]).0[0];
        assert!(matches!(
            candidate.bd_configuration,
            TctBdConfigurationStatus::Matched {
                blockwrite_operation: 0,
                payload_bytes: 32,
                descriptor_words: 8,
                raw_words: [0, 0, 0, 0, 0, 0, 0, 0],
                decoded: TctBdDescriptor::Shim(_),
            }
        ));
    }

    #[test]
    fn does_not_correlate_a_different_bd_or_tile_blockwrite() {
        let operations = vec![
            blockwrite(0x0001_D020, 32),
            push(0x0201_D204, ISSUE_TOKEN_BIT | 2),
            wait(1, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            analyzed(&reports[0]).0[0].bd_configuration,
            TctBdConfigurationStatus::MissingPriorBlockWrite
        );
    }

    #[test]
    fn reports_wrong_descriptor_payload_size() {
        let operations = vec![
            blockwrite(0x0001_D000, 24),
            push(0x0001_D214, ISSUE_TOKEN_BIT),
            wait(0, 0, 1, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            analyzed(&reports[0]).0[0].bd_configuration,
            TctBdConfigurationStatus::InvalidPayloadSize {
                blockwrite_operation: 0,
                payload_bytes: 24,
                expected_bytes: 32,
            }
        );
    }

    #[test]
    fn correlates_memtile_and_core_descriptor_sizes() {
        let operations = vec![
            blockwrite(0x001A_0020, 32),
            push(0x001A_0604, ISSUE_TOKEN_BIT | 1),
            wait(0, 1, 0, 0, 1, 1),
            blockwrite(0x0021_D0E0, 24),
            push(0x0021_DE04, ISSUE_TOKEN_BIT | 7),
            wait(0, 2, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert!(matches!(
            analyzed(&reports[0]).0[0].bd_configuration,
            TctBdConfigurationStatus::Matched {
                blockwrite_operation: 0,
                payload_bytes: 32,
                descriptor_words: 8,
                raw_words: [0, 0, 0, 0, 0, 0, 0, 0],
                decoded: TctBdDescriptor::MemTile(_),
            }
        ));
        assert!(matches!(
            analyzed(&reports[1]).0[0].bd_configuration,
            TctBdConfigurationStatus::Matched {
                blockwrite_operation: 3,
                payload_bytes: 24,
                descriptor_words: 6,
                raw_words: [0, 0, 0, 0, 0, 0, 0, 0],
                decoded: TctBdDescriptor::Core(_),
            }
        ));
    }

    #[test]
    fn ignores_blockwrite_records_after_the_queue_push() {
        let operations = vec![
            push(0x0001_D204, ISSUE_TOKEN_BIT | 2),
            blockwrite(0x0001_D040, 32),
            wait(0, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            analyzed(&reports[0]).0[0].bd_configuration,
            TctBdConfigurationStatus::MissingPriorBlockWrite
        );
    }

    #[test]
    fn matches_prior_shim_s2mm_token_push() {
        let operations = vec![
            push(0x0201_D204, ISSUE_TOKEN_BIT | 3),
            wait(1, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (candidates, missing, no_token) = analyzed(&reports[0]);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].queue_write_operation, 0);
        assert_eq!(candidates[0].bd_id, 3);
        assert!(missing.is_empty());
        assert!(no_token.is_empty());
    }

    #[test]
    fn matches_prior_shim_mm2s_token_push() {
        let operations = vec![
            push(0x0201_D214, ISSUE_TOKEN_BIT | 7),
            wait(1, 0, 1, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (candidates, missing, _) = analyzed(&reports[0]);
        assert_eq!(candidates[0].bd_id, 7);
        assert!(missing.is_empty());
    }

    #[test]
    fn expands_four_column_tct_and_matches_each_tile() {
        let operations = vec![
            push(0x0001_D214, ISSUE_TOKEN_BIT),
            push(0x0201_D214, ISSUE_TOKEN_BIT | 1),
            push(0x0401_D214, ISSUE_TOKEN_BIT | 2),
            push(0x0601_D214, ISSUE_TOKEN_BIT | 3),
            wait(0, 0, 1, 0, 4, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (candidates, missing, no_token) = analyzed(&reports[0]);
        assert_eq!(candidates.len(), 4);
        assert_eq!(
            candidates
                .iter()
                .map(|c| (c.column, c.row, c.bd_id))
                .collect::<Vec<_>>(),
            vec![(0, 0, 0), (1, 0, 1), (2, 0, 2), (3, 0, 3)]
        );
        assert!(missing.is_empty());
        assert!(no_token.is_empty());
    }

    #[test]
    fn reports_missing_tile_in_partial_range_match() {
        let operations = vec![
            push(0x0001_D204, ISSUE_TOKEN_BIT | 2),
            push(0x0201_D204, ISSUE_TOKEN_BIT | 2),
            wait(0, 0, 0, 0, 3, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (candidates, missing, _) = analyzed(&reports[0]);
        assert_eq!(candidates.len(), 2);
        assert_eq!(missing, &[TctMissingTile { column: 2, row: 0 }]);
    }

    #[test]
    fn reports_prior_queue_push_without_issue_token() {
        let operations = vec![push(0x0201_D204, 3), wait(1, 0, 0, 0, 1, 1)];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (candidates, missing, no_token) = analyzed(&reports[0]);
        assert!(candidates.is_empty());
        assert!(missing.is_empty());
        assert_eq!(no_token.len(), 1);
        assert_eq!(no_token[0].queue_write_operation, 0);
    }

    #[test]
    fn does_not_match_a_push_that_occurs_after_the_wait() {
        let operations = vec![
            wait(1, 0, 0, 0, 1, 1),
            push(0x0201_D204, ISSUE_TOKEN_BIT | 3),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        let (_, missing, _) = analyzed(&reports[0]);
        assert_eq!(missing, &[TctMissingTile { column: 1, row: 0 }]);
    }

    #[test]
    fn consumes_one_token_per_tile_and_wait() {
        let operations = vec![
            push(0x0201_D204, ISSUE_TOKEN_BIT | 1),
            wait(1, 0, 0, 0, 1, 1),
            wait(1, 0, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(analyzed(&reports[0]).0.len(), 1);
        assert_eq!(analyzed(&reports[1]).1.len(), 1);
    }

    #[test]
    fn recognizes_memtile_and_core_queue_banks() {
        let operations = vec![
            push(0x001A_0604, ISSUE_TOKEN_BIT | 0x2F),
            wait(0, 1, 0, 0, 1, 1),
            push(0x0021_DE04, ISSUE_TOKEN_BIT | 7),
            wait(0, 2, 0, 0, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(analyzed(&reports[0]).0[0].bd_id, 0x2F);
        assert_eq!(analyzed(&reports[1]).0[0].bd_id, 7);
    }

    #[test]
    fn rejects_unsupported_direction_and_invalid_range() {
        let operations = vec![wait(1, 0, 2, 0, 1, 1), wait(1, 0, 0, 0, 0, 1)];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(reports[0].status, TctSyncStatus::UnsupportedDirection);
        assert_eq!(reports[1].status, TctSyncStatus::InvalidTileRange);
    }

    #[test]
    fn rejects_ranges_outside_header_geometry() {
        let operations = vec![wait(4, 0, 0, 0, 2, 1)];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            reports[0].status,
            TctSyncStatus::TileRangeOutsideHeaderGeometry
        );
    }

    #[test]
    fn does_not_decode_shim_registers_as_core_registers() {
        assert!(decode_npu1_dma_queue_address(0x0021_DE04, &header()).is_some());
        assert!(decode_npu1_dma_queue_address(0x0021_D204, &header()).is_none());
    }
}
