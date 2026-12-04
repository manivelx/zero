#![forbid(unsafe_code)]

//! Dependency-free ELF32 parsing and bounded AIE2 executable serialization for ZERO's Phoenix research.
//! Parsing proves structural consistency only, not firmware-loader acceptance.

use std::{error::Error, fmt, ops::Range};

use zero_aie2_encode::{Aie2Instruction, RegisterOutOfRange};

pub const ELF32_HEADER_SIZE: usize = 52;
pub const ELF32_PROGRAM_HEADER_SIZE: usize = 32;
pub const ELF32_SECTION_HEADER_SIZE: usize = 40;
pub const ELF32_SYMBOL_SIZE: usize = 16;
pub const EM_AIE: u16 = 264;
pub const EF_AIE_AIE2: u32 = 0x2;
pub const EF_AIE_ARCH_MASK: u32 = 0x7;

const ET_EXEC: u16 = 2;
const PT_LOAD: u32 = 1;
const SHT_NULL: u32 = 0;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const SHT_DYNSYM: u32 = 11;
const SHN_LORESERVE: u16 = 0xff00;
const SHN_XINDEX: u16 = 0xffff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElfError {
    Truncated {
        field: &'static str,
        offset: usize,
        size: usize,
        file_size: usize,
    },
    Invalid(&'static str),
    UnsupportedClass(u8),
    UnsupportedEndian(u8),
    UnsupportedExtendedNumbering,
    UnexpectedMachine(u16),
    UnexpectedObjectType(u16),
    UnexpectedArchitecture(u32),
    InvalidLoadSegmentSize {
        index: usize,
        file_size: u32,
        memory_size: u32,
    },
    EmptyText,
    MisalignedLoadAddress(u32),
    SizeOverflow,
    AllocationFailed,
    InstructionEncoding(RegisterOutOfRange),
}

impl fmt::Display for ElfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                field,
                offset,
                size,
                file_size,
            } => write!(
                f,
                "truncated ELF {field}: {offset}+{size} exceeds {file_size}"
            ),
            Self::Invalid(field) => write!(f, "invalid ELF {field}"),
            Self::UnsupportedClass(v) => write!(f, "unsupported ELF class {v}; expected ELF32"),
            Self::UnsupportedEndian(v) => write!(
                f,
                "unsupported ELF data encoding {v}; expected little-endian"
            ),
            Self::UnsupportedExtendedNumbering => {
                write!(f, "ELF extended table numbering is not yet supported")
            }
            Self::UnexpectedMachine(v) => {
                write!(f, "unexpected ELF machine {v:#x}; expected EM_AIE 0x108")
            }
            Self::UnexpectedObjectType(v) => {
                write!(f, "unexpected ELF object type {v}; expected ET_EXEC")
            }
            Self::UnexpectedArchitecture(v) => write!(
                f,
                "unexpected AIE architecture flags {:#x}; expected AIE2 0x2",
                v & EF_AIE_ARCH_MASK
            ),
            Self::InvalidLoadSegmentSize {
                index,
                file_size,
                memory_size,
            } => write!(
                f,
                "PT_LOAD segment {index}: file size {file_size} exceeds memory size {memory_size}"
            ),
            Self::EmptyText => write!(f, "AIE2 executable text section must not be empty"),
            Self::MisalignedLoadAddress(value) => {
                write!(f, "AIE2 text load address {value:#x} is not 2-byte aligned")
            }
            Self::SizeOverflow => write!(f, "ELF32 output size or address range overflow"),
            Self::AllocationFailed => write!(f, "unable to reserve ELF32 output buffer"),
            Self::InstructionEncoding(error) => {
                write!(f, "AIE2 instruction encoding failed: {error}")
            },
        }
    }
}
impl Error for ElfError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elf32Header {
    pub object_type: u16,
    pub machine: u16,
    pub entry: u32,
    pub program_header_offset: u32,
    pub section_header_offset: u32,
    pub flags: u32,
    pub program_header_count: u16,
    pub section_header_count: u16,
    pub section_name_table_index: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramHeader {
    pub segment_type: u32,
    pub offset: u32,
    pub virtual_address: u32,
    pub physical_address: u32,
    pub file_size: u32,
    pub memory_size: u32,
    pub flags: u32,
    pub alignment: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionHeader {
    pub name: String,
    pub section_type: u32,
    pub flags: u32,
    pub address: u32,
    pub offset: u32,
    pub size: u32,
    pub link: u32,
    pub info: u32,
    pub alignment: u32,
    pub entry_size: u32,
}

/// Standard ELF32 symbol entry. The raw name bytes are retained because ELF
/// string tables are byte strings and are not required to contain UTF-8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elf32Symbol {
    pub name: Vec<u8>,
    pub name_offset: u32,
    pub value: u32,
    pub size: u32,
    pub info: u8,
    pub other: u8,
    pub section_index: u16,
}

impl Elf32Symbol {
    pub fn binding(&self) -> u8 {
        self.info >> 4
    }

    pub fn symbol_type(&self) -> u8 {
        self.info & 0x0f
    }
}

#[derive(Debug)]
pub struct Elf32File<'a> {
    bytes: &'a [u8],
    header: Elf32Header,
    program_headers: Vec<ProgramHeader>,
    sections: Vec<SectionHeader>,
}

