//! The blitter of the Amiga's custom chip set.
//!
//! The blitter copies and combines rectangles of words in Chip memory and
//! draws lines, by direct memory access (DMA) on the chip bus that it shares
//! with the display, the disk, the audio channels, the Copper and the
//! processor. This module holds its registers and carries out a blit one bus
//! cycle at a time, so that the machine can decide for every cycle who gets
//! the bus.
//!
//! # Sources
//!
//! Commodore-Amiga, "Amiga Hardware Reference Manual", third edition (AHRM
//! below): chapter 6, "Blitter Hardware"; appendix A, "Register Summary
//! Alphabetical Order"; appendix B, "Register Summary Address Order";
//! appendix C, "Enhanced Chip Set". Nothing else was used. Where the manual leaves a behaviour
//! open, the simplest behaviour that agrees with its text was chosen and
//! marked `UNDOCUMENTED:` at the place in the code; these points are to be
//! settled with test programs on a real machine.
//!
//! # What the machine has to do
//!
//! - Pass writes to the blitter's registers to [`Blitter::write_register`].
//!   Writing BLTSIZE (or BLTSIZH on the Enhanced Chip Set) starts a blit.
//! - While [`Blitter::is_running`] is true, decide for every bus cycle
//!   whether the blitter may have it, and call [`Blitter::step`] when it may.
//!   The blitter runs only while DMAEN and BLTEN are set in DMACON; display,
//!   disk, audio and Copper come first; and with BLTPRI ("blitter nasty")
//!   clear the blitter gives the processor one cycle after the processor has
//!   waited for three (AHRM chapter 6, "Blitter Operations and System DMA").
//!   All of that is the business of the scheduler. [`Blitter::next_cycle`]
//!   says, without changing anything, what the next cycle will be, so that
//!   the scheduler can tell a cycle that needs the bus from one that does
//!   not.
//! - Put [`Blitter::dmaconr_bits`] into DMACONR, and set the BLIT bit of
//!   INTREQ when [`Blitter::take_interrupt`] returns true.
//!
//! # Timing
//!
//! A bus cycle ("memory cycle", "color clock", about 280 ns) is two ticks of
//! the 7.16 MHz system clock, which is the unit of the manual's section
//! "Blitter Speed": "The minimum blitter cycle is four ticks; the maximum is
//! eight ticks. Use of the A register is always free. Use of the B register
//! always adds two ticks to the blitter cycle. Use of either C or D is free,
//! but use of both adds another two ticks."
//!
//! In area mode the order of bus cycles follows Table 6-2 of the manual,
//! "Typical Blitter Cycle Sequence", which shows a blit of three words for
//! every combination of the USE bits (bits 11-8 of BLTCON0; "An" is the
//! fetch of word n for source A, "Dn" the write of result n, "-" a cycle
//! without bus access):
//!
//! | USE | channels | cycles per word | sequence for three words |
//! |-----|----------|-----------------|--------------------------|
//! | F | A B C D | 4 | A0 B0 C0 - A1 B1 C1 D0 A2 B2 C2 D1 D2 |
//! | E | A B C   | 3 | A0 B0 C0 A1 B1 C1 A2 B2 C2 |
//! | D | A B D   | 3 | A0 B0 - A1 B1 D0 A2 B2 D1 - D2 |
//! | C | A B     | 3 | A0 B0 - A1 B1 - A2 B2 |
//! | B | A C D   | 3 | A0 C0 - A1 C1 D0 A2 C2 D1 - D2 |
//! | A | A C     | 2 | A0 C0 A1 C1 A2 C2 |
//! | 9 | A D     | 2 | A0 - A1 D0 A2 D1 - D2 |
//! | 8 | A       | 2 | A0 - A1 - A2 |
//! | 7 | B C D   | 4 | B0 C0 - - B1 C1 D0 - B2 C2 D1 - D2 |
//! | 6 | B C     | 3 | B0 C0 - B1 C1 - B2 C2 |
//! | 5 | B D     | 3 | B0 - - B1 D0 - B2 D1 - D2 |
//! | 4 | B       | 3 | B0 - - B1 - - B2 |
//! | 3 | C D     | 3 | C0 - - C1 D0 - C2 D1 - D2 |
//! | 2 | C       | 2 | C0 - C1 - C2 |
//! | 1 | D       | 2 | D0 - D1 - D2 |
//! | 0 | none    | 2 | - - - - - (the manual prints four dashes) |
//!
//! [`area_cycles_per_word`] and [`area_blit_cycles`] give the numbers for
//! any USE code and length. How the table was read from the OCR text, how
//! it is carried over to blits of other lengths, and what it leaves open
//! is written down in the private module `sequence`. In line mode a pixel
//! takes four bus cycles ([`LINE_CYCLES_PER_PIXEL`]).
//!
//! # The data path
//!
//! "The order of operations in the blitter is masking, shifting, logical
//! combination of sources, area fill, and zero flag setting" (AHRM chapter
//! 6, "Blitter Key Points"). Figure 6-13 shows the registers involved; of
//! its labels the OCR text keeps "B old", "B hold", the two masks and the
//! two 32-bit shifters, and the A path is described here with the same
//! words:
//!
//! - Source A: the word in BLTADAT (fetched, or left as loaded when the A
//!   channel is off) is first ANDed with the first word mask, the last word
//!   mask, or both, then goes through a 32-bit shifter together with the
//!   masked word before it ("A old").
//! - Source B: every word that is loaded into BLTBDAT, by a fetch or by the
//!   processor, goes through a 32-bit shifter together with the word loaded
//!   before it ("B old"), and the result is kept ("B hold"). This is why the
//!   manual warns that "shifts are done on immediate data as soon as it is
//!   loaded".
//! - Source C: the word in BLTCDAT.
//! - The function generator combines the three, the fill logic may change
//!   the result, the zero detector looks at it, and it waits in BLTDDAT to be
//!   written through D.
//!
//! The two sources are treated differently on the strength of two passages
//! of chapter 6. For A, the example of Figure 6-4 uses a constant in BLTADAT
//! with first and last word masks and, in its second form, an A shift: mask
//! and shift must act anew on every word of the blit. For B, the warning at
//! the end of "Shifts and Masks" says that a word loaded before the shift
//! was changed keeps the shift it was loaded with.

