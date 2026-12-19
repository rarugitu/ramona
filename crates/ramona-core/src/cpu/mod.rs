//! The Motorola MC68000, and the MC68EC020 beside it.
//!
//! Which of the two a [`Cpu`] is, its [`Model`] says. They share the
//! registers, the helpers for arithmetic and condition codes and the decoder
//! of the instructions they have in common; how they fetch, address, time and
//! take exceptions is different in each, so each has its own execution unit.
//! Everything below is about the MC68000. The MC68EC020 is in the module
//! `ec020`, with its own documentation.
//!
//! Sources, and the short names used for them in comments:
//!
//! - **PRM**: Motorola, "M68000 Family Programmer's Reference Manual": the
//!   instruction set, the addressing modes, the condition codes, the
//!   instruction formats.
//! - **UM**: Motorola, "M68000 8-/16-/32-Bit Microprocessors User's Manual":
//!   exception processing (section 6), bus operation (section 5), instruction
//!   execution times (section 8).
//! - **DS**: Motorola, MC68000 data sheet, 1983: the instruction prefetch
//!   (7.1.2) and the same execution times (7.2).
//!
//! The execution times were read from page images of both manuals; `timing`
//! gives table and page for each and says where the two disagree. The rest
//! was read from OCR texts with errors; comments say where a passage could
//! not be read and what was done about it.
//!
//! # Layout
//!
//! - `decode`: from an operation word to an [`Instr`], after the operation
//!   code map of the PRM.
//! - `ea`: effective addresses and operand access.
//! - `execute`: what each instruction does.
//! - `exception`: exception processing.
//! - `timing`: the idle clock periods of each instruction, from the tables.
//! - `ec020`: the MC68EC020.
//!
//! # Why the model is a value and the execution units are separate
//!
//! The processor model is looked at once per step. A type parameter would
//! save that one comparison, but would make every machine, debugger and saved
//! state generic over the processor; and one execution unit with the model
//! asked in every bus access and every addressing mode would slow the MC68000
//! down and would mix the timing of the two. The check in [`Cpu::step`] costs
//! less than can be measured: in `tests/machine_speed.rs`, twelve runs each in
//! turn, the A500 made 431 fields per second (median) before there was a second
//! model and 429 after, while the runs of either differed by up to 30.
//!
//! # Bus cycles and time
//!
//! Every memory access is one call on the [`Bus`] and counts as four clock
//! periods. Time in which the processor makes no access is reported with
//! [`Bus::idle`]. [`Cpu::step`] returns the sum, which for every instruction
//! is the figure of the manual's tables.
//!
//! # Instruction prefetch
//!
//! DS 7.1.2 describes a two-word prefetch: "When execution of an instruction
//! begins, the operation word and the word following have already been
//! fetched", "as each additional word of the instruction is used internally,
//! a fetch is made to the instruction stream to replace it", and "The last
//! fetch for an instruction from the instruction stream is made when the
//! operation word is discarded and decoding is started on the next
//! instruction". The processor state therefore holds two prefetched words,
//! and the number of program reads of each instruction comes out as the
//! tables have it.
//!
//! # Order of bus cycles
//!
//! The manuals fix the number of bus cycles of an instruction, not their
//! order. These orders are reasoned choices, used throughout:
//!
//! - A long word is accessed high word first (the lower address), then low
//!   word, in every addressing mode.
//! - The source operand is read before the destination address is formed.
//! - The last fetch of an instruction comes after all its operand accesses
//!   (from the sentence of DS 7.1.2 quoted above).
//! - The stack frame of an exception is written from its highest address
//!   down, in the order of the operation given on the PRM page of TRAP:
//!   program counter, then status register.

mod decode;
mod ea;
mod ec020;
mod exception;
mod execute;
pub mod timing;

pub use decode::{
    AddressOp, BinaryOp, BitNumber, BitOp, Exchange, ImmOp, Instr, Logic, Mode, ShiftCount,
    ShiftKind, Size, UnaryOp, decode,
};

