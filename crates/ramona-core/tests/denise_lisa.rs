//! Lisa, the Denise of the AGA chips: eight planes, 256 colours of 24 bits,
//! hold-and-modify with eight planes, two playfields, scrolling in steps of
//! 35 ns, wide sprites with palettes of their own, and everything the
//! original chip does.

mod denise_common;

use ramona_core::denise::registers::*;
use ramona_core::denise::support::{PAL_LINE_CCKS, TimedWrite, render_line};
use ramona_core::denise::timing::{BITPLANE_OUTPUT_DELAY, LISAID};
use ramona_core::denise::{Config, Denise, Pixel, Revision, VerticalState};

use denise_common::{
    Rng, bpldat, color, index_of_position, normal_setup, sprctl, sprdata, sprdatb, sprpos,
};

/// BPLCON0 bit 4: eight planes.
const EIGHT: u16 = 0x0010;
const HIRES: u16 = 0x8000;
const SHRES: u16 = 0x0040;
const HOMOD: u16 = 0x0800;
const DUAL: u16 = 0x0400;
/// The colour clock in which the tests load the planes: the first pixel is
/// then inside the normal display window.
const LOAD: u16 = 0x60;

fn chip(revision: Revision) -> Denise {
    Denise::new(Config {
        revision,
        extra_half_brite: true,
    })
}

/// A colour of 24 bits for each register, all different.
fn colour(n: usize) -> u32 {
    let n = n as u32;
    n << 16 | (255 - n) << 8 | (n * 7 + 3) & 0xFF
}

/// Lisa with the normal display window and all 256 colours loaded.
fn lisa() -> Denise {
    let mut denise = chip(Revision::Aga);
    denise.write_register(DIWSTRT, 0x2C81);
    denise.write_register(DIWSTOP, 0x2CC1);
    for n in 0..256 {
        set_colour(&mut denise, n, colour(n));
    }
    denise.write_register(BPLCON3, 0x0C00);
    denise
}

/// Writes a colour in its two halves, the upper one first.
fn set_colour(denise: &mut Denise, n: usize, colour: u32) {
    let half = |at: u32| {
        (colour >> (8 + at) & 0xF00 | colour >> (4 + at) & 0x0F0 | colour >> at & 0xF) as u16
    };
    let bank = 0x0C00 | (n as u16 / 32) << 13;
    denise.write_register(BPLCON3, bank);
    denise.write_register(color(n as u16 % 32), half(4));
    denise.write_register(BPLCON3, bank | 0x0200);
    denise.write_register(color(n as u16 % 32), half(0));
}

/// The 24 bits of a pixel.
fn full(pixel: Pixel) -> u32 {
    let half = |part: u16| {
        let part = u32::from(part);
        (part & 0xF00) << 8 | (part & 0x0F0) << 4 | part & 0x00F
    };
    half(pixel.rgb) << 4 | half(pixel.fine)
}

/// One line by colour clock; `before` is called before each colour clock.
fn line(denise: &mut Denise, mut before: impl FnMut(u16, &mut Denise)) -> Vec<u32> {
    let mut out = Vec::new();
    for h in 0..PAL_LINE_CCKS {
        before(h, denise);
        out.extend(denise.tick(h, VerticalState::DISPLAY).map(full));
    }
    out
}

/// Loads up to 64 pixels, given by their plane bits, into the planes.
fn load(denise: &mut Denise, pixels: &[u8]) {
    for plane in (0..8u16).rev() {
        let mut words = [0u16; 4];
        for (i, value) in pixels.iter().enumerate() {
            words[i / 16] |= u16::from(value >> plane & 1) << (15 - i % 16);
        }
        let count = pixels.len().div_ceil(16);
        denise.write_wide(BPL1DAT + 2 * plane, &words[..count]);
    }
}

/// The index of the first pixel of planes loaded at [`LOAD`].
const FIRST: usize = 4 * LOAD as usize + 2 * BITPLANE_OUTPUT_DELAY as usize;

/// A line in which `pixels` are loaded once.
fn shown(denise: &mut Denise, pixels: &[u8]) -> Vec<u32> {
    line(denise, |h, denise| {
        if h == LOAD {
            load(denise, pixels);
        }
    })
}