impl<'a> Elf32File<'a> {
    /// Parse a standard-numbered ELF32 little-endian object.
    /// Extended numbering is explicitly rejected rather than guessed.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ElfError> {
        require(bytes, 0, ELF32_HEADER_SIZE, "header")?;
        if &bytes[..4] != b"\x7fELF" {
            return Err(ElfError::Invalid("magic"));
        }
        if bytes[4] != 1 {
            return Err(ElfError::UnsupportedClass(bytes[4]));
        }
        if bytes[5] != 1 {
            return Err(ElfError::UnsupportedEndian(bytes[5]));
        }
        if bytes[6] != 1 || u32_at(bytes, 20)? != 1 {
            return Err(ElfError::Invalid("version"));
        }
        if u16_at(bytes, 40)? as usize != ELF32_HEADER_SIZE {
            return Err(ElfError::Invalid("e_ehsize"));
        }

        let phoff = u32_at(bytes, 28)?;
        let shoff = u32_at(bytes, 32)?;
        let phentsize = u16_at(bytes, 42)?;
        let phnum = u16_at(bytes, 44)?;
        let shentsize = u16_at(bytes, 46)?;
        let shnum = u16_at(bytes, 48)?;
        let shstrndx = u16_at(bytes, 50)?;
        if phnum == 0xffff || shstrndx == 0xffff || (shnum == 0 && shoff != 0) {
            return Err(ElfError::UnsupportedExtendedNumbering);
        }
        if shnum != 0 && shentsize as usize != ELF32_SECTION_HEADER_SIZE {
            return Err(ElfError::Invalid("e_shentsize"));
        }
        if phnum != 0 && phentsize as usize != ELF32_PROGRAM_HEADER_SIZE {
            return Err(ElfError::Invalid("e_phentsize"));
        }
        if (shnum == 0 && shoff != 0) || (shnum != 0 && shoff == 0) {
            return Err(ElfError::Invalid("section-header table offset"));
        }
        if (phnum == 0 && phoff != 0) || (phnum != 0 && phoff == 0) {
            return Err(ElfError::Invalid("program-header table offset"));
        }

        let sections = parse_sections(bytes, shoff, shnum, shentsize, shstrndx)?;
        let program_headers = parse_programs(bytes, phoff, phnum, phentsize)?;
        Ok(Self {
            bytes,
            header: Elf32Header {
                object_type: u16_at(bytes, 16)?,
                machine: u16_at(bytes, 18)?,
                entry: u32_at(bytes, 24)?,
                program_header_offset: phoff,
                section_header_offset: shoff,
                flags: u32_at(bytes, 36)?,
                program_header_count: phnum,
                section_header_count: shnum,
                section_name_table_index: shstrndx,
            },
            program_headers,
            sections,
        })
    }

    pub fn header(&self) -> &Elf32Header {
        &self.header
    }
    pub fn sections(&self) -> &[SectionHeader] {
        &self.sections
    }
    pub fn program_headers(&self) -> &[ProgramHeader] {
        &self.program_headers
    }

    /// Rejects non-AIE objects and AIE1/AIE2P/AIE2PS architecture flags.
    pub fn validate_aie2(&self) -> Result<(), ElfError> {
        if self.header.machine != EM_AIE {
            return Err(ElfError::UnexpectedMachine(self.header.machine));
        }
        if self.header.flags & EF_AIE_ARCH_MASK != EF_AIE_AIE2 {
            return Err(ElfError::UnexpectedArchitecture(self.header.flags));
        }
        Ok(())
    }

    /// Require a Phoenix per-core executable after checking AIE2 identity.
    pub fn validate_aie2_executable(&self) -> Result<(), ElfError> {
        self.validate_aie2()?;
        if self.header.object_type != ET_EXEC {
            return Err(ElfError::UnexpectedObjectType(self.header.object_type));
        }
        Ok(())
    }

    pub fn find_section(&self, name: &str) -> Option<usize> {
        self.sections
            .iter()
            .position(|section| section.name == name)
    }

    pub fn section_data(&self, index: usize) -> Result<&'a [u8], ElfError> {
        let section = self
            .sections
            .get(index)
            .ok_or(ElfError::Invalid("section index"))?;
        if section.section_type == SHT_NOBITS {
            return Err(ElfError::Invalid("SHT_NOBITS has no file payload"));
        }
        let range = checked_range(
            self.bytes.len(),
            section.offset,
            section.size,
            "section payload",
        )?;
        Ok(&self.bytes[range])
    }

    /// Decode a standard ELF32 symbol table without applying relocations or
    /// assigning loader semantics. Unknown symbol bindings/types are retained.
    pub fn symbols(&self, index: usize) -> Result<Vec<Elf32Symbol>, ElfError> {
        let section = self
            .sections
            .get(index)
            .ok_or(ElfError::Invalid("symbol table section index"))?;
        if section.section_type != SHT_SYMTAB && section.section_type != SHT_DYNSYM {
            return Err(ElfError::Invalid("section is not a symbol table"));
        }
        if section.entry_size as usize != ELF32_SYMBOL_SIZE {
            return Err(ElfError::Invalid("ELF32 symbol entry size"));
        }
        if section.size % section.entry_size != 0 {
            return Err(ElfError::Invalid("symbol table size divisibility"));
        }
        let count = (section.size / section.entry_size) as usize;
        if count == 0 {
            return Err(ElfError::Invalid("empty symbol table"));
        }
        if section.info as usize > count {
            return Err(ElfError::Invalid("symbol table sh_info"));
        }

        let strings_index = section.link as usize;
        let strings_section = self
            .sections
            .get(strings_index)
            .ok_or(ElfError::Invalid("symbol table string-table index"))?;
        if strings_section.section_type != SHT_STRTAB {
            return Err(ElfError::Invalid("symbol table string-table type"));
        }
        let strings = self.section_data(strings_index)?;
        if strings.first() != Some(&0) {
            return Err(ElfError::Invalid("symbol string table leading NUL"));
        }
        if strings.last() != Some(&0) {
            return Err(ElfError::Invalid("symbol string table trailing NUL"));
        }
        let table = self.section_data(index)?;
        let mut symbols = Vec::with_capacity(count);
        for (symbol_index, entry) in table.chunks_exact(ELF32_SYMBOL_SIZE).enumerate() {
            let name_offset = u32_at(entry, 0)?;
            let value = u32_at(entry, 4)?;
            let size = u32_at(entry, 8)?;
            let info = entry[12];
            let other = entry[13];
            let section_index = u16_at(entry, 14)?;

            if symbol_index == 0
                && (name_offset != 0
                    || value != 0
                    || size != 0
                    || info != 0
                    || other != 0
                    || section_index != 0)
            {
                return Err(ElfError::Invalid("null symbol entry"));
            }
            if section_index == SHN_XINDEX {
                return Err(ElfError::Invalid(
                    "SHN_XINDEX requires extended symbol indices",
                ));
            }
            if section_index > 0
                && section_index < SHN_LORESERVE
                && section_index as usize >= self.sections.len()
            {
                return Err(ElfError::Invalid("symbol section index"));
            }
            let binding = info >> 4;
            if (symbol_index < section.info as usize && binding != 0)
                || (symbol_index >= section.info as usize && binding == 0)
            {
                return Err(ElfError::Invalid("symbol local/global ordering"));
            }
            let name = read_c_string_bytes(strings, name_offset)?;
            symbols.push(Elf32Symbol {
                name,
                name_offset,
                value,
                size,
                info,
                other,
                section_index,
            });
        }
        Ok(symbols)
    }
}

