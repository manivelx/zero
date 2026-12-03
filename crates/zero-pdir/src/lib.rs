#![forbid(unsafe_code)]

//! Bounded, read-only reader for the PDIR FlatBuffer schema pinned by ZERO.
//! Parses raw PDIR bytes only; it does not extract ZIP/VMFB members, validate
//! firmware semantics, construct executable images, or interact with an NPU.

use std::{error::Error, fmt};

const IDENTIFIER: &[u8; 4] = b"PDIR";
const MAX_VECTOR_ITEMS: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdirError {
    Truncated {
        offset: usize,
        needed: usize,
        size: usize,
    },
    InvalidIdentifier,
    InvalidRoot,
    InvalidVtable,
    InvalidOffset,
    InvalidUtf8,
    VectorTooLarge {
        count: usize,
    },
    InvalidIndex {
        field: &'static str,
        entry: usize,
        index: i32,
        limit: usize,
    },
    LengthMismatch {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    InvalidPatchRun {
        run: usize,
        words: usize,
    },
}

impl fmt::Display for PdirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                offset,
                needed,
                size,
            } => write!(
                f,
                "truncated PDIR at {offset}: need {needed} bytes, size {size}"
            ),
            Self::InvalidIdentifier => write!(f, "invalid PDIR FlatBuffer identifier"),
            Self::InvalidRoot => write!(f, "invalid PDIR root table"),
            Self::InvalidVtable => write!(f, "invalid PDIR table vtable"),
            Self::InvalidOffset => write!(f, "invalid PDIR relative offset"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 in PDIR entry-point name"),
            Self::VectorTooLarge { count } => {
                write!(f, "PDIR vector length {count} exceeds parser limit")
            }
            Self::InvalidIndex {
                field,
                entry,
                index,
                limit,
            } => write!(
                f,
                "PDIR {field}[{entry}] index {index} is outside -1..{limit}"
            ),
            Self::LengthMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "PDIR {field} length mismatch: expected {expected}, got {actual}"
            ),
            Self::InvalidPatchRun { run, words } => write!(
                f,
                "PDIR patch run {run} has {words} words; triples are required"
            ),
        }
    }
}

impl Error for PdirError {}

/// Parsed executable metadata. PDI payloads are opaque bytes; instruction and
/// patch arrays retain their original u32 words.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdirExecutable {
    pub entry_points: Vec<String>,
    pub pdi_indices: Vec<i32>,
    pub pdis: Vec<Vec<u8>>,
    pub asm_instr_runlist_indices: Vec<i32>,
    /// entry point/runlist -> run -> instruction words
    pub asm_instr_runlists: Vec<Vec<Vec<u32>>>,
    pub reconf_data_runlist_indices: Vec<i32>,
    /// reconfiguration runlist -> run -> opaque control packet words
    pub reconf_data_runlists: Vec<Vec<Vec<u32>>>,
    /// runlist -> run -> flat (byte_offset, argument_index, argument_plus) triples
    pub patch_runlists: Vec<Vec<Vec<u32>>>,
}

impl PdirExecutable {
    /// Parse a complete raw PDIR FlatBuffer, including its PDIR identifier.
    pub fn parse(bytes: &[u8]) -> Result<Self, PdirError> {
        let reader = Reader { bytes };
        reader.need(0, 8)?;
        if &bytes[4..8] != IDENTIFIER {
            return Err(PdirError::InvalidIdentifier);
        }
        let root = reader.u32(0)? as usize;
        if root < 8 || root >= bytes.len() {
            return Err(PdirError::InvalidRoot);
        }

        let entry_points = reader.string_vector(root, 0)?;
        let pdi_indices = reader.i32_vector(root, 1)?;
        let pdis = reader.table_vector(root, 2, |r, table| {
            Ok(r.string_bytes(table, 0)?.unwrap_or_default().to_vec())
        })?;
        let asm_instr_runlist_indices = reader.i32_vector(root, 3)?;
        let asm_instr_runlists = reader.table_vector(root, 4, |r, table| {
            r.table_vector(table, 0, |r, array| r.u32_vector(array, 0))
        })?;
        let reconf_data_runlist_indices = reader.i32_vector(root, 5)?;
        let reconf_data_runlists = reader.table_vector(root, 6, |r, table| {
            r.table_vector(table, 0, |r, array| r.u32_vector(array, 0))
        })?;
        let patch_runlists = reader.table_vector(root, 7, |r, table| {
            r.table_vector(table, 0, |r, array| r.u32_vector(array, 0))
        })?;

        validate_indices("pdi_indices", &pdi_indices, entry_points.len(), pdis.len())?;
        validate_indices(
            "asm_instr_runlist_indices",
            &asm_instr_runlist_indices,
            entry_points.len(),
            asm_instr_runlists.len(),
        )?;
        validate_indices(
            "reconf_data_runlist_indices",
            &reconf_data_runlist_indices,
            entry_points.len(),
            reconf_data_runlists.len(),
        )?;

        if !patch_runlists.is_empty() && patch_runlists.len() != asm_instr_runlists.len() {
            return Err(PdirError::LengthMismatch {
                field: "patch_runlists",
                expected: asm_instr_runlists.len(),
                actual: patch_runlists.len(),
            });
        }
        for (index, patch_runs) in patch_runlists.iter().enumerate() {
            if patch_runs.len() != asm_instr_runlists[index].len() {
                return Err(PdirError::LengthMismatch {
                    field: "patch run count",
                    expected: asm_instr_runlists[index].len(),
                    actual: patch_runs.len(),
                });
            }
        }

        for (run, words) in patch_runlists.iter().flatten().enumerate() {
            if words.len() % 3 != 0 {
                return Err(PdirError::InvalidPatchRun {
                    run,
                    words: words.len(),
                });
            }
        }

        Ok(Self {
            entry_points,
            pdi_indices,
            pdis,
            asm_instr_runlist_indices,
            asm_instr_runlists,
            reconf_data_runlist_indices,
            reconf_data_runlists,
            patch_runlists,
        })
    }
}

