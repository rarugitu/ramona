//! Shared by the integration tests: register names, a small pseudo-random
//! number generator, helpers to set a chip up, and a slow reference renderer
//! that computes every pixel of a line directly from the definitions in the
//! Amiga Hardware Reference Manual (AHRM).

#![allow(dead_code)]

use ramona_core::denise::registers::*;
use ramona_core::denise::support::{PAL_LINE_CCKS, PAL_LINE_PIXELS, TimedWrite, render_line};
use ramona_core::denise::timing;
use ramona_core::denise::{Config, Denise, Pixel, VerticalState};

/// BPLxDAT, `plane` from 1 to 6.
pub fn bpldat(plane: u16) -> u16 {
    BPL1DAT + 2 * (plane - 1)
}

/// COLORxx.
pub fn color(n: u16) -> u16 {
    COLOR00 + 2 * n
}

/// SPRxPOS.
pub fn sprpos(n: u16) -> u16 {
    SPR0POS + 8 * n
}

/// SPRxCTL.
pub fn sprctl(n: u16) -> u16 {
    SPR0CTL + 8 * n
}

/// SPRxDATA.
pub fn sprdata(n: u16) -> u16 {
    SPR0DATA + 8 * n
}

/// SPRxDATB.
pub fn sprdatb(n: u16) -> u16 {
    SPR0DATB + 8 * n
}

/// The colour that the tests load into COLORxx, so that a pixel tells which
/// register it came from: `$0x11 * (n + 1)` spread over the components.
pub fn palette(n: u16) -> u16 {
    0x0100 + n * 0x0021
}

/// A pseudo-random number generator: a 64-bit linear congruential generator
/// whose upper bits are folded for the output. Deterministic, good enough to
/// spread test cases.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut rng = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66_D1CE_4E5B);
        rng.next_u32();
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 32) ^ (self.0 >> 47)) as u32
    }

    pub fn next_u16(&mut self) -> u16 {
        (self.next_u32() >> 8) as u16
    }

    /// A number from 0 to `n - 1`.
    pub fn below(&mut self, n: u32) -> u32 {
        ((u64::from(self.next_u32()) * u64::from(n)) >> 32) as u32
    }

    /// A number from `low` to `high`, both included.
    pub fn range(&mut self, low: u32, high: u32) -> u32 {
        low + self.below(high - low + 1)
    }

    /// True with a probability of `percent` in 100.
    pub fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u32) as usize]
    }
}

/// Writes that give a chip the normal display window ($81 to $1C1) and the
/// test palette, all at `h = 0`.
pub fn normal_setup() -> Vec<TimedWrite> {
    let mut writes = vec![(0, DIWSTRT, 0x2C81), (0, DIWSTOP, 0x2CC1)];
    for n in 0..32 {
        writes.push((0, color(n), palette(n)));
    }
    writes
}

/// Indices of a rendered line by which a position is later than the start
/// of its colour clock count: two per low-resolution pixel of the lag.
pub const LAG_PIXELS: usize = 2 * timing::POSITION_LAG as usize;

/// Renders one picture line inside the vertical display window on a fresh
/// chip and returns the chip with the colours of the line **by position**:
/// index `2 * P` and `2 * P + 1` are the two halves of the low-resolution
/// position `P`, index `i` is the high-resolution position `i`.
///
/// The positions lag behind the horizontal counter, so the picture line is
/// the line of the machine from its fifth colour clock on (positions 0 to
/// 444) and the first five colour clocks of the next line (positions 445 to
/// 453), which are run here without any writes.
pub fn render(writes: &[TimedWrite]) -> (Denise, Vec<u16>) {
    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::DISPLAY, writes);
    let mut rgb: Vec<u16> = line.iter().map(|pixel| pixel.rgb).collect();
    for h in 0..5 {
        rgb.extend(
            denise
                .tick(h, VerticalState::DISPLAY)
                .map(|pixel| pixel.rgb),
        );
    }
    let by_position = rgb[LAG_PIXELS..LAG_PIXELS + PAL_LINE_PIXELS].to_vec();
    (denise, by_position)
}

/// The colour at the low-resolution position `x` of a line by position,
/// checked to be the same in both halves of the position.
pub fn lores(line: &[u16], x: usize) -> u16 {
    assert_eq!(
        line[2 * x],
        line[2 * x + 1],
        "the two halves of position {x} differ"
    );
    line[2 * x]
}

