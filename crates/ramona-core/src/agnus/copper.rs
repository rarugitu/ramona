//! The Copper.
//!
//! Sources: HRM chapter 2, "Coprocessor Hardware"; Appendix A, COPCON,
//! COPINS, COPJMPx, COPxLC; Appendix C, "Interpretational Differences"
//! (COPCON in the ECS).
//!
//! # Timing, as far as the manual gives it
//!
//! - The Copper asks for the bus in alternate slots only (chapter 2: "a
//!   two-cycle processor that requests the bus only during odd-numbered
//!   memory cycles"). See [`copper_can_use`] for which ones these are.
//! - An instruction is two words, each fetched in one slot. "The MOVE and
//!   SKIP instructions require two memory cycles ... four memory cycle times
//!   are required per instruction. The WAIT instruction requires three memory
//!   cycles and six memory cycle times; it takes one extra memory cycle to
//!   wake up" (chapter 2, "What is a Copper Instruction?").
//! - A MOVE writes its data in the slot of its second word: "RAM data moved
//!   by MOVE instruction at IR2 time directly from RAM to the address given
//!   by the DA field" (Appendix A, COPINS).
//! - While it waits the Copper "is off the bus and not using memory cycles"
//!   (chapter 2, "The WAIT Instruction").
//!
//! - While it waits, "the Copper examines the contents of the video beam
//!   position counter directly" (chapter 2, "About the Copper"): the
//!   comparison does not need a slot. This matters at the end of a line. The
//!   manual's own loop example waits for horizontal position `$E2`, "the last
//!   real horizontal position available", to get into the next line; that
//!   works only if the position is noticed in a colour clock in which the
//!   Copper cannot have the bus.
//! - The first comparison of a WAIT belongs to its third memory cycle, the
//!   one after the two words: it is made in the first slot the Copper can
//!   have after the second word, and if the position has been reached already,
//!   that slot is the one for waking up. Only a Copper that has found the
//!   position not reached yet goes off the bus and watches the beam. This
//!   matters at the end of a line too. When the second word comes at `$E0`,
//!   the next slot is the first one of the next line, because the one at
//!   `$E2` belongs to the memory refresh.
//!
//!   UNDOCUMENTED: the manual does not spell this out. It follows that a
//!   Copper that is busy over the end of line 255 can go on with a WAIT for a
//!   line beyond it: that WAIT is not compared with the end of line 255, which
//!   is above every position.
//!
//! So a MOVE or a SKIP that begins in slot `h` has its second word in slot
//! `h + 2`, and the next instruction begins in slot `h + 4`. A WAIT whose
//! position has been reached already has its second word in `h + 2`, spends
//! the slot `h + 4` waking up, and the next instruction begins in `h + 6`.
//! Slots taken by a channel of higher priority push all of this back.

use super::{Agnus, ChipMemory, RegisterBus};

/// Whether the Copper can ask for the slot at horizontal position `h`.
///
/// The Copper uses every second slot, and they are the ones that the fixed
/// DMA channels do not use (chapter 2: this "prevents collision with audio,
/// disk, refresh, sprites, and most low resolution display DMA access").
/// With the fixed channels on the odd positions (see `dma.rs`), the Copper
/// has the even ones. This fits the comparison of the horizontal position,
/// which leaves out the lowest bit: "there are 113 positions available for
/// Copper operations" up to `$E2` (chapter 2, "Horizontal Beam Position").
pub const fn copper_can_use(h: u16) -> bool {
    h & 1 == 0
}

/// What the Copper does with its next slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopperState {
    /// Fetch the first word of an instruction.
    #[default]
    FetchFirst,
    /// Fetch the second word and carry the instruction out.
    FetchSecond,
    /// Both words of a WAIT are there: compare for the first time, and wake
    /// up in the same slot if the beam has reached the position already.
    Compare,
    /// A WAIT is in progress: stay off the bus until the beam has reached the
    /// position.
    Waiting,
    /// The position of a WAIT has been reached: spend one slot waking up.
    WakeUp,
}