use crate::bus::{Bus, BusError, FunctionCode};
use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// Status register bits (PRM 1.3.2, Figure 1-8). The MC68000 has one trace
/// bit and no M bit.
pub mod sr {
    /// Carry.
    pub const C: u16 = 0x0001;
    /// Overflow.
    pub const V: u16 = 0x0002;
    /// Zero.
    pub const Z: u16 = 0x0004;
    /// Negative.
    pub const N: u16 = 0x0008;
    /// Extend.
    pub const X: u16 = 0x0010;
    /// The condition code register: the user byte.
    pub const CCR: u16 = 0x001F;
    /// The interrupt priority mask, I2-I0.
    pub const INTERRUPT_MASK: u16 = 0x0700;
    /// Supervisor state.
    pub const S: u16 = 0x2000;
    /// Trace enable. On the MC68EC020 this is T1.
    pub const T: u16 = 0x8000;
    /// MC68EC020 only: T0, trace on change of flow.
    pub const T0: u16 = 0x4000;
    /// MC68EC020 only: the master bit, which chooses between the master and
    /// the interrupt stack in supervisor state.
    pub const M: u16 = 0x1000;
    /// The bits the MC68000 implements. The others read as zero (PRM "MOVE
    /// from SR": "Unimplemented bits are read as zeros").
    pub const IMPLEMENTED: u16 = T | S | INTERRUPT_MASK | CCR;
    /// The bits the MC68EC020 implements (PRM Figure 1-8).
    pub const IMPLEMENTED_EC020: u16 = IMPLEMENTED | T0 | M;
}

/// Which processor a [`Cpu`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    /// The MC68000 of the Amiga 500.
    #[default]
    Mc68000,
    /// The MC68EC020 of the Amiga 1200: an MC68020 with 24 address lines.
    Mc68ec020,
}

/// The processing state (UM section 6, introduction).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Executing instructions.
    Running,
    /// After STOP: no instruction is fetched until an interrupt, a trace
    /// exception or a reset.
    Stopped,
    /// After a double bus fault, and before the first reset: "Only an
    /// external reset can restart a halted processor".
    Halted,
}

/// Clock periods that pass in one [`Cpu::step`] of a stopped or halted
/// processor. The manuals give no unit for this; two is the grain of all
/// their timing figures.
pub const WAITING_STEP_CLOCKS: u32 = 2;

/// Why the current bus cycle could not be completed: the cause of a group 0
/// exception, with what its stack frame records (UM 6.3.9.1).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fault {
    /// False for a bus error, true for an address error.
    address_error: bool,
    /// The address of the aborted access, as the processor formed it.
    address: u32,
    /// The access was a write.
    write: bool,
    /// The function code of the access.
    fc: FunctionCode,
    /// The program counter value to stack.
    pc: u32,
    /// The processor was not processing an instruction, but a group 0 or
    /// group 1 exception.
    not_instruction: bool,
}

pub(crate) type Step<T = ()> = Result<T, Fault>;

