//! Exception processing of the MC68EC020 (UM20 section 6).
//!
//! # Stack frames
//!
//! Every frame begins with the status register, the program counter and a
//! word that has the format in bits 15-12 and the vector offset in bits 11-0
//! (UM20 Table 6-5):
//!
//! | Format | Words | Made by |
//! |-------:|------:|---------|
//! | $0 | 4 | interrupt, TRAP, illegal instruction, A-line, F-line, privilege violation, format error |
//! | $1 | 4 | interrupt while M is set: the second frame, on the interrupt stack |
//! | $2 | 6 | CHK, CHK2, TRAPcc, TRAPV, trace, division by zero |
//! | $9 | 10 | coprocessors only: never made here, but RTE takes it |
//! | $A | 16 | bus error at an instruction boundary |
//! | $B | 46 | bus error or address error within an instruction |
//!
//! # Bus errors
//!
//! The processor stops in the middle of an instruction, saves what it was
//! doing in the internal words of the long frame, and goes on from there
//! after RTE. What those words hold the manual does not say, and it tells
//! handlers to leave them alone. Here the same is reached in another way:
//!
//! - The registers are put back to what they were before the instruction.
//! - The frame says how many operand accesses the instruction had completed,
//!   and what its last four reads brought.
//! - After RTE the instruction runs again from its start. Its writes that were
//!   completed are not made again; its last four reads are not either, and use the
//!   values in the frame. (Only MOVEM to registers, CALLM, RTM and RTE read
//!   more; the earlier reads of these are made again.)
//! - A read-modify-write instruction (TAS, CAS, CAS2) is run again as a whole:
//!   "The rerun operation ... reruns the entire instruction" (UM20 6.2.3).
//! - If software has made up for the failed cycle and cleared DF, the failed
//!   access is not made: a read takes the data input buffer of the frame.
//!   Words of the instruction stream that software has put into the images
//!   of stages B and C are used likewise.
//!
//! For a program and for a handler that follows UM20 6.2 this is the same
//! but for one thing: an address register used with postincrement or
//! predecrement has its old value in the handler.
//!
//! UNDOCUMENTED: which of the two frames a fault makes. UM20 6.1.2 says only
//! "at an instruction boundary" and "during the execution of an instruction",
//! and 6.2.2 that "data read faults only generate the long bus fault frame".
//! Here the short frame is made for a failed write of the stack frame of an
//! interrupt or a trace exception, which is the only thing this model does at
//! a boundary, and the long frame for everything else. The real processor
//! may make the short one in other places too.
//!
//! After the RTE from a fault in an interrupt exception the interrupt is
//! taken anew, as its request is still there; a trace exception that a bus
//! error interrupted is not, and that one instruction goes untraced.
//!
//! UNDOCUMENTED: where the frame goes if the instruction has itself pushed
//! something. Here it goes below that, and the stacked data stay as they are.
//!
//! An address error cannot be repaired by supplying stages B and C: the
//! instruction runs again and fails again. The handler can change the
//! registers or the stacked program counter. The instruction that runs after
//! RTE then makes all of its accesses, whatever the failed one had completed.

use super::super::decode::Instr;
use super::super::exception::vector;
use super::super::{Cpu, State, sr};
use super::decode::{Op, decode_ec020};
use super::{CYCLE, Fault, NO_READ, Resume, Snapshot, Step, Work, gather, timing};
use crate::bus::{Bus, BusError, FunctionCode, InterruptAck};

/// The bits of the special status word (UM20 Figure 6-8).
mod ssw {
    /// Fault on stage C, on stage B.
    pub const FC: u16 = 0x8000;
    /// Rerun flags of stage C and stage B.
    pub const RC: u16 = 0x2000;
    pub const RB: u16 = 0x1000;
    /// Fault and rerun flag of the data cycle.
    pub const DF: u16 = 0x0100;
    /// Read-modify-write.
    pub const RM: u16 = 0x0080;
    /// Read.
    pub const RW: u16 = 0x0040;
    /// Bits 5-4: the size, as on SIZ1 and SIZ0 (UM20 Table 5-2): 01 a byte,
    /// 10 a word, 11 three bytes, 00 a long word.
    pub const SIZE: u32 = 4;
}

