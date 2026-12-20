//! A record of the processor's accesses that deserve a second look: to
//! addresses where the machine has nothing, to the ROM as if it were
//! memory, and to custom chip registers in the direction they do not have.
//!
//! A program that runs as it should on the machine it was written for does
//! few of these, and knows what it does. When a program goes wrong in the
//! emulator, the first such access is often where the emulated machine
//! differs from what the program expects: a device that is not built (the
//! list is in the documentation of the [parent module](super)), a register
//! of a later chip set, or a pointer that has gone astray.
//!
//! The record is off unless [`Machine::record_accesses`] switches it on,
//! and costs nothing then. It holds no contents of memory: addresses,
//! counts, and for the watch of register accesses the values of hardware
//! registers.
//!
//! [`Machine::record_accesses`]: super::Machine::record_accesses

use crate::agnus::ChipSet;

/// What an address in the block of the custom chip registers is, by the
/// register summary of the manual (HRM Appendix B, "Register Summary
/// Address Order", and for the Enhanced Chip Set Appendix C). Those of the
/// AGA chips are in J. Schimanski, "Amiga Hardware ... auf einen Schlag",
/// 1996, pages 563 to 571.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RegisterUse {
    /// A register that is read (`R` and `ER` in the summary).
    Read,
    /// A register that is written (`W`).
    Write,
    /// A strobe (`S`): the access itself is the event.
    Strobe,
    /// No register of the chip set.
    Unused,
}

/// What the register at `offset` (`$000` to `$1FE`) is on the chip set
/// `chips`. An odd offset is the low byte of the register below it.
#[must_use]
pub const fn register_use(offset: u16, chips: ChipSet) -> RegisterUse {
    let ecs = chips.is_enhanced();
    let enhanced = if ecs {
        RegisterUse::Write
    } else {
        RegisterUse::Unused
    };
    let aga = if matches!(chips, ChipSet::Aga) {
        RegisterUse::Write
    } else {
        RegisterUse::Unused
    };
    match offset & 0x1FE {
        // BLTDDAT to INTREQR.
        0x000..=0x01E => RegisterUse::Read,
        // DSKPTH to JOYTEST.
        0x020..=0x036 => RegisterUse::Write,
        // STREQU, STRVBL, STRHOR, STRLONG.
        0x038..=0x03E => RegisterUse::Strobe,
        // BLTCON0 to BLTSIZE.
        0x040..=0x058 => RegisterUse::Write,
        // BLTCON0L, BLTSIZV, BLTSIZH.
        0x05A..=0x05E => enhanced,
        // BLTCMOD to BLTDMOD, BLTCDAT to BLTADAT.
        0x060..=0x066 | 0x070..=0x074 => RegisterUse::Write,
        // SPRHDAT.
        0x078 => enhanced,
        // DENISEID.
        0x07C => {
            if ecs {
                RegisterUse::Read
            } else {
                RegisterUse::Unused
            }
        }
        // DSKSYNC, COP1LCH to COP2LCL.
        0x07E..=0x086 => RegisterUse::Write,
        // COPJMP1, COPJMP2.
        0x088 | 0x08A => RegisterUse::Strobe,
        // COPINS to ADKCON.
        0x08C..=0x09E => RegisterUse::Write,
        // The four audio channels: six registers and two unused addresses
        // each.
        0x0A0..=0x0DE => {
            if offset & 0x00E <= 0x00A {
                RegisterUse::Write
            } else {
                RegisterUse::Unused
            }
        }
        // BPL1PTH to BPL6PTL.
        0x0E0..=0x0F6 => RegisterUse::Write,
        // BPL7PTH to BPL8PTL.
        0x0F8..=0x0FE => aga,
        // BPLCON0 to BPLCON2.
        0x100..=0x104 => RegisterUse::Write,
        // BPLCON3.
        0x106 => enhanced,
        // BPL1MOD, BPL2MOD, BPL1DAT to BPL6DAT.
        0x108 | 0x10A | 0x110..=0x11A => RegisterUse::Write,
        // BPLCON4, CLXCON2, BPL7DAT, BPL8DAT, FMODE.
        0x10C | 0x10E | 0x11C | 0x11E | 0x1FC => aga,
        // The sprite pointers, positions and data; the colours.
        0x120..=0x1BE => RegisterUse::Write,
        // HTOTAL to VBSTOP, BEAMCON0 to DIWHIGH.
        0x1C0..=0x1CE | 0x1DC..=0x1E4 => enhanced,
        _ => RegisterUse::Unused,
    }
}

