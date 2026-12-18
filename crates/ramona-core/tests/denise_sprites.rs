//! Hand-worked sprite cases: position, colours, arming, attachment,
//! clipping at the display window, and priority among sprites and against
//! the playfields.
//!
//! The expected values are worked out from the Amiga Hardware Reference
//! Manual (AHRM), chapters 4 and 7.

#[path = "denise_common/mod.rs"]
mod common;

use common::*;
use ramona_core::denise::registers::*;
use ramona_core::denise::support::{TimedWrite, render_line};
use ramona_core::denise::timing::HAM_HOLD_FOLLOWS_SPRITES;
use ramona_core::denise::{Denise, VerticalState};

const LEFT: usize = 0x81;
const RIGHT: usize = 0x1C1;

/// The writes that set sprite `n` up at horizontal position `hstart` with
/// the data words `low` (SPRxDATA) and `high` (SPRxDATB), in the order of
/// the sprite DMA: position, control, then data. All in colour clock `h`.
fn sprite_at(h: u16, n: u16, hstart: u16, low: u16, high: u16) -> Vec<TimedWrite> {
    vec![
        (h, sprpos(n), 0x2C00 | (hstart >> 1)),
        (h, sprctl(n), 0x2D00 | (hstart & 1)),
        (h, sprdatb(n), high),
        (h, sprdata(n), low),
    ]
}

/// Plane 1 set in every pixel of the line: colour 1 wherever the playfield
/// is in front.
fn solid_plane_1() -> Vec<TimedWrite> {
    (0..28)
        .map(|unit| (7 + 8 * unit, BPL1DAT, 0xFFFF))
        .collect()
}

/// The sprite pixel values of the manual's spaceship, first line: low word
/// $0990, high word $07E0 (AHRM chapter 4, "Sprite color descriptor words").
const SHIP: [u16; 16] = [0, 0, 0, 0, 1, 2, 2, 3, 3, 2, 2, 1, 0, 0, 0, 0];

#[test]
fn a_sprite_shows_its_sixteen_pixels_at_its_position() {
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 0, 0x90, 0x0990, 0x07E0));
    let (_, line) = render(&writes);
    for x in 0..454usize {
        let value = x
            .checked_sub(0x90)
            .filter(|i| *i < 16)
            .map_or(0, |i| SHIP[i]);
        let expected = if value == 0 {
            palette(0)
        } else {
            palette(16 + value)
        };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }
}

#[test]
fn the_low_bit_of_the_position_is_in_sprxctl() {
    for hstart in [0x90u16, 0x91, 0x92, 0x93, 0x155] {
        let mut writes = normal_setup();
        writes.extend(sprite_at(0x10, 0, hstart, 0x8001, 0x0000));
        let (_, line) = render(&writes);
        for x in LEFT..RIGHT {
            let expected = if x == usize::from(hstart) || x == usize::from(hstart) + 15 {
                palette(17)
            } else {
                palette(0)
            };
            assert_eq!(lores(&line, x), expected, "hstart {hstart}, position {x}");
        }
    }
}

#[test]
fn each_pair_of_sprites_has_its_own_three_colours() {
    // AHRM Table 4-6: sprites 0 and 1 use registers 17-19, 2 and 3 use
    // 21-23, 4 and 5 use 25-27, 6 and 7 use 29-31.
    for n in 0..8u16 {
        let mut writes = normal_setup();
        // Pixels with the values 1, 2, 3 and 0.
        writes.extend(sprite_at(0x10, n, 0xA0, 0xA000, 0x6000));
        let (_, line) = render(&writes);
        let base = 16 + 4 * (n / 2);
        let shown: Vec<u16> = (0xA0..0xA4).map(|x| lores(&line, x)).collect();
        assert_eq!(
            shown,
            [
                palette(base + 1),
                palette(base + 2),
                palette(base + 3),
                palette(0)
            ],
            "sprite {n}"
        );
    }
}

#[test]
fn sprites_keep_their_size_in_a_high_resolution_playfield() {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x9200));
    writes.extend(sprite_at(0x10, 0, 0x90, 0x0990, 0x07E0));
    let (_, line) = render(&writes);
    for x in 0x8C..0xA4usize {
        let value = x
            .checked_sub(0x90)
            .filter(|i| *i < 16)
            .map_or(0, |i| SHIP[i]);
        let expected = if value == 0 {
            palette(0)
        } else {
            palette(16 + value)
        };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }
}

