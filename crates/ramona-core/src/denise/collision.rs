//! Collision detection: CLXCON and CLXDAT.
//!
//! Sources: AHRM chapter 7, "Collision detection" (Tables 7-3 and 7-4), and
//! appendix A, entries CLXCON and CLXDAT.
//!
//! OCR note: in the text copy, Table 7-4 has lost the bit numbers 8 to 0 and
//! Table 7-3 the number of bit 7. Both tables were read from the page scans
//! (book pages 214 and 215): they are complete there and agree with the
//! tables of appendix A.
//!
//! The objects that can collide are the four sprite groups and the two sets
//! of bitplanes:
//!
//! - A sprite group is present at a pixel if its even-numbered sprite has a
//!   pixel that is not transparent there, or its odd-numbered sprite has one
//!   and the group's ENSP bit is set ("the even-numbered sprites always are
//!   included"; the odd-numbered one is "OR-ed" in, CLXCON bits 15-12).
//! - The odd-numbered planes ("playfield 1") are present at a pixel if every
//!   odd-numbered plane whose ENBP bit is set has the value of its MVBP bit
//!   there. The even-numbered planes ("playfield 2") likewise. A set with no
//!   enabled plane is always present: "Disabled bitplanes cannot prevent
//!   collisions. Therefore if all bitplanes are disabled, collisions will be
//!   continuous, regardless of the match values" (appendix A).
//!
//! "Collision detection does not change when you select either single- or
//! dual-playfield mode. Collision detection depends only on the actual bits
//! present in the odd-numbered or even-numbered bitplanes" (chapter 7).

use crate::state::StateError;
use crate::state::codec::{Reader, Writer};

/// CLXCON, CLXDAT and what is derived from CLXCON.
///
/// Reset state: both registers zero. With CLXCON zero no plane is enabled,
/// so both plane sets collide with each other and with every even-numbered
/// sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Collisions {
    /// CLXCON as written.
    clxcon: u16,
    /// CLXDAT: the collisions registered since the last read. Bit 15 is not
    /// used and stays 0.
    clxdat: u16,
    /// The bits of the eight 2-bit sprite pixels that count: always those of
    /// the even-numbered sprites, and those of the odd-numbered sprites
    /// whose ENSP bit is set.
    sprite_mask: u16,
    /// Bit p set: plane p+1 is compared (ENBP).
    enable: u8,
    /// Bit p: the value that plane p+1 has to have (MVBP).
    matching: u8,
}

impl Default for Collisions {
    fn default() -> Self {
        let mut collisions = Self {
            clxcon: 0,
            clxdat: 0,
            sprite_mask: 0,
            enable: 0,
            matching: 0,
        };
        collisions.write_control(0);
        collisions
    }
}

/// CLXDAT bit 0: the odd-numbered planes against the even-numbered planes.
const PLANES_TO_PLANES: u16 = 0x0001;

/// The plane bits of playfield 1: planes 1, 3 and 5, and 7 on the AGA chip.
const ODD_PLANES: u8 = 0b0101_0101;
/// The plane bits of playfield 2: planes 2, 4 and 6, and 8 on the AGA chip.
const EVEN_PLANES: u8 = 0b1010_1010;

/// CLXDAT bits 14-9 for each combination of sprite groups present at a
/// pixel (index bit g set: group g is present).
///
/// Bit 9 is group 0 against group 1, 10 is 0 against 2, 11 is 0 against 3,
/// 12 is 1 against 2, 13 is 1 against 3 and 14 is 2 against 3 (Table 7-3).
const SPRITE_TO_SPRITE: [u16; 16] = {
    let pairs = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
    let mut table = [0; 16];
    let mut groups = 0;
    while groups < 16 {
        let mut i = 0;
        while i < pairs.len() {
            let (a, b) = pairs[i];
            if groups & (1 << a) != 0 && groups & (1 << b) != 0 {
                table[groups] |= 1 << (9 + i);
            }
            i += 1;
        }
        groups += 1;
    }
    table
};

impl Collisions {
    /// CLXCON.
    pub(super) fn write_control(&mut self, value: u16) {
        self.clxcon = value;
        let mut mask = 0x3333;
        for pair in 0..4 {
            if value & (0x1000 << pair) != 0 {
                mask |= 0xC << (4 * pair);
            }
        }
        self.sprite_mask = mask;
        self.enable = self.enable & 0xC0 | (value >> 6) as u8 & 0x3F;
        self.matching = self.matching & 0xC0 | value as u8 & 0x3F;
    }

    /// AGA, CLXCON2: bits 7 and 6 enable planes 8 and 7, bits 1 and 0 are
    /// the values to match (Schimanski, "Amiga Hardware ... auf einen
    /// Schlag", 1996, page 569).
    ///
    /// UNDOCUMENTED: whether a write to CLXCON changes this register too.
    /// Here it does not.
    pub(super) fn write_control_2(&mut self, value: u16) {
        self.enable = self.enable & 0x3F | value as u8 & 0xC0;
        self.matching = self.matching & 0x3F | (value as u8 & 3) << 6;
    }

    /// Reads CLXDAT, which clears it: "its contents are automatically
    /// cleared to 0 after it is read" (chapter 7).
    ///
    /// UNDOCUMENTED: the value of bit 15, "not used". Here it reads 0.
    pub(super) fn read_data(&mut self) -> u16 {
        std::mem::take(&mut self.clxdat)
    }

    /// Looks at the pixel without changing anything.
    pub(super) fn data(&self) -> u16 {
        self.clxdat
    }

    /// Registers the collisions of one pixel. `planes` has bit p for plane
    /// p+1, `sprites` the eight 2-bit sprite pixels.
    #[inline]
    pub(super) fn detect(&mut self, planes: u8, sprites: u16) {
        let mismatch = (planes ^ self.matching) & self.enable;
        let odd = mismatch & ODD_PLANES == 0;
        let even = mismatch & EVEN_PLANES == 0;
        if odd && even {
            self.clxdat |= PLANES_TO_PLANES;
        }

        let sprites = sprites & self.sprite_mask;
        if sprites == 0 {
            return;
        }
        let mut groups = 0;
        for group in 0..4 {
            if sprites & (0xF << (4 * group)) != 0 {
                groups |= 1 << group;
            }
        }
        // Bits 4-1: odd-numbered planes against sprite groups 0-3.
        if odd {
            self.clxdat |= groups << 1;
        }
        // Bits 8-5: even-numbered planes against sprite groups 0-3.
        if even {
            self.clxdat |= groups << 5;
        }
        self.clxdat |= SPRITE_TO_SPRITE[groups as usize];
    }
}

impl Collisions {
    /// Writes the collision registers into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            clxcon,
            clxdat,
            // What `write_control` makes of CLXCON, and `write_control_2` of
            // CLXCON2, which Lisa keeps.
            sprite_mask: _,
            enable: _,
            matching: _,
        } = self;
        w.u16(*clxcon);
        w.u16(*clxdat);
    }

    /// Reads the collision registers from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let clxcon = r.u16()?;
        self.write_control(clxcon);
        let Self {
            clxcon: _,
            clxdat,
            sprite_mask: _,
            enable: _,
            matching: _,
        } = self;
        *clxdat = r.u16()?;
        Ok(())
    }
}
