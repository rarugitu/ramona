//! What the tests share: a random number generator, synthetic disk images,
//! and a small machine around the controller that plays the parts of the
//! CIA port and of the chip that owns the DMA slots.
//!
//! Nothing here is taken from the implementation: the numbers are derived
//! again from the manuals, so that a slip in the code under test is not
//! repeated in its tests.

#![allow(dead_code)]

use ramona_core::floppy::{Disk, DiskController, DiskDma, DriveKind};
use ramona_disk::adf::{ADF_SIZE, TRACK_SIZE};
use ramona_disk::mfm::MfmTrack;

/// Colour clocks per second of a PAL machine (AHRM, chapter 2).
pub const PAL_CLOCK: u64 = 3_546_895;

/// One revolution at 300 revolutions per minute is a fifth of a second.
pub const REVOLUTION_CCKS: u64 = PAL_CLOCK / 5;

/// The bit cells of a nominal track: 200 ms of cells of 2 microseconds.
pub const TRACK_BITS: u64 = 100_000;

/// A PAL line has 227 colour clocks (AHRM, chapter 6: "227.5 color clocks"
/// is the NTSC figure; the test only needs a line of about 64
/// microseconds).
pub const LINE_CCKS: u32 = 227;

/// The three disk slots of a line as AHRM, figure 6-9, draws them: every
/// second colour clock at the mark $08.
pub const SLOTS_FIGURE: [u32; 3] = [0x08, 0x0A, 0x0C];

/// Three slots spread over the line. No machine has them there; the
/// controller must not depend on where the slots are.
pub const SLOTS_SPREAD: [u32; 3] = [20, 95, 170];

// The bits of port B of CIA-B (AHRM, chapter 8, table 8-5).
pub const MOTOR: u8 = 0x80;
pub const SIDE: u8 = 0x04;
pub const DIRECTION: u8 = 0x02;
pub const STEP: u8 = 0x01;

/// The select bit of a drive.
pub fn select_bit(unit: usize) -> u8 {
    0x08 << unit
}

// The bits of port A of CIA-A (AHRM, chapter 8, table 8-5).
pub const RDY: u8 = 0x20;
pub const TK0: u8 = 0x10;
pub const WPRO: u8 = 0x08;
pub const CHNG: u8 = 0x04;

// Custom-chip register offsets (AHRM, appendix A).
pub const DSKDATR: u16 = 0x008;
pub const DSKBYTR: u16 = 0x01A;
pub const DSKLEN: u16 = 0x024;
pub const DSKDAT: u16 = 0x026;
pub const DSKSYNC: u16 = 0x07E;
pub const ADKCON: u16 = 0x09E;

// ADKCON bits (AHRM, chapter 8, table 8-8).
pub const ADK_SET: u16 = 0x8000;
pub const ADK_WORDSYNC: u16 = 0x0400;
pub const ADK_MSBSYNC: u16 = 0x0200;
pub const ADK_FAST: u16 = 0x0100;

/// DMACON with DMAEN (bit 9) and DSKEN (bit 4) set (AHRM, appendix A).
pub const DMACON_DISK: u16 = 0x0210;

/// The MFM sync mark (AHRM, chapter 8, "DSKSYNC").
pub const SYNC: u16 = 0x4489;

/// SplitMix64: a small generator with a fixed sequence per seed.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `limit`.
    pub fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// A disk image of random bytes: no real disk, but every sector differs.
pub fn synthetic_adf(seed: u64) -> Vec<u8> {
    Rng(seed).bytes(ADF_SIZE)
}

/// The data of one track of an image.
pub fn track_of(image: &[u8], track: usize) -> &[u8] {
    &image[track * TRACK_SIZE..(track + 1) * TRACK_SIZE]
}

/// The bit cells of a track as the words that pass under the head from
/// bit `start` on.
pub fn words_from(track: &MfmTrack, start: usize, count: usize) -> Vec<u16> {
    (0..count).map(|n| track.word(start + 16 * n)).collect()
}

/// The controller with what surrounds it in a machine.
pub struct Machine {
    pub ctl: DiskController,
    /// The output of port B of CIA-B.
    pub port: u8,
    /// Chip memory, in words.
    pub memory: Vec<u16>,
    /// DSKPT, in words.
    pub pointer: usize,
    /// The horizontal position of the beam.
    pub hpos: u32,
    pub slots: [u32; 3],
    /// Colour clocks since the start.
    pub now: u64,
    /// Words moved by DMA since the start.
    pub words_moved: u64,
    pub dskblk_count: u64,
    /// When DSKBLK was raised last.
    pub dskblk_at: Option<u64>,
    pub dsksyn_count: u64,
    /// The times of all index pulses.
    pub index_at: Vec<u64>,
}

impl Machine {
    /// A PAL machine with one drive, DF0.
    pub fn new() -> Machine {
        Machine::with(DiskController::new())
    }

    /// A PAL machine with four drives.
    pub fn four_drives() -> Machine {
        Machine::with(
            DiskController::with_clock(PAL_CLOCK as u32, [DriveKind::Standard35; 4]).unwrap(),
        )
    }

    pub fn with(ctl: DiskController) -> Machine {
        Machine {
            ctl,
            port: 0xFF,
            memory: vec![0; 0x10000],
            pointer: 0,
            hpos: 0,
            slots: SLOTS_FIGURE,
            now: 0,
            words_moved: 0,
            dskblk_count: 0,
            dskblk_at: None,
            dsksyn_count: 0,
            index_at: Vec::new(),
        }
    }

    /// A machine with a disk made from `image` in DF0.
    pub fn with_disk(image: &[u8]) -> Machine {
        let mut machine = Machine::new();
        machine.insert(0, image);
        machine
    }

