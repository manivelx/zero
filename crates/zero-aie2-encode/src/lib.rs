#![forbid(unsafe_code)]

//! A deliberately narrow, dependency-free encoder for six verified AIE2
//! single-slot instruction forms. This crate does not schedule instructions,
//! construct composite VLIW packets, emit relocations or ELF, or access NPU
//! hardware. Encoded words are returned in the target's little-endian byte order.

use core::fmt;

/// Typed instruction subset accepted by the current AIE2 single-slot encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aie2Instruction {
    Add {
        dst: u8,
        src0: u8,
        src1: u8,
    },
    VAdd16 {
        dst: u8,
        src0: u8,
        src1: u8,
    },
    DenseVmac {
        dst_cm: u8,
        acc_cm: u8,
        src0_x: u8,
        src1_x: u8,
        control_r: u8,
    },
    Vlda128 {
        dst: u8,
        dst_high: bool,
        pointer: u8,
    },
    Vldb128Indexed {
        dst: u8,
        dst_high: bool,
        pointer: u8,
        index: u8,
    },
    Vst128Indexed {
        src: u8,
        src_high: bool,
        pointer: u8,
        index: u8,
    },
}

impl Aie2Instruction {
    /// Encode this instruction as one standalone 32-bit packet.
    ///
    /// This does not bundle multiple slots, schedule dependencies, or emit a
    /// complete compute-tile program.
    pub fn encode_standalone(self) -> Result<[u8; 4], RegisterOutOfRange> {
        match self {
            Self::Add { dst, src0, src1 } => encode_add(dst, src0, src1),
            Self::VAdd16 { dst, src0, src1 } => encode_vadd_16(dst, src0, src1),
            Self::DenseVmac {
                dst_cm,
                acc_cm,
                src0_x,
                src1_x,
                control_r,
            } => encode_vmac_dense(dst_cm, acc_cm, src0_x, src1_x, control_r),
            Self::Vlda128 {
                dst,
                dst_high,
                pointer,
            } => encode_vlda_128(dst, dst_high, pointer),
            Self::Vldb128Indexed {
                dst,
                dst_high,
                pointer,
                index,
            } => encode_vldb_128_indexed(dst, dst_high, pointer, index),
            Self::Vst128Indexed {
                src,
                src_high,
                pointer,
                index,
            } => encode_vst_128_indexed(src, src_high, pointer, index),
        }
    }
}

/// Invalid register number for one of the supported instruction operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterOutOfRange {
    pub operand: &'static str,
    pub value: u8,
    pub max: u8,
}

impl fmt::Display for RegisterOutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} register index {} is outside 0..={}",
            self.operand, self.value, self.max
        )
    }
}

impl std::error::Error for RegisterOutOfRange {}

#[inline]
fn check_register(operand: &'static str, value: u8, max: u8) -> Result<u32, RegisterOutOfRange> {
    if value > max {
        return Err(RegisterOutOfRange {
            operand,
            value,
            max,
        });
    }
    Ok(u32::from(value))
}

#[inline]
fn little_endian(word: u32) -> [u8; 4] {
    word.to_le_bytes()
}

/// Encode `add rD, rS0, rS1` using the AIE2 scalar ALU slot.
///
/// All three GPR operands use the architectural r0..r31 encoding.
pub fn encode_add(dst: u8, src0: u8, src1: u8) -> Result<[u8; 4], RegisterOutOfRange> {
    let dst = check_register("dst GPR", dst, 31)?;
    let src0 = check_register("src0 GPR", src0, 31)?;
    let src1 = check_register("src1 GPR", src1, 31)?;

    // AIE2GenInstrFormats.td:
    // alu = {mRx0, mRx, mRy, op=0000, 1}
    // instr32 = {00010, alu, 001}; final 32-bit composite suffix = 1001.
    let word = (0b00010_u32 << 27)
        | (src0 << 22)
        | (dst << 17)
        | (src1 << 12)
        | (1 << 7)
        | (0b001 << 4)
        | 0b1001;

    Ok(little_endian(word))
}

