//! Hand-worked playfield cases: bitplanes to colours, scroll delays, dual
//! playfield, hold-and-modify, extra-half-brite, the display window and
//! colour changes in the middle of a line.
//!
//! The expected values are worked out from the Amiga Hardware Reference
//! Manual (AHRM), chapter 3, and from the position conventions in the
//! documentation of the `denise` module.

#[path = "denise_common/mod.rs"]
mod common;

use common::*;
use ramona_core::denise::registers::*;
use ramona_core::denise::support::{PAL_LINE_PIXELS, TimedWrite, render_line};
use ramona_core::denise::timing::{BITPLANE_OUTPUT_DELAY, POSITION_LAG, position};
use ramona_core::denise::{Config, Denise, Revision, VerticalState};

/// The colour clock in which Agnus writes BPL1DAT for the first word of a
/// normal display: the last one of the fetch unit that starts at DDFSTRT =
/// $38 (low resolution, 8 colour clocks) or $3C (high resolution, 4).
const FIRST_LOAD: u16 = 0x3F;
/// The first position of the normal display window.
const LEFT: usize = 0x81;
/// The first position after the normal display window.
const RIGHT: usize = 0x1C1;

/// Loads of the same six words in every fetch unit of the line, so that the
/// planes are constant across the whole window.
fn constant_planes(words: [u16; 6]) -> Vec<TimedWrite> {
    (0..28)
        .flat_map(|unit| load_planes(7 + 8 * unit, words))
        .collect()
}

#[test]
fn the_manuals_relations_between_data_fetch_clock_and_window_hold() {
    // AHRM Figure 6-9: with a data-fetch start of $38, plane 1 is fetched in
    // $3F (low resolution: the last of 8 slots; high resolution from $3C:
    // the last of 4) and the data is on the screen from colour clock $45.
    assert_eq!(FIRST_LOAD, 0x38 + 7);
    assert_eq!(FIRST_LOAD, 0x3C + 3);
    assert_eq!(2 * (FIRST_LOAD + 6), 2 * FIRST_LOAD + BITPLANE_OUTPUT_DELAY);
    // AHRM chapter 3: $81 / 2 - 8.5 = $38 and $81 / 2 - 4.5 = $3C, so that
    // pixel is position $81, the left edge of the normal window.
    assert_eq!(usize::from(position(0x45, 0)), LEFT);
    assert_eq!(2 * 0x45 - usize::from(POSITION_LAG), LEFT);

    // On the chip, colour clock by colour clock, in both resolutions: a word
    // with only its leftmost bit set, written in $3F, is the first pixel of
    // colour clock $45 and nothing else.
    for bplcon0 in [0x1200, 0x9200] {
        let mut denise = Denise::default();
        denise.write_register(DIWSTRT, 0x2C81);
        denise.write_register(DIWSTOP, 0x2CC1);
        denise.write_register(BPLCON0, bplcon0);
        denise.write_register(color(1), 0x0FFF);
        for h in 0..227 {
            if h == FIRST_LOAD {
                denise.write_register(BPL1DAT, 0x8000);
            }
            let pixels = denise
                .tick(h, VerticalState::DISPLAY)
                .map(|pixel| pixel.rgb);
            let expected = match (h, bplcon0) {
                (0x45, 0x1200) => [0x0FFF, 0x0FFF, 0, 0],
                (0x45, _) => [0x0FFF, 0, 0, 0],
                _ => [0; 4],
            };
            assert_eq!(pixels, expected, "BPLCON0 ${bplcon0:04X}, h ${h:02X}");
        }
    }
}

#[test]
fn one_plane_shows_a_known_word() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.push((FIRST_LOAD, BPL1DAT, 0xA5C3));
    let (_, line) = render(&writes);

    for x in 0..454usize {
        let bit = x.checked_sub(LEFT).filter(|i| *i < 16);
        let set = bit.is_some_and(|i| 0xA5C3u16 & (0x8000 >> i) != 0);
        let expected = if set { palette(1) } else { palette(0) };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }
}

