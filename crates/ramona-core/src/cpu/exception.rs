//! Exception processing (UM section 6).
//!
//! UM 6.2.5 gives the sequence: (1) an internal copy of the status register
//! is made, then the S bit is set and the T bit cleared; (2) the vector
//! number is determined, for an interrupt by an acknowledge cycle; (3) the
//! program counter and the copy of the status register are stacked on the
//! supervisor stack; (4) the new program counter is fetched from the vector
//! and "the instruction at the address in the exception vector is fetched".

use super::{Cpu, Fault, Model, State, Step, WAITING_STEP_CLOCKS, sr, timing};
use crate::bus::{Bus, FunctionCode, InterruptAck};

/// Vector numbers (UM Table 6-2, PRM Table B-1). The vector is at four times
/// its number.
pub(crate) mod vector {
    pub const BUS_ERROR: u8 = 2;
    pub const ADDRESS_ERROR: u8 = 3;
    pub const ILLEGAL_INSTRUCTION: u8 = 4;
    pub const ZERO_DIVIDE: u8 = 5;
    pub const CHK: u8 = 6;
    pub const TRAPV: u8 = 7;
    pub const PRIVILEGE_VIOLATION: u8 = 8;
    pub const TRACE: u8 = 9;
    pub const LINE_1010: u8 = 10;
    pub const LINE_1111: u8 = 11;
    /// MC68EC020 only (UM20 Table 6-1).
    pub const FORMAT_ERROR: u8 = 14;
    pub const SPURIOUS_INTERRUPT: u8 = 24;
    /// Level n uses autovector 24 + n: "the vector number used is $18 plus
    /// the interrupt level" (UM 5.1.4).
    pub const AUTOVECTOR_BASE: u8 = 24;
    /// TRAP #n uses vector 32 + n.
    pub const TRAP_BASE: u8 = 32;
}

impl Cpu {
    /// Step 1 of the sequence. Returns the copy of the status register.
    const fn enter_exception(&mut self) -> u16 {
        let copy = self.sr;
        self.set_sr((copy | sr::S) & !sr::T);
        self.state = State::Running;
        copy
    }