/// Inputs for the bounded one-segment AIE2 ELF32 executable writer.
///
/// `entry_field` is serialized as the raw ELF e_entry value. ZERO does not
/// infer tile start semantics from this field; the observed Phoenix fixture
/// uses e_entry=0 and loader interpretation remains an independent question.
#[derive(Debug, Clone, Copy)]
pub struct Aie2Elf32ExecInput<'a> {
    pub load_address: u32,
    pub entry_field: u32,
    pub text: &'a [u8],
}

/// Build a structurally valid ELF32 little-endian AIE2 ET_EXEC containing one
/// PT_LOAD segment and a .text/.shstrtab section table.
///
/// This is a bounded serialization primitive, not a Phoenix loader contract:
/// no symbols, relocations, BSS, tile metadata or firmware-specific sections
/// are emitted, and successful parsing does not prove loader acceptance.
pub fn encode_aie2_elf32_exec(input: Aie2Elf32ExecInput<'_>) -> Result<Vec<u8>, ElfError> {
    if input.text.is_empty() {
        return Err(ElfError::EmptyText);
    }
    if input.load_address & 1 != 0 {
        return Err(ElfError::MisalignedLoadAddress(input.load_address));
    }
    let text_size = u32::try_from(input.text.len()).map_err(|_| ElfError::SizeOverflow)?;
    input
        .load_address
        .checked_add(text_size)
        .ok_or(ElfError::SizeOverflow)?;

    const PROGRAM_OFFSET: usize = ELF32_HEADER_SIZE;
    const TEXT_OFFSET: usize = ELF32_HEADER_SIZE + ELF32_PROGRAM_HEADER_SIZE;
    const SECTION_NAMES: &[u8] = b"\0.text\0.shstrtab\0";
    const SECTION_NAMES_TEXT_OFFSET: u32 = 1;
    const SECTION_NAMES_STRTAB_OFFSET: u32 = 7;

    let names_offset = TEXT_OFFSET
        .checked_add(input.text.len())
        .ok_or(ElfError::SizeOverflow)?;
    let names_end = names_offset
        .checked_add(SECTION_NAMES.len())
        .ok_or(ElfError::SizeOverflow)?;
    let section_offset = align_up(names_end, 4).ok_or(ElfError::SizeOverflow)?;
    let output_size = section_offset
        .checked_add(3 * ELF32_SECTION_HEADER_SIZE)
        .ok_or(ElfError::SizeOverflow)?;

    let program_offset_u32 = u32::try_from(PROGRAM_OFFSET).map_err(|_| ElfError::SizeOverflow)?;
    let text_offset_u32 = u32::try_from(TEXT_OFFSET).map_err(|_| ElfError::SizeOverflow)?;
    let names_offset_u32 = u32::try_from(names_offset).map_err(|_| ElfError::SizeOverflow)?;
    let section_offset_u32 = u32::try_from(section_offset).map_err(|_| ElfError::SizeOverflow)?;
    let names_size_u32 = u32::try_from(SECTION_NAMES.len()).map_err(|_| ElfError::SizeOverflow)?;
    if text_offset_u32.checked_add(text_size).is_none() || u32::try_from(output_size).is_err() {
        return Err(ElfError::SizeOverflow);
    }

    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(output_size)
        .map_err(|_| ElfError::AllocationFailed)?;
    bytes.resize(output_size, 0);

    // ELF identification and ELF32 little-endian ET_EXEC header.
    bytes[0..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 1; // ELFCLASS32
    bytes[5] = 1; // ELFDATA2LSB
    bytes[6] = 1; // EV_CURRENT
    put16(&mut bytes, 16, ET_EXEC);
    put16(&mut bytes, 18, EM_AIE);
    put32(&mut bytes, 20, 1);
    put32(&mut bytes, 24, input.entry_field);
    put32(&mut bytes, 28, program_offset_u32);
    put32(&mut bytes, 32, section_offset_u32);
    put32(&mut bytes, 36, EF_AIE_AIE2);
    put16(&mut bytes, 40, ELF32_HEADER_SIZE as u16);
    put16(&mut bytes, 42, ELF32_PROGRAM_HEADER_SIZE as u16);
    put16(&mut bytes, 44, 1);
    put16(&mut bytes, 46, ELF32_SECTION_HEADER_SIZE as u16);
    put16(&mut bytes, 48, 3);
    put16(&mut bytes, 50, 2);

    // One executable/readable PT_LOAD segment containing the exact .text bytes.
    put32(&mut bytes, PROGRAM_OFFSET, PT_LOAD);
    put32(&mut bytes, PROGRAM_OFFSET + 4, text_offset_u32);
    put32(&mut bytes, PROGRAM_OFFSET + 8, input.load_address);
    put32(&mut bytes, PROGRAM_OFFSET + 12, input.load_address);
    put32(&mut bytes, PROGRAM_OFFSET + 16, text_size);
    put32(&mut bytes, PROGRAM_OFFSET + 20, text_size);
    put32(&mut bytes, PROGRAM_OFFSET + 24, 0x5); // PF_R | PF_X
    put32(&mut bytes, PROGRAM_OFFSET + 28, 2);

    bytes[TEXT_OFFSET..TEXT_OFFSET + input.text.len()].copy_from_slice(input.text);
    bytes[names_offset..names_end].copy_from_slice(SECTION_NAMES);

    // Section 0 is the required null section (already zero-filled).
    let text_section = section_offset + ELF32_SECTION_HEADER_SIZE;
    put32(&mut bytes, text_section, SECTION_NAMES_TEXT_OFFSET);
    put32(&mut bytes, text_section + 4, 1); // SHT_PROGBITS
    put32(&mut bytes, text_section + 8, 0x6); // SHF_ALLOC | SHF_EXECINSTR
    put32(&mut bytes, text_section + 12, input.load_address);
    put32(&mut bytes, text_section + 16, text_offset_u32);
    put32(&mut bytes, text_section + 20, text_size);
    put32(&mut bytes, text_section + 32, 2);

    let names_section = section_offset + 2 * ELF32_SECTION_HEADER_SIZE;
    put32(&mut bytes, names_section, SECTION_NAMES_STRTAB_OFFSET);
    put32(&mut bytes, names_section + 4, SHT_STRTAB);
    put32(&mut bytes, names_section + 16, names_offset_u32);
    put32(&mut bytes, names_section + 20, names_size_u32);
    put32(&mut bytes, names_section + 32, 1);

    Ok(bytes)
}

/// Build the bounded ELF32 executable directly from ZERO's typed AIE2
/// single-slot instruction subset. Every instruction currently contributes
/// exactly one standalone 32-bit packet; VLIW bundles and scheduling are not
/// performed by this helper.
pub fn encode_aie2_elf32_exec_from_instructions(
    load_address: u32,
    entry_field: u32,
    instructions: &[Aie2Instruction],
) -> Result<Vec<u8>, ElfError> {
    if instructions.is_empty() {
        return Err(ElfError::EmptyText);
    }
    let text_size = instructions
        .len()
        .checked_mul(4)
        .ok_or(ElfError::SizeOverflow)?;
    u32::try_from(text_size).map_err(|_| ElfError::SizeOverflow)?;

    let mut text = Vec::new();
    text.try_reserve_exact(text_size)
        .map_err(|_| ElfError::AllocationFailed)?;
    for instruction in instructions {
        let encoded = instruction
            .encode_standalone()
            .map_err(ElfError::InstructionEncoding)?;
        text.extend_from_slice(&encoded);
    }

    encode_aie2_elf32_exec(Aie2Elf32ExecInput {
        load_address,
        entry_field,
        text: &text,
    })
}

fn align_up(value: usize, alignment: usize) -> Option<usize> {
    value
        .checked_add(alignment.checked_sub(1)?)
        .map(|adjusted| adjusted & !(alignment - 1))
}

fn put16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn parse_sections(
    bytes: &[u8],
    offset: u32,
    count: u16,
    entry_size: u16,
    names_index: u16,
) -> Result<Vec<SectionHeader>, ElfError> {
    if count == 0 {
        if names_index != 0 {
            return Err(ElfError::Invalid("e_shstrndx without sections"));
        }
        return Ok(Vec::new());
    }
    let table_size = u32::from(count)
        .checked_mul(u32::from(entry_size))
        .ok_or(ElfError::Invalid("section table size overflow"))?;
    let table = checked_range(bytes.len(), offset, table_size, "section table")?;
    if names_index != 0 && names_index >= count {
        return Err(ElfError::Invalid("e_shstrndx"));
    }

    let mut sections = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let base = table.start + index * ELF32_SECTION_HEADER_SIZE;
        let section_type = u32_at(bytes, base + 4)?;
        let section_offset = u32_at(bytes, base + 16)?;
        let size = u32_at(bytes, base + 20)?;
        let link = u32_at(bytes, base + 24)?;
        let alignment = u32_at(bytes, base + 32)?;
        if alignment != 0 && !alignment.is_power_of_two() {
            return Err(ElfError::Invalid("section alignment"));
        }
        if section_type != SHT_NULL && section_type != SHT_NOBITS {
            checked_range(bytes.len(), section_offset, size, "section payload")?;
        }
        sections.push(SectionHeader {
            name: String::new(),
            section_type,
            flags: u32_at(bytes, base + 8)?,
            address: u32_at(bytes, base + 12)?,
            offset: section_offset,
            size,
            link,
            info: u32_at(bytes, base + 28)?,
            alignment,
            entry_size: u32_at(bytes, base + 36)?,
        });
    }

    validate_known_section_links(&sections)?;

    if names_index != 0 {
        let strings_section = &sections[names_index as usize];
        if strings_section.section_type != SHT_STRTAB {
            return Err(ElfError::Invalid("section-name table type"));
        }
        let range = checked_range(
            bytes.len(),
            strings_section.offset,
            strings_section.size,
            "section-name table",
        )?;
        let strings = &bytes[range];
        if strings.first() != Some(&0) {
            return Err(ElfError::Invalid("section-name table leading NUL"));
        }
        for (index, section) in sections.iter_mut().enumerate() {
            let name_offset = u32_at(bytes, table.start + index * ELF32_SECTION_HEADER_SIZE)?;
            section.name = read_c_string(strings, name_offset)?;
        }
    }
    Ok(sections)
}