/// The kind of an access in the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AccessKind {
    /// A read from an address that no device answers. It gives 0 (see
    /// [`UNMAPPED_READ`](super::memory::UNMAPPED_READ)).
    UnmappedRead,
    /// A write to an address that no device answers. It is lost.
    UnmappedWrite,
    /// A write to the ROM, at its own addresses or through the overlay. It
    /// is lost.
    RomWrite,
    /// A read of a custom chip register that is only written, or of a
    /// strobe. No chip answers, and the read acts on the register (see
    /// [`READ_LOADS_WRITE_ONLY_REGISTER`](super::READ_LOADS_WRITE_ONLY_REGISTER)).
    WriteOnlyRegisterRead,
    /// A write to a custom chip register that is only read.
    ReadOnlyRegisterWrite,
    /// A read at an address in the register block where the chip set has
    /// no register.
    UnusedRegisterRead,
    /// A write to such an address.
    UnusedRegisterWrite,
}

impl AccessKind {
    /// All kinds, in the order of the record.
    pub const ALL: [AccessKind; 7] = [
        AccessKind::UnmappedRead,
        AccessKind::UnmappedWrite,
        AccessKind::RomWrite,
        AccessKind::WriteOnlyRegisterRead,
        AccessKind::ReadOnlyRegisterWrite,
        AccessKind::UnusedRegisterRead,
        AccessKind::UnusedRegisterWrite,
    ];

    /// A few words for a listing.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            AccessKind::UnmappedRead => "read, no device",
            AccessKind::UnmappedWrite => "write, no device",
            AccessKind::RomWrite => "write to ROM",
            AccessKind::WriteOnlyRegisterRead => "read of write-only register",
            AccessKind::ReadOnlyRegisterWrite => "write to read-only register",
            AccessKind::UnusedRegisterRead => "read of unused register",
            AccessKind::UnusedRegisterWrite => "write to unused register",
        }
    }

    /// Whether the kind is about a custom chip register (then accesses are
    /// counted per register) or about memory (then per block of 64 KB).
    #[must_use]
    pub const fn is_register(self) -> bool {
        !matches!(
            self,
            AccessKind::UnmappedRead | AccessKind::UnmappedWrite | AccessKind::RomWrite
        )
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// One line of the record: all accesses of one kind to one custom chip
/// register, or to one block of 64 KB of the address space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessRecord {
    /// The kind of the accesses.
    pub kind: AccessKind,
    /// The address of the first of them.
    pub first_address: u32,
    /// The lowest and the highest address among them. For a register both
    /// are in `$DFF000..=$DFF1FF`, whichever repetition of the register
    /// block was used.
    pub lowest: u32,
    /// See `lowest`.
    pub highest: u32,
    /// How many there were.
    pub count: u64,
    /// The address of the instruction that made the first one (the
    /// program counter before that instruction; for an access made by an
    /// exception sequence, of the instruction it interrupted).
    pub first_pc: u32,
    /// The processor's clock at the first one.
    pub first_clock: u64,
}

/// A value written to COLOR00 by the processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundWrite {
    /// The twelve bits of the colour.
    pub colour: u16,
    /// The processor's clock at the write.
    pub clock: u64,
    /// The address of the instruction that wrote it.
    pub pc: u32,
}

/// One access of the processor to a register of the custom chips or of an
/// 8520, as kept while [`Machine::watch_io`](super::Machine::watch_io) is
/// on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoAccess {
    /// The address the processor used.
    pub address: u32,
    /// A write; otherwise a read.
    pub write: bool,
    /// A byte access; otherwise a word.
    pub byte: bool,
    /// What was written, or what the read gave. It is a value of a
    /// hardware register, never a part of a program.
    pub value: u16,
    /// The address of the instruction that made the access.
    pub pc: u32,
    /// The processor's clock at the access.
    pub clock: u64,
}

/// Accesses of one instruction to one register, as kept while
/// [`Machine::watch_registers`](super::Machine::watch_registers) is on. The
/// many reads of a loop that waits for something are one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegisterRun {
    /// The address the processor used.
    pub address: u32,
    /// Writes; otherwise reads.
    pub write: bool,
    /// The address of the instruction.
    pub pc: u32,
    /// How many accesses there were.
    pub count: u32,
    /// The value of the first one, the value of the last one, and the lowest
    /// and the highest value among all. They are values of a hardware
    /// register, never a part of a program.
    pub first: u16,
    /// See `first`.
    pub last: u16,
    /// See `first`.
    pub lowest: u16,
    /// See `first`.
    pub highest: u16,
    /// The processor's clock at the first access and at the last one.
    pub clocks: (u64, u64),
}

