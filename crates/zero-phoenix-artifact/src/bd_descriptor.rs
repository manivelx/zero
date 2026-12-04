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

/// AIE2 memtile descriptor fields decoded from the source-pinned eight-word layout.
/// Zero-before/after fields are preserved as encoded values; this decoder does not
/// impose runtime semantics on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aie2MemTileBd {
    pub enable_packet: u32,
    pub packet_type: u32,
    pub packet_id: u32,
    pub out_of_order_id: u32,
    pub buffer_length: u32,
    pub d0_zero_before: u32,
    pub next_bd: u32,
    pub use_next_bd: u32,
    pub buffer_offset: u32,
    pub d0_size: u32,
    pub d0_stride_encoded: u32,
    pub d1_zero_before: u32,
    pub d1_size: u32,
    pub d1_stride_encoded: u32,
    pub d2_zero_before: u32,
    pub d2_stride_encoded: u32,
    pub d2_zero_after: u32,
    pub d1_zero_after: u32,
    pub d0_zero_after: u32,
    pub iteration_current: u32,
    pub iteration_size: u32,
    pub iteration_stride_encoded: u32,
    pub valid_bd: u32,
    pub lock_release_value: u32,
    pub lock_release_id: u32,
    pub lock_acquire_enable: u32,
    pub lock_acquire_value: u32,
    pub lock_acquire_id: u32,
}

/// AIE2 core-tile descriptor fields decoded from the source-pinned six-word layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aie2CoreTileBd {
    pub buffer_offset_words: u32,
    pub buffer_length: u32,
    pub enable_packet: u32,
    pub out_of_order_id: u32,
    pub packet_id: u32,
    pub packet_type: u32,
    pub d1_stride_encoded: u32,
    pub d0_stride_encoded: u32,
    pub d1_size: u32,
    pub d0_size: u32,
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

fn extract_field(word: u32, shift: u32, width: u32) -> u32 {
    let mask = if width == 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    };
    (word >> shift) & mask
}

/// Decode exactly eight u32 words using the pinned AIE2 memtile layout.
pub fn decode_aie2_memtile_bd_words(words: &[u32]) -> Option<Aie2MemTileBd> {
    if words.len() != 8 {
        return None;
    }
    let f = |word: usize, shift: u32, width: u32| extract_field(words[word], shift, width);
    Some(Aie2MemTileBd {
        enable_packet: f(0, 31, 1),
        packet_type: f(0, 28, 3),
        packet_id: f(0, 23, 5),
        out_of_order_id: f(0, 17, 6),
        buffer_length: f(0, 0, 17),
        d0_zero_before: f(1, 26, 6),
        next_bd: f(1, 20, 6),
        use_next_bd: f(1, 19, 1),
        buffer_offset: f(1, 0, 19),
        d0_size: f(2, 17, 10),
        d0_stride_encoded: f(2, 0, 17),
        d1_zero_before: f(3, 27, 5),
        d1_size: f(3, 17, 10),
        d1_stride_encoded: f(3, 0, 17),
        d2_zero_before: f(4, 27, 4),
        d2_stride_encoded: f(4, 0, 17),
        d2_zero_after: f(5, 28, 4),
        d1_zero_after: f(5, 23, 5),
        d0_zero_after: f(5, 17, 6),
        iteration_current: f(6, 23, 6),
        iteration_size: f(6, 17, 6),
        iteration_stride_encoded: f(6, 0, 17),
        valid_bd: f(7, 31, 1),
        lock_release_value: f(7, 24, 7),
        lock_release_id: f(7, 16, 8),
        lock_acquire_enable: f(7, 15, 1),
        lock_acquire_value: f(7, 8, 7),
        lock_acquire_id: f(7, 0, 8),
    })
}

