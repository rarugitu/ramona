//! Shared tools of the processor tests: a RAM-backed bus that records every
//! bus cycle, a small encoder for MC68000 instructions, and a machine that
//! puts the two together with a processor.
//!
//! The submodule `ec020` has the same for the MC68EC020.
//!
//! The encoder is written from the instruction format diagrams of the
//! Programmer's Reference Manual (PRM sections 4, 6 and 8) and shares no code
//! with the processor's decoder, so that a slip in one shows up against the
//! other.

#![allow(dead_code)]

pub mod ec020;

use ramona_core::bus::{Bus, BusError, FunctionCode, InterruptAck};
use ramona_core::cpu::Cpu;

// ----- the bus ------------------------------------------------------------

/// The size of the test memory: 64 KiB.
pub const RAM_SIZE: u32 = 0x1_0000;

/// One event on the bus, in the order the processor caused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// A read cycle. A byte value is in the low half of `value`.
    Read {
        address: u32,
        fc: FunctionCode,
        byte: bool,
        value: u16,
    },
    /// A write cycle.
    Write {
        address: u32,
        fc: FunctionCode,
        byte: bool,
        value: u16,
    },
    /// Clock periods without a bus cycle.
    Idle(u32),
    /// An interrupt acknowledge cycle for this level.
    Acknowledge(u8),
    /// The RESET instruction.
    Reset,
}

/// 64 KiB of RAM at the bottom of the address space, seen again at the top
/// ($FF0000-$FFFFFF) so that sign-extended short addresses can be tested.
/// Everything between answers with a bus error, and so does any range in
/// `faulty`.
#[derive(Clone)]
pub struct TestBus {
    pub ram: Vec<u8>,
    pub log: Vec<Access>,
    /// The interrupt request level the processor sees.
    pub level: u8,
    /// The answer to an interrupt acknowledge cycle.
    pub ack: InterruptAck,
    /// Address ranges, start inclusive and end exclusive, that give a bus
    /// error.
    pub faulty: Vec<(u32, u32)>,
}

impl TestBus {
    pub fn new() -> Self {
        Self {
            ram: vec![0; RAM_SIZE as usize],
            log: Vec::new(),
            level: 0,
            ack: InterruptAck::Autovector,
            faulty: Vec::new(),
        }
    }

    fn index(&self, address: u32) -> Result<usize, BusError> {
        assert!(
            address <= 0x00FF_FFFF,
            "address {address:#X} is wider than the address bus"
        );
        if self
            .faulty
            .iter()
            .any(|&(start, end)| (start..end).contains(&address))
        {
            return Err(BusError);
        }
        if !(RAM_SIZE..0x00FF_0000).contains(&address) {
            Ok((address & (RAM_SIZE - 1)) as usize)
        } else {
            Err(BusError)
        }
    }

    pub fn byte(&self, address: u32) -> u8 {
        self.ram[(address & (RAM_SIZE - 1)) as usize]
    }

    pub fn word(&self, address: u32) -> u16 {
        u16::from(self.byte(address)) << 8 | u16::from(self.byte(address + 1))
    }

    pub fn long(&self, address: u32) -> u32 {
        u32::from(self.word(address)) << 16 | u32::from(self.word(address + 2))
    }

    pub fn set_byte(&mut self, address: u32, value: u8) {
        self.ram[(address & (RAM_SIZE - 1)) as usize] = value;
    }

    pub fn set_word(&mut self, address: u32, value: u16) {
        self.set_byte(address, (value >> 8) as u8);
        self.set_byte(address + 1, value as u8);
    }

    pub fn set_long(&mut self, address: u32, value: u32) {
        self.set_word(address, (value >> 16) as u16);
        self.set_word(address + 2, value as u16);
    }

    pub fn set_words(&mut self, address: u32, words: &[u16]) {
        for (index, &word) in words.iter().enumerate() {
            self.set_word(address + 2 * index as u32, word);
        }
    }

    /// Number of read cycles in the log, interrupt acknowledge included (the
    /// manual's tables count it as a read).
    pub fn reads(&self) -> u32 {
        self.log
            .iter()
            .filter(|a| matches!(a, Access::Read { .. } | Access::Acknowledge(_)))
            .count() as u32
    }

    /// Number of write cycles in the log.
    pub fn writes(&self) -> u32 {
        self.log
            .iter()
            .filter(|a| matches!(a, Access::Write { .. }))
            .count() as u32
    }

    /// Clock periods without a bus cycle in the log.
    pub fn idle_clocks(&self) -> u32 {
        self.log
            .iter()
            .map(|a| if let Access::Idle(n) = a { *n } else { 0 })
            .sum()
    }