    pub fn insert(&mut self, unit: usize, image: &[u8]) {
        let disk = Disk::from_adf_bytes(image).expect("an image of standard size");
        assert!(self.ctl.insert_disk(unit, disk).is_ok());
    }

    /// One write to the port of CIA-B.
    pub fn write_port(&mut self, value: u8) {
        self.port = value;
        self.ctl.set_control_lines(value);
    }

    pub fn set_bits(&mut self, bits: u8) {
        self.write_port(self.port | bits);
    }

    pub fn clear_bits(&mut self, bits: u8) {
        self.write_port(self.port & !bits);
    }

    pub fn deselect_all(&mut self) {
        self.set_bits(0x78);
    }

    /// Selects one drive and no other.
    pub fn select(&mut self, unit: usize) {
        self.deselect_all();
        self.clear_bits(select_bit(unit));
    }

    /// Switches a motor as AHRM, appendix H, MTRXD-, prescribes: deselect,
    /// set the motor line, select. The drive stays selected.
    pub fn motor(&mut self, unit: usize, on: bool) {
        self.deselect_all();
        if on {
            self.clear_bits(MOTOR);
        } else {
            self.set_bits(MOTOR);
        }
        self.clear_bits(select_bit(unit));
    }

    /// One step pulse to the selected drives: the direction in a write of
    /// its own, then "high, momentarily low, then high" (AHRM, chapter 8,
    /// table 8-5).
    pub fn step(&mut self, outward: bool) {
        if outward {
            self.set_bits(DIRECTION);
        } else {
            self.clear_bits(DIRECTION);
        }
        self.clear_bits(STEP);
        self.set_bits(STEP);
    }

    /// Steps the selected drive to a cylinder, from wherever it is.
    pub fn seek(&mut self, unit: usize, cylinder: u8) {
        loop {
            let at = self.ctl.drive(unit).unwrap().cylinder();
            if at == cylinder {
                break;
            }
            self.step(at > cylinder);
        }
    }

    /// Chooses the side: the line is low for side 1 (AHRM, appendix H).
    pub fn side(&mut self, side: u8) {
        if side == 1 {
            self.clear_bits(SIDE);
        } else {
            self.set_bits(SIDE);
        }
    }

    /// The four status lines as port A of CIA-A reads them.
    pub fn status(&self) -> u8 {
        self.ctl.status_lines()
    }

    /// Whether a status line is asserted (low).
    pub fn low(&self, line: u8) -> bool {
        self.status() & line == 0
    }

    /// One colour clock: the controller, then a DMA slot if the beam is in
    /// one, then the signals.
    pub fn tick(&mut self) {
        self.ctl.tick();
        if self.slots.contains(&self.hpos) {
            match self.ctl.disk_dma_request() {
                Some(DiskDma::Read) => {
                    let word = self.ctl.disk_dma_read_word();
                    self.memory[self.pointer] = word;
                    self.pointer += 1;
                    self.words_moved += 1;
                }
                Some(DiskDma::Write) => {
                    let word = self.memory[self.pointer];
                    self.pointer += 1;
                    self.ctl.disk_dma_write_word(word);
                    self.words_moved += 1;
                }
                None => {}
            }
        }
        self.hpos = (self.hpos + 1) % LINE_CCKS;
        self.now += 1;
        if self.ctl.take_dskblk() {
            self.dskblk_count += 1;
            self.dskblk_at = Some(self.now);
        }
        if self.ctl.take_dsksyn() {
            self.dsksyn_count += 1;
        }
        if self.ctl.take_index_pulse() {
            self.index_at.push(self.now);
        }
    }

    pub fn run(&mut self, ccks: u64) {
        for _ in 0..ccks {
            self.tick();
        }
    }

    /// Runs until DSKBLK is raised, for at most `limit` colour clocks.
    /// Says whether it was raised.
    pub fn run_until_dskblk(&mut self, limit: u64) -> bool {
        let before = self.dskblk_count;
        for _ in 0..limit {
            self.tick();
            if self.dskblk_count != before {
                return true;
            }
        }
        false
    }

    pub fn write_reg(&mut self, offset: u16, value: u16) {
        self.ctl.write_register(offset, value);
    }

    /// Enables disk DMA in DMACON and the fast bit rate, as every MFM
    /// transfer needs them.
    pub fn enable_mfm(&mut self) {
        self.ctl.set_dmacon(DMACON_DISK);
        self.write_reg(ADKCON, ADK_SET | ADK_FAST);
    }

    /// Starts a transfer the way AHRM, chapter 8, "DSKLEN", prescribes:
    /// $4000, then the value twice. `pointer` is where DSKPT points.
    pub fn start_dma(&mut self, pointer: usize, words: u16, write: bool) {
        self.pointer = pointer;
        let value = 0x8000 | if write { 0x4000 } else { 0 } | words;
        self.write_reg(DSKLEN, 0x4000);
        self.write_reg(DSKLEN, value);
        self.write_reg(DSKLEN, value);
    }

    /// "After the DMA is complete, set the DSKLEN register back to $4000".
    pub fn stop_dma(&mut self) {
        self.write_reg(DSKLEN, 0x4000);
    }

    /// Motor on, drive selected, head on a track, and time for the motor
    /// to come up to speed.
    pub fn spin_up(&mut self, unit: usize, cylinder: u8, side: u8) {
        self.motor(unit, true);
        self.seek(unit, cylinder);
        self.side(side);
        while !self.low(RDY) {
            self.run(1000);
            assert!(self.now < 2 * PAL_CLOCK, "the drive never became ready");
        }
    }
}
