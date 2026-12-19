//! Tools for the tests of the MC68EC020: a 32-bit bus with ports of every
//! width, a machine around it, and an encoder for the instructions and
//! addressing modes that the MC68000 does not have.
//!
//! The encoder is written from the instruction format diagrams of the
//! Programmer's Reference Manual (PRM, sections 2.1, 4 and 6) and shares no
//! code with the processor's decoder.

use ramona_core::bus::{Bus, BusError, FunctionCode, InterruptAck, Port};
use ramona_core::cpu::{Cpu, Model};

use super::{Ea, PROGRAM, RAM_SIZE, SSP, Sz, USP, Xn, handler};

// ----- the bus --------------------------------------------------------------

/// One event on the bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A read cycle: the address, how many bytes were wanted, the function
    /// code.
    Read(u32, u32, FunctionCode),
    /// A write cycle: the address, how many bytes were still to be written,
    /// the function code, and the bytes the port took, right justified.
    Write(u32, u32, FunctionCode, u32),
    Idle(u32),
    Acknowledge(u8),
    Reset,
}

/// 64 KiB of RAM, seen again at the top of the address space as in
/// [`TestBus`](super::TestBus), behind a port of any width. Everything between
/// gives a bus error, and so do the ranges in `faulty`. CPU space answers
/// only at the addresses in `cpu_space`.
#[derive(Clone)]
pub struct Ram32 {
    pub ram: Vec<u8>,
    pub log: Vec<Event>,
    /// Keep no log.
    pub quiet: bool,
    pub level: u8,
    pub ack: InterruptAck,
    /// Start inclusive, end exclusive.
    pub faulty: Vec<(u32, u32)>,
    /// The width of the port.
    pub port: Port,
    /// Ranges with a port of another width.
    pub ports: Vec<(u32, u32, Port)>,
    /// What is in CPU space: address and the bytes there, left justified as
    /// an 8-bit, 16-bit or 32-bit port puts them on the data lines.
    pub cpu_space: Vec<(u32, u32)>,
    /// The operand cycle with this number (from 0, counted down) ends with a
    /// bus error, once.
    pub fail_in: Option<u32>,
}

impl Ram32 {
    pub fn new() -> Self {
        Self {
            ram: vec![0; RAM_SIZE as usize],
            log: Vec::new(),
            quiet: false,
            level: 0,
            ack: InterruptAck::Autovector,
            faulty: Vec::new(),
            port: Port::Long,
            ports: Vec::new(),
            cpu_space: Vec::new(),
            fail_in: None,
        }
    }

    fn note(&mut self, event: Event) {
        if !self.quiet {
            self.log.push(event);
        }
    }

    fn check(&mut self, address: u32, bytes: u32, fc: FunctionCode) -> Result<Port, BusError> {
        if !fc.is_program() {
            match self.fail_in {
                Some(0) => {
                    self.fail_in = None;
                    return Err(BusError);
                }
                Some(count) => self.fail_in = Some(count - 1),
                None => {}
            }
        }
        assert!(address <= 0x00FF_FFFF, "{address:#X} is wider than the bus");
        assert!((1..=4).contains(&bytes), "{bytes} bytes");
        let port = self
            .ports
            .iter()
            .find(|&&(start, end, _)| (start..end).contains(&address))
            .map_or(self.port, |&(_, _, port)| port);
        let fails = |at: u32| {
            (RAM_SIZE..0x00FF_0000).contains(&at)
                || self
                    .faulty
                    .iter()
                    .any(|&(start, end)| (start..end).contains(&at))
        };
        if fails(address) {
            Err(BusError)
        } else {
            Ok(port)
        }
    }

    pub fn byte(&self, address: u32) -> u8 {
        self.ram[(address % RAM_SIZE) as usize]
    }

