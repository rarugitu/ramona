//! The enhanced Denise (AHRM appendix C): SuperHires with its colour
//! registers and sprite positions, border blank, KILLEHB, and the bits that
//! are stored and change nothing.

mod denise_common;

use ramona_core::denise::registers::*;
use ramona_core::denise::superhires::pair_mean;
use ramona_core::denise::support::{TimedWrite, render_line};
use ramona_core::denise::{Config, Denise, Revision, VerticalState};

use denise_common::{
    Rng, bpldat, color, index_of_position, load_planes, normal_setup, palette, sprctl, sprdata,
    sprdatb, sprpos,
};

const SHRES: u16 = 0x0040;
const ENBPLCN3: u16 = 0x0001;
const BRDRBLNK: u16 = 0x0020;
const KILLEHB: u16 = 0x0200;

fn chip(revision: Revision) -> Denise {
    Denise::new(Config {
        revision,
        extra_half_brite: true,
    })
}

/// One line inside the vertical window, by colour clock.
fn line(revision: Revision, writes: &[TimedWrite]) -> Vec<u16> {
    line_in(revision, VerticalState::DISPLAY, writes)
}

fn line_in(revision: Revision, vertical: VerticalState, writes: &[TimedWrite]) -> Vec<u16> {
    render_line(&mut chip(revision), vertical, writes)
        .iter()
        .map(|pixel| pixel.rgb)
        .collect()
}

/// Four colours of two bits per component, as twelve bits with the values
/// in the upper two bits of each component: what the manual calls
/// `ab-- cd-- ef--`.
const FOUR: [u16; 4] = [0x0048, 0x0C40, 0x04C8, 0x0C8C];
/// The same for the sprites, colours 16 to 19.
const FOUR_SPRITES: [u16; 4] = [0x0000, 0x0CC0, 0x008C, 0x0844];

/// The value of colour register `n` by the tables on book pages 301 and
/// 302: "register 01: g h a b | i j c d | k l e f", and so on.
fn encoded(colours: [u16; 4], n: usize) -> u16 {
    colours[n & 3] | colours[n >> 2] >> 2
}

/// Writes that set the display window and fill the 32 registers for
/// SuperHires.
fn superhires_setup() -> Vec<TimedWrite> {
    let mut writes = vec![(0, DIWSTRT, 0x2C81), (0, DIWSTOP, 0x2CC1)];
    for n in 0..16usize {
        writes.push((0, color(n as u16), encoded(FOUR, n)));
        writes.push((0, color(16 + n as u16), encoded(FOUR_SPRITES, n)));
    }
    writes
}

/// The colour a pair of SuperHires pixels of the colours `left` and
/// `right` (two bits per component, in the upper bits) gives: per component
/// the mean of `5 * value`, rounded.
fn mean(left: u16, right: u16) -> u16 {
    let component = |shift: u16| {
        let value = |colour: u16| f64::from(colour >> (shift + 2) & 3) * 5.0;
        ((value(left) + value(right)) / 2.0 + 0.5).floor() as u16
    };
    component(8) << 8 | component(4) << 4 | component(0)
}

#[test]
fn the_colour_registers_follow_the_tables_of_the_manual() {
    // A few rows of the table as they are printed.
    let (c0, c1, c2) = (FOUR[0], FOUR[1], FOUR[2]);
    assert_eq!(encoded(FOUR, 0x0), c0 | c0 >> 2); // a b a b
    assert_eq!(encoded(FOUR, 0x1), c1 | c0 >> 2); // g h a b
    assert_eq!(encoded(FOUR, 0x4), c0 | c1 >> 2); // a b g h
    assert_eq!(encoded(FOUR, 0x6), c2 | c1 >> 2); // m n g h
    for n in 0..16 {
        assert_eq!(
            pair_mean(encoded(FOUR, n)),
            mean(FOUR[n & 3], FOUR[n >> 2]),
            "register {n}"
        );
    }
}