/// Encode `vadd.16 xD, xS0, xS1` in the AIE2 move slot.
///
/// Vector register indices use the four-bit x0..x15 hardware encoding.
pub fn encode_vadd_16(dst: u8, src0: u8, src1: u8) -> Result<[u8; 4], RegisterOutOfRange> {
    let dst = check_register("dst X", dst, 15)?;
    let src0 = check_register("src0 X", src0, 15)?;
    let src1 = check_register("src1 X", src1, 15)?;

    // VADD_16 has op=00000 and vec_size=01.
    // instr32 = {00011, {d, 000, op, s1, s2, vec_size}, 1}.
    let word = (0b00011_u32 << 27)
        | (dst << 23)
        | (src0 << 11)
        | (src1 << 7)
        | (0b01 << 5)
        | (1 << 4)
        | 0b1001;

    Ok(little_endian(word))
}

/// Encode `vlda.128 wL/wH, [p]` as a standalone 32-bit AIE2 LDA packet.
///
/// The destination is one of the eight lower or eight upper 128-bit vector
/// registers. `dst_high=false` selects wL; `true` selects wH. Pointer
/// registers use p0..p7. Encoding is grounded in the pinned AIE2 LDA slot
/// format and the vector-loads-w128.mir golden fixture.
pub fn encode_vlda_128(
    dst: u8,
    dst_high: bool,
    pointer: u8,
) -> Result<[u8; 4], RegisterOutOfRange> {
    let dst = check_register("128-bit vector destination", dst, 7)?;
    let pointer = check_register("pointer", pointer, 7)?;
    let dst_encoding = (dst << 1) | u32::from(dst_high);

    // LDA slot: {ptr[2:0], 0b1000000000, dst[4:0], 0b111}.
    // Standalone packet: {0b00000, lda[20:0], 0b01, 0b1001}.
    let word = (pointer << 24)
        | (0b1000000000_u32 << 14)
        | (dst_encoding << 9)
        | (0b111 << 6)
        | (0b01 << 4)
        | 0b1001;
    Ok(little_endian(word))
}

/// Encode indexed `vldb.128 wL/wH, [p, dj]` as a standalone 32-bit LDB packet.
///
/// The destination is one of eight lower or upper 128-bit vector registers;
/// pointer and DJ index registers are each p0..p7 / dj0..dj7.
pub fn encode_vldb_128_indexed(
    dst: u8,
    dst_high: bool,
    pointer: u8,
    index: u8,
) -> Result<[u8; 4], RegisterOutOfRange> {
    let dst = check_register("128-bit vector destination", dst, 7)?;
    let pointer = check_register("pointer", pointer, 7)?;
    let index = check_register("DJ index", index, 7)?;
    let dst_encoding = (dst << 1) | u32::from(dst_high);

    // LDB slot: {ptr[2:0], dj[2:0], 0b00, 0, dst[4:0], 0b11}.
    // Standalone packet: {0b00111, ldb[15:0], 0b0000001, 0b1001}.
    let ldb = (pointer << 13) | (index << 10) | (dst_encoding << 2) | 0b11;
    let word = (0b00111_u32 << 27) | (ldb << 11) | (0b0000001 << 4) | 0b1001;
    Ok(little_endian(word))
}

/// Encode indexed `vst.128 wL/wH, [p, dj]` as a standalone 32-bit ST packet.
///
/// The source register is one of eight lower or upper 128-bit vector registers;
/// pointer and DJ index registers are each p0..p7 / dj0..dj7.
pub fn encode_vst_128_indexed(
    src: u8,
    src_high: bool,
    pointer: u8,
    index: u8,
) -> Result<[u8; 4], RegisterOutOfRange> {
    let src = check_register("128-bit vector source", src, 7)?;
    let pointer = check_register("pointer", pointer, 7)?;
    let index = check_register("DJ index", index, 7)?;
    let src_encoding = (src << 1) | u32::from(src_high);

    // ST slot: {ag_all[12:0], src[4:0], 0b011}.
    // Indexed ag_all: {ptr[2:0], dj[2:0], 0b100, 0b0010}.
    // Standalone packet: {0b00001, st[20:0], 0b01, 0b1001}.
    let ag_all = (pointer << 10) | (index << 7) | (0b100 << 4) | 0b0010;
    let st = (ag_all << 8) | (src_encoding << 3) | 0b011;
    let word = (0b00001_u32 << 27) | (st << 6) | (0b01 << 4) | 0b1001;
    Ok(little_endian(word))
}