    pub fn word(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.byte(address), self.byte(address.wrapping_add(1))])
    }

    pub fn long(&self, address: u32) -> u32 {
        u32::from(self.word(address)) << 16 | u32::from(self.word(address.wrapping_add(2)))
    }

    pub fn set_byte(&mut self, address: u32, value: u8) {
        self.ram[(address % RAM_SIZE) as usize] = value;
    }

    pub fn set_word(&mut self, address: u32, value: u16) {
        self.set_bytes(address, &value.to_be_bytes());
    }

    pub fn set_long(&mut self, address: u32, value: u32) {
        self.set_bytes(address, &value.to_be_bytes());
    }

    pub fn set_bytes(&mut self, address: u32, bytes: &[u8]) {
        for (index, &byte) in bytes.iter().enumerate() {
            self.set_byte(address.wrapping_add(index as u32), byte);
        }
    }

    /// An operand of this size.
    pub fn sized(&self, address: u32, size: Sz) -> u32 {
        match size {
            Sz::B => u32::from(self.byte(address)),
            Sz::W => u32::from(self.word(address)),
            Sz::L => self.long(address),
        }
    }

    pub fn set_sized(&mut self, address: u32, size: Sz, value: u32) {
        match size {
            Sz::B => self.set_byte(address, value as u8),
            Sz::W => self.set_word(address, value as u16),
            Sz::L => self.set_long(address, value),
        }
    }

    pub fn set_words(&mut self, address: u32, words: &[u16]) {
        for (index, &word) in words.iter().enumerate() {
            self.set_word(address.wrapping_add(2 * index as u32), word);
        }
    }

    /// The cycles of operands: those that are not of a program space.
    pub fn operand_cycles(&self) -> Vec<Event> {
        self.log
            .iter()
            .copied()
            .filter(|event| match event {
                Event::Read(_, _, fc) | Event::Write(_, _, fc, _) => !fc.is_program(),
                _ => false,
            })
            .collect()
    }

    /// The cycles of a program space.
    pub fn program_cycles(&self) -> Vec<u32> {
        self.log
            .iter()
            .filter_map(|event| match event {
                Event::Read(address, _, fc) if fc.is_program() => Some(*address),
                _ => None,
            })
            .collect()
    }

    /// The time that the log accounts for: three clock periods a cycle, and
    /// the idle time.
    pub fn time(&self) -> u32 {
        self.log
            .iter()
            .map(|event| match event {
                Event::Idle(clocks) => *clocks,
                Event::Reset => 0,
                _ => 3,
            })
            .sum()
    }
}

impl Bus for Ram32 {
    fn read_byte(&mut self, _: u32, _: FunctionCode) -> Result<u8, BusError> {
        unreachable!("the MC68EC020 does not use this call")
    }
    fn read_word(&mut self, _: u32, _: FunctionCode) -> Result<u16, BusError> {
        unreachable!("the MC68EC020 does not use this call")
    }
    fn write_byte(&mut self, _: u32, _: FunctionCode, _: u8) -> Result<(), BusError> {
        unreachable!("the MC68EC020 does not use this call")
    }
    fn write_word(&mut self, _: u32, _: FunctionCode, _: u16) -> Result<(), BusError> {
        unreachable!("the MC68EC020 does not use this call")
    }

    fn idle(&mut self, clocks: u32) {
        assert!(clocks != 0);
        self.note(Event::Idle(clocks));
    }

    fn interrupt_level(&mut self) -> u8 {
        self.level
    }

    fn acknowledge_interrupt(&mut self, level: u8) -> InterruptAck {
        self.note(Event::Acknowledge(level));
        self.ack
    }

    fn reset_devices(&mut self) {
        self.note(Event::Reset);
    }