#[test]
fn a_superhires_word_is_sixteen_pixels_of_35_ns() {
    // "a 35ns pixel display rate - twice the horizontal resolution of Hires
    // mode": the sixteen bits of a word are eight pixels of the output,
    // two colour clocks.
    let mut rng = Rng::new(1);
    for _ in 0..200 {
        let (plane1, plane2) = (rng.next_u16(), rng.next_u16());
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, 0x2000 | SHRES));
        // Colour clock $3F: the word appears from colour clock $45, at
        // position $81, the left edge of the normal window.
        writes.extend(load_planes(0x3F, [plane1, plane2, 0, 0, 0, 0]));
        let line = line(Revision::Enhanced, &writes);
        let start = index_of_position(0x81);
        assert_eq!(start, 0x45 * 4);
        let value = |bit: usize| {
            usize::from(plane1 << bit >> 15 & 1) | usize::from(plane2 << bit >> 15 & 1) << 1
        };
        for pair in 0..8 {
            let expected = mean(FOUR[value(2 * pair)], FOUR[value(2 * pair + 1)]);
            assert_eq!(line[start + pair], expected, "pair {pair}");
        }
        assert_eq!(line[start + 8], mean(FOUR[0], FOUR[0]), "then background");
        assert_eq!(line[start - 1], mean(FOUR[0], FOUR[0]), "before: border");
    }
}

#[test]
fn words_every_two_colour_clocks_join_without_a_gap() {
    let mut writes = superhires_setup();
    writes.push((0, BPLCON0, 0x1000 | SHRES));
    for unit in 0..80u16 {
        writes.push((0x3F + 2 * unit, bpldat(1), 0xFFFF));
    }
    let line = line(Revision::Enhanced, &writes);
    let start = index_of_position(0x81);
    // To the end of the line; the last pixels of the window come out in the
    // first colour clocks of the next one.
    for (x, &rgb) in line[start..].iter().enumerate() {
        assert_eq!(rgb, mean(FOUR[1], FOUR[1]), "pixel {x}");
    }
}

#[test]
fn scrolling_in_superhires_counts_low_resolution_pixels() {
    for scroll in 0..16u16 {
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, 0x1000 | SHRES));
        writes.push((0, BPLCON1, scroll));
        writes.push((0x3F, bpldat(1), 0xF000));
        let line = line(Revision::Enhanced, &writes);
        let start = index_of_position(0x81) + 2 * usize::from(scroll);
        assert_eq!(line[start], mean(FOUR[1], FOUR[1]));
        assert_eq!(line[start + 1], mean(FOUR[1], FOUR[1]));
        assert_eq!(line[start + 2], mean(FOUR[0], FOUR[0]));
    }
}

#[test]
fn the_original_chip_has_no_superhires() {
    let mut rng = Rng::new(2);
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x2000));
    for unit in 0..20u16 {
        let words = [rng.next_u16(), rng.next_u16(), 0, 0, 0, 0];
        writes.extend(load_planes(0x3F + 8 * unit, words));
    }
    let lores = line(Revision::Original, &writes);
    writes.push((0, BPLCON0, 0x2000 | SHRES));
    assert_eq!(line(Revision::Original, &writes), lores);
    assert_ne!(line(Revision::Enhanced, &writes), lores);
}

#[test]
fn superhires_wins_over_hires_and_hold_and_modify_has_no_effect_in_it() {
    // "HIRES: Set it to zero if SHRES enabled", "HAM: Incompatible w/
    // SuperHires mode".
    let mut writes = superhires_setup();
    writes.extend(load_planes(0x3F, [0x5A5A, 0x3C3C, 0, 0, 0, 0]));
    let with = |bplcon0: u16| {
        let mut writes = writes.clone();
        writes.push((0, BPLCON0, bplcon0));
        line(Revision::Enhanced, &writes)
    };
    let plain = with(0x2000 | SHRES);
    assert_eq!(with(0xA000 | SHRES), plain);
    assert_eq!(with(0x2800 | SHRES), plain);
}

#[test]
fn sprites_in_superhires_use_the_upper_sixteen_registers() {
    for n in 0..8u16 {
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, 0x1000 | SHRES));
        writes.push((0, BPLCON2, 0x0024));
        // Pixels 1, 2, 3 of the sprite at position $A0.
        writes.push((0, sprpos(n), 0x0050));
        writes.push((0, sprctl(n), 0));
        writes.push((0, sprdatb(n), 0x6000));
        writes.push((0, sprdata(n), 0xA000));
        let line = line(Revision::Enhanced, &writes);
        let start = index_of_position(0xA0);
        // A sprite pixel is two pixels of the output wide.
        for (x, value) in [1, 1, 2, 2, 3, 3].into_iter().enumerate() {
            let colour = FOUR_SPRITES[value];
            assert_eq!(line[start + x], mean(colour, colour), "sprite {n}, {x}");
        }
        assert_eq!(line[start + 6], mean(FOUR[0], FOUR[0]));
        assert_eq!(line[start - 1], mean(FOUR[0], FOUR[0]));
    }
}