/// The lengths of the bus fault frames in words.
const SHORT_FRAME: usize = 16;
const LONG_FRAME: usize = 46;

/// Word numbers in the bus fault frames (byte offset / 2).
mod at {
    pub const SSW: usize = 0x0A / 2;
    pub const STAGE_C: usize = 0x0C / 2;
    pub const STAGE_B: usize = 0x0E / 2;
    pub const FAULT_ADDRESS: usize = 0x10 / 2;
    pub const DATA_OUTPUT: usize = 0x18 / 2;
    /// Internal words, with the meaning this implementation gives them: the
    /// number of completed operand accesses,
    pub const COMPLETED: usize = 0x1C / 2;
    /// what the fault interrupted,
    pub const CAUSE: usize = 0x1E / 2;
    /// and for a read-modify-write instruction the address of the
    /// instruction after it.
    pub const AFTER: usize = 0x20 / 2;
    pub const STAGE_B_ADDRESS: usize = 0x24 / 2;
    pub const DATA_INPUT: usize = 0x2C / 2;
    pub const VERSION: usize = 0x36 / 2;
    /// Internal words again: the last four reads, three words each;
    pub const READS: usize = 0x38 / 2;
    /// how far below the stack pointer that the instruction started with the
    /// frame was put;
    pub const PUSHED: usize = 0x50 / 2;
    /// and for a read-modify-write instruction with (An)+ or -(An) the number
    /// of the register plus one in the upper byte, and in the lower byte what
    /// is added to it.
    pub const ADJUSTMENT: usize = 0x52 / 2;
}

/// Values of the word at [`at::CAUSE`].
mod cause {
    /// An instruction was interrupted (if clear, an exception at an
    /// instruction boundary).
    pub const INSTRUCTION: u16 = 1;
    /// By a failed data cycle (if clear, by the instruction stream).
    pub const DATA: u16 = 2;
}

/// The most an instruction writes below its stack pointer: MOVEM.L with all
/// registers.
const DEEPEST_PUSH: u32 = 64;

/// The version number in the long frame. UNDOCUMENTED: the number of the
/// real processor.
const VERSION: u16 = 1;

/// More throwaway frames in a row than fit into the address space: the
/// processor is going round in a circle that nothing but a reset can end.
const THROWAWAY_LIMIT: u32 = 0x0100_0000 / 8;