    fn read_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
    ) -> Result<(Port, u32), BusError> {
        self.note(Event::Read(address, bytes, fc));
        if fc == FunctionCode::CpuSpace {
            return self
                .cpu_space
                .iter()
                .find(|&&(at, _)| at == address)
                .map(|&(_, data)| (Port::Word, data))
                .ok_or(BusError);
        }
        let port = self.check(address, bytes, fc)?;
        // The lines that the port does not drive carry rubbish, and so do
        // the bytes that were not asked for: nobody may look at them.
        let mut lines = [0xE5u8; 4];
        let width = port.bytes();
        let first = address % width;
        for lane in first..(first + bytes).min(width) {
            lines[lane as usize] = self.byte(address - first + lane);
        }
        Ok((port, u32::from_be_bytes(lines)))
    }

    fn write_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
        data: u32,
    ) -> Result<Port, BusError> {
        let port = if fc == FunctionCode::CpuSpace {
            Ok(Port::Word)
        } else {
            self.check(address, bytes, fc)
        };
        let width = port.map_or(4, Port::bytes);
        let first = address % width;
        let mut taken = 0;
        for lane in first..(first + bytes).min(width) {
            let byte = data.to_be_bytes()[lane as usize];
            taken = taken << 8 | u32::from(byte);
            if port.is_ok() && fc != FunctionCode::CpuSpace {
                self.set_byte(address - first + lane, byte);
            }
        }
        self.note(Event::Write(address, bytes, fc, taken));
        if fc == FunctionCode::CpuSpace && !self.cpu_space.iter().any(|&(at, _)| at == address) {
            return Err(BusError);
        }
        port
    }
}

// ----- the machine ------------------------------------------------------------

/// An MC68EC020 with its bus, reset and ready at [`PROGRAM`].
pub struct Machine20 {
    pub cpu: Cpu,
    pub bus: Ram32,
}

/// The master stack pointer the machine starts with.
pub const MSP: u32 = 0x7800;

impl Machine20 {
    /// As [`Machine::new`](super::Machine::new): the program at [`PROGRAM`],
    /// a [`handler`] for every vector, supervisor state with the interrupt
    /// mask at 7, the interrupt stack pointer at [`SSP`], and an empty log.
    pub fn new(program: &[u16]) -> Self {
        Self::on(Port::Long, program)
    }

    /// The same with a port of this width.
    pub fn on(port: Port, program: &[u16]) -> Self {
        let mut bus = Ram32::new();
        bus.port = port;
        for vector in 2..256 {
            bus.set_long(vector * 4, handler(vector));
        }
        for address in (handler(0)..handler(256)).step_by(2) {
            bus.set_word(address, 0x4E71);
        }
        bus.set_long(0, SSP);
        bus.set_long(4, PROGRAM);
        bus.set_words(PROGRAM, program);
        let mut cpu = Cpu::with_model(Model::Mc68ec020);
        cpu.reset(&mut bus);
        cpu.set_usp(USP);
        cpu.set_msp(MSP);
        bus.log.clear();
        Self { cpu, bus }
    }

    /// In user state, with the interrupt mask at 0.
    pub fn user(program: &[u16]) -> Self {
        let mut machine = Self::new(program);
        machine.cpu.set_sr(0);
        machine
    }

    pub fn step(&mut self) -> u32 {
        self.bus.log.clear();
        let clocks = self.cpu.step(&mut self.bus);
        if !self.bus.quiet {
            assert_eq!(clocks, self.bus.time(), "the log and the clock differ");
        }
        assert_ne!(clocks, 0);
        clocks
    }

    pub fn steps(&mut self, count: usize) {
        for _ in 0..count {
            self.step();
        }
    }
}

// ----- the encoder --------------------------------------------------------------

/// The size of a displacement in the full extension word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disp {
    Null,
    Word(i16),
    Long(u32),
}

impl Disp {
    /// The size field: 01 null, 10 word, 11 long.
    fn field(self) -> u16 {
        match self {
            Disp::Null => 1,
            Disp::Word(_) => 2,
            Disp::Long(_) => 3,
        }
    }

    fn words(self) -> Vec<u16> {
        match self {
            Disp::Null => vec![],
            Disp::Word(d) => vec![d as u16],
            Disp::Long(d) => vec![(d >> 16) as u16, d as u16],
        }
    }

    pub fn value(self) -> u32 {
        match self {
            Disp::Null => 0,
            Disp::Word(d) => d as u32,
            Disp::Long(d) => d,
        }
    }
}