    /// The bus cycles of the log without the idle time, as short tuples:
    /// ('r' or 'w', address, value).
    pub fn cycles(&self) -> Vec<(char, u32, u16)> {
        self.log
            .iter()
            .filter_map(|a| match *a {
                Access::Read { address, value, .. } => Some(('r', address, value)),
                Access::Write { address, value, .. } => Some(('w', address, value)),
                _ => None,
            })
            .collect()
    }
}

impl Bus for TestBus {
    fn read_byte(&mut self, address: u32, fc: FunctionCode) -> Result<u8, BusError> {
        let value = self.index(address).map(|i| self.ram[i]);
        let logged = u16::from(value.unwrap_or(0));
        self.log.push(Access::Read {
            address,
            fc,
            byte: true,
            value: logged,
        });
        value
    }

    fn read_word(&mut self, address: u32, fc: FunctionCode) -> Result<u16, BusError> {
        assert!(address & 1 == 0, "word read at odd address {address:#X}");
        let value = self
            .index(address)
            .map(|i| u16::from(self.ram[i]) << 8 | u16::from(self.ram[i + 1]));
        self.log.push(Access::Read {
            address,
            fc,
            byte: false,
            value: value.unwrap_or(0),
        });
        value
    }

    fn write_byte(&mut self, address: u32, fc: FunctionCode, value: u8) -> Result<(), BusError> {
        self.log.push(Access::Write {
            address,
            fc,
            byte: true,
            value: u16::from(value),
        });
        let index = self.index(address)?;
        self.ram[index] = value;
        Ok(())
    }

    fn write_word(&mut self, address: u32, fc: FunctionCode, value: u16) -> Result<(), BusError> {
        assert!(address & 1 == 0, "word write at odd address {address:#X}");
        self.log.push(Access::Write {
            address,
            fc,
            byte: false,
            value,
        });
        let index = self.index(address)?;
        self.ram[index] = (value >> 8) as u8;
        self.ram[index + 1] = value as u8;
        Ok(())
    }

    fn idle(&mut self, clocks: u32) {
        self.log.push(Access::Idle(clocks));
    }

    fn interrupt_level(&mut self) -> u8 {
        self.level
    }

    fn acknowledge_interrupt(&mut self, level: u8) -> InterruptAck {
        self.log.push(Access::Acknowledge(level));
        self.ack
    }

    fn reset_devices(&mut self) {
        self.log.push(Access::Reset);
    }
}

// ----- the machine ----------------------------------------------------------

/// Where test programs are loaded.
pub const PROGRAM: u32 = 0x1000;
/// The initial supervisor stack pointer.
pub const SSP: u32 = 0x8000;
/// The user stack pointer the machine starts with.
pub const USP: u32 = 0x7000;
/// A free area for operands.
pub const DATA: u32 = 0x6000;

/// The address the test vector table gives for vector `n`. The memory there
/// is filled with NOP instructions.
pub const fn handler(vector: u32) -> u32 {
    0x4000 + vector * 8
}

/// A processor with a test bus, reset and ready at [`PROGRAM`].
pub struct Machine {
    pub cpu: Cpu,
    pub bus: TestBus,
}

impl Machine {
    /// Loads `program` at [`PROGRAM`], fills the vector table so that every
    /// vector has its own [`handler`], and resets the processor. The log is
    /// empty afterwards. The processor is in supervisor mode with the
    /// interrupt mask at 7, as a reset leaves it.
    pub fn new(program: &[u16]) -> Self {
        let mut bus = TestBus::new();
        for vector in 2..256 {
            bus.set_long(vector * 4, handler(vector));
        }
        for address in (handler(0)..handler(256)).step_by(2) {
            bus.set_word(address, 0x4E71);
        }
        bus.set_long(0, SSP);
        bus.set_long(4, PROGRAM);
        bus.set_words(PROGRAM, program);
        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.set_usp(USP);
        bus.log.clear();
        Self { cpu, bus }
    }

    /// As [`Machine::new`], then into user mode with the interrupt mask at 0.
    pub fn user(program: &[u16]) -> Self {
        let mut machine = Self::new(program);
        machine.cpu.set_sr(0);
        machine
    }

    /// One step; returns its clock periods.
    pub fn step(&mut self) -> u32 {
        self.cpu.step(&mut self.bus)
    }

    /// Clears the log and makes one step.
    pub fn step_logged(&mut self) -> u32 {
        self.bus.log.clear();
        self.step()
    }

    pub fn steps(&mut self, count: usize) {
        for _ in 0..count {
            self.step();
        }
    }

    /// The condition codes as a string of the set ones, in the order XNZVC.
    pub fn flags(&self) -> String {
        let ccr = self.cpu.ccr();
        "CVZNX"
            .chars()
            .enumerate()
            .filter(|&(bit, _)| ccr & (1 << bit) != 0)
            .map(|(_, c)| c)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }
}

