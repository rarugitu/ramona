//! Thousands of random lines, rendered by the chip and by the reference
//! renderer of `common`, which computes each pixel from the definitions of
//! the manual without any shift register.

#[path = "denise_common/mod.rs"]
mod common;

use common::*;
use ramona_core::denise::registers::*;
use ramona_core::denise::support::PAL_LINE_CCKS;
use ramona_core::denise::timing::position;
use ramona_core::denise::{Config, Revision, VerticalState};

const CCKS: usize = PAL_LINE_CCKS as usize;

/// What a random scene should lean towards.
#[derive(Clone, Copy, PartialEq)]
enum Flavour {
    /// Anything.
    Any,
    /// A single playfield, low or high resolution.
    Single,
    /// Dual playfield.
    Dual,
    /// Hold-and-modify.
    HoldAndModify,
    /// Extra-half-brite.
    HalfBrite,
}

struct Scene {
    config: Config,
    lines: Vec<VerticalState>,
    writes: Vec<GlobalWrite>,
}

fn random_bplcon0(rng: &mut Rng, flavour: Flavour, hires: bool) -> u16 {
    // The bits without effect on the pixels: COLOR, GAUD, LPEN, LACE, ERSY.
    let mut value = rng.next_u16() & 0x030E;
    if hires {
        value |= 0x8000;
    }
    let (planes, homod, dual) = match flavour {
        Flavour::Any => (rng.below(8), rng.chance(25), rng.chance(25)),
        Flavour::Single => (rng.range(0, 5), false, false),
        Flavour::Dual => (rng.range(1, 6), rng.chance(10), true),
        Flavour::HoldAndModify => (rng.range(5, 6), true, false),
        Flavour::HalfBrite => (6, false, false),
    };
    value |= (planes as u16) << 12;
    if homod {
        value |= 0x0800;
    }
    if dual {
        value |= 0x0400;
    }
    value
}

