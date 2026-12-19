//! The bitplane data registers, their shift registers and the scroll delays.
//!
//! Sources: AHRM appendix A, entry BPLxDAT; chapter 3, "Moving (scrolling)
//! playfields" and "Summary of playfield registers".
//!
//! The six registers BPL1DAT-BPL6DAT "act as a six-word parallel-to-serial
//! buffer for up to six memory bitplanes. The parallel-to-serial conversion
//! is triggered whenever bitplane #1 is written, indicating the completion of
//! all bitplanes for that word (16 pixels). The MSB is output first, and is,
//! therefore, always on the left." (appendix A)
//!
//! So a write to BPL2DAT-BPL6DAT only fills a holding register, and a write
//! to BPL1DAT moves all six holding registers into the shift registers. This
//! is also a fixed point of the surrounding design: Agnus fetches the planes
//! and writes plane 1 last.
//!
//! The shift registers shift once per pixel of the selected resolution: a
//! word lasts 16 low-resolution pixels (8 colour clocks) or 16
//! high-resolution pixels (4 colour clocks).
//!
//! # How the delays are modelled
//!
//! Each plane has a 128-bit register. A load puts the new word into bits 15-0;
//! every pixel clock shifts the register left by one. Bit 15 is therefore the
//! serial output of the plane without any delay, and bit `15 + n` is that
//! output `n` pixel clocks ago. The colour selection reads each plane at a
//! tap that is the sum of two delays:
//!
//! - the fixed latency [`BITPLANE_OUTPUT_DELAY`];
//! - the scroll delay of the plane's playfield from BPLCON1: PF1H (bits 3-0)
//!   for the odd-numbered planes, PF2H (bits 7-4) for the even-numbered ones
//!   (chapter 3, "Specifying amount of delay").
//!
//! Both are counted in low-resolution pixels. In high resolution the taps are
//! twice as far, because the register shifts twice per low-resolution pixel:
//! "In high resolution mode, scrolling is in increments of 2 pixels"
//! (chapter 3, "Horizontal scrolling").
//!
//! In SuperHires, on the enhanced chip, the registers shift twice as fast
//! again: a word lasts 16 pixels of 35 ns, two colour clocks, and the taps
//! are four times as far as in low resolution.
//!
//! UNDOCUMENTED: the scroll delay in SuperHires. Appendix C does not mention
//! it. Here the rule goes on: BPLCON1 counts low-resolution pixels in every
//! resolution, which is four SuperHires pixels.
//!
//! UNDOCUMENTED: what a change of the scroll delay does in the middle of a
//! line. With the taps above, the new delay applies from the next pixel on to
//! whatever is in the registers: the picture jumps, and no bits are lost.

use super::timing::BITPLANE_OUTPUT_DELAY;

use crate::state::StateError;
use crate::state::codec::{Reader, Writer};

/// BPLCON0 bit 15: high resolution.
pub(super) const BPLCON0_HIRES: u16 = 0x8000;
/// BPLCON0 bit 6, on the enhanced chip: "SuperHires 35ns pixel enable bit"
/// (AHRM appendix C, "SuperHires Mode").
pub(super) const BPLCON0_SHRES: u16 = 0x0040;
/// BPLCON0 bit 11: hold-and-modify.
pub(super) const BPLCON0_HOMOD: u16 = 0x0800;
/// BPLCON0 bit 10: dual playfield.
pub(super) const BPLCON0_DBLPF: u16 = 0x0400;

/// How the plane bits of a pixel are turned into a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PlayfieldMode {
    /// One playfield: the plane bits are the number of a colour register.
    #[default]
    Single,
    /// Two playfields, odd-numbered planes and even-numbered planes.
    Dual,
    /// Hold-and-modify.
    HoldAndModify,
    /// Extra-half-brite: plane 6 halves the colour selected by planes 1-5.
    ExtraHalfBrite,
}

/// The bitplane side of Denise.
///
/// Reset state: everything zero, which is low resolution with no bitplanes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Bitplanes {
    /// BPL1DAT-BPL6DAT: the holding registers. Index 0 is plane 1.
    data: [u16; 6],
    /// The shift registers with their history, see the module documentation.
    shift: [u128; 6],
    /// Tap for planes 1, 3 and 5 (playfield 1), as a bit number of `shift`.
    tap_odd: u8,
    /// Tap for planes 2, 4 and 6 (playfield 2).
    tap_even: u8,
    /// Bit p set: plane p+1 takes part in the display (from BPU).
    plane_mask: u8,
    /// BPLCON0 bit 15.
    hires: bool,
    /// BPLCON0 bit 6 on the enhanced chip.
    superhires: bool,
}

impl Bitplanes {
    /// Takes over what BPLCON0 and BPLCON1 say about resolution, number of
    /// planes and scroll delays. `enhanced` says that the chip is the
    /// enhanced one, which has SuperHires.
    ///
    /// "Set [HIRES] to zero if SHRES enabled" (appendix C, BPLCON0).
    ///
    /// UNDOCUMENTED: what the chip does when both are set. Here SHRES wins,
    /// as it does in Agnus.
    pub(super) fn configure(&mut self, bplcon0: u16, bplcon1: u16, enhanced: bool) {
        self.superhires = enhanced && bplcon0 & BPLCON0_SHRES != 0;
        self.hires = bplcon0 & BPLCON0_HIRES != 0 && !self.superhires;
        self.plane_mask = plane_mask(bplcon0);
        let scale = match (self.superhires, self.hires) {
            (true, _) => 4,
            (_, true) => 2,
            _ => 1,
        };
        let tap = |scroll: u16| (15 + scale * (BITPLANE_OUTPUT_DELAY + scroll)) as u8;
        self.tap_odd = tap(bplcon1 & 0x000F);
        self.tap_even = tap((bplcon1 >> 4) & 0x000F);
    }