/// Condition code bits.
pub const C: u8 = 0x01;
pub const V: u8 = 0x02;
pub const Z: u8 = 0x04;
pub const N: u8 = 0x08;
pub const X: u8 = 0x10;

// ----- a deterministic random number generator -------------------------------

/// xorshift64, for the property tests.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as u32
    }

    /// A value that is often one of the edges of the three operand sizes.
    pub fn operand(&mut self) -> u32 {
        const EDGES: [u32; 16] = [
            0,
            1,
            2,
            0x7F,
            0x80,
            0x81,
            0xFF,
            0x100,
            0x7FFF,
            0x8000,
            0xFFFF,
            0x1_0000,
            0x7FFF_FFFF,
            0x8000_0000,
            0x8000_0001,
            0xFFFF_FFFF,
        ];
        let roll = self.next();
        if roll & 3 == 0 {
            EDGES[((roll >> 2) & 15) as usize]
        } else {
            self.next()
        }
    }
}

// ----- the encoder ----------------------------------------------------------

/// Operand sizes, with the standard size field: 00 byte, 01 word, 10 long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sz {
    B,
    W,
    L,
}

pub const SIZES: [Sz; 3] = [Sz::B, Sz::W, Sz::L];

impl Sz {
    pub const fn field(self) -> u16 {
        match self {
            Sz::B => 0,
            Sz::W => 1,
            Sz::L => 2,
        }
    }

    pub const fn bytes(self) -> u32 {
        match self {
            Sz::B => 1,
            Sz::W => 2,
            Sz::L => 4,
        }
    }

    pub const fn bits(self) -> u32 {
        self.bytes() * 8
    }

    pub const fn mask(self) -> u32 {
        match self {
            Sz::B => 0xFF,
            Sz::W => 0xFFFF,
            Sz::L => 0xFFFF_FFFF,
        }
    }

    pub const fn msb(self) -> u32 {
        1 << (self.bits() - 1)
    }
}

/// An index register of the brief extension word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xn {
    /// Dn, sign-extended word.
    Dw(u16),
    /// Dn, long.
    Dl(u16),
    /// An, sign-extended word.
    Aw(u16),
    /// An, long.
    Al(u16),
}

/// An effective address (PRM 2.2), with its extension data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ea {
    D(u16),
    A(u16),
    Ind(u16),
    Inc(u16),
    Dec(u16),
    Disp(u16, i16),
    Idx(u16, Xn, i8),
    AbsW(u16),
    AbsL(u32),
    PcDisp(i16),
    PcIdx(Xn, i8),
    Imm(u32),
}

/// PRM Figure 2-3 (a): D/A in bit 15, register in bits 14-12, W/L in bit 11,
/// displacement in bits 7-0.
fn brief(xn: Xn, displacement: i8) -> u16 {
    let (da, reg, wl) = match xn {
        Xn::Dw(r) => (0, r, 0),
        Xn::Dl(r) => (0, r, 1),
        Xn::Aw(r) => (1, r, 0),
        Xn::Al(r) => (1, r, 1),
    };
    da << 15 | reg << 12 | wl << 11 | u16::from(displacement as u8)
}

impl Ea {
    /// The mode field (bits 5-3) and register field (bits 2-0).
    pub fn field(self) -> u16 {
        match self {
            Ea::D(r) => r,
            Ea::A(r) => 0o10 | r,
            Ea::Ind(r) => 0o20 | r,
            Ea::Inc(r) => 0o30 | r,
            Ea::Dec(r) => 0o40 | r,
            Ea::Disp(r, _) => 0o50 | r,
            Ea::Idx(r, _, _) => 0o60 | r,
            Ea::AbsW(_) => 0o70,
            Ea::AbsL(_) => 0o71,
            Ea::PcDisp(_) => 0o72,
            Ea::PcIdx(_, _) => 0o73,
            Ea::Imm(_) => 0o74,
        }
    }

    /// The same two fields swapped, as the destination of MOVE has them:
    /// register in bits 11-9, mode in bits 8-6.
    pub fn move_destination_field(self) -> u16 {
        let field = self.field();
        (field & 7) << 9 | (field >> 3) << 6
    }

    /// The extension words.
    pub fn extension(self, size: Sz) -> Vec<u16> {
        match self {
            Ea::Disp(_, d) | Ea::PcDisp(d) => vec![d as u16],
            Ea::Idx(_, xn, d) | Ea::PcIdx(xn, d) => vec![brief(xn, d)],
            Ea::AbsW(a) => vec![a],
            Ea::AbsL(a) => vec![(a >> 16) as u16, a as u16],
            Ea::Imm(v) => immediate(size, v),
            _ => Vec::new(),
        }
    }