/// The watch of chosen registers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RegisterWatch {
    /// The first and the last address of each range.
    ranges: Vec<(u32, u32)>,
    runs: Vec<RegisterRun>,
}

/// The most entries the watch of chosen registers keeps.
pub const REGISTER_RUNS_KEPT: usize = 4096;

/// How many of the last entries an access can belong to: a loop that waits
/// may read more than one register.
const OPEN_RUNS: usize = 4;

/// A blit the processor started, as kept while
/// [`Machine::watch_blits`](super::Machine::watch_blits) is on: the
/// blitter's registers at the write that started it. The three data
/// registers are left out, because after a blit they hold words of memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlitRecord {
    /// BLTCON0 and BLTCON1.
    pub control: [u16; 2],
    /// BLTAFWM and BLTALWM.
    pub masks: [u16; 2],
    /// The pointers of channels A, B, C and D.
    pub pointers: [u32; 4],
    /// The modulos of channels A, B, C and D.
    pub modulos: [u16; 4],
    /// The width in words.
    pub width: u16,
    /// The height in rows; in line mode, the length in pixels.
    pub height: u16,
    /// Another blit was still in progress, and was abandoned.
    pub while_running: bool,
    /// The address of the instruction that started it.
    pub pc: u32,
    /// The processor's clock at the start.
    pub clock: u64,
}

/// The most blits the watch keeps.
pub const BLITS_KEPT: usize = 16384;

/// Who writes to Chip memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipWriter {
    /// The processor.
    Processor,
    /// The blitter.
    Blitter,
    /// The disk DMA.
    Disk,
}

/// One line of the watch of Chip memory
/// ([`Machine::watch_chip_memory`](super::Machine::watch_chip_memory)). It
/// says who wrote where and when, not what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipEvent {
    /// Writes to the watched range: of one writer, each next to the one
    /// before it.
    Write {
        /// Who wrote.
        writer: ChipWriter,
        /// The address of the first write.
        first: u32,
        /// The address of the last one.
        last: u32,
        /// How many there were.
        count: u32,
        /// The address of the instruction that made the first one, if it
        /// was the processor; otherwise of the instruction in progress.
        pc: u32,
        /// The processor's clock at the first one.
        clock: u64,
    },
    /// The processor wrote DSKLEN.
    DiskLength {
        /// The value.
        value: u16,
        /// The disk pointer at that time.
        pointer: u32,
        /// The address of the instruction.
        pc: u32,
        /// The processor's clock.
        clock: u64,
    },
    /// One of the Copper's two location registers changed.
    CopperLocation {
        /// The registers COP1LC and COP2LC after the change.
        location: [u32; 2],
        /// The Copper changed it itself; otherwise the processor did.
        by_copper: bool,
        /// The Copper's program counter.
        copper_pc: u32,
        /// The address of the instruction in progress.
        pc: u32,
        /// The processor's clock.
        clock: u64,
    },
}

/// The watch of Chip memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ChipWatch {
    /// The first and the last address of the range.
    range: (u32, u32),
    events: Vec<ChipEvent>,
    /// For each writer, its last entry in `events`.
    open: [Option<usize>; 3],
}

/// The most events the watch of Chip memory keeps.
pub const CHIP_EVENTS_KEPT: usize = 4096;

/// The most register accesses the watch keeps.
pub const IO_ACCESSES_KEPT: usize = 4096;

/// The most changes of COLOR00 the record keeps.
pub const BACKGROUND_WRITES_KEPT: usize = 256;

const SLOTS: usize = 256;

/// The record. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessLog {
    /// Per kind, 256 slots: the register (offset / 2) or the 64 KB block.
    slots: Vec<Option<AccessRecord>>,
    background: Vec<BackgroundWrite>,
    background_dropped: u64,
    /// The watch of register accesses, if it is on.
    pub(super) io: Option<Vec<IoAccess>>,
    /// The watch of blits, if it is on.
    pub(super) blits: Option<Vec<BlitRecord>>,
    /// The watch of Chip memory, if it is on.
    chip: Option<ChipWatch>,
    /// The watch of chosen registers, if it is on.
    registers: Option<RegisterWatch>,
    /// The address of the instruction in progress.
    pub(super) pc: u32,
}