/// The index in the result of `render_line` (which is by colour clock) of
/// the first half of the low-resolution position `x`.
pub fn index_of_position(x: usize) -> usize {
    (2 * x + LAG_PIXELS) % PAL_LINE_PIXELS
}

/// The writes that put the words `words[p]` of planes 1 to 6 into the shift
/// registers in colour clock `h`: planes 2-6 first, plane 1 last.
pub fn load_planes(h: u16, words: [u16; 6]) -> Vec<TimedWrite> {
    let mut writes = Vec::new();
    for plane in (1..=6).rev() {
        writes.push((h, bpldat(plane), words[usize::from(plane) - 1]));
    }
    writes
}

/// Words for the six planes such that pixel `i` of the word (0 is the
/// leftmost) has the plane bits `values[i]` (bit p is plane p+1).
pub fn words_from_pixels(values: &[u8]) -> [u16; 6] {
    assert!(values.len() <= 16);
    let mut words = [0; 6];
    for (i, value) in values.iter().enumerate() {
        for (plane, word) in words.iter_mut().enumerate() {
            if value & (1 << plane) != 0 {
                *word |= 0x8000 >> i;
            }
        }
    }
    words
}

// ---------------------------------------------------------------------------
// The reference renderer
// ---------------------------------------------------------------------------

/// The registers of one sprite, as last written.
#[derive(Clone, Copy, Default)]
struct SpriteRegisters {
    pos: u16,
    ctl: u16,
    data: u16,
    datb: u16,
    armed: bool,
}

/// The registers as last written, at one colour clock.
#[derive(Clone)]
struct Registers {
    bplcon0: u16,
    bplcon1: u16,
    bplcon2: u16,
    diwstrt: u16,
    diwstop: u16,
    clxcon: u16,
    colours: [u16; 32],
    bpldat: [u16; 6],
    sprites: [SpriteRegisters; 8],
}

/// A load of the bitplane shift registers.
struct Load {
    /// The colour clock of the BPL1DAT write, counted from the start of the
    /// first line.
    cck: usize,
    words: [u16; 6],
}

/// A start of a sprite: the comparison matched while it was armed.
#[derive(Clone, Copy)]
struct SpriteStart {
    /// Low-resolution pixels from the start of the first line.
    time: usize,
    data: u16,
    datb: u16,
}

/// What the reference renderer computes.
pub struct Reference {
    /// The colours, four per colour clock, line after line.
    pub rgb: Vec<u16>,
    /// The blanking flags, the same way.
    pub blank: Vec<bool>,
    /// CLXDAT after the last line, if it was not read in between.
    pub clxdat: u16,
}

/// A write for the reference renderer: (colour clock counted from the start
/// of the first line, offset, value).
pub type GlobalWrite = (usize, u16, u16);

const CCKS: usize = PAL_LINE_CCKS as usize;

/// The horizontal position of the low-resolution pixel that leaves the chip
/// `time` low-resolution pixels after the start of the first line: the
/// positions lag behind by `POSITION_LAG` and run around the line.
fn position_at(time: usize) -> usize {
    let lag = usize::from(timing::POSITION_LAG);
    (time % (2 * CCKS) + 2 * CCKS - lag) % (2 * CCKS)
}

