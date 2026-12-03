use std::{env, error::Error, fs, path::PathBuf, process};

use zero_pdir::PdirExecutable;
use zero_phoenix_artifact::{
    inspect_entrypoint, plan_npu1_cu_artifact, BlockWriteCoordinateConsistency, TctSyncStatus,
};

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_default();
    let Some(path) = args.next() else {
        return Err(format!(
            "usage: {} <raw-pdir-flatbuffer> [entry-point-index]",
            PathBuf::from(program).display()
        )
        .into());
    };
    let entry_point_index = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?
        .unwrap_or(0);
    if args.next().is_some() {
        return Err("too many arguments".into());
    }

    let path = PathBuf::from(path);
    let bytes = fs::read(&path)?;
    let executable = PdirExecutable::parse(&bytes)?;
    let plan = plan_npu1_cu_artifact(&executable, entry_point_index)?;
    let report = inspect_entrypoint(&executable, entry_point_index)?;

    println!("ZERO Phoenix NPU1 artifact inspection");
    println!("Input: {}", path.display());
    println!("PDIR bytes: {}", bytes.len());
    println!("Entry point ordinal: {}", plan.entry_point_ordinal);
    println!("Entry point: {}", plan.entry_point);
    println!("PDI index: {}", plan.pdi_index);
    println!("PDI payload bytes: {}", plan.pdi_bytes);
    println!("IREE NPU1 CU function: {}", plan.cu_function);
    println!(
        "Instruction runlist index: {}",
        report.instruction_runlist_index
    );

    for (index, run) in report.runs.iter().enumerate() {
        println!();
        println!("Instruction run {index}:");
        println!(
            "  Size: {} bytes ({} words)",
            run.instruction_bytes, run.instruction_words
        );
        println!("  Operations: {}", run.operation_count);
        println!(
            "  WRITE={} BLOCKWRITE={} MASKWRITE={} TCT={} DDR_PATCH={}",
            run.write_count,
            run.blockwrite_count,
            run.maskwrite_count,
            run.tct_count,
            run.ddr_patch_count
        );
        println!(
            "  Host patch table: {}",
            if run.host_patch_table_present {
                "present and validated"
            } else {
                "absent (legacy-compatible)"
            }
        );
        println!("  Patch triples validated: {}", run.checked_patch_offsets);

        for (blockwrite_index, address) in run.blockwrite_addresses.iter().enumerate() {
            let consistency = match address.consistency {
                BlockWriteCoordinateConsistency::Match => "match",
                BlockWriteCoordinateConsistency::Mismatch => "MISMATCH",
                BlockWriteCoordinateConsistency::AmbiguousZeroCoordinates => {
                    "ambiguous-zero-coordinates"
                }
            };
            println!(
                "  BLOCKWRITE[{blockwrite_index}]: dedicated=({}, {}) address=({}, {}) offset={:#07x} {consistency}",
                address.dedicated_column,
                address.dedicated_row,
                address.address_column,
                address.address_row,
                address.in_tile_offset
            );
        }

        for sync in &run.tct_sync {
            let direction = match sync.direction {
                0 => "S2MM",
                1 => "MM2S",
                2 => "ControlMM2S",
                3 => "TraceS2MM",
                _ => "unknown",
            };
            match &sync.status {
                TctSyncStatus::MatchedCandidate {
                    queue_write_operation,
                    bd_id_low_bits,
                } => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} candidate=WRITE[op {}] bd-low={:#x}",
                    sync.operation_index,
                    sync.column,
                    sync.row,
                    sync.channel,
                    queue_write_operation,
                    bd_id_low_bits
                ),
                TctSyncStatus::EarlierQueuePushWithoutToken {
                    queue_write_operation,
                } => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} NO-TOKEN queue push at WRITE[op {}]",
                    sync.operation_index,
                    sync.column,
                    sync.row,
                    sync.channel,
                    queue_write_operation
                ),
                TctSyncStatus::NoEarlierQueuePush => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} no earlier recognized queue push in this run",
                    sync.operation_index, sync.column, sync.row, sync.channel
                ),
                TctSyncStatus::UnsupportedDirection => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} unsupported direction",
                    sync.operation_index, sync.column, sync.row, sync.channel
                ),
                TctSyncStatus::UnsupportedTileRange => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} unsupported range={}x{}",
                    sync.operation_index,
                    sync.column,
                    sync.row,
                    sync.channel,
                    sync.column_count,
                    sync.row_count
                ),
                TctSyncStatus::TileOutsideHeaderGeometry => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} outside TXN geometry",
                    sync.operation_index, sync.column, sync.row, sync.channel
                ),
            }
        }
    }

    println!();
    println!("No BOs, hardware contexts, firmware commands, or NPU execution were performed.");
    println!("Structural validation is not proof of firmware acceptance or execution safety.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("zero-artifact-inspect: {error}");
        process::exit(1);
    }
}
