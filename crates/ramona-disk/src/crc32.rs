//! CRC-32 as gzip and ZIP use it.
//!
//! Written from RFC 1952 (the gzip file format), section 8: the register
//! starts as all ones, each byte is processed least significant bit first
//! with the polynomial constant `0xEDB88320`, and the result is inverted.
//! PKWARE's APPNOTE describes the same checksum for ZIP archives.
//!
//! The crate `ramona-rom` has the same few lines. They are repeated here on
//! purpose, so that this crate depends on nothing.

/// The CRC-32 polynomial with its bits reversed (RFC 1952, section 8).
const POLYNOMIAL: u32 = 0xEDB8_8320;

/// For every byte value, the effect of shifting that byte through the register.
const TABLE: [u32; 256] = make_table();

const fn make_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ POLYNOMIAL
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[byte] = value;
        byte += 1;
    }
    table
}

/// Computes the CRC-32 of `data`.
pub fn crc32(data: &[u8]) -> u32 {
    let mut register = u32::MAX;
    for &byte in data {
        let index = (register ^ u32::from(byte)) & 0xFF;
        register = (register >> 8) ^ TABLE[index as usize];
    }
    !register
}

#[cfg(test)]
mod tests {
    use super::crc32;

    #[test]
    fn known_values() {
        assert_eq!(crc32(b""), 0);
        // The customary check value for this CRC.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
        assert_eq!(crc32(&[0x00; 32]), 0x190A_55AD);
        assert_eq!(crc32(&[0xFF; 32]), 0xFF6C_AB0B);
    }
}
