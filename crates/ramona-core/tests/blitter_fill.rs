//! Area fill, worked out by hand from AHRM chapter 6, "Area Fill Mode".

#[path = "blitter_common/mod.rs"]
mod common;

use common::{AreaBlit, Fill, Ram};
use ramona_core::blitter::{Blitter, ChipSet, OCS_POINTER_MASK, register};

/// Copies `rows` rows of `width` words from $100 to $200 in descending mode
/// with the given fill, and returns the destination and the zero flag.
fn fill_copy(
    source: &[u16],
    width: u16,
    fill: Fill,
    fill_carry_in: bool,
    descending: bool,
) -> (Vec<u16>, bool) {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    ram.load(0x100, source);
    let count = source.len() as u32;
    let last = 2 * (count - 1);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        descending,
        fill,
        fill_carry_in,
        a_pointer: if descending { 0x100 + last } else { 0x100 },
        d_pointer: if descending { 0x200 + last } else { 0x200 },
        width_field: width,
        height_field: source.len() as u16 / width,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    blitter.run_to_completion(&mut ram);
    (ram.dump(0x200, source.len()), blitter.zero())
}

#[test]
fn bits_of_bltcon1_for_fill_are_those_of_appendix_a() {
    // Appendix A: EFE is bit 4, IFE bit 3, FCI bit 2, DESC bit 1. (The prose
    // of chapter 6 gives "bit 3" for the carry-in as well as for inclusive
    // fill; the bit table is taken to be right.)
    let blit = AreaBlit {
        fill: Fill::Inclusive,
        fill_carry_in: true,
        descending: true,
        ..AreaBlit::default()
    };
    assert_eq!(blit.bltcon1(), 0b0_1110);
    let blit = AreaBlit {
        fill: Fill::Exclusive,
        descending: true,
        ..AreaBlit::default()
    };
    assert_eq!(blit.bltcon1(), 0b1_0010);
}

#[test]
fn inclusive_fill_of_the_example_pattern() {
    // "For instance, the pattern: 00100100-00011000 filled with inclusive
    // fill, yields: 00111100-00011000".
    let (result, zero) = fill_copy(&[0b0010_0100_0001_1000], 1, Fill::Inclusive, false, true);
    assert_eq!(result, [0b0011_1100_0001_1000]);
    assert!(!zero);
}

#[test]
fn exclusive_fill_of_the_example_pattern() {
    // "with exclusive fill, the result would be 00011100-00001000".
    let (result, _) = fill_copy(&[0b0010_0100_0001_1000], 1, Fill::Exclusive, false, true);
    assert_eq!(result, [0b0001_1100_0000_1000]);
}

#[test]
fn inclusive_fill_of_the_example_pattern_with_carry_in() {
    // "There is another bit [...] that forces the area 'outside' the lines
    // be filled; for the above example, with inclusive fill, the output
    // would be 11100111-11111111".
    let (result, _) = fill_copy(&[0b0010_0100_0001_1000], 1, Fill::Inclusive, true, true);
    assert_eq!(result, [0b1110_0111_1111_1111]);
}

#[test]
fn exclusive_fill_of_the_example_pattern_with_carry_in() {
    // "with exclusive fill, the output would be 11100011-11110111".
    let (result, _) = fill_copy(&[0b0010_0100_0001_1000], 1, Fill::Exclusive, true, true);
    assert_eq!(result, [0b1110_0011_1111_0111]);
}

#[test]
fn the_fill_state_is_carried_from_word_to_word_along_a_row() {
    // "This continues for each line until the left edge of the blit is
    // reached". One edge in the right word, one in the left word.
    let row = [0b0000_0001_0000_0000, 0b0000_0000_0001_0000];
    let (result, _) = fill_copy(&row, 2, Fill::Inclusive, false, true);
    assert_eq!(result, [0b0000_0001_1111_1111, 0b1111_1111_1111_0000]);
    let (result, _) = fill_copy(&row, 2, Fill::Exclusive, false, true);
    assert_eq!(result, [0b0000_0000_1111_1111, 0b1111_1111_1111_0000]);
}

