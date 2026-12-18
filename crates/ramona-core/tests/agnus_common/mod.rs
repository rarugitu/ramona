//! Shared test equipment: a chip memory, a register bus that records, and a
//! small machine that steps Agnus and keeps a log of every slot.

#![allow(dead_code)]

use ramona_core::agnus::dma::{DMAF_DMAEN, DMAF_SETCLR};
use ramona_core::agnus::{
    Agnus, ChipMemory, ChipSet, Events, RegisterBus, Slot, VideoStandard, reg,
};

/// 512 KB of chip memory.
pub struct Memory {
    pub words: Vec<u16>,
    /// Number of reads made through the trait.
    pub reads: u64,
}

impl Memory {
    pub const BYTES: usize = 512 * 1024;

    /// Memory filled with zeros.
    pub fn new() -> Self {
        Self {
            words: vec![0; Self::BYTES / 2],
            reads: 0,
        }
    }

    /// Memory in which every word holds the low 16 bits of its own word
    /// index: the word at address `a` is `a / 2`. Words below 128 KB are all
    /// different.
    pub fn numbered() -> Self {
        let mut memory = Self::new();
        for (index, word) in memory.words.iter_mut().enumerate() {
            *word = index as u16;
        }
        memory
    }

    /// Stores words from `address` on.
    pub fn poke(&mut self, address: u32, words: &[u16]) {
        for (index, &word) in words.iter().enumerate() {
            self.words[(address as usize / 2 + index) % (Self::BYTES / 2)] = word;
        }
    }
}

impl ChipMemory for Memory {
    fn read_word(&mut self, address: u32) -> u16 {
        assert_eq!(address & 1, 0, "odd address {address:#x}");
        self.reads += 1;
        self.words[(address as usize % Self::BYTES) / 2]
    }

    fn write_word(&mut self, address: u32, value: u16) {
        assert_eq!(address & 1, 0, "odd address {address:#x}");
        self.words[(address as usize % Self::BYTES) / 2] = value;
    }
}

/// A register bus that keeps what was written during one step.
#[derive(Default)]
pub struct Bus {
    pub writes: Vec<(u16, u16)>,
}

impl RegisterBus for Bus {
    fn write_register(&mut self, offset: u16, value: u16) {
        assert_eq!(offset & 1, 0, "odd register offset {offset:#x}");
        assert!(offset < 0x200, "register offset {offset:#x} out of range");
        self.writes.push((offset, value));
    }
}

/// One step of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// Line of the slot.
    pub v: u16,
    /// Horizontal position of the slot.
    pub h: u16,
    /// What the slot was used for.
    pub slot: Slot,
    /// The register write that went to the bus in this slot, if any.
    pub write: Option<(u16, u16)>,
    /// Events of the slot.
    pub events: Events,
}

/// Agnus, memory and a log.
pub struct Machine {
    pub agnus: Agnus,
    pub memory: Memory,
    pub log: Vec<Record>,
    /// Keep the strobes of the refresh slots out of `Record::write`.
    pub hide_strobes: bool,
}

impl Machine {
    pub fn new(standard: VideoStandard, chip_set: ChipSet) -> Self {
        Self {
            agnus: Agnus::new(standard, chip_set),
            memory: Memory::new(),
            log: Vec::new(),
            hide_strobes: true,
        }
    }

    /// A PAL machine with the original chip set.
    pub fn pal() -> Self {
        Self::new(VideoStandard::Pal, ChipSet::Ocs)
    }

    /// Writes a register as the processor would.
    pub fn write(&mut self, offset: u16, value: u16) {
        self.agnus.write_register(offset, value);
    }

    /// Writes a pointer register pair (the offset of the high word is given).
    pub fn write_pointer(&mut self, offset: u16, address: u32) {
        self.write(offset, (address >> 16) as u16);
        self.write(offset + 2, address as u16);
    }

    /// Sets bits in DMACON, with the master enable.
    pub fn dma_on(&mut self, bits: u16) {
        self.write(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN | bits);
    }

    /// Performs one step and logs it. Checks that `peek_slot` foretold the
    /// slot and that at most one register write went out.
    pub fn step(&mut self) -> Record {
        let (v, h) = self.agnus.beam();
        let foretold = self.agnus.peek_slot();
        let mut bus = Bus::default();
        let slot = self.agnus.step(&mut self.memory, &mut bus);
        assert_eq!(
            slot, foretold,
            "peek_slot was wrong at line {v}, position {h:#x}"
        );
        assert!(
            bus.writes.len() <= 1,
            "more than one register write in a slot"
        );
        let mut write = bus.writes.first().copied();
        if self.hide_strobes && matches!(write, Some((reg::STREQU..=reg::STRLONG, _))) {
            write = None;
        }
        let record = Record {
            v,
            h,
            slot,
            write,
            events: self.agnus.events(),
        };
        self.log.push(record);
        record
    }

    /// Steps until the beam is at the given position (which is then the slot
    /// of the next step).
    pub fn run_to(&mut self, v: u16, h: u16) {
        let mut guard = 0u32;
        while self.agnus.beam() != (v, h) {
            self.step();
            guard += 1;
            assert!(guard < 1_000_000, "position ({v}, {h:#x}) never reached");
        }
    }

    /// Steps `count` times.
    pub fn run(&mut self, count: u32) {
        for _ in 0..count {
            self.step();
        }
    }

    /// Steps to the end of the present field: until the beam is at line 0,
    /// position 0 again. At least one step is made.
    pub fn run_frame(&mut self) {
        self.step();
        self.run_to(0, 0);
    }

    /// The steps of one whole line: from the present position, which must be
    /// position 0, to the end of the line.
    pub fn run_line(&mut self) -> Vec<Record> {
        let (v, h) = self.agnus.beam();
        assert_eq!(h, 0);
        let first = self.log.len();
        loop {
            self.step();
            if self.agnus.beam().0 != v {
                break;
            }
        }
        self.log[first..].to_vec()
    }

    /// All register writes in the log, with their beam position.
    pub fn writes(&self) -> Vec<(u16, u16, u16, u16)> {
        self.log
            .iter()
            .filter_map(|r| r.write.map(|(offset, value)| (r.v, r.h, offset, value)))
            .collect()
    }

    /// The register writes in the log to one register: (line, position,
    /// value).
    pub fn writes_to(&self, offset: u16) -> Vec<(u16, u16, u16)> {
        self.log
            .iter()
            .filter_map(|r| match r.write {
                Some((o, value)) if o == offset => Some((r.v, r.h, value)),
                _ => None,
            })
            .collect()
    }
}

/// A small deterministic random number generator (xorshift64*).
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}
