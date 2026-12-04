//! Source-pinned, host-only decoder for AIE2 shim DMA buffer descriptors.
//!
//! Field positions follow MLIR-AIE commit 04e049f3e6e60fb77b9fe3a759e9315bab105610
//! (AIETargetModel.cpp::makeAIE2ShimBdLayout). Values remain in encoded hardware
//! units; this module does not infer tensor shapes or prove execution.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aie2ShimBd {
    pub buffer_length: u32,
    pub buffer_offset: u32,
    pub enable_packet: u32,
    pub out_of_order_id: u32,
    pub packet_id: u32,
    pub packet_type: u32,
    pub d0_size: u32,
    pub d0_stride_encoded: u32,
    pub burst_length_encoding: u32,
    pub d1_size: u32,
    pub d1_stride_encoded: u32,
    pub axcache: u32,
    pub d2_stride_encoded: u32,
    pub iteration_current: u32,
    pub iteration_size: u32,
    pub iteration_stride_encoded: u32,
    pub next_bd: u32,
    pub use_next_bd: u32,
    pub valid_bd: u32,
    pub lock_release_value: u32,
    pub lock_release_id: u32,
    pub lock_acquire_enable: u32,
    pub lock_acquire_value: u32,
    pub lock_acquire_id: u32,
}

impl Aie2ShimBd {
    /// AIE2 shim d1 step fields encode (stride in granules - 1), when size > 1.
    pub const fn d1_stride_granules(self) -> Option<u32> {
        if self.d1_size > 1 {
            Some(self.d1_stride_encoded + 1)
        } else {
            None
        }
    }

    /// Infer the implicit d2 extent from the pinned MLIR-AIE lowering formula:
    /// buffer_length = (d0 size in granules) * d1 size * d2 size.
    /// This is unavailable for linear descriptors or malformed/non-divisible data.
    pub const fn implied_d2_size(self) -> Option<u32> {
        if self.d0_size == 0 || self.d1_size == 0 {
            return None;
        }
        let d0d1 = match self.d0_size.checked_mul(self.d1_size) {
            Some(value) if value != 0 => value,
            _ => return None,
        };
        if self.buffer_length % d0d1 != 0 {
            return None;
        }
        Some(self.buffer_length / d0d1)
    }

    /// d2 step fields use the same minus-one granule bias, when implied d2 size > 1.
    pub const fn d2_stride_granules(self) -> Option<u32> {
        match self.implied_d2_size() {
            Some(size) if size > 1 => Some(self.d2_stride_encoded + 1),
            _ => None,
        }
    }

    /// AIE2 shim burst encoding: 0=64, 1=128, 2=256 bytes.
    pub const fn burst_length_bytes(self) -> Option<u32> {
        match self.burst_length_encoding {
            0 => Some(64),
            1 => Some(128),
            2 => Some(256),
            _ => None,
        }
    }
}

