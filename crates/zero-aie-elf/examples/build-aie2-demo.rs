use std::{env, error::Error, fs, path::PathBuf};

use zero_aie2_encode::Aie2Instruction;
use zero_aie_elf::encode_aie2_elf32_exec_from_instructions;

fn main() -> Result<(), Box<dyn Error>> {
    let output = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/zero-aie2-demo.elf"));

    let instructions = [
        Aie2Instruction::Add {
            dst: 5,
            src0: 3,
            src1: 2,
        },
        Aie2Instruction::VAdd16 {
            dst: 4,
            src0: 5,
            src1: 6,
        },
        Aie2Instruction::DenseVmac {
            dst_cm: 5,
            acc_cm: 6,
            src0_x: 4,
            src1_x: 5,
            control_r: 9,
        },
        Aie2Instruction::Vlda128 {
            dst: 3,
            dst_high: false,
            pointer: 2,
        },
        Aie2Instruction::Vldb128Indexed {
            dst: 3,
            dst_high: false,
            pointer: 2,
            index: 4,
        },
        Aie2Instruction::Vst128Indexed {
            src: 3,
            src_high: false,
            pointer: 2,
            index: 0,
        },
    ];

    let bytes = encode_aie2_elf32_exec_from_instructions(0x2000, 0, &instructions)?;
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&output, &bytes)?;

    println!("AIE2 ELF32 demo written: {}", output.display());
    println!("Bytes: {}", bytes.len());
    println!("Instructions: {}", instructions.len());
    println!("Load address: 0x2000");
    println!("e_entry: 0x00000000 (raw field; no loader semantics asserted)");
    println!("Hardware access: NONE");
    println!("This is an encoding demo, not a scheduled or executable neural kernel.");
    Ok(())
}
