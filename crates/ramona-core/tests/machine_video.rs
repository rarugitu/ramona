//! The picture: what programs put on the screen, found in the frame buffer
//! at the rows and columns that the beam positions give.
//!
//! Column `x` of the frame buffer is the low-resolution position
//! `$69 + x / 2` in the units of DIWSTRT and SPRxPOS, and row `y` is raster
//! line `29 + y` (see `machine::video`).

mod common;
mod machine_common;

use ramona_core::machine::{BYTES_PER_PIXEL, FRAME_HEIGHT, FRAME_WIDTH, Machine};

use common::asm::{BTST, bit_static, lea, move_, moveq};
use common::{Ea, Sz};
use machine_common::{Asm, a500_with, pixel, poke_words, reg, rgb, run_to};

/// The column of a low-resolution position.
const fn column(position: usize) -> usize {
    2 * (position - 0x69)
}

/// The row of a raster line.
const fn row(line: usize) -> usize {
    line - 29
}

/// Where the tests keep their Copper list, bit-plane and sprites.
const COPPER: u32 = 0x400;
const PLANE: u32 = 0x2000;
const SPRITE: u32 = 0x6000;
const NO_SPRITE: u32 = 0x6100;
/// Bytes per row of a low-resolution bit-plane.
const ROW_BYTES: u32 = 40;

/// A machine with a 320 by 256 low-resolution display of one bit-plane at
/// [`PLANE`] in the normal display window, the Copper list `list` (after
/// the two MOVEs that reload the bit-plane pointer) and the DMA channels
/// `dma` besides bit-planes and Copper. `more` adds to the program before
/// the display is switched on. The program ends in a loop; the result is
/// the machine in that loop.
fn display(list: &[u16], dma: u16, more: impl FnOnce(&mut Asm)) -> Machine {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(reg::DDFSTRT, 0x0038);
    asm.custom(reg::DDFSTOP, 0x00D0);
    asm.custom(reg::BPLCON0, 0x1200);
    asm.custom(reg::BPLCON1, 0);
    asm.custom(reg::BPLCON2, 0);
    asm.custom(reg::BPL1MOD, 0);
    asm.custom(reg::COLOR00, 0x000);
    asm.custom(reg::COLOR01, 0xFFF);
    more(&mut asm);
    asm.custom_l(reg::COP1LCH, COPPER);
    asm.custom(reg::COPJMP1, 0);
    asm.custom(reg::DMACON, 0x8380 | dma);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    let mut words = vec![
        reg::BPL1PTH,
        (PLANE >> 16) as u16,
        reg::BPL1PTL,
        PLANE as u16,
    ];
    words.extend_from_slice(list);
    words.extend([0xFFFF, 0xFFFE]);
    poke_words(&mut machine, COPPER, &words);
    run_to(&mut machine, end, 100_000);
    machine
}

/// Sets pixel (`x`, `y`) of the bit-plane from the host.
fn plot(machine: &mut Machine, x: u32, y: u32) {
    let at = (PLANE + y * ROW_BYTES + x / 8) as usize;
    machine.chip_memory_mut()[at] |= 0x80 >> (x % 8);
}

const WHITE: u32 = 0xFF_FFFF;
const BLACK: u32 = 0;

#[test]
fn the_frame_buffer_has_its_documented_size() {
    let mut asm = Asm::new();
    asm.halt();
    let machine = a500_with(&asm);
    assert_eq!((FRAME_WIDTH, FRAME_HEIGHT, BYTES_PER_PIXEL), (736, 284, 4));
    assert_eq!(machine.frame_buffer().len(), 736 * 284 * 4);
    // Before the first field it is black and opaque.
    assert!(
        machine
            .frame_buffer()
            .chunks(4)
            .all(|p| p == [0, 0, 0, 255])
    );
    assert!(!machine.long_frame());
    assert!(!machine.interlace());
}