#[test]
fn what_the_original_chip_shows_lisa_shows_too() {
    let mut rng = Rng::new(0xA6A);
    for round in 0..400 {
        let mut writes: Vec<TimedWrite> = normal_setup();
        let hires = rng.chance(30);
        // Hold-and-modify in high resolution and a plane count of 7 mean
        // more on Lisa. The count stays the same in the line: Lisa loads
        // only the planes that are on (see
        // `only_the_planes_that_are_on_are_loaded`).
        let planes = rng.below(7) as u16;
        let control = |rng: &mut Rng| {
            let modes = if hires {
                [0, DUAL, 0, DUAL]
            } else {
                [0, DUAL, HOMOD, 0]
            };
            planes << 12 | rng.pick(&modes) | if hires { HIRES } else { 0 }
        };
        writes.push((0, BPLCON0, control(&mut rng)));
        writes.push((0, BPLCON1, rng.next_u16() & 0xFF));
        writes.push((0, BPLCON2, rng.next_u16() & 0x7F));
        writes.push((0, CLXCON, rng.next_u16()));
        for n in 0..8 {
            writes.push((0, sprpos(n), 0x2C40 + rng.below(0xA0) as u16));
            writes.push((0, sprctl(n), rng.next_u16() & 0xFFE7));
            writes.push((0, sprdatb(n), rng.next_u16()));
            if rng.chance(70) {
                writes.push((0, sprdata(n), rng.next_u16()));
            }
        }
        for h in 1..PAL_LINE_CCKS {
            if h % 4 == 3 {
                for plane in (1..=6).rev() {
                    if plane == 1 || rng.chance(80) {
                        writes.push((h, bpldat(plane), rng.next_u16()));
                    }
                }
            }
            if rng.chance(6) {
                let n = rng.below(8) as u16;
                writes.push(match rng.below(8) {
                    0 => (h, BPLCON0, control(&mut rng)),
                    1 => (h, BPLCON1, rng.next_u16() & 0xFF),
                    2 => (h, BPLCON2, rng.next_u16() & 0x7F),
                    3 => (h, color(rng.below(32) as u16), rng.next_u16()),
                    4 => (h, sprdata(n), rng.next_u16()),
                    5 => (h, sprpos(n), 0x2C40 + rng.below(0xA0) as u16),
                    6 => (h, sprctl(n), rng.next_u16() & 0xFFE7),
                    _ => (h, DIWSTOP, 0x2C00 | rng.below(0x100) as u16),
                });
            }
        }
        let (mut original, mut aga) = (chip(Revision::Original), chip(Revision::Aga));
        for pass in 0..2 {
            let expected = render_line(&mut original, VerticalState::DISPLAY, &writes);
            let got = render_line(&mut aga, VerticalState::DISPLAY, &writes);
            for (i, (expected, got)) in expected.iter().zip(&got).enumerate() {
                assert_eq!(
                    got.rgb, expected.rgb,
                    "round {round}, pass {pass}, pixel {i}"
                );
            }
            assert_eq!(aga.peek_clxdat(), original.peek_clxdat(), "round {round}");
        }
        assert_eq!(aga.read_register(CLXDAT), original.read_register(CLXDAT));
        assert_eq!(aga.peek_clxdat(), 0);
    }
}

#[test]
fn eight_planes_choose_among_256_colours_of_24_bits() {
    let mut denise = lisa();
    denise.write_register(BPLCON0, EIGHT);
    for start in (0..256).step_by(64) {
        let pixels: Vec<u8> = (0..64).map(|i| (start + i) as u8).collect();
        let line = shown(&mut denise, &pixels);
        for (i, value) in pixels.iter().enumerate() {
            let expected = colour(usize::from(*value));
            assert_eq!(line[FIRST + 2 * i], expected, "{value}");
            assert_eq!(line[FIRST + 2 * i + 1], expected, "{value}");
        }
        assert_eq!(line[FIRST - 1], colour(0));
        assert_eq!(line[FIRST + 128], colour(0));
    }
}

#[test]
fn seven_planes_leave_the_eighth_out_and_killehb_gives_64_colours() {
    let mut denise = lisa();
    let pixels = [0xFF, 0x7F, 0x3F, 0x21, 0x01];
    let with = |denise: &mut Denise, con0, con2| {
        denise.write_register(BPLCON0, con0);
        denise.write_register(BPLCON2, con2);
        let line = shown(denise, &pixels);
        [0, 1, 2, 3, 4].map(|i| line[FIRST + 2 * i])
    };
    let colours = |numbers: [usize; 5]| numbers.map(colour);
    assert_eq!(with(&mut denise, 0x7000, 0), colours([127, 127, 63, 33, 1]));
    assert_eq!(
        with(&mut denise, 0x6000, 0x0200),
        colours([63, 63, 63, 33, 1])
    );
    let half = |n| colour(n) >> 1 & 0x7F_7F7F;
    assert_eq!(
        with(&mut denise, 0x6000, 0),
        [half(31), half(31), half(31), half(1), colour(1)]
    );
}

