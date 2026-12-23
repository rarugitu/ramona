//! Lisa: the Denise of the AGA chips.
//!
//! # Sources
//!
//! No reference manual of the AGA chips was published. What is here comes
//! from books whose authors found it out by experiment, and from the include
//! files of the operating system:
//!
//! - **Schimanski**: J. Schimanski, "Amiga Hardware ... auf einen Schlag",
//!   1996, chapter 20, "AA-Hardware" (pages 562 to 571). The author says that
//!   names of bits are his own and that the list may be incomplete.
//! - **Laber**: N. Laber, "Amiga Spiele selber programmieren Band 2", 1996,
//!   pages 121 to 127: a working Copper list.
//! - **HowToCode**: "How to Code 7", 1993, the text on AGA: programmers'
//!   notes, which call themselves unreliable.
//! - **NDK**: the include files of the Native Developer Kit 3.2
//!   (`hardware/custom.h`, `graphics/gfxbase.h`, `graphics/view.h`).
//!
//! Everything that these do not settle is marked `UNDOCUMENTED:`, and where
//! two of them contradict each other the text says so.
//!
//! # What Lisa adds to the enhanced Denise
//!
//! - Eight bit-planes (BPU3, bit 4 of BPLCON0), and bit-plane data that
//!   arrives in pieces of 16, 32 or 64 bits ([`Lisa::write_wide`]).
//! - 256 colour registers of 24 bits behind the 32 addresses: BPLCON3 bits
//!   15 to 13 choose a bank of 32, and bit 9 (LOCT) the upper or the lower
//!   four bits of each component (Schimanski, page 567).
//! - Hold-and-modify with eight planes, and two playfields of up to four
//!   planes.
//! - Scrolling in steps of 35 ns over up to 64 low-resolution pixels
//!   (BPLCON1, Schimanski, page 564), as far as the width of a fetch allows.
//! - Sprites 16, 32 or 64 pixels wide, with pixels of 140, 70 or 35 ns, at
//!   positions in steps of 35 ns, with palettes of their own (BPLCON4).
//!
//! # Time
//!
//! The unit of this module is 35 ns, a SuperHires pixel: eight of them are a
//! colour clock. The plane bits that leave the shift registers go into a
//! history, and each playfield is read from it as far back as its scroll
//! delay says. A pixel of the frame buffer is two units wide, and shows
//! their mean if they differ (see [`superhires`](super::superhires), "What
//! comes out").
//!
//! The other delays are those of [`timing`], as for the other two chips.
//!
//! # Where a wide piece appears
//!
//! A piece of two or four words is shown from the next multiple of its own
//! width on, counted from where the picture of a normal data-fetch start,
//! `$38`, begins. One that arrives before that waits, and the scroll delay
//! moves the place, as a comparison with a counter of as many bits would.
//!
//! UNDOCUMENTED: no source describes this. It fits the scroll delay, which
//! reaches over 64 low-resolution pixels, the width of the widest piece. For
//! example, three pieces of four words that are fetched from `$48` to `$88`
//! have their 192 pixels in the middle of a window from `$B1` to `$191`: the
//! first one arrives half its width after a multiple and waits for the next.
//!
//! # What is missing
//!
//! Scan doubling (FMODE bits 14 and 15), the colour key and bit-plane key of
//! a genlock, and reading the colour registers back.

use super::collision::Collisions;
use super::priority::{DualLayer, Priorities, dual_playfield_layer, sprite_in_front_of};
use super::registers::*;
use super::{BPLCON0_ENBPLCN3, BPLCON2_KILLEHB, BPLCON3_BRDRBLNK, Pixel, VerticalState, timing};

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// BPLCON0 bit 4, BPU3: eight bit-planes (Schimanski, page 563).
const BPLCON0_BPU3: u16 = 0x0010;
/// BPLCON3 bit 9, LOCT: a write to a colour register loads the lower four
/// bits of each component.
const BPLCON3_LOCT: u16 = 0x0200;
/// BPLCON3 bit 1: sprites show over the border (Schimanski, page 566).
const BPLCON3_BRDSPRT: u16 = 0x0002;

/// What BPLCON3 holds after a reset: bank 0, upper halves, and playfield 2
/// from colour register 8 on.
///
/// UNDOCUMENTED: the reset values of the new registers. This one and
/// [`BPLCON4_RESET`] make the chip show a program that has never heard of
/// them what the enhanced Denise shows.
const BPLCON3_RESET: u16 = 0x0C00;
/// What BPLCON4 holds after a reset: the sprites use colour registers 16 to
/// 31.
const BPLCON4_RESET: u16 = 0x0011;