/// Computes the lines `lines` from the definitions of the manual, on a chip
/// that starts in the reset state.
///
/// Nothing is shifted here. The register writes are replayed into a table of
/// register contents per colour clock; every load of the bitplane registers
/// and every start of a sprite becomes an event with a time; and then each
/// pixel is computed on its own by asking which event covers it.
///
/// The resolution (BPLCON0 bit 15) must not change after the first colour
/// clock: what a change does to the words on their way is not defined.
pub fn reference(config: Config, lines: &[VerticalState], writes: &[GlobalWrite]) -> Reference {
    let total = lines.len() * CCKS;

    // 1. The registers at every colour clock, and the bitplane loads.
    let mut registers = Registers {
        bplcon0: 0,
        bplcon1: 0,
        bplcon2: 0,
        diwstrt: 0,
        diwstop: 0,
        clxcon: 0,
        colours: [0; 32],
        bpldat: [0; 6],
        sprites: [SpriteRegisters::default(); 8],
    };
    let mut at = Vec::with_capacity(total);
    let mut loads: Vec<Load> = Vec::new();
    // For each colour clock, the number of loads up to and including it.
    let mut loads_until = Vec::with_capacity(total);
    let mut next = 0;
    for cck in 0..total {
        while next < writes.len() && writes[next].0 <= cck {
            let (when, offset, value) = writes[next];
            assert_eq!(when, cck, "writes must be sorted by colour clock");
            assert_eq!(timing::register_write_delay(offset), 0);
            next += 1;
            match offset {
                BPLCON0 => registers.bplcon0 = value,
                BPLCON1 => registers.bplcon1 = value,
                BPLCON2 => registers.bplcon2 = value,
                DIWSTRT => registers.diwstrt = value,
                DIWSTOP => registers.diwstop = value,
                CLXCON => registers.clxcon = value,
                BPL1DAT..=BPL6DAT => {
                    registers.bpldat[usize::from((offset - BPL1DAT) / 2)] = value;
                    if offset == BPL1DAT {
                        loads.push(Load {
                            cck,
                            words: registers.bpldat,
                        });
                    }
                }
                SPR0POS..=SPR7DATB => {
                    let sprite = &mut registers.sprites[usize::from((offset - SPR0POS) / 8)];
                    match (offset - SPR0POS) % 8 {
                        0 => sprite.pos = value,
                        2 => {
                            sprite.ctl = value;
                            sprite.armed = false;
                        }
                        4 => {
                            sprite.data = value;
                            sprite.armed = true;
                        }
                        _ => sprite.datb = value,
                    }
                }
                COLOR00..=COLOR31 => {
                    registers.colours[usize::from((offset - COLOR00) / 2)] = value & 0x0FFF;
                }
                _ => {}
            }
        }
        at.push(registers.clone());
        loads_until.push(loads.len());
    }

    // 2. The starts of each sprite: every low-resolution position at which
    //    the sprite is armed and the position equals its horizontal start.
    let mut starts: Vec<Vec<SpriteStart>> = vec![Vec::new(); 8];
    for (cck, registers) in at.iter().enumerate() {
        for half in 0..2 {
            let position = position_at(2 * cck + half);
            for (starts, sprite) in starts.iter_mut().zip(registers.sprites) {
                let hstart = usize::from(((sprite.pos & 0xFF) << 1) | (sprite.ctl & 1));
                if sprite.armed && hstart + usize::from(timing::SPRITE_START_DELAY) == position {
                    starts.push(SpriteStart {
                        time: 2 * cck + half,
                        data: sprite.data,
                        datb: sprite.datb,
                    });
                }
            }
        }
    }

    // 3. Every pixel.
    let mut rgb = Vec::with_capacity(total * 4);
    let mut blank = Vec::with_capacity(total * 4);
    let mut clxdat = 0u16;
    let mut held = 0u16;
    let hires = at.first().is_some_and(|r| r.bplcon0 & 0x8000 != 0);
    let delay = usize::from(timing::BITPLANE_OUTPUT_DELAY);

    for quarter in 0..total * 4 {
        let cck = quarter / 4;
        let line = cck / CCKS;
        let r = &at[cck];
        assert_eq!(r.bplcon0 & 0x8000 != 0, hires, "resolution changed");
        let time = quarter / 2; // low-resolution pixels since the start
        let position = position_at(time);

        // The plane bits of this pixel. A word loaded at time T (in pixels
        // of the playfield's resolution) shows its bit i at T + delay + i.
        let mut planes = 0u8;
        for plane in 0..6 {
            let scroll = usize::from(if plane % 2 == 0 {
                r.bplcon1 & 0xF
            } else {
                (r.bplcon1 >> 4) & 0xF
            });
            // The time of this pixel in the plane's undelayed stream, and the
            // number of pixel clocks per colour clock.
            let (now, per_cck) = if hires {
                (quarter as isize - 2 * (delay + scroll) as isize, 4)
            } else {
                (time as isize - (delay + scroll) as isize, 2)
            };
            if now < 0 {
                continue;
            }
            let now = now as usize;
            let count = loads_until[now / per_cck];
            if count == 0 {
                continue;
            }
            let load = &loads[count - 1];
            let bit = now - load.cck * per_cck;
            if bit < 16 && load.words[plane] & (0x8000 >> bit) != 0 {
                planes |= 1 << plane;
            }
        }
        let in_use = usize::from((r.bplcon0 >> 12) & 7).min(6);
        planes &= (1u8 << in_use) - 1;

        // The sprite pixels of this position.
        let mut sprite_pixels = [0u8; 8];
        for (n, starts) in starts.iter().enumerate() {
            if let Some(start) = starts.iter().rev().find(|start| start.time <= time) {
                let bit = time - start.time;
                if bit < 16 {
                    let low = u8::from(start.data & (0x8000 >> bit) != 0);
                    let high = u8::from(start.datb & (0x8000 >> bit) != 0);
                    sprite_pixels[n] = (high << 1) | low;
                }
            }
        }

        let hstart = usize::from(r.diwstrt & 0xFF);
        let hstop = 0x100 + usize::from(r.diwstop & 0xFF);
        let inside = lines[line].in_display_window && hstart <= position && position < hstop;

        if inside || !timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW {
            clxdat |= reference_collisions(r.clxcon, planes, &sprite_pixels);
        }

        let colour = if inside {
            reference_colour(config, r, planes, &sprite_pixels, &mut held)
        } else {
            held = r.colours[0];
            r.colours[0]
        };
        rgb.push(colour);
        blank.push(lines[line].blanking);
    }

    Reference { rgb, blank, clxdat }
}