#[test]
fn writing_sprxdata_arms_and_writing_sprxctl_disarms() {
    let pos = (0x10, sprpos(0), 0x2C48);
    let ctl = (0x10, sprctl(0), 0x2D00);
    let datb = (0x10, sprdatb(0), 0xFFFF);
    let data = (0x10, sprdata(0), 0xFFFF);
    let visible = |extra: &[TimedWrite]| {
        let mut writes = normal_setup();
        writes.extend_from_slice(extra);
        let (denise, line) = render(&writes);
        (lores(&line, 0x90) != palette(0), denise.armed_sprites())
    };

    // Position, control, register B, register A: armed.
    assert_eq!(visible(&[pos, ctl, datb, data]), (true, 0x01));
    // Register A never written: not armed.
    assert_eq!(visible(&[pos, ctl, datb]), (false, 0x00));
    // Register A alone arms; B and the position do not.
    assert_eq!(visible(&[data]), (false, 0x01)); // armed, but at position 0
    assert_eq!(visible(&[pos, data]), (true, 0x01));
    assert_eq!(visible(&[pos, datb]), (false, 0x00));
    // Control written after register A: disarmed.
    assert_eq!(visible(&[pos, datb, data, ctl]), (false, 0x00));
    // The position register does not disarm.
    assert_eq!(visible(&[datb, data, pos]), (true, 0x01));
    // Position $90 leaves the chip in the second half of colour clock $4C
    // (2 * $4C + 1 - 9 = $90), and that is when the comparison is made.
    // Disarmed in that colour clock: before the comparison.
    assert_eq!(
        visible(&[pos, ctl, datb, data, (0x4C, sprctl(0), 0x2D00)]),
        (false, 0x00)
    );
    // Disarmed after the sprite was shown: this line still has it.
    assert_eq!(
        visible(&[pos, ctl, datb, data, (0x60, sprctl(0), 0x2D00)]),
        (true, 0x00)
    );
    // Armed in the colour clock of the comparison is in time.
    assert_eq!(
        visible(&[
            pos,
            ctl,
            (0x4C, sprdatb(0), 0xFFFF),
            (0x4C, sprdata(0), 0xFFFF)
        ]),
        (true, 0x01)
    );
    // Armed one colour clock after the comparison: not on this line.
    assert_eq!(
        visible(&[
            pos,
            ctl,
            (0x4D, sprdatb(0), 0xFFFF),
            (0x4D, sprdata(0), 0xFFFF)
        ]),
        (false, 0x01)
    );
}

#[test]
fn an_armed_sprite_is_shown_on_every_line_until_it_is_disarmed() {
    // "The data written will then be displayed on every line ... If the
    // data is unchanged, the result will be a vertical bar" (AHRM
    // chapter 4, "Manual mode").
    let mut denise = Denise::default();
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 2, 0xC0, 0xF000, 0x0000));
    let first = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    assert_eq!(first[index_of_position(0xC0)].rgb, palette(21));

    let second = render_line(&mut denise, VerticalState::DISPLAY, &[]);
    assert_eq!(second, first);

    // New data for the next line: "If the data is reloaded for every line,
    // a complex sprite can be produced."
    let third = render_line(
        &mut denise,
        VerticalState::DISPLAY,
        &[(0x10, sprdata(2), 0x0000), (0x10, sprdatb(2), 0xF000)],
    );
    assert_eq!(third[index_of_position(0xC0)].rgb, palette(22));

    let fourth = render_line(
        &mut denise,
        VerticalState::DISPLAY,
        &[(0x10, sprctl(2), 0x0000)],
    );
    assert!(fourth.iter().all(|pixel| pixel.rgb == palette(0)));
}

#[test]
fn a_sprite_can_be_moved_in_the_middle_of_a_line() {
    // "If you write to the SPRxPOS register, you can manually move the
    // sprite horizontally at any time" (AHRM chapter 4, "Manual mode"): the
    // comparison matches again further right and the data is shown again.
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 0, 0x90, 0xF00F, 0x0000));
    writes.push((0x58, sprpos(0), 0x2C80)); // to position $100
    let (_, line) = render(&writes);
    for x in LEFT..RIGHT {
        let in_image = |start: usize| {
            x.checked_sub(start)
                .is_some_and(|i| i < 4 || (12..16).contains(&i))
        };
        let expected = if in_image(0x90) || in_image(0x100) {
            palette(17)
        } else {
            palette(0)
        };
        assert_eq!(lores(&line, x), expected, "position {x}");
    }
}