fn validate_known_section_links(sections: &[SectionHeader]) -> Result<(), ElfError> {
    for section in sections {
        let link = section.link as usize;
        match section.section_type {
            SHT_SYMTAB | SHT_DYNSYM => {
                let target = sections
                    .get(link)
                    .ok_or(ElfError::Invalid("symbol table sh_link"))?;
                if target.section_type != SHT_STRTAB {
                    return Err(ElfError::Invalid("symbol table sh_link target"));
                }
            }
            SHT_REL | SHT_RELA => {
                let target = sections
                    .get(link)
                    .ok_or(ElfError::Invalid("relocation sh_link"))?;
                if target.section_type != SHT_SYMTAB && target.section_type != SHT_DYNSYM {
                    return Err(ElfError::Invalid("relocation sh_link target"));
                }
                if section.info as usize >= sections.len() {
                    return Err(ElfError::Invalid("relocation sh_info"));
                }
            }
            // Unknown/vendor section types are preserved without interpreting sh_link.
            _ => {}
        }
    }
    Ok(())
}
fn parse_programs(
    bytes: &[u8],
    offset: u32,
    count: u16,
    entry_size: u16,
) -> Result<Vec<ProgramHeader>, ElfError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let table_size = u32::from(count)
        .checked_mul(u32::from(entry_size))
        .ok_or(ElfError::Invalid("program table size overflow"))?;
    let table = checked_range(bytes.len(), offset, table_size, "program table")?;
    let mut result = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let base = table.start + index * ELF32_PROGRAM_HEADER_SIZE;
        let header = ProgramHeader {
            segment_type: u32_at(bytes, base)?,
            offset: u32_at(bytes, base + 4)?,
            virtual_address: u32_at(bytes, base + 8)?,
            physical_address: u32_at(bytes, base + 12)?,
            file_size: u32_at(bytes, base + 16)?,
            memory_size: u32_at(bytes, base + 20)?,
            flags: u32_at(bytes, base + 24)?,
            alignment: u32_at(bytes, base + 28)?,
        };
        checked_range(
            bytes.len(),
            header.offset,
            header.file_size,
            "segment payload",
        )?;
        if header.alignment > 1 && !header.alignment.is_power_of_two() {
            return Err(ElfError::Invalid("segment alignment"));
        }
        if header.segment_type == PT_LOAD {
            if header.file_size > header.memory_size {
                return Err(ElfError::InvalidLoadSegmentSize {
                    index,
                    file_size: header.file_size,
                    memory_size: header.memory_size,
                });
            }
            if header.alignment > 1
                && header.offset % header.alignment != header.virtual_address % header.alignment
            {
                return Err(ElfError::Invalid("PT_LOAD alignment congruence"));
            }
        }
        result.push(header);
    }
    Ok(result)
}

