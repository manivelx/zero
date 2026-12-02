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
    elf.validate_aie2_executable()?;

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

    println!(
        "Program-header offset: {:#010x}",
        header.program_header_offset
    );
    println!(
        "Section-header offset: {:#010x}",
        header.section_header_offset
    );

    for (index, segment) in elf.program_headers().iter().enumerate() {
        println!(
            "segment[{index}] type={:#010x} offset={:#010x} vaddr={:#010x} paddr={:#010x} filesz={:#010x} memsz={:#010x} flags={:#x} align={:#x}",
            segment.segment_type, segment.offset, segment.virtual_address,
            segment.physical_address, segment.file_size, segment.memory_size,
            segment.flags, segment.alignment
        );
    }

    for (index, section) in elf.sections().iter().enumerate() {
        println!(
            "section[{index}] {:<24} type={:#010x} addr={:#010x} offset={:#010x} size={:#010x} flags={:#010x} link={} info={} align={:#x} entsize={:#x}",
            section.name, section.section_type, section.address, section.offset,
            section.size, section.flags, section.link, section.info,
            section.alignment, section.entry_size
        );
    }

    for (index, section) in elf.sections().iter().enumerate() {
        if section.section_type == 2 || section.section_type == 11 {
            let symbols = elf.symbols(index)?;
            println!(
                "symbol table section[{index}] {}: {} entries",
                section.name,
                symbols.len()
            );
            for (symbol_index, symbol) in symbols.iter().enumerate() {
                println!(
                    "  symbol[{symbol_index}] name={:?} value={:#010x} size={:#x} bind={} type={} other={:#x} shndx={:#06x}",
                    String::from_utf8_lossy(&symbol.name),
                    symbol.value,
                    symbol.size,
                    symbol.binding(),
                    symbol.symbol_type(),
                    symbol.other,
                    symbol.section_index
                );
            }
        }
    }

    println!("Structural ELF32/AIE2 checks: PASS");
    println!("Firmware-loader acceptance: NOT TESTED");
    Ok(())
}