/// The number added to the colour of playfield 2 for each value of BPLCON3
/// bits 12 to 10. Schimanski, page 566, lists these eight offsets.
///
/// UNDOCUMENTED: that they belong to the values 0 to 7 in this order. The
/// original chips use registers 8 to 15, which is then the value 3.
const PLAYFIELD_2_OFFSET: [u8; 8] = [0, 2, 4, 8, 16, 32, 64, 128];

/// Units of plane bits that are kept: more than the longest delay, which is
/// 36 units of latency and 255 of scrolling.
const HISTORY: usize = 512;

/// How the plane bits of a pixel become a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Single,
    Dual,
    ExtraHalfBrite,
    /// Hold-and-modify with five or six planes.
    Ham6,
    /// Hold-and-modify with eight planes.
    Ham8,
}

/// One sprite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sprite {
    pos: u16,
    ctl: u16,
    /// The image data, the leftmost pixel in bit 63.
    data: u64,
    datb: u64,
    shift_a: u64,
    shift_b: u64,
    /// Units for which the present pixel has been shown.
    shown: u8,
}

impl Sprite {
    /// The horizontal start in units of 35 ns: H10 to H3 in SPRxPOS, H2 in
    /// bit 0 of SPRxCTL, H1 in bit 4 and H0 in bit 3 (Schimanski, page 570).
    const fn hstart(&self) -> u16 {
        (self.pos & 0x00FF) << 3
            | (self.ctl & 1) << 2
            | (self.ctl >> 4 & 1) << 1
            | (self.ctl >> 3 & 1)
    }
}

/// The sprite pixel in front at a position.
#[derive(Clone, Copy)]
struct Front {
    group: u8,
    /// The number of its colour register.
    colour: u8,
}

/// The display side of the chip. The joystick-mouse counters stay with
/// [`Denise`](super::Denise).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lisa {
    /// BPLCON0 to BPLCON4 as written.
    bplcon: [u16; 5],
    fmode: u16,
    clxcon2: u16,
    /// The display window, in low-resolution positions.
    diw_hstart: u16,
    diw_hstop: u16,
    /// 24 bits each: `$RRGGBB`.
    colours: [u32; 256],
    /// The colour that hold-and-modify holds.
    ham_hold: u32,

    /// The holding registers of the planes, the leftmost pixel in bit 63.
    data: [u64; 8],
    shift: [u64; 8],
    /// The plane bits of the last units, and where the next one goes.
    history: [u8; HISTORY],
    at: u16,
    /// The plane bits that are leaving the shift registers.
    leaving: u8,

    sprites: [Sprite; 8],
    armed: u8,
    shifting: u8,
    collisions: Collisions,

    // What `update` makes of the registers.
    mode: Mode,
    priorities: Priorities,
    /// Units in a pixel of the planes: 4, 2 or 1.
    pixel_units: u8,
    /// Units in a pixel of a sprite.
    sprite_units: u8,
    plane_mask: u8,
    /// How many units ago the planes of each playfield left.
    delay: [u16; 2],
    /// BPL1DAT was written, and the next colour clock shows when.
    loaded: bool,
    /// Units by which the last piece of the planes arrived after a multiple
    /// of its width. See the module text, "Where a wide piece appears".
    late: u16,
    /// Bit p: the sprites of pair p are attached.
    attached: u8,
    border_blank: bool,
    border_sprites: bool,
}

/// The colour `$RRGGBB` as a pixel.
const fn output(colour: u32, blank: bool) -> Pixel {
    let high = colour >> 4;
    Pixel {
        rgb: pack(high),
        fine: pack(colour),
        blank,
    }
}

/// The lower four bits of each component, side by side.
pub(super) const fn pack(colour: u32) -> u16 {
    (colour >> 8 & 0xF00 | colour >> 4 & 0x0F0 | colour & 0x00F) as u16
}

/// The twelve bits of a colour register write, spread over the lower four
/// bits of each component.
const fn spread(value: u16) -> u32 {
    let value = value as u32;
    (value & 0xF00) << 8 | (value & 0x0F0) << 4 | value & 0x00F
}

/// The mean of two colours, per component, a half rounded up.
const fn mean(a: u32, b: u32) -> u32 {
    // The components cannot run into each other: their sums have nine bits
    // and are two apart.
    let sum = (a & 0xFF_00FF) + (b & 0xFF_00FF) + 0x01_0001;
    let green = (a & 0x00_FF00) + (b & 0x00_FF00) + 0x00_0100;
    (sum >> 1 & 0xFF_00FF) | (green >> 1 & 0x00_FF00)
}