/// The base register of an indexed mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    An(u16),
    Pc,
    /// The base is suppressed; the mode is that of an address register.
    NoAn,
    /// The same with the mode of the program counter.
    NoPc,
}

/// How the full extension word goes through memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indirect {
    /// (bd,An,Xn)
    No,
    /// ([bd,An,Xn],od); also without an index.
    Pre(Disp),
    /// ([bd,An],Xn,od)
    Post(Disp),
}

/// An effective address of the MC68020: one of the MC68000, or one of the
/// modes with an index register in their new forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ea20 {
    Old(Ea),
    /// The brief extension word with a scale (1, 2, 4, 8).
    Scaled(Base, Xn, u16, i8),
    Full {
        base: Base,
        index: Option<(Xn, u16)>,
        bd: Disp,
        indirect: Indirect,
    },
}

impl From<Ea> for Ea20 {
    fn from(ea: Ea) -> Self {
        Ea20::Old(ea)
    }
}

/// Bits 15-9 of both extension words: D/A, register, W/L, scale.
fn index_bits(xn: Xn, scale: u16) -> u16 {
    let (da, reg, wl) = match xn {
        Xn::Dw(r) => (0, r, 0),
        Xn::Dl(r) => (0, r, 1),
        Xn::Aw(r) => (1, r, 0),
        Xn::Al(r) => (1, r, 1),
    };
    let scale = match scale {
        1 => 0,
        2 => 1,
        4 => 2,
        8 => 3,
        _ => panic!("scale {scale}"),
    };
    da << 15 | reg << 12 | wl << 11 | scale << 9
}

impl Ea20 {
    pub fn field(self) -> u16 {
        let base = match self {
            Ea20::Old(ea) => return ea.field(),
            Ea20::Scaled(base, ..) => base,
            Ea20::Full { base, .. } => base,
        };
        match base {
            Base::An(r) => 0o60 | r,
            Base::NoAn => 0o60,
            Base::Pc | Base::NoPc => 0o73,
        }
    }

    pub fn extension(self, size: Sz) -> Vec<u16> {
        match self {
            Ea20::Old(ea) => ea.extension(size),
            Ea20::Scaled(_, xn, scale, d) => {
                vec![index_bits(xn, scale) | u16::from(d as u8)]
            }
            // PRM Figure 2-2: bit 8 set, BS 7, IS 6, BD SIZE 5-4, I/IS 2-0.
            Ea20::Full {
                base,
                index,
                bd,
                indirect,
            } => {
                let mut word = 0x0100 | bd.field() << 4;
                word |= match index {
                    Some((xn, scale)) => index_bits(xn, scale),
                    None => 0x40,
                };
                if matches!(base, Base::NoAn | Base::NoPc) {
                    word |= 0x80;
                }
                let mut outer = vec![];
                match indirect {
                    Indirect::No => {}
                    Indirect::Pre(od) => {
                        word |= od.field();
                        outer = od.words();
                    }
                    Indirect::Post(od) => {
                        word |= 4 | od.field();
                        outer = od.words();
                    }
                }
                let mut words = vec![word];
                words.extend(bd.words());
                words.extend(outer);
                words
            }
        }
    }
}

/// `operation word | ea`, extra words, then the extension of the address.
pub fn op(base: u16, extra: &[u16], ea: impl Into<Ea20>, size: Sz) -> Vec<u16> {
    let ea = ea.into();
    let mut words = vec![base | ea.field()];
    words.extend(extra);
    words.extend(ea.extension(size));
    words
}

/// Encoders named after the mnemonics.
pub mod asm20 {
    use super::{Ea20, Sz, op};

    /// A general register as bits 15-12 have it: D0-D7 are 0-7, A0-A7 8-15.
    pub type Rn = u16;

    fn long(value: u32) -> [u16; 2] {
        [(value >> 16) as u16, value as u16]
    }

