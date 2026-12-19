//! Bitplane DMA: where in a line the words of each bitplane are fetched, and
//! the pointers and modulos.
//!
//! Sources: HRM chapter 3, "Telling the System How to Fetch and Display
//! Data" and "Maximum Display Window Size"; chapter 6, "Blitter Operations
//! and System DMA" with Figures 6-9, 6-11 and 6-12; Appendix A, BPLxDAT,
//! BPLxPT, BPLxMOD, DDFSTRT and DDFSTOP.
//!
//! # The fetch model
//!
//! Data fetch runs in units of eight colour clocks, counted from the data
//! fetch start. In low resolution a unit holds one word of every bitplane, in
//! high resolution two words. This follows from the two formulas of chapter
//! 3: `DDFSTRT = DDFSTOP - 8 * (word count - 1)` for low resolution and
//! `DDFSTRT = DDFSTOP - 4 * (word count - 2)` for high resolution. Both say
//! that the unit that begins at DDFSTOP is the last one, and that it is
//! fetched completely.
//!
//! The formulas do not say what happens when DDFSTOP lies inside a unit.
//! "Amiga Intern" (Abacus, 1992), section 11.7, "Programming the Hardware",
//! does in its description of the two registers: "the hardware always divides
//! the lines into sections of eight bus cycles. Even in hi-res mode the
//! bit-plane DMA is performed for eight bus cycles beyond" the stop, "so that
//! 32 points are always read". (It prints DIWSTOP there and means DDFSTOP.)
//! Eight more cycles and only whole units: the last unit is then the first
//! one that begins after DDFSTOP.
//!
//! Which bitplane is read in which of the eight slots of a unit is given by
//! the tables below. They are read from page scans of Figure 6-9 (book page
//! 195) and of Figures 6-11 and 6-12 (book page 197); the OCR copy of the
//! text has lost these figures.
//!
//! Figure 6-9 also says when the data is ready: "Five clocks must occur
//! before the data fetched for a particular position can appear on-screen.
//! For example, if data fetch start is $38, data will not be available for
//! display until clock number $45 ... because display processing does not
//! begin until all of the bit-planes for a particular pixel have been
//! fetched." That is five colour clocks after the end of the unit at `$40`,
//! and it is Denise's business.

use super::{Agnus, ChipMemory, RegisterBus, Slot, dma, reg};

/// Horizontal resolution of the bitplane display, as far as it matters for
/// the data fetch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    /// Low resolution: 140 ns pixels, one word per plane in eight colour
    /// clocks.
    #[default]
    Lores,
    /// High resolution (BPLCON0 bit 15): 70 ns pixels, one word per plane in
    /// four colour clocks.
    Hires,
    /// ECS SuperHires (BPLCON0 bit 6): 35 ns pixels, one word per plane in two
    /// colour clocks.
    SuperHires,
}

/// The earliest horizontal position at which data fetch can begin.
///
/// Source: HRM chapter 3, Table 3-14 ("DDFSTRT (hw limits) $0018"), and the
/// note in Figure 6-9: "Data fetch cannot begin any sooner than cycle $18".
pub const DDF_HARD_START: u16 = 0x18;

/// The hardware data-fetch stop.
///
/// Source: HRM chapter 3, Table 3-14 ("DDFSTOP (hw limits) $00D8"), and the
/// note in Figure 6-9: a "hardware data-fetch stop has been installed at
/// count $D8 to prevent the bit-plane data-fetch from overrunning the time
/// reserved for the memory refresh or disk DMA".
pub const DDF_HARD_STOP: u16 = 0xD8;

/// The bits of DDFSTRT and DDFSTOP that exist: H8 to H3, a resolution of
/// four colour clocks (HRM Appendix A, DDFSTRT: "USE X X X X X X X X H8 H7 H6
/// H5 H4 H3 X X").
pub const DDF_MASK: u16 = 0x00FC;

/// Colour clocks in one fetch unit.
pub const FETCH_UNIT: u16 = 8;

