#![forbid(unsafe_code)]

//! Host-only cross-validation of PDIR instruction runs and Phoenix TXN streams.
//! This crate does not interpret firmware semantics, build device images, or
//! access AMD XDNA hardware.

use std::{error::Error, fmt};
use zero_aie_txn::{TxnOperation, TxnStream};
use zero_pdir::PdirExecutable;

mod bd_descriptor;
mod bootgen_replay;
mod cdo_v2;
mod tct_sync;
pub use bd_descriptor::{
    decode_aie2_core_bd_words, decode_aie2_memtile_bd_words, decode_aie2_shim_bd_words,
    Aie2CoreTileBd, Aie2MemTileBd, Aie2ShimBd,
};
pub use bootgen_replay::{
    replay_bootgen_cdo_v2, BootgenInputReplay, BootgenPaddingEvent, BootgenReplay,
};
pub use cdo_v2::{
    compare_cdo_semantics, parse_cdo_v2, CdoCommand, CdoCommandKind, CdoParseError,
    CdoSemanticComparison, CdoSemanticDifference, CdoV2,
};
pub use tct_sync::{
    analyze_npu1_tct_sync, TctBdConfigurationStatus, TctBdDescriptor, TctBdPoolStatus,
    TctMissingTile, TctQueueCandidate, TctSyncReport, TctSyncStatus,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactError {
    EntryPointOutOfRange {
        index: usize,
        count: usize,
    },
    MissingPdi {
        entry_point: usize,
    },
    MissingInstructionRunlist {
        entry_point: usize,
    },
    MissingPdiPayload {
        index: usize,
    },
    MissingInstructionRunlistPayload {
        index: usize,
    },
    MissingPatchRun {
        run: usize,
    },
    InvalidPatchRunLength {
        run: usize,
        word_count: usize,
    },
    InvalidPatchOffset {
        run: usize,
        triple: usize,
        offset: u32,
        instruction_bytes: usize,
    },
    PatchTripleCountMismatch {
        run: usize,
        expected: usize,
        actual: usize,
    },
    PatchTripleMismatch {
        run: usize,
        triple: usize,
        field: &'static str,
        expected: u64,
        actual: u64,
    },
    DdrPatchWithoutBlockWrite {
        run: usize,
        operation: usize,
        register_address: u32,
    },
    DdrPatchArgumentPlusTooWide {
        run: usize,
        operation: usize,
        value: u64,
    },
    Transaction(zero_aie_txn::TxnError),
}

impl fmt::Display for ArtifactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EntryPointOutOfRange { index, count } => {
                write!(f, "entry point {index} is outside 0..{count}")
            }
            Self::MissingPdi { entry_point } => {
                write!(f, "entry point {entry_point} has no PDI mapping")
            }
            Self::MissingInstructionRunlist { entry_point } => {
                write!(f, "entry point {entry_point} has no instruction runlist")
            }
            Self::MissingPdiPayload { index } => write!(f, "PDI payload {index} is missing"),
            Self::MissingInstructionRunlistPayload { index } => {
                write!(f, "instruction runlist {index} is missing")
            }
            Self::MissingPatchRun { run } => {
                write!(f, "patch run {run} is missing for the instruction run")
            }
            Self::InvalidPatchRunLength { run, word_count } => write!(
                f,
                "patch run {run} contains {word_count} words; expected complete 3-word triples"
            ),
            Self::InvalidPatchOffset {
                run,
                triple,
                offset,
                instruction_bytes,
            } => write!(
                f,
                "patch run {run} triple {triple} offset {offset:#x} is unaligned or outside {instruction_bytes}-byte instruction stream"
            ),
            Self::PatchTripleCountMismatch { run, expected, actual } => write!(
                f,
                "patch run {run} has {actual} triples, but TXN contains {expected} DDR_PATCH operations"
            ),
            Self::PatchTripleMismatch { run, triple, field, expected, actual } => write!(
                f,
                "patch run {run} triple {triple} {field} mismatch: expected {expected:#x}, got {actual:#x}"
            ),
            Self::DdrPatchWithoutBlockWrite { run, operation, register_address } => write!(
                f,
                "TXN run {run} DDR_PATCH operation {operation} at {register_address:#x} has no earlier covering BLOCKWRITE"
            ),
            Self::DdrPatchArgumentPlusTooWide { run, operation, value } => write!(
                f,
                "TXN run {run} DDR_PATCH operation {operation} addend {value:#x} exceeds the IREE host patch-table u32 field"
            ),
            Self::Transaction(error) => write!(f, "invalid Phoenix TXN run: {error}"),
        }
    }
}

