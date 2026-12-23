//! Interrupt controller: INTENA, INTREQ and the processor interrupt level.
//!
//! Source: Amiga Hardware Reference Manual, 3rd edition (AHRM), chapter 7
//! "System Control Hardware", section "Interrupts", and the INTENA/INTREQ
//! entries of appendix A.
//!
//! # Registers
//!
//! Both registers are written with the set/clear convention (AHRM chapter 7,
//! "Setting and Clearing Bits"): bits 14-0 of the written word select bits,
//! bit 15 says whether the selected bits are set (1) or cleared (0), and
//! unselected bits keep their value.
//!
//! | Bit | Name   | Level | Source                                   |
//! |-----|--------|-------|------------------------------------------|
//! | 14  | INTEN  |       | master enable (INTENA only, no request)  |
//! | 13  | EXTER  | 6     | external interrupt, line INT6*           |
//! | 12  | DSKSYN | 5     | disk sync word matched                   |
//! | 11  | RBF    | 5     | serial receive buffer full               |
//! | 10  | AUD3   | 4     | audio channel 3                          |
//! | 9   | AUD2   | 4     | audio channel 2                          |
//! | 8   | AUD1   | 4     | audio channel 1                          |
//! | 7   | AUD0   | 4     | audio channel 0                          |
//! | 6   | BLIT   | 3     | blitter finished                         |
//! | 5   | VERTB  | 3     | start of vertical blank                  |
//! | 4   | COPER  | 3     | Copper                                   |
//! | 3   | PORTS  | 2     | I/O ports and timers, line INT2*         |
//! | 2   | SOFT   | 1     | software-initiated interrupt             |
//! | 1   | DSKBLK | 1     | disk block finished                      |
//! | 0   | TBE    | 1     | serial transmit buffer empty             |
//!
//! The table is the one in appendix A under INTENA. The same levels appear in
//! the prose of chapter 7 for every source except VERTB and SOFT, for which
//! the appendix table is the only legible source: Figure 7-4 ("Interrupt
//! Priorities") is damaged in the OCR text this was written from.
//!
//! Bit 15 reads as 0 in INTENAR and INTREQR ("bit 15 has no meaning in the
//! read-only addresses"). Bit 14 of INTREQ does not exist ("enable only, no
//! request") and reads as 0.
//!
//! # The two external lines
//!
//! INT2* and INT6* are level inputs, driven by the two CIAs and by the
//! expansion connector. The manual says: "Bit 13, EXTER, becomes a 1 when the
//! system line called INT6* becomes a logic 0" and the same for bit 3, PORTS,
//! and INT2*. It does not say what happens when the processor clears the
//! request bit while the line is still low. This model treats the inputs as
//! levels: see [`Interrupts::set_ports_line`].
//!
//! # Reset state
//!
//! INTENA and INTREQ are zero: everything disabled, nothing pending. The two
//! external lines are inputs and keep the level the machine last set.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// Bit 15 of a written INTENA or INTREQ word: set (1) or clear (0) the
/// selected bits.
pub const INTF_SETCLR: u16 = 0x8000;
/// Bit 14 of INTENA: the master interrupt enable.
pub const INTF_INTEN: u16 = 0x4000;

/// Mask of the fourteen request bits of INTREQ.
const REQUEST_BITS: u16 = 0x3FFF;
/// Mask of the bits of INTENA: fourteen enables and the master enable.
const ENABLE_BITS: u16 = 0x7FFF;

/// One of the fourteen interrupt sources of INTREQ and INTENA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IrqSource {
    /// Bit 0: serial port transmit buffer empty. Level 1.
    Tbe,
    /// Bit 1: disk block finished. Level 1.
    DskBlk,
    /// Bit 2: software-initiated interrupt. Level 1.
    Soft,
    /// Bit 3: I/O ports and timers (CIA-A and line INT2*). Level 2.
    Ports,
    /// Bit 4: Copper. Level 3.
    Coper,
    /// Bit 5: start of vertical blank. Level 3.
    VertB,
    /// Bit 6: blitter finished. Level 3.
    Blit,
    /// Bit 7: audio channel 0. Level 4.
    Aud0,
    /// Bit 8: audio channel 1. Level 4.
    Aud1,
    /// Bit 9: audio channel 2. Level 4.
    Aud2,
    /// Bit 10: audio channel 3. Level 4.
    Aud3,
    /// Bit 11: serial port receive buffer full. Level 5.
    Rbf,
    /// Bit 12: disk sync register matches disk data. Level 5.
    DskSyn,
    /// Bit 13: external interrupt (CIA-B and line INT6*). Level 6.
    Exter,
}