/// The words of a transfer as 64 bits, the first one leftmost.
fn left_aligned(words: &[u16]) -> u64 {
    words
        .iter()
        .take(4)
        .enumerate()
        .fold(0, |all, (n, &word)| all | u64::from(word) << (48 - 16 * n))
}

impl Lisa {
    pub(super) fn new() -> Self {
        let mut lisa = Self {
            bplcon: [0, 0, 0, BPLCON3_RESET, BPLCON4_RESET],
            fmode: 0,
            clxcon2: 0,
            diw_hstart: 0,
            diw_hstop: 0x0100,
            colours: [0; 256],
            ham_hold: 0,
            data: [0; 8],
            shift: [0; 8],
            history: [0; HISTORY],
            at: 0,
            leaving: 0,
            sprites: [Sprite::default(); 8],
            armed: 0,
            shifting: 0,
            collisions: Collisions::default(),
            mode: Mode::Single,
            priorities: Priorities::default(),
            pixel_units: 4,
            sprite_units: 4,
            plane_mask: 0,
            delay: [0; 2],
            loaded: false,
            late: 0,
            attached: 0,
            border_blank: false,
            border_sprites: false,
        };
        lisa.update();
        lisa
    }

    /// The reset line.
    ///
    /// UNDOCUMENTED: what it does to Lisa. Alice leaves the wide fetches
    /// (its FMODE is cleared), and the two chips must agree on them. Here
    /// every register that AGA added goes to its reset value, and the others
    /// stay as they are, as on the other Denises.
    pub(super) fn reset_line(&mut self) {
        self.fmode = 0;
        self.clxcon2 = 0;
        self.collisions.write_control_2(0);
        self.bplcon[3] = BPLCON3_RESET;
        self.bplcon[4] = BPLCON4_RESET;
        self.update();
    }

    /// A register write of 16 bits.
    ///
    /// UNDOCUMENTED: what a processor or the Copper loads into a data
    /// register when FMODE asks for wide ones. Here the word is the left end
    /// and the rest is 0.
    #[inline(never)]
    pub(super) fn write_register(&mut self, offset: u16, value: u16) {
        match offset {
            DIWSTRT => self.diw_hstart = value & 0x00FF,
            DIWSTOP => self.diw_hstop = 0x0100 | (value & 0x00FF),
            DIWHIGH => {
                // As on the enhanced Denise. No source gives finer bits.
                self.diw_hstart = (self.diw_hstart & 0x00FF) | ((value & 0x0020) << 3);
                self.diw_hstop = (self.diw_hstop & 0x00FF) | ((value & 0x2000) >> 5);
            }
            CLXCON => self.collisions.write_control(value),
            CLXCON2 => {
                self.clxcon2 = value;
                self.collisions.write_control_2(value);
            }
            BPLCON0 => self.write_control(0, value),
            BPLCON1 => self.write_control(1, value),
            BPLCON2 => self.write_control(2, value),
            BPLCON3 => self.write_control(3, value),
            BPLCON4 => self.write_control(4, value),
            FMODE => {
                self.fmode = value;
                self.update();
            }
            COLOR00..=COLOR31 => self.write_colour(usize::from((offset - COLOR00) >> 1), value),
            _ => self.write_wide(offset, &[value]),
        }
    }