mod execute;
mod logic;
mod sequence;

pub use sequence::{LINE_CYCLES_PER_PIXEL, area_blit_cycles, area_cycles_per_word};

/// Register offsets from the base of the custom chips ($DFF000).
///
/// Appendix A gives the offset with the description of BLTCON0, BLTCON1,
/// BLTAFWM, BLTALWM, BLTSIZE, BLTCON0L, BLTSIZV, BLTSIZH and, as the example
/// for "x", of the A channel's pointer, modulo and data registers. The
/// offsets of the other channels are their positions in the address-ordered
/// list of appendix B, where the registers of the channels stand in the order
/// C, B, A, D; the address column of that list is lost in the OCR text, and
/// the offsets given in appendix A fix the positions.
pub mod register {
    /// BLTCON0: A shift, USE bits and the logic function.
    pub const BLTCON0: u16 = 0x040;
    /// BLTCON1: B shift and the mode bits.
    pub const BLTCON1: u16 = 0x042;
    /// BLTAFWM: first word mask for source A.
    pub const BLTAFWM: u16 = 0x044;
    /// BLTALWM: last word mask for source A.
    pub const BLTALWM: u16 = 0x046;
    /// BLTCPTH: pointer of source C, high bits.
    pub const BLTCPTH: u16 = 0x048;
    /// BLTCPTL: pointer of source C, low word.
    pub const BLTCPTL: u16 = 0x04A;
    /// BLTBPTH: pointer of source B, high bits.
    pub const BLTBPTH: u16 = 0x04C;
    /// BLTBPTL: pointer of source B, low word.
    pub const BLTBPTL: u16 = 0x04E;
    /// BLTAPTH: pointer of source A, high bits.
    pub const BLTAPTH: u16 = 0x050;
    /// BLTAPTL: pointer of source A, low word.
    pub const BLTAPTL: u16 = 0x052;
    /// BLTDPTH: pointer of destination D, high bits.
    pub const BLTDPTH: u16 = 0x054;
    /// BLTDPTL: pointer of destination D, low word.
    pub const BLTDPTL: u16 = 0x056;
    /// BLTSIZE: width and height; writing it starts the blit.
    pub const BLTSIZE: u16 = 0x058;
    /// BLTCON0L (Enhanced Chip Set): the low byte of BLTCON0.
    pub const BLTCON0L: u16 = 0x05A;
    /// BLTSIZV (Enhanced Chip Set): height, 15 bits.
    pub const BLTSIZV: u16 = 0x05C;
    /// BLTSIZH (Enhanced Chip Set): width, 11 bits; writing it starts the
    /// blit.
    pub const BLTSIZH: u16 = 0x05E;
    /// BLTCMOD: modulo of source C.
    pub const BLTCMOD: u16 = 0x060;
    /// BLTBMOD: modulo of source B.
    pub const BLTBMOD: u16 = 0x062;
    /// BLTAMOD: modulo of source A.
    pub const BLTAMOD: u16 = 0x064;
    /// BLTDMOD: modulo of destination D.
    pub const BLTDMOD: u16 = 0x066;
    /// BLTCDAT: data register of source C.
    pub const BLTCDAT: u16 = 0x070;
    /// BLTBDAT: data register of source B.
    pub const BLTBDAT: u16 = 0x072;
    /// BLTADAT: data register of source A.
    pub const BLTADAT: u16 = 0x074;
}

