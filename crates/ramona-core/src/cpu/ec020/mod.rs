//! The Motorola MC68EC020.
//!
//! Sources, and the short names used for them in comments:
//!
//! - **PRM**: Motorola, "M68000 Family Programmer's Reference Manual": the
//!   instruction set, the addressing modes, the condition codes.
//! - **UM20**: Motorola, "MC68020/MC68EC020 User's Manual": the registers
//!   (sections 1 and 2), the instruction cache (4), the bus (5), exceptions
//!   (6), coprocessors (7), execution times (8), modules and access levels
//!   (9.7, 9.8). The tables of times were read from images of the pages.
//!
//! Where neither says what happens, a comment that starts with
//! `UNDOCUMENTED:` says so and names the choice made here.
//!
//! # Layout
//!
//! - this file: the registers only this processor has, the step, the
//!   instruction stream, operand accesses on the 32-bit bus;
//! - `cache`: the instruction cache;
//! - `decode`: the instructions the MC68000 does not have;
//! - `ea`: effective addresses, with the full extension word;
//! - `execute`: what each instruction does;
//! - `exception`: stack frames, exceptions, return from exception;
//! - `timing`: the times of the tables.
//!
//! # The instruction stream
//!
//! UM20 1.6: the pipe has three stages of one word. "The cache holding
//! register is 32 bits wide and contains the entire long word", which comes
//! "from the instruction cache or the external bus"; the word beside the one
//! that was wanted is then taken from that register. Every read of the
//! instruction stream on the bus is therefore a long word at an address
//! divisible by four.
//!
//! Between two steps the pipe holds the operation word at the program counter
//! and the two words after it. A step uses them first, reads further words
//! when they run out, and fills the pipe again at its end. A program that
//! changes one of the three words behind an instruction that is running sees
//! the old word run, as on a processor that has fetched it already. UM20
//! does not say how far ahead the pipe has got at any moment.
//!
//! "If the aborted bus cycle is an instruction prefetch, the processor may
//! delay taking the exception until it attempts to use the prefetched
//! information" (UM20 6.1.2): a stage remembers that its read failed, and
//! only use of it raises the bus error.
//!
//! # Time
//!
//! UM20 section 8 gives for every instruction a best case, a cache case and a
//! worst case, and says of them that they are bounds: the pipe, the bus
//! controller and the execution unit overlap in ways that depend on the
//! instructions around, and "absolute instruction timing must be measured".
//! This model takes the **cache case**, the time of an instruction that is in
//! the cache and overlaps with nothing, as its base, and replaces the bus
//! cycles in it by those that really happen:
//!
//! - The table entry less three clock periods for each operand cycle it
//!   counts is the *internal time* of the instruction (`timing`).
//! - Every operand cycle takes three clock periods when it is made. A
//!   misaligned operand or a narrow port costs more cycles, and so more time,
//!   by itself.
//! - Every long word of the instruction stream that is not in the cache costs
//!   its bus cycles. They run beside the internal time of the same instruction
//!   and lengthen it only as far as they outlast it. After a change of flow
//!   the first long word does not: nothing can run before it has arrived.
//!
//! The last rule is not in the manual's words. It is the simplest one that
//! fits the tables: with a 32-bit bus it gives the worst case column for a
//! taken branch (9), NOP (3), MOVE to SR (11) and JMP exactly, and is within
//! three clock periods of it for the other rows that count prefetches and
//! were compared. What is not modelled is overlap between two instructions,
//! which makes the real processor faster than this one in the best case, by
//! up to three clock periods an instruction, and the hiding of wait states
//! behind internal time. The internal time of an instruction is spent at its
//! end, after its operand cycles, because the tables do not say where in it it
//! falls.

mod cache;
mod decode;
mod ea;
mod exception;
mod execute;
mod timing;

use super::exception::vector;
use super::{Cpu, State, WAITING_STEP_CLOCKS, sr};
use crate::bus::{Bus, BusError, FunctionCode, Port};
use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};
use cache::Cache;

/// The clock periods of one bus cycle without wait states (UM20 5.3.1,
/// 8.2).
const CYCLE: u32 = 3;

/// The address lines that leave the MC68EC020: A23-A0.
const ADDRESS_BUS: u32 = 0x00FF_FFFF;

