//! Host-only CDO v2 fixture inspector and semantic comparator.
//! This tool reads ordinary files only; it never opens an NPU device.

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process,
};

use zero_phoenix_artifact::{
    compare_cdo_semantics, parse_cdo_v2, replay_bootgen_cdo_v2, CdoCommandKind, CdoV2,
};

fn histogram(cdo: &CdoV2) -> BTreeMap<u16, usize> {
    let mut counts = BTreeMap::new();
    for command in &cdo.commands {
        *counts.entry(command.opcode).or_insert(0) += 1;
    }
    counts
}

fn print_summary(label: &str, path: &Path, bytes: &[u8], cdo: &CdoV2) {
    let counts = histogram(cdo);
    let nop_words: BTreeMap<usize, usize> = cdo
        .commands
        .iter()
        .filter(|command| command.kind == CdoCommandKind::Nop)
        .fold(BTreeMap::new(), |mut map, command| {
            *map.entry(command.raw_arguments.len()).or_insert(0) += 1;
            map
        });
    let dma_payload_words: usize = cdo
        .commands
        .iter()
        .filter(|command| matches!(command.kind, CdoCommandKind::DmaWrite { .. }))
        .map(|command| command.raw_arguments.len().saturating_sub(2))
        .sum();

    println!("{label}: {}", path.display());
    println!(
        "  bytes={} commands={} payload_words={}",
        bytes.len(),
        cdo.commands.len(),
        cdo.declared_payload_words
    );
    println!("  opcode_counts={counts:?}");
    println!("  nop_argument_word_histogram={nop_words:?}");
    println!("  dma_write_payload_words={dma_payload_words}");
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_default();
    let Some(output_path) = args.next() else {
        return Err(format!(
            "usage: {} <merged-output-cdo> <input-cdo-1> [input-cdo-2 ...]",
            PathBuf::from(program).display()
        )
        .into());
    };
    let input_paths: Vec<PathBuf> = args.map(PathBuf::from).collect();
    if input_paths.is_empty() {
        return Err("at least one input CDO is required".into());
    }

    let output_path = PathBuf::from(output_path);
    let output_bytes = fs::read(&output_path)?;
    let output = parse_cdo_v2(&output_bytes)?;
    let mut inputs = Vec::with_capacity(input_paths.len());

    for path in &input_paths {
        let bytes = fs::read(path)?;
        let parsed = parse_cdo_v2(&bytes)?;
        print_summary("INPUT", path, &bytes, &parsed);
        inputs.push(parsed);
    }

    println!();
    print_summary("MERGED_OUTPUT", &output_path, &output_bytes, &output);
    let input_refs: Vec<&CdoV2> = inputs.iter().collect();
    let comparison = compare_cdo_semantics(&input_refs, &output);
    println!();
    println!("SEMANTIC_COMPARISON:");
    println!(
        "  input_semantic_commands={}",
        comparison.input_semantic_commands
    );
    println!(
        "  output_semantic_commands={}",
        comparison.output_semantic_commands
    );
    println!("  equivalent={}", comparison.is_equivalent());
    if let Some(difference) = &comparison.first_difference {
        println!("  first_difference={difference:?}");
    }
    println!("  nop_records_are_excluded=true");

    if !comparison.is_equivalent() {
        return Err("input/output semantic streams differ".into());
    }

    let replay = replay_bootgen_cdo_v2(&input_refs)?;
    println!();
    println!("BOOTGEN_AUTO_ALIGN_REPLAY:");
    for input in &replay.inputs {
        println!(
            "  input[{}]: source_commands={} source_nops={} generated_padding_records={} generated_padding_words={} encoded_bytes={}",
            input.input_file_index,
            input.source_commands,
            input.source_nop_records,
            input.generated_padding_records,
            input.generated_padding_words,
            input.encoded_bytes
        );
    }
    println!("  generated_padding_events={}", replay.padding_events.len());
    for event in &replay.padding_events {
        println!(
            "  padding: input={} source_offset_words={} nop_words={} pos_before={} pos_after_dma_header={} destination_lane={}",
            event.input_file_index,
            event.source_command_offset_words,
            event.padding_words,
            event.position_before_padding,
            event.position_after_dma_header,
            event.destination_word_lane
        );
    }
    println!("  replay_bytes={}", replay.merged_bytes.len());
    println!("  expected_bytes={}", output_bytes.len());
    let byte_exact = replay.merged_bytes == output_bytes;
    println!("  byte_exact={byte_exact}");
    if !byte_exact {
        let first_difference = replay
            .merged_bytes
            .iter()
            .zip(output_bytes.iter())
            .position(|(left, right)| left != right);
        println!("  first_byte_difference={first_difference:?}");
        println!("  replay_sha256_requires_external_hash_tool=true");
        return Err("Bootgen replay differs from the extracted merged CDO".into());
    }
    println!("  nop_placement_and_generated_padding_attribution=PROVEN_BY_EXACT_REPLAY");
    println!("  bootgen_byte_exact_replay=PASS");
    println!("  hardware_access=NONE");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("zero-cdo-inspect: {error}");
        process::exit(1);
    }
}