    /// True in high resolution: the registers shift four times per colour
    /// clock instead of twice.
    pub(super) fn hires(&self) -> bool {
        self.hires
    }

    /// True in SuperHires: the registers shift eight times per colour clock.
    pub(super) fn superhires(&self) -> bool {
        self.superhires
    }

    /// A write to BPLxDAT, `plane` counting from 0 for BPL1DAT.
    pub(super) fn write_data(&mut self, plane: usize, value: u16) {
        self.data[plane] = value;
        if plane == 0 {
            // All six are loaded, whatever BPU says: BPU only selects which
            // serial outputs are used (see `plane_mask`).
            for (shift, data) in self.shift.iter_mut().zip(self.data) {
                *shift = (*shift & !0xFFFF) | u128::from(data);
            }
        }
    }

    /// One pixel clock: returns the plane bits of the pixel (bit p is plane
    /// p+1, planes that are not in use read 0) and shifts all registers.
    #[inline]
    pub(super) fn step(&mut self) -> u8 {
        let mut bits = 0;
        for (plane, shift) in self.shift.iter_mut().enumerate() {
            let tap = if plane & 1 == 0 {
                self.tap_odd
            } else {
                self.tap_even
            };
            bits |= ((*shift >> tap) as u8 & 1) << plane;
            *shift <<= 1;
        }
        bits & self.plane_mask
    }
}

/// Which planes take part in the display, from BPU (BPLCON0 bits 14-12):
/// bit p set for plane p+1.
///
/// AHRM chapter 3, Table 3-5: 000 is "only a background color", 001 to 110
/// are 1 to 6 planes, 111 is "value not used".
///
/// UNDOCUMENTED: how the chip treats the planes above BPU. Here their serial
/// outputs are forced to 0 for colour selection, priority and collision
/// alike; their shift registers still load and shift.
///
/// UNDOCUMENTED: BPU = 111. Here it enables all six planes, as the rule
/// "plane p is in use if BPU >= p" gives.
///
/// UNDOCUMENTED: more than four planes in high resolution. The manual says
/// only that "in high resolution mode, you can have up to four bitplanes".
/// Here BPU is taken as it is, in both resolutions.
const fn plane_mask(bplcon0: u16) -> u8 {
    let planes = (bplcon0 >> 12) & 7;
    if planes >= 6 { 0x3F } else { (1 << planes) - 1 }
}

/// The colour mode that BPLCON0 selects.
///
/// - Dual playfield: DBLPF set (AHRM chapter 3, "Activating dual-playfield
///   mode").
/// - Hold-and-modify needs all of: HOMOD set, DBLPF clear, HIRES clear, and
///   BPU 101 or 110 (chapter 3, "Hold-and-modify mode": "The following bits
///   in BPLCON0 must be set for hold-and-modify mode to be active"). The
///   sentence before Table 3-19 says the mode is in effect "only if bit 10
///   of BPLCON0 = 1". The page scan (book page 95) shows that the book
///   prints it so; the same page has "HAM=0 (bit 11) and DPF=0 (bit 10)",
///   as the prose and the register summary do, so "bit 10" is a misprint of
///   the book.
/// - Extra-half-brite needs HOMOD clear, DBLPF clear and BPU 110 (chapter 3,
///   "Color selection in extra half brite (EHB) mode" and the BPLCON0
///   summary: "extra-half brite (EHB) enabled if DBLPF=0 and BPUx=6"). It is
///   an option of the chip, `half_brite` here.
/// - Everything else is a single playfield. That includes HOMOD set without
///   the other conditions: the manual says the mode is then not active.
pub(super) const fn playfield_mode(bplcon0: u16, half_brite: bool) -> PlayfieldMode {
    let planes = (bplcon0 >> 12) & 7;
    let hires = bplcon0 & BPLCON0_HIRES != 0;
    let homod = bplcon0 & BPLCON0_HOMOD != 0;
    if bplcon0 & BPLCON0_DBLPF != 0 {
        PlayfieldMode::Dual
    } else if homod && !hires && (planes == 5 || planes == 6) {
        PlayfieldMode::HoldAndModify
    } else if !homod && planes == 6 && half_brite {
        PlayfieldMode::ExtraHalfBrite
    } else {
        PlayfieldMode::Single
    }
}

impl Bitplanes {
    /// Writes the shift registers into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            data,
            shift,
            // What `configure` makes of BPLCON0 and BPLCON1.
            tap_odd: _,
            tap_even: _,
            plane_mask: _,
            hires: _,
            superhires: _,
        } = self;
        w.u16s(data);
        for register in shift {
            w.u128(*register);
        }
    }

    /// Reads the shift registers from a saved state. The caller calls
    /// `configure` afterwards.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            data,
            shift,
            tap_odd: _,
            tap_even: _,
            plane_mask: _,
            hires: _,
            superhires: _,
        } = self;
        r.u16s(data)?;
        for register in shift {
            *register = r.u128()?;
        }
        Ok(())
    }
}