    pub fn is_register(self) -> bool {
        matches!(self, Ea::D(_) | Ea::A(_))
    }
}

/// Immediate data (PRM Table 2-3).
pub fn immediate(size: Sz, value: u32) -> Vec<u16> {
    match size {
        Sz::B => vec![(value & 0xFF) as u16],
        Sz::W => vec![value as u16],
        Sz::L => vec![(value >> 16) as u16, value as u16],
    }
}

/// An operation word with an effective address in bits 5-0, and its
/// extension words.
fn with_ea(base: u16, ea: Ea, size: Sz) -> Vec<u16> {
    let mut words = vec![base | ea.field()];
    words.extend(ea.extension(size));
    words
}

/// Joins instructions into a program.
pub fn program(parts: &[Vec<u16>]) -> Vec<u16> {
    parts.concat()
}

/// Encoders, named after the mnemonics. Each returns the words of one
/// instruction.
pub mod asm {
    use super::{Ea, Sz, immediate, with_ea};

    /// MOVE: 00 size, destination register and mode, source mode and
    /// register. The size field of MOVE is its own: 01 byte, 11 word, 10
    /// long.
    pub fn move_(size: Sz, src: Ea, dst: Ea) -> Vec<u16> {
        let size_field = match size {
            Sz::B => 1,
            Sz::W => 3,
            Sz::L => 2,
        };
        let mut words = vec![size_field << 12 | dst.move_destination_field() | src.field()];
        words.extend(src.extension(size));
        words.extend(dst.extension(size));
        words
    }

    /// MOVEA is MOVE with an address register as the destination.
    pub fn movea(size: Sz, src: Ea, an: u16) -> Vec<u16> {
        move_(size, src, Ea::A(an))
    }

    pub fn moveq(data: i8, dn: u16) -> Vec<u16> {
        vec![0x7000 | dn << 9 | u16::from(data as u8)]
    }

    /// The immediate instructions: 0000 ooo0 ss <ea>, data, then the
    /// extension of the destination.
    fn imm(op: u16, size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        let mut words = vec![op << 9 | size.field() << 6 | dst.field()];
        words.extend(immediate(size, data));
        words.extend(dst.extension(size));
        words
    }

    pub fn ori(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(0, size, data, dst)
    }
    pub fn andi(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(1, size, data, dst)
    }
    pub fn subi(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(2, size, data, dst)
    }
    pub fn addi(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(3, size, data, dst)
    }
    pub fn eori(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(5, size, data, dst)
    }
    pub fn cmpi(size: Sz, data: u32, dst: Ea) -> Vec<u16> {
        imm(6, size, data, dst)
    }

    pub fn ori_ccr(data: u8) -> Vec<u16> {
        vec![0x003C, u16::from(data)]
    }
    pub fn ori_sr(data: u16) -> Vec<u16> {
        vec![0x007C, data]
    }
    pub fn andi_ccr(data: u8) -> Vec<u16> {
        vec![0x023C, u16::from(data)]
    }
    pub fn andi_sr(data: u16) -> Vec<u16> {
        vec![0x027C, data]
    }
    pub fn eori_ccr(data: u8) -> Vec<u16> {
        vec![0x0A3C, u16::from(data)]
    }
    pub fn eori_sr(data: u16) -> Vec<u16> {
        vec![0x0A7C, data]
    }

    /// The bit instructions: BTST 00, BCHG 01, BCLR 10, BSET 11 in bits 7-6.
    /// Dynamic: 0000 rrr1 tt <ea>.
    pub fn bit_dynamic(kind: u16, dn: u16, dst: Ea) -> Vec<u16> {
        with_ea(0x0100 | dn << 9 | kind << 6, dst, Sz::B)
    }

    /// Static: 0000 1000 tt <ea>, then the bit number.
    pub fn bit_static(kind: u16, number: u16, dst: Ea) -> Vec<u16> {
        let mut words = vec![0x0800 | kind << 6 | dst.field(), number];
        words.extend(dst.extension(Sz::B));
        words
    }

    pub const BTST: u16 = 0;
    pub const BCHG: u16 = 1;
    pub const BCLR: u16 = 2;
    pub const BSET: u16 = 3;

    /// MOVEP: 0000 ddd ooo 001 aaa, displacement. Opmode 100 word to
    /// register, 101 long to register, 110 word to memory, 111 long to
    /// memory.
    pub fn movep(size: Sz, to_memory: bool, dn: u16, an: u16, displacement: i16) -> Vec<u16> {
        let opmode = 4 | u16::from(to_memory) << 1 | u16::from(size == Sz::L);
        vec![0x0008 | dn << 9 | opmode << 6 | an, displacement as u16]
    }

