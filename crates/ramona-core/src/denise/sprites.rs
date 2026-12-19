//! The eight sprites: position registers, data registers, horizontal
//! comparators and shift registers.
//!
//! Source: AHRM chapter 4, "Sprite hardware", above all "Manual mode" and
//! "Sprite hardware details" with Figure 4-13, and appendix A, entries
//! SPRxPOS/SPRxCTL and SPRxDATA/SPRxDATB.
//!
//! What Denise does for a sprite, from those sections:
//!
//! - SPRxDATA and SPRxDATB hold one line of the image. Writing SPRxDATA
//!   "arms" the sprite: it enables the horizontal comparator. Writing SPRxCTL
//!   disarms it. Writing SPRxPOS does neither, so a sprite can be moved "at
//!   any time".
//! - While the sprite is armed, "the buffers are dumped into shift registers"
//!   whenever the beam counter equals the horizontal start, and the bits go
//!   to the display "MSB first on the left", one bit per low-resolution
//!   pixel, whatever the resolution of the playfield. "The shifting and data
//!   output does not begin again until the next time this converter is loaded
//!   from the data registers."
//! - "The data in the sprite data registers does not change": the same line
//!   is shown again on every line until the registers are written or the
//!   sprite is disarmed.
//!
//! The enhanced chip adds bit 4 of SPRxCTL, SHSH1: "Start horizontal (SHR
//! mode) 70ns increment" (AHRM appendix C, "SuperHires 70ns Sprite
//! Positioning"). It moves the sprite by half a low-resolution pixel, and
//! "70ns sprite positions are only available in SuperHires mode": see
//! [`Sprites::half_steps`]. Bit 3, SHSH0, is "35ns (unimplemented)" there
//! and does nothing here.
//!
//! The vertical positions in SPRxPOS and SPRxCTL are used by Agnus to decide
//! when to fetch; Denise has no use for them.

use super::timing::SPRITE_START_DELAY;

use crate::state::StateError;
use crate::state::codec::{Reader, Writer};

/// SPRxCTL bit 4 on the enhanced chip, SHSH1 (AHRM appendix C).
const SPRCTL_SHSH1: u16 = 0x0010;

/// One sprite's registers and shift registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sprite {
    /// SPRxPOS as written. Bits 7-0 are bits 8-1 of the horizontal start.
    pos: u16,
    /// SPRxCTL as written. Bit 0 is bit 0 of the horizontal start, bit 7 the
    /// attach bit.
    ctl: u16,
    /// SPRxDATA, "image data register A": the low-order bit of each pixel
    /// (the first data word of a line, the "low word", chapter 4, Table 4-1).
    data: u16,
    /// SPRxDATB, "image data register B": the high-order bit of each pixel.
    datb: u16,
    /// Shift register loaded from `data`. Bit 15 is the pixel being shown.
    shift_a: u16,
    /// Shift register loaded from `datb`.
    shift_b: u16,
    /// The 9-bit horizontal start: bits 7-0 of `pos` and bit 0 of `ctl`.
    hstart: u16,
}

/// All eight sprites.
///
/// Reset state: all registers and shift registers zero, no sprite armed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Sprites {
    sprites: [Sprite; 8],
    /// Bit n set: sprite n is armed (its horizontal comparator is enabled).
    armed: u8,
    /// Bit n set: the shift registers of sprite n still hold set bits.
    shifting: u8,
    /// Bit p set: the odd sprite of pair p (sprite 2p+1) has its attach bit
    /// set.
    attached: u8,
    /// Two bits for each sprite, as in the result of `step`: set if SHSH1 is
    /// set in SPRxCTL.
    half_late: u16,
    /// In SuperHires: the sprite pixels of the low-resolution pixel before.
    /// 0 in every other resolution.
    previous: u16,
}

impl Sprites {
    /// SPRxPOS. Does not change the armed state.
    pub(super) fn write_pos(&mut self, n: usize, value: u16) {
        self.sprites[n].pos = value;
        self.update_hstart(n);
    }

    /// SPRxCTL. Disarms the sprite: "writing this address disables sprite
    /// horizontal comparator circuit" (AHRM appendix A).
    ///
    /// UNDOCUMENTED: what happens to bits that are already in the shift
    /// registers when the sprite is disarmed in the middle of its 16 pixels.
    /// The manual says only that the comparator is disabled, which "prevents
    /// the system from sending any output from the data registers to the
    /// serial converter". Here the bits already loaded shift out to the end.
    pub(super) fn write_ctl(&mut self, n: usize, value: u16) {
        self.sprites[n].ctl = value;
        self.armed &= !(1 << n);
        self.update_half_late(n);
        // The attach bit "is valid only for odd-numbered sprites" (AHRM
        // chapter 4, "Summary of sprite registers").
        if n & 1 == 1 {
            let pair = 1 << (n >> 1);
            if value & 0x0080 != 0 {
                self.attached |= pair;
            } else {
                self.attached &= !pair;
            }
        }
        self.update_hstart(n);
    }

    /// SPRxDATA. Arms the sprite.
    pub(super) fn write_data(&mut self, n: usize, value: u16) {
        self.sprites[n].data = value;
        self.armed |= 1 << n;
    }

    /// SPRxDATB. Does not change the armed state.
    pub(super) fn write_datb(&mut self, n: usize, value: u16) {
        self.sprites[n].datb = value;
    }