#[test]
fn a_sprite_behind_the_playfield_shows_between_superhires_pixels() {
    // Plane 1 is on in every second SuperHires pixel; the sprite is behind
    // the playfield (PF2P = 0), and so covers the other ones.
    let mut writes = superhires_setup();
    writes.push((0, BPLCON0, 0x1000 | SHRES));
    writes.push((0, BPLCON2, 0));
    writes.push((0x3F, bpldat(1), 0xAAAA));
    writes.push((0, sprpos(0), 0x0040));
    writes.push((0, sprctl(0), 1));
    writes.push((0, sprdata(0), 0xC000));
    let line = line(Revision::Enhanced, &writes);
    let start = index_of_position(0x81);
    for x in 0..4 {
        assert_eq!(line[start + x], mean(FOUR[1], FOUR_SPRITES[1]), "{x}");
    }
    for x in 4..8 {
        assert_eq!(line[start + x], mean(FOUR[1], FOUR[0]), "{x}");
    }
}

#[test]
fn shsh1_moves_a_sprite_by_70_ns_in_superhires_only() {
    // "SHSH1 Start horizontal (SHR mode) 70ns increment"; "70ns sprite
    // positions are only available in SuperHires mode"; SHSH0 is
    // "unimplemented".
    let first = |revision: Revision, bplcon0: u16, ctl: u16| {
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, bplcon0));
        writes.push((0, sprpos(3), 0x0050));
        writes.push((0, sprctl(3), ctl));
        writes.push((0, sprdata(3), 0x8001));
        let line = line(revision, &writes);
        let background = line[index_of_position(0x90)];
        let shown: Vec<usize> = (index_of_position(0x90)..index_of_position(0xC0))
            .filter(|&x| line[x] != background)
            .collect();
        // Two sprite pixels of two output pixels each, fourteen sprite
        // pixels apart.
        let start = shown[0];
        assert_eq!(shown, [start, start + 1, start + 30, start + 31]);
        start - index_of_position(0xA0)
    };
    let shres = 0x1000 | SHRES;
    assert_eq!(first(Revision::Enhanced, shres, 0x0000), 0);
    assert_eq!(first(Revision::Enhanced, shres, 0x0010), 1);
    assert_eq!(first(Revision::Enhanced, shres, 0x0001), 2);
    assert_eq!(first(Revision::Enhanced, shres, 0x0011), 3);
    assert_eq!(first(Revision::Enhanced, shres, 0x0008), 0);
    assert_eq!(first(Revision::Enhanced, 0x9000, 0x0010), 0);
    assert_eq!(first(Revision::Enhanced, 0x1000, 0x0010), 0);
    assert_eq!(first(Revision::Original, 0x1000, 0x0010), 0);
}

#[test]
fn a_dual_playfield_in_superhires_shows_the_playfield_in_front() {
    let with = |bplcon2: u16| {
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, 0x2400 | SHRES));
        writes.push((0, BPLCON2, bplcon2));
        // Pairs: both playfields, playfield 1, playfield 2, nothing.
        writes.extend(load_planes(0x3F, [0xF000, 0xCC00, 0, 0, 0, 0]));
        let line = line(Revision::Enhanced, &writes);
        let start = index_of_position(0x81);
        [0, 1, 2, 3].map(|x| line[start + x])
    };
    let same = |n: usize| mean(FOUR[n], FOUR[n]);
    assert_eq!(with(0x0000), [same(1), same(1), same(2), same(0)]);
    assert_eq!(with(0x0040), [same(2), same(1), same(2), same(0)]);
}

