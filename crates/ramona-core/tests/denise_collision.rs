//! Collision detection: every CLXDAT bit, set by a constructed overlap and
//! not set without it; the enable and match bits of CLXCON; clearing on
//! read.
//!
//! Source: Amiga Hardware Reference Manual (AHRM), chapter 7, "Collision
//! detection", Tables 7-3 and 7-4, and appendix A, CLXCON and CLXDAT.

#[path = "denise_common/mod.rs"]
mod common;

use common::*;
use ramona_core::denise::registers::*;
use ramona_core::denise::support::{TimedWrite, render_line};
use ramona_core::denise::timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW;
use ramona_core::denise::{Denise, VerticalState};

/// CLXCON: planes 1 and 2 enabled, each with the match value 1. The odd
/// planes are then "there" where plane 1 is set and the even planes where
/// plane 2 is set.
const PLANES_1_AND_2: u16 = 0x00C3;

/// An object that can collide.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Object {
    /// The odd-numbered planes ("playfield 1").
    Odd,
    /// The even-numbered planes ("playfield 2").
    Even,
    /// The even-numbered sprite of a group, 0 to 3.
    Group(u16),
}

/// The two objects of each CLXDAT bit, 0 to 14 (AHRM Table 7-3).
const BITS: [(Object, Object); 15] = [
    (Object::Even, Object::Odd),
    (Object::Odd, Object::Group(0)),
    (Object::Odd, Object::Group(1)),
    (Object::Odd, Object::Group(2)),
    (Object::Odd, Object::Group(3)),
    (Object::Even, Object::Group(0)),
    (Object::Even, Object::Group(1)),
    (Object::Even, Object::Group(2)),
    (Object::Even, Object::Group(3)),
    (Object::Group(0), Object::Group(1)),
    (Object::Group(0), Object::Group(2)),
    (Object::Group(0), Object::Group(3)),
    (Object::Group(1), Object::Group(2)),
    (Object::Group(1), Object::Group(3)),
    (Object::Group(2), Object::Group(3)),
];

/// The writes that put sprite `n`, all 16 pixels solid, at position `x`.
fn solid_sprite(n: u16, x: u16) -> Vec<TimedWrite> {
    vec![
        (0x08, sprpos(n), x >> 1),
        (0x08, sprctl(n), x & 1),
        (0x08, sprdata(n), 0xFFFF),
    ]
}

/// The writes that put each of `objects` at the 16 positions from its `x`.
/// For the bitplane objects `x` must be the start of a word ($81 + 16k).
fn place(objects: &[(Object, u16)]) -> Vec<TimedWrite> {
    // The words of planes 1 and 2 by the colour clock of their load. The
    // word that starts at position x is loaded in colour clock (x - 3) / 2,
    // and the word after it is loaded as zeros to end the object.
    let mut words = std::collections::BTreeMap::<u16, (u16, u16)>::new();
    let mut writes = Vec::new();
    for &(object, x) in objects {
        let h = (x - 3) / 2;
        match object {
            Object::Odd => {
                words.entry(h).or_default().0 = 0xFFFF;
                words.entry(h + 8).or_default();
            }
            Object::Even => {
                words.entry(h).or_default().1 = 0xFFFF;
                words.entry(h + 8).or_default();
            }
            Object::Group(group) => writes.extend(solid_sprite(2 * group, x)),
        }
    }
    for (h, (plane1, plane2)) in words {
        writes.push((h, bpldat(2), plane2));
        writes.push((h, BPL1DAT, plane1));
    }
    writes
}

/// Renders a line with the two objects at the given positions and returns
/// CLXDAT.
fn collide(a: (Object, u16), b: (Object, u16), clxcon: u16) -> u16 {
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x2200));
    writes.push((0, CLXCON, clxcon));
    writes.extend(place(&[a, b]));
    let mut denise = Denise::default();
    render_line(&mut denise, VerticalState::DISPLAY, &writes);
    denise.read_register(CLXDAT).unwrap()
}

#[test]
fn every_clxdat_bit_is_set_by_its_overlap_and_only_by_it() {
    for (bit, (a, b)) in BITS.iter().enumerate() {
        // Both at $A1: they overlap, and nothing else is on the line.
        assert_eq!(
            collide((*a, 0xA1), (*b, 0xA1), PLANES_1_AND_2),
            1 << bit,
            "bit {bit}: {a:?} over {b:?}"
        );
        // Next to each other, touching but not overlapping: nothing.
        assert_eq!(
            collide((*a, 0xA1), (*b, 0xB1), PLANES_1_AND_2),
            0,
            "bit {bit}: {a:?} beside {b:?}"
        );
        assert_eq!(
            collide((*a, 0xB1), (*b, 0xA1), PLANES_1_AND_2),
            0,
            "bit {bit}: {b:?} beside {a:?}"
        );
    }
}