#[test]
fn a_background_colour_fills_every_line_after_vertical_blanking() {
    let mut asm = Asm::new();
    asm.custom(reg::COLOR00, 0x0F84);
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.run_frame();
    machine.run_frame();
    let colour = rgb(0xF84);
    assert_eq!(colour, 0xFF_8844);
    // Lines 29 to 311 of a field of 312 lines.
    for y in 0..FRAME_HEIGHT - 1 {
        for x in 0..FRAME_WIDTH {
            assert_eq!(pixel(&machine, x, y), colour, "({x}, {y})");
        }
    }
    // Line 312 is only there in a long field.
    for x in 0..FRAME_WIDTH {
        assert_eq!(pixel(&machine, x, FRAME_HEIGHT - 1), BLACK);
    }
    assert!(!machine.long_frame());
    assert!(!machine.interlace());
}

#[test]
fn interlace_alternates_long_and_short_fields() {
    let mut asm = Asm::new();
    asm.custom(reg::COLOR00, 0x0F00);
    asm.custom(reg::BPLCON0, 0x0204);
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.run_frame();
    machine.run_frame();
    let mut long_fields = 0;
    let mut previous = None;
    for _ in 0..6 {
        let start = machine.clock();
        machine.run_frame();
        assert!(machine.interlace());
        let long = machine.long_frame();
        assert_ne!(previous, Some(long), "the fields alternate");
        previous = Some(long);
        long_fields += u32::from(long);
        // The long field has line 312, the short one has not.
        let last = pixel(&machine, 300, FRAME_HEIGHT - 1);
        assert_eq!(last, if long { 0xFF_0000 } else { BLACK });
        assert_eq!(pixel(&machine, 300, FRAME_HEIGHT - 2), 0xFF_0000);
        let lines = (machine.clock() - start + 227) / (2 * 227);
        assert_eq!(lines, if long { 313 } else { 312 });
    }
    assert_eq!(long_fields, 3);
}

#[test]
fn copper_colour_bands_begin_at_their_lines() {
    // WAIT for the start of lines 100, 150 and 200, each followed by a
    // MOVE to COLOR00.
    let list = [
        reg::COLOR00,
        0x0111,
        100 << 8 | 0x01,
        0xFFFE,
        reg::COLOR00,
        0x0F00,
        150 << 8 | 0x01,
        0xFFFE,
        reg::COLOR00,
        0x00F0,
        200 << 8 | 0x01,
        0xFFFE,
        reg::COLOR00,
        0x000F,
    ];
    let mut machine = display(&list, 0, |_| {});
    machine.run_frame();
    machine.run_frame();
    let colour_of_line = |line: usize| match line {
        0..100 => rgb(0x111),
        100..150 => rgb(0xF00),
        150..200 => rgb(0x0F0),
        _ => rgb(0x00F),
    };
    for line in 29..312 {
        let expected = colour_of_line(line);
        // The picture line begins at horizontal count $39, long after the
        // Copper has made its move at the start of the raster line.
        for x in [0, 1, 47, 48, 367, 687, 688, 695] {
            assert_eq!(
                pixel(&machine, x, row(line)),
                expected,
                "line {line}, column {x}"
            );
        }
        // Its right end is drawn while the horizontal count is already in
        // the next raster line, $00 to $0D. The Copper's move there is at
        // count $04 (one slot to wake up, two to fetch the MOVE), which is
        // column 4 * ($04 + 227 - $39) of the line above.
        if line < 311 {
            let next = colour_of_line(line + 1);
            for x in [696, 697, FRAME_WIDTH - 1] {
                assert_eq!(
                    pixel(&machine, x, row(line)),
                    next,
                    "line {line}, column {x}"
                );
            }
        }
    }
}