impl Cpu {
    /// Runs the instruction in the pipe, or takes the exception it causes
    /// before it begins.
    pub(super) fn instruction<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        if self.ec.invalid & 1 != 0 {
            return Err(Fault::Stream { address: self.pc });
        }
        let mut op = decode_ec020(self.ir);
        if let Op::Breakpoint { number } = op {
            // UM20 5.4.2 and 6.1.10: a read of CPU space type 0, with the
            // breakpoint number on A4-A2. The word that comes back is run in
            // place of BKPT; a bus error makes BKPT an illegal instruction.
            self.internal(timing::exception::BKPT);
            match self.cpu_space_read(bus, u32::from(number) << 2, 2) {
                Ok(word) => {
                    self.ir = word as u16;
                    op = decode_ec020(self.ir);
                    if matches!(op, Op::Breakpoint { .. }) {
                        // Another breakpoint: it is asked in the next step,
                        // so that this one comes to an end.
                        self.ec.work.untraced = true;
                        return Ok(());
                    }
                }
                Err(BusError) => op = Op::Common(Instr::Illegal),
            }
        }
        let number = match op {
            Op::Common(Instr::Illegal) => vector::ILLEGAL_INSTRUCTION,
            Op::Common(Instr::LineA) => vector::LINE_1010,
            Op::Common(Instr::LineF) => self.line_f(bus)?,
            _ if op.is_privileged() && !self.is_supervisor() => vector::PRIVILEGE_VIOLATION,
            _ => return self.execute_ec020(bus, op),
        };
        self.not_executed(bus, number)
    }

    /// The exceptions of an instruction that is not executed: the stacked
    /// program counter is its own address, and it is not traced (UM20 6.1.5
    /// to 6.1.7).
    pub(super) fn not_executed<B: Bus + ?Sized>(&mut self, bus: &mut B, number: u8) -> Step {
        self.ec.work.untraced = true;
        self.pc = self.ec.work.start;
        self.four_word_exception(bus, number)
    }

    /// The exception vector for a line F instruction.
    ///
    /// No coprocessor is modelled. UM20 7.1: with the coprocessor number (bits
    /// 11-9) zero the MC68EC020 runs no coprocessor cycles; "instructions with
    /// a CpID of zero and a nonzero type field are unimplemented instructions".
    /// With the type field (bits 8-6) zero as well they are instructions of
    /// the paged memory management unit, for which 6.1.5 has: unimplemented
    /// in supervisor state, a privilege violation in user state.
    ///
    /// UM20 7.5.2.2: the types 110 and 111 are unimplemented for every
    /// coprocessor. For the others the processor makes the first access to an
    /// interface register of the coprocessor in CPU space, type 2, and a bus
    /// error there means that there is no such coprocessor. cpSAVE (100) and
    /// cpRESTORE (101) are privileged.
    ///
    /// If a coprocessor does answer, this processor still takes the F-line
    /// exception: it cannot hold the conversation that would follow. (The
    /// format word of cpRESTORE, which the first access would write, is not
    /// read from memory; zero is written.)
    fn line_f<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u8> {
        let op = self.ir;
        let coprocessor = u32::from(op >> 9) & 7;
        let kind = (op >> 6) & 7;
        let user = !self.is_supervisor();
        if coprocessor == 0 {
            return Ok(if kind == 0 && user {
                vector::PRIVILEGE_VIOLATION
            } else {
                vector::LINE_1111
            });
        }
        if matches!(kind, 4 | 5) && user {
            return Ok(vector::PRIVILEGE_VIOLATION);
        }
        // The interface registers (UM20 Figure 7-5).
        const SAVE: u32 = 0x04;
        const RESTORE: u32 = 0x06;
        const COMMAND: u32 = 0x0A;
        const CONDITION: u32 = 0x0E;
        let base = 0x2_0000 | coprocessor << 13;
        let _ = match kind {
            // cpGEN: the command word. cpScc, cpDBcc, cpTRAPcc: the condition
            // word. Both are the word after the operation word.
            0 | 1 => {
                self.pc = self.pc.wrapping_add(2);
                let word = u32::from(self.word(bus)?);
                let register = if kind == 0 { COMMAND } else { CONDITION };
                self.cpu_space_write(bus, base | register, 2, word)
            }
            // cpBcc: the condition is in the operation word.
            2 | 3 => self.cpu_space_write(bus, base | CONDITION, 2, u32::from(op)),
            4 => self.cpu_space_read(bus, base | SAVE, 2).map(|_| ()),
            5 => self.cpu_space_write(bus, base | RESTORE, 2, 0),
            _ => Ok(()),
        };
        Ok(vector::LINE_1111)
    }

    // ----- CPU space -----------------------------------------------------

    /// Reads `bytes` bytes in CPU space. Here a bus error is an answer, not
    /// an exception.
    pub(super) fn cpu_space_read<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        bytes: u32,
    ) -> Result<u32, BusError> {
        let mut value = 0;
        let mut done = 0;
        while done < bytes {
            let at = address + done;
            self.clocks += CYCLE;
            let (port, data) = bus.read_sized(at, bytes - done, FunctionCode::CpuSpace)?;
            done += gather(port, at, bytes - done, data, &mut value);
        }
        Ok(value)
    }

    pub(super) fn cpu_space_write<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        bytes: u32,
        value: u32,
    ) -> Result<(), BusError> {
        self.write_cycles(bus, address, bytes, FunctionCode::CpuSpace, value)
            .map_err(|_| BusError)
    }

    // ----- the exception sequence ------------------------------------------

    /// UM20 6.1: "an internal copy is made of the SR. After the copy is made,
    /// the S bit is set and T1 and T0 are cleared". M stays.
    const fn enter(&mut self) -> u16 {
        let copy = self.sr;
        self.set_sr((copy | sr::S) & !(sr::T | sr::T0));
        self.state = State::Running;
        copy
    }

    /// Pushes the four words that every frame begins with, from the highest
    /// address down (PRM "TRAP").
    fn push_frame<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        format: u16,
        number: u8,
        status: u16,
    ) -> Step {
        self.push(bus, 2, u32::from((format << 12) | (u16::from(number) * 4)))?;
        self.push(bus, 4, self.pc)?;
        self.push(bus, 2, u32::from(status))
    }

    /// Reads the vector, at four times its number from the vector base
    /// register, and goes on there.
    fn enter_handler<B: Bus + ?Sized>(&mut self, bus: &mut B, number: u8) -> Step {
        self.exceptions = self.exceptions.wrapping_add(1);
        self.last_vector = number;
        let address = self.ec.vbr.wrapping_add(u32::from(number) * 4);
        let handler = self.read(bus, address, 4, FunctionCode::SupervisorData)?;
        self.jump_ec020(bus, handler)
    }

    /// An exception with the four-word frame, format $0. The program counter
    /// stacked is the current one.
    pub(super) fn four_word_exception<B: Bus + ?Sized>(&mut self, bus: &mut B, number: u8) -> Step {
        let status = self.enter();
        self.internal(timing::exception::FOUR_WORD);
        self.push_frame(bus, 0, number, status)?;
        self.enter_handler(bus, number)
    }

    /// An exception with the six-word frame, format $2: after the program
    /// counter of the next instruction, the address of the one that caused
    /// the exception.
    pub(super) fn six_word_exception<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        number: u8,
        instruction: u32,
        time: u32,
    ) -> Step {
        let status = self.enter();
        self.internal(time);
        self.push(bus, 4, instruction)?;
        self.push_frame(bus, 2, number, status)?;
        self.enter_handler(bus, number)
    }

    /// A trap that the running instruction takes: CHK, CHK2, TRAPcc, TRAPV,
    /// division by zero.
    pub(super) fn trap<B: Bus + ?Sized>(&mut self, bus: &mut B, number: u8) -> Step {
        self.ec.work.flow = true;
        let start = self.ec.work.start;
        self.six_word_exception(bus, number, start, timing::exception::SIX_WORD)
    }

    /// The interrupt exception (UM20 6.1.9).
    pub(super) fn interrupt_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B, level: u8) -> Step {
        let status = self.enter();
        self.sr = (self.sr & !sr::INTERRUPT_MASK) | (u16::from(level) << 8);
        self.clocks += CYCLE;
        let number = match bus.acknowledge_interrupt(level) {
            InterruptAck::Autovector => vector::AUTOVECTOR_BASE + level,
            InterruptAck::Vector(number) => number,
            InterruptAck::Spurious => vector::SPURIOUS_INTERRUPT,
        };
        self.push_frame(bus, 0, number, status)?;
        if self.sr & sr::M == 0 {
            self.internal(timing::exception::INTERRUPT);
        } else {
            // "The processor clears the M-bit and creates a throwaway
            // exception stack frame on top of the interrupt stack ... The
            // copy of the SR saved on the throwaway frame is exactly the same
            // as that placed on the master stack except that the S-bit is
            // set".
            self.set_sr(self.sr & !sr::M);
            self.push_frame(bus, 1, number, status | sr::S)?;
            self.internal(timing::exception::INTERRUPT_FROM_MASTER);
        }
        self.enter_handler(bus, number)
    }

    /// The reset exception (UM20 6.1.1): T1, T0 and M clear, S set, the
    /// interrupt mask at 7, the vector base register zero, the cache cleared
    /// and disabled; then the interrupt stack pointer and the program counter
    /// from the first two long words of supervisor program space. No other
    /// register changes.
    pub(in super::super) fn reset_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        self.ec.work = Work::new();
        self.ec.resume = None;
        self.set_sr((self.sr | sr::S | sr::INTERRUPT_MASK) & !(sr::T | sr::T0 | sr::M));
        self.state = State::Running;
        self.last_interrupt_level = 0;
        self.ec.vbr = 0;
        self.ec.cache.reset();
        self.internal(timing::exception::RESET);
        if self.reset_vector(bus).is_err() {
            self.state = State::Halted;
        }
        self.end_step(bus)
    }

    fn reset_vector<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        self.a[7] = self.read(bus, 0, 4, FunctionCode::SupervisorProgram)?;
        let start = self.read(bus, 4, 4, FunctionCode::SupervisorProgram)?;
        self.jump_ec020(bus, start)
    }

    // ----- bus error and address error ---------------------------------------

    /// The bus error or address error exception. `before` has the registers
    /// to go back to; `instruction` says whether an instruction was
    /// interrupted, or an exception at an instruction boundary.
    pub(super) fn bus_fault<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        fault: Fault,
        before: &Snapshot,
        instruction: bool,
    ) {
        let work = self.ec.work;
        let pipe = [self.irc, self.ec.irb];
        let next = self.pc;
        let reached = self.ssp();
        let registers = self.a;
        let mask = self.sr & sr::INTERRUPT_MASK;
        self.restore(before);
        self.ec.work.resume = None;
        let status = self.enter();
        if !instruction {
            // UNDOCUMENTED: the interrupt mask in the handler, if the fault
            // came while an interrupt was being taken. The interrupt is
            // taken back here, but its request is still there. The handler
            // keeps the mask that the interrupt had set: with the old one
            // the same interrupt would come again before the first
            // instruction of the handler, and so for ever. The stacked
            // status register has the old mask, so that the interrupt is
            // taken anew after RTE.
            self.sr = (self.sr & !sr::INTERRUPT_MASK) | mask;
        }
        // What the instruction has pushed is not written again after RTE, so
        // the frame has to go below it.
        let mut pushed = self.a[7].wrapping_sub(reached);
        if !instruction || pushed > DEEPEST_PUSH {
            pushed = 0;
        }
        self.a[7] = self.a[7].wrapping_sub(pushed);
        let adjustment = match (0..8).find(|&n| registers[n] != before.a[n]) {
            Some(n) if work.locked.is_some() => {
                let distance = registers[n].wrapping_sub(before.a[n]) as u8;
                (n as u16 + 1) << 8 | u16::from(distance)
            }
            _ => 0,
        };

        let mut frame = [0u16; LONG_FRAME];
        let mut long = |index: usize, value: u32| {
            frame[index] = (value >> 16) as u16;
            frame[index + 1] = value as u16;
        };
        let mut length = LONG_FRAME;
        let mut number = vector::BUS_ERROR;
        let mut status_word = 0;
        let mut cause = if instruction { cause::INSTRUCTION } else { 0 };
        let mut completed = work.accesses;
        let mut reads = work.reads;
        let mut stages = pipe;
        let mut stage_c_address = next;
        match fault {
            Fault::Data {
                address,
                fc,
                bytes,
                write,
                data,
            } => {
                if write && !instruction {
                    length = SHORT_FRAME;
                }
                status_word |= ssw::DF
                    | u16::from(bytes & 3) << ssw::SIZE
                    | u16::from(fc.bits())
                    | if write { 0 } else { ssw::RW }
                    | if work.locked.is_some() { ssw::RM } else { 0 };
                cause |= cause::DATA;
                if work.locked.is_some() {
                    completed = 0;
                }
                long(at::FAULT_ADDRESS, address);
                long(at::DATA_OUTPUT, data);
            }
            Fault::Stream { address } => {
                // Nothing in the pipe from the failed word on is usable.
                status_word |= ssw::FC | ssw::RC | ssw::RB;
                stages = [0; 2];
                stage_c_address = address;
                // The instruction may have been on its way to the access at
                // which an earlier bus error interrupted it.
                if let Some(resume) = work.resume
                    && resume.completed > completed
                {
                    completed = resume.completed;
                    reads = resume.reads;
                }
            }
            Fault::OddTarget { address } => {
                // "If an address error exception occurs, the fault bits
                // written to the stack frame are not set ... and the rerun
                // bits alone show the cause".
                number = vector::ADDRESS_ERROR;
                status_word |= ssw::RC | ssw::RB;
                stages = [0; 2];
                stage_c_address = address;
            }
        }
        for (index, (access, value)) in reads.into_iter().enumerate() {
            long(at::READS + 3 * index, u32::from(access) << 16);
            long(at::READS + 3 * index + 1, value);
        }
        long(at::AFTER, work.locked.unwrap_or(0));
        long(at::STAGE_B_ADDRESS, stage_c_address.wrapping_add(2));
        frame[0] = status;
        frame[1] = (self.pc >> 16) as u16;
        frame[2] = self.pc as u16;
        let format = if length == SHORT_FRAME {
            0xA000
        } else {
            0xB000
        };
        frame[3] = format | (u16::from(number) * 4);
        frame[at::SSW] = status_word;
        [frame[at::STAGE_C], frame[at::STAGE_B]] = stages;
        frame[at::COMPLETED] = completed;
        frame[at::CAUSE] = cause;
        frame[at::VERSION] = VERSION << 12;
        frame[at::PUSHED] = pushed as u16;
        frame[at::ADJUSTMENT] = adjustment;

        self.internal(if length == SHORT_FRAME {
            // In this frame those words do not exist.
            timing::exception::SHORT_BUS_FAULT
        } else {
            timing::exception::LONG_BUS_FAULT
        });
        // "If a bus error occurs during the exception processing for a bus
        // error, address error, or reset ... a double bus fault occurs and
        // the processor enters the halted state."
        let result = self
            .push_fault_frame(bus, &frame[..length])
            .and_then(|()| self.enter_handler(bus, number));
        if result.is_err() {
            self.state = State::Halted;
        }
    }

    /// Pushes a bus fault frame: from its end down, in long words as far as
    /// the four words at its start.
    fn push_fault_frame<B: Bus + ?Sized>(&mut self, bus: &mut B, frame: &[u16]) -> Step {
        let (head, rest) = frame.split_at(4);
        let (pairs, _) = rest.as_chunks::<2>();
        for &[high, low] in pairs.iter().rev() {
            self.push(bus, 4, u32::from(high) << 16 | u32::from(low))?;
        }
        self.push(bus, 2, u32::from(head[3]))?;
        self.push(bus, 4, u32::from(head[1]) << 16 | u32::from(head[2]))?;
        self.push(bus, 2, u32::from(head[0]))
    }

    // ----- return from exception -----------------------------------------------

    /// RTE (UM20 6.1.12).
    pub(super) fn return_from_exception<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        for _ in 0..THROWAWAY_LIMIT {
            let sp = self.a[7];
            let fc = self.data_space();
            let status = self.read(bus, sp, 2, fc)? as u16;
            let format = self.read(bus, sp.wrapping_add(6), 2, fc)? as u16;
            let words = match format >> 12 {
                0x0 => 4,
                0x2 => 6,
                0x1 => {
                    // The throwaway frame: "the processor reads the SR value
                    // from the frame, increments the active stack pointer by
                    // eight, updates the SR with the value read from the stack,
                    // and then begins RTE processing again". The second frame
                    // "may reside on any of the three system stacks".
                    self.internal(timing::exception::RTE_THROWAWAY);
                    self.a[7] = sp.wrapping_add(8);
                    self.set_sr(status);
                    continue;
                }
                0x9 => return self.return_to_coprocessor(bus, status),
                0xA => return self.return_from_bus_fault(bus, SHORT_FRAME),
                0xB => {
                    let version = sp.wrapping_add(2 * at::VERSION as u32);
                    if self.read(bus, version, 2, fc)? >> 12 == u32::from(VERSION) {
                        return self.return_from_bus_fault(bus, LONG_FRAME);
                    }
                    return self.format_error(bus);
                }
                _ => return self.format_error(bus),
            };
            let target = self.read(bus, sp.wrapping_add(2), 4, fc)?;
            self.internal(timing::exception::RTE);
            self.a[7] = sp.wrapping_add(2 * words);
            self.set_sr(status);
            return self.jump_ec020(bus, target);
        }
        self.state = State::Halted;
        self.ec.work.untraced = true;
        Ok(())
    }

    /// The format error exception, of RTE, CALLM and RTM: the four-word frame
    /// goes below the frame with the error, which stays as it is. (UM20
    /// 6.1.8 speaks of a "short bus fault stack frame"; Table 6-5 and 6.1.12
    /// have the four-word one.)
    pub(super) fn format_error<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step {
        self.ec.work.flow = true;
        self.pc = self.ec.work.start;
        self.four_word_exception(bus, vector::FORMAT_ERROR)
    }

    /// RTE with the coprocessor midinstruction frame: restores the registers,
    /// then reads the response register of the coprocessor (interface
    /// register 0). As none is there, that ends with a bus error, which is not
    /// the first access of an instruction and so a real one (UM20 7.5.2.8).
    ///
    /// UNDOCUMENTED: where the number of the coprocessor comes from. It is
    /// taken from the operation word at the instruction address in the frame;
    /// if a coprocessor answers, execution goes on at the stacked program
    /// counter.
    fn return_to_coprocessor<B: Bus + ?Sized>(&mut self, bus: &mut B, status: u16) -> Step {
        let sp = self.a[7];
        let fc = self.data_space();
        let scan = self.read(bus, sp.wrapping_add(2), 4, fc)?;
        let instruction = self.read(bus, sp.wrapping_add(8), 4, fc)?;
        self.read(bus, sp.wrapping_add(12), 4, fc)?;
        self.read(bus, sp.wrapping_add(16), 4, fc)?;
        self.internal(timing::exception::RTE_COPROCESSOR);
        let op = self.read(bus, instruction, 2, FunctionCode::SupervisorProgram)?;
        let response = 0x2_0000 | (op >> 9 & 7) << 13;
        self.read(bus, response, 2, FunctionCode::CpuSpace)?;
        self.a[7] = sp.wrapping_add(20);
        self.set_sr(status);
        self.jump_ec020(bus, scan)
    }

    /// RTE with a bus fault frame of `length` words.
    fn return_from_bus_fault<B: Bus + ?Sized>(&mut self, bus: &mut B, length: usize) -> Step {
        let sp = self.a[7];
        let fc = self.data_space();
        // "The RTE instruction also reads from both ends of the stack frame
        // to make sure it is accessible." A bus error there is an ordinary
        // one; the start has been read already.
        let end = sp.wrapping_add(2 * length as u32);
        self.read(bus, end.wrapping_sub(2), 2, fc)?;
        // "Once the processor begins to load the frame to restore its internal
        // state, the assertion of the BERR signal causes the processor to
        // enter the halted state."
        let mut frame = [0u16; LONG_FRAME];
        for (pair, [high, low]) in frame[..length]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .enumerate()
        {
            match self.read(bus, sp.wrapping_add(4 * pair as u32), 4, fc) {
                Ok(long) => (*high, *low) = ((long >> 16) as u16, long as u16),
                Err(_) => {
                    self.state = State::Halted;
                    self.ec.work.untraced = true;
                    return Ok(());
                }
            }
        }
        self.internal(if length == SHORT_FRAME {
            timing::exception::RTE_SHORT_BUS_FAULT
        } else {
            timing::exception::RTE_LONG_BUS_FAULT
        });
        let long = |index: usize| u32::from(frame[index]) << 16 | u32::from(frame[index + 1]);
        let target = long(1);
        let status_word = frame[at::SSW];
        let bytes = match (status_word >> ssw::SIZE) & 3 {
            0 => 4,
            size => size as u8,
        };
        let rerun = status_word & ssw::DF != 0;
        let is_long = length == LONG_FRAME;

        // The words of the instruction stream that software has supplied.
        let stage_b_address = if is_long {
            long(at::STAGE_B_ADDRESS)
        } else {
            target.wrapping_add(4)
        };
        let supplied = |rerun: u16, address: u32, word: u16| {
            (status_word & ssw::FC != 0 && status_word & rerun == 0).then_some((address, word))
        };
        let words = [
            supplied(ssw::RC, stage_b_address.wrapping_sub(2), frame[at::STAGE_C]),
            supplied(ssw::RB, stage_b_address, frame[at::STAGE_B]),
        ];

        let cause = if is_long { frame[at::CAUSE] } else { 0 };
        let interrupted = cause & cause::INSTRUCTION != 0;
        let by_data = cause & cause::DATA != 0;
        self.a[7] = end;
        if interrupted {
            self.a[7] = end.wrapping_add(u32::from(frame[at::PUSHED]));
        }
        self.set_sr(frame[0]);
        if interrupted && by_data && !rerun && status_word & ssw::RM != 0 {
            // "The RTE instruction expects the entire operation to have been
            // completed if the RM bit is set and the DF bit is cleared."
            let [register, distance] = frame[at::ADJUSTMENT].to_be_bytes();
            if let Some(register @ 0..8) = register.checked_sub(1) {
                let register = &mut self.a[register as usize];
                *register = register.wrapping_add(distance as i8 as u32);
            }
            return self.jump_ec020(bus, long(at::AFTER));
        }
        let resume = Resume {
            completed: frame[at::COMPLETED],
            reads: std::array::from_fn(|index| {
                let place = at::READS + 3 * index;
                if is_long {
                    (frame[place], long(place + 1))
                } else {
                    NO_READ
                }
            }),
            repaired: (by_data && !rerun).then_some((bytes, long(at::DATA_INPUT))),
            words,
        };
        self.ec.work.resume = Some(resume);
        self.jump_ec020(bus, target)?;
        self.ec.work.resume = None;
        if interrupted {
            // After an address error nothing is left to go on with: the
            // handler has put another program counter into the frame, and
            // the instruction there must make all of its accesses. If it
            // has not, the instruction runs again as a whole and fails
            // again. All it had written was on the stack, and it writes the
            // same there.
            let address_error = u16::from(vector::ADDRESS_ERROR) * 4;
            if frame[3] & 0x0FFF != address_error {
                self.ec.resume = Some(resume);
            }
        } else if !is_long && rerun && status_word & ssw::RW == 0 {
            // The failed write of the short frame is made again. "If a fault
            // occurs when the RTE instruction attempts to rerun the bus
            // cycle(s), the processor creates a new stack frame on the
            // supervisor stack after deallocating the previous frame".
            let before = self.snapshot();
            let space = FunctionCode::from_bits(status_word as u8);
            let address = long(at::FAULT_ADDRESS);
            let data = long(at::DATA_OUTPUT);
            if let Err(fault) = self.write_cycles(bus, address, u32::from(bytes), space, data) {
                self.ec.work.untraced = true;
                self.bus_fault(bus, fault, &before, false);
            }
        }
        Ok(())
    }
}
