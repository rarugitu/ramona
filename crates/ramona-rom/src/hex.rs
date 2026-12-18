//! Checksums as text, in the form the ROM guide prints them.

use std::fmt::Write;

/// Formats a SHA-1 digest as 40 lower-case hexadecimal digits, the way the
/// ROM guide and Cloanto's list of Kickstart versions are compared by users
/// (`shasum` prints the same form).
///
/// ```
/// let digest = ramona_rom::sha1(b"abc");
/// assert_eq!(ramona_rom::sha1_hex(&digest), "a9993e364706816aba3e25717850c26c9cd0d89d");
/// ```
pub fn sha1_hex(digest: &[u8; 20]) -> String {
    let mut text = String::with_capacity(40);
    for byte in digest {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// Formats a CRC-32 as 8 upper-case hexadecimal digits, the way the ROM guide
/// and Cloanto's list print it.
///
/// ```
/// assert_eq!(ramona_rom::crc32_hex(0x1483_A091), "1483A091");
/// assert_eq!(ramona_rom::crc32_hex(0x0B1A_D2D0), "0B1AD2D0");
/// ```
pub fn crc32_hex(crc: u32) -> String {
    format!("{crc:08X}")
}

/// Reads a SHA-1 digest from 40 hexadecimal digits. Capital and small letters
/// mean the same. Returns `None` for any other text.
pub fn parse_sha1_hex(text: &str) -> Option<[u8; 20]> {
    let bytes = text.as_bytes();
    if bytes.len() != 40 {
        return None;
    }
    let mut digest = [0u8; 20];
    for (value, [high, low]) in digest.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *value = hex_digit(*high)? << 4 | hex_digit(*low)?;
    }
    Some(digest)
}

/// Reads a CRC-32 from 8 hexadecimal digits. Capital and small letters mean
/// the same. Returns `None` for any other text.
pub fn parse_crc32_hex(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    if bytes.len() != 8 {
        return None;
    }
    let mut crc = 0u32;
    for &byte in bytes {
        crc = crc << 4 | u32::from(hex_digit(byte)?);
    }
    Some(crc)
}

/// The value of one hexadecimal digit.
const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Reads a SHA-1 digest from 40 hexadecimal digits at compile time, so that
/// the built-in table can carry the digests in the same form as the ROM
/// guide. Text that is not a digest stops the build.
pub(crate) const fn sha1_from_hex(text: &str) -> [u8; 20] {
    let bytes = text.as_bytes();
    assert!(
        bytes.len() == 40,
        "a SHA-1 digest has 40 hexadecimal digits"
    );
    let mut digest = [0u8; 20];
    let mut i = 0;
    while i < 20 {
        let (Some(high), Some(low)) = (hex_digit(bytes[2 * i]), hex_digit(bytes[2 * i + 1])) else {
            panic!("a SHA-1 digest has only hexadecimal digits");
        };
        digest[i] = high << 4 | low;
        i += 1;
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_round_trip() {
        let text = "e21545723fe8374e91342617604f1b3d703094f1";
        let digest = parse_sha1_hex(text).expect("valid digest");
        assert_eq!(digest[0], 0xE2);
        assert_eq!(digest[19], 0xF1);
        assert_eq!(sha1_hex(&digest), text);
        assert_eq!(sha1_from_hex(text), digest);
    }

    #[test]
    fn capital_letters_mean_the_same() {
        assert_eq!(
            parse_sha1_hex("E21545723FE8374E91342617604F1B3D703094F1"),
            parse_sha1_hex("e21545723fe8374e91342617604f1b3d703094f1")
        );
        assert_eq!(parse_crc32_hex("c4f0f55f"), Some(0xC4F0_F55F));
        assert_eq!(parse_crc32_hex("C4F0F55F"), Some(0xC4F0_F55F));
    }

    #[test]
    fn crc32_round_trip() {
        for crc in [0, 1, 0x0000_BEEF, 0x0B1A_D2D0, 0xA6CE_1636, u32::MAX] {
            let text = crc32_hex(crc);
            assert_eq!(text.len(), 8);
            assert_eq!(parse_crc32_hex(&text), Some(crc));
        }
    }

    #[test]
    fn bad_text_is_refused() {
        assert_eq!(parse_sha1_hex(""), None);
        assert_eq!(
            parse_sha1_hex("e21545723fe8374e91342617604f1b3d703094f"),
            None
        );
        assert_eq!(
            parse_sha1_hex("e21545723fe8374e91342617604f1b3d703094f1a"),
            None
        );
        assert_eq!(
            parse_sha1_hex("g21545723fe8374e91342617604f1b3d703094f1"),
            None
        );
        assert_eq!(
            parse_sha1_hex("é1545723fe8374e91342617604f1b3d703094f1"),
            None
        );
        assert_eq!(parse_crc32_hex(""), None);
        assert_eq!(parse_crc32_hex("1483A09"), None);
        assert_eq!(parse_crc32_hex("1483A0911"), None);
        assert_eq!(parse_crc32_hex("1483A09Z"), None);
        assert_eq!(parse_crc32_hex("+483A091"), None);
    }
}