fn random_scene(rng: &mut Rng, flavour: Flavour) -> Scene {
    let config = Config {
        revision: Revision::Original,
        extra_half_brite: flavour == Flavour::HalfBrite || rng.chance(85),
    };
    let lines: Vec<VerticalState> = (0..rng.range(1, 3))
        .map(|_| match rng.below(20) {
            0 => VerticalState::BLANKING,
            1 => VerticalState::BORDER,
            2 => VerticalState {
                in_display_window: true,
                blanking: true,
            },
            _ => VerticalState::DISPLAY,
        })
        .collect();
    let total = lines.len() * CCKS;
    let anywhere = |rng: &mut Rng| rng.below(total as u32) as usize;
    let mut writes: Vec<GlobalWrite> = Vec::new();

    // The set-up, before the first pixel.
    let hires = match flavour {
        Flavour::HoldAndModify => rng.chance(5),
        _ => rng.chance(35),
    };
    writes.push((0, BPLCON0, random_bplcon0(rng, flavour, hires)));
    let scroll = match rng.below(4) {
        0 => 0,
        // The same delay for both playfields, as a single playfield uses it.
        1 => (rng.next_u16() & 0xFF00) | ((rng.next_u16() & 0xF) * 0x11),
        _ => rng.next_u16(),
    };
    writes.push((0, BPLCON1, scroll));
    let priority = if rng.chance(80) {
        // The documented codes 0 to 4.
        (rng.below(5) | (rng.below(5) << 3) | (rng.below(2) << 6)) as u16
    } else {
        rng.next_u16()
    };
    writes.push((0, BPLCON2, priority));
    let start = if rng.chance(60) {
        0x2C81
    } else {
        rng.next_u16()
    };
    let stop = if rng.chance(60) {
        0x2CC1
    } else {
        rng.next_u16()
    };
    writes.push((0, DIWSTRT, start));
    writes.push((0, DIWSTOP, stop));
    let clxcon = match rng.below(4) {
        0 => 0,
        1 => rng.next_u16() & 0xF000 | 0x0FC0 | rng.next_u16() & 0x3F,
        _ => rng.next_u16(),
    };
    writes.push((0, CLXCON, clxcon));
    for n in 0..32 {
        writes.push((0, color(n), rng.next_u16()));
    }

    // Bitplane data the way a fetch delivers it: one word per plane in each
    // unit of 8 (low resolution) or 4 (high resolution) colour clocks, plane
    // 1 normally in the last colour clock of the unit.
    let unit = if hires { 4 } else { 8 };
    for line in 0..lines.len() {
        if rng.chance(10) {
            continue;
        }
        let first = rng.range(0x18, 0x60) as usize;
        let words = rng.below(if hires { 50 } else { 28 }) as usize;
        let sparse = rng.chance(20);
        for word in 0..words {
            let at = first + unit * word;
            if at + unit > CCKS {
                break;
            }
            let base = line * CCKS + at;
            for plane in 2..=6 {
                if sparse && rng.chance(40) {
                    continue;
                }
                let slot = rng.below(unit as u32 - 1) as usize;
                writes.push((base + slot, bpldat(plane), rng.next_u16()));
            }
            let slot = if rng.chance(92) {
                unit - 1
            } else {
                rng.below(unit as u32) as usize
            };
            let data = match rng.below(8) {
                0 => 0x0000,
                1 => 0xFFFF,
                _ => rng.next_u16(),
            };
            writes.push((base + slot, BPL1DAT, data));
        }
    }
    if rng.chance(25) {
        for _ in 0..rng.range(1, 4) {
            writes.push((
                anywhere(rng),
                bpldat(rng.range(1, 6) as u16),
                rng.next_u16(),
            ));
        }
    }

    // Sprites: position and control first, then data, register A last as the
    // manual prescribes (and sometimes not).
    for n in 0..8u16 {
        if !rng.chance(55) {
            continue;
        }
        let line = rng.below(lines.len() as u32) as usize;
        let at = line * CCKS + rng.below(40) as usize;
        let hstart = match rng.below(10) {
            // Around the left edge of the normal window.
            0 => rng.range(0x81 - 20, 0x81 + 4),
            // Around its right edge.
            1 => rng.range(0x1C1 - 20, 0x1C1 + 4),
            // Around the end of the line, and beyond it.
            2 => rng.range(430, 511),
            // Near the start of the line.
            3 => rng.range(0, 100),
            _ => rng.range(0x81, 0x1C1),
        } as u16;
        let attach = if rng.chance(35) { 0x80 } else { 0 };
        writes.push((at, sprpos(n), (rng.next_u16() & 0xFF00) | (hstart >> 1)));
        writes.push((
            at,
            sprctl(n),
            (rng.next_u16() & 0xFF06) | attach | (hstart & 1),
        ));
        let data_at = at + rng.below(4) as usize;
        if rng.chance(90) {
            writes.push((data_at, sprdatb(n), rng.next_u16()));
        }
        if rng.chance(92) {
            writes.push((data_at, sprdata(n), rng.next_u16()));
        }
        // Manual mode: moved, disarmed, reloaded or armed again anywhere.
        if rng.chance(30) {
            writes.push((anywhere(rng), sprpos(n), rng.next_u16()));
        }
        if rng.chance(15) {
            writes.push((anywhere(rng), sprctl(n), rng.next_u16()));
        }
        if rng.chance(20) {
            writes.push((anywhere(rng), sprdata(n), rng.next_u16()));
        }
        if rng.chance(15) {
            writes.push((anywhere(rng), sprdatb(n), rng.next_u16()));
        }
    }
    // Pairs at the same position, as attached sprites are used.
    if rng.chance(30) {
        let pair = rng.below(4) as u16;
        let at = rng.below(40) as usize;
        let hstart = rng.range(0x81, 0x1B0) as u16;
        for n in [2 * pair, 2 * pair + 1] {
            let attach = if n & 1 == 1 && rng.chance(80) {
                0x80
            } else {
                0
            };
            writes.push((at, sprpos(n), hstart >> 1));
            writes.push((at, sprctl(n), attach | (hstart & 1)));
            writes.push((at + 1, sprdatb(n), rng.next_u16()));
            writes.push((at + 1, sprdata(n), rng.next_u16()));
        }
    }

    // Changes in the middle of a line.
    for _ in 0..rng.below(7) {
        writes.push((anywhere(rng), color(rng.below(32) as u16), rng.next_u16()));
    }
    if rng.chance(20) {
        writes.push((anywhere(rng), BPLCON2, rng.next_u16()));
    }
    if rng.chance(15) {
        writes.push((anywhere(rng), BPLCON1, rng.next_u16()));
    }
    if rng.chance(10) {
        writes.push((anywhere(rng), CLXCON, rng.next_u16()));
    }
    if rng.chance(10) {
        writes.push((anywhere(rng), DIWSTRT, rng.next_u16()));
    }
    if rng.chance(10) {
        writes.push((anywhere(rng), DIWSTOP, rng.next_u16()));
    }
    if rng.chance(10) {
        let value = random_bplcon0(rng, Flavour::Any, hires);
        writes.push((anywhere(rng), BPLCON0, value));
    }

    // Writes that Denise must ignore: registers of the other chips.
    if rng.chance(30) {
        let foreign = [0x096, 0x09A, 0x0E0, 0x108, 0x120, 0x092, 0x02E, 0x1DC];
        writes.push((anywhere(rng), rng.pick(&foreign), rng.next_u16()));
    }

    writes.sort_by_key(|write| write.0);
    Scene {
        config,
        lines,
        writes,
    }
}