/// The bitplane read in each of the eight slots of a low-resolution fetch
/// unit; 0 means that the slot is not used. Plane `p` is read only when the
/// bitplane count in BPLCON0 is at least `p`.
///
/// Source: HRM Figure 6-11, "Time Slots Used by a Six Bitplane Display"
/// (book page 197), which prints the timing cycle T to T+7 as: open, 4, 6,
/// 2, open, 3, 5, 1. Figure 6-9 (book page 195, "320 mode Bit-Plane DMA, by
/// plane") draws the same order for every unit of the line, with the unit
/// that starts at `$38` reading plane 4 at `$39` and plane 1 at `$3F`.
///
/// This agrees with the text. Planes 1 to 4 are on the odd positions, where
/// the fixed DMA channels are, and leave the even ones to the 68000 (chapter
/// 6: "If the display contains four or fewer low resolution bitplanes, the
/// 68000 can be granted alternate memory cycles"). Planes 6 and 5 take two
/// of the four even slots ("bitplane DMA steals 50 percent of the open
/// slots"). Plane 1 is read last, and a write to BPL1DAT is what starts the
/// output of the word (Appendix A, BPLxDAT: "The parallel-to-serial
/// conversion is triggered whenever bitplane #1 is written, indicating the
/// completion of all bitplanes for that word").
pub const LORES_FETCH_ORDER: [u8; 8] = [0, 4, 6, 2, 0, 3, 5, 1];

/// The bitplane read in each slot of a high-resolution fetch unit, which
/// holds two words of each plane.
///
/// Source: HRM Figure 6-12, "Time Slots Used by a High Resolution Display"
/// (book page 197), which prints T to T+7 as 4, 2, 3, 1, 4, 2, 3, 1, and
/// Figure 6-9 (book page 195, "640 mode Bit-Plane DMA, by plane"), where the
/// first high-resolution cycle of a normal display reads plane 4 at `$3C`
/// and plane 1 at `$3F`. Four planes take every slot (chapter 6: "bitplane
/// DMA needs all of the available memory time slots"); two planes are on
/// the odd positions and leave the even ones open.
pub const HIRES_FETCH_ORDER: [u8; 8] = [4, 2, 3, 1, 4, 2, 3, 1];

/// The bitplane read in each slot of a SuperHires fetch unit, which holds
/// four words of each plane.
///
/// UNDOCUMENTED: Appendix C, "SuperHires Mode", says only that two planes
/// saturate "DMA bandwidth as much as FOUR Hires bitplanes"; the figures of
/// chapter 6 do not show this mode. Plane 1 last, as in the two tables
/// above.
pub const SUPERHIRES_FETCH_ORDER: [u8; 8] = [2, 1, 2, 1, 2, 1, 2, 1];

/// The fetch order table of a resolution.
pub const fn fetch_order(resolution: Resolution) -> &'static [u8; 8] {
    match resolution {
        Resolution::Lores => &LORES_FETCH_ORDER,
        Resolution::Hires => &HIRES_FETCH_ORDER,
        Resolution::SuperHires => &SUPERHIRES_FETCH_ORDER,
    }
}

/// The largest plane number that has a slot in a resolution: 6, 4 or 2.
pub const fn planes_with_slots(resolution: Resolution) -> u8 {
    match resolution {
        Resolution::Lores => 6,
        Resolution::Hires => 4,
        Resolution::SuperHires => 2,
    }
}

/// The part of a line in which bitplane data is fetched: the colour clocks
/// from `start` up to `end`, exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchWindow {
    /// Horizontal position of the first slot of the first fetch unit.
    pub start: u16,
    /// Horizontal position after the last slot of the last fetch unit.
    pub end: u16,
}

impl FetchWindow {
    /// Works out the fetch window of a line from the two data-fetch
    /// registers. Returns `None` if nothing can be fetched.
    ///
    /// - Fetch starts at DDFSTRT, but not before `$18`.
    /// - Fetch runs in units of eight colour clocks. The first unit that
    ///   begins at DDFSTOP or after it is the last one (see the module
    ///   text).
    /// - The hardware stop at `$D8` acts like a DDFSTOP of `$D8` when
    ///   DDFSTOP itself is not reached first.
    /// - In the unit that begins at the hardware stop, high resolution
    ///   fetches one word, not two. Source: HRM chapter 3, "Maximum Display
    ///   Window Size": "In high resolution mode the maximum here is 49 words,
    ///   because the rightmost limit remains ($D8) and only one word is
    ///   fetched at this limit", while low resolution gets its 25th word
    ///   there. Table 3-14 repeats the numbers: "max words fetched 25 49".
    ///   Figure 6-9 marks `$E0` as the "End of Horizontal Line Data Fetch
    ///   Cycle" and draws both resolutions up to there, the high-resolution
    ///   band with a 41st cycle at `$DC` to `$DF`. For low resolution that is
    ///   the same as the text. For high resolution the drawing shows a word
    ///   more than the text allows; the text and the table are followed.
    ///
    /// UNDOCUMENTED: the manual describes only DDFSTRT below DDFSTOP, both
    /// within the limits and a multiple of eight (low resolution) or four
    /// (high resolution) apart. (Figure 6-9: "Data fetch start can only be
    /// specified at even multiples of 8 clocks"; the register has a
    /// resolution of four, and the standard high-resolution start, `$3C`,
    /// uses it.) For everything else this is the simplest
    /// reading: the positions are compared for equality as the beam passes,
    /// so a DDFSTOP that lies before the start, or beyond `$D8`, is never
    /// seen and the hardware stop ends the fetch; a DDFSTRT beyond the
    /// hardware stop fetches nothing. No unit begins after the hardware stop,
    /// which is there to keep the fetch out of the refresh slots. For SuperHires the cut at the hardware
    /// stop is taken to be the same four colour clocks as for high
    /// resolution.
    pub fn new(ddfstrt: u16, ddfstop: u16, resolution: Resolution) -> Option<Self> {
        let ddfstrt = ddfstrt & DDF_MASK;
        let ddfstop = ddfstop & DDF_MASK;
        let start = if ddfstrt < DDF_HARD_START {
            DDF_HARD_START
        } else {
            ddfstrt
        };
        if start > DDF_HARD_STOP {
            return None;
        }
        let stop = if ddfstop >= start && ddfstop <= DDF_HARD_STOP {
            ddfstop
        } else {
            DDF_HARD_STOP
        };
        let mut last_unit = start + (stop - start).div_ceil(FETCH_UNIT) * FETCH_UNIT;
        if last_unit > DDF_HARD_STOP {
            last_unit -= FETCH_UNIT;
        }
        let cut = last_unit == DDF_HARD_STOP && !matches!(resolution, Resolution::Lores);
        let end = last_unit + if cut { FETCH_UNIT / 2 } else { FETCH_UNIT };
        Some(Self { start, end })
    }