    /// A write of one, two or four words by a DMA channel: the data of a
    /// bit-plane or a sprite. The first word is the leftmost.
    ///
    /// The control words of a wide sprite are the first words of the wider
    /// pieces. Schimanski, page 571, has not found it out and expects the
    /// first or the last word of each. For SPRxCTL the autodocs of
    /// graphics.library say it: the attach bit is "bit 7 of the 3rd word" of
    /// a 32-bit sprite and "bit 7 of the 5th word" of a 64-bit one (NDK 3.2,
    /// AllocSpriteDataA, "BUGS"). UNDOCUMENTED: that it is the same for
    /// SPRxPOS.
    #[inline(never)]
    pub(super) fn write_wide(&mut self, offset: u16, words: &[u16]) {
        let first = words.first().copied().unwrap_or(0);
        match offset {
            BPL1DAT..=BPL8DAT => {
                let plane = usize::from((offset - BPL1DAT) >> 1);
                self.data[plane] = left_aligned(words);
                if plane == 0 {
                    // UNDOCUMENTED: only the planes that BPLCON0 switches
                    // on are loaded; the others keep shifting out zeros.
                    // With all eight loaded, a change from one plane to eight
                    // before the last pixels of that plane are out would show,
                    // for a moment, what the other planes held lines before.
                    for (plane, (shift, data)) in self.shift.iter_mut().zip(self.data).enumerate() {
                        *shift = if self.plane_mask >> plane & 1 != 0 {
                            data
                        } else {
                            0
                        };
                    }
                    self.loaded = true;
                }
            }
            SPR0POS..=SPR7DATB => {
                let n = usize::from((offset - SPR0POS) >> 3);
                let sprite = &mut self.sprites[n];
                match offset & 6 {
                    0 => sprite.pos = first,
                    2 => {
                        sprite.ctl = first;
                        self.armed &= !(1 << n);
                        self.update_attached();
                    }
                    4 => {
                        sprite.data = left_aligned(words);
                        self.armed |= 1 << n;
                    }
                    _ => sprite.datb = left_aligned(words),
                }
            }
            _ => {}
        }
    }

    fn write_control(&mut self, n: usize, value: u16) {
        self.bplcon[n] = value;
        self.update();
    }

    /// A write to one of the 32 colour addresses.
    ///
    /// The upper halves are written first and the lower halves second in
    /// every source (Schimanski, page 567; Laber, page 125; HowToCode).
    ///
    /// UNDOCUMENTED: what a write of the upper half does to the lower one.
    /// Here it is loaded with the same four bits, which is why the order
    /// matters, and why a program that knows only twelve bits gets the whole
    /// range of brightness, from `$00` to `$FF`.
    fn write_colour(&mut self, address: usize, value: u16) {
        let bank = usize::from(self.bplcon[3] >> 13);
        let colour = &mut self.colours[32 * bank + address];
        let bits = spread(value);
        *colour = if self.bplcon[3] & BPLCON3_LOCT != 0 {
            (*colour & 0xF0_F0F0) | bits
        } else {
            bits << 4 | bits
        };
    }

    fn update_attached(&mut self) {
        self.attached = (0..4).fold(0, |all, pair| {
            all | u8::from(self.sprites[2 * pair + 1].ctl & 0x0080 != 0) << pair
        });
    }