#[test]
fn a_new_start_replaces_what_is_left_in_the_shift_registers() {
    // Moved 8 positions to the right while the first 8 pixels were shown:
    // the comparison matches again and all 16 bits start anew.
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 0, 0x90, 0xFF00, 0x00FF));
    // Position $90 leaves the chip in colour clock $4C and position $98 in
    // colour clock $50; written in $4E (positions $93 and $94), after the
    // first match.
    writes.push((0x4E, sprpos(0), 0x2C4C));
    let (_, line) = render(&writes);
    let shown: Vec<u16> = (0x90..0xAA).map(|x| lores(&line, x)).collect();
    let mut expected = vec![palette(17); 16]; // $90-$97 old, $98-$9F new
    expected.extend([palette(18); 8]); // $A0-$A7: second half of the new start
    expected.extend([palette(0); 2]);
    assert_eq!(shown, expected);
}

#[test]
fn attached_sprites_give_fifteen_colours() {
    // Pixel i has the value i: sprite 0 gives bits 0 and 1, sprite 1 gives
    // bits 2 and 3 (AHRM chapter 4, "Attached sprites": "The highest
    // numbered sprite ... contributes the highest order bits").
    for pair in 0..4u16 {
        let mut writes = normal_setup();
        writes.extend(sprite_at(0x10, 2 * pair, 0xB0, 0x5555, 0x3333));
        writes.extend(sprite_at(0x10, 2 * pair + 1, 0xB0, 0x0F0F, 0x00FF));
        writes.push((0x11, sprctl(2 * pair + 1), 0x2D80));
        // The control write disarmed the sprite: arm it again.
        writes.push((0x11, sprdata(2 * pair + 1), 0x0F0F));
        let (_, line) = render(&writes);
        for i in 0..16u16 {
            // AHRM Table 4-7: value 0 is transparent, 1-15 select registers
            // 17-31, whichever pair is attached.
            let expected = if i == 0 { palette(0) } else { palette(16 + i) };
            assert_eq!(
                lores(&line, 0xB0 + usize::from(i)),
                expected,
                "pair {pair}, pixel {i}"
            );
        }
    }
}

#[test]
fn the_manuals_attached_spaceship_line() {
    // AHRM Table 4-4 with the data structures that follow it: sprite 0 has
    // the low word $0C30 and the high word 0, sprite 1 has $07E0 and 0, and
    // the line reads 0000154444510000.
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 0, 0xC0, 0x0C30, 0x0000));
    writes.push((0x10, sprpos(1), 0x6D60));
    writes.push((0x10, sprctl(1), 0x7280));
    writes.push((0x10, sprdatb(1), 0x0000));
    writes.push((0x10, sprdata(1), 0x07E0));
    let (_, line) = render(&writes);
    let values = [0, 0, 0, 0, 1, 5, 4, 4, 4, 4, 5, 1, 0, 0, 0, 0];
    for (i, value) in values.iter().enumerate() {
        let expected = if *value == 0 {
            palette(0)
        } else {
            palette(16 + value)
        };
        assert_eq!(lores(&line, 0xC0 + i), expected, "pixel {i}");
    }
}

#[test]
fn attached_sprites_apart_show_the_colours_the_manual_lists() {
    // "The color selection for the lower numbered sprite will be from color
    // registers 17-19. The color selection for the higher numbered sprite
    // will be from color registers 20, 24, and 28."
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x10, 0, 0xA0, 0xA000, 0x6000));
    writes.push((0x10, sprpos(1), 0x2C60)); // position $C0
    writes.push((0x10, sprctl(1), 0x2D80));
    writes.push((0x10, sprdatb(1), 0x6000));
    writes.push((0x10, sprdata(1), 0xA000));
    let (_, line) = render(&writes);
    let even: Vec<u16> = (0xA0..0xA4).map(|x| lores(&line, x)).collect();
    assert_eq!(even, [palette(17), palette(18), palette(19), palette(0)]);
    let odd: Vec<u16> = (0xC0..0xC4).map(|x| lores(&line, x)).collect();
    assert_eq!(odd, [palette(20), palette(24), palette(28), palette(0)]);
}