#[test]
fn a_high_resolution_word_is_sixteen_half_width_pixels() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x9200));
    writes.push((FIRST_LOAD, BPL1DAT, 0xA5C3));
    let (_, line) = render(&writes);

    // The first bit is at high-resolution position 4 * $3F + 2 * 3 = 258,
    // which is the first half of low-resolution position $81.
    assert_eq!(258, 2 * LEFT);
    for (q, rgb) in line.iter().enumerate() {
        let bit = q.checked_sub(258).filter(|i| *i < 16);
        let set = bit.is_some_and(|i| 0xA5C3u16 & (0x8000 >> i) != 0);
        let expected = if set { palette(1) } else { palette(0) };
        assert_eq!(*rgb, expected, "high-resolution position {q}");
    }
}

#[test]
fn consecutive_words_join_without_a_gap() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.push((FIRST_LOAD, BPL1DAT, 0xFFFF));
    writes.push((FIRST_LOAD + 8, BPL1DAT, 0x0001));
    writes.push((FIRST_LOAD + 16, BPL1DAT, 0x8000));
    let (_, line) = render(&writes);

    for x in LEFT..LEFT + 16 {
        assert_eq!(lores(&line, x), palette(1), "position {x}");
    }
    for x in LEFT + 16..LEFT + 31 {
        assert_eq!(lores(&line, x), palette(0), "position {x}");
    }
    assert_eq!(lores(&line, LEFT + 31), palette(1));
    assert_eq!(lores(&line, LEFT + 32), palette(1));
    assert_eq!(lores(&line, LEFT + 33), palette(0));
}

#[test]
fn five_planes_select_colour_31_and_the_manuals_sample_colours() {
    // All five planes set: colour 31.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x5200));
    writes.extend(load_planes(FIRST_LOAD, [0xFFFF; 6]));
    let (_, line) = render(&writes);
    for x in LEFT..LEFT + 16 {
        assert_eq!(lores(&line, x), palette(31), "position {x}");
    }
    assert_eq!(lores(&line, LEFT - 1), palette(0));
    assert_eq!(lores(&line, LEFT + 16), palette(0));

    // AHRM Figure 3-4, "Significance of bitplane data in selecting colors":
    // the sample data for four pixels gives COLOR6, COLOR11, COLOR18 and
    // COLOR28, plane 5 being the most significant bit.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x5200));
    writes.extend(load_planes(
        FIRST_LOAD,
        [
            0b0010 << 12, // plane 1
            0b0111 << 12, // plane 2
            0b1001 << 12, // plane 3
            0b1010 << 12, // plane 4
            0b1100 << 12, // plane 5
            0,
        ],
    ));
    let (_, line) = render(&writes);
    // Read column by column, plane 5 first: 11100 = 28, 10010 = 18,
    // 01011 = 11, 00110 = 6.
    let shown: Vec<u16> = (LEFT..LEFT + 4).map(|x| lores(&line, x)).collect();
    assert_eq!(shown, [palette(28), palette(18), palette(11), palette(6)]);
}

#[test]
fn every_plane_count_selects_from_its_planes_only() {
    // All six registers hold set bits; BPU decides how many count.
    for planes in 0..=5u16 {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, planes << 12));
        writes.extend(load_planes(FIRST_LOAD, [0xFFFF; 6]));
        let (_, line) = render(&writes);
        let expected = palette((1 << planes) - 1);
        assert_eq!(lores(&line, LEFT), expected, "{planes} planes");
        assert_eq!(lores(&line, LEFT + 15), expected, "{planes} planes");
        assert_eq!(lores(&line, LEFT + 16), palette(0), "{planes} planes");
    }
}

#[test]
fn no_planes_show_only_the_background() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x0200));
    writes.extend(constant_planes([0xFFFF; 6]));
    let (_, line) = render(&writes);
    assert!(line.iter().all(|rgb| *rgb == palette(0)));
}

