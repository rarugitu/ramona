//! Area blits worked out by hand from the text and the examples of the
//! "Amiga Hardware Reference Manual" (AHRM), chapter 6.

#[path = "blitter_common/mod.rs"]
mod common;

use common::{AreaBlit, Ram, write_pointer};
use ramona_core::blitter::{Blitter, Channel, ChipSet, OCS_POINTER_MASK, register};

fn machine() -> (Blitter, Ram) {
    (
        Blitter::new(ChipSet::Ocs),
        Ram::new(0x1000, OCS_POINTER_MASK),
    )
}

fn run(blit: &AreaBlit, blitter: &mut Blitter, ram: &mut Ram) {
    blit.start(blitter);
    blitter.run_to_completion(ram);
}

#[test]
fn copy_from_a_to_d() {
    // "From Table 6-1 [...] the standard copy function": D = A, LF $F0.
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x1111, 0x2222, 0x3333, 0x4444]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        minterm: 0xF0,
        a_pointer: 0x100,
        d_pointer: 0x200,
        width_field: 2,
        height_field: 2,
        ..AreaBlit::default()
    };
    assert_eq!(blit.bltcon0(), 0x09F0);
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(ram.dump(0x200, 4), [0x1111, 0x2222, 0x3333, 0x4444]);
    assert_eq!(ram.dump(0x100, 4), [0x1111, 0x2222, 0x3333, 0x4444]);
    assert_eq!(ram.dump(0x208, 1), [0]);
    assert!(!blitter.zero());
    assert_eq!(blitter.pointer(Channel::A), 0x108);
    assert_eq!(blitter.pointer(Channel::D), 0x208);
}

#[test]
fn clear_memory_as_in_the_clearmem_example() {
    // The ClearMem example: only the destination enabled, function zero,
    // modulo zero, height 1 and width n. "When each of the blits is
    // finished, the pointer in the blitter is pointing to the next word to
    // be blitted", so the next blit carries on without a new pointer.
    let (mut blitter, mut ram) = machine();
    ram.load(0x300, &[0xFFFF; 12]);
    write_pointer(&mut blitter, register::BLTDPTH, 0x302);
    blitter.write_register(register::BLTDMOD, 0);
    blitter.write_register(register::BLTCON1, 0);
    blitter.write_register(register::BLTCON0, 0x0100);
    blitter.write_register(register::BLTSIZE, 0x0040 | 3);
    blitter.run_to_completion(&mut ram);
    assert_eq!(
        ram.dump(0x300, 12),
        [
            0xFFFF, 0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF
        ]
    );
    assert!(blitter.zero());
    assert_eq!(blitter.pointer(Channel::D), 0x308);

    // Two rows of two words follow on.
    blitter.write_register(register::BLTSIZE, (2 << 6) | 2);
    blitter.run_to_completion(&mut ram);
    assert_eq!(
        ram.dump(0x300, 12),
        [0xFFFF, 0, 0, 0, 0, 0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF]
    );
    assert_eq!(blitter.pointer(Channel::D), 0x310);
}

#[test]
fn cookie_cut_with_a_fetched_mask() {
    // "Function Generator": the car example. A fetches the mask, B the car,
    // C the background; D = AB + (not A)C, LF $CA.
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x0FF0]); // mask
    ram.load(0x200, &[0xAAAA]); // car
    ram.load(0x300, &[0x1234]); // background
    let blit = AreaBlit {
        use_a: true,
        use_b: true,
        use_c: true,
        use_d: true,
        minterm: 0xCA,
        a_pointer: 0x100,
        b_pointer: 0x200,
        c_pointer: 0x300,
        d_pointer: 0x300,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    // Inside the mask the car: $0AA0. Outside the background: $1004.
    assert_eq!(ram.dump(0x300, 1), [0x1AA4]);
}