#[test]
fn bplcon4_changes_the_number_of_the_colour_and_not_the_border() {
    let mut denise = lisa();
    denise.write_register(BPLCON0, EIGHT);
    denise.write_register(BPLCON4, 0x5A11);
    let line = shown(&mut denise, &[0x00, 0x5A, 0xFF]);
    assert_eq!(line[FIRST], colour(0x5A));
    assert_eq!(line[FIRST + 2], colour(0));
    assert_eq!(line[FIRST + 4], colour(0xA5));
    assert_eq!(line[index_of_position(0x80)], colour(0));
    assert_eq!(line[index_of_position(0x81)], colour(0x5A));
}

#[test]
fn hold_and_modify_with_eight_planes_changes_six_bits_of_a_component() {
    let mut denise = lisa();
    denise.write_register(BPLCON0, EIGHT | HOMOD);
    // The two lowest planes say what to do: register, blue, red, green.
    let line = shown(
        &mut denise,
        &[0b1010_1000, 0b1111_0001, 0b0011_0010, 0b1001_0111],
    );
    let first = colour(0b10_1010);
    let blue = first & 0xFF_FF03 | 0b1111_0000;
    let red = blue & 0x03_FFFF | 0b0011_0000 << 16;
    let green = red & 0xFF_03FF | 0b1001_0100 << 8;
    assert_eq!(
        [0, 1, 2, 3].map(|i| line[FIRST + 2 * i]),
        [first, blue, red, green]
    );
}

#[test]
fn the_second_playfield_has_four_planes_and_a_place_among_the_colours() {
    let mut denise = lisa();
    denise.write_register(BPLCON0, EIGHT | DUAL);
    // Both playfields at 1111, then each alone: planes 1, 3, 5, 7 and 2, 4,
    // 6, 8.
    let pixels = [0xFF, 0b0101_0001, 0b1000_0010, 0];
    for (code, offset) in [0, 2, 4, 8, 16, 32, 64, 128].into_iter().enumerate() {
        denise.write_register(BPLCON3, (code as u16) << 10);
        denise.write_register(BPLCON2, 0x0000);
        let line = shown(&mut denise, &pixels);
        let seen = [0, 1, 2, 3].map(|i| line[FIRST + 2 * i]);
        assert_eq!(seen, [15, 13, offset + 9, 0].map(colour), "code {code}");
        denise.write_register(BPLCON2, 0x0040);
        let line = shown(&mut denise, &pixels);
        assert_eq!(line[FIRST], colour(offset + 15), "code {code}");
    }
}

#[test]
fn each_playfield_scrolls_by_up_to_255_steps_of_35_ns() {
    let mut denise = lisa();
    // Two planes in SuperHires. Pixels of 35 ns in pairs, so that a step of
    // one is seen as a mean.
    // Four words: the whole range (HowToCode, "with either 2x or 4x Fetch
    // Mode").
    denise.write_register(0x1FC, 3);
    denise.write_register(BPLCON0, 0x2000 | SHRES);
    for delay in [0u16, 1, 2, 3, 4, 5, 8, 60, 63, 64, 130, 255] {
        let bits = (delay >> 6) << 10 | (delay >> 2 & 0xF) | (delay & 3) << 8;
        for (shift, value) in [(0, 1usize), (4, 2)] {
            denise.write_register(BPLCON1, bits << shift);
            let line = shown(&mut denise, &[value as u8; 2]);
            let start = 2 * FIRST + usize::from(delay);
            // Half-pixels that are lit, counted over the whole line.
            let mut lit = vec![0; line.len()];
            for half in [start, start + 1] {
                lit[half / 2] += 1;
            }
            for (i, lit) in lit.iter().enumerate() {
                let expected = match lit {
                    0 => colour(0),
                    1 => mean(colour(0), colour(value)),
                    _ => colour(value),
                };
                assert_eq!(line[i], expected, "delay {delay}, plane {value}, pixel {i}");
            }
        }
    }
}

/// The mean per component, a half rounded up.
fn mean(a: u32, b: u32) -> u32 {
    [16, 8, 0]
        .map(|at| ((a >> at & 0xFF) + (b >> at & 0xFF)).div_ceil(2) << at)
        .iter()
        .sum()
}

