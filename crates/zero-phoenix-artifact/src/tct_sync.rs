//! Conservative, read-only matching of Phoenix NPU1 TCT waits to earlier
//! DMA queue pushes in the same TXN instruction run.
//!
//! The analysis recognizes only the pinned AIE2 NPU1 S2MM/MM2S queue-register
//! address layouts. It reports candidates; it does not prove firmware token
//! delivery, BD validity, channel topology, or cross-run synchronization.

use std::collections::{HashMap, VecDeque};

use zero_aie_txn::{TxnHeader, TxnOperation};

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
    bd_id_low_bits: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TctSyncStatus {
    /// An earlier queue write requested a completion token on this exact
    /// tile/direction/channel. One candidate token is consumed per TCT wait.
    MatchedCandidate {
        queue_write_operation: usize,
        bd_id_low_bits: u8,
    },
    /// A matching queue write occurred earlier, but did not set issue_token.
    EarlierQueuePushWithoutToken {
        queue_write_operation: usize,
    },
    /// No recognized earlier queue push exists in this instruction run.
    NoEarlierQueuePush,
    /// ControlMM2S and TraceS2MM are intentionally outside this first decoder.
    UnsupportedDirection,
    /// Only the single-tile 1x1 TCT form is currently analyzed.
    UnsupportedTileRange,
    /// The TCT coordinate is outside the TXN header geometry.
    TileOutsideHeaderGeometry,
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
/// pushes. A queue push is recognized only at the pinned AIE2 NPU1 S2MM/MM2S
/// queue-register offsets. No BLOCKWRITE payload is guessed to be a queue push.
///
/// The checker deliberately supports only 1x1 waits and DMA directions 0/1.
/// Unknown, range-based, or cross-run waits remain explicitly unsupported.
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
                let Some(key) = decode_npu1_dma_queue_address(address) else {
                    continue;
                };
                let push = QueuePush {
                    operation_index,
                    bd_id_low_bits: (*value & 0x3F) as u8,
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
                let key = QueueKey {
                    column: *column,
                    row: *row,
                    direction: *direction,
                    channel: *channel,
                };
                let status = if *direction > 1 {
                    TctSyncStatus::UnsupportedDirection
                } else if *column_count != 1 || *row_count != 1 {
                    TctSyncStatus::UnsupportedTileRange
                } else if *column >= header.columns || *row >= header.rows {
                    TctSyncStatus::TileOutsideHeaderGeometry
                } else if let Some(push) =
                    token_pushes.get_mut(&key).and_then(VecDeque::pop_front)
                {
                    TctSyncStatus::MatchedCandidate {
                        queue_write_operation: push.operation_index,
                        bd_id_low_bits: push.bd_id_low_bits,
                    }
                } else if let Some(push) = non_token_pushes
                    .get(&key)
                    .and_then(|pushes| pushes.back())
                {
                    TctSyncStatus::EarlierQueuePushWithoutToken {
                        queue_write_operation: push.operation_index,
                    }
                } else {
                    TctSyncStatus::NoEarlierQueuePush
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
/// model. Shim/core share the 0x1D200 control-register bank; memtiles use
/// 0xA0600. The queue register is the control register plus four bytes.
fn decode_npu1_dma_queue_address(address: u32) -> Option<QueueKey> {
    let column = ((address >> TILE_COLUMN_SHIFT) & 0x7F) as u8;
    let row = ((address >> TILE_ROW_SHIFT) & 0x1F) as u8;
    let local = address & TILE_LOCAL_MASK;

    // AIE2 shim/core DMA: two S2MM and two MM2S data channels.
    for channel in 0..2u8 {
        if local == 0x1D204 + u32::from(channel) * 0x8 {
            return Some(QueueKey {
                column,
                row,
                direction: 0,
                channel,
            });
        }
        if local == 0x1D214 + u32::from(channel) * 0x8 {
            return Some(QueueKey {
                column,
                row,
                direction: 1,
                channel,
            });
        }
    }

    // AIE2 memtile DMA queue-register banks.
    for channel in 0..6u8 {
        if local == 0xA0604 + u32::from(channel) * 0x8 {
            return Some(QueueKey {
                column,
                row,
                direction: 0,
                channel,
            });
        }
        if local == 0xA0634 + u32::from(channel) * 0x8 {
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

    fn wait(column: u8, row: u8, direction: u8, channel: u8) -> TxnOperation<'static> {
        TxnOperation::Tct {
            column,
            row,
            direction,
            channel,
            column_count: 1,
            row_count: 1,
        }
    }

    #[test]
    fn matches_prior_shim_s2mm_token_push() {
        let operations = vec![
            push(0x0201_D204, ISSUE_TOKEN_BIT | 3),
            wait(1, 0, 0, 0),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            reports[0].status,
            TctSyncStatus::MatchedCandidate {
                queue_write_operation: 0,
                bd_id_low_bits: 3,
            }
        );
    }

    #[test]
    fn matches_prior_shim_mm2s_token_push() {
        let operations = vec![
            push(0x0201_D214, ISSUE_TOKEN_BIT | 7),
            wait(1, 0, 1, 0),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert!(matches!(
            reports[0].status,
            TctSyncStatus::MatchedCandidate {
                queue_write_operation: 0,
                bd_id_low_bits: 7
            }
        ));
    }

    #[test]
    fn matches_memtile_s2mm_and_mm2s_queue_addresses() {
        let operations = vec![
            push(0x021A_060C, ISSUE_TOKEN_BIT | 2),
            wait(1, 1, 0, 1),
            push(0x021A_063C, ISSUE_TOKEN_BIT | 4),
            wait(1, 1, 1, 1),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert!(reports.iter().all(|report| matches!(
            report.status,
            TctSyncStatus::MatchedCandidate { .. }
        )));
    }

    #[test]
    fn does_not_match_a_queue_push_without_issue_token() {
        let operations = vec![push(0x0201_D204, 3), wait(1, 0, 0, 0)];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            reports[0].status,
            TctSyncStatus::EarlierQueuePushWithoutToken {
                queue_write_operation: 0
            }
        );
    }

    #[test]
    fn does_not_match_a_push_that_occurs_after_the_wait() {
        let operations = vec![
            wait(1, 0, 0, 0),
            push(0x0201_D204, ISSUE_TOKEN_BIT | 3),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(reports[0].status, TctSyncStatus::NoEarlierQueuePush);
    }

    #[test]
    fn consumes_one_token_per_wait() {
        let operations = vec![
            push(0x0201_D204, ISSUE_TOKEN_BIT | 1),
            wait(1, 0, 0, 0),
            wait(1, 0, 0, 0),
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert!(matches!(
            reports[0].status,
            TctSyncStatus::MatchedCandidate { .. }
        ));
        assert_eq!(reports[1].status, TctSyncStatus::NoEarlierQueuePush);
    }

    #[test]
    fn reports_unsupported_direction_and_ranges() {
        let operations = vec![
            wait(1, 0, 2, 0),
            TxnOperation::Tct {
                column: 1,
                row: 0,
                direction: 0,
                channel: 0,
                column_count: 2,
                row_count: 1,
            },
        ];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(reports[0].status, TctSyncStatus::UnsupportedDirection);
        assert_eq!(reports[1].status, TctSyncStatus::UnsupportedTileRange);
    }

    #[test]
    fn reports_tct_coordinates_outside_header_geometry() {
        let operations = vec![wait(5, 0, 0, 0)];
        let reports = analyze_npu1_tct_sync(&header(), &operations);
        assert_eq!(
            reports[0].status,
            TctSyncStatus::TileOutsideHeaderGeometry
        );
    }
}