/// The example of Figure 6-4, "Extracting a Range of Columns": a rectangle
/// 23 pixels wide, at the left edge of a bitmap two words wide, is put at
/// pixel position 5 of a screen without disturbing anything else. Two rows,
/// in a screen 40 bytes wide.
fn extract_columns(a_shift: u16, first_word_mask: u16, last_word_mask: u16) {
    let (mut blitter, mut ram) = machine();
    // Source: 23 pixels 1010...1, then nine pixels that are not part of the
    // rectangle and must not show up (set to one here).
    ram.load(0x100, &[0xAAAA, 0xAAFF, 0xAAAA, 0xAAFF]);
    // Screen: the pattern 0000 1111 1111 0000 in every word.
    ram.load(0x400, &[0x0FF0; 60]);
    let blit = AreaBlit {
        use_b: true,
        use_c: true,
        use_d: true,
        minterm: 0xCA,
        a_shift,
        b_shift: 5,
        first_word_mask,
        last_word_mask,
        a_data: 0xFFFF,
        b_pointer: 0x100,
        c_pointer: 0x400,
        d_pointer: 0x400,
        c_modulo: 36,
        d_modulo: 36,
        width_field: 2,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    // Row by hand: five pixels of the screen (00001), then 10101010101
    // fills the first word: 0000 1101 0101 0101. The second word holds the
    // other twelve pixels 010101010101 and four pixels of the screen (0000):
    // 0101 0101 0101 0000. The nine extra source pixels would show as ones
    // in those four places, and in the first five of the second row.
    let mut expected = [0x0FF0; 60];
    expected[0] = 0x0D55;
    expected[1] = 0x5550;
    expected[20] = 0x0D55;
    expected[21] = 0x5550;
    assert_eq!(ram.dump(0x400, 60), expected);
}

#[test]
fn extracting_a_range_of_columns_with_masks_for_the_destination() {
    // "We preload the A data register with $FFFF (all ones), and use a first
    // word mask with the most significant five bits set to zero ($07FF) and
    // a last word mask with the least significant four bits set to zero
    // ($FFF0)."
    extract_columns(0, 0x07FF, 0xFFF0);
}

#[test]
fn extracting_a_range_of_columns_with_a_shifted_mask() {
    // "An alternative but more subtle way of accomplishing the same thing is
    // to use an A shift of five, a first word mask of all ones, and a last
    // word mask with the rightmost nine bits set to zero."
    extract_columns(5, 0xFFFF, 0xFE00);
}

#[test]
fn shift_carries_bits_across_words_and_rows() {
    // "Shifts and Masks": "a blit that is three words wide, two words high,
    // and we are using a shift of 4 bits [...] a straight copy from A to D".
    // Zeros come in only for the first word of the first row; every other
    // word gets the four bits shifted out of the word before it.
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x1234, 0x5678, 0x9ABC, 0xDEF0, 0x1357, 0x9BDF]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_shift: 4,
        a_pointer: 0x100,
        d_pointer: 0x200,
        width_field: 3,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x200, 6),
        [0x0123, 0x4567, 0x89AB, 0xCDEF, 0x0135, 0x79BD]
    );
}

#[test]
fn descending_mode_shifts_to_the_left() {
    // "Descending Mode": pointers start at the last word and go down, and
    // "shifts are then towards the left".
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x1234, 0x5678, 0x9ABC, 0xDEF0, 0x1357, 0x9BDF]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_shift: 4,
        descending: true,
        a_pointer: 0x10A,
        d_pointer: 0x20A,
        width_field: 3,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x200, 6),
        [0x2345, 0x6789, 0xABCD, 0xEF01, 0x3579, 0xBDF0]
    );
    assert_eq!(blitter.pointer(Channel::A), 0x0FE);
    assert_eq!(blitter.pointer(Channel::D), 0x1FE);
}

#[test]
fn b_has_a_shifter_of_its_own() {
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0xF000, 0x000F]);
    ram.load(0x180, &[0xF000, 0x000F]);
    let blit = AreaBlit {
        use_a: true,
        use_b: true,
        use_d: true,
        minterm: 0xFC, // D = A + B
        a_shift: 4,
        b_shift: 8,
        a_pointer: 0x100,
        b_pointer: 0x180,
        d_pointer: 0x200,
        width_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    // A shifted by 4: $0F00 $0000 (the last four bits fall off the end).
    // B shifted by 8: $00F0 $0000.
    assert_eq!(ram.dump(0x200, 2), [0x0FF0, 0x0000]);
}

/// Three rows of two words at word 0, to be moved one row down, where they
/// overlap themselves.
const ROWS: [u16; 6] = [0x0101, 0x0202, 0x0303, 0x0404, 0x0505, 0x0606];