#[test]
fn the_scroll_delays_move_odd_and_even_planes_separately() {
    // PF1H = 5 delays planes 1, 3, 5; PF2H = 3 delays planes 2, 4, 6.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x2200));
    writes.push((0, BPLCON1, 0x0035));
    writes.extend(load_planes(FIRST_LOAD, [0x8000, 0x8000, 0, 0, 0, 0]));
    let (_, line) = render(&writes);
    for x in 0..454usize {
        let expected = match x {
            x if x == LEFT + 3 => palette(2),
            x if x == LEFT + 5 => palette(1),
            _ => palette(0),
        };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }

    // Every delay from 0 to 15, in low resolution: one pixel per step.
    for delay in 0..16u16 {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x1200));
        writes.push((0, BPLCON1, delay));
        writes.push((FIRST_LOAD, BPL1DAT, 0x8001));
        let (_, line) = render(&writes);
        let first = LEFT + usize::from(delay);
        for x in 0..454usize {
            let expected = if x == first || x == first + 15 {
                palette(1)
            } else {
                palette(0)
            };
            assert_eq!(lores(&line, x), expected, "delay {delay}, position {x}");
        }
    }
}

#[test]
fn in_high_resolution_a_scroll_step_is_two_pixels() {
    // "In high resolution mode, scrolling is in increments of 2 pixels"
    // (AHRM chapter 3, "Horizontal scrolling").
    for delay in 0..16u16 {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0xA200));
        writes.push((0, BPLCON1, delay | ((15 - delay) << 4)));
        writes.extend(load_planes(FIRST_LOAD, [0x8000, 0x8000, 0, 0, 0, 0]));
        let (_, line) = render(&writes);
        let plane1 = 2 * LEFT + 2 * usize::from(delay);
        let plane2 = 2 * LEFT + 2 * usize::from(15 - delay);
        for (q, rgb) in line.iter().enumerate() {
            let expected = if q == plane1 {
                palette(1)
            } else if q == plane2 {
                palette(2)
            } else {
                palette(0)
            };
            assert_eq!(*rgb, expected, "delay {delay}, position {q}");
        }
    }
}

#[test]
fn a_word_loaded_at_the_end_of_a_line_continues_on_the_next() {
    // The shift registers know nothing of lines. A word loaded in the last
    // colour clock ($E2) leaves the chip six colour clocks later, which is
    // from colour clock $05 of the next line, for eight colour clocks.
    let mut denise = Denise::default();
    let mut writes = vec![
        (0, DIWSTRT, 0x0000),
        (0, DIWSTOP, 0x00FF),
        (0, BPLCON0, 0x1200),
        (0, color(1), 0x0FFF),
        (0xE2, BPL1DAT, 0xFFFF),
    ];
    let first = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    assert!(first.iter().all(|pixel| pixel.rgb == 0));
    writes.clear();
    let second = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    for (index, pixel) in second.iter().enumerate() {
        let expected = if (4 * 5..4 * 13).contains(&index) {
            0x0FFF
        } else {
            0
        };
        assert_eq!(pixel.rgb, expected, "pixel {index}");
    }
    // In positions: 2 * $E2 + 3 is position 1 of the next picture line.
    assert_eq!(index_of_position(1), 4 * 5);
}