/// The processor: everything that makes up its state, as plain data.
///
/// A clone is a complete copy; there is no state anywhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// D0-D7.
    d: [u32; 8],
    /// A0-A7. A7 is the active stack pointer: the supervisor stack pointer
    /// while the S bit is set, the user stack pointer otherwise.
    a: [u32; 8],
    /// The stack pointer that is not active.
    inactive_sp: u32,
    /// At an instruction boundary: the address of the next instruction.
    /// Inside an instruction: the address of the next word of the
    /// instruction stream not yet used.
    pc: u32,
    /// The status register.
    sr: u16,
    /// First prefetched word. At an instruction boundary it is the operation
    /// word at `pc`; while that instruction runs it stays, as the processor's
    /// "internal copy of the first word of the instruction".
    ir: u16,
    /// Second prefetched word. At an instruction boundary it is the word at
    /// `pc + 2`; inside an instruction, the word at `pc`.
    irc: u16,
    state: State,
    /// The interrupt request level seen before the last instruction, to tell
    /// when the level changes to 7 (UM 6.3.2).
    last_interrupt_level: u8,
    /// Clock periods used so far in the current step.
    clocks: u32,
    /// Exception sequences begun since the processor was created, and the
    /// vector number of the last one. For debuggers; the processor does
    /// not use them.
    exceptions: u32,
    last_vector: u8,
    model: Model,
    /// What only the MC68EC020 has. In an MC68000 it stays as it was made.
    ec: ec020::Unit,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// An MC68000 that has not been reset yet: halted, with all registers
    /// zero. Call [`Cpu::reset`] to start it.
    #[must_use]
    pub const fn new() -> Self {
        Self::with_model(Model::Mc68000)
    }

    /// A processor of this model, otherwise as [`Cpu::new`] makes it.
    #[must_use]
    pub const fn with_model(model: Model) -> Self {
        Self {
            d: [0; 8],
            a: [0; 8],
            inactive_sp: 0,
            pc: 0,
            sr: sr::S | sr::INTERRUPT_MASK,
            ir: 0,
            irc: 0,
            state: State::Halted,
            last_interrupt_level: 0,
            clocks: 0,
            exceptions: 0,
            last_vector: 0,
            model,
            ec: ec020::Unit::new(),
        }
    }

    /// Which processor this is.
    #[must_use]
    pub const fn model(&self) -> Model {
        self.model
    }

    // ----- registers ---------------------------------------------------

    /// Data register `n` (0 to 7).
    #[must_use]
    pub const fn d(&self, n: usize) -> u32 {
        self.d[n & 7]
    }

    /// Sets data register `n`.
    pub const fn set_d(&mut self, n: usize, value: u32) {
        self.d[n & 7] = value;
    }

    /// Address register `n` (0 to 7). A7 is the active stack pointer.
    #[must_use]
    pub const fn a(&self, n: usize) -> u32 {
        self.a[n & 7]
    }

    /// Sets address register `n`.
    pub const fn set_a(&mut self, n: usize, value: u32) {
        self.a[n & 7] = value;
    }

    /// The user stack pointer.
    #[must_use]
    pub const fn usp(&self) -> u32 {
        if self.is_supervisor() {
            self.inactive_sp
        } else {
            self.a[7]
        }
    }

    /// Sets the user stack pointer.
    pub const fn set_usp(&mut self, value: u32) {
        if self.is_supervisor() {
            self.inactive_sp = value;
        } else {
            self.a[7] = value;
        }
    }

    /// The supervisor stack pointer. The MC68EC020 has two: this is the one
    /// that the M bit selects.
    #[must_use]
    pub const fn ssp(&self) -> u32 {
        if self.is_supervisor() {
            self.a[7]
        } else {
            self.inactive_sp
        }
    }

    /// Sets the supervisor stack pointer.
    pub const fn set_ssp(&mut self, value: u32) {
        if self.is_supervisor() {
            self.a[7] = value;
        } else {
            self.inactive_sp = value;
        }
    }

    /// The program counter: between steps, the address of the next
    /// instruction.
    #[must_use]
    pub const fn pc(&self) -> u32 {
        self.pc
    }

    /// The status register.
    #[must_use]
    pub const fn sr(&self) -> u16 {
        self.sr
    }

    /// Sets the status register. Bits the processor does not implement are
    /// dropped. A change of the S bit, or of the M bit of the MC68EC020,
    /// changes which stack pointer A7 is.
    pub const fn set_sr(&mut self, value: u16) {
        let value = match self.model {
            Model::Mc68000 => value & sr::IMPLEMENTED,
            Model::Mc68ec020 => {
                if (value ^ self.sr) & sr::M != 0 {
                    self.switch_supervisor_stack();
                }
                value & sr::IMPLEMENTED_EC020
            }
        };
        if (value ^ self.sr) & sr::S != 0 {
            core::mem::swap(&mut self.inactive_sp, &mut self.a[7]);
        }
        self.sr = value;
    }

    /// The condition code register, the low byte of the status register.
    #[must_use]
    pub const fn ccr(&self) -> u8 {
        (self.sr & sr::CCR) as u8
    }

    /// Sets the condition codes; the system byte is left alone.
    pub const fn set_ccr(&mut self, value: u8) {
        self.sr = (self.sr & !sr::CCR) | (value as u16 & sr::CCR);
    }

    /// True while the S bit is set.
    #[must_use]
    pub const fn is_supervisor(&self) -> bool {
        self.sr & sr::S != 0
    }

    /// The interrupt priority mask, 0 to 7.
    #[must_use]
    pub const fn interrupt_mask(&self) -> u8 {
        ((self.sr & sr::INTERRUPT_MASK) >> 8) as u8
    }

    /// The processing state.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }

    /// How many exception sequences have got as far as reading their
    /// vector since the processor was created (it wraps after 2^32), the
    /// reset sequence not counted. With
    /// [`last_exception_vector`](Self::last_exception_vector) a debugger
    /// can tell after every step whether the step took an exception, and
    /// which.
    #[must_use]
    pub const fn exception_count(&self) -> u32 {
        self.exceptions
    }

    /// The vector number of the last exception counted by
    /// [`exception_count`](Self::exception_count): 2 to 255 (UM Table
    /// 6-2).
    #[must_use]
    pub const fn last_exception_vector(&self) -> u8 {
        self.last_vector
    }

    /// The two prefetched words: between steps, the words at `pc` and
    /// `pc + 2`.
    #[must_use]
    pub const fn prefetch(&self) -> [u16; 2] {
        [self.ir, self.irc]
    }

    // ----- running -----------------------------------------------------

    /// Runs the processor up to the next instruction boundary and returns
    /// the clock periods that took.
    ///
    /// One step is one of: an interrupt exception; one instruction, with any
    /// exception it causes and the trace exception after it; a bus error or
    /// address error exception in place of the rest of an instruction; or,
    /// for a stopped or halted processor, [`WAITING_STEP_CLOCKS`] of waiting.
    /// The result is never zero.
    pub fn step<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        if matches!(self.model, Model::Mc68ec020) {
            return self.step_ec020(bus);
        }
        self.clocks = 0;
        if self.state == State::Halted {
            self.idle(bus, WAITING_STEP_CLOCKS);
            return self.clocks;
        }

        // UM 6.3.2: "Pending interrupts are detected between instruction
        // executions." An interrupt is taken when its level is above the
        // mask, and "each time the interrupt request level changes from some
        // lower level to level 7".
        let level = bus.interrupt_level() & 7;
        let rises_to_7 = level == 7 && self.last_interrupt_level != 7;
        self.last_interrupt_level = level;
        if level > self.interrupt_mask() || rises_to_7 {
            if let Err(fault) = self.interrupt(bus, level) {
                self.group_0(bus, fault);
            }
            return self.clocks;
        }

        if self.state == State::Stopped {
            self.idle(bus, WAITING_STEP_CLOCKS);
            return self.clocks;
        }

        // UM 6.3.8: "If the T bit is set (on) at the beginning of the
        // execution of an instruction, a trace exception is generated after
        // the instruction is completed."
        let mut trace = self.sr & sr::T != 0;
        let instr = decode(self.ir);
        let result = match instr {
            // UM 6.3.8: "If the instruction is not executed because ... the
            // instruction is illegal or privileged, the trace exception does
            // not occur."
            Instr::Illegal | Instr::LineA | Instr::LineF => {
                trace = false;
                let vector = match instr {
                    Instr::LineA => exception::vector::LINE_1010,
                    Instr::LineF => exception::vector::LINE_1111,
                    _ => exception::vector::ILLEGAL_INSTRUCTION,
                };
                self.group_1(bus, vector)
            }
            _ if instr.is_privileged() && !self.is_supervisor() => {
                trace = false;
                self.group_1(bus, exception::vector::PRIVILEGE_VIOLATION)
            }
            _ => self.execute(bus, instr),
        };
        let result = match result {
            // "During the execution of the instruction, if an exception is
            // forced by that instruction, the exception processing for the
            // instruction exception occurs before that of the trace
            // exception."
            Ok(()) if trace => self.group_1(bus, exception::vector::TRACE),
            other => other,
        };
        if let Err(fault) = result {
            // "The trace exception also does not occur if the instruction is
            // aborted by a reset, bus error, or address error exception."
            self.group_0(bus, fault);
        }
        self.clocks
    }

    // ----- time and bus cycles -----------------------------------------

    /// Lets `clocks` clock periods pass without a bus cycle.
    fn idle<B: Bus + ?Sized>(&mut self, bus: &mut B, clocks: u32) {
        if clocks != 0 {
            self.clocks += clocks;
            bus.idle(clocks);
        }
    }

    /// The function code of a data reference in the current privilege mode.
    const fn data_space(&self) -> FunctionCode {
        if self.is_supervisor() {
            FunctionCode::SupervisorData
        } else {
            FunctionCode::UserData
        }
    }

    /// The function code of a program reference in the current privilege
    /// mode.
    const fn program_space(&self) -> FunctionCode {
        if self.is_supervisor() {
            FunctionCode::SupervisorProgram
        } else {
            FunctionCode::UserProgram
        }
    }

    const fn fault(
        &self,
        address_error: bool,
        address: u32,
        write: bool,
        fc: FunctionCode,
    ) -> Fault {
        Fault {
            address_error,
            address,
            write,
            fc,
            pc: self.pc,
            not_instruction: false,
        }
    }

    fn read_8<B: Bus + ?Sized>(&mut self, bus: &mut B, address: u32, fc: FunctionCode) -> Step<u8> {
        self.clocks += 4;
        bus.read_byte(address & ADDRESS_BUS, fc)
            .map_err(|BusError| self.fault(false, address, false, fc))
    }

    fn read_16<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        fc: FunctionCode,
    ) -> Step<u16> {
        // UM 6.3.10: "An address error exception occurs when the processor
        // attempts to access a word or long-word operand or an instruction
        // at an odd address." No bus cycle is run for it.
        if address & 1 != 0 {
            return Err(self.fault(true, address, false, fc));
        }
        self.clocks += 4;
        bus.read_word(address & ADDRESS_BUS, fc)
            .map_err(|BusError| self.fault(false, address, false, fc))
    }

    /// A long word: two word reads, high word first (reasoned choice).
    fn read_32<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        fc: FunctionCode,
    ) -> Step<u32> {
        let high = self.read_16(bus, address, fc)?;
        let low = self.read_16(bus, address.wrapping_add(2), fc)?;
        Ok(u32::from(high) << 16 | u32::from(low))
    }

    fn write_8<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        fc: FunctionCode,
        value: u8,
    ) -> Step {
        self.clocks += 4;
        bus.write_byte(address & ADDRESS_BUS, fc, value)
            .map_err(|BusError| self.fault(false, address, true, fc))
    }

    fn write_16<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        fc: FunctionCode,
        value: u16,
    ) -> Step {
        if address & 1 != 0 {
            return Err(self.fault(true, address, true, fc));
        }
        self.clocks += 4;
        bus.write_word(address & ADDRESS_BUS, fc, value)
            .map_err(|BusError| self.fault(false, address, true, fc))
    }

    /// A long word: two word writes, high word first (reasoned choice).
    fn write_32<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        fc: FunctionCode,
        value: u32,
    ) -> Step {
        self.write_16(bus, address, fc, (value >> 16) as u16)?;
        self.write_16(bus, address.wrapping_add(2), fc, value as u16)
    }

    // ----- the instruction stream ---------------------------------------

    /// Reads one word of the instruction stream.
    fn fetch<B: Bus + ?Sized>(&mut self, bus: &mut B, address: u32) -> Step<u16> {
        let fc = self.program_space();
        self.read_16(bus, address, fc)
    }

    /// Uses the next word of the instruction: an extension word.
    ///
    /// DS 7.1.2: "as each additional word of the instruction is used
    /// internally, a fetch is made to the instruction stream to replace it."
    fn extension<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u16> {
        let word = self.irc;
        self.irc = self.fetch(bus, self.pc.wrapping_add(2))?;
        self.pc = self.pc.wrapping_add(2);
        Ok(word)
    }

    /// Uses the next word of the instruction without fetching a word to
    /// replace it: for the instructions whose tables show that no such fetch
    /// is made (JMP, JSR, a taken branch with a word displacement, STOP).
    const fn extension_without_fetch(&mut self) -> u16 {
        self.pc = self.pc.wrapping_add(2);
        self.irc
    }

    /// The last fetch of an instruction: the next operation word moves up
    /// and the word after it is fetched.
    ///
    /// DS 7.1.2: "The last fetch for an instruction from the instruction
    /// stream is made when the operation word is discarded and decoding is
    /// started on the next instruction."
    fn finish<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        let word = self.fetch(bus, self.pc.wrapping_add(2))?;
        self.ir = self.irc;
        self.irc = word;
        Ok(())
    }

    /// Fetches the word at `pc` again and then finishes the instruction: both
    /// prefetched words are fetched anew.
    ///
    /// UM 6.1.3: the instructions that change the status register "perform
    /// the appropriate update to the status register, and then fetch the
    /// next instruction at the next sequential program counter address in
    /// the privilege mode determined by the new S bit". The tables confirm
    /// two reads for it (MOVE to SR 12(2/0)), and show the same for MOVE to
    /// CCR and the immediate instructions to CCR.
    fn finish_with_new_status<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        self.irc = self.fetch(bus, self.pc)?;
        self.finish(bus)
    }

    /// Continues execution at `target`: fetches the two words there.
    ///
    /// The program counter changes only when both fetches have succeeded, so
    /// that a fault in them stacks the old value. UM 6.3.9.1: "If the bus
    /// error occurred during the fetch of the next instruction, the saved
    /// program counter has a value in the vicinity of the current
    /// instruction, even if the current instruction is a branch, a jump, or
    /// a return instruction."
    fn jump<B: Bus + ?Sized>(&mut self, bus: &mut B, target: u32) -> Step {
        let first = self.fetch(bus, target)?;
        let second = self.fetch(bus, target.wrapping_add(2))?;
        self.pc = target;
        self.ir = first;
        self.irc = second;
        Ok(())
    }

    /// A read the tables count but whose purpose and address the manuals do
    /// not give. The address is a reasoned choice at each call. Because of
    /// that, the read cannot fail: nothing is done for an odd address but to
    /// let the time of the cycle pass, and a bus error is ignored.
    fn undocumented_read<B: Bus + ?Sized>(&mut self, bus: &mut B, address: u32, fc: FunctionCode) {
        if address & 1 != 0 {
            self.idle(bus, 4);
        } else {
            let _ = self.read_16(bus, address, fc);
        }
    }

    // ----- the stack ----------------------------------------------------

    fn push_16<B: Bus + ?Sized>(&mut self, bus: &mut B, value: u16) -> Step {
        self.a[7] = self.a[7].wrapping_sub(2);
        let fc = self.data_space();
        self.write_16(bus, self.a[7], fc, value)
    }

    fn push_32<B: Bus + ?Sized>(&mut self, bus: &mut B, value: u32) -> Step {
        self.a[7] = self.a[7].wrapping_sub(4);
        let fc = self.data_space();
        self.write_32(bus, self.a[7], fc, value)
    }

    fn pop_16<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u16> {
        let fc = self.data_space();
        let value = self.read_16(bus, self.a[7], fc)?;
        self.a[7] = self.a[7].wrapping_add(2);
        Ok(value)
    }

    fn pop_32<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u32> {
        let fc = self.data_space();
        let value = self.read_32(bus, self.a[7], fc)?;
        self.a[7] = self.a[7].wrapping_add(4);
        Ok(value)
    }
}