#[test]
fn a_copper_move_in_the_middle_of_a_line_shows_at_its_column() {
    // WAIT for horizontal count $80 of line 120, then COLOR00 = white;
    // black again at the start of line 121.
    let list = [
        120 << 8 | 0x81,
        0xFFFE,
        reg::COLOR00,
        0x0FFF,
        121 << 8 | 0x01,
        0xFFFE,
        reg::COLOR00,
        0x0000,
    ];
    let mut machine = display(&list, 0, |_| {});
    machine.run_frame();
    machine.run_frame();
    let y = row(120);
    let first_white = (0..FRAME_WIDTH)
        .find(|&x| pixel(&machine, x, y) == WHITE)
        .expect("a white pixel");
    // The WAIT is over at count $80; the Copper wakes up in one slot and
    // fetches the two words of the MOVE in the next two slots it can have
    // (HRM chapter 2): the write is at count $84 at the earliest and $88
    // at the latest. The four pixels of count h are columns 4 * (h - $39).
    let earliest = 4 * (0x84 - 0x39);
    let latest = 4 * (0x88 - 0x39);
    assert!((earliest..=latest).contains(&first_white), "{first_white}");
    assert_eq!(first_white % 4, 0);
    // White up to the move at the start of line 121, which is in the last
    // columns of this picture line.
    for x in 0..FRAME_WIDTH {
        let expected = if x < first_white || x >= 696 {
            BLACK
        } else {
            WHITE
        };
        assert_eq!(pixel(&machine, x, y), expected, "column {x}");
    }
    assert_eq!(pixel(&machine, 0, y + 1), BLACK);
    assert_eq!(pixel(&machine, 300, y - 1), BLACK);
}

#[test]
fn a_bitplane_pattern_appears_at_the_display_window() {
    let mut machine = display(&[], 0, |_| {});
    // A diagonal: pixel (n, n) for the 256 rows; and the four corners.
    for n in 0..256 {
        plot(&mut machine, n, n);
    }
    plot(&mut machine, 319, 0);
    plot(&mut machine, 0, 255);
    plot(&mut machine, 319, 255);
    machine.run_frame();
    machine.run_frame();
    // The display window begins at position $81 of line $2C: column 48,
    // row 15. A low-resolution pixel is two columns wide.
    assert_eq!((column(0x81), row(0x2C)), (48, 15));
    let lit = |machine: &Machine, x: usize, y: usize| {
        let left = pixel(machine, column(0x81) + 2 * x, row(0x2C) + y);
        let right = pixel(machine, column(0x81) + 2 * x + 1, row(0x2C) + y);
        assert_eq!(left, right, "both halves of pixel ({x}, {y})");
        assert!(left == WHITE || left == BLACK);
        left == WHITE
    };
    for y in 0..256 {
        for x in 0..320 {
            let expected = x == y || ((x == 0 || x == 319) && (y == 0 || y == 255));
            assert_eq!(lit(&machine, x, y), expected, "pixel ({x}, {y})");
        }
    }
    // Around the window there is border.
    for y in 0..FRAME_HEIGHT - 1 {
        for x in 0..FRAME_WIDTH {
            let inside = (48..688).contains(&x) && (15..271).contains(&y);
            if !inside {
                assert_eq!(pixel(&machine, x, y), BLACK, "({x}, {y})");
            }
        }
    }
}

#[test]
fn a_sprite_appears_at_its_position() {
    // Sprite 0, eight lines high at line $50, position $90, colour 1 of
    // its pair (COLOR17). The other seven sprites get an empty list.
    let vstart = 0x50u16;
    let vstop = 0x58u16;
    let hstart = 0x90u16;
    let mut list = Vec::new();
    for sprite in 0..8u16 {
        let address = if sprite == 0 { SPRITE } else { NO_SPRITE };
        list.extend([
            reg::SPR0PTH + 4 * sprite,
            (address >> 16) as u16,
            reg::SPR0PTL + 4 * sprite,
            address as u16,
        ]);
    }
    let mut machine = display(&list, 0x0020, |asm| {
        asm.custom(reg::COLOR17, 0x0F0);
    });
    let mut data = vec![vstart << 8 | hstart >> 1, vstop << 8 | (hstart & 1)];
    for _ in 0..8 {
        data.extend([0xFFFF, 0x0000]);
    }
    data.extend([0, 0]);
    poke_words(&mut machine, SPRITE, &data);
    poke_words(&mut machine, NO_SPRITE, &[0, 0]);
    machine.run_frame();
    machine.run_frame();
    machine.run_frame();
    let green = rgb(0x0F0);
    let left = column(usize::from(hstart));
    let top = row(usize::from(vstart));
    assert_eq!((left, top), (78, 51));
    for y in 0..FRAME_HEIGHT - 1 {
        for x in 0..FRAME_WIDTH {
            let inside = (left..left + 32).contains(&x) && (top..top + 8).contains(&y);
            let expected = if inside { green } else { BLACK };
            assert_eq!(pixel(&machine, x, y), expected, "({x}, {y})");
        }
    }
}