impl Error for ArtifactError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transaction(error) => Some(error),
            _ => None,
        }
    }
}

impl From<zero_aie_txn::TxnError> for ArtifactError {
    fn from(value: zero_aie_txn::TxnError) -> Self {
        Self::Transaction(value)
    }
}

#[derive(Debug, Clone, Copy)]
struct BlockWritePatchRange {
    address: u32,
    payload_bytes: usize,
    payload_offset: usize,
}

fn derive_expected_patch_triples(
    run_index: usize,
    operations: &[TxnOperation<'_>],
) -> Result<Vec<[u32; 3]>, ArtifactError> {
    let mut blockwrites = Vec::<BlockWritePatchRange>::new();
    let mut expected = Vec::new();

    for (operation_index, operation) in operations.iter().enumerate() {
        match operation {
            TxnOperation::BlockWrite {
                address,
                payload,
                payload_offset,
                ..
            } => blockwrites.push(BlockWritePatchRange {
                address: *address,
                payload_bytes: payload.len(),
                payload_offset: *payload_offset,
            }),
            TxnOperation::DdrPatch {
                register_address,
                argument_index,
                argument_plus,
                ..
            } => {
                if *argument_plus > u32::MAX as u64 {
                    return Err(ArtifactError::DdrPatchArgumentPlusTooWide {
                        run: run_index,
                        operation: operation_index,
                        value: *argument_plus,
                    });
                }
                let bd_base = register_address & !0x0f;
                let matching = blockwrites.iter().find(|blockwrite| {
                    let start = blockwrite.address as u64;
                    let end = start + blockwrite.payload_bytes as u64;
                    bd_base as u64 >= start && (bd_base as u64) < end
                });
                let Some(blockwrite) = matching else {
                    return Err(ArtifactError::DdrPatchWithoutBlockWrite {
                        run: run_index,
                        operation: operation_index,
                        register_address: *register_address,
                    });
                };
                let payload_delta = (bd_base - blockwrite.address) as usize;
                let offset = blockwrite.payload_offset + payload_delta;
                let offset =
                    u32::try_from(offset).map_err(|_| ArtifactError::PatchTripleMismatch {
                        run: run_index,
                        triple: expected.len(),
                        field: "payload offset overflow",
                        expected: u32::MAX as u64,
                        actual: offset as u64,
                    })?;
                expected.push([offset, *argument_index, *argument_plus as u32]);
            }
            _ => {}
        }
    }

    Ok(expected)
}

/// Result of comparing a BLOCKWRITE's dedicated tile coordinates with
/// the tile encoded in its resolved Phoenix NPU1 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockWriteCoordinateConsistency {
    /// The dedicated coordinate pair and address tile fields agree.
    Match,
    /// The non-zero dedicated coordinate pair disagrees with the address.
    Mismatch,
    /// Dedicated coordinates are zero/zero while the address names another
    /// tile; this is ambiguous because the TXN stream loses producer-path
    /// provenance (buffer-relative vs omitted coordinate attributes).
    AmbiguousZeroCoordinates,
}

/// Non-mutating Phoenix NPU1 interpretation of one resolved BLOCKWRITE address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockWriteAddressReport {
    pub dedicated_column: u8,
    pub dedicated_row: u8,
    pub address_column: u8,
    pub address_row: u8,
    pub in_tile_offset: u32,
    pub consistency: BlockWriteCoordinateConsistency,
}