// ----- a saved state -------------------------------------------------------

impl Cpu {
    /// Writes the processor into a saved state. It is between two
    /// instructions whenever a host can call this, and all of it is in
    /// these fields.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            d,
            a,
            inactive_sp,
            pc,
            sr,
            ir,
            irc,
            state,
            last_interrupt_level,
            clocks,
            exceptions,
            last_vector,
            model,
            ec,
        } = self;
        w.u32s(d);
        w.u32s(a);
        w.u32(*inactive_sp);
        w.u32(*pc);
        w.u16(*sr);
        w.u16(*ir);
        w.u16(*irc);
        w.u8(match state {
            State::Running => 0,
            State::Stopped => 1,
            State::Halted => 2,
        });
        w.u8(*last_interrupt_level);
        w.u32(*clocks);
        w.u32(*exceptions);
        w.u8(*last_vector);
        // New in version 2 of the section: the model, and after it what only
        // the MC68EC020 has.
        match model {
            Model::Mc68000 => w.u8(0),
            Model::Mc68ec020 => {
                w.u8(1);
                ec.save_state(w);
            }
        }
    }

    /// Reads the processor from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            d,
            a,
            inactive_sp,
            pc,
            sr,
            ir,
            irc,
            state,
            last_interrupt_level,
            clocks,
            exceptions,
            last_vector,
            model,
            ec,
        } = self;
        r.u32s(d)?;
        r.u32s(a)?;
        *inactive_sp = r.u32()?;
        *pc = r.u32()?;
        *sr = r.u16()?;
        *ir = r.u16()?;
        *irc = r.u16()?;
        *state = match r.u8()? {
            0 => State::Running,
            1 => State::Stopped,
            2 => State::Halted,
            _ => return Err(StateError::Damaged("the processor is in no known state")),
        };
        *last_interrupt_level = r.u8()?;
        ensure(
            *last_interrupt_level <= 7,
            "there is no interrupt level above 7",
        )?;
        *clocks = r.u32()?;
        *exceptions = r.u32()?;
        *last_vector = r.u8()?;
        // Version 1 had the MC68000 only.
        *model = match if r.version() >= 2 { r.u8()? } else { 0 } {
            0 => Model::Mc68000,
            1 => Model::Mc68ec020,
            _ => return Err(StateError::Damaged("the processor is of no known model")),
        };
        *ec = ec020::Unit::new();
        let implemented = match model {
            Model::Mc68000 => sr::IMPLEMENTED,
            Model::Mc68ec020 => {
                ec.load_state(r)?;
                sr::IMPLEMENTED_EC020
            }
        };
        ensure(
            *sr & !implemented == 0,
            "the status register has bits the processor does not have",
        )
    }
}

/// The address bus has 24 lines (UM 6.2.1: "In all processors except the
/// MC68008, this is 24 address bits").
const ADDRESS_BUS: u32 = 0x00FF_FFFF;