/// The right edge of the picture on an NTSC machine, where every other line
/// is a colour clock longer: the display window has the same width in all
/// lines, and a sprite at the edge the same place.
#[test]
fn long_and_short_ntsc_lines_have_the_same_right_edge() {
    /// The first line after vertical blanking (HRM Table 3-13).
    const TOP: usize = 21;
    let machine = |diwstop: u16, hstart: u16| {
        let mut asm = Asm::new();
        asm.boot();
        asm.custom(reg::DIWSTRT, 0x2C81);
        asm.custom(reg::DIWSTOP, diwstop);
        asm.custom(reg::DDFSTRT, 0x0038);
        // One word more than the window shows.
        asm.custom(reg::DDFSTOP, 0x00D8);
        asm.custom(reg::BPLCON0, 0x1200);
        asm.custom(reg::BPLCON2, 0x0024);
        asm.custom(reg::COLOR01, 0xFFF);
        asm.custom(reg::COLOR17, 0x0F0);
        asm.custom_l(reg::COP1LCH, COPPER);
        asm.custom(reg::COPJMP1, 0);
        asm.custom(reg::DMACON, 0x83A0);
        let end = asm.here();
        asm.halt();
        let config = ramona_core::machine::MachineConfig {
            video: ramona_core::agnus::VideoStandard::Ntsc,
            ..ramona_core::machine::MachineConfig::a500()
        };
        let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
        // The fetch runs over plane data that are all ones.
        machine.chip_memory_mut()[PLANE as usize..PLANE as usize + 0x4000].fill(0xFF);
        let mut words = vec![reg::BPL1PTH, 0, reg::BPL1PTL, PLANE as u16];
        for sprite in 0..8u16 {
            let address = if sprite == 0 { SPRITE } else { NO_SPRITE };
            words.extend([reg::SPR0PTH + 4 * sprite, 0]);
            words.extend([reg::SPR0PTL + 4 * sprite, address as u16]);
        }
        words.extend([0xFFFF, 0xFFFE]);
        poke_words(&mut machine, COPPER, &words);
        let mut data = vec![0x50 << 8 | hstart >> 1, 0x60 << 8 | (hstart & 1)];
        data.extend([0xFFFF, 0x0000].repeat(16));
        data.extend([0, 0]);
        poke_words(&mut machine, SPRITE, &data);
        poke_words(&mut machine, NO_SPRITE, &[0, 0]);
        run_to(&mut machine, end, 100_000);
        for _ in 0..3 {
            machine.run_frame();
        }
        machine
    };
    // The normal window: 320 pixels.
    let normal = machine(0xF4C1, 0x90);
    for line in 0x2C..0xF4 {
        for x in 0..FRAME_WIDTH {
            let lit = pixel(&normal, x, line - TOP) != BLACK;
            assert_eq!(lit, (48..688).contains(&x), "line {line:#X}, column {x}");
        }
    }
    // A saved state knows after which kind of line it was made.
    let mut saved = normal.clone();
    for _ in 0..4 {
        saved.run_clocks(455);
        let state = saved.save_state();
        let loaded = Machine::from_state(&state, saved.rom().to_vec(), &[]).expect("a state");
        assert!(loaded == saved);
    }
    // A window up to position 453, the last one of a short line, and a
    // sprite at its edge.
    let green = rgb(0x0F0);
    let end = column(454);
    for hstart in 440..=453 {
        let wide = machine(0xF4C6, hstart);
        let left = column(usize::from(hstart));
        for line in 0x50..0x60 {
            for x in 688..FRAME_WIDTH {
                let shown = pixel(&wide, x, line - TOP) == green;
                assert_eq!(
                    shown,
                    (left..end.min(left + 32)).contains(&x),
                    "sprite at {hstart}, line {line:#X}, column {x}"
                );
            }
        }
    }
}