fn validate_indices(
    field: &'static str,
    indices: &[i32],
    entry_count: usize,
    target_count: usize,
) -> Result<(), PdirError> {
    if indices.len() != entry_count {
        return Err(PdirError::LengthMismatch {
            field,
            expected: entry_count,
            actual: indices.len(),
        });
    }
    for (entry, &index) in indices.iter().enumerate() {
        if index < -1 || (index >= 0 && index as usize >= target_count) {
            return Err(PdirError::InvalidIndex {
                field,
                entry,
                index,
                limit: target_count,
            });
        }
    }
    Ok(())
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn need(&self, offset: usize, length: usize) -> Result<(), PdirError> {
        let end = offset
            .checked_add(length)
            .ok_or(PdirError::InvalidOffset)?;
        if end > self.bytes.len() {
            return Err(PdirError::Truncated {
                offset,
                needed: length,
                size: self.bytes.len(),
            });
        }
        Ok(())
    }

    fn u16(&self, offset: usize) -> Result<u16, PdirError> {
        self.need(offset, 2)?;
        Ok(u16::from_le_bytes([
            self.bytes[offset],
            self.bytes[offset + 1],
        ]))
    }

    fn u32(&self, offset: usize) -> Result<u32, PdirError> {
        self.need(offset, 4)?;
        Ok(u32::from_le_bytes(
            self.bytes[offset..offset + 4]
                .try_into()
                .expect("checked width"),
        ))
    }

    fn i32(&self, offset: usize) -> Result<i32, PdirError> {
        Ok(self.u32(offset)? as i32)
    }

    fn indirect(&self, offset: usize) -> Result<usize, PdirError> {
        let relative = self.u32(offset)? as usize;
        let target = offset
            .checked_add(relative)
            .ok_or(PdirError::InvalidOffset)?;
        if target >= self.bytes.len() {
            return Err(PdirError::InvalidOffset);
        }
        Ok(target)
    }

    fn field(&self, table: usize, slot: usize) -> Result<Option<usize>, PdirError> {
        let distance = self.i32(table)?;
        let vtable = if distance >= 0 {
            table.checked_sub(distance as usize)
        } else {
            table.checked_add(distance.unsigned_abs() as usize)
        }
        .ok_or(PdirError::InvalidVtable)?;
        let vtable_len = self.u16(vtable)? as usize;
        let object_len = self.u16(vtable + 2)? as usize;
        if vtable_len < 4 || object_len < 4 {
            return Err(PdirError::InvalidVtable);
        }
        self.need(vtable, vtable_len)?;
        self.need(table, object_len)?;
        let entry = 4usize
            .checked_add(slot.checked_mul(2).ok_or(PdirError::InvalidOffset)?)
            .ok_or(PdirError::InvalidOffset)?;
        if entry + 2 > vtable_len {
            return Ok(None);
        }
        let relative = self.u16(vtable + entry)? as usize;
        if relative == 0 {
            return Ok(None);
        }
        if relative >= object_len {
            return Err(PdirError::InvalidVtable);
        }
        let location = table
            .checked_add(relative)
            .ok_or(PdirError::InvalidOffset)?;
        self.need(location, 4)?;
        Ok(Some(location))
    }

    fn vector(
        &self,
        table: usize,
        slot: usize,
        width: usize,
    ) -> Result<Option<(usize, usize)>, PdirError> {
        let Some(field) = self.field(table, slot)? else {
            return Ok(None);
        };
        let target = self.indirect(field)?;
        let count = self.u32(target)? as usize;
        if count > MAX_VECTOR_ITEMS {
            return Err(PdirError::VectorTooLarge { count });
        }
        let start = target.checked_add(4).ok_or(PdirError::InvalidOffset)?;
        let bytes = count
            .checked_mul(width)
            .ok_or(PdirError::InvalidOffset)?;
        self.need(start, bytes)?;
        Ok(Some((start, count)))
    }

    fn u32_vector(&self, table: usize, slot: usize) -> Result<Vec<u32>, PdirError> {
        let Some((start, count)) = self.vector(table, slot, 4)? else {
            return Ok(Vec::new());
        };
        (0..count).map(|i| self.u32(start + i * 4)).collect()
    }

    fn i32_vector(&self, table: usize, slot: usize) -> Result<Vec<i32>, PdirError> {
        let Some((start, count)) = self.vector(table, slot, 4)? else {
            return Ok(Vec::new());
        };
        (0..count).map(|i| self.i32(start + i * 4)).collect()
    }

    fn string_bytes(
        &self,
        table: usize,
        slot: usize,
    ) -> Result<Option<&'a [u8]>, PdirError> {
        let Some(field) = self.field(table, slot)? else {
            return Ok(None);
        };
        let target = self.indirect(field)?;
        let count = self.u32(target)? as usize;
        if count > MAX_VECTOR_ITEMS {
            return Err(PdirError::VectorTooLarge { count });
        }
        let start = target.checked_add(4).ok_or(PdirError::InvalidOffset)?;
        self.need(
            start,
            count.checked_add(1).ok_or(PdirError::InvalidOffset)?,
        )?;
        if self.bytes[start + count] != 0 {
            return Err(PdirError::InvalidOffset);
        }
        Ok(Some(&self.bytes[start..start + count]))
    }

    fn string_vector(&self, table: usize, slot: usize) -> Result<Vec<String>, PdirError> {
        let Some((start, count)) = self.vector(table, slot, 4)? else {
            return Ok(Vec::new());
        };
        (0..count)
            .map(|i| {
                let item = self.indirect(start + i * 4)?;
                let len = self.u32(item)? as usize;
                if len > MAX_VECTOR_ITEMS {
                    return Err(PdirError::VectorTooLarge { count: len });
                }
                let data = item.checked_add(4).ok_or(PdirError::InvalidOffset)?;
                self.need(
                    data,
                    len.checked_add(1).ok_or(PdirError::InvalidOffset)?,
                )?;
                if self.bytes[data + len] != 0 {
                    return Err(PdirError::InvalidOffset);
                }
                String::from_utf8(self.bytes[data..data + len].to_vec())
                    .map_err(|_| PdirError::InvalidUtf8)
            })
            .collect()
    }

    fn table_vector<T>(
        &self,
        table: usize,
        slot: usize,
        mut parse: impl FnMut(&Reader<'a>, usize) -> Result<T, PdirError>,
    ) -> Result<Vec<T>, PdirError> {
        let Some((start, count)) = self.vector(table, slot, 4)? else {
            return Ok(Vec::new());
        };
        (0..count)
            .map(|i| {
                let item = self.indirect(start + i * 4)?;
                parse(self, item)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_short_input() {
        assert!(matches!(
            PdirExecutable::parse(b"PDIR"),
            Err(PdirError::Truncated { .. })
        ));
    }

    #[test]
    fn rejects_wrong_identifier() {
        let mut bytes = vec![0; 8];
        bytes[4..8].copy_from_slice(b"NOPE");
        assert_eq!(
            PdirExecutable::parse(&bytes),
            Err(PdirError::InvalidIdentifier)
        );
    }

    #[test]
    fn rejects_out_of_range_root() {
        let mut bytes = vec![0; 8];
        bytes[0..4].copy_from_slice(&8u32.to_le_bytes());
        bytes[4..8].copy_from_slice(IDENTIFIER);
        assert_eq!(
            PdirExecutable::parse(&bytes),
            Err(PdirError::InvalidRoot)
        );
    }

    #[test]
    fn index_validation_accepts_minus_one() {
        assert!(validate_indices("indices", &[-1, 0], 2, 1).is_ok());
    }

    #[test]
    fn index_validation_rejects_bad_mapping() {
        assert!(matches!(
            validate_indices("indices", &[0, 1], 2, 1),
            Err(PdirError::InvalidIndex { .. })
        ));
    }
}