    /// Takes over what the control registers say.
    ///
    /// UNDOCUMENTED: which of the new bits need bit 0 of BPLCON0, "enables
    /// BPLCON3". Laber's list (page 123) leaves it clear and uses the colour
    /// banks and LOCT. Here it is needed for the two bits about the border,
    /// as on the enhanced Denise, and for nothing else.
    fn update(&mut self) {
        let [con0, con1, con2, con3, _] = self.bplcon;
        let (hires, superhires) = (con0 & 0x8000 != 0, con0 & 0x0040 != 0);
        self.pixel_units = match (superhires, hires) {
            (true, _) => 1,
            (_, true) => 2,
            _ => 4,
        };
        // UNDOCUMENTED: BPU3 together with BPU2 to BPU0, which "should be
        // zero" then (HowToCode). Here they do not count.
        let planes = if con0 & BPLCON0_BPU3 != 0 {
            8
        } else {
            con0 >> 12 & 7
        };
        self.plane_mask = (0xFFu16 >> (8 - planes)) as u8;

        let (ham, dual) = (con0 & 0x0800 != 0, con0 & 0x0400 != 0);
        // UNDOCUMENTED: hold-and-modify in the finer resolutions. The manual
        // of the other chips rules it out there; "256-colour screens are
        // possible in every mode" (Schimanski, page 562), and here so is
        // this.
        //
        // Schimanski, page 564, gives KILLEHB and bit 0 of BPLCON0 set as
        // further conditions of hold-and-modify with eight planes. HowToCode
        // asks only for HAM and eight planes, and is followed.
        //
        // UNDOCUMENTED: hold-and-modify with seven planes, or with less than
        // five. Here the planes give the number of a colour.
        self.mode = match (dual, ham, planes) {
            (true, ..) => Mode::Dual,
            (_, true, 5 | 6) => Mode::Ham6,
            (_, true, 8) => Mode::Ham8,
            (_, false, 6) if con2 & BPLCON2_KILLEHB == 0 => Mode::ExtraHalfBrite,
            _ => Mode::Single,
        };
        self.priorities = Priorities::from_bplcon2(con2);

        // Schimanski, page 564: H7 and H6 of playfield 1 are bits 11 and 10,
        // H5 to H2 bits 3 to 0, H1 and H0 bits 9 and 8; playfield 2 has the
        // same four bits higher.
        //
        // The two highest bits "increase the maximum scroll range from 16
        // lo-res pixels to 64", and are needed "for smooth hardware scrolling
        // with either 2x or 4x Fetch Mode" (HowToCode).
        //
        // UNDOCUMENTED: what they do with narrower fetches. Here the range is
        // as wide as a piece of a plane in low resolution, 16, 32 or 64
        // pixels, and the bits above it do not count.
        let range = match self.fmode & 3 {
            0 => 64,
            3 => 256,
            _ => 128,
        };
        let scroll =
            |bits: u16| ((bits >> 10 & 3) << 6 | (bits & 0xF) << 2 | (bits >> 8 & 3)) & (range - 1);
        let latency = 4 * timing::BITPLANE_OUTPUT_DELAY;
        // The width can have changed since the last piece arrived.
        let width = 8 * self.piece_cycles();
        let late = if width > 64 { self.late % width } else { 0 };
        let delay = |bits: u16| {
            let scroll = scroll(bits);
            // A piece that is too late for its place takes the next one.
            let wait = if scroll >= late { 0 } else { width };
            latency + scroll + wait - late
        };
        self.delay = [delay(con1), delay(con1 >> 4)];

        // Schimanski, page 568, HowToCode, and `SPRITERESN_*` in NDK
        // graphics/view.h: 1 is 140 ns, 2 is 70 ns, 3 is 35 ns.
        //
        // The sources differ about 0: "normal, up to ECS", 140 ns
        // (Schimanski), or the default of ECS, which is 70 ns in SuperHires
        // (HowToCode). The include file calls it `SPRITERESN_ECS`, and
        // HowToCode is followed.
        self.sprite_units = match con3 >> 6 & 3 {
            0 if superhires => 2,
            0 | 1 => 4,
            2 => 2,
            _ => 1,
        };
        let border = con0 & BPLCON0_ENBPLCN3 != 0;
        self.border_blank = border && con3 & BPLCON3_BRDRBLNK != 0;
        self.border_sprites = border && con3 & BPLCON3_BRDSPRT != 0;
    }

    /// The colour clocks for which a piece of a plane lasts on the screen.
    fn piece_cycles(&self) -> u16 {
        let words = match self.fmode & 3 {
            0 => 1,
            3 => 4,
            _ => 2,
        };
        2 * u16::from(self.pixel_units) * words
    }

    /// Takes over when the piece of the planes arrived that was written in
    /// front of colour clock `h`. Plane 1, the last one, of a fetch from
    /// `$38` comes at `$3F`.
    ///
    /// A piece that lasts for a fetch unit of eight colour clocks or less is
    /// shown at once, as on the other chips.
    fn piece_arrived(&mut self, h: u16) {
        self.loaded = false;
        let cycles = self.piece_cycles();
        let late = if cycles > 8 {
            8 * ((h + 1) % cycles)
        } else {
            0
        };
        if late != self.late {
            self.late = late;
            self.update();
        }
    }

    /// Reads CLXDAT, which clears it.
    pub(super) fn read_collisions(&mut self) -> u16 {
        self.collisions.read_data()
    }

    /// CLXDAT without clearing it.
    pub(super) fn collisions(&self) -> u16 {
        self.collisions.data()
    }

    /// The 24 bits of a colour register.
    pub(super) fn colour(&self, index: usize) -> u32 {
        self.colours.get(index).copied().unwrap_or(0)
    }

    /// BPLCON0 as written.
    pub(super) fn bplcon0(&self) -> u16 {
        self.bplcon[0]
    }

    pub(super) fn armed_sprites(&self) -> u8 {
        self.armed
    }

    /// One colour clock: see [`Denise::tick`](super::Denise::tick).
    #[inline(never)]
    pub(super) fn tick(&mut self, line_before: u16, h: u16, vertical: VerticalState) -> [Pixel; 4] {
        if self.loaded {
            self.piece_arrived(h);
        }
        let mut out = [Pixel::default(); 4];
        for half in 0..2u16 {
            let x = timing::position_after(line_before, h, half);
            let inside = vertical.in_display_window && self.diw_hstart <= x && x < self.diw_hstop;
            let sprites = self.sprites_at(x);
            for quarter in 0..2usize {
                let unit = 4 * usize::from(half) + 2 * quarter;
                let left = self.planes(unit);
                let right = self.planes(unit + 1);
                let [left_sprites, right_sprites] =
                    [sprites[2 * quarter], sprites[2 * quarter + 1]];
                let colour = self.pixel(left, left_sprites, inside);
                let colour = if (left, left_sprites) == (right, right_sprites) {
                    colour
                } else {
                    mean(colour, self.pixel(right, right_sprites, inside))
                };
                out[2 * usize::from(half) + quarter] = output(colour, vertical.blanking);
            }
        }
        out
    }

