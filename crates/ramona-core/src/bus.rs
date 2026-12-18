//! The bus the processor runs on.
//!
//! The MC68000 reaches everything outside itself through bus cycles, and the
//! core models time at the level of those cycles (PRD 8.3). This module holds
//! the small interface between the processor and the rest of the machine:
//!
//! - every memory access is one call, carrying the 24-bit address and the
//!   function code of the reference;
//! - time in which the processor is busy but makes no access is reported by
//!   its own call, so that the machine can keep its chips in step;
//! - the interrupt request level is read from the bus, and the interrupt
//!   acknowledge cycle is a call of its own;
//! - the RESET instruction is reported.
//!
//! Sources: Motorola, "M68000 8-/16-/32-Bit Microprocessors User's Manual"
//! (UM below), sections 4 to 6 and 8.

/// The classification of a bus cycle on the function code outputs FC2-FC0.
///
/// UM Table 6-1, "Reference Classification". The table is damaged in the OCR
/// text: the rows for 010 (user program), 101 (supervisor data) and 110
/// (supervisor program) are readable; the row for 001 is garbled and is taken
/// to be user data, the only class left for it; the row for 111 is missing
/// and comes from UM 5.1.4, "A CPU space cycle, indicated when the function
/// codes are all high".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FunctionCode {
    /// FC = 001: a data reference in user mode.
    UserData = 0b001,
    /// FC = 010: a program reference in user mode.
    UserProgram = 0b010,
    /// FC = 101: a data reference in supervisor mode.
    SupervisorData = 0b101,
    /// FC = 110: a program reference in supervisor mode.
    SupervisorProgram = 0b110,
    /// FC = 111: CPU space. The MC68000 uses it only for the interrupt
    /// acknowledge cycle, which has its own call on [`Bus`]; no memory access
    /// is ever made with this code.
    CpuSpace = 0b111,
}

impl FunctionCode {
    /// The value on FC2-FC0.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self as u8
    }

    /// True for the two supervisor classes (FC2 set, not CPU space).
    #[must_use]
    pub const fn is_supervisor(self) -> bool {
        matches!(self, Self::SupervisorData | Self::SupervisorProgram)
    }

    /// True for the two program classes.
    #[must_use]
    pub const fn is_program(self) -> bool {
        matches!(self, Self::UserProgram | Self::SupervisorProgram)
    }
}

/// The bus cycle was ended by the bus error signal instead of an acknowledge
/// (UM 5.4.1). The processor takes the bus error exception.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusError;

/// How the machine answers an interrupt acknowledge cycle (UM 5.1.4, 6.3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptAck {
    /// VPA (or AVEC) was asserted: the processor makes up the vector number
    /// itself, $18 plus the level. This is what the Amiga does.
    Autovector,
    /// The device put this vector number on the data bus and asserted DTACK.
    /// A device whose vector register was never set up answers with 15, the
    /// uninitialized interrupt vector (UM 6.3.3).
    Vector(u8),
    /// The cycle ended with a bus error: the interrupt is spurious and the
    /// processor uses the spurious interrupt vector, 24 (UM 6.3.4).
    Spurious,
}

/// Everything the processor needs from the machine around it.
///
/// One call to a `read_*` or `write_*` method is one bus cycle. The processor
/// counts each as four clock periods, the length the manual's timing tables
/// assume (UM section 8); a bus that stretches a cycle with wait states keeps
/// track of the extra time itself.
///
/// Addresses are the 24 bits of the address bus: the processor passes
/// `address & 0x00FF_FFFF`. Word accesses are always at even addresses; the
/// processor takes the address error exception itself and makes no call for
/// an odd one (UM 6.3.10). A long word is two word accesses.
///
/// A byte access is at the address given: an even address is the upper half
/// of the data bus (UDS), an odd address the lower half (LDS).
pub trait Bus {
    /// One read cycle of a byte.
    fn read_byte(&mut self, address: u32, fc: FunctionCode) -> Result<u8, BusError>;

    /// One read cycle of a word. `address` is even.
    fn read_word(&mut self, address: u32, fc: FunctionCode) -> Result<u16, BusError>;

    /// One write cycle of a byte.
    fn write_byte(&mut self, address: u32, fc: FunctionCode, value: u8) -> Result<(), BusError>;

    /// One write cycle of a word. `address` is even.
    fn write_word(&mut self, address: u32, fc: FunctionCode, value: u16) -> Result<(), BusError>;

    /// `clocks` clock periods pass in which the processor makes no bus access:
    /// the idle time inside instructions and exception processing, and the
    /// time spent stopped or halted.
    fn idle(&mut self, clocks: u32);

    /// The interrupt request level on IPL2-IPL0, 0 (no request) to 7.
    ///
    /// The processor asks once before every instruction: pending interrupts
    /// are detected between instruction executions (UM 6.3.2).
    fn interrupt_level(&mut self) -> u8;

    /// The interrupt acknowledge cycle for `level` (1 to 7). The processor
    /// counts it as one bus cycle of four clock periods (UM Table 8-14, note).
    fn acknowledge_interrupt(&mut self, level: u8) -> InterruptAck;

    /// The RESET instruction asserts the reset line to the external devices
    /// (UM 5.5). The processor itself is not reset.
    fn reset_devices(&mut self);
}
