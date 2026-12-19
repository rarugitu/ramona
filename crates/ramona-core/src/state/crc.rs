//! CRC-32 as gzip and ZIP use it, eight bytes at a step.
//!
//! The checksum is the one of RFC 1952 (the gzip file format), section 8:
//! the register starts as all ones, each byte goes in least significant bit
//! first with the polynomial constant `0xEDB88320`, and the result is
//! inverted. `ramona_disk::crc32` computes the same value one byte at a
//! time; a test below compares the two.
//!
//! A state is checked whenever it is read, and the ROM of the machine is
//! checked whenever a state is written or read, so the speed matters here.
//! The usual table holds, for every byte value, what shifting that byte
//! through the register does. Table `k` below holds what shifting the byte
//! and then `k` more zero bytes does. Because the register is linear, the
//! effect of eight bytes at once is the sum (exclusive or) of the eight
//! single effects, each looked up in the table of its distance from the
//! end.

/// The CRC-32 polynomial with its bits reversed (RFC 1952, section 8).
const POLYNOMIAL: u32 = 0xEDB8_8320;

/// `TABLES[k][b]`: the register after byte `b` and `k` zero bytes have been
/// shifted through a register that was zero.
static TABLES: [[u32; 256]; 8] = make_tables();

const fn make_tables() -> [[u32; 256]; 8] {
    let mut tables = [[0u32; 256]; 8];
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
        tables[0][byte] = value;
        byte += 1;
    }
    let mut distance = 1;
    while distance < 8 {
        let mut byte = 0;
        while byte < 256 {
            // One more zero byte: the register moves down by eight bits,
            // and what falls out is looked up.
            let before = tables[distance - 1][byte];
            tables[distance][byte] = (before >> 8) ^ tables[0][(before & 0xFF) as usize];
            byte += 1;
        }
        distance += 1;
    }
    tables
}

/// Computes the CRC-32 of `data`.
pub fn crc32(data: &[u8]) -> u32 {
    let mut register = u32::MAX;
    let (blocks, rest) = data.as_chunks::<8>();
    for block in blocks {
        let low = u32::from_le_bytes([block[0], block[1], block[2], block[3]]) ^ register;
        let high = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        register = TABLES[7][(low & 0xFF) as usize]
            ^ TABLES[6][(low >> 8 & 0xFF) as usize]
            ^ TABLES[5][(low >> 16 & 0xFF) as usize]
            ^ TABLES[4][(low >> 24) as usize]
            ^ TABLES[3][(high & 0xFF) as usize]
            ^ TABLES[2][(high >> 8 & 0xFF) as usize]
            ^ TABLES[1][(high >> 16 & 0xFF) as usize]
            ^ TABLES[0][(high >> 24) as usize];
    }
    for &byte in rest {
        let index = (register ^ u32::from(byte)) & 0xFF;
        register = (register >> 8) ^ TABLES[0][index as usize];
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
    }

    #[test]
    fn the_same_value_as_the_checksum_of_the_disk_crate() {
        let mut seed = 0x1234_5678u32;
        let data: Vec<u8> = (0..5000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as u8
            })
            .collect();
        for length in (0..40).chain([255, 256, 257, 1023, 4096, 5000]) {
            for start in [0, 1, 3] {
                let part = &data[start..(start + length).min(data.len())];
                assert_eq!(crc32(part), ramona_disk::crc32(part), "{start}, {length}");
            }
        }
    }
}