#[test]
fn border_blank_needs_both_bits_and_the_enhanced_chip() {
    let mut writes = normal_setup();
    writes.push((0, color(0), 0x0ABC));
    let border = index_of_position(0x80);
    let inside = index_of_position(0x81);
    let with = |revision: Revision, bplcon0: u16, bplcon3: u16| {
        let mut writes = writes.clone();
        writes.push((0, BPLCON0, bplcon0));
        writes.push((0, BPLCON3, bplcon3));
        let line = line(revision, &writes);
        assert_eq!(line[inside], line[index_of_position(0x1C0)]);
        assert_eq!(line[border], line[index_of_position(0x1C1)]);
        (line[border], line[inside])
    };
    assert_eq!(
        with(Revision::Enhanced, ENBPLCN3, BRDRBLNK),
        (0x0000, 0x0ABC)
    );
    assert_eq!(with(Revision::Enhanced, 0, BRDRBLNK), (0x0ABC, 0x0ABC));
    assert_eq!(with(Revision::Enhanced, ENBPLCN3, 0), (0x0ABC, 0x0ABC));
    // "Border opaque" is for a genlock.
    assert_eq!(with(Revision::Enhanced, ENBPLCN3, 0x0010), (0x0ABC, 0x0ABC));
    assert_eq!(
        with(Revision::Original, ENBPLCN3, BRDRBLNK),
        (0x0ABC, 0x0ABC)
    );
    // Above and below the window everything is border.
    let mut writes = writes.clone();
    writes.push((0, BPLCON0, ENBPLCN3));
    writes.push((0, BPLCON3, BRDRBLNK));
    let line = line_in(Revision::Enhanced, VerticalState::BORDER, &writes);
    assert!(line.iter().all(|&rgb| rgb == 0));
}

#[test]
fn killehb_turns_extra_half_brite_off() {
    let with = |revision: Revision, bplcon2: u16| {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x6000));
        writes.push((0, BPLCON2, bplcon2));
        writes.extend(load_planes(0x3F, [0x8000, 0, 0, 0, 0, 0xFFFF]));
        let line = line(revision, &writes);
        line[index_of_position(0x81)]
    };
    let half = palette(1) >> 1 & 0x0777;
    assert_eq!(with(Revision::Enhanced, 0), half);
    assert_eq!(with(Revision::Enhanced, KILLEHB), palette(1));
    assert_eq!(with(Revision::Original, KILLEHB), half);
}

#[test]
fn the_genlock_bits_change_no_pixel() {
    // BPLCON2 bits 14 to 10 (ZDBPSEL, ZDBPEN, ZDCTEN), BPLCON3 bit 4
    // (BRDNTRAN), BPLCON0 bits 5 and 4 (BPLHWRM, SPRHWRM, not explained).
    let mut rng = Rng::new(3);
    for bplcon0 in [0x5000u16, 0xC000, 0x6800, 0x2040] {
        let mut writes = normal_setup();
        for unit in 0..40u16 {
            let words = std::array::from_fn(|_| rng.next_u16());
            writes.extend(load_planes(0x3F + 4 * unit, words));
        }
        writes.push((0, sprpos(1), 0x0060));
        writes.push((0, sprdata(1), 0xF0F0));
        writes.push((0, BPLCON0, bplcon0 | ENBPLCN3));
        writes.push((0, BPLCON2, 0x0024));
        let plain = line(Revision::Enhanced, &writes);
        writes.push((0, BPLCON0, bplcon0 | ENBPLCN3 | 0x0030));
        writes.push((0, BPLCON2, 0x7C24));
        writes.push((0, BPLCON3, 0x0010));
        assert_eq!(line(Revision::Enhanced, &writes), plain);
    }
}

#[test]
fn collisions_are_found_in_either_pixel_of_a_pair() {
    for word in [0x8000u16, 0x4000] {
        let mut denise = chip(Revision::Enhanced);
        let mut writes = superhires_setup();
        writes.push((0, BPLCON0, 0x1000 | SHRES));
        // Plane 1 must be set to collide.
        writes.push((0, CLXCON, 0x0041));
        writes.push((0x3F, bpldat(1), word));
        writes.push((0, sprpos(0), 0x0040));
        writes.push((0, sprctl(0), 1));
        writes.push((0, sprdata(0), 0x8000));
        render_line(&mut denise, VerticalState::DISPLAY, &writes);
        assert_eq!(denise.read_register(CLXDAT).unwrap() & 0x0002, 0x0002);
    }
}