/// What only the MC68EC020 has, beside the registers in [`Cpu`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Unit {
    /// The supervisor stack pointer that the M bit does not select. (The one
    /// it selects is A7 in supervisor state, and the inactive stack pointer
    /// in user state.)
    other_ssp: u32,
    /// The vector base register.
    vbr: u32,
    /// The alternate function code registers, three bits each.
    sfc: u8,
    dfc: u8,
    /// The cache address register.
    caar: u32,
    cache: Cache,
    /// The third prefetched word: between steps, the word at `pc + 4`. The
    /// first two are `ir` and `irc` of [`Cpu`].
    irb: u16,
    /// Bits 0, 1 and 2: the prefetch of `ir`, `irc` and `irb` ended with a
    /// bus error, or was not tried because an earlier one did.
    invalid: u8,
    /// The cache holding register.
    holding: Option<Holding>,
    /// What the next step has to know to go on with an instruction that a
    /// bus error interrupted: set by RTE from a long bus fault frame.
    resume: Option<Resume>,
    /// What is of interest only within a step.
    work: Work,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holding {
    /// Divisible by four.
    address: u32,
    supervisor: bool,
    long: u32,
}

/// How an interrupted instruction goes on. It runs again from its start,
/// with the registers it started with; see `exception`, "Bus errors".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Resume {
    /// The number of operand accesses it had completed. Those of them that
    /// are writes are not made again.
    completed: u16,
    /// What the last of its reads brought. They are not made again either.
    reads: Reads,
    /// Software has made up for the access that failed (DF of the special
    /// status word is clear): how many bytes that was, and for a read the
    /// data from the data input buffer.
    repaired: Option<(u8, u32)>,
    /// Words of the instruction stream that software has supplied, with
    /// their addresses: stages C and B of the pipe.
    words: [Option<(u32, u16)>; 2],
}

/// The last operand reads of an instruction: the number of the access and the
/// value, or [`NO_READ`]. Access n is remembered in place n modulo 4.
///
/// Four are enough for every instruction that reads and then writes: an
/// address in memory and an operand for the source and for the destination.
/// They matter because a write of several cycles can fail after the first one
/// has already changed the operand.
type Reads = [(u16, u32); 4];

const NO_READ: (u16, u32) = (u16::MAX, 0);

/// The state of one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Work {
    /// The address of the operation word.
    start: u32,
    /// How many of `irc` and `irb` are still unused.
    held: u8,
    /// Internal time not yet spent.
    internal: u32,
    /// Clock periods of prefetch cycles that internal time can hide.
    hidden: u32,
    /// The instruction has changed the flow, in the sense of the trace mode
    /// of that name.
    flow: bool,
    /// Operand accesses completed.
    accesses: u16,
    reads: Reads,
    /// The operand accesses are part of a read-modify-write operation, and
    /// this is the address of the instruction after it.
    locked: Option<u32>,
    /// The instruction has not been executed, and so is not traced.
    untraced: bool,
    resume: Option<Resume>,
}

impl Work {
    const fn new() -> Self {
        Self {
            start: 0,
            held: 2,
            internal: 0,
            hidden: 0,
            flow: false,
            accesses: 0,
            reads: [NO_READ; 4],
            locked: None,
            untraced: false,
            resume: None,
        }
    }
}

/// Why an instruction or an exception could not be completed.
#[derive(Clone, Copy, Debug)]
enum Fault {
    /// An operand cycle ended with a bus error.
    Data {
        /// The address of the cycle, with all 32 bits.
        address: u32,
        fc: FunctionCode,
        /// How many bytes of the operand were still to be transferred.
        bytes: u8,
        write: bool,
        /// For a write: the bytes still to be written, right justified.
        data: u32,
    },
    /// A word of the instruction stream was used whose prefetch had ended
    /// with a bus error.
    Stream { address: u32 },
    /// An instruction was to be prefetched from an odd address.
    OddTarget { address: u32 },
}

type Step<T = ()> = Result<T, Fault>;

impl Unit {
    pub const fn new() -> Self {
        Self {
            other_ssp: 0,
            vbr: 0,
            sfc: 0,
            dfc: 0,
            caar: 0,
            cache: Cache::new(),
            irb: 0,
            invalid: 0,
            holding: None,
            resume: None,
            work: Work::new(),
        }
    }