/// The collisions of one pixel (AHRM chapter 7, Tables 7-3 and 7-4).
fn reference_collisions(clxcon: u16, planes: u8, sprite_pixels: &[u8; 8]) -> u16 {
    // Is a set of planes "there"? Every enabled plane of the set must have
    // its match value; a set without enabled planes always is.
    let present = |set: [usize; 3]| {
        set.iter().all(|&plane| {
            let enabled = clxcon & (1 << (6 + plane)) != 0;
            let wanted = clxcon & (1 << plane) != 0;
            let actual = planes & (1 << plane) != 0;
            !enabled || wanted == actual
        })
    };
    let odd = present([0, 2, 4]);
    let even = present([1, 3, 5]);
    let group = |g: usize| {
        let odd_enabled = clxcon & (0x1000 << g) != 0;
        sprite_pixels[2 * g] != 0 || (odd_enabled && sprite_pixels[2 * g + 1] != 0)
    };

    let mut bits = 0;
    let mut set = |bit: u16, a: bool, b: bool| {
        if a && b {
            bits |= 1 << bit;
        }
    };
    set(0, odd, even);
    set(1, odd, group(0));
    set(2, odd, group(1));
    set(3, odd, group(2));
    set(4, odd, group(3));
    set(5, even, group(0));
    set(6, even, group(1));
    set(7, even, group(2));
    set(8, even, group(3));
    set(9, group(0), group(1));
    set(10, group(0), group(2));
    set(11, group(0), group(3));
    set(12, group(1), group(2));
    set(13, group(1), group(3));
    set(14, group(2), group(3));
    bits
}

/// The colour register of the pixel that sprite group `group` shows, if it
/// shows one (AHRM chapter 4, Tables 4-6 and 4-7).
fn reference_group(r: &Registers, sprite_pixels: &[u8; 8], group: usize) -> Option<usize> {
    let even = usize::from(sprite_pixels[2 * group]);
    let odd = usize::from(sprite_pixels[2 * group + 1]);
    let attached = r.sprites[2 * group + 1].ctl & 0x80 != 0;
    if attached {
        let value = (odd << 2) | even;
        (value != 0).then_some(16 + value)
    } else if even != 0 {
        Some(16 + 4 * group + even)
    } else if odd != 0 {
        Some(16 + 4 * group + odd)
    } else {
        None
    }
}

/// The front sprite pixel: (group, colour register).
fn reference_sprite(r: &Registers, sprite_pixels: &[u8; 8]) -> Option<(u8, usize)> {
    (0..4).find_map(|group| {
        reference_group(r, sprite_pixels, group).map(|register| (group as u8, register))
    })
}