impl IrqSource {
    /// All fourteen sources, in order of their bit number.
    pub const ALL: [IrqSource; 14] = [
        IrqSource::Tbe,
        IrqSource::DskBlk,
        IrqSource::Soft,
        IrqSource::Ports,
        IrqSource::Coper,
        IrqSource::VertB,
        IrqSource::Blit,
        IrqSource::Aud0,
        IrqSource::Aud1,
        IrqSource::Aud2,
        IrqSource::Aud3,
        IrqSource::Rbf,
        IrqSource::DskSyn,
        IrqSource::Exter,
    ];

    /// The bit number of this source in INTREQ and INTENA.
    pub const fn bit(self) -> u8 {
        match self {
            IrqSource::Tbe => 0,
            IrqSource::DskBlk => 1,
            IrqSource::Soft => 2,
            IrqSource::Ports => 3,
            IrqSource::Coper => 4,
            IrqSource::VertB => 5,
            IrqSource::Blit => 6,
            IrqSource::Aud0 => 7,
            IrqSource::Aud1 => 8,
            IrqSource::Aud2 => 9,
            IrqSource::Aud3 => 10,
            IrqSource::Rbf => 11,
            IrqSource::DskSyn => 12,
            IrqSource::Exter => 13,
        }
    }

    /// The mask of this source in INTREQ and INTENA.
    pub const fn mask(self) -> u16 {
        1 << self.bit()
    }

    /// The processor interrupt level (1 to 6) this source requests.
    ///
    /// Source: AHRM appendix A, table under INTENA, column "LEVEL".
    pub const fn level(self) -> u8 {
        match self {
            IrqSource::Tbe | IrqSource::DskBlk | IrqSource::Soft => 1,
            IrqSource::Ports => 2,
            IrqSource::Coper | IrqSource::VertB | IrqSource::Blit => 3,
            IrqSource::Aud0 | IrqSource::Aud1 | IrqSource::Aud2 | IrqSource::Aud3 => 4,
            IrqSource::Rbf | IrqSource::DskSyn => 5,
            IrqSource::Exter => 6,
        }
    }

    /// The source of audio channel `channel` (0 to 3).
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub const fn audio(channel: usize) -> IrqSource {
        match channel {
            0 => IrqSource::Aud0,
            1 => IrqSource::Aud1,
            2 => IrqSource::Aud2,
            3 => IrqSource::Aud3,
            _ => panic!("audio channel out of range"),
        }
    }
}

/// The interrupt controller. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Interrupts {
    /// INTENA, bits 14-0.
    intena: u16,
    /// INTREQ, bits 13-0.
    intreq: u16,
    /// Whether the line INT2* is asserted (electrically low).
    ports_line: bool,
    /// Whether the line INT6* is asserted (electrically low).
    exter_line: bool,
}

impl Default for Interrupts {
    fn default() -> Self {
        Self::new()
    }
}

impl Interrupts {
    /// The power-on state: INTENA and INTREQ zero, both lines released.
    pub const fn new() -> Self {
        Self {
            intena: 0,
            intreq: 0,
            ports_line: false,
            exter_line: false,
        }
    }

    /// Resets the registers. The two external lines are inputs and keep their
    /// level, so a line that is still asserted sets its request bit again.
    ///
    // UNDOCUMENTED: the manual gives no reset values for INTENA and INTREQ.
    // Zero is chosen: nothing enabled, nothing pending.
    pub fn reset(&mut self) {
        self.intena = 0;
        self.intreq = 0;
        self.apply_lines();
    }

    /// Writes INTENA with the set/clear convention.
    pub fn write_intena(&mut self, value: u16) {
        let selected = value & ENABLE_BITS;
        if value & INTF_SETCLR != 0 {
            self.intena |= selected;
        } else {
            self.intena &= !selected;
        }
    }

    /// Writes INTREQ with the set/clear convention.
    ///
    /// Setting a bit forces that interrupt ("used by the processor to force a
    /// certain kind of interrupt to be processed"); clearing a bit
    /// acknowledges it. The request bits "are not automatically reset when
    /// the interrupt is serviced" (appendix A, INTREQ).
    ///
    /// PORTS and EXTER are set again at once while their line is asserted:
    /// see [`set_ports_line`](Self::set_ports_line).
    pub fn write_intreq(&mut self, value: u16) {
        let selected = value & REQUEST_BITS;
        if value & INTF_SETCLR != 0 {
            self.intreq |= selected;
        } else {
            self.intreq &= !selected;
        }
        self.apply_lines();
    }