#[test]
fn the_attach_bit_of_an_even_numbered_sprite_does_nothing() {
    // "This bit is valid only for odd-numbered sprites."
    let mut writes = normal_setup();
    writes.push((0x10, sprpos(0), 0x2C58));
    writes.push((0x10, sprctl(0), 0x2D80));
    writes.push((0x10, sprdata(0), 0x8000));
    writes.extend(sprite_at(0x10, 1, 0xB0, 0xC000, 0x0000));
    let (_, line) = render(&writes);
    // Sprite 0 in front with value 1; sprite 1 alone with value 1.
    assert_eq!(lores(&line, 0xB0), palette(17));
    assert_eq!(lores(&line, 0xB1), palette(17));
    assert_eq!(lores(&line, 0xB2), palette(0));
}

#[test]
fn sprites_are_clipped_at_the_edges_of_the_display_window() {
    // Each case: horizontal start, and the positions that show.
    let cases: [(u16, std::ops::Range<usize>); 7] = [
        (0x81, 0x81..0x91),    // at the left edge, whole
        (0x79, 0x81..0x89),    // half outside on the left
        (0x72, 0x81..0x82),    // one pixel left
        (0x71, 0..0),          // just outside
        (0x1B1, 0x1B1..0x1C1), // at the right edge, whole
        (0x1B9, 0x1B9..0x1C1), // half outside on the right
        (0x1C1, 0..0),         // just outside
    ];
    for (hstart, visible) in cases {
        let mut writes = normal_setup();
        writes.extend(sprite_at(0x05, 0, hstart, 0xFFFF, 0xFFFF));
        let (_, line) = render(&writes);
        for x in 0..454usize {
            let expected = if visible.contains(&x) {
                palette(19)
            } else {
                palette(0)
            };
            assert_eq!(
                lores(&line, x),
                expected,
                "hstart {hstart:#X}, position {x}"
            );
        }
    }
}

#[test]
fn a_sprite_on_a_line_outside_the_vertical_window_is_not_shown() {
    let mut writes = normal_setup();
    writes.extend(sprite_at(0x05, 0, 0x100, 0xFFFF, 0xFFFF));
    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::BORDER, &writes);
    assert!(line.iter().all(|pixel| pixel.rgb == palette(0)));
}

#[test]
fn the_sprite_positions_run_around_the_line() {
    // The positions lag 9 behind the horizontal counter and run around the
    // line: position 450 leaves the chip in the second half of colour clock
    // $02 of the next line of the machine. The shift registers know nothing
    // of lines.
    let setup = [
        (0, DIWSTRT, 0x0000),
        (0, DIWSTOP, 0x00FF),
        (0, color(17), 0x0111),
        (0, color(18), 0x0222),
    ];
    let mut denise = Denise::default();
    let mut writes = setup.to_vec();
    writes.extend(sprite_at(0x05, 0, 450, 0xFF00, 0x00FF));
    // Armed in colour clock $05: position 450 is over on this line.
    let first = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    assert!(first.iter().all(|pixel| pixel.rgb == 0));
    let second = render_line(&mut denise, VerticalState::DISPLAY, &[]);
    for (index, pixel) in second.iter().enumerate() {
        // Low-resolution pixels since the start of the line.
        let expected = match index / 2 {
            5..13 => 0x0111,
            13..21 => 0x0222,
            _ => 0,
        };
        assert_eq!(pixel.rgb, expected, "second line, pixel {index}");
    }
    assert_eq!(index_of_position(450), 2 * 5);

    // A sprite that starts at position 440 is cut in two by the end of the
    // line of the machine, and by nothing else.
    let mut denise = Denise::default();
    let mut writes = setup.to_vec();
    writes.extend(sprite_at(0x05, 0, 440, 0xFF00, 0x00FF));
    let first = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    for (index, pixel) in first.iter().enumerate() {
        let expected = if index / 2 >= 449 { 0x0111 } else { 0 };
        assert_eq!(pixel.rgb, expected, "first line, pixel {index}");
    }
    let second = render_line(&mut denise, VerticalState::DISPLAY, &[]);
    for (index, pixel) in second.iter().enumerate() {
        let expected = match index / 2 {
            0..3 | 449.. => 0x0111,
            3..11 => 0x0222,
            _ => 0,
        };
        assert_eq!(pixel.rgb, expected, "second line, pixel {index}");
    }

    // A PAL line has the positions 0 to 453: a sprite at 454 or beyond is
    // never reached.
    for hstart in [454, 460, 511] {
        let mut denise = Denise::default();
        let mut writes = setup.to_vec();
        writes.extend(sprite_at(0x05, 0, hstart, 0xFFFF, 0xFFFF));
        for _ in 0..3 {
            let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
            assert!(line.iter().all(|pixel| pixel.rgb == 0), "start {hstart}");
        }
    }
}

