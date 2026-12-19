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
//! The MC68EC020 has a 32-bit data bus and finds out in each cycle how wide
//! the port is that answered. For it the interface has two more calls, with
//! default bodies, that the MC68000 never makes: see [`Bus::read_sized`] and
//! [`Bus::write_sized`].
//!
//! Sources: Motorola, "M68000 8-/16-/32-Bit Microprocessors User's Manual"
//! (UM below), sections 4 to 6 and 8; Motorola, "MC68020/MC68EC020 User's
//! Manual" (UM20 below), sections 2.2, 5.2 and 5.4.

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
    /// FC = 000: "undefined, reserved" (UM20 Table 2-1). Only the MOVES
    /// instruction of the MC68EC020 can make an access with it.
    Undefined0 = 0b000,
    /// FC = 001: a data reference in user mode.
    UserData = 0b001,
    /// FC = 010: a program reference in user mode.
    UserProgram = 0b010,
    /// FC = 011: "reserved for user definition" (UM20 Table 2-1). Only MOVES
    /// can make an access with it.
    UserDefined = 0b011,
    /// FC = 100: "undefined, reserved" (UM20 Table 2-1). Only MOVES can make
    /// an access with it.
    Undefined4 = 0b100,
    /// FC = 101: a data reference in supervisor mode.
    SupervisorData = 0b101,
    /// FC = 110: a program reference in supervisor mode.
    SupervisorProgram = 0b110,
    /// FC = 111: CPU space. The MC68000 uses it only for the interrupt
    /// acknowledge cycle, which has its own call on [`Bus`]; no memory access
    /// of an MC68000 is ever made with this code. The MC68EC020 also reaches
    /// breakpoint hardware, access level hardware and coprocessors there
    /// (UM20 5.4), through [`Bus::read_sized`] and [`Bus::write_sized`].
    CpuSpace = 0b111,
}

impl FunctionCode {
    /// The value on FC2-FC0.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self as u8
    }

    /// The class with these values on FC2-FC0 (bits 2-0; the rest is
    /// ignored).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 7 {
            0 => Self::Undefined0,
            1 => Self::UserData,
            2 => Self::UserProgram,
            3 => Self::UserDefined,
            4 => Self::Undefined4,
            5 => Self::SupervisorData,
            6 => Self::SupervisorProgram,
            _ => Self::CpuSpace,
        }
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

/// How wide the port is that answered a bus cycle of the MC68EC020: what the
/// machine says with DSACK1 and DSACK0 (UM20 5.2.1, "Dynamic Bus Sizing").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// 32 bits, on D31-D0.
    Long,
    /// 16 bits, on D31-D16.
    Word,
    /// 8 bits, on D31-D24.
    Byte,
}

impl Port {
    /// The width in bytes.
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Self::Long => 4,
            Self::Word => 2,
            Self::Byte => 1,
        }
    }

    /// How many of the `bytes` (1 to 4) bytes at `address` one cycle with
    /// this port transfers: those up to the next boundary of the port's
    /// width. The processor runs further cycles for the rest.
    #[must_use]
    pub const fn transferred(self, address: u32, bytes: u32) -> u32 {
        let room = self.bytes() - (address & (self.bytes() - 1));
        if bytes < room { bytes } else { room }
    }

    /// The bits of D31-D0 on which such a cycle transfers its bytes: what a
    /// write to a memory of this width may change.
    #[must_use]
    pub const fn lanes(self, address: u32, bytes: u32) -> u32 {
        let first = address & (self.bytes() - 1);
        let count = self.transferred(address, bytes);
        (((1u64 << (8 * count)) - 1) << (32 - 8 * (first + count))) as u32
    }
}