#[test]
fn moving_a_block_down_needs_descending_mode() {
    // "Descending Mode": "If we want to move an image one row down (towards
    // increasing addresses) [...] we overwrite the second row before we get
    // a chance to copy it!"
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &ROWS);
    let ascending = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x100,
        d_pointer: 0x104,
        width_field: 2,
        height_field: 3,
        ..AreaBlit::default()
    };
    run(&ascending, &mut blitter, &mut ram);
    // The first row is copied onto the second before the second is read,
    // and so on down: the first row ends up everywhere.
    assert_eq!(
        ram.dump(0x100, 8),
        [
            0x0101, 0x0202, 0x0101, 0x0202, 0x0101, 0x0202, 0x0101, 0x0202
        ]
    );

    // "Thus, for a standard memory copy, the only difference in blitter
    // setup [...] is to initialize the address pointer registers to point to
    // the last word in a block."
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &ROWS);
    let descending = AreaBlit {
        descending: true,
        a_pointer: 0x10A,
        d_pointer: 0x10E,
        ..ascending
    };
    run(&descending, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x100, 8),
        [
            0x0101, 0x0202, 0x0101, 0x0202, 0x0303, 0x0404, 0x0505, 0x0606
        ]
    );
}

#[test]
fn the_pipeline_allows_a_move_of_one_word_to_the_right_in_ascending_mode() {
    // "Pipeline Register": "the first two sets of sources are fetched before
    // the first destination is written. This allows you to shift a bitmap up
    // to one word to the right using ascending mode".
    for use_b in [false, true] {
        let (mut blitter, mut ram) = machine();
        ram.load(0x100, &ROWS);
        let blit = AreaBlit {
            use_a: !use_b,
            use_b,
            use_d: true,
            minterm: if use_b { 0xCC } else { 0xF0 },
            a_pointer: 0x100,
            b_pointer: 0x100,
            d_pointer: 0x102,
            width_field: 6,
            ..AreaBlit::default()
        };
        run(&blit, &mut blitter, &mut ram);
        assert_eq!(
            ram.dump(0x100, 7),
            [0x0101, 0x0101, 0x0202, 0x0303, 0x0404, 0x0505, 0x0606]
        );
    }
}

#[test]
fn both_masks_apply_to_a_row_of_one_word() {
    // "If the width of the row is a single word, both masks are applied
    // simultaneously."
    let (mut blitter, mut ram) = machine();
    let blit = AreaBlit {
        use_d: true,
        a_data: 0xFFFF,
        first_word_mask: 0xFF00,
        last_word_mask: 0x0FF0,
        d_pointer: 0x200,
        width_field: 1,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(ram.dump(0x200, 2), [0x0F00, 0x0F00]);
}

#[test]
fn masks_apply_to_the_first_and_last_word_of_every_row() {
    let (mut blitter, mut ram) = machine();
    let blit = AreaBlit {
        use_d: true,
        a_data: 0xFFFF,
        first_word_mask: 0x00FF,
        last_word_mask: 0xFF00,
        d_pointer: 0x200,
        width_field: 3,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x200, 6),
        [0x00FF, 0xFFFF, 0xFF00, 0x00FF, 0xFFFF, 0xFF00]
    );

    // "Descending Mode": "the first word mask masks the last word in a row
    // (which is still the first word fetched), and the last word mask masks
    // the first word in a row."
    let (mut blitter, mut ram) = machine();
    let blit = AreaBlit {
        descending: true,
        d_pointer: 0x20A,
        ..blit
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x200, 6),
        [0xFF00, 0xFFFF, 0x00FF, 0xFF00, 0xFFFF, 0x00FF]
    );
}