    fn update_hstart(&mut self, n: usize) {
        let sprite = &mut self.sprites[n];
        sprite.hstart = ((sprite.pos & 0x00FF) << 1) | (sprite.ctl & 1);
    }

    fn update_half_late(&mut self, n: usize) {
        let bits = 0b11 << (2 * n);
        if self.sprites[n].ctl & SPRCTL_SHSH1 != 0 {
            self.half_late |= bits;
        } else {
            self.half_late &= !bits;
        }
    }

    /// SuperHires begins or ends: no sprite pixel is left over from the
    /// low-resolution pixel before.
    pub(super) fn forget_previous(&mut self) {
        self.previous = 0;
    }

    /// For SuperHires: [`step`](Self::step) with the sprite pixels of each
    /// half of the low-resolution pixel at `x`. A sprite with SHSH1 set is
    /// 70 ns, half a low-resolution pixel, further to the right: in the
    /// first half it still shows its pixel of the position before.
    ///
    /// UNDOCUMENTED: the width of a sprite pixel in SuperHires. Appendix C
    /// speaks of finer positions only, so the rule of chapter 4 holds: a
    /// sprite pixel is as wide as a low-resolution pixel whatever the
    /// playfield.
    pub(super) fn half_steps(&mut self, x: u16) -> [u16; 2] {
        let pixels = self.step(x);
        let first = (pixels & !self.half_late) | (self.previous & self.half_late);
        self.previous = pixels;
        [first, pixels]
    }

    /// Bit p set: the sprites of pair p are attached.
    pub(super) fn attached(&self) -> u8 {
        self.attached
    }

    /// Bit n set: sprite n is armed.
    pub(super) fn armed(&self) -> u8 {
        self.armed
    }

    /// Advances all sprites by one low-resolution pixel, the one at position
    /// `x`, and returns the eight 2-bit sprite pixels for that position:
    /// bits `2n+1` and `2n` are the pixel of sprite n, register B giving the
    /// upper bit.
    ///
    /// The comparison comes first, so that a sprite whose horizontal start
    /// (plus [`SPRITE_START_DELAY`]) is `x` shows its leftmost bit at `x`.
    #[inline]
    pub(super) fn step(&mut self, x: u16) -> u16 {
        let mut armed = self.armed;
        while armed != 0 {
            let n = armed.trailing_zeros() as usize;
            armed &= armed - 1;
            let sprite = &mut self.sprites[n];
            if sprite.hstart + SPRITE_START_DELAY == x {
                sprite.shift_a = sprite.data;
                sprite.shift_b = sprite.datb;
                self.shifting |= 1 << n;
            }
        }

        let mut pixels = 0;
        let mut shifting = self.shifting;
        while shifting != 0 {
            let n = shifting.trailing_zeros() as usize;
            shifting &= shifting - 1;
            let sprite = &mut self.sprites[n];
            pixels |= ((sprite.shift_a >> 15) | ((sprite.shift_b >> 15) << 1)) << (2 * n);
            sprite.shift_a <<= 1;
            sprite.shift_b <<= 1;
            if sprite.shift_a | sprite.shift_b == 0 {
                // Only zeros are left: transparent pixels, the same as an
                // empty register.
                self.shifting &= !(1 << n);
            }
        }
        pixels
    }
}

impl Sprites {
    /// Writes the sprite registers and shift registers into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            sprites,
            armed,
            shifting,
            // What `write_ctl` makes of the attach bits of SPRxCTL.
            attached: _,
            // What it makes of the SHSH1 bits.
            half_late: _,
            // At the end of Denise's section, since version 2 of it.
            previous: _,
        } = self;
        for sprite in sprites {
            let Sprite {
                pos,
                ctl,
                data,
                datb,
                shift_a,
                shift_b,
                // What `update_hstart` makes of SPRxPOS and SPRxCTL.
                hstart: _,
            } = sprite;
            w.u16s(&[*pos, *ctl, *data, *datb, *shift_a, *shift_b]);
        }
        w.u8(*armed);
        w.u8(*shifting);
    }

    /// Reads the sprite registers and shift registers from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            sprites,
            armed,
            shifting,
            attached,
            half_late: _,
            previous: _,
        } = self;
        *attached = 0;
        for (n, sprite) in sprites.iter_mut().enumerate() {
            let Sprite {
                pos,
                ctl,
                data,
                datb,
                shift_a,
                shift_b,
                hstart: _,
            } = sprite;
            *pos = r.u16()?;
            *ctl = r.u16()?;
            *data = r.u16()?;
            *datb = r.u16()?;
            *shift_a = r.u16()?;
            *shift_b = r.u16()?;
            // As `write_ctl` keeps it: the attach bit of the odd sprite
            // of a pair.
            if n & 1 == 1 && *ctl & 0x0080 != 0 {
                *attached |= 1 << (n >> 1);
            }
        }
        *armed = r.u8()?;
        *shifting = r.u8()?;
        for n in 0..self.sprites.len() {
            self.update_hstart(n);
            self.update_half_late(n);
        }
        Ok(())
    }

    /// The part of the state that version 2 of Denise's section added.
    pub(super) fn save_previous(&self, w: &mut Writer) {
        w.u16(self.previous);
    }

    /// Reads what [`save_previous`](Self::save_previous) wrote.
    pub(super) fn load_previous(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.previous = r.u16()?;
        Ok(())
    }
}