    pub fn save_state(&self, w: &mut Writer) {
        let Self {
            other_ssp,
            vbr,
            sfc,
            dfc,
            caar,
            cache,
            irb,
            invalid,
            holding,
            resume,
            // Between two steps it is always the same.
            work: _,
        } = self;
        w.u32(*other_ssp);
        w.u32(*vbr);
        w.u8(*sfc);
        w.u8(*dfc);
        w.u32(*caar);
        cache.save_state(w);
        w.u16(*irb);
        w.u8(*invalid);
        w.bool(holding.is_some());
        if let Some(Holding {
            address,
            supervisor,
            long,
        }) = holding
        {
            w.u32(*address);
            w.bool(*supervisor);
            w.u32(*long);
        }
        w.bool(resume.is_some());
        if let Some(Resume {
            completed,
            reads,
            repaired,
            words,
        }) = resume
        {
            w.u16(*completed);
            for (access, value) in reads {
                w.u16(*access);
                w.u32(*value);
            }
            w.bool(repaired.is_some());
            if let Some((bytes, data)) = repaired {
                w.u8(*bytes);
                w.u32(*data);
            }
            for word in words {
                w.bool(word.is_some());
                if let Some((address, word)) = word {
                    w.u32(*address);
                    w.u16(*word);
                }
            }
        }
    }

    pub fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            other_ssp,
            vbr,
            sfc,
            dfc,
            caar,
            cache,
            irb,
            invalid,
            holding,
            resume,
            work,
        } = self;
        *other_ssp = r.u32()?;
        *vbr = r.u32()?;
        *sfc = r.u8()?;
        *dfc = r.u8()?;
        ensure(*sfc <= 7 && *dfc <= 7, "there is no function code above 7")?;
        *caar = r.u32()?;
        cache.load_state(r)?;
        *irb = r.u16()?;
        *invalid = r.u8()?;
        ensure(*invalid <= 7, "the pipe has three stages")?;
        *holding = None;
        if r.bool()? {
            let address = r.u32()?;
            ensure(
                address & 3 == 0,
                "the cache holding register has a long word at an address not divisible by four",
            )?;
            *holding = Some(Holding {
                address,
                supervisor: r.bool()?,
                long: r.u32()?,
            });
        }
        *resume = None;
        if r.bool()? {
            let completed = r.u16()?;
            let mut reads = [NO_READ; 4];
            for read in &mut reads {
                *read = (r.u16()?, r.u32()?);
            }
            let mut repaired = None;
            if r.bool()? {
                let bytes = r.u8()?;
                ensure(
                    (1..=4).contains(&bytes),
                    "an operand cycle has one to four bytes",
                )?;
                repaired = Some((bytes, r.u32()?));
            }
            let mut words = [None; 2];
            for word in &mut words {
                if r.bool()? {
                    *word = Some((r.u32()?, r.u16()?));
                }
            }
            *resume = Some(Resume {
                completed,
                reads,
                repaired,
                words,
            });
        }
        *work = Work::new();
        Ok(())
    }
}

/// The registers only the MC68EC020 has. On an MC68000 they read as zero and
/// do nothing.
impl Cpu {
    /// The vector base register.
    #[must_use]
    pub const fn vbr(&self) -> u32 {
        self.ec.vbr
    }

    /// Sets the vector base register.
    pub const fn set_vbr(&mut self, value: u32) {
        self.ec.vbr = value;
    }

    /// The source and the destination function code register, for MOVES.
    #[must_use]
    pub const fn alternate_function_codes(&self) -> (u8, u8) {
        (self.ec.sfc, self.ec.dfc)
    }

    /// The interrupt stack pointer: the supervisor stack pointer while the M
    /// bit is clear.
    #[must_use]
    pub const fn isp(&self) -> u32 {
        if self.sr & sr::M == 0 {
            self.ssp()
        } else {
            self.ec.other_ssp
        }
    }

    /// Sets the interrupt stack pointer.
    pub const fn set_isp(&mut self, value: u32) {
        if self.sr & sr::M == 0 {
            self.set_ssp(value);
        } else {
            self.ec.other_ssp = value;
        }
    }