/// Bits of BLTCON0 (AHRM appendix A, "BLTCON0").
pub mod bltcon0 {
    /// ASH3-0: shift of source A; in line mode, the bit position of the
    /// pixel within its word.
    pub const ASH_MASK: u16 = 0xF000;
    /// The position of the lowest bit of the A shift.
    pub const ASH_SHIFT: u32 = 12;
    /// USEA: fetch source A from memory.
    pub const USEA: u16 = 0x0800;
    /// USEB: fetch source B from memory.
    pub const USEB: u16 = 0x0400;
    /// USEC: fetch source C from memory.
    pub const USEC: u16 = 0x0200;
    /// USED: write the result to memory.
    pub const USED: u16 = 0x0100;
    /// LF7-0: the logic function, one bit per minterm.
    pub const LF_MASK: u16 = 0x00FF;
}

/// Bits of BLTCON1 (AHRM appendix A, "BLTCON1").
///
/// The prose of chapter 6 calls the fill carry-in "bit 3"; that is a slip,
/// for the paragraph before it gives bit 3 to inclusive fill, and the bit
/// table of appendix A has FCI at bit 2, IFE at bit 3 and EFE at bit 4.
///
/// UNDOCUMENTED: chapter 6 says of line mode that "the OVFLAG should be
/// cleared", without saying what the flag does or which bit it is; appendix
/// A shows bit 5 as "0 (Reserved)" in line mode. Bits 5 and, in area mode,
/// 6 have no effect here, nor has bit 7 on the original chip set.
pub mod bltcon1 {
    /// BSH3-0: shift of source B; in line mode, the bit of BLTBDAT at which
    /// the texture starts.
    pub const BSH_MASK: u16 = 0xF000;
    /// The position of the lowest bit of the B shift.
    pub const BSH_SHIFT: u32 = 12;
    /// DOFF (Enhanced Chip Set only): no output on channel D (appendix C).
    pub const DOFF: u16 = 0x0080;
    /// SIGN (line mode): the sign of the error accumulator.
    pub const SIGN: u16 = 0x0040;
    /// EFE (area mode): exclusive fill enable.
    pub const EFE: u16 = 0x0010;
    /// IFE (area mode): inclusive fill enable.
    pub const IFE: u16 = 0x0008;
    /// FCI (area mode): fill carry input.
    pub const FCI: u16 = 0x0004;
    /// DESC (area mode): descending mode.
    pub const DESC: u16 = 0x0002;
    /// LINE: line mode.
    pub const LINE: u16 = 0x0001;
    /// SUD (line mode): "sometimes up or down"; the line advances
    /// horizontally at every pixel and vertically at some.
    pub const SUD: u16 = 0x0010;
    /// SUL (line mode): "sometimes up or left".
    pub const SUL: u16 = 0x0008;
    /// AUL (line mode): "always up or left".
    pub const AUL: u16 = 0x0004;
    /// SING (line mode): a single bit per horizontal line.
    pub const SING: u16 = 0x0002;
}