/// Everything the processor needs from the machine around it.
///
/// One call to a `read_*` or `write_*` method is one bus cycle. The MC68000
/// counts each as four clock periods, the length the manual's timing tables
/// assume (UM section 8); a bus that stretches a cycle with wait states keeps
/// track of the extra time itself.
///
/// Addresses are the 24 bits of the address bus: the processor passes
/// `address & 0x00FF_FFFF`. For the MC68000, word accesses are always at even
/// addresses; the processor takes the address error exception itself and makes
/// no call for an odd one (UM 6.3.10). A long word is two word accesses.
///
/// A byte access is at the address given: an even address is the upper half
/// of the data bus (UDS), an odd address the lower half (LDS).
///
/// # The MC68EC020
///
/// The MC68EC020 makes its accesses with [`read_sized`](Self::read_sized) and
/// [`write_sized`](Self::write_sized), and uses of the rest only `idle`,
/// `interrupt_level`, `acknowledge_interrupt` and `reset_devices`. It counts
/// three clock periods for each cycle, the shortest there is (UM20 5.3.1),
/// and for the interrupt acknowledge cycle; the clock periods it reports are
/// those of its own clock. As for the MC68000, a machine with wait states
/// keeps track of them itself.
///
/// The two methods have default bodies that answer as a 16-bit port, by
/// way of the four byte and word methods, and leave CPU space unanswered. So a
/// board for the MC68000 runs an MC68EC020 as it is, only as slowly as its
/// 16-bit bus. A board with 32-bit memory implements both:
///
/// ```
/// # use ramona_core::bus::*;
/// # struct Board { fast: Vec<u32> }
/// # impl Board {
/// # fn chip_register(&mut self, _: u32) -> u16 { 0 }
/// fn read_sized(&mut self, address: u32, bytes: u32, fc: FunctionCode)
///     -> Result<(Port, u32), BusError>
/// {
///     match address {
///         // Nothing answers in CPU space: no coprocessor, no breakpoint
///         // hardware.
///         _ if fc == FunctionCode::CpuSpace => Err(BusError),
///         // A 32-bit memory puts the whole aligned long word on the bus;
///         // the processor takes the bytes it wants.
///         0x20_0000..0x40_0000 => {
///             let long = self.fast[(address as usize & 0x1F_FFFF) / 4];
///             Ok((Port::Long, long))
///         }
///         // A 16-bit device answers on D31-D16. `bytes` says how much is
///         // still wanted, for devices that care.
///         _ => {
///             let word = self.chip_register(address & !1);
///             Ok((Port::Word, u32::from(word) << 16))
///         }
///     }
/// }
/// fn write_sized(&mut self, address: u32, bytes: u32, fc: FunctionCode, data: u32)
///     -> Result<Port, BusError>
/// {
///     let lanes = Port::Long.lanes(address, bytes);
///     let long = &mut self.fast[(address as usize & 0x1F_FFFF) / 4];
///     *long = *long & !lanes | data & lanes;
///     Ok(Port::Long)
/// }
/// # }
/// ```
///
/// The wait states of each region belong there as well: the board knows the
/// region, and adds to its own clock what a cycle takes beyond the three
/// clock periods.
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

    /// One read cycle of the MC68EC020 (UM20 5.2). The processor wants the
    /// `bytes` (1 to 4) bytes at `address`, which can be odd, and puts
    /// `bytes` on SIZ1 and SIZ0. The machine answers with the width of its
    /// port and with what that port puts on the data lines, D31 being the
    /// most significant bit of the value: a 32-bit port the long word at
    /// `address & !3`, a 16-bit port the word at `address & !1` in the upper
    /// half, an 8-bit port the byte at `address` in the top byte. The
    /// processor takes the bytes it wants out of it and runs further cycles
    /// for those the port could not give ([`Port::transferred`]). It ignores
    /// the other lines.
    ///
    /// The instruction stream is always read as long words from addresses
    /// divisible by four (UM20 5.2.3).
    ///
    /// Address bits 31-24 do not leave the MC68EC020: they are zero here.
    fn read_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
    ) -> Result<(Port, u32), BusError> {
        if fc == FunctionCode::CpuSpace {
            return Err(BusError);
        }
        let word = if address & 1 != 0 {
            u32::from(self.read_byte(address, fc)?)
        } else if bytes == 1 {
            u32::from(self.read_byte(address, fc)?) << 8
        } else {
            u32::from(self.read_word(address, fc)?)
        };
        Ok((Port::Word, word << 16))
    }

    /// One write cycle of the MC68EC020: the first of the `bytes` (1 to 4)
    /// bytes at `address` that the machine's port can take. The machine
    /// answers with the width of the port.
    ///
    /// As the processor does not know that width yet, `data` has the bytes
    /// on the lines of all three widths at once, the way UM20 Table 5-5
    /// gives it: a machine takes those that [`Port::lanes`] gives for its
    /// own. Lines on which no port would look for a byte are zero here.
    fn write_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
        data: u32,
    ) -> Result<Port, BusError> {
        if fc == FunctionCode::CpuSpace {
            return Err(BusError);
        }
        if address & 1 != 0 {
            self.write_byte(address, fc, (data >> 16) as u8)?;
        } else if bytes == 1 {
            self.write_byte(address, fc, (data >> 24) as u8)?;
        } else {
            self.write_word(address, fc, (data >> 16) as u16)?;
        }
        Ok(Port::Word)
    }
}