    /// The value read at INTENAR: bits 14-0 of INTENA, bit 15 zero.
    pub const fn intena(&self) -> u16 {
        self.intena
    }

    /// The value read at INTREQR: bits 13-0 of INTREQ, bits 15 and 14 zero.
    pub const fn intreq(&self) -> u16 {
        self.intreq
    }

    /// Sets the request bit of `source`, as the hardware source does when its
    /// event happens. The bit stays set until the processor clears it by
    /// writing INTREQ.
    pub fn request(&mut self, source: IrqSource) {
        self.intreq |= source.mask();
    }

    /// Whether the request bit of `source` is set, enabled or not.
    pub const fn is_pending(&self, source: IrqSource) -> bool {
        self.intreq & source.mask() != 0
    }

    /// Sets the level of the line INT2* (CIA-A and the expansion connector).
    /// `asserted` means electrically low, that is, an interrupt is requested.
    ///
    /// The manual: "Bit 3, PORTS, becomes a 1 when the system line called
    /// INT2* becomes a logic 0."
    ///
    // UNDOCUMENTED: the manual does not say whether the request bit follows
    // the level of the line or only its falling edge. This model treats the
    // line as a level: while it is asserted the request bit is 1, and a
    // write that clears the bit has no lasting effect until the line is
    // released. Releasing the line does not clear the bit: the processor
    // must clear it, as for every other source. The choice matters when a
    // handler clears INTREQ before it has silenced the CIA: with a level
    // input the interrupt is taken again, with an edge input it would be
    // lost.
    pub fn set_ports_line(&mut self, asserted: bool) {
        self.ports_line = asserted;
        self.apply_lines();
    }

    /// Sets the level of the line INT6* (CIA-B and the expansion connector).
    /// `asserted` means electrically low, that is, an interrupt is requested.
    ///
    /// The manual: "Bit 13, EXTER, becomes a 1 when the system line called
    /// INT6* becomes a logic 0." The line is treated as a level, exactly as
    /// described for [`set_ports_line`](Self::set_ports_line).
    pub fn set_exter_line(&mut self, asserted: bool) {
        self.exter_line = asserted;
        self.apply_lines();
    }

    /// For a saved state: sets both lines at once, so that neither of the
    /// levels that were there before can request an interrupt.
    pub(super) fn restore_lines(&mut self, ports: bool, exter: bool) {
        self.ports_line = ports;
        self.exter_line = exter;
        self.apply_lines();
    }

    /// Whether the line INT2* is asserted.
    pub const fn ports_line(&self) -> bool {
        self.ports_line
    }

    /// Whether the line INT6* is asserted.
    pub const fn exter_line(&self) -> bool {
        self.exter_line
    }

    /// The interrupt level presented to the processor: the highest level
    /// among the sources that are both requested and enabled, or 0 if there
    /// is none or the master enable INTEN is clear.
    ///
    /// Level 7 is "not generated anywhere in the current system" (AHRM
    /// chapter 7, "Nonmaskable Interrupt"), so the result is 0 to 6.
    ///
    // UNDOCUMENTED: the manual gives no delay between a request bit changing
    // and the level seen by the processor. This is the instantaneous value.
    pub fn ipl(&self) -> u8 {
        if self.intena & INTF_INTEN == 0 {
            return 0;
        }
        let active = self.intena & self.intreq & REQUEST_BITS;
        IrqSource::ALL
            .iter()
            .filter(|source| active & source.mask() != 0)
            .map(|source| source.level())
            .max()
            .unwrap_or(0)
    }

    /// Keeps PORTS and EXTER set while their lines are asserted.
    fn apply_lines(&mut self) {
        if self.ports_line {
            self.intreq |= IrqSource::Ports.mask();
        }
        if self.exter_line {
            self.intreq |= IrqSource::Exter.mask();
        }
    }
}

// ----- A saved state -----

impl Interrupts {
    /// Writes the interrupt registers and the two lines into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            intena,
            intreq,
            ports_line,
            exter_line,
        } = self;
        w.u16(*intena);
        w.u16(*intreq);
        w.bool(*ports_line);
        w.bool(*exter_line);
    }

    /// Reads the interrupt registers and the two lines from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            intena,
            intreq,
            ports_line,
            exter_line,
        } = self;
        *intena = r.u16()?;
        ensure(
            *intena & !ENABLE_BITS == 0,
            "INTENA has bits it does not have",
        )?;
        *intreq = r.u16()?;
        ensure(
            *intreq & !REQUEST_BITS == 0,
            "INTREQ has bits it does not have",
        )?;
        *ports_line = r.bool()?;
        *exter_line = r.bool()?;
        Ok(())
    }
}