/// BBUSY in DMACONR: a blit is in progress (AHRM appendix A, "DMACON").
pub const DMACONR_BBUSY: u16 = 0x4000;
/// BZERO in DMACONR: the last blit produced no one bit.
pub const DMACONR_BZERO: u16 = 0x2000;

/// The pointer bits used by the original chip set with 512 KB of Chip
/// memory: "On machines with 512 KB of Chip memory, the most significant 13
/// bits are ignored" and "the least significant bit of the address is
/// ignored" (AHRM chapter 6, "DMA Channels"). Appendix A agrees: BLTxPTH
/// holds the "high 3 bits".
pub const OCS_POINTER_MASK: u32 = 0x0007_FFFE;
/// The pointer bits used by the Enhanced Chip Set: BLTxPTH holds the "high
/// 5 bits, was 3 bits" (AHRM appendix C, "Other ECS Modifications"). That is
/// the two megabytes of the A3000; a machine whose Agnus reaches less passes
/// its own mask to [`Blitter::with_pointer_mask`].
pub const ECS_POINTER_MASK: u32 = 0x001F_FFFE;

/// Which generation of the custom chips the blitter belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChipSet {
    /// The original chip set.
    Ocs,
    /// The Enhanced Chip Set: adds BLTSIZV, BLTSIZH, BLTCON0L and the DOFF
    /// bit of BLTCON1 (AHRM appendix C).
    Ecs,
}

/// One of the blitter's four DMA channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Source A, with masks and a shifter.
    A,
    /// Source B, with a shifter.
    B,
    /// Source C.
    C,
    /// Destination D.
    D,
}

/// Chip memory, as the blitter sees it.
pub trait ChipMemory {
    /// Reads the word at `address`. The address is even and lies within the
    /// pointer mask of the blitter; the implementor wraps it to the size of
    /// the Chip memory that is fitted.
    fn read_word(&mut self, address: u32) -> u16;
    /// Writes the word at `address`; see [`ChipMemory::read_word`].
    fn write_word(&mut self, address: u32, value: u16);
}

/// What one call of [`Blitter::step`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlitterCycle {
    /// No blit is in progress; nothing happened.
    Idle,
    /// A cycle of the blit without bus access.
    Internal,
    /// A word was fetched for a source channel.
    Read {
        /// The channel, A, B or C.
        channel: Channel,
        /// The address that was read.
        address: u32,
        /// The word that was read.
        value: u16,
    },
    /// A word was written through channel D.
    Write {
        /// The address that was written.
        address: u32,
        /// The word that was written.
        value: u16,
    },
}

impl BlitterCycle {
    /// True when the cycle used the chip bus.
    #[must_use]
    pub const fn used_bus(self) -> bool {
        matches!(self, Self::Read { .. } | Self::Write { .. })
    }
}

/// What the next call of [`Blitter::step`] will do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextCycle {
    /// No blit is in progress.
    Idle,
    /// A cycle without bus access.
    Internal,
    /// A fetch for the given source channel.
    Read(Channel),
    /// A write through channel D.
    Write,
}

impl NextCycle {
    /// True when the cycle needs the chip bus.
    #[must_use]
    pub const fn needs_bus(self) -> bool {
        matches!(self, Self::Read(_) | Self::Write)
    }
}

/// Where a blit stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No blit is in progress.
    Idle,
    /// Words (area mode) or pixels (line mode) are being worked on.
    Words,
    /// All words are done; the last result is still to be written.
    Tail,
}