    /// The master stack pointer: the supervisor stack pointer while the M bit
    /// is set.
    #[must_use]
    pub const fn msp(&self) -> u32 {
        if self.sr & sr::M == 0 {
            self.ec.other_ssp
        } else {
            self.ssp()
        }
    }

    /// Sets the master stack pointer.
    pub const fn set_msp(&mut self, value: u32) {
        if self.sr & sr::M == 0 {
            self.ec.other_ssp = value;
        } else {
            self.set_ssp(value);
        }
    }

    /// The cache control register as MOVEC reads it.
    #[must_use]
    pub const fn cacr(&self) -> u32 {
        self.ec.cache.control() as u32
    }

    /// The cache address register.
    #[must_use]
    pub const fn caar(&self) -> u32 {
        self.ec.caar
    }

    /// Entry `index` (0 to 63) of the instruction cache, if it is valid: the
    /// address of its long word, whether it is from supervisor program space,
    /// and the long word.
    #[must_use]
    pub const fn cache_entry(&self, index: usize) -> Option<(u32, bool, u32)> {
        self.ec.cache.entry(index)
    }

    /// The M bit is about to change: the two supervisor stack pointers trade
    /// places.
    pub(super) const fn switch_supervisor_stack(&mut self) {
        let other = self.ec.other_ssp;
        self.ec.other_ssp = self.ssp();
        self.set_ssp(other);
    }
}

/// The registers an instruction can change, as they were before it.
struct Snapshot {
    d: [u32; 8],
    a: [u32; 8],
    inactive_sp: u32,
    other_ssp: u32,
    pc: u32,
    sr: u16,
}

impl Cpu {
    // ----- running -----------------------------------------------------

    /// [`Cpu::step`] for the MC68EC020.
    #[inline(never)]
    pub(super) fn step_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        if self.state == State::Halted {
            self.idle(bus, WAITING_STEP_CLOCKS);
            return self.clocks;
        }
        self.ec.work = Work::new();
        self.ec.work.start = self.pc;

        // An instruction that goes on after a bus error is in the middle of
        // its execution: no interrupt comes between RTE and it.
        self.ec.work.resume = self.ec.resume.take();
        if self.ec.work.resume.is_none() {
            // UM20 6.1.9: the same rules as for the MC68000: a level above
            // the mask, or a change to level 7.
            let level = bus.interrupt_level() & 7;
            let rises_to_7 = level == 7 && self.last_interrupt_level != 7;
            self.last_interrupt_level = level;
            if level > self.interrupt_mask() || rises_to_7 {
                let before = self.snapshot();
                if let Err(fault) = self.interrupt_ec020(bus, level) {
                    self.bus_fault(bus, fault, &before, false);
                }
                return self.end_step(bus);
            }
            if self.state == State::Stopped {
                self.idle(bus, WAITING_STEP_CLOCKS);
                return self.end_step(bus);
            }
        }