impl RegisterWatch {
    fn note(&mut self, access: &IoAccess) {
        let IoAccess {
            address,
            write,
            value,
            pc,
            clock,
            ..
        } = *access;
        if !self
            .ranges
            .iter()
            .any(|&(first, last)| (first..=last).contains(&address))
        {
            return;
        }
        if let Some(run) = self
            .runs
            .iter_mut()
            .rev()
            .take(OPEN_RUNS)
            .find(|run| (run.address, run.write, run.pc) == (address, write, pc))
        {
            run.count = run.count.saturating_add(1);
            run.last = value;
            run.lowest = run.lowest.min(value);
            run.highest = run.highest.max(value);
            run.clocks.1 = clock;
        } else if self.runs.len() < REGISTER_RUNS_KEPT {
            self.runs.push(RegisterRun {
                address,
                write,
                pc,
                count: 1,
                first: value,
                last: value,
                lowest: value,
                highest: value,
                clocks: (clock, clock),
            });
        }
    }
}

impl AccessLog {
    pub(super) fn new() -> Self {
        Self {
            slots: vec![None; SLOTS * AccessKind::ALL.len()],
            background: Vec::new(),
            background_dropped: 0,
            io: None,
            blits: None,
            chip: None,
            registers: None,
            pc: 0,
        }
    }

    /// Counts an access.
    #[cold]
    pub(super) fn note(&mut self, kind: AccessKind, address: u32, clock: u64) {
        let (slot, address) = if kind.is_register() {
            let offset = address & 0x1FF;
            ((offset >> 1) as usize, 0xDF_F000 | offset)
        } else {
            ((address >> 16 & 0xFF) as usize, address & 0xFF_FFFF)
        };
        let pc = self.pc;
        match &mut self.slots[kind.index() * SLOTS + slot] {
            Some(record) => {
                record.count += 1;
                record.lowest = record.lowest.min(address);
                record.highest = record.highest.max(address);
            }
            empty => {
                *empty = Some(AccessRecord {
                    kind,
                    first_address: address,
                    lowest: address,
                    highest: address,
                    count: 1,
                    first_pc: pc,
                    first_clock: clock,
                });
            }
        }
    }

    /// Notes a write to COLOR00 by the processor, if it changes the last
    /// value noted.
    #[cold]
    pub(super) fn note_background(&mut self, colour: u16, clock: u64) {
        let colour = colour & 0x0FFF;
        if self.background.last().is_some_and(|w| w.colour == colour) {
            return;
        }
        if self.background.len() >= BACKGROUND_WRITES_KEPT {
            self.background_dropped += 1;
            return;
        }
        self.background.push(BackgroundWrite {
            colour,
            clock,
            pc: self.pc,
        });
    }

    /// Adds a register access to the watches that are on and not full.
    #[cold]
    pub(super) fn note_io(&mut self, mut access: IoAccess) {
        access.pc = self.pc;
        if let Some(watch) = &mut self.registers {
            watch.note(&access);
        }
        if let Some(io) = &mut self.io
            && io.len() < IO_ACCESSES_KEPT
        {
            io.push(access);
        }
    }

    /// Switches the watch of chosen registers on, or with no ranges off, and
    /// empties it.
    pub(super) fn watch_registers(&mut self, ranges: &[(u32, u32)]) {
        self.registers = (!ranges.is_empty()).then(|| RegisterWatch {
            ranges: ranges.to_vec(),
            runs: Vec::new(),
        });
    }

    /// What the watch of chosen registers has kept since it was switched on
    /// with [`Machine::watch_registers`](super::Machine::watch_registers):
    /// the first [`REGISTER_RUNS_KEPT`] entries, in the order in which they
    /// began. Empty while the watch is off.
    #[must_use]
    pub fn register_runs(&self) -> &[RegisterRun] {
        self.registers.as_ref().map_or(&[], |watch| &watch.runs)
    }

    /// Switches the watch of Chip memory on for a range of addresses, or
    /// off, and empties it.
    pub(super) fn watch_chip(&mut self, range: Option<(u32, u32)>) {
        self.chip = range.map(|range| ChipWatch {
            range,
            events: Vec::new(),
            open: [None; 3],
        });
    }