#[test]
fn dual_playfield_with_both_priorities() {
    // Pixel by pixel: playfield 1 alone with value 5 (planes 1 and 5),
    // playfield 2 alone with value 3 (planes 2 and 4), both with value 7,
    // neither, playfield 1 = 1 with playfield 2 = 4.
    let pixels = [0b01_0001, 0b00_1010, 0b11_1111, 0b00_0000, 0b10_0001];
    for (bplcon2, both, mixed) in [(0x0000, 7, 1), (0x0040, 15, 12)] {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x6600));
        writes.push((0, BPLCON2, bplcon2));
        writes.extend(load_planes(FIRST_LOAD, words_from_pixels(&pixels)));
        let (_, line) = render(&writes);
        let shown: Vec<u16> = (LEFT..LEFT + 6).map(|x| lores(&line, x)).collect();
        assert_eq!(
            shown,
            [
                palette(5),     // playfield 1: registers 0-7
                palette(8 + 3), // playfield 2: registers 8-15
                palette(both),  // PF2PRI decides
                palette(0),     // both transparent: background
                palette(mixed),
                palette(0),
            ],
            "BPLCON2 = ${bplcon2:04X}"
        );
    }
}

#[test]
fn dual_playfield_in_high_resolution_uses_two_planes_each() {
    // AHRM Table 3-12: playfield 1 from planes 3 and 1 (registers 1-3),
    // playfield 2 from planes 4 and 2 (registers 9-11).
    let pixels = [0b0101, 0b1010, 0b0001, 0b1000, 0b1111];
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0xC600));
    writes.extend(load_planes(FIRST_LOAD, words_from_pixels(&pixels)));
    let (_, line) = render(&writes);
    let shown: Vec<u16> = (0..6).map(|i| line[2 * LEFT + i]).collect();
    assert_eq!(
        shown,
        [
            palette(3),
            palette(8 + 3),
            palette(1),
            palette(8 + 2),
            palette(3),
            palette(0),
        ]
    );
}

#[test]
fn hold_and_modify_follows_each_of_the_four_control_codes() {
    // Planes 6 and 5 are the control code, planes 4-1 the data.
    let pixels = [
        0b00_0011, // COLOR03
        0b01_1111, // blue = F
        0b10_1010, // red = A
        0b11_0000, // green = 0
        0b11_1001, // green = 9
        0b00_0000, // COLOR00
        0b01_0111, // blue = 7
        0b00_1111, // COLOR15
        0b10_0000, // red = 0
    ];
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x6A00));
    writes.extend(load_planes(FIRST_LOAD, words_from_pixels(&pixels)));
    let (_, line) = render(&writes);

    assert_eq!(palette(3), 0x0163);
    assert_eq!(palette(0), 0x0100);
    assert_eq!(palette(15), 0x02EF);
    let shown: Vec<u16> = (LEFT..LEFT + 10).map(|x| lores(&line, x)).collect();
    assert_eq!(
        shown,
        [
            0x0163, 0x016F, 0x0A6F, 0x0A0F, 0x0A9F, 0x0100, 0x0107, 0x02EF, 0x00EF,
            // After the pattern the plane bits are 0: COLOR00 again.
            0x0100,
        ]
    );
}

#[test]
fn hold_and_modify_starts_each_line_from_the_background_colour() {
    // The first pixel of the window modifies the border colour, and so does
    // the first pixel of the next line, whatever the line before ended
    // with.
    let mut denise = Denise::default();
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x6A00));
    // Red = 5 in the first pixel, and the last pixel of the window (the
    // 320th, in the 20th word) sets green = F.
    writes.extend(load_planes(FIRST_LOAD, words_from_pixels(&[0b10_0101])));
    let mut last = [0u8; 16];
    last[15] = 0b11_1111;
    writes.extend(load_planes(FIRST_LOAD + 8 * 19, words_from_pixels(&last)));

    // Three lines of the machine hold two whole picture lines: a picture
    // line starts 4.5 colour clocks after the line of the machine.
    let mut pixels = Vec::new();
    for _ in 0..3 {
        pixels.extend(render_line(&mut denise, VerticalState::DISPLAY, &writes));
        writes.retain(|write| !(COLOR00..=COLOR31).contains(&write.1));
    }
    for line_number in 0..2 {
        let at = |x: usize| pixels[line_number * PAL_LINE_PIXELS + 2 * x + LAG_PIXELS].rgb;
        // COLOR00 is $100: red replaced by 5.
        assert_eq!(at(LEFT), 0x0500, "line {line_number}");
        assert_eq!(at(RIGHT - 1), 0x01F0, "line {line_number}");
        assert_eq!(at(RIGHT), 0x0100, "line {line_number}");
    }
}