    /// The plane bits that are shown in the next unit; `unit` counts them in
    /// the colour clock.
    #[inline]
    fn planes(&mut self, unit: usize) -> u8 {
        if unit.is_multiple_of(usize::from(self.pixel_units)) {
            let mut bits = 0;
            for (plane, shift) in self.shift.iter_mut().enumerate() {
                bits |= ((*shift >> 63) as u8) << plane;
                *shift <<= 1;
            }
            self.leaving = bits;
        }
        let at = usize::from(self.at);
        self.history[at] = self.leaving;
        self.at = ((at + 1) % HISTORY) as u16;
        let ago = |delay: u16| self.history[(at + HISTORY - usize::from(delay)) % HISTORY];
        (ago(self.delay[0]) & 0x55 | ago(self.delay[1]) & 0xAA) & self.plane_mask
    }

    /// The eight 2-bit sprite pixels in each of the four units of the
    /// low-resolution position `x`.
    #[inline]
    fn sprites_at(&mut self, x: u16) -> [u16; 4] {
        let x = x + timing::SPRITE_START_DELAY;
        let mut due = 0u8;
        let mut armed = self.armed;
        while armed != 0 {
            let n = armed.trailing_zeros() as usize;
            armed &= armed - 1;
            if self.sprites[n].hstart() >> 2 == x {
                due |= 1 << n;
            }
        }
        let mut pixels = [0; 4];
        if due | self.shifting == 0 {
            return pixels;
        }
        for (unit, pixels) in pixels.iter_mut().enumerate() {
            let mut busy = due | self.shifting;
            while busy != 0 {
                let n = busy.trailing_zeros() as usize;
                busy &= busy - 1;
                let bit = 1 << n;
                let sprite = &mut self.sprites[n];
                if due & bit != 0 && usize::from(sprite.hstart() & 3) == unit {
                    sprite.shift_a = sprite.data;
                    sprite.shift_b = sprite.datb;
                    sprite.shown = 0;
                    self.shifting |= bit;
                }
                if self.shifting & bit == 0 {
                    continue;
                }
                *pixels |= ((sprite.shift_a >> 63 | sprite.shift_b >> 63 << 1) as u16) << (2 * n);
                sprite.shown += 1;
                if sprite.shown >= self.sprite_units {
                    sprite.shown = 0;
                    sprite.shift_a <<= 1;
                    sprite.shift_b <<= 1;
                    if sprite.shift_a | sprite.shift_b == 0 {
                        self.shifting &= !bit;
                    }
                }
            }
        }
        pixels
    }

    /// The sprite in front, and its colour register.
    ///
    /// BPLCON4 gives the upper four bits of the register number: "palette n"
    /// is registers `16n` to `16n + 15` (Schimanski, page 569).
    ///
    /// The sources contradict each other about which bits are whose. Here
    /// bits 7 to 4 are for the even-numbered sprites and bits 3 to 0 for the
    /// odd-numbered ones (Schimanski, page 568); HowToCode has it the other
    /// way round.
    ///
    /// UNDOCUMENTED: the palette of an attached pair. Here it is that of the
    /// odd-numbered sprite, which has the attach bit.
    #[inline]
    fn front(&self, pixels: u16) -> Option<Front> {
        if pixels == 0 {
            return None;
        }
        let group = (pixels.trailing_zeros() / 4) as u8;
        let pair = (pixels >> (4 * group)) as u8 & 0x0F;
        let even = self.bplcon[4] as u8 & 0xF0;
        let odd = (self.bplcon[4] as u8 & 0x0F) << 4;
        let colour = if self.attached & (1 << group) != 0 {
            odd | pair
        } else if pair & 3 != 0 {
            even | (4 * group) | (pair & 3)
        } else {
            odd | (4 * group) | (pair >> 2)
        };
        Some(Front { group, colour })
    }

