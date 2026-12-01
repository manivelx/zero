use std::{env, error::Error, fs};

use zero_aie_elf::Elf32File;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_default();
    let path = args.next().ok_or_else(|| {
        format!(
            "usage: {} <path-to-aie-elf>",
            std::path::Path::new(&program).display()
        )
    })?;
    if args.next().is_some() {
        return Err("expected exactly one ELF path".into());
    }

    let bytes = fs::read(&path)?;
    let elf = Elf32File::parse(&bytes)?;
    elf.validate_aie2()?;

    let header = elf.header();
    println!("ZERO AIE ELF32 inspection");
    println!("File size: {} bytes", bytes.len());
    println!("Object type: {}", header.object_type);
    println!("Machine: {:#06x}", header.machine);
    println!("AIE flags: {:#010x}", header.flags);
    println!("Entry field: {:#010x}", header.entry);
    println!("Program headers: {}", header.program_header_count);
    println!("Section headers: {}", header.section_header_count);
    println!("Section-name table: {}", header.section_name_table_index);

    for (index, section) in elf.sections().iter().enumerate() {
        println!(
            "section[{index}] {:<24} type={:#010x} offset={:#010x} size={:#010x} flags={:#010x}",
            section.name,
            section.section_type,
            section.offset,
            section.size,
            section.flags
        );
    }

    println!("Structural ELF32/AIE2 checks: PASS");
    println!("Firmware-loader acceptance: NOT TESTED");
    Ok(())
}