#[test]
fn hold_and_modify_with_five_planes_reads_plane_six_as_zero() {
    // "If only five bitplanes are used, the data from the sixth plane is
    // automatically supplied with the value as 0": with all registers full
    // of ones the code is 01, blue = F, on every pixel.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x5A00));
    writes.extend(load_planes(FIRST_LOAD, [0xFFFF; 6]));
    let (_, line) = render(&writes);
    for x in LEFT..LEFT + 16 {
        assert_eq!(lores(&line, x), 0x010F, "position {x}");
    }
    assert_eq!(lores(&line, LEFT + 16), 0x0100);
}

#[test]
fn hold_and_modify_needs_all_its_conditions() {
    // HOMOD set, but four planes, or high resolution, or dual playfield:
    // the mode is not active and the plane bits select registers as usual.
    let cases = [
        (0x4A00, palette(15)), // four planes
        (0xEA00, palette(31)), // high resolution, six planes
        (0x6E00, palette(7)),  // dual playfield, playfield 1 in front
        (0x7A00, palette(31)), // BPU = 7
    ];
    for (bplcon0, expected) in cases {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, bplcon0));
        writes.extend(constant_planes([0xFFFF; 6]));
        let mut denise = Denise::new(Config {
            revision: Revision::Original,
            extra_half_brite: false,
        });
        let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
        assert_eq!(
            line[index_of_position(LEFT) + 40].rgb,
            expected,
            "BPLCON0 = ${bplcon0:04X}"
        );
    }
}

#[test]
fn extra_half_brite_halves_the_colour_when_plane_six_is_set() {
    let pixels = [0b00_0101, 0b10_0101, 0b01_1111, 0b11_1111, 0b10_0000];
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x6200));
    writes.extend(load_planes(FIRST_LOAD, words_from_pixels(&pixels)));

    // palette(5) = $1A5: halved per component, 0, 5, 2.
    // palette(31) = $4FF: halved 2, 7, 7. palette(0) = $100: halved 0.
    assert_eq!(palette(5), 0x01A5);
    assert_eq!(palette(31), 0x04FF);
    let (_, line) = render(&writes);
    let shown: Vec<u16> = (LEFT..LEFT + 6).map(|x| lores(&line, x)).collect();
    assert_eq!(shown, [0x01A5, 0x0052, 0x04FF, 0x0277, 0x0000, 0x0100]);

    // A chip without the mode shows the colour of planes 1-5.
    let mut denise = Denise::new(Config {
        revision: Revision::Original,
        extra_half_brite: false,
    });
    let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    let shown: Vec<u16> = (LEFT..LEFT + 6)
        .map(|x| line[index_of_position(x)].rgb)
        .collect();
    assert_eq!(shown, [0x01A5, 0x01A5, 0x04FF, 0x04FF, 0x0100, 0x0100]);
}

#[test]
fn the_normal_window_opens_at_81_and_closes_at_1c1() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.extend(constant_planes([0xFFFF; 6]));
    let (_, line) = render(&writes);
    for x in 0..454usize {
        let expected = if (LEFT..RIGHT).contains(&x) {
            palette(1)
        } else {
            palette(0)
        };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }
    assert_eq!(RIGHT - LEFT, 320);
}