/// Decode exactly eight u32 words using the pinned AIE2 shim layout.
/// Memtile/core descriptors use different layouts and are rejected by length.
pub fn decode_aie2_shim_bd_words(words: &[u32]) -> Option<Aie2ShimBd> {
    if words.len() != 8 {
        return None;
    }
    let field = |word: usize, shift: u32, width: u32| -> u32 {
        let mask = if width == 32 {
            u32::MAX
        } else {
            (1u32 << width) - 1
        };
        (words[word] >> shift) & mask
    };
    Some(Aie2ShimBd {
        buffer_length: field(0, 0, 32),
        buffer_offset: field(1, 0, 32),
        enable_packet: field(2, 30, 1),
        out_of_order_id: field(2, 24, 6),
        packet_id: field(2, 19, 5),
        packet_type: field(2, 16, 3),
        d0_size: field(3, 20, 10),
        d0_stride_encoded: field(3, 0, 20),
        burst_length_encoding: field(4, 30, 2),
        d1_size: field(4, 20, 10),
        d1_stride_encoded: field(4, 0, 20),
        axcache: field(5, 24, 4),
        d2_stride_encoded: field(5, 0, 20),
        iteration_current: field(6, 26, 6),
        iteration_size: field(6, 20, 6),
        iteration_stride_encoded: field(6, 0, 20),
        next_bd: field(7, 27, 4),
        use_next_bd: field(7, 26, 1),
        valid_bd: field(7, 25, 1),
        lock_release_value: field(7, 18, 7),
        lock_release_id: field(7, 13, 4),
        lock_acquire_enable: field(7, 12, 1),
        lock_acquire_value: field(7, 5, 7),
        lock_acquire_id: field(7, 0, 4),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_s2mm_shim_descriptor_words() {
        let bd =
            decode_aie2_shim_bd_words(&[0x400, 0, 0, 0x0100_0000, 0x8400_003f, 0, 0, 0x0200_0000])
                .unwrap();
        assert_eq!(bd.buffer_length, 1024);
        assert_eq!(bd.d0_size, 16);
        assert_eq!(bd.d0_stride_encoded, 0);
        assert_eq!(bd.d1_size, 64);
        assert_eq!(bd.d1_stride_encoded, 63);
        assert_eq!(bd.d1_stride_granules(), Some(64));
        assert_eq!(bd.implied_d2_size(), Some(1));
        assert_eq!(bd.d2_stride_granules(), None);
        assert_eq!(bd.burst_length_encoding, 2);
        assert_eq!(bd.burst_length_bytes(), Some(256));
        assert_eq!(bd.valid_bd, 1);
    }

    #[test]
    fn decodes_real_mm2s_channel_zero_shim_descriptor_words() {
        let bd = decode_aie2_shim_bd_words(&[
            0x200,
            0,
            0,
            0x0100_0000,
            0x8100_001f,
            0x0f,
            0,
            0x0200_0000,
        ])
        .unwrap();
        assert_eq!(bd.buffer_length, 512);
        assert_eq!(bd.d0_size, 16);
        assert_eq!(bd.d1_size, 16);
        assert_eq!(bd.d1_stride_granules(), Some(32));
        assert_eq!(bd.implied_d2_size(), Some(2));
        assert_eq!(bd.d2_stride_encoded, 15);
        assert_eq!(bd.d2_stride_granules(), Some(16));
        assert_eq!(bd.axcache, 0);
        assert_eq!(bd.burst_length_bytes(), Some(256));
    }

    #[test]
    fn decodes_real_mm2s_channel_one_shim_descriptor_words() {
        let bd =
            decode_aie2_shim_bd_words(&[0x200, 0, 0, 0x0080_0000, 0x8400_001f, 0, 0, 0x0200_0000])
                .unwrap();
        assert_eq!(bd.buffer_length, 512);
        assert_eq!(bd.d0_size, 8);
        assert_eq!(bd.d1_size, 64);
        assert_eq!(bd.d1_stride_granules(), Some(32));
        assert_eq!(bd.implied_d2_size(), Some(1));
        assert_eq!(bd.d2_stride_encoded, 0);
        assert_eq!(bd.d2_stride_granules(), None);
        assert_eq!(bd.burst_length_bytes(), Some(256));
    }

    #[test]
    fn decodes_packet_iteration_and_lock_fields() {
        let word2 = (1 << 30) | (0x2a << 24) | (0x15 << 19) | (0x5 << 16);
        let word6 = (0x2d << 26) | (0x12 << 20) | 0x12345;
        let word7 = (0x9 << 27)
            | (1 << 26)
            | (1 << 25)
            | (0x55 << 18)
            | (0xa << 13)
            | (1 << 12)
            | (0x35 << 5)
            | 0xc;
        let bd =
            decode_aie2_shim_bd_words(&[0, 0, word2, 0, 0, 0x0f00_0000, word6, word7]).unwrap();

        assert_eq!(bd.enable_packet, 1);
        assert_eq!(bd.out_of_order_id, 0x2a);
        assert_eq!(bd.packet_id, 0x15);
        assert_eq!(bd.packet_type, 0x5);
        assert_eq!(bd.axcache, 0xf);
        assert_eq!(bd.iteration_current, 0x2d);
        assert_eq!(bd.iteration_size, 0x12);
        assert_eq!(bd.iteration_stride_encoded, 0x12345);
        assert_eq!(bd.next_bd, 0x9);
        assert_eq!(bd.use_next_bd, 1);
        assert_eq!(bd.valid_bd, 1);
        assert_eq!(bd.lock_release_value, 0x55);
        assert_eq!(bd.lock_release_id, 0xa);
        assert_eq!(bd.lock_acquire_enable, 1);
        assert_eq!(bd.lock_acquire_value, 0x35);
        assert_eq!(bd.lock_acquire_id, 0xc);
    }

    #[test]
    fn rejects_non_shim_descriptor_word_counts() {
        assert!(decode_aie2_shim_bd_words(&[0; 6]).is_none());
        assert!(decode_aie2_shim_bd_words(&[0; 7]).is_none());
        assert!(decode_aie2_shim_bd_words(&[0; 9]).is_none());
    }

    #[test]
    fn rejects_overflowing_d0_d1_product_when_inferring_d2_extent() {
        let bd = decode_aie2_shim_bd_words(&[
            0xffff_ffff,
            0,
            0,
            (0x3ff << 20),
            (0x3ff << 20),
            0,
            0,
            0,
        ])
        .unwrap();
        assert_eq!(bd.d0_size, 0x3ff);
        assert_eq!(bd.d1_size, 0x3ff);
        assert_eq!(bd.implied_d2_size(), None);
        assert_eq!(bd.d2_stride_granules(), None);
    }

    #[test]
    fn preserves_unknown_burst_encoding_without_guessing() {
        let bd = decode_aie2_shim_bd_words(&[0, 0, 0, 0, 0xc000_0000, 0, 0, 0]).unwrap();
        assert_eq!(bd.burst_length_encoding, 3);
        assert_eq!(bd.burst_length_bytes(), None);
    }
}