/// The state of the Copper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Copper {
    /// Program counter: address of the next word to fetch.
    pub pc: u32,
    /// The location registers COP1LC and COP2LC.
    pub location: [u32; 2],
    /// First instruction word (IR1) of the instruction in progress.
    pub ir1: u16,
    /// Second instruction word (IR2) of the instruction in progress.
    pub ir2: u16,
    /// What the next slot is used for.
    pub state: CopperState,
    /// The danger bit, CDANG, bit 1 of COPCON.
    pub danger: bool,
}

impl Copper {
    /// Reloads the program counter from COP1LC (`which` = 0) or COP2LC
    /// (`which` = 1) and makes the next slot the start of an instruction.
    ///
    /// Source: HRM chapter 2, "Jump Strobe Address": "the Copper reloads its
    /// program counter from the corresponding location register", "from
    /// which its next instruction will be fetched".
    ///
    /// UNDOCUMENTED: whether a jump costs slots of its own. Here it costs
    /// none, and an instruction or a WAIT that is in progress is dropped.
    pub(super) fn jump(&mut self, which: usize) {
        self.pc = self.location[which];
        self.state = CopperState::FetchFirst;
    }

    /// Stops the Copper until the next jump.
    ///
    /// It is left in the state in which a program stops it, the WAIT for a
    /// position the beam never reaches (`$FFFF`, `$FFFE`; HRM chapter 2,
    /// "Stopping the Copper").
    const fn stop(&mut self) {
        self.ir1 = 0xFFFF;
        self.ir2 = 0xFFFE;
        self.state = CopperState::Waiting;
    }
}

impl Agnus {
    /// The comparison of WAIT and SKIP: whether the beam has reached the
    /// position in IR1, looking only at the bits enabled in IR2, and, if the
    /// blitter-finished-disable bit is 0, whether the blitter has finished.
    ///
    /// Source: HRM chapter 2, "The WAIT Instruction", "The SKIP Instruction",
    /// "Copper Loops and Branches and Comparison Enable" and "Using the
    /// Copper with the Blitter". IR1 bits 15 to 8 are the vertical position
    /// and bits 7 to 1 the horizontal one; IR2 bits 14 to 1 enable the
    /// matching bits of the comparison; the beam must be "equal to or greater
    /// than these combined bits". Bit 15 of IR2 is the BFD bit, so the top
    /// bit of the vertical position cannot be masked and always takes part.
    /// Only the low eight bits of the vertical position are compared: "line
    /// 256 will appear as a zero in the comparison".
    pub(super) fn copper_compare(&self) -> bool {
        let copper = &self.copper;
        let mask = (copper.ir2 & 0x7FFE) | 0x8000;
        let beam = ((self.beam.v & 0x00FF) << 8) | (self.beam.h & 0x00FE);
        let blitter_ok = copper.ir2 & 0x8000 != 0 || !self.blitter_busy;
        beam & mask >= copper.ir1 & mask && blitter_ok
    }

    /// Whether the Copper would use the slot at the present beam position if
    /// it were offered. Does not look at the position's parity or at the DMA
    /// enable.
    pub(super) fn copper_wants_slot(&self) -> bool {
        match self.copper.state {
            CopperState::Compare | CopperState::Waiting => self.copper_compare(),
            _ => true,
        }
    }

    /// Lets a waiting Copper look at the beam position. Called in every
    /// colour clock in which Copper DMA is on, before the slot is given out.
    #[inline]
    pub(super) fn copper_watch_beam(&mut self) {
        if self.copper.state == CopperState::Waiting && self.copper_compare() {
            self.copper.state = CopperState::WakeUp;
        }
    }