#[test]
fn a_one_pixel_overlap_is_enough() {
    // Sprite 0 from $A1 to $B0, sprite 2 from $B0: one position in common.
    let writes = |second: u16| {
        let mut writes = normal_setup();
        writes.push((0, CLXCON, PLANES_1_AND_2));
        writes.extend(place(&[(Object::Group(0), 0xA1)]));
        writes.extend(place(&[(Object::Group(1), second)]));
        writes
    };
    let (mut denise, _) = render(&writes(0xB0));
    assert_eq!(denise.read_register(CLXDAT), Some(1 << 9));
    let (mut denise, _) = render(&writes(0xB1));
    assert_eq!(denise.read_register(CLXDAT), Some(0));
}

#[test]
fn transparent_sprite_pixels_do_not_collide() {
    // Two sprites at the same position whose set bits do not coincide.
    let mut writes = normal_setup();
    writes.push((0, CLXCON, PLANES_1_AND_2));
    for (n, data) in [(0u16, 0xF0F0u16), (2, 0x0F0F)] {
        writes.push((0x08, sprpos(n), 0xA1 >> 1));
        writes.push((0x08, sprctl(n), 1));
        writes.push((0x08, sprdata(n), data));
    }
    let (mut denise, _) = render(&writes);
    assert_eq!(denise.read_register(CLXDAT), Some(0));

    // Either data register makes a pixel solid: A of one against B of the
    // other.
    writes.push((0x09, sprdatb(2), 0x8000));
    let (mut denise, _) = render(&writes);
    assert_eq!(denise.read_register(CLXDAT), Some(1 << 9));
}

#[test]
fn reading_clxdat_clears_it() {
    let mut writes = normal_setup();
    writes.push((0, CLXCON, PLANES_1_AND_2));
    writes.extend(place(&[(Object::Group(0), 0xA1)]));
    writes.extend(place(&[(Object::Group(3), 0xA1)]));
    let (mut denise, _) = render(&writes);
    assert_eq!(denise.peek_clxdat(), 1 << 11);
    assert_eq!(denise.peek_clxdat(), 1 << 11);
    assert_eq!(denise.read_register(CLXDAT), Some(1 << 11));
    assert_eq!(denise.peek_clxdat(), 0);
    assert_eq!(denise.read_register(CLXDAT), Some(0));

    // The sprites are still armed: the next line registers it again.
    render_line(&mut denise, VerticalState::DISPLAY, &[]);
    assert_eq!(denise.read_register(CLXDAT), Some(1 << 11));
}

#[test]
fn collisions_accumulate_until_the_register_is_read() {
    let mut denise = Denise::default();
    let mut writes = normal_setup();
    writes.push((0, CLXCON, PLANES_1_AND_2));
    writes.extend(place(&[(Object::Group(0), 0xA1)]));
    writes.extend(place(&[(Object::Group(1), 0xA1)]));
    render_line(&mut denise, VerticalState::DISPLAY, &writes);
    // Next line: sprite 0 disarmed, sprites 4 and 6 collide instead.
    let mut writes = vec![(0x02, sprctl(0), 0)];
    writes.extend(place(&[(Object::Group(2), 0xC1)]));
    writes.extend(place(&[(Object::Group(3), 0xC1)]));
    render_line(&mut denise, VerticalState::DISPLAY, &writes);
    assert_eq!(denise.read_register(CLXDAT), Some((1 << 9) | (1 << 14)));
}

