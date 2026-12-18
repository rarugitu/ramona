//! CRC-32 as used by zip and gzip.
//!
//! This is the checksum that Cloanto's list of Kickstart versions calls
//! "CRC-32 2" and uses to name each image. The definition followed here is
//! the one in RFC 1952 (the gzip file format), section 8: the polynomial
//! x^32+x^26+x^23+x^22+x^16+x^12+x^11+x^10+x^8+x^7+x^5+x^4+x^2+x+1, processed
//! with the least significant bit first (which turns the polynomial into the
//! constant `0xEDB88320`), a register that starts as all ones, and a final
//! inversion.

/// The polynomial with its bits reversed, as RFC 1952 section 8 uses it.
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

/// Computes the CRC-32 (zip and gzip variant) of `data`.
///
/// ```
/// assert_eq!(ramona_rom::crc32(b"123456789"), 0xCBF4_3926);
/// ```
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
    fn empty_input() {
        assert_eq!(crc32(b""), 0);
    }

    /// The customary check value for this CRC: the digits "123456789".
    #[test]
    fn check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn short_texts() {
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
        assert_eq!(crc32(b"abc"), 0x3524_41C2);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn single_bytes() {
        assert_eq!(crc32(&[0x00]), 0xD202_EF8D);
        assert_eq!(crc32(&[0xFF]), 0xFF00_0000);
    }

    /// 32 bytes of zeros and of ones, and the bytes 0 to 31 in rising order.
    #[test]
    fn runs() {
        assert_eq!(crc32(&[0x00; 32]), 0x190A_55AD);
        assert_eq!(crc32(&[0xFF; 32]), 0xFF6C_AB0B);
        let rising: Vec<u8> = (0..32).collect();
        assert_eq!(crc32(&rising), 0x9126_7E8A);
    }
}