/// Puts sprite `n` at `hstart` (in steps of 35 ns) with one line of data.
fn sprite(denise: &mut Denise, n: u16, hstart: u16, control: u16, a: &[u16], b: &[u16]) {
    denise.write_register(sprpos(n), 0x2C00 | hstart >> 3);
    let low = (hstart >> 2 & 1) | (hstart >> 1 & 1) << 4 | (hstart & 1) << 3;
    denise.write_register(sprctl(n), 0x2D00 | control | low);
    denise.write_wide(sprdatb(n), b);
    denise.write_wide(sprdata(n), a);
}

#[test]
fn sprites_are_up_to_64_pixels_wide_in_three_resolutions() {
    let hstart = 4 * 0xA0;
    let words = [0x8001, 0x0180, 0xFFFF, 0x8001];
    for count in [1, 2, 4] {
        for (resolution, units) in [(0x0000, 4), (0x0040, 4), (0x0080, 2), (0x00C0, 1)] {
            let mut denise = lisa();
            denise.write_register(BPLCON3, 0x0C00 | resolution);
            sprite(&mut denise, 0, hstart, 0, &words[..count], &[0]);
            let line = line(&mut denise, |_, _| {});
            let first = index_of_position(0xA0);
            let lit = |unit: usize| {
                let pixel = unit / units;
                pixel < 16 * count && words[pixel / 16] & 0x8000 >> (pixel % 16) != 0
            };
            for i in 0..140 {
                let expected = match (lit(2 * i), lit(2 * i + 1)) {
                    (false, false) => colour(0),
                    (true, true) => colour(17),
                    _ => mean(colour(0), colour(17)),
                };
                assert_eq!(
                    line[first + i],
                    expected,
                    "{count} words, {units} units, {i}"
                );
            }
        }
    }
}

#[test]
fn a_sprite_starts_at_any_35_ns() {
    for step in 0..8 {
        let mut denise = lisa();
        denise.write_register(BPLCON3, 0x0CC0);
        sprite(&mut denise, 3, 4 * 0xA0 + step, 0, &[0xF000], &[0]);
        let line = line(&mut denise, |_, _| {});
        let first = index_of_position(0xA0);
        let start = usize::from(step);
        for i in 0..8 {
            let lit = (2 * i..2 * i + 2)
                .filter(|unit| (start..start + 4).contains(unit))
                .count();
            let expected = match lit {
                0 => colour(0),
                1 => mean(colour(0), colour(21)),
                _ => colour(21),
            };
            assert_eq!(line[first + i], expected, "step {step}, pixel {i}");
        }
    }
}

#[test]
fn bplcon4_gives_even_and_odd_sprites_palettes_of_their_own() {
    let mut denise = lisa();
    denise.write_register(BPLCON4, 0x00A3);
    sprite(&mut denise, 2, 4 * 0x90, 0, &[0xFFFF], &[0]);
    sprite(&mut denise, 3, 4 * 0xB0, 0, &[0xFFFF], &[0xFFFF]);
    sprite(&mut denise, 4, 4 * 0xD0, 0, &[0xFFFF], &[0]);
    sprite(&mut denise, 5, 4 * 0xD0, 0x0080, &[0], &[0xFFFF]);
    let line = line(&mut denise, |_, _| {});
    assert_eq!(line[index_of_position(0x90)], colour(0xA5));
    assert_eq!(line[index_of_position(0xB0)], colour(0x37));
    assert_eq!(line[index_of_position(0xD0)], colour(0x39));
}

#[test]
fn sprites_show_over_the_border_if_a_program_asks_for_it() {
    for (con0, con3, over, border) in [
        (0x0000, 0x0C02, false, colour(0)),
        (0x0001, 0x0C02, true, colour(0)),
        (0x0001, 0x0C20, false, 0),
        (0x0001, 0x0C22, true, 0),
    ] {
        let mut denise = lisa();
        denise.write_register(BPLCON0, con0);
        denise.write_register(BPLCON3, con3);
        sprite(&mut denise, 0, 4 * 0x79, 0, &[0xFFFF], &[0]);
        let line = line(&mut denise, |_, _| {});
        let at = |x| line[index_of_position(x)];
        assert_eq!(at(0x78), border);
        assert_eq!(at(0x79), if over { colour(17) } else { border });
        assert_eq!(at(0x81), colour(17), "inside the window");
    }
}

