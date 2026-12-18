//! The data path for one word: shifter, function generator and area fill.
//!
//! Source: AHRM chapter 6, "Function Generator", "Shifts and Masks",
//! "Descending Mode", "Area Fill Mode" and Figure 6-13, "Blitter Block
//! Diagram".

/// Takes 16 bits out of the 32-bit shifter of the A or B channel.
///
/// Figure 6-13: "16 bits of data is taken from a specified position within a
/// 32-bit register". The register holds the previous word of the channel and
/// the current one.
///
/// - Ascending: the data moves right, towards the less significant bits, and
///   "the data shifted out from the previous word is shifted in" at the left.
/// - Descending: "Shifts are then towards the left"; the bits that the
///   previous word (the one to the right in the row) lost at its left end
///   come in at the right.
pub(super) fn barrel_shift(previous: u16, current: u16, shift: u16, descending: bool) -> u16 {
    let shift = u32::from(shift & 0x0F);
    if descending {
        let pair = (u32::from(current) << 16) | u32::from(previous);
        ((pair << shift) >> 16) as u16
    } else {
        let pair = (u32::from(previous) << 16) | u32::from(current);
        (pair >> shift) as u16
    }
}

/// The function generator: combines the three sources bit by bit.
///
/// Bit `n` of the LF byte says what the destination bit is for the
/// combination of source bits whose value, read as the binary number ABC, is
/// `n` ("Function Generator": the truth table and its "BLTCON0 position"
/// column).
pub(super) fn minterms(function: u8, a: u16, b: u16, c: u16) -> u16 {
    let mut result = 0;
    for position in 0..8u8 {
        if function & (1 << position) != 0 {
            let term_a = if position & 4 != 0 { a } else { !a };
            let term_b = if position & 2 != 0 { b } else { !b };
            let term_c = if position & 1 != 0 { c } else { !c };
            result |= term_a & term_b & term_c;
        }
    }
    result
}

/// Fills one word, from its rightmost bit to its leftmost, and carries the
/// fill state on to the next word.
///
/// "Area Fill Mode": the fill state starts each row as the fill carry-in bit
/// at the right edge, and "for each 1 bit in the source area, the blitter
/// flips the fill state". The worked example of the manual fixes what is put
/// out: with inclusive fill a bit is one when the source bit is one or the
/// state before it is on (the lines stay); with exclusive fill it is the
/// exclusive or of the two (the line at the left edge of a filled region
/// goes).
pub(super) fn fill(word: u16, carry: &mut bool, exclusive: bool) -> u16 {
    let mut result = 0;
    for bit in 0..16 {
        let source = word & (1 << bit) != 0;
        let filled = if exclusive {
            source != *carry
        } else {
            source || *carry
        };
        if filled {
            result |= 1 << bit;
        }
        if source {
            *carry = !*carry;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifter_passes_the_word_unchanged_for_shift_zero() {
        assert_eq!(barrel_shift(0xFFFF, 0x1234, 0, false), 0x1234);
        assert_eq!(barrel_shift(0xFFFF, 0x1234, 0, true), 0x1234);
    }

    #[test]
    fn shifter_brings_in_bits_of_the_previous_word() {
        // Ascending, four bits: the low nibble of the previous word arrives
        // at the top.
        assert_eq!(barrel_shift(0x000A, 0x1234, 4, false), 0xA123);
        // Descending, four bits: the high nibble of the previous word arrives
        // at the bottom.
        assert_eq!(barrel_shift(0xA000, 0x1234, 4, true), 0x234A);
    }

    #[test]
    fn function_generator_follows_the_table_of_common_values() {
        // A few rows of Table 6-1.
        let (a, b, c) = (0xF0F0, 0xCCCC, 0xAAAA);
        assert_eq!(minterms(0xF0, a, b, c), a);
        assert_eq!(minterms(0x0F, a, b, c), !a);
        assert_eq!(minterms(0xCC, a, b, c), b);
        assert_eq!(minterms(0xAA, a, b, c), c);
        assert_eq!(minterms(0xFC, a, b, c), a | b);
        assert_eq!(minterms(0xC0, a, b, c), a & b);
        assert_eq!(minterms(0xCA, a, b, c), (a & b) | (!a & c));
        assert_eq!(minterms(0x00, a, b, c), 0);
        assert_eq!(minterms(0xFF, a, b, c), 0xFFFF);
    }

    #[test]
    fn fill_reproduces_the_example_of_the_manual() {
        // "Area Fill Mode": the pattern 00100100-00011000.
        let mut carry = false;
        assert_eq!(fill(0x2418, &mut carry, false), 0x3C18);
        assert!(!carry);
        assert_eq!(fill(0x2418, &mut carry, true), 0x1C08);
        let mut carry = true;
        assert_eq!(fill(0x2418, &mut carry, false), 0xE7FF);
        assert!(carry);
        assert_eq!(fill(0x2418, &mut carry, true), 0xE3F7);
    }
}