    pub fn move_from_sr(dst: Ea) -> Vec<u16> {
        with_ea(0x40C0, dst, Sz::W)
    }
    pub fn move_to_ccr(src: Ea) -> Vec<u16> {
        with_ea(0x44C0, src, Sz::W)
    }
    pub fn move_to_sr(src: Ea) -> Vec<u16> {
        with_ea(0x46C0, src, Sz::W)
    }

    pub fn negx(size: Sz, dst: Ea) -> Vec<u16> {
        with_ea(0x4000 | size.field() << 6, dst, size)
    }
    pub fn clr(size: Sz, dst: Ea) -> Vec<u16> {
        with_ea(0x4200 | size.field() << 6, dst, size)
    }
    pub fn neg(size: Sz, dst: Ea) -> Vec<u16> {
        with_ea(0x4400 | size.field() << 6, dst, size)
    }
    pub fn not(size: Sz, dst: Ea) -> Vec<u16> {
        with_ea(0x4600 | size.field() << 6, dst, size)
    }
    pub fn tst(size: Sz, dst: Ea) -> Vec<u16> {
        with_ea(0x4A00 | size.field() << 6, dst, size)
    }
    pub fn tas(dst: Ea) -> Vec<u16> {
        with_ea(0x4AC0, dst, Sz::B)
    }
    pub fn nbcd(dst: Ea) -> Vec<u16> {
        with_ea(0x4800, dst, Sz::B)
    }
    pub fn swap(dn: u16) -> Vec<u16> {
        vec![0x4840 | dn]
    }
    pub fn pea(src: Ea) -> Vec<u16> {
        with_ea(0x4840, src, Sz::L)
    }
    /// EXT: opmode 010 byte to word, 011 word to long.
    pub fn ext(size: Sz, dn: u16) -> Vec<u16> {
        vec![0x4800 | (if size == Sz::L { 3 } else { 2 }) << 6 | dn]
    }
    /// MOVEM: 0100 1d00 1s <ea>, register list mask.
    pub fn movem_to_memory(size: Sz, mask: u16, dst: Ea) -> Vec<u16> {
        let mut words = vec![0x4880 | u16::from(size == Sz::L) << 6 | dst.field(), mask];
        words.extend(dst.extension(size));
        words
    }
    pub fn movem_to_registers(size: Sz, src: Ea, mask: u16) -> Vec<u16> {
        let mut words = vec![0x4C80 | u16::from(size == Sz::L) << 6 | src.field(), mask];
        words.extend(src.extension(size));
        words
    }
    /// CHK: 0100 rrr 110 <ea> (word).
    pub fn chk(src: Ea, dn: u16) -> Vec<u16> {
        with_ea(0x4180 | dn << 9, src, Sz::W)
    }
    pub fn lea(src: Ea, an: u16) -> Vec<u16> {
        with_ea(0x41C0 | an << 9, src, Sz::L)
    }
    pub fn trap(vector: u16) -> Vec<u16> {
        vec![0x4E40 | vector]
    }
    pub fn link(an: u16, displacement: i16) -> Vec<u16> {
        vec![0x4E50 | an, displacement as u16]
    }
    pub fn unlk(an: u16) -> Vec<u16> {
        vec![0x4E58 | an]
    }
    pub fn move_to_usp(an: u16) -> Vec<u16> {
        vec![0x4E60 | an]
    }
    pub fn move_from_usp(an: u16) -> Vec<u16> {
        vec![0x4E68 | an]
    }
    pub fn reset() -> Vec<u16> {
        vec![0x4E70]
    }
    pub fn nop() -> Vec<u16> {
        vec![0x4E71]
    }
    pub fn stop(status: u16) -> Vec<u16> {
        vec![0x4E72, status]
    }
    pub fn rte() -> Vec<u16> {
        vec![0x4E73]
    }
    pub fn rts() -> Vec<u16> {
        vec![0x4E75]
    }
    pub fn trapv() -> Vec<u16> {
        vec![0x4E76]
    }
    pub fn rtr() -> Vec<u16> {
        vec![0x4E77]
    }
    pub fn jsr(dst: Ea) -> Vec<u16> {
        with_ea(0x4E80, dst, Sz::L)
    }
    pub fn jmp(dst: Ea) -> Vec<u16> {
        with_ea(0x4EC0, dst, Sz::L)
    }
    pub fn illegal() -> Vec<u16> {
        vec![0x4AFC]
    }