    /// Whether the Copper may write to a register.
    ///
    /// Source: HRM chapter 2, "Control Register": "The registers that the
    /// Copper can always affect are numbered $80 through $FF inclusive ...
    /// Those it cannot affect at all are numbered $00 to $3E inclusive ...
    /// The rest of the registers, from $40 to $7E, are protected by a bit in
    /// the Copper control register", CDANG. (An earlier list in the same
    /// chapter, under "The MOVE Instruction", puts the limits at $20 and $10.
    /// The one used here is the one that Appendix B marks register by
    /// register with `*` and `~`.)
    ///
    /// ECS (Appendix C, "Interpretational Differences"): with CDANG set "the
    /// Copper can access all of the Amiga chip registers".
    ///
    /// UNDOCUMENTED: the same paragraph says that with CDANG clear the ECS
    /// Copper can reach "$DFF03E through $DFF07E, the same range as when the
    /// danger bit is set in the standard chip set". (This is what the manual
    /// prints, book page 310, checked against a page scan; it is not an OCR
    /// fault.) Taken literally the bit would protect nothing of the blitter
    /// on ECS, against the purpose the same paragraph gives it, and the
    /// range would begin at `$03E`, not at `$040` as in chapter 2. Here
    /// CDANG clear means the same in both chip sets: `$080` and above only.
    /// This departs from a literal statement of the manual and is to be
    /// settled by a test program.
    pub(super) fn copper_may_write(&self, offset: u16) -> bool {
        if offset >= 0x080 {
            true
        } else if offset >= 0x040 {
            self.copper.danger
        } else {
            self.copper.danger && self.is_ecs()
        }
    }

    /// Gives the Copper the slot at the present beam position. Returns
    /// whether it used the slot.
    ///
    /// UNDOCUMENTED, all chosen as the simplest reading of the text:
    ///
    /// - A SKIP is decided in the slot of its second word, against the beam
    ///   position of that slot.
    /// - A WAIT is compared against the beam position in the first slot the
    ///   Copper can have after its second word, and from then on in every
    ///   colour clock. The first slot the Copper can have from the colour
    ///   clock on in which the comparison is true is the "extra memory cycle
    ///   to wake up". Nothing is read from memory in that slot, and a first
    ///   comparison that fails leaves its slot to others.
    /// - A SKIP that is taken steps the program counter over the next
    ///   instruction without fetching it.
    /// - A MOVE to a register the Copper may not write is fetched like any
    ///   other, writes nothing and stops the Copper, until the next vertical
    ///   blank or a jump strobe starts it again. The manual says what the
    ///   protection is for: it "prevents a runaway Copper from accidentally
    ///   affecting system memory" (chapter 2, "Control Register"). A Copper
    ///   that went on would run through memory that is not a Copper list
    ///   and write to all the registers that are not protected.
    /// - With Copper DMA off the Copper stands still, also in the middle of
    ///   an instruction, and goes on from there when DMA comes back.
    pub(super) fn copper_step(
        &mut self,
        memory: &mut impl ChipMemory,
        bus: &mut impl RegisterBus,
    ) -> bool {
        let mask = self.pointer_mask();
        match self.copper.state {
            CopperState::FetchFirst => {
                self.copper.ir1 = memory.read_word(self.copper.pc);
                self.copper.pc = self.copper.pc.wrapping_add(2) & mask;
                self.copper.state = CopperState::FetchSecond;
                true
            }
            CopperState::FetchSecond => {
                self.copper.ir2 = memory.read_word(self.copper.pc);
                self.copper.pc = self.copper.pc.wrapping_add(2) & mask;
                self.copper.state = CopperState::FetchFirst;
                let (ir1, ir2) = (self.copper.ir1, self.copper.ir2);
                if ir1 & 1 == 0 {
                    // MOVE: IR1 bits 8 to 1 are the register address.
                    let offset = ir1 & 0x01FE;
                    if self.copper_may_write(offset) {
                        self.write_register(offset, ir2);
                        bus.write_register(offset, ir2);
                    } else {
                        self.copper.stop();
                    }
                } else if ir2 & 1 == 0 {
                    self.copper.state = CopperState::Compare;
                } else if self.copper_compare() {
                    self.copper.pc = self.copper.pc.wrapping_add(4) & mask;
                }
                true
            }
            CopperState::Compare => {
                let reached = self.copper_compare();
                self.copper.state = if reached {
                    CopperState::FetchFirst
                } else {
                    CopperState::Waiting
                };
                reached
            }
            CopperState::Waiting => false,
            CopperState::WakeUp => {
                self.copper.state = CopperState::FetchFirst;
                true
            }
        }
    }
}