/// Renders the scene both ways and compares every pixel and CLXDAT.
fn check(seed: u64, flavour: Flavour) -> usize {
    let mut rng = Rng::new(seed);
    let scene = random_scene(&mut rng, flavour);
    let expected = reference(scene.config, &scene.lines, &scene.writes);
    let (mut denise, pixels) = render_lines(scene.config, &scene.lines, &scene.writes);

    for (i, pixel) in pixels.iter().enumerate() {
        if pixel.rgb != expected.rgb[i] || pixel.blank != expected.blank[i] {
            let cck = i / 4;
            let mut context = String::new();
            for &(at, offset, value) in &scene.writes {
                if at <= cck {
                    context.push_str(&format!(
                        "  line {} h ${:02X}: ${:03X} = ${:04X}\n",
                        at / CCKS,
                        at % CCKS,
                        offset,
                        value
                    ));
                }
            }
            panic!(
                "seed {seed}: pixel {i} (line {}, h ${:02X}, position {}, quarter {}): \
                 chip ${:03X} blank {}, reference ${:03X} blank {}\nwrites up to there:\n{context}",
                cck / CCKS,
                cck % CCKS,
                position((cck % CCKS) as u16, ((i / 2) & 1) as u16),
                i % 4,
                pixel.rgb,
                pixel.blank,
                expected.rgb[i],
                expected.blank[i],
            );
        }
    }
    assert_eq!(
        denise.read_register(CLXDAT),
        Some(expected.clxdat),
        "seed {seed}: CLXDAT"
    );
    scene.lines.len()
}

fn run(seeds: std::ops::Range<u64>, flavour: Flavour) {
    let mut lines = 0;
    for seed in seeds {
        lines += check(seed, flavour);
    }
    assert!(lines > 0);
}

#[test]
fn random_lines_of_any_kind() {
    run(0..2500, Flavour::Any);
}

#[test]
fn random_single_playfield_lines() {
    run(10_000..11_000, Flavour::Single);
}

#[test]
fn random_dual_playfield_lines() {
    run(20_000..21_000, Flavour::Dual);
}

#[test]
fn random_hold_and_modify_lines() {
    run(30_000..31_000, Flavour::HoldAndModify);
}

#[test]
fn random_half_brite_lines() {
    run(40_000..40_500, Flavour::HalfBrite);
}

/// The scenes must be worth their name: over the seeds used above, sprites,
/// playfields and collisions all occur, and the modes all occur.
#[test]
fn the_random_scenes_cover_the_features() {
    let mut collision_bits = 0u16;
    let mut colours_from_sprites = false;
    let mut distinct = std::collections::BTreeSet::new();
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let scene = random_scene(&mut rng, Flavour::Any);
        let expected = reference(scene.config, &scene.lines, &scene.writes);
        collision_bits |= expected.clxdat;
        distinct.extend(expected.rgb.iter().copied());
        // A colour register from 17 up that was written and shows.
        let sprite_colours: Vec<u16> = scene
            .writes
            .iter()
            .filter(|w| (color(17)..=COLOR31).contains(&w.1))
            .map(|w| w.2 & 0xFFF)
            .collect();
        colours_from_sprites |= expected.rgb.iter().any(|c| sprite_colours.contains(c));
    }
    assert_eq!(collision_bits, 0x7FFF, "every CLXDAT bit occurs");
    assert!(colours_from_sprites);
    assert!(distinct.len() > 1000);
}