/// The colour of a pixel inside the display window.
fn reference_colour(
    config: Config,
    r: &Registers,
    planes: u8,
    sprite_pixels: &[u8; 8],
    held: &mut u16,
) -> u16 {
    let bpu = (r.bplcon0 >> 12) & 7;
    let hires = r.bplcon0 & 0x8000 != 0;
    let homod = r.bplcon0 & 0x0800 != 0;
    let dual = r.bplcon0 & 0x0400 != 0;
    let pf1_code = (r.bplcon2 & 7) as u8;
    let pf2_code = ((r.bplcon2 >> 3) & 7) as u8;
    let pf2_first = r.bplcon2 & 0x40 != 0;

    if dual {
        let bit = |plane: u8| usize::from(planes >> plane & 1);
        let pf1 = bit(0) | (bit(2) << 1) | (bit(4) << 2);
        let pf2 = bit(1) | (bit(3) << 1) | (bit(5) << 2);

        // The candidates that are present, and who is in front of whom.
        #[derive(Clone, Copy, PartialEq)]
        enum Object {
            Pf1,
            Pf2,
            Sprite,
        }
        let mut present = Vec::new();
        if pf1 != 0 {
            present.push(Object::Pf1);
        }
        if pf2 != 0 {
            present.push(Object::Pf2);
        }
        let sprite = reference_sprite(r, sprite_pixels);
        if sprite.is_some() {
            present.push(Object::Sprite);
        }
        let group = sprite.map_or(0, |s| s.0);
        let in_front = |a: Object, b: Object| match (a, b) {
            (Object::Pf1, Object::Pf2) => !pf2_first,
            (Object::Pf2, Object::Pf1) => pf2_first,
            (Object::Sprite, Object::Pf1) => group < pf1_code,
            (Object::Pf1, Object::Sprite) => group >= pf1_code,
            (Object::Sprite, Object::Pf2) => group < pf2_code,
            (Object::Pf2, Object::Sprite) => group >= pf2_code,
            _ => unreachable!(),
        };
        let winner = present
            .iter()
            .copied()
            .find(|&a| present.iter().all(|&b| a == b || in_front(a, b)));
        let shown = match winner {
            Some(object) => Some(object),
            None if present.is_empty() => None,
            // A circle: the playfield in front is covered by the sprite, the
            // sprite by the other playfield (the manual's example in
            // chapter 7): the other playfield shows.
            None => Some(if pf2_first { Object::Pf1 } else { Object::Pf2 }),
        };
        let register = match shown {
            None => 0,
            Some(Object::Pf1) => pf1,
            Some(Object::Pf2) => 8 + pf2,
            Some(Object::Sprite) => sprite.unwrap().1,
        };
        return r.colours[register];
    }

    let ham = homod && !hires && (bpu == 5 || bpu == 6);
    let ehb = !homod && bpu == 6 && config.extra_half_brite;
    let playfield = if ham {
        let value = u16::from(planes & 0xF);
        *held = match planes >> 4 {
            0 => r.colours[usize::from(value)],
            1 => (*held & 0xFF0) | value,
            2 => (*held & 0x0FF) | (value << 8),
            _ => (*held & 0xF0F) | (value << 4),
        };
        *held
    } else {
        let colour = r.colours[usize::from(planes & 0x1F)];
        if ehb && planes & 0x20 != 0 {
            let red = (colour >> 8) & 0xF;
            let green = (colour >> 4) & 0xF;
            let blue = colour & 0xF;
            ((red / 2) << 8) | ((green / 2) << 4) | (blue / 2)
        } else {
            colour
        }
    };

    // Front to back: the sprite groups in front of the playfield, the
    // playfield where it is not background, the other sprite groups, and
    // the background (which is what `playfield` holds where all plane bits
    // are 0).
    let in_front = usize::from(pf2_code).min(4);
    let mut layers: Vec<Option<u16>> = Vec::new();
    for group in 0..in_front {
        layers.push(reference_group(r, sprite_pixels, group).map(|register| r.colours[register]));
    }
    layers.push((planes != 0).then_some(playfield));
    for group in in_front..4 {
        layers.push(reference_group(r, sprite_pixels, group).map(|register| r.colours[register]));
    }
    let shown = layers.into_iter().flatten().next().unwrap_or(playfield);
    if ham && timing::HAM_HOLD_FOLLOWS_SPRITES {
        *held = shown;
    }
    shown
}

/// Renders `lines` with the chip, one call of `render_line` per line, and
/// returns the chip with all pixels.
pub fn render_lines(
    config: Config,
    lines: &[VerticalState],
    writes: &[GlobalWrite],
) -> (Denise, Vec<Pixel>) {
    let mut denise = Denise::new(config);
    let mut pixels = Vec::with_capacity(lines.len() * PAL_LINE_PIXELS);
    for (line, vertical) in lines.iter().enumerate() {
        let line_writes: Vec<TimedWrite> = writes
            .iter()
            .filter(|write| write.0 / CCKS == line)
            .map(|&(cck, offset, value)| ((cck % CCKS) as u16, offset, value))
            .collect();
        pixels.extend_from_slice(&render_line(&mut denise, *vertical, &line_writes));
    }
    (denise, pixels)
}