#[test]
fn modulo_skips_the_rest_of_the_bitplane() {
    // Figure 6-2: a bitmap 40 bytes wide, a section that starts at row 13,
    // byte 12 and is 10 bytes wide. BLTxPTR = address + (40 * 13) + 12,
    // BLTxMOD = 30. Four rows of the section are set to ones.
    let (mut blitter, mut ram) = machine();
    let bitmap = 0x800;
    let blit = AreaBlit {
        use_d: true,
        minterm: 0xFF,
        d_pointer: bitmap + 532,
        d_modulo: 30,
        width_field: 5,
        height_field: 4,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    for row in 0..20u32 {
        for word in 0..20u32 {
            let inside = (13..17).contains(&row) && (6..11).contains(&word);
            let expected = if inside { 0xFFFF } else { 0 };
            assert_eq!(
                ram.peek(bitmap + row * 40 + word * 2),
                expected,
                "row {row}, word {word}"
            );
        }
    }
    // "After the blitter is finished, it will contain the last data address
    // (plus increment and modulo)" (appendix A, BLTxPTH).
    assert_eq!(blitter.pointer(Channel::D), bitmap + 532 + 4 * 40);
}

#[test]
fn a_negative_modulo_repeats_a_row() {
    // "Negative modulos can be useful in a variety of ways, such as
    // repeating a row by setting the modulo to the negative of the width".
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x1234, 0x5678, 0x9999]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x100,
        a_modulo: (-4i16) as u16,
        d_pointer: 0x200,
        width_field: 2,
        height_field: 3,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(
        ram.dump(0x200, 6),
        [0x1234, 0x5678, 0x1234, 0x5678, 0x1234, 0x5678]
    );
    assert_eq!(blitter.pointer(Channel::A), 0x100);
}

#[test]
fn a_disabled_source_supplies_its_data_register() {
    // "When disabled, no memory cycles will be executed for that channel
    // and, for a source channel, the constant value stored in the data
    // register of that channel will be used for each blitter cycle."
    let (mut blitter, mut ram) = machine();
    let blit = AreaBlit {
        use_d: true,
        minterm: 0xAA, // D = C
        c_data: 0xBEEF,
        c_pointer: 0x700,
        d_pointer: 0x200,
        width_field: 3,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert_eq!(ram.dump(0x200, 3), [0xBEEF, 0xBEEF, 0xBEEF]);
    assert_eq!(ram.reads, 0);
    // The pointer of a channel that is off stays where it is.
    assert_eq!(blitter.pointer(Channel::C), 0x700);
}

#[test]
fn nothing_is_written_with_d_disabled_and_the_zero_flag_still_works() {
    // "Zero Flag": the flag tells whether the operation "has resulted in
    // zero bits for all destination bits, even if those destination bits are
    // not written due to the D DMA channel being disabled. This feature is
    // often useful for collision detection, by performing a logical 'and' on
    // two source images to test for overlap."
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0xFF00, 0x0000, 0x00F0, 0x0001]);
    ram.load(0x200, &[0x00FF, 0xFFFF, 0xFF0F, 0xFFFE]);
    let blit = AreaBlit {
        use_a: true,
        use_b: true,
        minterm: 0xC0, // D = AB
        a_pointer: 0x100,
        b_pointer: 0x200,
        d_pointer: 0x300,
        width_field: 2,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    assert!(blitter.zero(), "the images do not overlap");
    assert!(ram.writes.is_empty());
    assert_eq!(blitter.dmaconr_bits(), 0x2000);

    // One common pixel in the last word.
    ram.poke(0x206, 0xFFFF);
    run(&blit, &mut blitter, &mut ram);
    assert!(!blitter.zero(), "the images overlap");
    assert!(ram.writes.is_empty());
    assert_eq!(blitter.dmaconr_bits(), 0x0000);

    // The flag starts afresh with every blit.
    ram.poke(0x206, 0xFFFE);
    run(&blit, &mut blitter, &mut ram);
    assert!(blitter.zero());
}

#[test]
fn a_one_bit_in_any_word_clears_the_zero_flag() {
    for position in 0..6u32 {
        let (mut blitter, mut ram) = machine();
        ram.poke(0x100 + 2 * position, 0x0100);
        let blit = AreaBlit {
            use_a: true,
            use_d: true,
            a_pointer: 0x100,
            d_pointer: 0x200,
            width_field: 3,
            height_field: 2,
            ..AreaBlit::default()
        };
        run(&blit, &mut blitter, &mut ram);
        assert!(!blitter.zero(), "one bit in word {position}");
    }
}