#[test]
fn every_row_starts_with_the_carry_in_bit() {
    // "The blitter uses the fill carry-in bit as the starting fill state
    // beginning at the rightmost edge of each line." The lower row has a
    // single edge, so its fill state is still on at the left edge; the row
    // above must not inherit it.
    let rows = [0x0000, 0x0010];
    let (result, _) = fill_copy(&rows, 1, Fill::Inclusive, false, true);
    assert_eq!(result, [0x0000, 0xFFF0]);
    let (result, _) = fill_copy(&rows, 1, Fill::Inclusive, true, true);
    assert_eq!(result, [0xFFFF, 0x001F]);
}

#[test]
fn an_outline_is_filled_row_by_row() {
    // A diamond drawn with one bit per edge and row, as Figures 6-5 and 6-7
    // show: inclusive fill keeps both edges, exclusive fill drops the left
    // edge and so turns the two-pixel vertex rows into single points.
    let outline = [
        0b0000_0001_1000_0000,
        0b0000_0010_0100_0000,
        0b0000_0100_0010_0000,
        0b0000_0010_0100_0000,
        0b0000_0001_1000_0000,
    ];
    let (result, _) = fill_copy(&outline, 1, Fill::Inclusive, false, true);
    assert_eq!(
        result,
        [
            0b0000_0001_1000_0000,
            0b0000_0011_1100_0000,
            0b0000_0111_1110_0000,
            0b0000_0011_1100_0000,
            0b0000_0001_1000_0000,
        ]
    );
    let (result, _) = fill_copy(&outline, 1, Fill::Exclusive, false, true);
    assert_eq!(
        result,
        [
            0b0000_0000_1000_0000,
            0b0000_0001_1100_0000,
            0b0000_0011_1110_0000,
            0b0000_0001_1100_0000,
            0b0000_0000_1000_0000,
        ]
    );
}

#[test]
fn the_zero_flag_looks_at_the_filled_result() {
    // "The order of operations in the blitter is masking, shifting, logical
    // combination of sources, area fill, and zero flag setting."
    let (result, zero) = fill_copy(&[0x0000], 1, Fill::Inclusive, true, true);
    assert_eq!(result, [0xFFFF]);
    assert!(!zero);
    // Exclusive fill of two neighbouring edge bits with nothing between
    // them leaves one bit; of an empty row, nothing.
    let (result, zero) = fill_copy(&[0x0000], 1, Fill::Exclusive, false, true);
    assert_eq!(result, [0x0000]);
    assert!(zero);
}

#[test]
fn fill_works_on_the_result_of_the_logic_function() {
    // "Use a standard copy blit (or any other blit, as area fills take place
    // after all shifts, masks and logical combination of sources)." Two
    // outlines, one edge each, are combined with "A or B" and filled.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    ram.load(0x100, &[0x0400]);
    ram.load(0x180, &[0x0040]);
    let blit = AreaBlit {
        use_a: true,
        use_b: true,
        use_d: true,
        minterm: 0xFC,
        descending: true,
        fill: Fill::Inclusive,
        a_pointer: 0x100,
        b_pointer: 0x180,
        d_pointer: 0x200,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 1), [0x07C0]);
}

#[test]
fn chosen_behaviour_fill_in_ascending_mode_carries_to_the_word_on_the_right() {
    // Not in the manual, which only says "Area fill only works correctly in
    // descending mode" (marked UNDOCUMENTED in the blitter): each word is
    // still filled from its right end, and the state goes to the word
    // fetched next, which now lies to the right.
    let row = [0b0000_0001_0000_0000, 0b0000_0000_0001_0000];
    let (result, _) = fill_copy(&row, 2, Fill::Inclusive, false, false);
    assert_eq!(result, [0b1111_1111_0000_0000, 0b0000_0000_0001_1111]);
}

#[test]
fn chosen_behaviour_exclusive_fill_wins_when_both_enable_bits_are_set() {
    // Not in the manual (marked UNDOCUMENTED in the blitter).
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    ram.load(0x100, &[0b0010_0100_0001_1000]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        descending: true,
        a_pointer: 0x100,
        d_pointer: 0x200,
        ..AreaBlit::default()
    };
    blit.write_setup(&mut blitter);
    blitter.write_register(register::BLTCON1, 0x001A); // EFE, IFE, DESC
    blitter.write_register(register::BLTSIZE, blit.bltsize());
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 1), [0b0001_1100_0000_1000]);
}