/// Encode dense integer `vmac cmD, cmA, xS0, xS1, rC`.
///
/// CM accumulator registers are cm0..cm8 on this AIE2 target. X operands are
/// x0..x15 and the scalar control operand is r0..r31.
pub fn encode_vmac_dense(
    dst_cm: u8,
    acc_cm: u8,
    src0_x: u8,
    src1_x: u8,
    control_r: u8,
) -> Result<[u8; 4], RegisterOutOfRange> {
    let dst_cm = check_register("dst CM", dst_cm, 8)?;
    let acc_cm = check_register("acc CM", acc_cm, 8)?;
    let src0_x = check_register("src0 X", src0_x, 15)?;
    let src1_x = check_register("src1 X", src1_x, 15)?;
    let control_r = check_register("control GPR", control_r, 31)?;

    // Dense VMAC: vmac_cm_core_0={c}; vmac_cm_core_1={s1,s2}.
    // vmac={c,acc1,0,s1,s2,dst,mdm=0,md1=0,0};
    // vec={vmac,0}; instr32={vec,00}; final suffix=1001.
    let word = (control_r << 27)
        | (acc_cm << 23)
        | (src0_x << 18)
        | (src1_x << 14)
        | (dst_cm << 10)
        | 0b1001;

    Ok(little_endian(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_add_matches_pinned_aie2_golden_bytes() {
        assert_eq!(encode_add(5, 3, 2).unwrap(), [0x99, 0x20, 0xca, 0x10]);
    }

    #[test]
    fn vector_vadd_16_matches_pinned_aie2_golden_bytes() {
        assert_eq!(encode_vadd_16(4, 5, 6).unwrap(), [0x39, 0x2b, 0x00, 0x1a]);
    }

    #[test]
    fn vlda_128_matches_pinned_vector_load_golden_bytes() {
        assert_eq!(
            encode_vlda_128(3, false, 2).unwrap(),
            [0xd9, 0x0d, 0x80, 0x02]
        );
        assert_eq!(
            encode_vlda_128(7, false, 2).unwrap(),
            [0xd9, 0x1d, 0x80, 0x02]
        );
        assert_eq!(
            encode_vlda_128(4, true, 5).unwrap(),
            [0xd9, 0x13, 0x80, 0x05]
        );
        assert_eq!(
            encode_vlda_128(6, true, 5).unwrap(),
            [0xd9, 0x1b, 0x80, 0x05]
        );
    }

    #[test]
    fn vldb_128_indexed_matches_pinned_vector_load_golden_bytes() {
        assert_eq!(
            encode_vldb_128_indexed(3, false, 2, 4).unwrap(),
            [0x19, 0xd8, 0x80, 0x3a]
        );
        assert_eq!(
            encode_vldb_128_indexed(7, false, 2, 3).unwrap(),
            [0x19, 0xd8, 0x61, 0x3a]
        );
        assert_eq!(
            encode_vldb_128_indexed(4, true, 5, 2).unwrap(),
            [0x19, 0x38, 0x41, 0x3d]
        );
        assert_eq!(
            encode_vldb_128_indexed(6, true, 5, 0).unwrap(),
            [0x19, 0xb8, 0x01, 0x3d]
        );
    }

    #[test]
    fn vst_128_indexed_matches_pinned_vector_store_golden_bytes() {
        assert_eq!(
            encode_vst_128_indexed(3, false, 2, 0).unwrap(),
            [0xd9, 0x8c, 0x10, 0x0a]
        );
        assert_eq!(
            encode_vst_128_indexed(7, false, 2, 3).unwrap(),
            [0xd9, 0x9c, 0x70, 0x0a]
        );
        assert_eq!(
            encode_vst_128_indexed(4, true, 5, 7).unwrap(),
            [0xd9, 0x92, 0xf0, 0x0d]
        );
        assert_eq!(
            encode_vst_128_indexed(6, true, 5, 6).unwrap(),
            [0xd9, 0x9a, 0xd0, 0x0d]
        );
    }

    #[test]
    fn vst_128_indexed_rejects_out_of_range_registers() {
        assert!(encode_vst_128_indexed(8, false, 2, 0).is_err());
        assert!(encode_vst_128_indexed(3, true, 8, 0).is_err());
        assert!(encode_vst_128_indexed(3, true, 2, 8).is_err());
    }

    #[test]
    fn vldb_128_indexed_rejects_out_of_range_registers() {
        assert!(encode_vldb_128_indexed(8, false, 2, 4).is_err());
        assert!(encode_vldb_128_indexed(3, true, 8, 4).is_err());
        assert!(encode_vldb_128_indexed(3, true, 2, 8).is_err());
    }

    #[test]
    fn vlda_128_rejects_destination_and_pointer_register_overflow() {
        assert!(encode_vlda_128(8, false, 2).is_err());
        assert!(encode_vlda_128(3, true, 8).is_err());
    }

    #[test]
    fn dense_vmac_matches_pinned_aie2_golden_bytes() {
        assert_eq!(
            encode_vmac_dense(5, 6, 4, 5, 9).unwrap(),
            [0x09, 0x54, 0x11, 0x4b]
        );
    }

    #[test]
    fn add_rejects_each_gpr_operand_above_r31() {
        assert_eq!(
            encode_add(32, 3, 2),
            Err(RegisterOutOfRange {
                operand: "dst GPR",
                value: 32,
                max: 31
            })
        );
        assert!(encode_add(5, 32, 2).is_err());
        assert!(encode_add(5, 3, 32).is_err());
    }

    #[test]
    fn vadd_rejects_each_vector_operand_above_x15() {
        assert!(encode_vadd_16(16, 5, 6).is_err());
        assert!(encode_vadd_16(4, 16, 6).is_err());
        assert!(encode_vadd_16(4, 5, 16).is_err());
    }

    #[test]
    fn dense_vmac_rejects_registers_outside_their_classes() {
        assert!(encode_vmac_dense(9, 6, 4, 5, 9).is_err());
        assert!(encode_vmac_dense(5, 9, 4, 5, 9).is_err());
        assert!(encode_vmac_dense(5, 6, 16, 5, 9).is_err());
        assert!(encode_vmac_dense(5, 6, 4, 16, 9).is_err());
        assert!(encode_vmac_dense(5, 6, 4, 5, 32).is_err());
    }

    #[test]
    fn typed_instruction_ir_dispatches_to_the_verified_encoders() {
        assert_eq!(
            Aie2Instruction::Add {
                dst: 5,
                src0: 3,
                src1: 2,
            }
            .encode_standalone()
            .unwrap(),
            [0x99, 0x20, 0xca, 0x10]
        );
        assert_eq!(
            Aie2Instruction::VAdd16 {
                dst: 4,
                src0: 5,
                src1: 6,
            }
            .encode_standalone()
            .unwrap(),
            [0x39, 0x2b, 0x00, 0x1a]
        );
        assert_eq!(
            Aie2Instruction::DenseVmac {
                dst_cm: 5,
                acc_cm: 6,
                src0_x: 4,
                src1_x: 5,
                control_r: 9,
            }
            .encode_standalone()
            .unwrap(),
            [0x09, 0x54, 0x11, 0x4b]
        );
        assert_eq!(
            Aie2Instruction::Vlda128 {
                dst: 3,
                dst_high: false,
                pointer: 2,
            }
            .encode_standalone()
            .unwrap(),
            [0xd9, 0x0d, 0x80, 0x02]
        );
        assert_eq!(
            Aie2Instruction::Vldb128Indexed {
                dst: 3,
                dst_high: false,
                pointer: 2,
                index: 4,
            }
            .encode_standalone()
            .unwrap(),
            [0x19, 0xd8, 0x80, 0x3a]
        );
        assert_eq!(
            Aie2Instruction::Vst128Indexed {
                src: 3,
                src_high: false,
                pointer: 2,
                index: 0,
            }
            .encode_standalone()
            .unwrap(),
            [0xd9, 0x8c, 0x10, 0x0a]
        );
    }

    #[test]
    fn all_encoders_return_exactly_one_little_endian_word() {
        assert_eq!(encode_add(0, 0, 0).unwrap().len(), 4);
        assert_eq!(encode_vadd_16(0, 0, 0).unwrap().len(), 4);
        assert_eq!(encode_vmac_dense(0, 0, 0, 0, 0).unwrap().len(), 4);
        assert_eq!(encode_vlda_128(0, false, 0).unwrap().len(), 4);
        assert_eq!(encode_vldb_128_indexed(0, false, 0, 0).unwrap().len(), 4);
        assert_eq!(encode_vst_128_indexed(0, false, 0, 0).unwrap().len(), 4);
    }
}