/// The blitter: its registers and the state of the blit in progress.
///
/// The value is plain data. Two blitters that got the same register writes
/// and the same memory contents at the same cycles are equal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blitter {
    chip_set: ChipSet,
    /// The bits of a pointer register that exist.
    pointer_mask: u32,
    /// True for the first Agnus, where BBUSY comes on with the first cycle of
    /// a blit and not with the write to BLTSIZE.
    busy_delayed: bool,

    // The registers the processor writes.
    bltcon0: u16,
    bltcon1: u16,
    bltafwm: u16,
    bltalwm: u16,
    bltapt: u32,
    bltbpt: u32,
    bltcpt: u32,
    bltdpt: u32,
    bltamod: u16,
    bltbmod: u16,
    bltcmod: u16,
    bltdmod: u16,
    bltadat: u16,
    bltbdat: u16,
    bltcdat: u16,
    /// BLTDDAT: the result that waits to be written.
    bltddat: u16,
    /// BLTSIZV (Enhanced Chip Set).
    bltsizv: u16,

    // The data path (Figure 6-13).
    /// "A old": the masked A word of the previous word.
    a_old: u16,
    /// "B old": the word loaded into BLTBDAT before the current one.
    b_old: u16,
    /// "B hold": the shifted B word.
    b_hold: u16,
    /// The fill state carried from word to word along a row.
    fill_carry: bool,

    // The blit in progress.
    phase: Phase,
    /// The position in the period of the current word, or in the tail.
    slot: u8,
    /// The width of the blit in words.
    width: u16,
    /// The words still to do in the current row, the current one included.
    row_words_left: u16,
    /// The rows (area mode) or pixels (line mode) still to do, the current
    /// one included.
    rows_left: u16,
    /// True when the current word has been through the data path already.
    word_combined: bool,
    /// True when BLTDDAT holds a result that has not been written.
    d_pending: bool,
    /// True when the waiting result is the last word of its row.
    d_pending_ends_row: bool,
    /// Line mode: a dot has been drawn on the current horizontal line.
    line_dot_done: bool,
    /// True once the blit in progress has had a cycle.
    had_cycle: bool,

    /// BZERO.
    zero: bool,
    /// A blit has finished and the event has not been taken.
    interrupt: bool,
}

impl Blitter {
    /// A blitter of the given chip set, with the pointer width the manual
    /// gives for it ([`OCS_POINTER_MASK`], [`ECS_POINTER_MASK`]).
    ///
    /// UNDOCUMENTED: the manual does not give the contents of the registers
    /// after power-on. Everything starts as zero, no blit is in progress and
    /// BZERO is clear.
    #[must_use]
    pub const fn new(chip_set: ChipSet) -> Self {
        let pointer_mask = match chip_set {
            ChipSet::Ocs => OCS_POINTER_MASK,
            ChipSet::Ecs => ECS_POINTER_MASK,
        };
        Self::with_pointer_mask(chip_set, pointer_mask)
    }

    /// A blitter whose pointer registers have the bits set in `pointer_mask`.
    ///
    /// "On machines with more Chip memory, fewer bits will be ignored" (AHRM
    /// chapter 6, "DMA Channels"): a machine with 1 MB of Chip memory passes
    /// `0x000F_FFFE`. Bit 0 never exists and is cleared here.
    #[must_use]
    pub const fn with_pointer_mask(chip_set: ChipSet, pointer_mask: u32) -> Self {
        Self {
            chip_set,
            pointer_mask: pointer_mask & !1,
            busy_delayed: false,
            bltcon0: 0,
            bltcon1: 0,
            bltafwm: 0,
            bltalwm: 0,
            bltapt: 0,
            bltbpt: 0,
            bltcpt: 0,
            bltdpt: 0,
            bltamod: 0,
            bltbmod: 0,
            bltcmod: 0,
            bltdmod: 0,
            bltadat: 0,
            bltbdat: 0,
            bltcdat: 0,
            bltddat: 0,
            bltsizv: 0,
            a_old: 0,
            b_old: 0,
            b_hold: 0,
            fill_carry: false,
            phase: Phase::Idle,
            slot: 0,
            width: 0,
            row_words_left: 0,
            rows_left: 0,
            word_combined: false,
            d_pending: false,
            d_pending_ends_row: false,
            line_dot_done: false,
            had_cycle: false,
            zero: false,
            interrupt: false,
        }
    }