#[test]
fn a_position_beyond_the_end_of_the_line_never_matches() {
    // A PAL line has the positions 0 to 453; the register can hold up to
    // 511.
    for hstart in [454u16, 460, 511] {
        let mut denise = Denise::default();
        let mut writes = vec![(0, DIWSTRT, 0), (0, DIWSTOP, 0xFF), (0, color(19), 0x0FFF)];
        writes.extend(sprite_at(0x05, 0, hstart, 0xFFFF, 0xFFFF));
        for _ in 0..3 {
            let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
            assert!(line.iter().all(|pixel| pixel.rgb == 0), "hstart {hstart}");
        }
    }
}

#[test]
fn the_lower_numbered_sprite_is_in_front() {
    // Sprite a has the value 1 in its pixels 0-7 and is transparent in
    // 8-15; sprite b has the value 2 in all 16.
    for a in 0..8u16 {
        for b in a + 1..8 {
            let mut writes = normal_setup();
            // The higher-numbered one is written first: order of writing
            // must not matter.
            writes.extend(sprite_at(0x10, b, 0xD0, 0x0000, 0xFFFF));
            writes.extend(sprite_at(0x10, a, 0xD0, 0xFF00, 0x0000));
            let (_, line) = render(&writes);
            let colour_a = palette(16 + 4 * (a / 2) + 1);
            let colour_b = palette(16 + 4 * (b / 2) + 2);
            for i in 0..16 {
                let expected = if i < 8 { colour_a } else { colour_b };
                assert_eq!(
                    lores(&line, 0xD0 + i),
                    expected,
                    "sprites {a} and {b}, pixel {i}"
                );
            }
        }
    }
}

#[test]
fn a_single_playfield_takes_its_place_among_the_sprites_from_pf2p() {
    // AHRM chapter 7: the code is the number of sprite groups in front of
    // the playfield; "PF2P2 - PF2P0, bits 5-3, are the priority bits for
    // normal (non-dual) playfields".
    for code in 0..=4u16 {
        for sprite in 0..8u16 {
            // The playfield 1 code must not matter: try both extremes.
            for pf1_code in [0u16, 4] {
                let mut writes = normal_setup();
                writes.push((0, BPLCON0, 0x1200));
                writes.push((0, BPLCON2, (code << 3) | pf1_code));
                writes.extend(solid_plane_1());
                writes.extend(sprite_at(0x10, sprite, 0xE0, 0xFFFF, 0x0000));
                let (_, line) = render(&writes);
                let group = sprite / 2;
                let expected = if group < code {
                    palette(16 + 4 * group + 1)
                } else {
                    palette(1)
                };
                assert_eq!(
                    lores(&line, 0xE4),
                    expected,
                    "code {code}, sprite {sprite}, PF1P {pf1_code}"
                );
                assert_eq!(lores(&line, 0xDF), palette(1));
                assert_eq!(lores(&line, 0xF0), palette(1));
            }
        }
    }
}

#[test]
fn a_sprite_always_shows_where_the_playfield_is_background() {
    // Code 0 puts the playfield in front of all sprites; where its plane
    // bits are 0 there is nothing to be in front.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.push((0, BPLCON2, 0x0000));
    // Plane 1 set in the left half of each word only.
    writes.extend((0..28).map(|unit| (7 + 8 * unit, BPL1DAT, 0xFF00)));
    // Words start at $81 + 16k: $E1 is the start of one.
    writes.extend(sprite_at(0x10, 6, 0xE1, 0xFFFF, 0xFFFF));
    let (_, line) = render(&writes);
    for i in 0..16 {
        let expected = if i < 8 { palette(1) } else { palette(31) };
        assert_eq!(lores(&line, 0xE1 + i), expected, "pixel {i}");
    }
}