    /// The colour of one unit.
    ///
    /// UNDOCUMENTED: how the upper half of BPLCON4, a mask for the number of
    /// the colour (Schimanski, page 568), works together with the modes. Here
    /// it changes the number of every colour register that the planes select,
    /// and not the border, the sprites, or a value that hold-and-modify puts
    /// into a component.
    ///
    /// UNDOCUMENTED: the colours in SuperHires. The enhanced Denise makes two
    /// pixels out of one register there. No source says that Lisa does, and
    /// here each pixel has its own register, as in the other resolutions.
    #[inline]
    fn pixel(&mut self, planes: u8, sprites: u16, inside: bool) -> u32 {
        if inside || !timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW {
            self.collisions.detect(planes, sprites);
        }
        let front = self.front(sprites);
        if !inside {
            self.ham_hold = self.colours[0];
            return match front {
                Some(front) if self.border_sprites => self.colours[usize::from(front.colour)],
                _ if self.border_blank => 0,
                _ => self.colours[0],
            };
        }
        let mask = (self.bplcon[4] >> 8) as u8;
        let register = |number: u8| self.colours[usize::from(number ^ mask)];
        let playfield = match self.mode {
            Mode::Dual => return self.dual_playfield(planes, front),
            Mode::Single => register(planes),
            Mode::ExtraHalfBrite => {
                let colour = register(planes & 0x1F);
                if planes & 0x20 != 0 {
                    colour >> 1 & 0x7F_7F7F
                } else {
                    colour
                }
            }
            Mode::Ham6 => {
                // UNDOCUMENTED: the lower four bits of a component that is
                // modified. Here they are the same four bits again, as in a
                // colour register that was written with twelve bits.
                let value = u32::from(planes & 0x0F) * 0x11;
                self.ham_hold = match planes >> 4 & 3 {
                    0 => register(planes & 0x0F),
                    code => modify(self.ham_hold, code, value, 0xFF),
                };
                self.ham_hold
            }
            Mode::Ham8 => {
                // The sources contradict each other: the two control bits are
                // planes 1 and 2 (HowToCode), or planes 7 and 8 (Schimanski,
                // page 564). HowToCode is followed, because it also says
                // what becomes of the lowest two bits of a component: "the
                // lower two bits are not altered".
                let value = u32::from(planes & 0xFC);
                self.ham_hold = match planes & 3 {
                    0 => register(planes >> 2),
                    code => modify(self.ham_hold, code, value, 0xFC),
                };
                self.ham_hold
            }
        };
        match front {
            Some(front)
                if planes == 0 || sprite_in_front_of(front.group, self.priorities.playfield2) =>
            {
                self.colours[usize::from(front.colour)]
            }
            _ => playfield,
        }
    }

    /// Two playfields of up to four planes each: the odd-numbered planes and
    /// the even-numbered ones (Schimanski, page 564).
    ///
    /// UNDOCUMENTED: that the offset of playfield 2 is added to the value of
    /// its planes.
    #[inline]
    fn dual_playfield(&self, planes: u8, front: Option<Front>) -> u32 {
        let gather = |bits: u8| bits & 1 | bits >> 1 & 2 | bits >> 2 & 4 | bits >> 3 & 8;
        let (first, second) = (gather(planes), gather(planes >> 1));
        let layer = dual_playfield_layer(
            first != 0,
            second != 0,
            front.map(|front| front.group),
            self.priorities,
        );
        let mask = (self.bplcon[4] >> 8) as u8;
        let number = match (layer, front) {
            (DualLayer::Playfield1, _) => first ^ mask,
            (DualLayer::Playfield2, _) => {
                let offset = PLAYFIELD_2_OFFSET[usize::from(self.bplcon[3] >> 10 & 7)];
                offset.wrapping_add(second) ^ mask
            }
            (DualLayer::Sprite, Some(front)) => front.colour,
            _ => mask,
        };
        self.colours[usize::from(number)]
    }
}

/// Hold-and-modify: replaces the bits `mask` of one component by `value`.
/// Code 1 is blue, 2 is red and 3 is green (HRM Table 3-19).
const fn modify(held: u32, code: u8, value: u32, mask: u32) -> u32 {
    let at = match code {
        1 => 0,
        2 => 16,
        _ => 8,
    };
    (held & !(mask << at)) | value << at
}

// ----- A saved state -----

