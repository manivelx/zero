use std::{env, error::Error, fs};
use zero_pdir::PdirExecutable;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let pdir_path = args
        .next()
        .ok_or("usage: inspect-phoenix-pdir <raw-pdir> [entry-point-index]")?;
    let entry_point_index = args
        .next()
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or(0usize);
    if args.next().is_some() {
        return Err("too many arguments".into());
    }

    let bytes = fs::read(&pdir_path)?;
    let executable = PdirExecutable::parse(&bytes)?;
    let report = zero_phoenix_artifact::inspect_entrypoint(&executable, entry_point_index)?;
    let cu_plan =
        zero_phoenix_artifact::plan_npu1_cu_artifact(&executable, entry_point_index)?;

    println!("ZERO Phoenix executable inspection");
    println!("Input: {pdir_path}");
    println!("PDIR bytes: {}", bytes.len());
    println!("Entry point: {}", report.entry_point);
    println!("PDI index: {}", cu_plan.pdi_index);
    println!("PDI bytes: {}", report.pdi_bytes);
    println!("CU function: {}", cu_plan.cu_function);
    println!("Instruction runlist: {}", report.instruction_runlist_index);
    for (index, run) in report.runs.iter().enumerate() {
        println!("Run {index}:");
        println!(
            "  Instructions: {} u32 words ({} bytes)",
            run.instruction_words, run.instruction_bytes
        );
        println!("  TXN operations: {}", run.operation_count);
        println!("  WRITE: {}", run.write_count);
        println!("  BLOCKWRITE: {}", run.blockwrite_count);
        println!("  MASKWRITE: {}", run.maskwrite_count);
        println!("  TCT: {}", run.tct_count);
        println!("  DDR_PATCH: {}", run.ddr_patch_count);
        println!("  PDIR patch triples: {}", run.patch_triple_count);
        println!("  Patch offsets checked: {}", run.checked_patch_offsets);
    }
    println!("PDIR/TXN structural cross-validation: PASS");
    println!("Firmware semantics and NPU execution: NOT TESTED");
    Ok(())
}
