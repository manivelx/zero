use std::{env, error::Error, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: inspect-pdir <raw-pdir-flatbuffer>")?;
    let bytes = fs::read(&path)?;
    let executable = zero_pdir::PdirExecutable::parse(&bytes)?;

    println!("ZERO PDIR v0 inspection");
    println!("Input: {path}");
    println!("File size: {} bytes", bytes.len());
    println!("Entry points: {}", executable.entry_points.len());
    println!("PDIs: {}", executable.pdis.len());
    println!(
        "Instruction runlists: {}",
        executable.asm_instr_runlists.len()
    );
    println!(
        "Reconfiguration runlists: {}",
        executable.reconf_data_runlists.len()
    );
    println!("Patch runlists: {}", executable.patch_runlists.len());

    for (ordinal, name) in executable.entry_points.iter().enumerate() {
        println!("Entry point {ordinal}: {name}");
        let pdi_index = executable.pdi_indices[ordinal];
        let asm_index = executable.asm_instr_runlist_indices[ordinal];
        let reconf_index = executable.reconf_data_runlist_indices[ordinal];
        println!("  PDI index: {pdi_index}");
        if pdi_index >= 0 {
            println!("  PDI bytes: {}", executable.pdis[pdi_index as usize].len());
        }
        println!("  ASM runlist index: {asm_index}");
        if asm_index >= 0 {
            for (run, words) in executable.asm_instr_runlists[asm_index as usize]
                .iter()
                .enumerate()
            {
                println!(
                    "  ASM run {run}: {} u32 words ({} bytes)",
                    words.len(),
                    words.len() * 4
                );
            }
            if let Some(patches) = executable.patch_runlists.get(asm_index as usize) {
                for (run, words) in patches.iter().enumerate() {
                    println!(
                        "  Patch run {run}: {} words ({} triples)",
                        words.len(),
                        words.len() / 3
                    );
                }
            }
        }
        println!("  Reconfiguration runlist index: {reconf_index}");
        if reconf_index >= 0 {
            for (run, words) in executable.reconf_data_runlists[reconf_index as usize]
                .iter()
                .enumerate()
            {
                println!("  Reconfiguration run {run}: {} u32 words", words.len());
            }
        }
    }

    println!("Structural PDIR checks: PASS");
    println!("Semantic/firmware acceptance: NOT TESTED");
    Ok(())
}