#[test]
fn the_window_follows_diwstrt_and_diwstop() {
    // HSTOP is written without its bit 8: "the HSTOP value you write is the
    // actual value minus 256" (AHRM chapter 3).
    let cases = [
        (0x50, 0x10, 0x050, 0x110),
        (0x00, 0x00, 0x000, 0x100),
        (0xFF, 0x00, 0x0FF, 0x100),
        (0x81, 0xC5, 0x081, 0x1C5),
        (0x5C, 0xD1, 0x05C, 0x1D1),
        // A stop position beyond the last position (453): open up to it.
        (0x90, 0xFF, 0x090, 0x1FF),
    ];
    for (start, stop, first, end) in cases {
        let mut writes = normal_setup();
        writes.push((0, DIWSTRT, 0x2C00 | start));
        writes.push((0, DIWSTOP, 0xF400 | stop));
        writes.push((0, BPLCON0, 0x1200));
        writes.extend(constant_planes([0xFFFF; 6]));
        let (_, line) = render(&writes);
        // The first word of `constant_planes` starts at position 17.
        for x in 0..454usize {
            let expected = if (first.max(17)..end).contains(&x) {
                palette(1)
            } else {
                palette(0)
            };
            assert_eq!(
                lores(&line, x),
                expected,
                "window {first:#X}..{end:#X}, position {x}"
            );
        }
    }
}

#[test]
fn outside_the_vertical_window_only_the_background_shows() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.extend(constant_planes([0xFFFF; 6]));

    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::BORDER, &writes);
    assert!(line.iter().all(|p| p.rgb == palette(0) && !p.blank));

    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::BLANKING, &writes);
    assert!(line.iter().all(|p| p.rgb == palette(0) && p.blank));

    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    assert!(line.iter().all(|p| !p.blank));
    assert_eq!(line[index_of_position(LEFT)].rgb, palette(1));
}

#[test]
fn a_colour_change_shows_from_the_colour_clock_of_the_write() {
    // Background: written at h = $60, in effect for the pixels of that
    // colour clock, which are the positions from 2 * $60 - 9 = $B7 on. The
    // line is by position: the pixels of colour clock h start at the index
    // 4 * h - 18.
    assert_eq!(LAG_PIXELS, 18);
    let mut writes = normal_setup();
    writes.push((0x60, COLOR00, 0x0ABC));
    writes.push((0x30, COLOR00, 0x0321));
    let (_, line) = render(&writes);
    assert_eq!(line.len(), PAL_LINE_PIXELS);
    for (q, rgb) in line.iter().enumerate() {
        let expected = match q {
            q if q < 4 * 0x30 - 18 => palette(0),
            q if q < 4 * 0x60 - 18 => 0x0321,
            _ => 0x0ABC,
        };
        assert_eq!(*rgb, expected, "pixel {q}");
    }

    // A playfield colour, while the playfield shows it.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.extend(constant_planes([0xFFFF; 6]));
    writes.push((0x70, color(1), 0x0F0F));
    let (_, line) = render(&writes);
    assert_eq!(line[4 * 0x70 - 18 - 1], palette(1));
    assert_eq!(line[4 * 0x70 - 18], 0x0F0F);
    assert_eq!(lores(&line, 0xD7), 0x0F0F);
    assert_eq!(lores(&line, 0xD6), palette(1));
}

#[test]
fn only_twelve_bits_of_a_colour_register_are_used() {
    let writes = vec![(0, COLOR00, 0xFABC)];
    let (_, line) = render(&writes);
    assert!(line.iter().all(|rgb| *rgb == 0x0ABC));
}

#[test]
fn bits_of_bplcon0_that_are_not_for_denise_change_nothing() {
    // COLOR (9), GAUD (8), LPEN (3), LACE (2), ERSY (1).
    let mut base = normal_setup();
    base.extend(constant_planes([0xA5C3, 0x0FF0, 0x3C3C, 0, 0, 0]));
    let mut plain = base.clone();
    plain.push((0, BPLCON0, 0x3000));
    let (_, expected) = render(&plain);
    for bits in [0x0200, 0x0100, 0x0008, 0x0004, 0x0002, 0x030E] {
        let mut writes = base.clone();
        writes.push((0, BPLCON0, 0x3000 | bits));
        let (_, line) = render(&writes);
        assert_eq!(line, expected, "bits ${bits:04X}");
    }
}