        // UM20 6.1.7: "The state of these bits when an instruction begins
        // execution determines whether the instruction generates a trace
        // exception after the instruction completes."
        let tracing = self.sr & (sr::T | sr::T0);
        let start = self.pc;
        let before = self.snapshot();
        match self.instruction(bus) {
            Err(fault) => self.bus_fault(bus, fault, &before, true),
            Ok(()) => {
                // UNDOCUMENTED: T1 and T0 both set is "undefined, reserved"
                // (UM20 Table 6-2). Here it traces every instruction, as T1
                // alone does.
                let trace = !self.ec.work.untraced
                    && (tracing & sr::T != 0 || (tracing != 0 && self.ec.work.flow));
                if trace {
                    // A traced RTE from a long bus fault frame: the trace
                    // handler runs in between, and the interrupted
                    // instruction then starts afresh.
                    self.ec.resume = None;
                    let before = self.snapshot();
                    let result = self.six_word_exception(
                        bus,
                        vector::TRACE,
                        start,
                        timing::exception::TRACE,
                    );
                    if let Err(fault) = result {
                        self.bus_fault(bus, fault, &before, false);
                    }
                }
            }
        }
        self.end_step(bus)
    }

    /// Spends what is left of the internal time and clears what belongs to
    /// the step.
    fn end_step<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.settle(bus);
        self.ec.work = Work::new();
        if self.clocks == 0 {
            // A step always takes some time; see `Cpu::group_0`.
            self.idle(bus, WAITING_STEP_CLOCKS);
        }
        self.clocks
    }

    const fn snapshot(&self) -> Snapshot {
        Snapshot {
            d: self.d,
            a: self.a,
            inactive_sp: self.inactive_sp,
            other_ssp: self.ec.other_ssp,
            pc: self.pc,
            sr: self.sr,
        }
    }

    const fn restore(&mut self, before: &Snapshot) {
        self.d = before.d;
        self.a = before.a;
        self.inactive_sp = before.inactive_sp;
        self.ec.other_ssp = before.other_ssp;
        self.pc = before.pc;
        self.sr = before.sr;
    }

    // ----- time ----------------------------------------------------------

    /// Adds to the internal time of the instruction.
    const fn internal(&mut self, clocks: u32) {
        self.ec.work.internal += clocks;
    }

    /// Spends the internal time, less what prefetch cycles have hidden.
    fn settle<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        let work = &mut self.ec.work;
        let clocks = work.internal.saturating_sub(work.hidden);
        work.internal = 0;
        work.hidden = 0;
        self.idle(bus, clocks);
    }

    // ----- the instruction stream ----------------------------------------

    /// The word of the instruction stream at `address`, which is even: from
    /// the cache holding register, the cache or the bus.
    fn prefetch_word<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
    ) -> Result<u16, BusError> {
        if let Some(resume) = self.ec.work.resume {
            for (at, word) in resume.words.into_iter().flatten() {
                if at == address {
                    return Ok(word);
                }
            }
        }
        let supervisor = self.is_supervisor();
        let aligned = address & !3;
        let long = match self.ec.holding {
            Some(held) if held.address == aligned && held.supervisor == supervisor => held.long,
            _ => {
                let long = match self.ec.cache.lookup(aligned, supervisor) {
                    Some(long) => long,
                    None => match self.prefetch_cycles(bus, aligned) {
                        Ok(long) => {
                            self.ec.cache.fill(aligned, supervisor, long);
                            long
                        }
                        Err(BusError) => {
                            self.ec.cache.fault(aligned, supervisor);
                            return Err(BusError);
                        }
                    },
                };
                self.ec.holding = Some(Holding {
                    address: aligned,
                    supervisor,
                    long,
                });
                long
            }
        };
        Ok(if address & 2 == 0 {
            (long >> 16) as u16
        } else {
            long as u16
        })
    }

    /// Reads an aligned long word of the instruction stream from the bus.
    fn prefetch_cycles<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
    ) -> Result<u32, BusError> {
        let fc = self.program_space();
        let mut done = 0;
        let mut long = 0;
        while done < 4 {
            let at = address + done;
            self.clocks += CYCLE;
            self.ec.work.hidden += CYCLE;
            let (port, data) = bus.read_sized(at & ADDRESS_BUS, 4 - done, fc)?;
            done += gather(port, at, 4 - done, data, &mut long);
        }
        Ok(long)
    }

    /// Uses the next word of the instruction.
    fn word<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u16> {
        let address = self.pc;
        let word = if self.ec.work.held != 0 {
            // The pipe moves up. (Bit 0 of `invalid`, the operation word, is
            // dealt with before the instruction starts.)
            let word = self.irc;
            let invalid = self.ec.invalid & 2 != 0;
            self.irc = self.ec.irb;
            self.ec.invalid = (self.ec.invalid >> 1) & 2;
            self.ec.work.held -= 1;
            if invalid {
                return Err(Fault::Stream { address });
            }
            word
        } else {
            self.prefetch_word(bus, address)
                .map_err(|BusError| Fault::Stream { address })?
        };
        self.pc = address.wrapping_add(2);
        Ok(word)
    }

    /// Uses the next two words of the instruction as a long word.
    fn long<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Step<u32> {
        let high = self.word(bus)?;
        let low = self.word(bus)?;
        Ok(u32::from(high) << 16 | u32::from(low))
    }

    /// The end of an instruction that goes on with the next one: fills the
    /// pipe.
    fn finish_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        let held = usize::from(self.ec.work.held);
        let mut pipe = [self.irc, self.ec.irb, 0];
        let mut invalid = (self.ec.invalid >> 1) & ((1 << held) - 1);
        for (stage, word) in pipe.iter_mut().enumerate().skip(held) {
            // After a failed prefetch the next one is not tried: it can only
            // be wanted if the program gets past the failed one, and then
            // the pipe has been filled anew.
            let address = self.pc.wrapping_add(2 * stage as u32);
            *word = match invalid {
                0 => self.prefetch_word(bus, address),
                _ => Err(BusError),
            }
            .unwrap_or_else(|BusError| {
                invalid |= 1 << stage;
                0
            });
        }
        [self.ir, self.irc, self.ec.irb] = pipe;
        self.ec.invalid = invalid;
        self.ec.work.held = 2;
    }

    /// Goes on at `target`: empties the pipe and fills it there.
    ///
    /// UNDOCUMENTED: whether the long word in the cache holding register can
    /// still be used after a change of flow. Here it cannot: every change of
    /// flow asks the cache, and then the bus.
    fn jump_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B, target: u32) -> Step {
        // UM20 6.1.3: "An address error exception occurs when the processor
        // attempts to prefetch an instruction from an odd address."
        if target & 1 != 0 {
            return Err(Fault::OddTarget { address: target });
        }
        self.pc = target;
        self.refill(bus);
        Ok(())
    }

    /// Empties the pipe and fills it from the program counter, with the
    /// privilege that the status register has now.
    fn refill<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        self.ec.work.flow = true;
        self.ec.work.held = 0;
        self.ec.invalid = 0;
        self.ec.holding = None;
        // The first long word: nothing is hidden behind internal time.
        let hidden = self.ec.work.hidden;
        let _ = self.prefetch_word(bus, self.pc);
        self.ec.work.hidden = hidden;
        self.finish_ec020(bus);
    }

    // ----- operands --------------------------------------------------------

    /// Reads an operand of `bytes` (1 to 4) bytes, right justified.
    ///
    /// UM20 5.2: data can be at any address. The bus cycles follow from the
    /// address and from the width of the port that answers each of them.
    fn read<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
    ) -> Step<u32> {
        let access = self.ec.work.accesses;
        let place = usize::from(access) % 4;
        // A read that was completed before a bus error.
        if let Some(resume) = self.ec.work.resume
            && access < resume.completed
            && resume.reads[place].0 == access
        {
            self.ec.work.reads[place] = resume.reads[place];
            self.ec.work.accesses = access.wrapping_add(1);
            return Ok(resume.reads[place].1);
        }
        // Software can have supplied the last part of the operand.
        let supplied = match self.ec.work.resume {
            Some(Resume {
                completed,
                repaired: Some((length, data)),
                ..
            }) if completed == access && u32::from(length) <= bytes => {
                Some((u32::from(length), data))
            }
            _ => None,
        };
        let mut value = 0;
        let mut done = 0;
        while done < bytes {
            let left = bytes - done;
            if let Some((length, data)) = supplied
                && left <= length
            {
                append(&mut value, left, data);
                break;
            }
            let at = address.wrapping_add(done);
            self.clocks += CYCLE;
            match bus.read_sized(at & ADDRESS_BUS, left, fc) {
                Ok((port, data)) => done += gather(port, at, left, data, &mut value),
                Err(BusError) => {
                    return Err(Fault::Data {
                        address: at,
                        fc,
                        bytes: left as u8,
                        write: false,
                        data: 0,
                    });
                }
            }
        }
        self.ec.work.reads[place] = (access, value);
        self.ec.work.accesses = access.wrapping_add(1);
        Ok(value)
    }

    /// Writes an operand of `bytes` (1 to 4) bytes.
    fn write<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
        value: u32,
    ) -> Step {
        let access = self.ec.work.accesses;
        let made = self.ec.work.resume.is_some_and(|resume| {
            access < resume.completed || (access == resume.completed && resume.repaired.is_some())
        });
        if !made {
            self.write_cycles(bus, address, bytes, fc, value)?;
        }
        self.ec.work.accesses = access.wrapping_add(1);
        Ok(())
    }

    fn write_cycles<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
        value: u32,
    ) -> Step {
        let mut done = 0;
        while done < bytes {
            let left = bytes - done;
            let at = address.wrapping_add(done);
            self.clocks += CYCLE;
            match bus.write_sized(at & ADDRESS_BUS, left, fc, spread(at, left, value)) {
                Ok(port) => done += port.transferred(at, left),
                Err(BusError) => {
                    return Err(Fault::Data {
                        address: at,
                        fc,
                        bytes: left as u8,
                        write: true,
                        data: value & mask(left),
                    });
                }
            }
        }
        Ok(())
    }

    /// Writes below the active stack pointer and moves it.
    fn push<B: Bus + ?Sized>(&mut self, bus: &mut B, bytes: u32, value: u32) -> Step {
        self.a[7] = self.a[7].wrapping_sub(bytes);
        let fc = self.data_space();
        self.write(bus, self.a[7], bytes, fc, value)
    }

    fn pop<B: Bus + ?Sized>(&mut self, bus: &mut B, bytes: u32) -> Step<u32> {
        let fc = self.data_space();
        let value = self.read(bus, self.a[7], bytes, fc)?;
        self.a[7] = self.a[7].wrapping_add(bytes);
        Ok(value)
    }
}