    /// Adds a write to Chip memory to the watch, if it is on, not full, and
    /// the address is in its range.
    #[cold]
    pub(super) fn note_chip_write(&mut self, writer: ChipWriter, address: u32, clock: u64) {
        let Some(watch) = &mut self.chip else {
            return;
        };
        if address < watch.range.0 || address > watch.range.1 {
            return;
        }
        let open = &mut watch.open[writer as usize];
        if let Some(index) = *open
            && let ChipEvent::Write { last, count, .. } = &mut watch.events[index]
            && last.abs_diff(address) <= 2
        {
            *last = address;
            *count += 1;
            return;
        }
        if watch.events.len() < CHIP_EVENTS_KEPT {
            *open = Some(watch.events.len());
            watch.events.push(ChipEvent::Write {
                writer,
                first: address,
                last: address,
                count: 1,
                pc: self.pc,
                clock,
            });
        }
    }

    /// Adds a write of DSKLEN to the watch of Chip memory.
    #[cold]
    pub(super) fn note_disk_length(&mut self, value: u16, pointer: u32, clock: u64) {
        let pc = self.pc;
        self.note_chip_event(ChipEvent::DiskLength {
            value,
            pointer,
            pc,
            clock,
        });
    }

    /// Adds a change of the Copper's location registers to the watch of
    /// Chip memory.
    #[cold]
    pub(super) fn note_copper_location(
        &mut self,
        location: [u32; 2],
        by_copper: bool,
        copper_pc: u32,
        clock: u64,
    ) {
        let pc = self.pc;
        self.note_chip_event(ChipEvent::CopperLocation {
            location,
            by_copper,
            copper_pc,
            pc,
            clock,
        });
    }

    fn note_chip_event(&mut self, event: ChipEvent) {
        if let Some(watch) = &mut self.chip
            && watch.events.len() < CHIP_EVENTS_KEPT
        {
            watch.events.push(event);
        }
    }

    /// What the watch of Chip memory has kept since it was switched on with
    /// [`Machine::watch_chip_memory`](super::Machine::watch_chip_memory):
    /// the first [`CHIP_EVENTS_KEPT`] events, in the order in which they
    /// began. Empty while the watch is off.
    #[must_use]
    pub fn chip_events(&self) -> &[ChipEvent] {
        self.chip.as_ref().map_or(&[], |watch| &watch.events)
    }

    /// Adds a blit to the watch, if it is on and not full.
    #[cold]
    pub(super) fn note_blit(&mut self, mut blit: BlitRecord) {
        blit.pc = self.pc;
        if let Some(blits) = &mut self.blits
            && blits.len() < BLITS_KEPT
        {
            blits.push(blit);
        }
    }

    /// The blits kept since the watch was switched on with
    /// [`Machine::watch_blits`](super::Machine::watch_blits): the first
    /// [`BLITS_KEPT`] the processor started, in order. Blits the Copper
    /// starts are not among them. Empty while the watch is off.
    #[must_use]
    pub fn blits(&self) -> &[BlitRecord] {
        self.blits.as_deref().unwrap_or(&[])
    }

    /// The register accesses kept since the watch was switched on with
    /// [`Machine::watch_io`](super::Machine::watch_io): the first
    /// [`IO_ACCESSES_KEPT`] of them, in order. Empty while the watch is
    /// off.
    #[must_use]
    pub fn io_accesses(&self) -> &[IoAccess] {
        self.io.as_deref().unwrap_or(&[])
    }

    /// The lines of the record, in the order in which their first accesses
    /// happened.
    #[must_use]
    pub fn records(&self) -> Vec<AccessRecord> {
        let mut records: Vec<AccessRecord> = self.slots.iter().flatten().copied().collect();
        records.sort_by_key(|record| (record.first_clock, record.kind, record.first_address));
        records
    }

    /// How many accesses of `kind` there were in all.
    #[must_use]
    pub fn count(&self, kind: AccessKind) -> u64 {
        let from = kind.index() * SLOTS;
        self.slots[from..from + SLOTS]
            .iter()
            .flatten()
            .map(|record| record.count)
            .sum()
    }

    /// Whether nothing has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none) && self.background.is_empty()
    }

    /// The values the processor wrote to COLOR00, each time the value
    /// changed: the first [`BACKGROUND_WRITES_KEPT`] of them. Writes by the
    /// Copper are not in it.
    #[must_use]
    pub fn background_writes(&self) -> &[BackgroundWrite] {
        &self.background
    }

    /// How many changes of COLOR00 were left out because the list was
    /// full.
    #[must_use]
    pub fn background_writes_dropped(&self) -> u64 {
        self.background_dropped
    }
}