#[test]
fn the_priority_codes_above_four_put_the_playfield_behind_all_sprites() {
    // The manual does not list 5, 6 and 7; the choice made is that they act
    // like 4.
    for code in 5..=7u16 {
        for sprite in [0u16, 3, 6] {
            let mut writes = normal_setup();
            writes.push((0, BPLCON0, 0x1200));
            writes.push((0, BPLCON2, code << 3));
            writes.extend(solid_plane_1());
            writes.extend(sprite_at(0x10, sprite, 0xE0, 0xFFFF, 0x0000));
            let (_, line) = render(&writes);
            assert_eq!(
                lores(&line, 0xE4),
                palette(16 + 4 * (sprite / 2) + 1),
                "code {code}, sprite {sprite}"
            );
        }
    }
}

/// A dual-playfield line with four zones of 32 positions each from $A1:
/// playfield 1 alone (value 1), playfield 2 alone (value 1), both, neither.
/// One sprite crosses the middle of each zone, 16 positions from its start.
fn dual_zones(bplcon2: u16, sprite: Option<u16>) -> [u16; 4] {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x2600));
    writes.push((0, BPLCON2, bplcon2));
    // Words start at $81 + 16k; $A1 is the start of the third word, loaded
    // in colour clock $3F + 16.
    let zones = [(0xFFFF, 0), (0, 0xFFFF), (0xFFFF, 0xFFFF), (0, 0)];
    for (zone, (plane1, plane2)) in zones.iter().enumerate() {
        for word in 0..2 {
            let h = 0x4F + 8 * (2 * zone as u16 + word);
            writes.push((h, bpldat(2), *plane2));
            writes.push((h, BPL1DAT, *plane1));
        }
    }
    let mut denise = Denise::default();
    let mut result = [0; 4];
    for (zone, colour) in result.iter_mut().enumerate() {
        let mut line_writes = writes.clone();
        if let Some(n) = sprite {
            let hstart = 0xA1 + 32 * zone as u16 + 8;
            line_writes.extend(sprite_at(0x10, n, hstart, 0xFFFF, 0x0000));
        }
        let line = render_line(&mut denise, VerticalState::DISPLAY, &line_writes);
        let x = 0xA1 + 32 * zone + 16;
        let index = index_of_position(x);
        assert_eq!(line[index], line[index + 1]);
        *colour = line[index].rgb;
    }
    result
}

#[test]
fn dual_playfields_without_sprites() {
    let pf1 = palette(1);
    let pf2 = palette(9);
    let background = palette(0);
    assert_eq!(dual_zones(0x0000, None), [pf1, pf2, pf1, background]);
    assert_eq!(dual_zones(0x0040, None), [pf1, pf2, pf2, background]);
}

#[test]
fn each_playfield_has_its_own_place_among_the_sprites() {
    let pf1 = palette(1);
    let pf2 = palette(9);
    for pf1_code in 0..=4u16 {
        for pf2_code in 0..=4u16 {
            for sprite in 0..8u16 {
                let group = sprite / 2;
                let colour = palette(16 + 4 * group + 1);
                let zones = dual_zones((pf2_code << 3) | pf1_code, Some(sprite));
                // Playfield 1 alone: its own code decides.
                let expected = if group < pf1_code { colour } else { pf1 };
                assert_eq!(zones[0], expected, "PF1P {pf1_code}, sprite {sprite}");
                // Playfield 2 alone.
                let expected = if group < pf2_code { colour } else { pf2 };
                assert_eq!(zones[1], expected, "PF2P {pf2_code}, sprite {sprite}");
                // Neither: the sprite.
                assert_eq!(zones[3], colour);
            }
        }
    }
}