/// The low `bytes` (1 to 4) bytes.
const fn mask(bytes: u32) -> u32 {
    u32::MAX >> (32 - 8 * bytes)
}

/// Appends the low `bytes` bytes of `data` to `value`.
const fn append(value: &mut u32, bytes: u32, data: u32) {
    *value = ((*value as u64) << (8 * bytes)) as u32 | data & mask(bytes);
}

/// Takes out of the data lines what a read cycle for `bytes` bytes at
/// `address` brought, appends it to `value`, and says how many bytes that
/// was.
const fn gather(port: Port, address: u32, bytes: u32, data: u32, value: &mut u32) -> u32 {
    let count = port.transferred(address, bytes);
    let first = address & (port.bytes() - 1);
    append(value, count, data >> (32 - 8 * (first + count)));
    count
}

/// The data lines of a write cycle (UM20 Table 5-5): the first byte of the
/// low `bytes` bytes of `value` goes where a 32-bit, a 16-bit and an 8-bit
/// port at `address` look for it, and the bytes after it behind it.
const fn spread(address: u32, bytes: u32, value: u32) -> u32 {
    // The operand's first byte at D31-D24.
    let left = value << (32 - 8 * bytes);
    match address & 3 {
        0 => left,
        1 => left & 0xFF00_0000 | left >> 8,
        2 => left & 0xFFFF_0000 | left >> 16,
        _ => left & 0xFF00_0000 | (left & 0xFF00_0000) >> 8 | left >> 24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::InterruptAck;
    use crate::cpu::Model;

    /// 64 KiB of RAM everywhere, with a bus error now and then.
    struct Memory {
        ram: Vec<u8>,
        cycles: u32,
    }

    impl Memory {
        fn at(&mut self, address: u32) -> &mut u8 {
            &mut self.ram[address as usize % 0x1_0000]
        }
    }

    impl Bus for Memory {
        fn read_byte(&mut self, address: u32, _: FunctionCode) -> Result<u8, BusError> {
            Ok(*self.at(address))
        }
        fn read_word(&mut self, address: u32, _: FunctionCode) -> Result<u16, BusError> {
            self.cycles += 1;
            if self.cycles.is_multiple_of(301) {
                return Err(BusError);
            }
            Ok(u16::from_be_bytes([
                *self.at(address),
                *self.at(address + 1),
            ]))
        }
        fn write_byte(&mut self, address: u32, _: FunctionCode, data: u8) -> Result<(), BusError> {
            *self.at(address) = data;
            Ok(())
        }
        fn write_word(&mut self, address: u32, _: FunctionCode, data: u16) -> Result<(), BusError> {
            [*self.at(address), *self.at(address + 1)] = data.to_be_bytes();
            Ok(())
        }
        fn idle(&mut self, _: u32) {}
        fn interrupt_level(&mut self) -> u8 {
            0
        }
        fn acknowledge_interrupt(&mut self, _: u8) -> InterruptAck {
            InterruptAck::Autovector
        }
        fn reset_devices(&mut self) {}
    }

    fn save(cpu: &Cpu) -> Vec<u8> {
        let mut w = Writer::with_capacity(0);
        cpu.save_state(&mut w);
        w.into_bytes()
    }

    /// After every step of a program full of surprises the processor comes
    /// back from its saved state as it was, also in the middle of an
    /// instruction that a bus error interrupted.
    #[test]
    fn the_state_of_every_step_comes_back() {
        let mut memory = Memory {
            ram: vec![0; 0x1_0000],
            cycles: 0,
        };
        let mut seed = 0x1357_9BDFu32;
        for byte in &mut memory.ram {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            *byte = (seed >> 16) as u8;
        }
        // Every vector leads to an RTE.
        for vector in 0..256u32 {
            for (n, byte) in 0x8000u32.to_be_bytes().into_iter().enumerate() {
                *memory.at(vector * 4 + n as u32) = byte;
            }
        }
        [*memory.at(0x8000), *memory.at(0x8001)] = [0x4E, 0x73];
        let mut cpu = Cpu::with_model(Model::Mc68ec020);
        cpu.reset(&mut memory);
        cpu.ec.cache.set_control(1, 0);
        let mut resumed = 0;
        for n in 0..20_000u32 {
            if n.is_multiple_of(50) {
                // Somewhere else, running again if it has halted, and with a
                // stack in order.
                cpu.state = State::Running;
                cpu.set_sr(0x2000 | (n as u16 & 0x1000));
                cpu.set_a(7, 0xF000);
                let mut work = Work::new();
                work.start = cpu.pc;
                cpu.ec.work = work;
                let _ = cpu.jump_ec020(&mut memory, 0x400 + n * 2 % 0x7000);
                cpu.end_step(&mut memory);
                for register in 0..7 {
                    cpu.set_a(register, 0x9000 + n % 64);
                }
            }
            cpu.step(&mut memory);
            resumed += u32::from(cpu.ec.resume.is_some());
            let state = save(&cpu);
            let mut back = Cpu::new();
            let mut reader = Reader::new(&state, 2);
            back.load_state(&mut reader).expect("a good state");
            reader.end().expect("all of it");
            assert!(back == cpu, "step {n}");
        }
        assert!(resumed > 10, "{resumed}");
    }

    #[test]
    fn a_damaged_state_is_refused() {
        let cpu = Cpu::with_model(Model::Mc68ec020);
        let state = save(&cpu);
        for length in 0..state.len() {
            let mut back = Cpu::new();
            let result = back.load_state(&mut Reader::new(&state[..length], 2));
            assert!(result.is_err(), "{length} of {} bytes", state.len());
        }
        for place in 0..state.len() {
            for value in [0xFF, 0x80, 0x07] {
                let mut state = state.clone();
                state[place] = value;
                // Refused, or a state that the processor can run from.
                let mut back = Cpu::new();
                if back.load_state(&mut Reader::new(&state, 2)).is_ok() {
                    let mut memory = Memory {
                        ram: vec![0; 0x1_0000],
                        cycles: 0,
                    };
                    for _ in 0..3 {
                        back.step(&mut memory);
                    }
                }
            }
        }
    }

    /// The first version of the section has an MC68000 without a model byte.
    #[test]
    fn a_state_of_version_1_is_an_mc68000() {
        let cpu = Cpu::new();
        let mut state = save(&cpu);
        assert_eq!(state.pop(), Some(0), "the model is last");
        let mut back = Cpu::with_model(Model::Mc68ec020);
        back.load_state(&mut Reader::new(&state, 1)).expect("good");
        assert!(back == cpu);
    }

    /// Every width of port and every address: what goes out comes back.
    #[test]
    fn data_lines() {
        for port in [Port::Long, Port::Word, Port::Byte] {
            for address in 0..4u32 {
                for bytes in 1..=4u32 {
                    let value = 0x1234_5678 & mask(bytes);
                    let lines = spread(address, bytes, value);
                    let mut back = 0;
                    let count = gather(port, address, bytes, lines, &mut back);
                    assert_eq!(count, port.transferred(address, bytes));
                    assert_eq!(back, value >> (8 * (bytes - count)), "{port:?}");
                }
            }
        }
    }
}