#[test]
fn immediate_b_data_is_shifted_when_it_is_loaded() {
    // The warning at the end of "Shifts and Masks": "if the last person left
    // BSHIFT to be '4', and I load BDATA with '1' and then change BSHIFT to
    // '2', the resulting BDATA that is used is '1<<4', not '1<<2'. The act
    // of loading one of the data registers 'draws' the data through the
    // machine and shifts it." A shift to the left is the shift of
    // descending mode.
    let (mut blitter, mut ram) = machine();
    blitter.write_register(register::BLTCON0, 0x01CC); // D = B, only D on
    blitter.write_register(register::BLTCON1, 0x4002); // BSH = 4, DESC
    blitter.write_register(register::BLTBDAT, 0);
    blitter.write_register(register::BLTBDAT, 1);
    blitter.write_register(register::BLTCON1, 0x2002); // BSH = 2, DESC
    write_pointer(&mut blitter, register::BLTDPTH, 0x200);
    blitter.write_register(register::BLTSIZE, (1 << 6) | 1);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 1), [1 << 4]);

    // The same in ascending mode, where the shift is to the right.
    let (mut blitter, mut ram) = machine();
    blitter.write_register(register::BLTCON0, 0x01CC);
    blitter.write_register(register::BLTCON1, 0x4000); // BSH = 4
    blitter.write_register(register::BLTBDAT, 0);
    blitter.write_register(register::BLTBDAT, 0x0100);
    blitter.write_register(register::BLTCON1, 0x2000); // BSH = 2
    write_pointer(&mut blitter, register::BLTDPTH, 0x200);
    blitter.write_register(register::BLTSIZE, (1 << 6) | 2);
    blitter.run_to_completion(&mut ram);
    // The word stays as it was shifted, for every word of the blit.
    assert_eq!(ram.dump(0x200, 2), [0x0010, 0x0010]);
}

#[test]
fn chosen_behaviour_immediate_b_data_takes_in_bits_of_the_word_loaded_before() {
    // Not in the manual (marked UNDOCUMENTED in the blitter): a word the
    // processor loads into BLTBDAT goes through the shifter like a fetched
    // word, so the bits shifted out of the word loaded before come in.
    let (mut blitter, mut ram) = machine();
    blitter.write_register(register::BLTCON0, 0x01CC);
    blitter.write_register(register::BLTCON1, 0x4000); // BSH = 4
    blitter.write_register(register::BLTBDAT, 0x000F);
    blitter.write_register(register::BLTBDAT, 0x1230);
    write_pointer(&mut blitter, register::BLTDPTH, 0x200);
    blitter.write_register(register::BLTSIZE, (1 << 6) | 1);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 1), [0xF123]);
}

#[test]
fn a_disabled_a_channel_is_masked_and_shifted_word_by_word() {
    // "Disabling a channel simply turns off the memory fetches for that
    // channel; all other operations are still performed, only from a
    // constant value stored in the channel's data register."
    let (mut blitter, mut ram) = machine();
    let blit = AreaBlit {
        use_d: true,
        a_data: 0xFFFF,
        a_shift: 8,
        first_word_mask: 0x0FFF,
        last_word_mask: 0xFFF0,
        d_pointer: 0x200,
        width_field: 3,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    // Masked: 0FFF FFFF FFF0; moved right by eight bits: 000F FFFF FFFF.
    assert_eq!(ram.dump(0x200, 3), [0x000F, 0xFFFF, 0xFFFF]);
}

#[test]
fn the_lowest_bit_of_pointers_and_modulos_is_ignored() {
    // "Blitter Key Points": "The least significant bit of all pointers and
    // modulos is ignored."
    let (mut blitter, mut ram) = machine();
    ram.load(0x100, &[0x1111, 0x2222, 0x3333, 0x4444]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x101,
        a_modulo: 3,
        d_pointer: 0x201,
        d_modulo: 5,
        width_field: 1,
        height_field: 2,
        ..AreaBlit::default()
    };
    run(&blit, &mut blitter, &mut ram);
    // A: words at $100 and $104. D: words at $200 and $206.
    assert_eq!(ram.dump(0x200, 4), [0x1111, 0, 0, 0x3333]);
    assert_eq!(blitter.pointer(Channel::A), 0x108);
    assert_eq!(blitter.pointer(Channel::D), 0x20C);
}