#[test]
fn a_blitter_fill_shows_on_the_screen() {
    // The program draws an outline with the processor: in rows 16 to 31,
    // pixels 40 and 79. Then an inclusive fill (BLTCON1: IFE, descending)
    // of words 2 to 4 of those rows fills what lies between.
    let first_row = 16u32;
    let rows = 16u32;
    let words = 3u32;
    let first_word = PLANE + first_row * ROW_BYTES + 4;
    let last_word = PLANE + (first_row + rows - 1) * ROW_BYTES + 2 * (2 + words - 1);
    let mut machine = display(&[], 0x0040, |asm| {
        asm.put(lea(Ea::AbsL(first_word), 0));
        asm.put(moveq(rows as i8 - 1, 0));
        let top = asm.here();
        asm.put(move_(Sz::W, Ea::Imm(0x0080), Ea::Ind(0))); // pixel 40
        asm.put(move_(Sz::W, Ea::Imm(0x0001), Ea::Disp(0, 4))); // pixel 79
        asm.put(lea(Ea::Disp(0, ROW_BYTES as i16), 0));
        asm.dbra(0, top);
        asm.custom(reg::BLTCON0, 0x09F0); // D = A
        asm.custom(reg::BLTCON1, 0x000A);
        asm.custom(reg::BLTAFWM, 0xFFFF);
        asm.custom(reg::BLTALWM, 0xFFFF);
        asm.custom_l(reg::BLTAPTH, last_word);
        asm.custom_l(reg::BLTDPTH, last_word);
        asm.custom(reg::BLTAMOD, (ROW_BYTES - 2 * words) as u16);
        asm.custom(reg::BLTDMOD, (ROW_BYTES - 2 * words) as u16);
        asm.custom(reg::DMACON, 0x8240);
        asm.custom(reg::BLTSIZE, (rows << 6 | words) as u16);
        let wait = asm.here();
        asm.put(bit_static(
            BTST,
            6,
            Ea::AbsL(machine_common::CUSTOM + u32::from(reg::DMACONR)),
        ));
        asm.branch(machine_common::cc::NE, wait);
    });
    assert!(!machine.blitter().busy());
    machine.run_frame();
    machine.run_frame();
    for y in 0..256usize {
        for x in 0..320usize {
            let filled = (16..32).contains(&y) && (40..=79).contains(&x);
            let colour = pixel(&machine, column(0x81) + 2 * x, row(0x2C) + y);
            assert_eq!(
                colour,
                if filled { WHITE } else { BLACK },
                "pixel ({x}, {y})"
            );
        }
    }
}

#[test]
fn programmed_ecs_lines_shorter_than_the_picture_do_no_harm() {
    // An A500 Plus whose program sets the beam counters to lines of 49
    // colour clocks (HTOTAL = $30) and fields of 101 lines (VTOTAL = 100)
    // with BEAMCON0 VARBEAMEN (HRM Appendix C). No line reaches count $39,
    // the left edge of the frame buffer.
    let mut asm = Asm::new();
    asm.custom(reg::COLOR00, 0x0FFF);
    asm.custom(0x1C0, 0x0030);
    asm.custom(0x1C8, 100);
    asm.custom(0x1DC, 0x00A0);
    asm.halt();
    let config = ramona_core::machine::MachineConfig::a500_plus();
    let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
    for _ in 0..5 {
        let start = machine.clock();
        assert!(machine.run_frame());
        // 101 lines of 49 colour clocks, to within an instruction.
        assert!((machine.clock() - start).abs_diff(101 * 49 * 2) < 20);
    }
    // All that is stored of such a line is what the buffer takes for the
    // right end of a picture line, the counts up to $0D of the next line:
    // 49 colour clocks to the left of them is at most column 23.
    for y in 0..FRAME_HEIGHT {
        for x in 24..FRAME_WIDTH {
            assert_eq!(pixel(&machine, x, y), BLACK, "({x}, {y})");
        }
    }
    // The same registers do nothing on an A500.
    let mut machine = a500_with(&asm);
    machine.run_frame();
    let start = machine.clock();
    machine.run_frame();
    assert!((machine.clock() - start).abs_diff(312 * 227 * 2) < 20);
    assert_eq!(pixel(&machine, 300, 100), WHITE);
}