#[test]
fn clxcon2_compares_planes_7_and_8() {
    let collides = |clxcon2: u16, pixel: u8| {
        let mut denise = lisa();
        denise.write_register(BPLCON0, EIGHT);
        // Planes 1 to 6 are not compared; only the odd planes against the
        // even ones are looked at.
        denise.write_register(CLXCON, 0);
        denise.write_register(CLXCON2, clxcon2);
        line(&mut denise, |h, denise| {
            if h % 8 == 0 {
                load(denise, &[pixel; 16]);
            }
        });
        denise.read_register(CLXDAT);
        // A second line: the first has background at its left end.
        line(&mut denise, |h, denise| {
            if h % 8 == 0 {
                load(denise, &[pixel; 16]);
            }
        });
        denise.read_register(CLXDAT) == Some(1)
    };
    assert!(collides(0x0000, 0x00));
    assert!(collides(0x00C3, 0xC0));
    assert!(!collides(0x00C3, 0x40));
    assert!(!collides(0x00C3, 0x80));
    assert!(collides(0x0041, 0x40));
    assert!(collides(0x0080, 0x40));
    assert!(!collides(0x0080, 0x80));
}

#[test]
fn the_reset_line_puts_the_new_registers_back() {
    let mut denise = lisa();
    denise.write_register(BPLCON0, EIGHT);
    denise.write_register(BPLCON3, 0xE200);
    denise.write_register(BPLCON4, 0xFF00);
    denise.reset_line();
    // Bank 0, the upper halves.
    denise.write_register(color(1), 0x0ABC);
    let line = shown(&mut denise, &[1]);
    assert_eq!(line[FIRST], 0xAA_BBCC);
    assert_eq!(denise.read_register(DENISEID), Some(LISAID));
}

#[test]
fn the_width_of_a_piece_can_change_after_one_that_came_late() {
    const FMODE: u16 = 0x1FC;
    const HIRES: u16 = 0x8000;
    for late in 0..32 {
        for fmode in 0..4 {
            for resolution in [0, HIRES, SHRES] {
                let mut denise = lisa();
                denise.write_register(BPLCON0, 0x1000);
                denise.write_register(FMODE, 3);
                // A piece of four words, then another width, then a new piece.
                let line = line(&mut denise, |h, denise| match h {
                    _ if h == 0x3F + late => load(denise, &[1; 64]),
                    _ if h == 0x44 + late => {
                        denise.write_register(FMODE, fmode);
                        denise.write_register(BPLCON0, 0x1000 | resolution);
                    }
                    0x9F => load(denise, &[1; 64]),
                    _ => {}
                });
                // $9F is in time for a place of every width.
                let start = 4 * 0x9F + 2 * usize::from(BITPLANE_OUTPUT_DELAY);
                assert_eq!(line[start], colour(1), "{late} {fmode} {resolution:04X}");
            }
        }
    }
}

#[test]
fn the_scroll_range_is_as_wide_as_a_fetch() {
    // One plane in low resolution. The delay asked for, and the one that
    // counts with fetches of one, two and four words: 16, 32 and 64 pixels.
    for (fmode, range) in [(0u16, 16usize), (1, 32), (2, 32), (3, 64)] {
        for pixels in [0u16, 5, 15, 16, 21, 31, 32, 47, 63] {
            let mut denise = lisa();
            denise.write_register(0x1FC, fmode);
            denise.write_register(BPLCON0, 0x1000);
            let bits = (pixels >> 4) << 10 | (pixels & 0xF);
            denise.write_register(BPLCON1, bits);
            // At $5F a piece of every width is in time for its place.
            let line = line(&mut denise, |h, denise| {
                if h == 0x5F {
                    load(denise, &[1]);
                }
            });
            let lit: Vec<usize> = (0..line.len()).filter(|&i| line[i] == colour(1)).collect();
            // A low-resolution pixel is two pixels of the line.
            let expected = FIRST - 4 + 2 * (usize::from(pixels) % range);
            assert_eq!(
                lit,
                (expected..expected + 2).collect::<Vec<_>>(),
                "FMODE {fmode}, {pixels}"
            );
        }
    }
}

#[test]
fn only_the_planes_that_are_on_are_loaded() {
    // One plane is on when the pixels are loaded, two before they are
    // shown: the second plane shows nothing of what it holds.
    let mut denise = lisa();
    denise.write_register(BPLCON0, 0x1000);
    let line = line(&mut denise, |h, denise| {
        if h == LOAD {
            load(denise, &[3; 16]);
        }
        if h == LOAD + 1 {
            denise.write_register(BPLCON0, 0x2000);
        }
    });
    assert_eq!(line[FIRST..FIRST + 32], [colour(1); 32]);
}