    /// Steps 3 and 4 for the three-word frame of the group 1 and group 2
    /// exceptions (UM Figure 6-5): the program counter and the status
    /// register are stacked, the vector is read, and execution continues
    /// there.
    ///
    /// The order of the three writes follows the operation on the PRM page
    /// of TRAP: "SSP - 4 -> SSP; PC -> (SSP); SSP - 2 -> SSP; SR -> (SSP)".
    fn short_frame<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        vector: u8,
        status: u16,
        idle: u32,
    ) -> Step {
        self.push_32(bus, self.pc)?;
        self.push_16(bus, status)?;
        self.idle(bus, idle);
        self.enter_vector(bus, vector)
    }

    /// Step 4: reads the vector and fetches the first words of the handler.
    ///
    /// UM 6.3.9.1: "If a bus error occurs during the last step of exception
    /// processing, while either reading the exception vector or fetching the
    /// instruction, the value of the program counter is the address of the
    /// exception vector." Vectors are in the supervisor data space (UM
    /// 6.2.1).
    fn enter_vector<B: Bus + ?Sized>(&mut self, bus: &mut B, vector: u8) -> Step {
        let vector_address = u32::from(vector) * 4;
        self.exceptions = self.exceptions.wrapping_add(1);
        self.last_vector = vector;
        self.pc = vector_address;
        let handler = self.read_32(bus, vector_address, FunctionCode::SupervisorData)?;
        self.jump(bus, handler)
    }

    /// A group 1 exception other than an interrupt: trace, illegal
    /// instruction, the two unimplemented instruction groups, privilege
    /// violation.
    ///
    /// The program counter stacked is the current one. For trace that is the
    /// next instruction (UM 6.3.8). For an illegal or privileged instruction
    /// it is that instruction itself: it "is detected when it is the next
    /// instruction to be executed" (UM 6.2.3), the stacked value "points to
    /// the next unexecuted instruction" (UM 6.2.5), and for privilege
    /// violations UM 6.3.7 says so outright: "the address of the first word
    /// of the instruction causing the privilege violation".
    pub(crate) fn group_1<B: Bus + ?Sized>(&mut self, bus: &mut B, vector: u8) -> Step {
        let status = self.enter_exception();
        self.short_frame(bus, vector, status, timing::exception::SHORT)
            .map_err(not_instruction)
    }

    /// A group 2 exception: TRAP, TRAPV, CHK, zero divide. "The saved value
    /// of the program counter is the address of the instruction following
    /// the instruction that generated the trap" (UM 6.3.5); the instruction
    /// has used all its words by now, so that is the current value.
    pub(crate) fn group_2<B: Bus + ?Sized>(&mut self, bus: &mut B, vector: u8, idle: u32) -> Step {
        let status = self.enter_exception();
        self.short_frame(bus, vector, status, idle)
    }

    /// The interrupt exception (UM 6.3.2).
    pub(crate) fn interrupt<B: Bus + ?Sized>(&mut self, bus: &mut B, level: u8) -> Step {
        let status = self.enter_exception();
        // "the processor priority level is set to the level of the interrupt
        // being acknowledged".
        self.sr = (self.sr & !sr::INTERRUPT_MASK) | (u16::from(level) << 8);
        // The acknowledge cycle: one bus cycle (UM Table 8-14, note).
        self.clocks += 4;
        let vector = match bus.acknowledge_interrupt(level) {
            InterruptAck::Autovector => vector::AUTOVECTOR_BASE + level,
            InterruptAck::Vector(number) => number,
            InterruptAck::Spurious => vector::SPURIOUS_INTERRUPT,
        };
        self.short_frame(bus, vector, status, timing::exception::INTERRUPT)
            .map_err(not_instruction)
    }

    /// A group 0 exception: bus error or address error (UM 6.3.9.1, 6.3.10).
    ///
    /// "If a bus error occurs during the exception processing for a bus
    /// error, an address error, or a reset, the processor halts"; the same
    /// holds for an address error (UM 6.3.10).
    pub(crate) fn group_0<B: Bus + ?Sized>(&mut self, bus: &mut B, fault: Fault) {
        if self.long_frame(bus, fault).is_err() {
            self.state = State::Halted;
            // A step always takes some time, so that a caller counting
            // clock periods cannot stand still: if the processor halted
            // before its first bus cycle, the step is one of waiting.
            // (Implementation choice; the manuals give no figure.)
            if self.clocks == 0 {
                self.idle(bus, WAITING_STEP_CLOCKS);
            }
        }
    }

    /// The seven-word frame (UM Figure 6-7, unreadable in the OCR text; PRM
    /// Figure B-2 and DS Figure 5-8 show it). From the lowest address up:
    ///
    /// ```text
    /// SSP ->  bits 4-0: R/W, I/N, function code
    ///         access address high
    ///         access address low
    ///         instruction register
    ///         status register
    ///         program counter high
    ///         program counter low
    /// ```
    ///
    /// "R/W (read/write): write = 0, read = 1. I/N (instruction/not):
    /// instruction = 0, not = 1." In the OCR of both figures the rows are
    /// out of order; the order here is the one in which the short frame
    /// (status register below program counter) stays at the top, which is
    /// also how the PRM figure draws its columns. Bits 15-5 of the first
    /// word are not defined by the manuals and are written as zero.
    ///
    /// The words are written from the highest address down (reasoned
    /// choice, as for the short frame).
    fn long_frame<B: Bus + ?Sized>(&mut self, bus: &mut B, fault: Fault) -> Step {
        let status = self.enter_exception();
        // "The value saved for the program counter is advanced 2-10 bytes
        // beyond the address of the first word of the instruction": the
        // manual does not pin it down further. The value at the time of the
        // fault is stacked.
        self.push_32(bus, fault.pc)?;
        self.push_16(bus, status)?;
        // "its internal copy of the first word of the instruction being
        // processed".
        self.push_16(bus, self.ir)?;
        self.push_32(bus, fault.address)?;
        let mut info = u16::from(fault.fc.bits());
        if fault.not_instruction {
            info |= 0x0008;
        }
        if !fault.write {
            info |= 0x0010;
        }
        self.push_16(bus, info)?;
        self.idle(bus, timing::exception::GROUP_0);
        let vector = if fault.address_error {
            vector::ADDRESS_ERROR
        } else {
            vector::BUS_ERROR
        };
        self.enter_vector(bus, vector)
    }

    /// The reset exception (UM 6.3.1, 5.5). Returns the clock periods from
    /// the end of the reset signal to the start of the first instruction.
    ///
    /// "The processor is forced into the supervisor state, and the trace
    /// state is forced off. The interrupt priority mask is set at level 7.
    /// ... The address in the first two words of the reset exception vector
    /// is fetched as the initial SSP, and the address in the last two words
    /// of the reset exception vector is fetched as the initial program
    /// counter." The reset vector is in the supervisor program space (UM
    /// 6.2.1). "No other register is affected by the reset sequence" (UM
    /// 5.5).
    ///
    /// A bus error or address error in this sequence halts the processor
    /// (UM 5.4.4).
    ///
    /// For the MC68EC020, see `ec020::exception`.
    pub fn reset<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        if matches!(self.model, Model::Mc68ec020) {
            return self.reset_ec020(bus);
        }
        self.clocks = 0;
        self.enter_exception();
        self.sr |= sr::INTERRUPT_MASK;
        self.last_interrupt_level = 0;
        if self.reset_sequence(bus).is_err() {
            self.state = State::Halted;
        }
        self.clocks
    }

    fn reset_sequence<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        self.a[7] = self.read_32(bus, 0, FunctionCode::SupervisorProgram)?;
        let start = self.read_32(bus, 4, FunctionCode::SupervisorProgram)?;
        self.idle(bus, timing::exception::RESET);
        self.jump(bus, start)
    }
}

/// Marks a fault as one that happened while "processing a group 0 or a group
/// 1 exception" (UM 6.3.9.1), for the I/N bit of the frame.
const fn not_instruction(mut fault: Fault) -> Fault {
    fault.not_instruction = true;
    fault
}