    /// Where a bit field instruction has its offset or its width from.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Part {
        Is(u16),
        In(u16),
    }

    pub const BFTST: u16 = 0;
    pub const BFEXTU: u16 = 1;
    pub const BFCHG: u16 = 2;
    pub const BFEXTS: u16 = 3;
    pub const BFCLR: u16 = 4;
    pub const BFFFO: u16 = 5;
    pub const BFSET: u16 = 6;
    pub const BFINS: u16 = 7;

    /// 1110 1ooo 11 <ea>; 0 rrr Do ooooo Dw wwwww.
    pub fn bit_field(
        kind: u16,
        ea: impl Into<Ea20>,
        offset: Part,
        width: Part,
        dn: u16,
    ) -> Vec<u16> {
        let offset = match offset {
            Part::Is(n) => n << 6,
            Part::In(d) => 1 << 11 | d << 6,
        };
        let width = match width {
            // A width of 32 is written as 0.
            Part::Is(n) => n & 31,
            Part::In(d) => 1 << 5 | d,
        };
        op(0xE8C0 | kind << 8, &[dn << 12 | offset | width], ea, Sz::L)
    }

    pub fn bkpt(n: u16) -> Vec<u16> {
        vec![0x4848 | n]
    }
    pub fn callm(count: u8, ea: impl Into<Ea20>) -> Vec<u16> {
        op(0x06C0, &[u16::from(count)], ea, Sz::L)
    }
    pub fn rtm(rn: Rn) -> Vec<u16> {
        vec![0x06C0 | rn]
    }
    /// 0000 1ss0 11 <ea>; 0000 000 Du 000 Dc; ss: 01 byte, 10 word, 11 long.
    pub fn cas(size: Sz, dc: u16, du: u16, ea: impl Into<Ea20>) -> Vec<u16> {
        op(0x08C0 | (size.field() + 1) << 9, &[du << 6 | dc], ea, size)
    }
    pub fn cas2(size: Sz, dc: [u16; 2], du: [u16; 2], rn: [Rn; 2]) -> Vec<u16> {
        vec![
            0x08FC | (size.field() + 1) << 9,
            rn[0] << 12 | du[0] << 6 | dc[0],
            rn[1] << 12 | du[1] << 6 | dc[1],
        ]
    }
    pub fn chk_l(ea: impl Into<Ea20>, dn: u16) -> Vec<u16> {
        op(0x4100 | dn << 9, &[], ea, Sz::L)
    }
    pub fn chk2(size: Sz, ea: impl Into<Ea20>, rn: Rn) -> Vec<u16> {
        op(0x00C0 | size.field() << 9, &[rn << 12 | 0x800], ea, size)
    }
    pub fn cmp2(size: Sz, ea: impl Into<Ea20>, rn: Rn) -> Vec<u16> {
        op(0x00C0 | size.field() << 9, &[rn << 12], ea, size)
    }
    /// MULS.L or MULU.L <ea>,Dl, or with `dh` <ea>,Dh:Dl.
    pub fn mul_l(signed: bool, ea: impl Into<Ea20>, dl: u16, dh: Option<u16>) -> Vec<u16> {
        let extra = dl << 12 | u16::from(signed) << 11;
        op(0x4C00, &[extra | dh.map_or(0, |dh| 0x400 | dh)], ea, Sz::L)
    }
    /// DIVS.L, DIVU.L (`wide`: a 64-bit dividend in Dr:Dq) and DIVSL.L,
    /// DIVUL.L (Dr gets the remainder).
    pub fn div_l(signed: bool, wide: bool, ea: impl Into<Ea20>, dr: u16, dq: u16) -> Vec<u16> {
        let extra = dq << 12 | u16::from(signed) << 11 | u16::from(wide) << 10 | dr;
        op(0x4C40, &[extra], ea, Sz::L)
    }
    pub fn extb(dn: u16) -> Vec<u16> {
        vec![0x49C0 | dn]
    }
    pub fn link_l(an: u16, displacement: i32) -> Vec<u16> {
        let [high, low] = long(displacement as u32);
        vec![0x4808 | an, high, low]
    }
    pub fn rtd(displacement: i16) -> Vec<u16> {
        vec![0x4E74, displacement as u16]
    }
    pub fn move_from_ccr(ea: impl Into<Ea20>) -> Vec<u16> {
        op(0x42C0, &[], ea, Sz::W)
    }

    pub const CR_SFC: u16 = 0x000;
    pub const CR_DFC: u16 = 0x001;
    pub const CR_CACR: u16 = 0x002;
    pub const CR_USP: u16 = 0x800;
    pub const CR_VBR: u16 = 0x801;
    pub const CR_CAAR: u16 = 0x802;
    pub const CR_MSP: u16 = 0x803;
    pub const CR_ISP: u16 = 0x804;

    pub fn movec_from(control: u16, rn: Rn) -> Vec<u16> {
        vec![0x4E7A, rn << 12 | control]
    }
    pub fn movec_to(rn: Rn, control: u16) -> Vec<u16> {
        vec![0x4E7B, rn << 12 | control]
    }
    /// MOVES Rn,<ea>.
    pub fn moves_to(size: Sz, rn: Rn, ea: impl Into<Ea20>) -> Vec<u16> {
        op(0x0E00 | size.field() << 6, &[rn << 12 | 0x800], ea, size)
    }
    /// MOVES <ea>,Rn.
    pub fn moves_from(size: Sz, ea: impl Into<Ea20>, rn: Rn) -> Vec<u16> {
        op(0x0E00 | size.field() << 6, &[rn << 12], ea, size)
    }
    pub fn pack(memory: bool, x: u16, y: u16, adjustment: u16) -> Vec<u16> {
        vec![0x8140 | y << 9 | u16::from(memory) << 3 | x, adjustment]
    }
    pub fn unpk(memory: bool, x: u16, y: u16, adjustment: u16) -> Vec<u16> {
        vec![0x8180 | y << 9 | u16::from(memory) << 3 | x, adjustment]
    }
    /// TRAPcc, TRAPcc.W, TRAPcc.L.
    pub fn trapcc(condition: u16, operand: &[u16]) -> Vec<u16> {
        let mode = match operand.len() {
            0 => 4,
            1 => 2,
            _ => 3,
        };
        let mut words = vec![0x50F8 | condition << 8 | mode];
        words.extend(operand);
        words
    }
    /// Bcc, BRA and BSR with a 32-bit displacement.
    pub fn bcc_l(condition: u16, displacement: i32) -> Vec<u16> {
        let [high, low] = long(displacement as u32);
        vec![0x60FF | condition << 8, high, low]
    }
    /// The instructions of the MC68000 whose first word is `base` with a new
    /// effective address: LEA is `lea20(ea, an)`.
    pub fn lea20(ea: impl Into<Ea20>, an: u16) -> Vec<u16> {
        op(0x41C0 | an << 9, &[], ea, Sz::L)
    }
    pub fn tst20(size: Sz, ea: impl Into<Ea20>) -> Vec<u16> {
        op(0x4A00 | size.field() << 6, &[], ea, size)
    }
    pub fn cmpi20(size: Sz, data: u32, ea: impl Into<Ea20>) -> Vec<u16> {
        let extra = super::super::immediate(size, data);
        op(0x0C00 | size.field() << 6, &extra, ea, size)
    }
    /// MOVE.x <ea>,Dn.
    pub fn move20(size: Sz, ea: impl Into<Ea20>, dn: u16) -> Vec<u16> {
        let field = match size {
            Sz::B => 1,
            Sz::W => 3,
            Sz::L => 2,
        };
        op(field << 12 | dn << 9, &[], ea, size)
    }
    /// MOVE.x Dn,<ea>: the destination has its fields the other way round.
    pub fn move20_to(size: Sz, dn: u16, ea: impl Into<Ea20>) -> Vec<u16> {
        let ea = ea.into();
        let field = match size {
            Sz::B => 1,
            Sz::W => 3,
            Sz::L => 2,
        };
        let (mode, reg) = (ea.field() >> 3, ea.field() & 7);
        let mut words = vec![field << 12 | reg << 9 | mode << 6 | dn];
        words.extend(ea.extension(size));
        words
    }
}