    /// The chip set this blitter belongs to.
    #[must_use]
    pub const fn chip_set(&self) -> ChipSet {
        self.chip_set
    }

    /// The bits of a pointer register that exist.
    #[must_use]
    pub const fn pointer_mask(&self) -> u32 {
        self.pointer_mask
    }

    /// Chooses when BBUSY comes on.
    ///
    /// With `false`, the default, it comes on with the write that starts the
    /// blit. With `true` it comes on with the first cycle of the blit. The
    /// manual describes both: "If a blit has just been started but has been
    /// locked out of memory access [...] this bit may not yet be set", and
    /// "Starting with the Fat Agnus the blitter busy bit has been 'fixed' to
    /// be set as soon as you write to BLTSIZE to start the blit, rather than
    /// when the blitter gets its first DMA cycle" (AHRM chapter 6, "Blitter
    /// Done Flag").
    ///
    /// UNDOCUMENTED: for the first Agnus, "its first DMA cycle" is taken to
    /// be the first cycle of the blit of any kind, with or without bus
    /// access.
    pub const fn set_busy_delayed(&mut self, delayed: bool) {
        self.busy_delayed = delayed;
    }

    /// Writes a register. `offset` is the offset of the register from the
    /// base of the custom chips, as in [`register`].
    ///
    /// Returns false when the offset is not a register of this blitter; the
    /// registers of the Enhanced Chip Set are not registers of an original
    /// blitter.
    ///
    /// UNDOCUMENTED: the manual only says that "when a blit is in progress,
    /// none of the blitter registers should be written". Here the registers
    /// are the same ones the blit works with, so a write during a blit takes
    /// effect from the next cycle on, and a write that starts a blit while
    /// one is in progress abandons the old blit, without an interrupt for
    /// it, and starts the new one.
    pub fn write_register(&mut self, offset: u16, value: u16) -> bool {
        let ecs = self.chip_set == ChipSet::Ecs;
        match offset {
            register::BLTCON0 => self.bltcon0 = value,
            register::BLTCON1 => self.bltcon1 = value,
            register::BLTAFWM => self.bltafwm = value,
            register::BLTALWM => self.bltalwm = value,
            register::BLTCPTH => self.bltcpt = self.with_high_word(self.bltcpt, value),
            register::BLTCPTL => self.bltcpt = self.with_low_word(self.bltcpt, value),
            register::BLTBPTH => self.bltbpt = self.with_high_word(self.bltbpt, value),
            register::BLTBPTL => self.bltbpt = self.with_low_word(self.bltbpt, value),
            register::BLTAPTH => self.bltapt = self.with_high_word(self.bltapt, value),
            register::BLTAPTL => self.bltapt = self.with_low_word(self.bltapt, value),
            register::BLTDPTH => self.bltdpt = self.with_high_word(self.bltdpt, value),
            register::BLTDPTL => self.bltdpt = self.with_low_word(self.bltdpt, value),
            register::BLTSIZE => {
                // "The width is stored in the least significant six bits
                // [...]. If a value of zero is stored, a width count of 64
                // words is used. [...] The height is stored in the upper ten
                // bits [...], with zero representing a height of 1024 rows"
                // (AHRM chapter 6, "DMA Channels").
                let width = match value & 0x003F {
                    0 => 64,
                    width => width,
                };
                let height = match value >> 6 {
                    0 => 1024,
                    height => height,
                };
                self.start(width, height);
            }
            register::BLTCON0L if ecs => {
                // "The BLTCON0L register writes the low bits of BLTCON0"
                // (AHRM appendix C); appendix A: "lower 8 bits (minterms)".
                self.bltcon0 = (self.bltcon0 & 0xFF00) | (value & 0x00FF);
            }
            register::BLTSIZV if ecs => self.bltsizv = value,
            register::BLTSIZH if ecs => {
                // AHRM appendix C, "Big Blits": 11 bits of width for "32768
                // pixels max", 15 bits of height for "32768 lines max";
                // "BLTSIZV should be written first, followed by BLTSIZH,
                // which starts the blitter".
                // UNDOCUMENTED: the appendix does not say what zero means.
                // The stated maxima are reached only if zero stands for 2048
                // words and 32768 lines, as it stands for 64 and 1024 in
                // BLTSIZE, and so it is taken.
                let width = match value & 0x07FF {
                    0 => 2048,
                    width => width,
                };
                let height = match self.bltsizv & 0x7FFF {
                    0 => 32768,
                    height => height,
                };
                self.start(width, height);
            }
            register::BLTCMOD => self.bltcmod = value,
            register::BLTBMOD => self.bltbmod = value,
            register::BLTAMOD => self.bltamod = value,
            register::BLTDMOD => self.bltdmod = value,
            register::BLTCDAT => self.bltcdat = value,
            register::BLTBDAT => self.load_b(value),
            register::BLTADAT => self.bltadat = value,
            _ => return false,
        }
        true
    }