#[test]
fn the_manuals_example_of_a_sprite_between_the_playfields() {
    // AHRM chapter 7, after Table 7-2: PF2PRI = 1, PF2P = 010, PF1P = 000
    // gives the order PF1 SP01 SP23 PF2 SP45 SP67. "Playfield 1 is in front
    // of sprite 0 or 1; and sprites 0 through 3 are in front of playfield 2.
    // However, playfield 2 is in front of playfield 1 in any area where
    // they overlap and where playfield 2 is not blocked by sprites 0
    // through 3."
    let bplcon2 = 0b1_010_000;
    let pf1 = palette(1);
    let pf2 = palette(9);
    assert_eq!(dual_zones(bplcon2, None), [pf1, pf2, pf2, palette(0)]);
    for sprite in 0..8u16 {
        let group = sprite / 2;
        let colour = palette(16 + 4 * group + 1);
        let zones = dual_zones(bplcon2, Some(sprite));
        // Playfield 1 alone: in front of every sprite.
        assert_eq!(zones[0], pf1, "sprite {sprite}");
        // Playfield 2 alone: behind sprites 0-3, in front of 4-7.
        assert_eq!(
            zones[1],
            if group < 2 { colour } else { pf2 },
            "sprite {sprite}"
        );
        // Both: playfield 2 unless sprites 0-3 block it, and then playfield
        // 1, which is in front of those sprites.
        assert_eq!(
            zones[2],
            if group < 2 { pf1 } else { pf2 },
            "sprite {sprite}"
        );
        assert_eq!(zones[3], colour, "sprite {sprite}");
    }
}

#[test]
fn a_sprite_in_front_of_both_playfields_or_behind_both() {
    let pf1 = palette(1);
    let pf2 = palette(9);
    let sprite_colour = palette(16 + 4 + 1); // sprite 2, group 1
    // In front of both (codes 2 and 2): the sprite everywhere.
    assert_eq!(dual_zones(0b0_010_010, Some(2)), [sprite_colour; 4]);
    assert_eq!(dual_zones(0b1_010_010, Some(2)), [sprite_colour; 4]);
    // Behind both (codes 1 and 1): the playfields as without it.
    assert_eq!(
        dual_zones(0b0_001_001, Some(2)),
        [pf1, pf2, pf1, sprite_colour]
    );
    assert_eq!(
        dual_zones(0b1_001_001, Some(2)),
        [pf1, pf2, pf2, sprite_colour]
    );
    // In front of playfield 1 only, playfield 1 in front of playfield 2:
    // the sprite covers playfield 1, playfield 2 is in front of the sprite.
    assert_eq!(
        dual_zones(0b0_000_100, Some(2)),
        [sprite_colour, pf2, pf2, sprite_colour]
    );
    // The same with playfield 2 in front by PF2PRI: playfield 2 is in
    // front of both the others.
    assert_eq!(
        dual_zones(0b1_000_100, Some(2)),
        [sprite_colour, pf2, pf2, sprite_colour]
    );
}

#[test]
fn hold_and_modify_under_a_sprite() {
    // The choice made (timing::HAM_HOLD_FOLLOWS_SPRITES = false): the
    // playfield keeps holding and modifying its own colour under a sprite.
    // The expectation follows the constant, so that the test still says
    // something when the choice is revised.
    //
    // Every pixel sets blue = F except the four under the sprite, which set
    // red = 5.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x6A00));
    writes.push((0, BPLCON2, 0x0020)); // all sprites in front
    let blue = words_from_pixels(&[0b01_1111; 16]);
    let mut mixed = [0b01_1111u8; 16];
    mixed[4..8].fill(0b10_0101);
    writes.extend(load_planes(0x3F, blue));
    writes.extend(load_planes(0x47, words_from_pixels(&mixed)));
    writes.extend(load_planes(0x4F, blue));
    // The sprite covers pixels 4-7 of the second word, which starts at $91.
    writes.extend(sprite_at(0x10, 0, 0x95, 0xF000, 0x0000));
    let (_, line) = render(&writes);
    let shown: Vec<u16> = (0x93..0x9B).map(|x| lores(&line, x)).collect();

    let sprite = palette(17);
    let after = if HAM_HOLD_FOLLOWS_SPRITES {
        // The sprite's colour is what is held: its blue replaced by F.
        (sprite & 0x0FF0) | 0x000F
    } else {
        // Red 5 from under the sprite, blue F: of COLOR00 = $100, the green
        // 0 is left.
        0x050F
    };
    assert_eq!(
        shown,
        [0x010F, 0x010F, sprite, sprite, sprite, sprite, after, after]
    );
}