/// Decode exactly six u32 words using the pinned AIE2 core-tile layout.
pub fn decode_aie2_core_bd_words(words: &[u32]) -> Option<Aie2CoreTileBd> {
    if words.len() != 6 {
        return None;
    }
    let f = |word: usize, shift: u32, width: u32| extract_field(words[word], shift, width);
    Some(Aie2CoreTileBd {
        buffer_offset_words: f(0, 14, 14),
        buffer_length: f(0, 0, 14),
        enable_packet: f(1, 30, 1),
        out_of_order_id: f(1, 24, 6),
        packet_id: f(1, 19, 5),
        packet_type: f(1, 16, 3),
        d1_stride_encoded: f(2, 13, 13),
        d0_stride_encoded: f(2, 0, 13),
        d1_size: f(3, 21, 8),
        d0_size: f(3, 13, 8),
        d2_stride_encoded: f(3, 0, 13),
        iteration_current: f(4, 19, 6),
        iteration_size: f(4, 13, 6),
        iteration_stride_encoded: f(4, 0, 13),
        next_bd: f(5, 27, 4),
        use_next_bd: f(5, 26, 1),
        valid_bd: f(5, 25, 1),
        lock_release_value: f(5, 18, 7),
        lock_release_id: f(5, 13, 4),
        lock_acquire_enable: f(5, 12, 1),
        lock_acquire_value: f(5, 5, 7),
        lock_acquire_id: f(5, 0, 4),
    })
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
    fn decodes_pinned_memtile_descriptor_fields() {
        let word0 = (1 << 31) | (5 << 28) | (0x12 << 23) | (0x2a << 17) | 0x12345;
        let word1 = (0x2d << 26) | (0x21 << 20) | (1 << 19) | 0x45678;
        let word2 = (0x155 << 17) | 0x12345;
        let word3 = (0x1b << 27) | (0x2aa << 17) | 0x12345;
        let word4 = (0xa << 27) | 0x12345;
        let word5 = (0xb << 28) | (0x15 << 23) | (0x2a << 17);
        let word6 = (0x2d << 23) | (0x12 << 17) | 0x12345;
        let word7 = (1 << 31) | (0x55 << 24) | (0xaa << 16) | (1 << 15) | (0x35 << 8) | 0xcc;
        let bd =
            decode_aie2_memtile_bd_words(&[word0, word1, word2, word3, word4, word5, word6, word7])
                .unwrap();
        assert_eq!(bd.buffer_length, 0x12345);
        assert_eq!(bd.buffer_offset, 0x45678);
        assert_eq!(bd.d0_size, 0x155);
        assert_eq!(bd.d1_size, 0x2aa);
        assert_eq!(bd.d2_stride_encoded, 0x12345);
        assert_eq!(bd.d0_zero_before, 0x2d);
        assert_eq!(bd.d1_zero_before, 0x1b);
        assert_eq!(bd.d2_zero_before, 0xa);
        assert_eq!(bd.d2_zero_after, 0xb);
        assert_eq!(bd.d1_zero_after, 0x15);
        assert_eq!(bd.d0_zero_after, 0x2a);
        assert_eq!(bd.valid_bd, 1);
        assert_eq!(bd.lock_release_id, 0xaa);
        assert_eq!(bd.lock_acquire_id, 0xcc);
    }

    #[test]
    fn decodes_pinned_core_descriptor_fields() {
        let word0 = (0x2345 << 14) | 0x1234;
        let word1 = (1 << 30) | (0x2a << 24) | (0x15 << 19) | (0x5 << 16);
        let word2 = (0x123 << 13) | 0x456;
        let word3 = (0x55 << 21) | (0x66 << 13) | 0x789;
        let word4 = (0x2d << 19) | (0x12 << 13) | 0x1234;
        let word5 = (0x9 << 27)
            | (1 << 26)
            | (1 << 25)
            | (0x55 << 18)
            | (0xa << 13)
            | (1 << 12)
            | (0x35 << 5)
            | 0xc;
        let bd = decode_aie2_core_bd_words(&[word0, word1, word2, word3, word4, word5]).unwrap();
        assert_eq!(bd.buffer_offset_words, 0x2345);
        assert_eq!(bd.buffer_length, 0x1234);
        assert_eq!(bd.d1_stride_encoded, 0x123);
        assert_eq!(bd.d0_stride_encoded, 0x456);
        assert_eq!(bd.d1_size, 0x55);
        assert_eq!(bd.d0_size, 0x66);
        assert_eq!(bd.d2_stride_encoded, 0x789);
        assert_eq!(bd.iteration_current, 0x2d);
        assert_eq!(bd.iteration_size, 0x12);
        assert_eq!(bd.next_bd, 0x9);
        assert_eq!(bd.use_next_bd, 1);
        assert_eq!(bd.valid_bd, 1);
        assert_eq!(bd.lock_release_id, 0xa);
        assert_eq!(bd.lock_acquire_id, 0xc);
    }

    #[test]
    fn rejects_memtile_and_core_descriptor_word_count_mismatches() {
        assert!(decode_aie2_memtile_bd_words(&[0; 6]).is_none());
        assert!(decode_aie2_memtile_bd_words(&[0; 9]).is_none());
        assert!(decode_aie2_core_bd_words(&[0; 5]).is_none());
        assert!(decode_aie2_core_bd_words(&[0; 7]).is_none());
    }

    #[test]
    fn rejects_non_shim_descriptor_word_counts() {
        assert!(decode_aie2_shim_bd_words(&[0; 6]).is_none());
        assert!(decode_aie2_shim_bd_words(&[0; 7]).is_none());
        assert!(decode_aie2_shim_bd_words(&[0; 9]).is_none());
    }

    #[test]
    fn rejects_overflowing_d0_d1_product_when_inferring_d2_extent() {
        let mut bd = decode_aie2_shim_bd_words(&[0; 8]).unwrap();
        // Parsed hardware fields are narrower, but the public value type can
        // also be constructed by callers; keep its arithmetic total.
        bd.d0_size = u32::MAX;
        bd.d1_size = 2;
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