#[test]
fn odd_numbered_sprites_count_only_when_enabled() {
    // Sprite 1 (odd, group 0) over sprite 2 (group 1): bit 9 needs ENSP1,
    // CLXCON bit 12.
    for (odd, enable_bit) in [(1u16, 12u16), (3, 13), (5, 14), (7, 15)] {
        let group = odd / 2;
        let other = (group + 1) % 4;
        let run = |clxcon: u16| {
            let mut writes = normal_setup();
            writes.push((0, CLXCON, clxcon));
            writes.push((0x08, sprpos(odd), 0xA1 >> 1));
            writes.push((0x08, sprctl(odd), 1));
            writes.push((0x08, sprdata(odd), 0xFFFF));
            writes.extend(place(&[(Object::Group(other), 0xA1)]));
            let (mut denise, _) = render(&writes);
            denise.read_register(CLXDAT).unwrap()
        };
        let expected_bit = BITS
            .iter()
            .position(|pair| {
                *pair
                    == (
                        Object::Group(group.min(other)),
                        Object::Group(group.max(other)),
                    )
            })
            .unwrap();
        assert_eq!(run(PLANES_1_AND_2), 0, "sprite {odd} not enabled");
        assert_eq!(
            run(PLANES_1_AND_2 | (1 << enable_bit)),
            1 << expected_bit,
            "sprite {odd} enabled"
        );
        // The enable bits of the other pairs do not help.
        assert_eq!(
            run(PLANES_1_AND_2 | (0xF000 & !(1 << enable_bit) & !(0x1000 << other))),
            0,
            "sprite {odd}: other enables"
        );
    }
}

#[test]
fn an_enabled_odd_numbered_sprite_collides_with_the_planes() {
    let run = |clxcon: u16| {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x2200));
        writes.push((0, CLXCON, clxcon));
        writes.extend(place(&[(Object::Odd, 0xA1)]));
        writes.push((0x08, sprpos(5), 0xA1 >> 1));
        writes.push((0x08, sprctl(5), 1));
        writes.push((0x08, sprdatb(5), 0xFFFF));
        writes.push((0x08, sprdata(5), 0x0000));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    assert_eq!(run(PLANES_1_AND_2), 0);
    assert_eq!(run(PLANES_1_AND_2 | 0x4000), 1 << 3);
}

#[test]
fn the_match_value_selects_which_plane_state_collides() {
    // Plane 1 enabled with match value 0: the odd planes are "there" where
    // plane 1 is clear. Plane 2 stays enabled with match value 1, and is
    // never set, so the even planes are nowhere.
    let clxcon = 0x00C2;
    let over_set = {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x2200));
        writes.push((0, CLXCON, clxcon));
        // Plane 1 set everywhere, sprite 0 somewhere on it.
        writes.extend((0..28).map(|unit| (7 + 8 * unit, BPL1DAT, 0xFFFF)));
        writes.extend(place(&[(Object::Group(0), 0xA1)]));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    assert_eq!(over_set, 0);

    let over_clear = {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x2200));
        writes.push((0, CLXCON, clxcon));
        writes.extend(place(&[(Object::Group(0), 0xA1)]));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    assert_eq!(over_clear, 1 << 1);
}

#[test]
fn all_enabled_planes_of_a_set_must_match() {
    // Planes 1, 3 and 5 enabled, match values 1, 0, 1: the odd planes are
    // there only where the three bits are exactly that.
    let clxcon = 0x0540 | 0b01_0001;
    for value in 0..8u8 {
        let plane_bits = (value & 1) | ((value & 2) << 1) | ((value & 4) << 2);
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x5200));
        writes.push((0, CLXCON, clxcon));
        writes.extend(load_planes(0x4F, words_from_pixels(&[plane_bits; 16])));
        writes.extend(load_planes(0x57, [0; 6]));
        writes.extend(place(&[(Object::Group(1), 0xA1)]));
        let (mut denise, _) = render(&writes);
        // The even planes have no enabled plane: always there, so sprite 2
        // collides with them (bit 6) wherever it is, and they collide with
        // the odd planes (bit 0) wherever those are.
        let matches = value == 0b101;
        let expected = if matches {
            (1 << 6) | (1 << 2) | 1
        } else {
            1 << 6
        };
        assert_eq!(
            denise.read_register(CLXDAT),
            Some(expected),
            "planes 5, 3, 1 = {value:03b}"
        );
    }
}

#[test]
fn with_no_plane_enabled_the_planes_always_collide() {
    // "If all bitplanes are disabled, collisions will be continuous,
    // regardless of the match values" (AHRM appendix A, CLXCON).
    for clxcon in [0x0000u16, 0x003F, 0x002A] {
        let mut writes = normal_setup();
        writes.push((0, CLXCON, clxcon));
        let (mut denise, _) = render(&writes);
        assert_eq!(
            denise.read_register(CLXDAT),
            Some(1),
            "CLXCON {clxcon:#06X}"
        );

        let mut writes = normal_setup();
        writes.push((0, CLXCON, clxcon));
        writes.extend(place(&[(Object::Group(2), 0xA1)]));
        let (mut denise, _) = render(&writes);
        assert_eq!(
            denise.read_register(CLXDAT),
            Some(1 | (1 << 3) | (1 << 7)),
            "CLXCON {clxcon:#06X}"
        );
    }
}