/// Decode the NPU1 address fields inherited from the pinned AIE2 target model.
/// This reports mismatches but never rejects or rewrites the original TXN.
pub fn inspect_npu1_blockwrite_address(
    tile_coordinates: u32,
    address: u32,
) -> BlockWriteAddressReport {
    let dedicated_column = (tile_coordinates & 0xff) as u8;
    let dedicated_row = ((tile_coordinates >> 8) & 0xff) as u8;
    let address_column = ((address >> 25) & 0x7f) as u8;
    let address_row = ((address >> 20) & 0x1f) as u8;
    let in_tile_offset = address & 0x000f_ffff;

    let consistency =
        if dedicated_column == 0 && dedicated_row == 0 && (address_column != 0 || address_row != 0)
        {
            BlockWriteCoordinateConsistency::AmbiguousZeroCoordinates
        } else if dedicated_column == address_column && dedicated_row == address_row {
            BlockWriteCoordinateConsistency::Match
        } else {
            BlockWriteCoordinateConsistency::Mismatch
        };

    BlockWriteAddressReport {
        dedicated_column,
        dedicated_row,
        address_column,
        address_row,
        in_tile_offset,
        consistency,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxnRunReport {
    pub instruction_words: usize,
    pub instruction_bytes: usize,
    pub operation_count: usize,
    pub write_count: usize,
    pub blockwrite_count: usize,
    pub blockwrite_addresses: Vec<BlockWriteAddressReport>,
    pub maskwrite_count: usize,
    pub tct_count: usize,
    pub tct_sync: Vec<TctSyncReport>,
    pub ddr_patch_count: usize,
    pub host_patch_table_present: bool,
    pub patch_triple_count: usize,
    pub checked_patch_offsets: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableReport {
    pub entry_point: String,
    pub pdi_bytes: usize,
    pub instruction_runlist_index: usize,
    pub runs: Vec<TxnRunReport>,
}

/// Function index used by the pinned IREE AMD-XDNA NPU1 hardware-context
/// constructor. This is source-derived from hwctx.cpp, where m_func is
/// initialized to zero for the one-PDI/one-CU context path.
pub const IREE_NPU1_DEFAULT_CU_FUNCTION: u8 = 0;

/// Host-only description of the PDI/CU association for one PDIR entry point.
/// The PDI bytes themselves are not copied and no BO or context is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CuArtifactPlan {
    pub entry_point_ordinal: usize,
    pub entry_point: String,
    pub pdi_index: usize,
    pub pdi_bytes: usize,
    pub cu_function: u8,
}

/// Resolve the one-PDI/one-CU mapping used by the pinned IREE NPU1 runtime.
///
/// IREE names the CU with the PDIR entry-point string and currently assigns
/// function index zero. This planner deliberately rejects missing PDI mappings;
/// it does not infer support for multi-PDI contexts or firmware CU semantics.
pub fn plan_npu1_cu_artifact(
    executable: &PdirExecutable,
    entry_point_index: usize,
) -> Result<CuArtifactPlan, ArtifactError> {
    let count = executable.entry_points.len();
    let entry_point = executable.entry_points.get(entry_point_index).ok_or(
        ArtifactError::EntryPointOutOfRange {
            index: entry_point_index,
            count,
        },
    )?;
    let pdi_index =
        *executable
            .pdi_indices
            .get(entry_point_index)
            .ok_or(ArtifactError::MissingPdi {
                entry_point: entry_point_index,
            })?;
    if pdi_index < 0 {
        return Err(ArtifactError::MissingPdi {
            entry_point: entry_point_index,
        });
    }
    let pdi_index = pdi_index as usize;
    let pdi = executable
        .pdis
        .get(pdi_index)
        .ok_or(ArtifactError::MissingPdiPayload { index: pdi_index })?;

    Ok(CuArtifactPlan {
        entry_point_ordinal: entry_point_index,
        entry_point: entry_point.clone(),
        pdi_index,
        pdi_bytes: pdi.len(),
        cu_function: IREE_NPU1_DEFAULT_CU_FUNCTION,
    })
}

/// Validate one PDIR entry point by parsing every instruction run as a TXN
/// stream and checking each patch byte offset is aligned and points to a full
/// u32 word inside its corresponding instruction run. Argument indices and
/// patch effects remain opaque; no firmware meaning is inferred.
pub fn inspect_entrypoint(
    executable: &PdirExecutable,
    entry_point_index: usize,
) -> Result<ExecutableReport, ArtifactError> {
    let count = executable.entry_points.len();
    let name = executable.entry_points.get(entry_point_index).ok_or(
        ArtifactError::EntryPointOutOfRange {
            index: entry_point_index,
            count,
        },
    )?;

    let pdi_index =
        *executable
            .pdi_indices
            .get(entry_point_index)
            .ok_or(ArtifactError::MissingPdi {
                entry_point: entry_point_index,
            })?;
    if pdi_index < 0 {
        return Err(ArtifactError::MissingPdi {
            entry_point: entry_point_index,
        });
    }
    let pdi = executable
        .pdis
        .get(pdi_index as usize)
        .ok_or(ArtifactError::MissingPdiPayload {
            index: pdi_index as usize,
        })?;

    let runlist_index = *executable
        .asm_instr_runlist_indices
        .get(entry_point_index)
        .ok_or(ArtifactError::MissingInstructionRunlist {
            entry_point: entry_point_index,
        })?;
    if runlist_index < 0 {
        return Err(ArtifactError::MissingInstructionRunlist {
            entry_point: entry_point_index,
        });
    }
    let runlist_index = runlist_index as usize;
    let runs = executable.asm_instr_runlists.get(runlist_index).ok_or(
        ArtifactError::MissingInstructionRunlistPayload {
            index: runlist_index,
        },
    )?;
    let patch_runs = executable.patch_runlists.get(runlist_index);

    let mut reports = Vec::with_capacity(runs.len());
    for (run_index, words) in runs.iter().enumerate() {
        let mut bytes = Vec::with_capacity(words.len() * 4);
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        let txn = TxnStream::parse(&bytes)?;
        let patches: &[u32] = match patch_runs {
            Some(all_runs) => all_runs
                .get(run_index)
                .ok_or(ArtifactError::MissingPatchRun { run: run_index })?
                .as_slice(),
            None => &[],
        };

        if patches.len() % 3 != 0 {
            return Err(ArtifactError::InvalidPatchRunLength {
                run: run_index,
                word_count: patches.len(),
            });
        }

        for (triple_index, triple) in patches.chunks_exact(3).enumerate() {
            let offset = triple[0];
            let end = (offset as usize).checked_add(4);
            let outside_run = match end {
                Some(end) => end > bytes.len(),
                None => true,
            };
            if offset % 4 != 0 || outside_run {
                return Err(ArtifactError::InvalidPatchOffset {
                    run: run_index,
                    triple: triple_index,
                    offset,
                    instruction_bytes: bytes.len(),
                });
            }
        }

        let expected_patches = derive_expected_patch_triples(run_index, &txn.operations)?;
        if patch_runs.is_some() && patches.len() / 3 != expected_patches.len() {
            return Err(ArtifactError::PatchTripleCountMismatch {
                run: run_index,
                expected: expected_patches.len(),
                actual: patches.len() / 3,
            });
        }
        if patch_runs.is_some() {
            for (triple_index, (actual, expected)) in patches
                .chunks_exact(3)
                .zip(expected_patches.iter())
                .enumerate()
            {
                for (field, actual_value, expected_value) in [
                    ("payload offset", actual[0] as u64, expected[0] as u64),
                    ("argument index", actual[1] as u64, expected[1] as u64),
                    ("argument addend", actual[2] as u64, expected[2] as u64),
                ] {
                    if actual_value != expected_value {
                        return Err(ArtifactError::PatchTripleMismatch {
                            run: run_index,
                            triple: triple_index,
                            field,
                            expected: expected_value,
                            actual: actual_value,
                        });
                    }
                }
            }
        }

        let mut report = TxnRunReport {
            instruction_words: words.len(),
            instruction_bytes: bytes.len(),
            operation_count: txn.operations.len(),
            write_count: 0,
            blockwrite_count: 0,
            blockwrite_addresses: Vec::new(),
            maskwrite_count: 0,
            tct_count: 0,
            tct_sync: analyze_npu1_tct_sync(&txn.header, &txn.operations),
            ddr_patch_count: 0,
            host_patch_table_present: patch_runs.is_some(),
            patch_triple_count: patches.len() / 3,
            checked_patch_offsets: patches.len() / 3,
        };
        for operation in &txn.operations {
            match operation {
                TxnOperation::Write { .. } => report.write_count += 1,
                TxnOperation::BlockWrite {
                    tile_coordinates,
                    address,
                    ..
                } => {
                    report.blockwrite_count += 1;
                    report
                        .blockwrite_addresses
                        .push(inspect_npu1_blockwrite_address(*tile_coordinates, *address));
                }
                TxnOperation::MaskWrite { .. } => report.maskwrite_count += 1,
                TxnOperation::Tct { .. } => report.tct_count += 1,
                TxnOperation::DdrPatch { .. } => report.ddr_patch_count += 1,
            }
        }
        reports.push(report);
    }

    Ok(ExecutableReport {
        entry_point: name.clone(),
        pdi_bytes: pdi.len(),
        instruction_runlist_index: runlist_index,
        runs: reports,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_pdir::PdirExecutable;

    fn fixture(patch_words: Vec<u32>) -> PdirExecutable {
        // TXN v0.1 header, one BLOCKWRITE BD payload, and one DDR_PATCH.
        let words = vec![
            0x0603_0100,
            0x0000_0104,
            2,
            84,
            1,
            1,
            0x0200_9000,
            20,
            0xaabb_ccdd,
            129,
            48,
            0,
            0,
            0,
            0,
            0x0200_9004,
            0,
            0,
            0,
            0,
            0,
        ];
        PdirExecutable {
            entry_points: vec!["test_entry".into()],
            pdi_indices: vec![0],
            pdis: vec![vec![0xaa; 16]],
            asm_instr_runlist_indices: vec![0],
            asm_instr_runlists: vec![vec![words]],
            reconf_data_runlist_indices: vec![-1],
            reconf_data_runlists: vec![],
            patch_runlists: vec![vec![patch_words]],
        }
    }

    #[test]
    fn decodes_matching_phoenix_npu1_blockwrite_tile_address() {
        let report = inspect_npu1_blockwrite_address(1, 0x0200_9000);
        assert_eq!(report.dedicated_column, 1);
        assert_eq!(report.dedicated_row, 0);
        assert_eq!(report.address_column, 1);
        assert_eq!(report.address_row, 0);
        assert_eq!(report.in_tile_offset, 0x9000);
        assert_eq!(report.consistency, BlockWriteCoordinateConsistency::Match);
    }

    #[test]
    fn reports_nonzero_blockwrite_coordinate_mismatch_without_rejecting() {
        let report = inspect_npu1_blockwrite_address(1, 0x0400_9000);
        assert_eq!(report.address_column, 2);
        assert_eq!(
            report.consistency,
            BlockWriteCoordinateConsistency::Mismatch
        );
    }

    #[test]
    fn preserves_ambiguous_zero_coordinate_buffer_address_case() {
        let report = inspect_npu1_blockwrite_address(0, 0x0201_d000);
        assert_eq!(report.address_column, 1);
        assert_eq!(report.address_row, 0);
        assert_eq!(
            report.consistency,
            BlockWriteCoordinateConsistency::AmbiguousZeroCoordinates
        );
    }

    #[test]
    fn zero_coordinates_and_tile_zero_address_are_a_match() {
        let report = inspect_npu1_blockwrite_address(0, 0x0001_d000);
        assert_eq!(report.address_column, 0);
        assert_eq!(report.address_row, 0);
        assert_eq!(report.consistency, BlockWriteCoordinateConsistency::Match);
    }

    #[test]
    fn entrypoint_report_includes_blockwrite_address_diagnostics() {
        // TXN header + one 20-byte BLOCKWRITE to shim tile (1,0), offset 0x9000.
        let words = vec![
            0x0603_0100,
            0x0000_0104,
            1,
            36,
            1,
            1,
            0x0200_9000,
            20,
            0xdead_beef,
        ];
        let executable = PdirExecutable {
            entry_points: vec!["blockwrite_entry".into()],
            pdi_indices: vec![0],
            pdis: vec![vec![0xaa; 16]],
            asm_instr_runlist_indices: vec![0],
            asm_instr_runlists: vec![vec![words]],
            reconf_data_runlist_indices: vec![-1],
            reconf_data_runlists: vec![],
            patch_runlists: vec![vec![vec![]]],
        };

        let report = inspect_entrypoint(&executable, 0).unwrap();
        assert_eq!(report.runs[0].blockwrite_count, 1);
        assert_eq!(
            report.runs[0].blockwrite_addresses,
            vec![BlockWriteAddressReport {
                dedicated_column: 1,
                dedicated_row: 0,
                address_column: 1,
                address_row: 0,
                in_tile_offset: 0x9000,
                consistency: BlockWriteCoordinateConsistency::Match,
            }]
        );
    }

    #[test]
    fn validates_txn_run_and_patch_word_offsets() {
        let report = inspect_entrypoint(&fixture(vec![32, 0, 0]), 0).unwrap();
        assert_eq!(report.entry_point, "test_entry");
        assert_eq!(report.pdi_bytes, 16);
        assert_eq!(report.runs[0].operation_count, 2);
        assert_eq!(report.runs[0].blockwrite_count, 1);
        assert_eq!(report.runs[0].ddr_patch_count, 1);
        assert_eq!(report.runs[0].patch_triple_count, 1);
        assert_eq!(report.runs[0].checked_patch_offsets, 1);
    }

    #[test]
    fn accepts_legacy_pdir_without_optional_host_patch_table() {
        let mut executable = fixture(vec![32, 0, 0]);
        executable.patch_runlists.clear();
        let report = inspect_entrypoint(&executable, 0).unwrap();
        assert!(!report.runs[0].host_patch_table_present);
        assert_eq!(report.runs[0].ddr_patch_count, 1);
        assert_eq!(report.runs[0].patch_triple_count, 0);
    }

    #[test]
    fn rejects_unaligned_patch_offsets() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![33, 0, 0]), 0),
            Err(ArtifactError::InvalidPatchOffset { .. })
        ));
    }

    #[test]
    fn rejects_patch_run_with_incomplete_triple() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![32, 0]), 0),
            Err(ArtifactError::InvalidPatchRunLength {
                run: 0,
                word_count: 2
            })
        ));
    }

    #[test]
    fn rejects_patch_offsets_outside_instruction_run() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![84, 0, 0]), 0),
            Err(ArtifactError::InvalidPatchOffset { .. })
        ));
    }

    #[test]
    fn rejects_patch_table_offset_that_does_not_match_ddr_patch() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![36, 0, 0]), 0),
            Err(ArtifactError::PatchTripleMismatch {
                field: "payload offset",
                ..
            })
        ));
    }

    #[test]
    fn rejects_patch_table_argument_index_mismatch() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![32, 1, 0]), 0),
            Err(ArtifactError::PatchTripleMismatch {
                field: "argument index",
                ..
            })
        ));
    }

    #[test]
    fn rejects_patch_table_argument_addend_mismatch() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![32, 0, 4]), 0),
            Err(ArtifactError::PatchTripleMismatch {
                field: "argument addend",
                ..
            })
        ));
    }

    #[test]
    fn rejects_patch_table_count_mismatch() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![]), 0),
            Err(ArtifactError::PatchTripleCountMismatch {
                expected: 1,
                actual: 0,
                ..
            })
        ));
    }

    #[test]
    fn rejects_ddr_patch_without_covering_blockwrite() {
        let mut executable = fixture(vec![32, 0, 0]);
        executable.asm_instr_runlists[0][0][15] = 0x0300_9004;
        assert!(matches!(
            inspect_entrypoint(&executable, 0),
            Err(ArtifactError::DdrPatchWithoutBlockWrite { .. })
        ));
    }

    #[test]
    fn rejects_ddr_patch_addend_wider_than_host_patch_table_field() {
        let mut executable = fixture(vec![32, 0, 0]);
        executable.asm_instr_runlists[0][0][20] = 1;
        assert!(matches!(
            inspect_entrypoint(&executable, 0),
            Err(ArtifactError::DdrPatchArgumentPlusTooWide { .. })
        ));
    }

    #[test]
    fn rejects_invalid_transaction_run() {
        let mut executable = fixture(vec![]);
        executable.asm_instr_runlists[0][0][3] = 83;
        assert!(matches!(
            inspect_entrypoint(&executable, 0),
            Err(ArtifactError::Transaction(_))
        ));
    }

    #[test]
    fn rejects_missing_entry_point() {
        assert!(matches!(
            inspect_entrypoint(&fixture(vec![]), 1),
            Err(ArtifactError::EntryPointOutOfRange { .. })
        ));
    }

    #[test]
    fn plans_npu1_pdi_cu_mapping_from_entrypoint() {
        let plan = plan_npu1_cu_artifact(&fixture(vec![]), 0).unwrap();
        assert_eq!(
            plan,
            CuArtifactPlan {
                entry_point_ordinal: 0,
                entry_point: "test_entry".into(),
                pdi_index: 0,
                pdi_bytes: 16,
                cu_function: IREE_NPU1_DEFAULT_CU_FUNCTION,
            }
        );
        assert_eq!(plan.cu_function, 0);
    }

    #[test]
    fn rejects_npu1_cu_plan_without_pdi_mapping() {
        let mut executable = fixture(vec![]);
        executable.pdi_indices[0] = -1;
        assert_eq!(
            plan_npu1_cu_artifact(&executable, 0),
            Err(ArtifactError::MissingPdi { entry_point: 0 })
        );
    }

    #[test]
    fn rejects_npu1_cu_plan_with_missing_pdi_payload() {
        let mut executable = fixture(vec![]);
        executable.pdi_indices[0] = 2;
        assert_eq!(
            plan_npu1_cu_artifact(&executable, 0),
            Err(ArtifactError::MissingPdiPayload { index: 2 })
        );
    }
}