    /// BBUSY, for DMACONR: "This flag is set when a blit is in progress"
    /// (AHRM chapter 6, "Blitter Done Flag"). See
    /// [`Blitter::set_busy_delayed`].
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.is_running() && (self.had_cycle || !self.busy_delayed)
    }

    /// BZERO, for DMACONR: true when the logic operation "has resulted in
    /// zero bits for all destination bits, even if those destination bits
    /// are not written due to the D DMA channel being disabled". "The Zero
    /// flag is only valid after the blitter has completed its operation"
    /// (AHRM chapter 6, "Zero Flag"); during a blit this is the flag for the
    /// words done so far.
    #[must_use]
    pub const fn zero(&self) -> bool {
        self.zero
    }

    /// The blitter's two bits of DMACONR: [`DMACONR_BBUSY`] and
    /// [`DMACONR_BZERO`].
    #[must_use]
    pub const fn dmaconr_bits(&self) -> u16 {
        let busy = if self.busy() { DMACONR_BBUSY } else { 0 };
        let zero = if self.zero { DMACONR_BZERO } else { 0 };
        busy | zero
    }

    /// True from the write that starts a blit until its last cycle is done.
    /// This is what the scheduler goes by; it differs from
    /// [`Blitter::busy`] only for the first Agnus.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// True when a blit has finished and [`Blitter::take_interrupt`] has not
    /// been called since.
    #[must_use]
    pub const fn interrupt_pending(&self) -> bool {
        self.interrupt
    }

    /// Takes the "blit finished" event: returns true once for every blit
    /// that has finished, and the machine then sets the BLIT bit of INTREQ
    /// (AHRM chapter 6, "Interrupt Flag"; appendix A, "INTREQ", bit 6).
    ///
    /// UNDOCUMENTED: the manual says the flag "is set whenever a blit
    /// finishes", not in which cycle. The event is raised, and BBUSY
    /// cleared, at the end of the last cycle of the blit.
    pub const fn take_interrupt(&mut self) -> bool {
        let interrupt = self.interrupt;
        self.interrupt = false;
        interrupt
    }

    /// True when the next call of [`Blitter::step`] reads or writes memory.
    /// Shorthand for `self.next_cycle().needs_bus()`.
    #[must_use]
    pub fn next_cycle_needs_bus(&self) -> bool {
        self.next_cycle().needs_bus()
    }

    /// Carries the blit in progress through to its end and returns the
    /// number of cycles that took. Does nothing and returns zero when no
    /// blit is in progress.
    ///
    /// This is [`Blitter::step`] called until the blit is over: memory and
    /// flags end up exactly as they do when the cycles are taken one by one.
    pub fn run_to_completion(&mut self, memory: &mut impl ChipMemory) -> u32 {
        let mut cycles = 0;
        while self.is_running() {
            self.step(memory);
            cycles += 1;
        }
        cycles
    }

    /// The contents of BLTCON0. In line mode the blitter moves the A shift
    /// itself; see [`Blitter::step`].
    #[must_use]
    pub const fn control0(&self) -> u16 {
        self.bltcon0
    }

    /// The contents of BLTCON1. In line mode the blitter changes SIGN and
    /// the B shift itself; see [`Blitter::step`].
    #[must_use]
    pub const fn control1(&self) -> u16 {
        self.bltcon1
    }

    /// The contents of BLTAFWM.
    #[must_use]
    pub const fn first_word_mask(&self) -> u16 {
        self.bltafwm
    }

    /// The contents of BLTALWM.
    #[must_use]
    pub const fn last_word_mask(&self) -> u16 {
        self.bltalwm
    }

    /// The pointer register of a channel: only the bits of
    /// [`Blitter::pointer_mask`] are ever set.
    #[must_use]
    pub const fn pointer(&self, channel: Channel) -> u32 {
        match channel {
            Channel::A => self.bltapt,
            Channel::B => self.bltbpt,
            Channel::C => self.bltcpt,
            Channel::D => self.bltdpt,
        }
    }

    /// The modulo register of a channel, as written.
    #[must_use]
    pub const fn modulo(&self, channel: Channel) -> u16 {
        match channel {
            Channel::A => self.bltamod,
            Channel::B => self.bltbmod,
            Channel::C => self.bltcmod,
            Channel::D => self.bltdmod,
        }
    }

    /// The data register of a channel: BLTADAT, BLTBDAT and BLTCDAT hold the
    /// word last fetched or loaded, BLTDDAT the result last produced.
    #[must_use]
    pub const fn data(&self, channel: Channel) -> u16 {
        match channel {
            Channel::A => self.bltadat,
            Channel::B => self.bltbdat,
            Channel::C => self.bltcdat,
            Channel::D => self.bltddat,
        }
    }

    /// Replaces the high word of a pointer. Bits that do not exist read as
    /// zero from then on.
    const fn with_high_word(&self, pointer: u32, value: u16) -> u32 {
        (((value as u32) << 16) | (pointer & 0x0000_FFFF)) & self.pointer_mask
    }

    /// Replaces the low word of a pointer.
    const fn with_low_word(&self, pointer: u32, value: u16) -> u32 {
        ((pointer & 0xFFFF_0000) | value as u32) & self.pointer_mask
    }

    /// Loads a word into BLTBDAT, from the bus or from the processor, and
    /// draws it through the B shifter.
    ///
    /// "The act of loading one of the data registers 'draws' the data
    /// through the machine and shifts it": the shift that is set at the time
    /// of loading is the one that counts (AHRM chapter 6, the warning at the
    /// end of "Shifts and Masks").
    ///
    /// UNDOCUMENTED: what comes in at the open end when the processor loads
    /// the register. The processor's write is treated exactly like a fetch:
    /// the bits come from the word loaded before ("B old" of Figure 6-13),
    /// which is zero after the start of a blit until the first load.
    fn load_b(&mut self, value: u16) {
        self.bltbdat = value;
        let shift = self.bltcon1 >> bltcon1::BSH_SHIFT;
        let descending = self.bltcon1 & bltcon1::DESC != 0;
        self.b_hold = logic::barrel_shift(self.b_old, value, shift, descending);
        self.b_old = value;
    }

    /// True when LINE is set in BLTCON1.
    const fn line_mode(&self) -> bool {
        self.bltcon1 & bltcon1::LINE != 0
    }

    /// Starts a blit of `width` words by `height` rows; in line mode, a line
    /// of `height` pixels.
    ///
    /// "When the BLTSIZE register is written the blit is started" (AHRM
    /// chapter 6, "Blitter Done Flag").
    const fn start(&mut self, width: u16, height: u16) {
        self.phase = Phase::Words;
        self.slot = 0;
        self.width = width;
        self.row_words_left = width;
        self.rows_left = height;
        self.word_combined = false;
        self.d_pending = false;
        self.d_pending_ends_row = false;
        self.line_dot_done = false;
        self.had_cycle = false;
        // "For the first word of the blit, zeros are shifted in" (AHRM
        // chapter 6, "Shifts and Masks").
        // UNDOCUMENTED: the manual does not say when the old-data registers
        // are cleared. They are cleared here, at the start; "B hold" is left
        // alone, so that a B word the processor loaded before the blit keeps
        // the shifted value it got when it was loaded.
        self.a_old = 0;
        self.b_old = 0;
        self.fill_carry = false;
        // The zero flag "will stay true" unless a one bit is produced.
        self.zero = true;
    }
}