fn read_c_string_bytes(table: &[u8], offset: u32) -> Result<Vec<u8>, ElfError> {
    let start = usize::try_from(offset).map_err(|_| ElfError::Invalid("string offset overflow"))?;
    if start >= table.len() {
        return Err(ElfError::Invalid("string offset"));
    }
    let tail = &table[start..];
    let end = tail
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(ElfError::Invalid("unterminated string"))?;
    Ok(tail[..end].to_vec())
}

fn read_c_string(table: &[u8], offset: u32) -> Result<String, ElfError> {
    String::from_utf8(read_c_string_bytes(table, offset)?)
        .map_err(|_| ElfError::Invalid("non-UTF8 section name"))
}

fn checked_range(
    file_size: usize,
    offset: u32,
    size: u32,
    field: &'static str,
) -> Result<Range<usize>, ElfError> {
    let start = usize::try_from(offset).map_err(|_| ElfError::Invalid(field))?;
    let length = usize::try_from(size).map_err(|_| ElfError::Invalid(field))?;
    let end = start.checked_add(length).ok_or(ElfError::Invalid(field))?;
    if end > file_size {
        return Err(ElfError::Truncated {
            field,
            offset: start,
            size: length,
            file_size,
        });
    }
    Ok(start..end)
}

fn require(bytes: &[u8], offset: usize, size: usize, field: &'static str) -> Result<(), ElfError> {
    let end = offset.checked_add(size).ok_or(ElfError::Invalid(field))?;
    if end > bytes.len() {
        return Err(ElfError::Truncated {
            field,
            offset,
            size,
            file_size: bytes.len(),
        });
    }
    Ok(())
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, ElfError> {
    require(bytes, offset, 2, "u16 field")?;
    Ok(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, ElfError> {
    require(bytes, offset, 4, "u32 field")?;
    Ok(u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn fixture() -> Vec<u8> {
        let names = b"\0.text\0.shstrtab\0";
        let text_offset = ELF32_HEADER_SIZE;
        let names_offset = text_offset + 4;
        let shoff = (names_offset + names.len() + 3) & !3;
        let mut bytes = vec![0u8; shoff + 3 * ELF32_SECTION_HEADER_SIZE];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 1;
        bytes[5] = 1;
        bytes[6] = 1;
        put16(&mut bytes, 16, 1);
        put16(&mut bytes, 18, EM_AIE);
        put32(&mut bytes, 20, 1);
        put32(&mut bytes, 32, shoff as u32);
        put32(&mut bytes, 36, EF_AIE_AIE2);
        put16(&mut bytes, 40, ELF32_HEADER_SIZE as u16);
        put16(&mut bytes, 46, ELF32_SECTION_HEADER_SIZE as u16);
        put16(&mut bytes, 48, 3);
        put16(&mut bytes, 50, 2);
        bytes[text_offset..text_offset + 4].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
        bytes[names_offset..names_offset + names.len()].copy_from_slice(names);

        let text = shoff + ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, text, 1);
        put32(&mut bytes, text + 4, 1);
        put32(&mut bytes, text + 8, 6);
        put32(&mut bytes, text + 16, text_offset as u32);
        put32(&mut bytes, text + 20, 4);
        put32(&mut bytes, text + 32, 4);

        let strtab = shoff + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, strtab, 7);
        put32(&mut bytes, strtab + 4, SHT_STRTAB);
        put32(&mut bytes, strtab + 16, names_offset as u32);
        put32(&mut bytes, strtab + 20, names.len() as u32);
        put32(&mut bytes, strtab + 32, 1);
        bytes
    }

    fn symbol_fixture() -> Vec<u8> {
        let names = b"\0.text\0.symtab\0.strtab\0.shstrtab\0";
        let symbol_strings = b"\0entry\0";
        let text_offset = ELF32_HEADER_SIZE;
        let symtab_offset = text_offset + 4;
        let strtab_offset = symtab_offset + 2 * ELF32_SYMBOL_SIZE;
        let names_offset = strtab_offset + symbol_strings.len();
        let shoff = (names_offset + names.len() + 3) & !3;
        let mut bytes = vec![0u8; shoff + 5 * ELF32_SECTION_HEADER_SIZE];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 1;
        bytes[5] = 1;
        bytes[6] = 1;
        put16(&mut bytes, 16, 2);
        put16(&mut bytes, 18, EM_AIE);
        put32(&mut bytes, 20, 1);
        put32(&mut bytes, 32, shoff as u32);
        put32(&mut bytes, 36, EF_AIE_AIE2);
        put16(&mut bytes, 40, ELF32_HEADER_SIZE as u16);
        put16(&mut bytes, 46, ELF32_SECTION_HEADER_SIZE as u16);
        put16(&mut bytes, 48, 5);
        put16(&mut bytes, 50, 4);
        bytes[text_offset..text_offset + 4].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
        bytes[strtab_offset..strtab_offset + symbol_strings.len()].copy_from_slice(symbol_strings);
        bytes[names_offset..names_offset + names.len()].copy_from_slice(names);

        let symbol = symtab_offset + ELF32_SYMBOL_SIZE;
        put32(&mut bytes, symbol, 1); // "entry"
        put32(&mut bytes, symbol + 4, 0x100);
        put32(&mut bytes, symbol + 8, 4);
        bytes[symbol + 12] = 0x12; // STB_GLOBAL | STT_FUNC
        put16(&mut bytes, symbol + 14, 1); // .text

        let table = shoff;
        let text = table + ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, text, 1);
        put32(&mut bytes, text + 4, 1);
        put32(&mut bytes, text + 8, 6);
        put32(&mut bytes, text + 16, text_offset as u32);
        put32(&mut bytes, text + 20, 4);
        put32(&mut bytes, text + 32, 4);

        let sym = table + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, sym, 7);
        put32(&mut bytes, sym + 4, SHT_SYMTAB);
        put32(&mut bytes, sym + 16, symtab_offset as u32);
        put32(&mut bytes, sym + 20, (2 * ELF32_SYMBOL_SIZE) as u32);
        put32(&mut bytes, sym + 24, 3);
        put32(&mut bytes, sym + 28, 1);
        put32(&mut bytes, sym + 32, 4);
        put32(&mut bytes, sym + 36, ELF32_SYMBOL_SIZE as u32);

        let strtab = table + 3 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, strtab, 15);
        put32(&mut bytes, strtab + 4, SHT_STRTAB);
        put32(&mut bytes, strtab + 16, strtab_offset as u32);
        put32(&mut bytes, strtab + 20, symbol_strings.len() as u32);
        put32(&mut bytes, strtab + 32, 1);

        let shstrtab = table + 4 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, shstrtab, 23);
        put32(&mut bytes, shstrtab + 4, SHT_STRTAB);
        put32(&mut bytes, shstrtab + 16, names_offset as u32);
        put32(&mut bytes, shstrtab + 20, names.len() as u32);
        put32(&mut bytes, shstrtab + 32, 1);
        bytes
    }

    #[test]
    fn writes_and_reparses_minimal_aie2_elf32_executable() {
        let text = [0x99, 0x20, 0xca, 0x10, 0xd9, 0x0d, 0x80, 0x02];
        let bytes = encode_aie2_elf32_exec(Aie2Elf32ExecInput {
            load_address: 0x1000,
            entry_field: 0,
            text: &text,
        })
        .unwrap();
        let elf = Elf32File::parse(&bytes).unwrap();
        elf.validate_aie2_executable().unwrap();
        assert_eq!(elf.header().entry, 0);
        let text_index = elf.find_section(".text").unwrap();
        assert_eq!(elf.section_data(text_index).unwrap(), &text);
        assert_eq!(elf.sections()[text_index].address, 0x1000);
        assert_eq!(elf.program_headers().len(), 1);
        assert_eq!(elf.program_headers()[0].segment_type, PT_LOAD);
        assert_eq!(elf.program_headers()[0].virtual_address, 0x1000);
        assert_eq!(elf.program_headers()[0].file_size, text.len() as u32);
    }

    #[test]
    fn builds_aie2_elf32_directly_from_typed_instructions() {
        let instructions = [
            Aie2Instruction::Add {
                dst: 5,
                src0: 3,
                src1: 2,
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
        let bytes = encode_aie2_elf32_exec_from_instructions(0x2000, 0, &instructions).unwrap();
        let elf = Elf32File::parse(&bytes).unwrap();
        elf.validate_aie2_executable().unwrap();
        let text_index = elf.find_section(".text").unwrap();
        assert_eq!(
            elf.section_data(text_index).unwrap(),
            &[
                0x99, 0x20, 0xca, 0x10, 0xd9, 0x0d, 0x80, 0x02, 0x19, 0xd8, 0x80, 0x3a, 0xd9,
                0x8c, 0x10, 0x0a,
            ]
        );
    }

    #[test]
    fn instruction_to_elf_builder_rejects_empty_or_invalid_instruction_streams() {
        assert_eq!(
            encode_aie2_elf32_exec_from_instructions(0x2000, 0, &[]),
            Err(ElfError::EmptyText)
        );
        assert!(matches!(
            encode_aie2_elf32_exec_from_instructions(
                0x2000,
                0,
                &[Aie2Instruction::Add {
                    dst: 32,
                    src0: 3,
                    src1: 2,
                }]
            ),
            Err(ElfError::InstructionEncoding(_))
        ));
    }

    #[test]
    fn rejects_empty_text_misaligned_load_and_address_overflow() {
        assert_eq!(
            encode_aie2_elf32_exec(Aie2Elf32ExecInput {
                load_address: 0x1000,
                entry_field: 0,
                text: &[],
            }),
            Err(ElfError::EmptyText)
        );
        assert_eq!(
            encode_aie2_elf32_exec(Aie2Elf32ExecInput {
                load_address: 0x1001,
                entry_field: 0,
                text: &[0, 0],
            }),
            Err(ElfError::MisalignedLoadAddress(0x1001))
        );
        assert_eq!(
            encode_aie2_elf32_exec(Aie2Elf32ExecInput {
                load_address: u32::MAX - 1,
                entry_field: 0,
                text: &[0, 0, 0, 0],
            }),
            Err(ElfError::SizeOverflow)
        );
    }

    #[test]
    fn parses_aie2_elf32_and_reads_text() {
        let bytes = fixture();
        let elf = Elf32File::parse(&bytes).unwrap();
        elf.validate_aie2().unwrap();
        let index = elf.find_section(".text").unwrap();
        assert_eq!(elf.section_data(index).unwrap(), &[0x11, 0x22, 0x33, 0x44]);
    }

    #[test]
    fn rejects_aie2p() {
        let mut bytes = fixture();
        put32(&mut bytes, 36, 0x3);
        let elf = Elf32File::parse(&bytes).unwrap();
        assert!(matches!(
            elf.validate_aie2(),
            Err(ElfError::UnexpectedArchitecture(_))
        ));
    }

    #[test]
    fn rejects_wrong_machine_and_endian() {
        let mut wrong_machine = fixture();
        put16(&mut wrong_machine, 18, 0x3e);
        assert!(matches!(
            Elf32File::parse(&wrong_machine).unwrap().validate_aie2(),
            Err(ElfError::UnexpectedMachine(_))
        ));

        let mut big_endian = fixture();
        big_endian[5] = 2;
        assert!(matches!(
            Elf32File::parse(&big_endian),
            Err(ElfError::UnsupportedEndian(2))
        ));
    }

    #[test]
    fn rejects_out_of_bounds_section_data() {
        let mut bytes = fixture();
        let shoff = u32_at(&bytes, 32).unwrap() as usize;
        let text = shoff + ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, text + 16, u32::MAX - 1);
        put32(&mut bytes, text + 20, 32);
        assert!(matches!(
            Elf32File::parse(&bytes),
            Err(ElfError::Truncated { .. })
        ));
    }

    #[test]
    fn executable_validation_checks_object_type_separately() {
        let mut bytes = fixture();
        put16(&mut bytes, 16, 1); // ET_REL remains structurally parseable.
        let elf = Elf32File::parse(&bytes).unwrap();
        elf.validate_aie2().unwrap();
        assert!(matches!(
            elf.validate_aie2_executable(),
            Err(ElfError::UnexpectedObjectType(1))
        ));
    }

    #[test]
    fn preserves_unknown_section_link_values() {
        let mut bytes = fixture();
        let shoff = u32_at(&bytes, 32).unwrap() as usize;
        let text = shoff + ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, text + 4, 0x7000_0001);
        put32(&mut bytes, text + 24, u32::MAX);
        let elf = Elf32File::parse(&bytes).unwrap();
        assert_eq!(elf.sections()[1].section_type, 0x7000_0001);
        assert_eq!(elf.sections()[1].link, u32::MAX);
    }

    #[test]
    fn rejects_known_symbol_table_link_to_non_string_table() {
        let mut bytes = fixture();
        let shoff = u32_at(&bytes, 32).unwrap() as usize;
        let text = shoff + ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, text + 4, SHT_SYMTAB);
        put32(&mut bytes, text + 24, 1);
        assert!(matches!(
            Elf32File::parse(&bytes),
            Err(ElfError::Invalid("symbol table sh_link target"))
        ));
    }
    #[test]
    fn decodes_standard_elf32_symbols() {
        let bytes = symbol_fixture();
        let elf = Elf32File::parse(&bytes).unwrap();
        let symbols = elf.symbols(2).unwrap();
        assert_eq!(symbols.len(), 2);
        assert!(symbols[0].name.is_empty());
        assert_eq!(symbols[1].name, b"entry");
        assert_eq!(symbols[1].value, 0x100);
        assert_eq!(symbols[1].size, 4);
        assert_eq!(symbols[1].binding(), 1);
        assert_eq!(symbols[1].symbol_type(), 2);
        assert_eq!(symbols[1].section_index, 1);
    }

    #[test]
    fn rejects_invalid_symbol_entry_size_and_name_offset() {
        let mut bad_size = symbol_fixture();
        let shoff = u32_at(&bad_size, 32).unwrap() as usize;
        let sym = shoff + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bad_size, sym + 36, 8);
        let elf = Elf32File::parse(&bad_size).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("ELF32 symbol entry size"))
        ));

        let mut bad_name = symbol_fixture();
        let shoff = u32_at(&bad_name, 32).unwrap() as usize;
        let symtab =
            u32_at(&bad_name, shoff + 2 * ELF32_SECTION_HEADER_SIZE + 16).unwrap() as usize;
        put32(&mut bad_name, symtab + ELF32_SYMBOL_SIZE, u32::MAX);
        let elf = Elf32File::parse(&bad_name).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("string offset"))
        ));
    }

    #[test]
    fn rejects_invalid_symbol_section_indices_and_extended_indices() {
        let mut bad_index = symbol_fixture();
        let shoff = u32_at(&bad_index, 32).unwrap() as usize;
        let symtab =
            u32_at(&bad_index, shoff + 2 * ELF32_SECTION_HEADER_SIZE + 16).unwrap() as usize;
        put16(&mut bad_index, symtab + ELF32_SYMBOL_SIZE + 14, 9);
        let elf = Elf32File::parse(&bad_index).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("symbol section index"))
        ));

        let mut extended = symbol_fixture();
        let shoff = u32_at(&extended, 32).unwrap() as usize;
        let symtab =
            u32_at(&extended, shoff + 2 * ELF32_SECTION_HEADER_SIZE + 16).unwrap() as usize;
        put16(&mut extended, symtab + ELF32_SYMBOL_SIZE + 14, SHN_XINDEX);
        let elf = Elf32File::parse(&extended).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid(
                "SHN_XINDEX requires extended symbol indices"
            ))
        ));
    }

    #[test]
    fn rejects_symbol_table_size_and_sh_info_errors() {
        let mut bad_size = symbol_fixture();
        let shoff = u32_at(&bad_size, 32).unwrap() as usize;
        let sym = shoff + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bad_size, sym + 20, 31);
        let elf = Elf32File::parse(&bad_size).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("symbol table size divisibility"))
        ));

        let mut bad_info = symbol_fixture();
        let shoff = u32_at(&bad_info, 32).unwrap() as usize;
        let sym = shoff + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bad_info, sym + 28, 3);
        let elf = Elf32File::parse(&bad_info).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("symbol table sh_info"))
        ));
    }

    #[test]
    fn rejects_unterminated_symbol_string_table() {
        let mut bytes = symbol_fixture();
        let shoff = u32_at(&bytes, 32).unwrap() as usize;
        let strtab_offset =
            u32_at(&bytes, shoff + 3 * ELF32_SECTION_HEADER_SIZE + 16).unwrap() as usize;
        let strtab_size =
            u32_at(&bytes, shoff + 3 * ELF32_SECTION_HEADER_SIZE + 20).unwrap() as usize;
        bytes[strtab_offset + strtab_size - 1] = b'x';
        let elf = Elf32File::parse(&bytes).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("symbol string table trailing NUL"))
        ));
    }

    #[test]
    fn rejects_symbol_local_global_boundary_errors() {
        let mut bytes = symbol_fixture();
        let shoff = u32_at(&bytes, 32).unwrap() as usize;
        let sym = shoff + 2 * ELF32_SECTION_HEADER_SIZE;
        put32(&mut bytes, sym + 28, 2); // Both entries claimed local.
        let elf = Elf32File::parse(&bytes).unwrap();
        assert!(matches!(
            elf.symbols(2),
            Err(ElfError::Invalid("symbol local/global ordering"))
        ));
    }

    #[test]
    fn rejects_extended_numbering_instead_of_guessing() {
        let mut bytes = fixture();
        put16(&mut bytes, 48, 0);
        assert!(matches!(
            Elf32File::parse(&bytes),
            Err(ElfError::UnsupportedExtendedNumbering)
        ));
    }
}