    /// ADDQ: 0101 ddd 0 ss <ea>; the data field 000 means 8.
    pub fn addq(size: Sz, data: u16, dst: Ea) -> Vec<u16> {
        with_ea(0x5000 | (data & 7) << 9 | size.field() << 6, dst, size)
    }
    pub fn subq(size: Sz, data: u16, dst: Ea) -> Vec<u16> {
        with_ea(0x5100 | (data & 7) << 9 | size.field() << 6, dst, size)
    }
    pub fn scc(condition: u16, dst: Ea) -> Vec<u16> {
        with_ea(0x50C0 | condition << 8, dst, Sz::B)
    }
    pub fn dbcc(condition: u16, dn: u16, displacement: i16) -> Vec<u16> {
        vec![0x50C8 | condition << 8 | dn, displacement as u16]
    }
    /// Bcc with an 8-bit displacement (condition 0 is BRA, 1 is BSR).
    pub fn bcc_b(condition: u16, displacement: i8) -> Vec<u16> {
        vec![0x6000 | condition << 8 | u16::from(displacement as u8)]
    }
    /// Bcc with a 16-bit displacement.
    pub fn bcc_w(condition: u16, displacement: i16) -> Vec<u16> {
        vec![0x6000 | condition << 8, displacement as u16]
    }

    /// The lines of OR (8), SUB (9), CMP and EOR (B), AND (C), ADD (D):
    /// llll rrr ooo <ea>. Opmode 0ss is <ea> to Dn, 1ss is Dn to <ea>.
    fn line(line: u16, dn: u16, to_ea: bool, size: Sz, ea: Ea) -> Vec<u16> {
        with_ea(
            line << 12 | dn << 9 | u16::from(to_ea) << 8 | size.field() << 6,
            ea,
            size,
        )
    }
    pub fn or(size: Sz, src: Ea, dn: u16) -> Vec<u16> {
        line(0x8, dn, false, size, src)
    }
    pub fn or_to(size: Sz, dn: u16, dst: Ea) -> Vec<u16> {
        line(0x8, dn, true, size, dst)
    }
    pub fn sub(size: Sz, src: Ea, dn: u16) -> Vec<u16> {
        line(0x9, dn, false, size, src)
    }
    pub fn sub_to(size: Sz, dn: u16, dst: Ea) -> Vec<u16> {
        line(0x9, dn, true, size, dst)
    }
    pub fn cmp(size: Sz, src: Ea, dn: u16) -> Vec<u16> {
        line(0xB, dn, false, size, src)
    }
    pub fn eor_to(size: Sz, dn: u16, dst: Ea) -> Vec<u16> {
        line(0xB, dn, true, size, dst)
    }
    pub fn and(size: Sz, src: Ea, dn: u16) -> Vec<u16> {
        line(0xC, dn, false, size, src)
    }
    pub fn and_to(size: Sz, dn: u16, dst: Ea) -> Vec<u16> {
        line(0xC, dn, true, size, dst)
    }
    pub fn add(size: Sz, src: Ea, dn: u16) -> Vec<u16> {
        line(0xD, dn, false, size, src)
    }
    pub fn add_to(size: Sz, dn: u16, dst: Ea) -> Vec<u16> {
        line(0xD, dn, true, size, dst)
    }

    /// ADDA, SUBA, CMPA: opmode 011 word, 111 long.
    fn address(line: u16, size: Sz, src: Ea, an: u16) -> Vec<u16> {
        let opmode = if size == Sz::L { 7 } else { 3 };
        with_ea(line << 12 | an << 9 | opmode << 6, src, size)
    }
    pub fn suba(size: Sz, src: Ea, an: u16) -> Vec<u16> {
        address(0x9, size, src, an)
    }
    pub fn cmpa(size: Sz, src: Ea, an: u16) -> Vec<u16> {
        address(0xB, size, src, an)
    }
    pub fn adda(size: Sz, src: Ea, an: u16) -> Vec<u16> {
        address(0xD, size, src, an)
    }

