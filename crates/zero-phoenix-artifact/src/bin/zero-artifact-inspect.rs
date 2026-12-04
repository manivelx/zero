use std::{env, error::Error, fs, path::PathBuf, process};

use zero_pdir::PdirExecutable;
use zero_phoenix_artifact::{
    inspect_entrypoint, plan_npu1_cu_artifact, BlockWriteCoordinateConsistency,
    TctBdConfigurationStatus, TctBdDescriptor, TctBdPoolStatus, TctSyncStatus,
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
                TctSyncStatus::AnalyzedRange {
                    candidates,
                    missing_tiles,
                    pushes_without_token,
                } => {
                    println!(
                        "  TCT[op {}]: tile=({}, {}) {direction} channel={} range={}x{} candidates={} missing_tiles={} no_token_pushes={}",
                        sync.operation_index,
                        sync.column,
                        sync.row,
                        sync.channel,
                        sync.column_count,
                        sync.row_count,
                        candidates.len(),
                        missing_tiles.len(),
                        pushes_without_token.len()
                    );
                    for candidate in candidates {
                        println!(
                            "    candidate tile=({}, {}) WRITE[op {}] bd={}",
                            candidate.column,
                            candidate.row,
                            candidate.queue_write_operation,
                            candidate.bd_id
                        );
                        match candidate.bd_pool {
                            TctBdPoolStatus::InChannelPool {
                                first_bd,
                                end_bd_exclusive,
                            } => println!(
                                "      BD_POOL: valid ids={first_bd}..{end_bd_exclusive}"
                            ),
                            TctBdPoolStatus::OutsideChannelPool {
                                first_bd,
                                end_bd_exclusive,
                            } => println!(
                                "      BD_POOL: INVALID bd={} allowed={first_bd}..{end_bd_exclusive}",
                                candidate.bd_id
                            ),
                            TctBdPoolStatus::UnsupportedChannel {
                                channel,
                                channel_count,
                            } => println!(
                                "      BD_POOL: INVALID channel={channel} supported=0..{channel_count}"
                            ),
                        }
                        match candidate.bd_configuration {
                            TctBdConfigurationStatus::Matched {
                                blockwrite_operation,
                                payload_bytes,
                                descriptor_words,
                                raw_words,
                                decoded,
                            } => {
                                println!(
                                    "      BD_CONFIG: BLOCKWRITE[op {blockwrite_operation}] payload={payload_bytes} bytes descriptor_words={descriptor_words}"
                                );
                                let words = raw_words[..descriptor_words]
                                    .iter()
                                    .map(|word| format!("{word:08x}"))
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                println!("      BD_WORDS: {words}");
                                match decoded {
                                    TctBdDescriptor::Shim(bd) => println!(
                                        "      BD_FIELDS[shim]: length={} offset={} d0={} d0_stride={} d1={} d1_stride={} burst_bytes={:?} d2_stride={} axcache={} valid={} next_bd={} use_next_bd={} packet={} packet_id={} packet_type={} ooo={} iter_current={} iter_size={} iter_stride={} lock_release=({},{}) lock_acquire=({},{},{})",
                                        bd.buffer_length, bd.buffer_offset, bd.d0_size,
                                        bd.d0_stride_encoded, bd.d1_size, bd.d1_stride_encoded,
                                        bd.burst_length_bytes(), bd.d2_stride_encoded, bd.axcache,
                                        bd.valid_bd, bd.next_bd, bd.use_next_bd, bd.enable_packet,
                                        bd.packet_id, bd.packet_type, bd.out_of_order_id,
                                        bd.iteration_current, bd.iteration_size, bd.iteration_stride_encoded,
                                        bd.lock_release_value, bd.lock_release_id, bd.lock_acquire_enable,
                                        bd.lock_acquire_value, bd.lock_acquire_id
                                    ),
                                    TctBdDescriptor::MemTile(bd) => println!(
                                        "      BD_FIELDS[memtile]: length={} offset={} d0={} d0_stride={} d1={} d1_stride={} d2_stride={} zero_before=({},{},{}) zero_after=({},{},{}) valid={} next_bd={} use_next_bd={} packet={} packet_id={} packet_type={} ooo={} iter=({},{},{}) lock_release=({},{}) lock_acquire=({},{},{})",
                                        bd.buffer_length, bd.buffer_offset, bd.d0_size, bd.d0_stride_encoded,
                                        bd.d1_size, bd.d1_stride_encoded, bd.d2_stride_encoded,
                                        bd.d0_zero_before, bd.d1_zero_before, bd.d2_zero_before,
                                        bd.d0_zero_after, bd.d1_zero_after, bd.d2_zero_after,
                                        bd.valid_bd, bd.next_bd, bd.use_next_bd, bd.enable_packet,
                                        bd.packet_id, bd.packet_type, bd.out_of_order_id,
                                        bd.iteration_current, bd.iteration_size, bd.iteration_stride_encoded,
                                        bd.lock_release_value, bd.lock_release_id, bd.lock_acquire_enable,
                                        bd.lock_acquire_value, bd.lock_acquire_id
                                    ),
                                    TctBdDescriptor::Core(bd) => println!(
                                        "      BD_FIELDS[core]: length={} offset_words={} d0={} d0_stride={} d1={} d1_stride={} d2_stride={} valid={} next_bd={} use_next_bd={} packet={} packet_id={} packet_type={} ooo={} iter=({},{},{}) lock_release=({},{}) lock_acquire=({},{},{})",
                                        bd.buffer_length, bd.buffer_offset_words, bd.d0_size,
                                        bd.d0_stride_encoded, bd.d1_size, bd.d1_stride_encoded,
                                        bd.d2_stride_encoded, bd.valid_bd, bd.next_bd, bd.use_next_bd,
                                        bd.enable_packet, bd.packet_id, bd.packet_type, bd.out_of_order_id,
                                        bd.iteration_current, bd.iteration_size, bd.iteration_stride_encoded,
                                        bd.lock_release_value, bd.lock_release_id, bd.lock_acquire_enable,
                                        bd.lock_acquire_value, bd.lock_acquire_id
                                    ),
                                }
                            },
                            TctBdConfigurationStatus::MissingPriorBlockWrite => println!(
                                "      BD_CONFIG: no earlier BLOCKWRITE for this tile/BD address"
                            ),
                            TctBdConfigurationStatus::InvalidPayloadSize {
                                blockwrite_operation,
                                payload_bytes,
                                expected_bytes,
                            } => println!(
                                "      BD_CONFIG: BLOCKWRITE[op {blockwrite_operation}] INVALID payload={payload_bytes} bytes expected={expected_bytes}"
                            ),
                            TctBdConfigurationStatus::InvalidDescriptorEncoding {
                                blockwrite_operation,
                            } => println!(
                                "      BD_CONFIG: BLOCKWRITE[op {blockwrite_operation}] INVALID descriptor encoding"
                            ),
                        }
                    }
                    for tile in missing_tiles {
                        println!(
                            "    no earlier token-requesting queue push for tile=({}, {})",
                            tile.column, tile.row
                        );
                    }
                    for push in pushes_without_token {
                        println!(
                            "    earlier queue push without token bit: tile=({}, {}) WRITE[op {}] bd={}",
                            push.column,
                            push.row,
                            push.queue_write_operation,
                            push.bd_id
                        );
                    }
                }
                TctSyncStatus::UnsupportedDirection => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} unsupported direction",
                    sync.operation_index, sync.column, sync.row, sync.channel
                ),
                TctSyncStatus::InvalidTileRange => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} invalid range={}x{}",
                    sync.operation_index,
                    sync.column,
                    sync.row,
                    sync.channel,
                    sync.column_count,
                    sync.row_count
                ),
                TctSyncStatus::TileRangeOutsideHeaderGeometry => println!(
                    "  TCT[op {}]: tile=({}, {}) {direction} channel={} range={}x{} outside TXN geometry",
                    sync.operation_index,
                    sync.column,
                    sync.row,
                    sync.channel,
                    sync.column_count,
                    sync.row_count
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