    /// Whether the horizontal position lies in the window.
    pub const fn contains(&self, h: u16) -> bool {
        h >= self.start && h < self.end
    }

    /// The bitplane (1 to 6) read at a horizontal position for a display of
    /// `planes` bitplanes, or `None` if the slot is not used for bitplane
    /// data.
    pub fn plane_at(&self, h: u16, resolution: Resolution, planes: u8) -> Option<u8> {
        if !self.contains(h) {
            return None;
        }
        let plane = fetch_order(resolution)[usize::from((h - self.start) % FETCH_UNIT)];
        (plane != 0 && plane <= planes).then_some(plane)
    }
}

impl Agnus {
    /// Performs a bitplane slot: reads the word the pointer of the plane
    /// points to, advances the pointer by one word and hands the word to
    /// BPLxDAT. In the last bitplane slot of the line the modulos are added.
    ///
    /// Source: HRM chapter 3, "Telling the System How to Fetch and Display
    /// Data": "once the data fetch begins, the pointers are continuously
    /// incremented to point to the next word to be fetched ... When the
    /// end-of-line condition is reached (defined by the data-fetch register,
    /// DDFSTOP) the modulo is added to the bitplane pointers".
    ///
    /// UNDOCUMENTED: the colour clock in which the modulo is added. Here it
    /// is the slot of the last fetch of the line. A line whose fetch is cut
    /// short, because bitplane DMA is switched off or the fetch registers are
    /// changed before that slot, gets no modulo.
    pub(super) fn bitplane_fetch(
        &mut self,
        cell: u8,
        memory: &mut impl ChipMemory,
        bus: &mut impl RegisterBus,
    ) -> Slot {
        let plane = usize::from(cell & dma::CELL_INDEX);
        let mask = self.pointer_mask();
        let pointer = self.bplpt[plane];
        let word = memory.read_word(pointer);
        self.bplpt[plane] = pointer.wrapping_add(2) & mask;
        bus.write_register(reg::BPL1DAT + 2 * plane as u16, word);
        if cell & dma::CELL_LAST != 0 {
            self.add_modulos();
        }
        Slot::Bitplane(plane as u8 + 1)
    }

    /// Adds BPL1MOD to the pointers of the odd-numbered planes in use and
    /// BPL2MOD to those of the even-numbered ones (HRM chapter 3: "There are
    /// two modulo registers: BPL1MOD for the odd-numbered bitplanes and
    /// BPL2MOD for the even-numbered bitplanes"). The modulo is a signed
    /// number of bytes with bit 0 unused (Appendix B: "15-bit modulo ... Uses
    /// 15 bits, plus sign extend").
    fn add_modulos(&mut self) {
        let mask = self.pointer_mask();
        let planes = self
            .line
            .planes
            .min(planes_with_slots(self.line.resolution));
        for plane in 0..usize::from(planes) {
            let modulo = (self.bplmod[plane & 1] & 0xFFFE) as i16;
            self.bplpt[plane] = self.bplpt[plane].wrapping_add(modulo as u32) & mask;
        }
    }
}