    /// ADDX, SUBX: llll xxx 1 ss 00 m yyy; Rx is the destination.
    pub fn addx(size: Sz, memory: bool, src: u16, dst: u16) -> Vec<u16> {
        vec![0xD100 | dst << 9 | size.field() << 6 | u16::from(memory) << 3 | src]
    }
    pub fn subx(size: Sz, memory: bool, src: u16, dst: u16) -> Vec<u16> {
        vec![0x9100 | dst << 9 | size.field() << 6 | u16::from(memory) << 3 | src]
    }
    /// ABCD: 1100 xxx 10000 m yyy. SBCD: 1000 xxx 10000 m yyy.
    pub fn abcd(memory: bool, src: u16, dst: u16) -> Vec<u16> {
        vec![0xC100 | dst << 9 | u16::from(memory) << 3 | src]
    }
    pub fn sbcd(memory: bool, src: u16, dst: u16) -> Vec<u16> {
        vec![0x8100 | dst << 9 | u16::from(memory) << 3 | src]
    }
    /// CMPM (Ay)+,(Ax)+: 1011 xxx 1 ss 001 yyy.
    pub fn cmpm(size: Sz, ay: u16, ax: u16) -> Vec<u16> {
        vec![0xB108 | ax << 9 | size.field() << 6 | ay]
    }
    pub fn mulu(src: Ea, dn: u16) -> Vec<u16> {
        with_ea(0xC0C0 | dn << 9, src, Sz::W)
    }
    pub fn muls(src: Ea, dn: u16) -> Vec<u16> {
        with_ea(0xC1C0 | dn << 9, src, Sz::W)
    }
    pub fn divu(src: Ea, dn: u16) -> Vec<u16> {
        with_ea(0x80C0 | dn << 9, src, Sz::W)
    }
    pub fn divs(src: Ea, dn: u16) -> Vec<u16> {
        with_ea(0x81C0 | dn << 9, src, Sz::W)
    }
    /// EXG: 1100 xxx 1 ooooo yyy with opmode 01000, 01001, 10001.
    pub fn exg_dd(dx: u16, dy: u16) -> Vec<u16> {
        vec![0xC100 | dx << 9 | 0b01000 << 3 | dy]
    }
    pub fn exg_aa(ax: u16, ay: u16) -> Vec<u16> {
        vec![0xC100 | ax << 9 | 0b01001 << 3 | ay]
    }
    pub fn exg_da(dx: u16, ay: u16) -> Vec<u16> {
        vec![0xC100 | dx << 9 | 0b10001 << 3 | ay]
    }

    /// Shift kinds: the field in bits 4-3 of a register shift and bits 10-9
    /// of a memory shift.
    pub const AS: u16 = 0;
    pub const LS: u16 = 1;
    pub const ROX: u16 = 2;
    pub const RO: u16 = 3;

    /// A register shift with an immediate count 1 to 8:
    /// 1110 ccc d ss 0 kk rrr.
    pub fn shift_imm(kind: u16, left: bool, size: Sz, count: u16, dn: u16) -> Vec<u16> {
        vec![0xE000 | (count & 7) << 9 | u16::from(left) << 8 | size.field() << 6 | kind << 3 | dn]
    }
    /// A register shift with the count in a register: 1110 ccc d ss 1 kk rrr.
    pub fn shift_reg(kind: u16, left: bool, size: Sz, count_reg: u16, dn: u16) -> Vec<u16> {
        vec![0xE020 | count_reg << 9 | u16::from(left) << 8 | size.field() << 6 | kind << 3 | dn]
    }
    /// A memory shift: 1110 0kk d 11 <ea>.
    pub fn shift_mem(kind: u16, left: bool, dst: Ea) -> Vec<u16> {
        with_ea(0xE0C0 | kind << 9 | u16::from(left) << 8, dst, Sz::W)
    }
}

// ----- operands in every addressing mode -------------------------------------

/// Where the sample effective addresses point.
pub const OPERAND: u32 = DATA + 0x100;

/// How far `(An)+` and `-(An)` move the register: PRM 2.2.4, 2.2.5, with the
/// stack pointer staying even for bytes.
pub fn stride(reg: u16, size: Sz) -> u32 {
    if reg == 7 && size == Sz::B {
        2
    } else {
        size.bytes()
    }
}

/// One effective address of every memory mode that can be written to, with
/// `base` as the address register and `dn` and `an` as index registers, all
/// arranged by [`prepare_at`] to mean the memory at one target address.
pub fn memory_alterable_modes_with(base: u16, dn: u16, an: u16, target: u32) -> Vec<Ea> {
    vec![
        Ea::Ind(base),
        Ea::Inc(base),
        Ea::Dec(base),
        Ea::Disp(base, -0x20),
        Ea::Disp(base, 0x7FFE),
        Ea::Idx(base, Xn::Dw(dn), 0x10),
        Ea::Idx(base, Xn::Dl(dn), -0x80),
        Ea::Idx(base, Xn::Aw(an), 0x7F),
        Ea::Idx(base, Xn::Al(an), -2),
        Ea::AbsW(target as u16),
        Ea::AbsL(target),
    ]
}

/// The memory alterable modes with A2 as the base, meaning [`OPERAND`].
pub fn memory_alterable_modes() -> Vec<Ea> {
    memory_alterable_modes_with(2, 3, 4, OPERAND)
}

/// The data alterable modes: a data register and the memory alterable ones.
pub fn data_alterable_modes() -> Vec<Ea> {
    let mut modes = vec![Ea::D(1)];
    modes.extend(memory_alterable_modes());
    modes
}

/// The data modes for a source `value`: the data alterable ones, the
/// program counter relative ones and immediate data.
pub fn data_modes(value: u32) -> Vec<Ea> {
    let mut modes = data_alterable_modes();
    modes.extend([Ea::PcDisp(0x7E), Ea::PcIdx(Xn::Dw(3), 0x30), Ea::Imm(value)]);
    modes
}