impl Lisa {
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            bplcon,
            fmode,
            clxcon2,
            diw_hstart,
            diw_hstop,
            colours,
            ham_hold,
            data,
            shift,
            history,
            at,
            leaving,
            sprites,
            armed,
            shifting,
            collisions,
            // What `update` and `update_attached` make of the registers.
            mode: _,
            priorities: _,
            pixel_units: _,
            sprite_units: _,
            plane_mask: _,
            delay: _,
            loaded,
            late,
            attached: _,
            border_blank: _,
            border_sprites: _,
        } = self;
        w.u16s(bplcon);
        w.u16s(&[*fmode, *clxcon2, *diw_hstart, *diw_hstop]);
        w.u32s(colours);
        w.u32(*ham_hold);
        w.u64s(data);
        w.u64s(shift);
        w.pack(history);
        w.u16(*at);
        w.u8(*leaving);
        for sprite in sprites {
            let Sprite {
                pos,
                ctl,
                data,
                datb,
                shift_a,
                shift_b,
                shown,
            } = sprite;
            w.u16s(&[*pos, *ctl]);
            w.u64s(&[*data, *datb, *shift_a, *shift_b]);
            w.u8(*shown);
        }
        w.u8(*armed);
        w.u8(*shifting);
        collisions.save_state(w);
        // Since version 2.
        w.bool(*loaded);
        w.u16(*late);
    }

    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        r.u16s(&mut self.bplcon)?;
        self.fmode = r.u16()?;
        self.clxcon2 = r.u16()?;
        self.diw_hstart = r.u16()?;
        self.diw_hstop = r.u16()?;
        ensure(
            self.diw_hstart <= 0x01FF && self.diw_hstop <= 0x01FF,
            "the display window is outside the positions there are",
        )?;
        r.u32s(&mut self.colours)?;
        self.ham_hold = r.u32()?;
        ensure(
            self.colours.iter().all(|colour| *colour <= 0xFF_FFFF) && self.ham_hold <= 0xFF_FFFF,
            "a colour has more than 24 bits",
        )?;
        r.u64s(&mut self.data)?;
        r.u64s(&mut self.shift)?;
        r.unpack(&mut self.history)?;
        self.at = r.u16()?;
        ensure(
            usize::from(self.at) < HISTORY,
            "the plane history is longer than it is",
        )?;
        self.leaving = r.u8()?;
        for sprite in &mut self.sprites {
            *sprite = Sprite {
                pos: r.u16()?,
                ctl: r.u16()?,
                data: r.u64()?,
                datb: r.u64()?,
                shift_a: r.u64()?,
                shift_b: r.u64()?,
                shown: r.u8()?,
            };
            ensure(sprite.shown < 4, "a sprite pixel is wider than any is")?;
        }
        self.armed = r.u8()?;
        self.shifting = r.u8()?;
        self.collisions.load_state(r)?;
        self.collisions.write_control_2(self.clxcon2);
        // Version 1 showed every piece at once. The next piece sets both.
        (self.loaded, self.late) = if r.version() >= 2 {
            (r.bool()?, r.u16()?)
        } else {
            (false, 0)
        };
        ensure(
            self.late < 256,
            "a piece of a plane came later than the next one",
        )?;
        self.update_attached();
        self.update();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mean_is_made_for_each_component() {
        assert_eq!(mean(0xFF_FFFF, 0xFF_FFFF), 0xFF_FFFF);
        assert_eq!(mean(0x00_0000, 0xFF_FFFF), 0x80_8080);
        assert_eq!(mean(0x10_2030, 0x30_2010), 0x20_2020);
    }

    #[test]
    fn colours_are_written_in_two_halves() {
        let mut lisa = Lisa::new();
        // Bank 5, register 3: $12_3456 (as in Schimanski's text: upper halves
        // first).
        lisa.write_register(BPLCON3, 0xAC00);
        lisa.write_register(COLOR00 + 6, 0x0135);
        assert_eq!(lisa.colour(163), 0x11_3355);
        lisa.write_register(BPLCON3, 0xAE00);
        lisa.write_register(COLOR00 + 6, 0x0246);
        assert_eq!(lisa.colour(163), 0x12_3456);
        assert_eq!(lisa.colour(3), 0);
        let pixel = output(lisa.colour(163), false);
        assert_eq!((pixel.rgb, pixel.fine), (0x0135, 0x0246));
    }

    #[test]
    fn hold_and_modify_replaces_one_component() {
        assert_eq!(modify(0x11_2233, 1, 0xA8, 0xFC), 0x11_22AB);
        assert_eq!(modify(0x11_2233, 2, 0xA8, 0xFC), 0xA9_2233);
        assert_eq!(modify(0x11_2233, 3, 0x77, 0xFF), 0x11_7733);
    }
}