#[test]
fn collisions_do_not_depend_on_the_display_mode_or_the_priorities() {
    // "Collision detection does not change when you select either single-
    // or dual-playfield mode" (AHRM chapter 7).
    let run = |bplcon0: u16, bplcon2: u16| {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, bplcon0));
        writes.push((0, BPLCON2, bplcon2));
        writes.push((0, CLXCON, PLANES_1_AND_2));
        writes.extend(place(&[(Object::Even, 0xA1)]));
        writes.extend(place(&[(Object::Group(1), 0xA1)]));
        writes.extend(place(&[(Object::Group(3), 0xA5)]));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    let expected = (1 << 6) | (1 << 8) | (1 << 13);
    for bplcon0 in [0x2200, 0x2600, 0x2A00] {
        for bplcon2 in [0x0000, 0x0024, 0x0064, 0x0040] {
            assert_eq!(run(bplcon0, bplcon2), expected, "{bplcon0:#X} {bplcon2:#X}");
        }
    }
}

#[test]
fn a_single_high_resolution_pixel_collides() {
    // One high-resolution pixel of plane 1 under a sprite, and next to it.
    let run = |hstart: u16| {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, 0x9200));
        writes.push((0, CLXCON, PLANES_1_AND_2));
        // The word loaded in colour clock $4F starts at position $A1; its
        // bit 3 is the second half of position $A2.
        writes.push((0x4F, BPL1DAT, 0x1000));
        writes.push((0x08, sprpos(0), hstart >> 1));
        writes.push((0x08, sprctl(0), hstart & 1));
        writes.push((0x08, sprdata(0), 0x8000));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    assert_eq!(run(0xA2), 1 << 1);
    assert_eq!(run(0xA1), 0);
    assert_eq!(run(0xA3), 0);
}

#[test]
fn nothing_is_registered_outside_the_display_window() {
    // The choice made (timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW): the
    // collision logic sees only what could be displayed. The expectations
    // follow the constant, so that the test still says something when the
    // choice is revised.
    let outside = |bits: u16| {
        if COLLISIONS_ONLY_IN_DISPLAY_WINDOW {
            0
        } else {
            bits
        }
    };

    // Two sprites overlapping left of the window.
    let mut writes = normal_setup();
    writes.push((0, CLXCON, PLANES_1_AND_2));
    writes.extend(place(&[(Object::Group(0), 0x41), (Object::Group(1), 0x41)]));
    let (mut denise, _) = render(&writes);
    assert_eq!(denise.read_register(CLXDAT), Some(outside(1 << 9)));

    // Half in the window: registered either way.
    let mut writes = normal_setup();
    writes.push((0, CLXCON, PLANES_1_AND_2));
    writes.extend(place(&[(Object::Group(0), 0x79), (Object::Group(1), 0x79)]));
    let (mut denise, _) = render(&writes);
    assert_eq!(denise.read_register(CLXDAT), Some(1 << 9));

    // On a line outside the vertical window: nothing, not even the
    // continuous collision of disabled planes.
    for vertical in [VerticalState::BORDER, VerticalState::BLANKING] {
        let mut writes = normal_setup();
        writes.push((0, CLXCON, 0));
        writes.extend(place(&[(Object::Group(0), 0xA1), (Object::Group(1), 0xA1)]));
        let mut denise = Denise::default();
        render_line(&mut denise, vertical, &writes);
        assert_eq!(
            denise.read_register(CLXDAT),
            Some(outside(
                1 | (1 << 1) | (1 << 2) | (1 << 5) | (1 << 6) | (1 << 9)
            ))
        );
    }
}

#[test]
fn a_plane_that_is_not_in_use_reads_as_zero_for_collisions() {
    // The choice made: planes above BPU are 0 for the collision logic too.
    // Plane 2 holds ones but only one plane is in use.
    let run = |bplcon0: u16| {
        let mut writes = normal_setup();
        writes.push((0, BPLCON0, bplcon0));
        writes.push((0, CLXCON, PLANES_1_AND_2));
        writes.extend(place(&[(Object::Even, 0xA1)]));
        writes.extend(place(&[(Object::Group(0), 0xA1)]));
        let (mut denise, _) = render(&writes);
        denise.read_register(CLXDAT).unwrap()
    };
    assert_eq!(run(0x2200), 1 << 5);
    assert_eq!(run(0x1200), 0);
}