/// The value [`prepare`] gives an index register, and what it adds to the
/// address.
fn index_setup(xn: Xn) -> (u32, u32) {
    match xn {
        // The upper word of a word index must be ignored.
        Xn::Dw(_) => (0x1234_FFFA, (-6i32) as u32),
        Xn::Dl(_) => (0x0000_0040, 0x40),
        Xn::Aw(_) => (0x7777_0008, 8),
        Xn::Al(_) => (0xFFFF_FFD0, (-0x30i32) as u32),
    }
}

fn set_index(m: &mut Machine, xn: Xn) -> u32 {
    let (register, offset) = index_setup(xn);
    match xn {
        Xn::Dw(r) | Xn::Dl(r) => m.cpu.set_d(r as usize, register),
        Xn::Aw(r) | Xn::Al(r) => m.cpu.set_a(r as usize, register),
    }
    offset
}

/// Sets registers and memory so that `ea` is an operand of `size` holding
/// `value` at [`OPERAND`]. `extension_at` is the address of the effective
/// address's own extension word, which the program counter relative modes
/// are based on. Returns the address of a memory operand.
pub fn prepare(m: &mut Machine, ea: Ea, size: Sz, value: u32, extension_at: u32) -> Option<u32> {
    prepare_at(m, ea, size, value, extension_at, OPERAND)
}

/// As [`prepare`], with the memory operand at `target`.
pub fn prepare_at(
    m: &mut Machine,
    ea: Ea,
    size: Sz,
    value: u32,
    extension_at: u32,
    target: u32,
) -> Option<u32> {
    let mask = size.mask();
    let address = match ea {
        Ea::D(r) => {
            // The rest of the register holds a pattern that must survive.
            m.cpu
                .set_d(r as usize, (0xA5A5_A5A5 & !mask) | (value & mask));
            return None;
        }
        Ea::A(r) => {
            m.cpu
                .set_a(r as usize, (0x00A5_A5A5 & !mask) | (value & mask));
            return None;
        }
        Ea::Imm(_) => return None,
        Ea::Ind(r) | Ea::Inc(r) => {
            m.cpu.set_a(r as usize, target);
            target
        }
        Ea::Dec(r) => {
            m.cpu.set_a(r as usize, target + stride(r, size));
            target
        }
        Ea::Disp(r, d) => {
            m.cpu.set_a(r as usize, target.wrapping_sub(d as u32));
            target
        }
        Ea::Idx(r, xn, d) => {
            let offset = set_index(m, xn);
            m.cpu.set_a(
                r as usize,
                target.wrapping_sub(d as u32).wrapping_sub(offset),
            );
            target
        }
        Ea::AbsW(a) => u32::from(a),
        Ea::AbsL(a) => a,
        Ea::PcDisp(d) => extension_at.wrapping_add(d as u32),
        Ea::PcIdx(xn, d) => {
            let offset = set_index(m, xn);
            extension_at.wrapping_add(d as u32).wrapping_add(offset)
        }
    };
    match size {
        Sz::B => m.bus.set_byte(address, value as u8),
        Sz::W => m.bus.set_word(address, value as u16),
        Sz::L => m.bus.set_long(address, value),
    }
    Some(address)
}

/// Reads back the operand `ea` after the instruction, at the address
/// [`prepare`] returned.
pub fn operand_value(m: &Machine, ea: Ea, size: Sz, address: Option<u32>) -> u32 {
    match (ea, address) {
        (Ea::D(r), _) => m.cpu.d(r as usize),
        (Ea::A(r), _) => m.cpu.a(r as usize),
        (Ea::Imm(v), _) => v,
        (_, Some(address)) => match size {
            Sz::B => u32::from(m.bus.byte(address)),
            Sz::W => u32::from(m.bus.word(address)),
            Sz::L => m.bus.long(address),
        },
        (_, None) => panic!("memory operand without an address"),
    }
}

/// Checks the address register of `(An)+` and `-(An)` after the instruction.
pub fn assert_address_register(m: &Machine, ea: Ea, size: Sz) {
    assert_address_register_at(m, ea, size, OPERAND);
}

/// As [`assert_address_register`], for an operand at `target`.
pub fn assert_address_register_at(m: &Machine, ea: Ea, size: Sz, target: u32) {
    match ea {
        Ea::Inc(r) => assert_eq!(
            m.cpu.a(r as usize),
            target + stride(r, size),
            "{ea:?} after"
        ),
        Ea::Dec(r) => assert_eq!(m.cpu.a(r as usize), target, "{ea:?} after"),
        _ => {}
    }
}
