//! The disk controller of the Paula chip, with its four drives.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

use super::drive::{Disk, Drive, DriveKind, MAX_TRACK_BITS, Rotation};
use super::{ControlLines, DRIVES, PAL_CCKS_PER_SECOND, REVOLUTIONS_PER_SECOND};

// ---------------------------------------------------------------------------
// Registers
// ---------------------------------------------------------------------------

/// The offset of `DSKDATR`, "Disk DMA data read (early read dummy address)"
/// (AHRM, appendix A).
pub const REG_DSKDATR: u16 = 0x008;
/// The offset of `DSKBYTR`, "Disk data byte and status read" (AHRM,
/// appendix A).
pub const REG_DSKBYTR: u16 = 0x01A;
/// The offset of `DSKLEN`, "Disk length" (AHRM, appendix A).
pub const REG_DSKLEN: u16 = 0x024;
/// The offset of `DSKDAT`, "Disk DMA data write" (AHRM, appendix A).
pub const REG_DSKDAT: u16 = 0x026;
/// The offset of `DSKSYNC`, "Disk sync register" (AHRM, appendix A).
pub const REG_DSKSYNC: u16 = 0x07E;
/// The offset of `ADKCON`, "Audio, disk, control write" (AHRM, appendix A).
pub const REG_ADKCON: u16 = 0x09E;

/// The bits of `ADKCON` that belong to the disk controller: `PRECOMP1`,
/// `PRECOMP0`, `MFMPREC`, `WORDSYNC`, `MSBSYNC` and `FAST` (AHRM, chapter 8,
/// table 8-8). Bit 11 between them is `UARTBRK`, of the serial port.
pub const ADKCON_DISK_BITS: u16 = 0x7700;

// AHRM, chapter 8, table 8-8.
const ADKCON_SET: u16 = 0x8000;
const ADKCON_WORDSYNC: u16 = 0x0400;
const ADKCON_MSBSYNC: u16 = 0x0200;
const ADKCON_FAST: u16 = 0x0100;

// AHRM, chapter 8, table 8-6.
const DSKLEN_DMAEN: u16 = 0x8000;
const DSKLEN_WRITE: u16 = 0x4000;
const DSKLEN_LENGTH: u16 = 0x3FFF;

// AHRM, chapter 8, table 8-7.
const DSKBYTR_DSKBYT: u16 = 0x8000;
const DSKBYTR_DMAON: u16 = 0x4000;
const DSKBYTR_DISKWRITE: u16 = 0x2000;
const DSKBYTR_WORDEQUAL: u16 = 0x1000;

// AHRM, appendix A, DMACON: "09 DMAEN Enable all DMA below", "04 DSKEN Disk
// DMA enable".
const DMACON_DMAEN: u16 = 0x0200;
const DMACON_DSKEN: u16 = 0x0010;

/// How many words the controller holds between its shift register and the
/// DMA slots.
///
// UNDOCUMENTED: the manuals name one buffer, DSKDAT ("the disk DMA data
// buffer. It contains two bytes of data", AHRM, appendix A), and do not say
// what stands between the bit stream and the DMA slots. Something must. A
// word arrives every 32 microseconds, two in the 64 microseconds of a line,
// and the line has "3 cycles for disk DMA" (AHRM, chapter 6), which figure
// 6-9 (page 195) draws close together near the start of the line: three
// boxes, one every second colour clock, at the mark $08, right after the
// four of the memory refresh. So the words of a whole line have to wait.
// Here they wait in a queue of three words, as many as a line has slots:
// two would do for a track of exactly the nominal length, and the third
// lets all three slots be used when a track is a little denser. A word that
// arrives while the queue is full is lost.
pub const DMA_FIFO_WORDS: usize = 3;

/// How many bit cells at the end of a write are not recorded.
///
/// AHRM, chapter 8, "DSKLEN": "There is a hardware bug that causes the last
/// three bits of data sent to the disk to be lost."
pub const WRITE_LOST_BITS: u8 = 3;

/// What the disk controller wants from a DMA slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskDma {
    /// The controller has a word from the disk for memory: take it with
    /// [`DiskController::disk_dma_read_word`].
    Read,
    /// The controller wants the next word from memory for the disk: give it
    /// with [`DiskController::disk_dma_write_word`].
    Write,
}

const NO_DRIVE: u8 = u8::MAX;

/// The disk controller and the four drives on its cable.
///
/// # What the machine does with it
///
/// - It calls [`tick`](Self::tick) once per colour clock, or
///   [`advance`](Self::advance) for several at once.
/// - It passes on every change of the output of port B of CIA-B with
///   [`set_control_lines`](Self::set_control_lines), and reads the four
///   lines for port A of CIA-A with [`status_lines`](Self::status_lines).
/// - It passes on writes to the custom-chip registers of the disk with
///   [`write_register`](Self::write_register), reads with
///   [`read_register`](Self::read_register), and every change of `DMACON`
///   with [`set_dmacon`](Self::set_dmacon).
/// - It takes what the controller signals:
///   [`take_dskblk`](Self::take_dskblk) and
///   [`take_dsksyn`](Self::take_dsksyn) set the bits `DSKBLK` and `DSKSYN`
///   of `INTREQ`, and [`take_index_pulse`](Self::take_index_pulse) is a
///   pulse on the `FLAG` pin of CIA-B.
///
/// # The DMA protocol
///
/// Memory belongs to the chip that owns the DMA slots, and so does the
/// pointer `DSKPT`. A line has three slots for the disk (AHRM, chapter 6:
/// "3 cycles for disk DMA", and figure 6-9 for their places). In each of
/// them:
///
/// 1. The scheduler calls [`disk_dma_request`](Self::disk_dma_request). The
///    answer already takes the enable bits of `DMACON` into account.
/// 2. On [`DiskDma::Read`] it calls
///    [`disk_dma_read_word`](Self::disk_dma_read_word) once, stores the
///    word at `DSKPT` and adds 2 to `DSKPT`.
/// 3. On [`DiskDma::Write`] it reads the word at `DSKPT`, adds 2 to `DSKPT`
///    and calls [`disk_dma_write_word`](Self::disk_dma_write_word) once
///    with the word.
/// 4. On `None` the slot is free for others.
///
/// One slot moves at most one word. The controller counts the length of
/// `DSKLEN` down with every word and raises `DSKBLK` at the end (AHRM,
/// chapter 8: "As each data word is transferred, the length value is
/// decremented ... When the length value counts down to 0, the transfer
/// stops"). A call of one of the two word functions that no request
/// preceded changes nothing.
///
/// # The path of the data
///
/// The bit cells come from one drive: the selected one.
///
// UNDOCUMENTED: what the controller receives when several drives are
// selected at once. Here the bit cells of the selected drive with the lowest
// number go through the shift register; the other selected drives still
// step, give their index pulses and pull the status lines.
//
// Not modelled: writing to several drives at once. AHRM, appendix H,
// DKWDB-: "The system drives write data to all disks via this signal ...
// Data is written only to selected drives." Here a write reaches only the
// selected drive with the lowest number.
//
// UNDOCUMENTED: how the controller recovers the bit clock from the read
// line. Here it is locked to the disk: the shift register moves by one bit
// each time a bit cell ends under the head, so a track of any length is
// read without a slip. For a nominal track that is every 2 microseconds.
///
/// **Reading.** Each bit cell is shifted into a 16-bit shift register.
/// Every eight bits the low byte goes to `DSKBYTR` and its flag `DSKBYT` is
/// set; every 16 bits a word is complete. After each bit the register is
/// compared with `DSKSYNC`; a match raises `DSKSYN`, whatever the state of
/// `WORDSYNC` and of DMA (AHRM, chapter 8, "DSKSYNC": "The DSKSYNC bit in
/// INTREQ is independent of the WORDSYNC enable"). With `WORDSYNC` set, a
/// match also restarts the count of bits, so that the next word begins with
/// the bit after the sync word.
///
/// During a DMA read the complete words go into the queue for the DMA
/// slots. With `WORDSYNC` set, that begins only after the first match, and
/// the word that matched is not stored (same section: "no data is
/// transferred until a word is found in the input stream that matches the
/// word in the DSKSYNC register. On read, DMA will start with the following
/// word from the disk. During disk read DMA, the controller will resync
/// every time the word match is found"). Later sync words that arrive as
/// complete words are data like any other and are stored: the standard
/// track has two in a row, and a read that starts on the first one begins
/// with the second.
///
// UNDOCUMENTED: whether the count of bits is restarted by a match only
// during a DMA read or always while WORDSYNC is set. Here it is always, so
// that the bytes of DSKBYTR are aligned in the same way as the words of a
// transfer.
//
// UNDOCUMENTED: what happens to a word that is cut short by a match in its
// middle. Here its bits are dropped; the next word starts after the match.
//
// UNDOCUMENTED: at which bit a read without WORDSYNC begins. Here the count
// of bits runs on from whatever it was: starting DMA does not restart it.
///
/// **Writing.** During a DMA write the words from memory go through the
/// queue into the same shift register and leave it bit by bit, the most
/// significant bit first, each onto the bit cell that passes under the
/// head. The controller does not change them: "The raw MFM data that must
/// be presented to the disk controller will be twice as large as the
/// unencoded data" (AHRM, chapter 8), and encoding is the work of software.
/// The last [`WRITE_LOST_BITS`] bits of the last word are not recorded.
///
// UNDOCUMENTED: when the write gate opens and closes. AHRM, chapter 8,
// figure 8-7 "Amiga Floppy Disk Write Timing" (page 242; its caption is
// misprinted as "Figure 1-7"), shows write data beginning "8us max" after
// the gate opens and the gate closing "8us max" after the data ends, and
// no more. Here the gate is as tight as it can be: a bit cell is recorded
// only when the shift register has a bit from memory for it. Before the
// first word has arrived, and if memory does not deliver in time, the cells
// pass unchanged.
//
// UNDOCUMENTED: what the read side does during a write. Here it stands
// still: from the start of a write transfer until the write of DSKLEN that
// ends it, nothing is shifted in, DSKBYTR gets no bytes and DSKSYN is not
// raised.
///
/// A transfer moves with the disk. While the motor of the selected drive is
/// off, or the drive is empty, no bit cells arrive: a read gets no words, a
/// write records none, and `DSKBLK` does not come until the disk turns
/// again.
///
/// The precompensation bits of `ADKCON` are accepted and have no effect:
/// they move flux changes by 140 to 560 nanoseconds within a bit cell
/// (table 8-8), and a bit cell is the smallest thing this model knows.
/// `MFMPREC` only chooses the kind of precompensation.
///
/// # Registers after reset
///
// UNDOCUMENTED: the manuals give no reset values for these registers. Here
// they are all 0, and so are the bits of DMACON as the controller knows
// them: DMA off, read mode, length 0, DSKSYNC 0, slow bit rate, no
// synchronisation. The shift register and the flags are cleared, the queue
// is empty and nothing is pending.
///
/// The lines to the drives are all high (nothing selected) and the motors
/// are off: "All drive motors turn off after system reset" (AHRM, chapter
/// 8, table 8-5). A reset moves no head and removes no disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskController {
    drives: [Drive; DRIVES],
    lines: ControlLines,
    /// One bit per drive in which time changes something (motor on).
    active: u8,
    /// The drive whose bit cells go through the shift register, or
    /// `NO_DRIVE`.
    data_drive: u8,

    /// DMAEN and DSKEN of DMACON are both set.
    dmacon_enabled: bool,
    /// The disk bits of ADKCON.
    adkcon: u16,
    dsksync: u16,
    /// DSKLEN as written, with the length counting down.
    dsklen: u16,
    /// DMAEN was set in the last two writes of DSKLEN.
    started: bool,
    /// The sync word that a read with WORDSYNC waits for has been seen.
    synced: bool,

    /// The data shift register.
    shift: u16,
    /// Bits shifted in since the last word boundary, 0 to 15.
    bit_count: u8,
    /// Bits of the word in the shift register that are still to be written.
    out_bits: u8,
    /// At the slow bit rate: the second bit cell of a bit is next.
    second_half: bool,
    /// At the slow bit rate: what the first bit cell of the bit was (read),
    /// or whether it was recorded (write).
    first_half: bool,

    /// The data byte of DSKBYTR.
    byte: u8,
    /// DSKBYT of DSKBYTR.
    byte_ready: bool,
    /// WORDEQUAL of DSKBYTR.
    word_equal: bool,

    /// The queue between the shift register and the DMA slots, the oldest
    /// word first.
    fifo: [u16; DMA_FIFO_WORDS],
    fifo_len: u8,
    /// The word that passed last between the queue and the shift register
    /// or memory: what DSKDATR shows.
    data_buffer: u16,

    dskblk: bool,
    dsksyn: bool,
    index_pulse: bool,
}

impl Default for DiskController {
    fn default() -> Self {
        DiskController::new()
    }
}

impl DiskController {
    /// The controller of a PAL machine after power-on, with a standard
    /// drive as DF0 and nothing connected as DF1 to DF3.
    pub fn new() -> DiskController {
        DiskController::build(
            PAL_CCKS_PER_SECOND,
            [
                DriveKind::Standard35,
                DriveKind::NotConnected,
                DriveKind::NotConnected,
                DriveKind::NotConnected,
            ],
        )
    }

    /// The controller after power-on for a machine with `ccks_per_second`
    /// colour clocks per second and the given drives, DF0 first.
    ///
    /// `None` if the clock is slower than one million colour clocks per
    /// second or not below 2^31: the rotation arithmetic is made for the
    /// clocks of real machines ([`PAL_CCKS_PER_SECOND`],
    /// [`super::NTSC_CCKS_PER_SECOND`]).
    pub fn with_clock(ccks_per_second: u32, drives: [DriveKind; DRIVES]) -> Option<DiskController> {
        // At most one bit cell per colour clock, and no overflow of the
        // accumulator.
        let slowest = REVOLUTIONS_PER_SECOND * MAX_TRACK_BITS as u32;
        (slowest..1 << 31)
            .contains(&ccks_per_second)
            .then(|| DiskController::build(ccks_per_second, drives))
    }

    fn build(ccks_per_second: u32, drives: [DriveKind; DRIVES]) -> DiskController {
        DiskController {
            drives: drives.map(|kind| Drive::new(kind, ccks_per_second)),
            lines: ControlLines::IDLE,
            active: 0,
            data_drive: NO_DRIVE,
            dmacon_enabled: false,
            adkcon: 0,
            dsksync: 0,
            dsklen: 0,
            started: false,
            synced: false,
            shift: 0,
            bit_count: 0,
            out_bits: 0,
            second_half: false,
            first_half: false,
            byte: 0,
            byte_ready: false,
            word_equal: false,
            fifo: [0; DMA_FIFO_WORDS],
            fifo_len: 0,
            data_buffer: 0,
            dskblk: false,
            dsksyn: false,
            index_pulse: false,
        }
    }

    /// The system reset: the registers and the lines to the drives go to
    /// the state described at [`DiskController`], and the motors stop. The
    /// disks, the heads, the rotational positions and the disk-change
    /// latches stay as they are.
    ///
    /// The machine has to pass on the state of `DMACON` and of the port of
    /// CIA-B after their own resets only if they differ from all zeros and
    /// all ones.
    pub fn reset(&mut self) {
        for drive in &mut self.drives {
            drive.reset();
        }
        self.lines = ControlLines::IDLE;
        self.lines_changed();
        self.dmacon_enabled = false;
        self.adkcon = 0;
        self.dsksync = 0;
        self.dsklen = 0;
        self.started = false;
        self.synced = false;
        self.shift = 0;
        self.bit_count = 0;
        self.out_bits = 0;
        self.second_half = false;
        self.first_half = false;
        self.byte = 0;
        self.byte_ready = false;
        self.word_equal = false;
        self.fifo = [0; DMA_FIFO_WORDS];
        self.fifo_len = 0;
        self.data_buffer = 0;
        self.dskblk = false;
        self.dsksyn = false;
        self.index_pulse = false;
    }

    // -- Drives and disks -----------------------------------------------------

    /// Drive `unit` (0 to 3, DF0 to DF3), or `None` for any other number.
    pub fn drive(&self, unit: usize) -> Option<&Drive> {
        self.drives.get(unit)
    }

    /// Connects a drive of the given kind as drive `unit`, or takes the
    /// drive away with [`DriveKind::NotConnected`]. The drive starts as
    /// after power-on, except that a disk and the head stay where they are,
    /// and it sees the lines of the cable as they are at that moment. Does
    /// nothing for a unit that does not exist or a kind that is already
    /// there.
    pub fn connect_drive(&mut self, unit: usize, kind: DriveKind) {
        if let Some(drive) = self.drives.get_mut(unit)
            && drive.kind() != kind
        {
            drive.set_kind(kind);
            drive.set_lines(self.lines.selected(unit), self.lines);
            self.lines_changed();
        }
    }

    /// Puts `disk` into drive `unit`, at any time, and gives back the disk
    /// that was in the drive. If there is no such unit, the disk comes back
    /// as the error.
    ///
    /// The drive notes the change of disk: see
    /// [`status_lines`](Self::status_lines).
    pub fn insert_disk(&mut self, unit: usize, disk: Disk) -> Result<Option<Disk>, Disk> {
        match self.drives.get_mut(unit) {
            Some(drive) => Ok(drive.insert_disk(disk)),
            None => Err(disk),
        }
    }

    /// Takes the disk out of drive `unit`, at any time, and returns it with
    /// its record of written tracks.
    pub fn eject_disk(&mut self, unit: usize) -> Option<Disk> {
        self.drives.get_mut(unit)?.eject_disk()
    }

    /// The disk in drive `unit`.
    pub fn disk(&self, unit: usize) -> Option<&Disk> {
        self.drives.get(unit)?.disk()
    }

    /// The disk in drive `unit`, for the host: to mark written tracks as
    /// saved or to move the write-protect tab.
    pub fn disk_mut(&mut self, unit: usize) -> Option<&mut Disk> {
        self.drives.get_mut(unit)?.disk_mut()
    }

    // -- The lines of the drive cable ----------------------------------------

    /// Takes the byte that port B of CIA-B (`$BFD100`) puts out: motor,
    /// the four select lines, side, direction and step. See
    /// [`ControlLines`] for the bits. Call it whenever the output changes.
    ///
    /// What the drives make of the lines:
    ///
    /// - A drive takes over the motor line when it becomes selected, and at
    ///   no other time (AHRM, chapter 8, table 8-5: "Each drive will latch
    ///   the motor signal at the time its select signal turns on").
    /// - A selected drive moves its heads by one cylinder at the end of a
    ///   step pulse, when the step line goes back from low to high (AHRM,
    ///   chapter 8, figure 8-8), in the direction of the direction line,
    ///   and stays where it is at cylinder 0 and at cylinder 79.
    /// - While its motor is off, a drive puts the next bit of its
    ///   identification on `RDY*` each time it becomes selected.
    pub fn set_control_lines(&mut self, port_b: u8) {
        let lines = ControlLines(port_b);
        self.lines = lines;
        for (unit, drive) in self.drives.iter_mut().enumerate() {
            drive.set_lines(lines.selected(unit), lines);
        }
        self.lines_changed();
    }

    /// For a controller from a saved state: the lines to the drives are as
    /// port B of CIA-B puts them out, and each drive has seen them. Unlike
    /// [`set_control_lines`](Self::set_control_lines) this is no change of
    /// the lines: no motor is switched and no head steps.
    pub(crate) fn restore_control_lines(&mut self, port_b: u8) {
        let lines = ControlLines(port_b);
        self.lines = lines;
        for (unit, drive) in self.drives.iter_mut().enumerate() {
            drive.restore_lines(lines.selected(unit), lines);
        }
        self.lines_changed();
    }

    /// The lines to the drives as they were given last.
    pub fn control_lines(&self) -> ControlLines {
        self.lines
    }

    /// Brings the two summaries of the drives up to date.
    fn lines_changed(&mut self) {
        self.active = 0;
        self.data_drive = NO_DRIVE;
        for (unit, drive) in self.drives.iter().enumerate() {
            if drive.is_active() {
                self.active |= 1 << unit;
            }
            if drive.is_selected() && self.data_drive == NO_DRIVE {
                self.data_drive = unit as u8;
            }
        }
    }

    /// The four lines from the drives as port A of CIA-A (`$BFE001`) reads
    /// them: `RDY*` in bit 5, `TK0*` in bit 4, `WPRO*` in bit 3 and `CHNG*`
    /// in bit 2 (the constants `STATUS_*` of this module). A line that is
    /// asserted is 0. All other bits of the result are 1.
    ///
    /// The lines are shared: a line is low if any selected drive pulls it
    /// low, and all four are high if no drive is selected (AHRM, appendix
    /// H: inputs "pulled up to 5v by 1K ohm"; Abacus, section 9.4.1: "the
    /// DSKCANGE bit would be LOW, when one of the addressed drives does not
    /// have a disk present").
    ///
    /// - `RDY*`: with the motor on, low once the motor has run for
    ///   [`super::SPIN_UP_MILLISECONDS`] and a disk is in the drive. With
    ///   the motor off it carries the identification of the drive.
    /// - `TK0*`: low while the heads are over cylinder 0.
    /// - `WPRO*`: low while a write-protected disk is in the drive.
    /// - `CHNG*`: low from power-on or from the removal of a disk until a
    ///   step pulse arrives while a disk is in the drive.
    pub fn status_lines(&self) -> u8 {
        !self
            .drives
            .iter()
            .fold(0, |low, drive| low | drive.pulled_low())
    }

    // -- Registers -----------------------------------------------------------

    /// Tells the controller the content of `DMACON`. Call it whenever the
    /// register changes; only the bits `DMAEN` (9) and `DSKEN` (4) are
    /// looked at.
    ///
    // UNDOCUMENTED: what a transfer does when these bits are cleared in its
    // middle. Here it pauses: until the bits are set again no word is
    // requested, a read queues none, and a write records nothing. What was
    // in the queue stays there.
    pub fn set_dmacon(&mut self, dmacon: u16) {
        let both = DMACON_DMAEN | DMACON_DSKEN;
        self.dmacon_enabled = dmacon & both == both;
    }

    /// A write to a custom-chip register. `offset` is the address of the
    /// register within the chip area (`$024` for `DSKLEN`). Writes to
    /// registers that are not the disk controller's are ignored.
    ///
    /// **`DSKLEN`** (AHRM, chapter 8, table 8-6): bit 15 `DMAEN`, bit 14
    /// `WRITE`, bits 13 to 0 the number of words. DMA starts when `DMAEN`
    /// is set in two writes in a row: "the DMAEN bit in the DSKLEN register
    /// must be turned on twice in order to actually enable the disk DMA
    /// hardware". A write without `DMAEN` stops it.
    ///
    // UNDOCUMENTED: whether the two writes must carry the same value, and
    // what a further write does. Here only DMAEN counts: DMA is on exactly
    // when the last two writes had it set, and every write loads the
    // length, empties the queue and makes a read wait for the sync word
    // again. So a third write with DMAEN starts the transfer anew.
    //
    // UNDOCUMENTED: a transfer of length 0. Here nothing is moved and no
    // DSKBLK is raised: the interrupt belongs to the word that brings the
    // length to 0.
    ///
    /// **`DSKSYNC`**: the word that the input is compared with.
    ///
    /// **`ADKCON`** (table 8-8): bit 15 says whether the bits written as 1
    /// are set or cleared. The whole write is accepted and the disk bits
    /// ([`ADKCON_DISK_BITS`]) are kept. `FAST` set means one bit per bit
    /// cell: "two microseconds per bit cell (usually MFM)". `FAST` clear
    /// means "four microseconds per bit (usually GCR)".
    ///
    // UNDOCUMENTED: what the slow rate makes of a disk. A track here is
    // made of bit cells of the fast rate, so at the slow rate a bit is two
    // of them: read as 1 if either holds a flux change, and written as the
    // bit followed by an empty cell.
    //
    // UNDOCUMENTED: how MSBSYNC works. The manual says only that it "tells
    // the disk controller to look for this sync bit on every disk byte",
    // where "each data byte always has the most significant bit set to a 1".
    // Here, with MSBSYNC set, a byte cannot begin with a 0: zeros that
    // arrive where a byte should start are shifted in but not counted.
    ///
    /// **`DSKDAT`**: the data buffer.
    ///
    // UNDOCUMENTED: what a write of the processor to DSKDAT does, and what
    // it reads from DSKDATR: the manual lists them as registers of the DMA
    // ("early read dummy address"). Here the buffer is a register of its
    // own that shows the last word that went to or came from the queue; a
    // write replaces it and changes nothing else.
    pub fn write_register(&mut self, offset: u16, value: u16) {
        match offset {
            REG_DSKLEN => {
                self.started = value & DSKLEN_DMAEN != 0 && self.dsklen & DSKLEN_DMAEN != 0;
                self.dsklen = value;
                self.synced = false;
                self.fifo_len = 0;
                self.out_bits = 0;
                self.second_half = false;
            }
            REG_DSKDAT => self.data_buffer = value,
            REG_DSKSYNC => self.dsksync = value,
            REG_ADKCON => {
                let bits = value & ADKCON_DISK_BITS;
                let before = self.adkcon;
                if value & ADKCON_SET != 0 {
                    self.adkcon |= bits;
                } else {
                    self.adkcon &= !bits;
                }
                if (before ^ self.adkcon) & ADKCON_FAST != 0 {
                    self.second_half = false;
                }
            }
            _ => {}
        }
    }

    /// A read of a custom-chip register. `None` for a register that is not
    /// the disk controller's or cannot be read.
    ///
    /// **`DSKBYTR`** (AHRM, chapter 8, table 8-7): bit 15 `DSKBYT`, "this
    /// register contains a valid byte of data (reset by reading this
    /// register)"; bit 14 `DMAON`; bit 13 `DISKWRITE`, the `WRITE` bit of
    /// `DSKLEN`; bit 12 `WORDEQUAL`, "true only while the input stream
    /// matches the sync register (as little as two microseconds)"; bits 7
    /// to 0 the byte. Bits 11 to 8 read as 0. The read clears `DSKBYT`,
    /// which is why this function needs `&mut self`.
    ///
    // The two descriptions of DMAON differ. Chapter 8: "Indicates when DMA
    // is actually enabled. All the various DMA bits must be true. This means
    // the DMAEN bit in DSKLEN, and the DSKEN & DMAEN bits in DMACON."
    // Appendix A: "Mirror of bit 15 (DMAEN) in DSKLEN, ANDed with Bit09
    // (DMAEN) in DMACON". The fuller one of chapter 8 is used.
    //
    // UNDOCUMENTED: whether "actually enabled" also needs the second write
    // of DSKLEN. Here it does: DMAON is the condition under which words
    // move.
    ///
    /// **`DSKDATR`**: the data buffer; see
    /// [`write_register`](Self::write_register).
    pub fn read_register(&mut self, offset: u16) -> Option<u16> {
        match offset {
            REG_DSKBYTR => {
                let mut value = u16::from(self.byte);
                if self.byte_ready {
                    value |= DSKBYTR_DSKBYT;
                }
                if self.dma_on() {
                    value |= DSKBYTR_DMAON;
                }
                if self.dsklen & DSKLEN_WRITE != 0 {
                    value |= DSKBYTR_DISKWRITE;
                }
                if self.word_equal {
                    value |= DSKBYTR_WORDEQUAL;
                }
                self.byte_ready = false;
                Some(value)
            }
            REG_DSKDATR => Some(self.data_buffer),
            _ => None,
        }
    }

    /// The disk bits of `ADKCONR` ([`ADKCON_DISK_BITS`]); all other bits
    /// of the result are 0. The machine puts them together with the bits of
    /// the audio and serial parts.
    pub fn adkconr_disk_bits(&self) -> u16 {
        self.adkcon
    }

    /// The number of words that the running transfer still has to move:
    /// the length field of `DSKLEN`, which counts down.
    pub fn words_remaining(&self) -> u16 {
        self.dsklen & DSKLEN_LENGTH
    }

    /// DMA "is actually enabled" (AHRM, chapter 8, table 8-7).
    #[inline]
    fn dma_on(&self) -> bool {
        self.started && self.dmacon_enabled
    }

    // -- DMA ---------------------------------------------------------------

    /// What the controller wants from a disk DMA slot, if anything. See
    /// "The DMA protocol" at [`DiskController`].
    #[inline]
    pub fn disk_dma_request(&self) -> Option<DiskDma> {
        if !self.dma_on() || self.words_remaining() == 0 {
            return None;
        }
        if self.dsklen & DSKLEN_WRITE != 0 {
            (usize::from(self.fifo_len) < DMA_FIFO_WORDS).then_some(DiskDma::Write)
        } else {
            (self.fifo_len > 0).then_some(DiskDma::Read)
        }
    }

    /// Hands over the oldest word from the disk and counts the length down.
    /// With the word that brings the length to 0, the transfer stops and
    /// `DSKBLK` is raised (AHRM, appendix A, `DSKDAT`: "when the DMA data is
    /// finished (length=0) it causes a disk block interrupt").
    ///
    /// Without a pending [`DiskDma::Read`] request the function returns the
    /// data buffer and changes nothing.
    ///
    // UNDOCUMENTED: the exact moment of DSKBLK. Here, for a read, it is the
    // DMA slot that moves the last word.
    //
    // UNDOCUMENTED: AHRM, chapter 8, "DSKLEN": "the last word in a
    // disk-read DMA operation may not come in (that is, one less word may
    // be read than you asked for)". When that happens is not said. Here it
    // does not happen: every word that was asked for is delivered.
    pub fn disk_dma_read_word(&mut self) -> u16 {
        if self.disk_dma_request() != Some(DiskDma::Read) {
            return self.data_buffer;
        }
        let word = self.fifo[0];
        self.fifo.copy_within(1.., 0);
        self.fifo_len -= 1;
        self.dsklen -= 1;
        if self.words_remaining() == 0 {
            self.fifo_len = 0;
            self.dskblk = true;
        }
        word
    }

    /// Takes the next word from memory for the disk and counts the length
    /// down. `DSKBLK` is not raised here but when the last word has left
    /// the shift register.
    ///
    /// Without a pending [`DiskDma::Write`] request the word is ignored.
    ///
    // UNDOCUMENTED: the exact moment of DSKBLK for a write. The length
    // reaches 0 when the last word is fetched from memory, and at that
    // moment up to four words are still on their way to the disk. The
    // manual tells software to clear DSKLEN "after the DMA is complete" and
    // warns only of three lost bits. So here the interrupt comes when the
    // last word has been recorded, less those three bits.
    pub fn disk_dma_write_word(&mut self, word: u16) {
        if self.disk_dma_request() != Some(DiskDma::Write) {
            return;
        }
        self.fifo[usize::from(self.fifo_len)] = word;
        self.fifo_len += 1;
        self.data_buffer = word;
        self.dsklen -= 1;
    }

    // -- What the controller signals -----------------------------------------

    /// Whether `DSKBLK` was raised since the last call: "disk block
    /// finished", interrupt level 1, bit 1 of `INTREQ` (AHRM, chapter 8,
    /// "Disk Interrupts").
    pub fn take_dskblk(&mut self) -> bool {
        std::mem::take(&mut self.dskblk)
    }

    /// Whether `DSKSYN` was raised since the last call: "input stream
    /// matches the DSKSYNC register", interrupt level 5, bit 12 of `INTREQ`
    /// (AHRM, chapter 8, "Disk Interrupts").
    pub fn take_dsksyn(&mut self) -> bool {
        std::mem::take(&mut self.dsksyn)
    }

    /// Whether a selected drive gave an index pulse since the last call.
    /// The machine pulses the `FLAG` pin of CIA-B for it (AHRM, chapter 8,
    /// table 8-5: "Disk index pulse ($BFDD00, bit 4)").
    ///
    /// A drive gives one pulse per revolution, at the moment the last bit
    /// cell of the track has passed, and only a selected drive reaches the
    /// line (AHRM, appendix H: "A selected drive pulses this signal low
    /// once for each revolution of its motor").
    pub fn take_index_pulse(&mut self) -> bool {
        std::mem::take(&mut self.index_pulse)
    }

    // -- Time ----------------------------------------------------------------

    /// Lets one colour clock pass.
    ///
    /// It costs one comparison while no motor runs, and it never allocates.
    #[inline]
    pub fn tick(&mut self) {
        if self.active == 0 {
            return;
        }
        for unit in 0..DRIVES {
            if self.active & 1 << unit == 0 {
                continue;
            }
            let rotation = self.drives[unit].tick();
            if rotation == Rotation::Within {
                continue;
            }
            if rotation == Rotation::CellAndIndex && self.drives[unit].is_selected() {
                self.index_pulse = true;
            }
            if usize::from(self.data_drive) == unit {
                self.cell(unit);
            }
        }
    }

    /// Lets `ccks` colour clocks pass. The result is exactly that of as
    /// many calls of [`tick`](Self::tick); the stretches in which no bit
    /// cell ends are done in one step each.
    ///
    /// Signals that are raised more than once in the time are still taken
    /// only once afterwards, and DMA slots that lie in it are not served:
    /// the caller chooses the stretch accordingly.
    pub fn advance(&mut self, mut ccks: u64) {
        while ccks > 0 && self.active != 0 {
            let mut quiet = u32::MAX;
            for drive in &self.drives {
                quiet = quiet.min(drive.quiet_ccks());
            }
            let quiet = u64::from(quiet).min(ccks) as u32;
            if quiet > 0 {
                for drive in &mut self.drives {
                    drive.skip_quiet(quiet);
                }
                ccks -= u64::from(quiet);
            }
            if ccks > 0 {
                self.tick();
                ccks -= 1;
            }
        }
    }

    // -- The shift register --------------------------------------------------

    /// A bit cell has ended under the head of the drive whose data the
    /// controller sees.
    fn cell(&mut self, unit: usize) {
        if !self.drives[unit].delivers_cells() {
            return;
        }
        // A write transfer owns the shift register from its start to the
        // write of DSKLEN that ends it.
        let writing = self.started && self.dsklen & DSKLEN_WRITE != 0;
        if writing && !self.dmacon_enabled {
            // Paused by DMACON.
            return;
        }
        if self.adkcon & ADKCON_FAST != 0 {
            if writing {
                if let Some(bit) = self.next_output_bit() {
                    self.drives[unit].write_bit(bit);
                }
            } else {
                let bit = self.drives[unit].read_bit();
                self.shift_in(bit);
            }
            return;
        }
        // The slow rate: two bit cells make a bit.
        let second = self.second_half;
        self.second_half = !second;
        if writing {
            if !second {
                self.first_half = match self.next_output_bit() {
                    Some(bit) => {
                        self.drives[unit].write_bit(bit);
                        true
                    }
                    None => false,
                };
            } else if self.first_half {
                self.drives[unit].write_bit(false);
            }
        } else {
            let bit = self.drives[unit].read_bit();
            if second {
                self.shift_in(self.first_half | bit);
            } else {
                self.first_half = bit;
            }
        }
    }

    /// One bit from the disk enters the shift register.
    #[inline]
    fn shift_in(&mut self, bit: bool) {
        self.shift = self.shift << 1 | u16::from(bit);
        // With MSBSYNC a byte does not begin with a 0.
        let held = self.adkcon & ADKCON_MSBSYNC != 0 && self.bit_count & 7 == 0 && !bit;
        if !held {
            self.bit_count += 1;
            if self.bit_count & 7 == 0 {
                self.byte = self.shift as u8;
                self.byte_ready = true;
                if self.bit_count == 16 {
                    self.bit_count = 0;
                    self.word_complete();
                }
            }
        }
        self.word_equal = self.shift == self.dsksync;
        if self.word_equal {
            self.dsksyn = true;
            if self.adkcon & ADKCON_WORDSYNC != 0 {
                self.bit_count = 0;
                if self.dma_on() {
                    self.synced = true;
                }
            }
        }
    }

    /// The shift register holds a complete word from the disk.
    fn word_complete(&mut self) {
        if !self.dma_on() || self.words_remaining() == 0 {
            return;
        }
        if self.adkcon & ADKCON_WORDSYNC != 0 && !self.synced {
            return;
        }
        // No more words are queued than the transfer still has to move.
        if u16::from(self.fifo_len) >= self.words_remaining() {
            return;
        }
        self.data_buffer = self.shift;
        if let Some(place) = self.fifo.get_mut(usize::from(self.fifo_len)) {
            *place = self.shift;
            self.fifo_len += 1;
        }
    }

    /// The next bit for the disk, or `None` if memory has not delivered
    /// one.
    fn next_output_bit(&mut self) -> Option<bool> {
        if self.out_bits == 0 {
            if self.fifo_len == 0 {
                return None;
            }
            self.shift = self.fifo[0];
            self.fifo.copy_within(1.., 0);
            self.fifo_len -= 1;
            self.out_bits = 16;
        }
        let bit = self.shift & 0x8000 != 0;
        self.shift <<= 1;
        self.out_bits -= 1;
        if self.out_bits == WRITE_LOST_BITS && self.fifo_len == 0 && self.words_remaining() == 0 {
            // That was the last bit that reaches the disk.
            self.out_bits = 0;
            self.dskblk = true;
        }
        Some(bit)
    }
}
// ---------------------------------------------------------------------------
// The controller in a saved state
// ---------------------------------------------------------------------------

impl DiskController {
    /// Writes the controller and the mechanism of its four drives into a
    /// saved state. The disks are written apart from them
    /// ([`Disk::save_state`]).
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            drives,
            lines,
            active,
            data_drive,
            dmacon_enabled,
            adkcon,
            dsksync,
            dsklen,
            started,
            synced,
            shift,
            bit_count,
            out_bits,
            second_half,
            first_half,
            byte,
            byte_ready,
            word_equal,
            fifo,
            fifo_len,
            data_buffer,
            dskblk,
            dsksyn,
            index_pulse,
        } = self;
        for drive in drives {
            drive.save_state(w);
        }
        w.u8(lines.0);
        w.u8(*active);
        w.u8(*data_drive);
        w.bool(*dmacon_enabled);
        w.u16(*adkcon);
        w.u16(*dsksync);
        w.u16(*dsklen);
        w.bool(*started);
        w.bool(*synced);
        w.u16(*shift);
        w.u8(*bit_count);
        w.u8(*out_bits);
        w.bool(*second_half);
        w.bool(*first_half);
        w.u8(*byte);
        w.bool(*byte_ready);
        w.bool(*word_equal);
        // All three places: the words behind the filled ones are what was
        // there before, and two controllers are only equal with them.
        w.u16s(fifo);
        w.u8(*fifo_len);
        w.u16(*data_buffer);
        w.bool(*dskblk);
        w.bool(*dsksyn);
        w.bool(*index_pulse);
    }

    /// Reads the controller and its drives from a saved state into a
    /// controller as it is after power-on, and puts `disks` into the
    /// drives.
    pub(crate) fn load_state(
        &mut self,
        r: &mut Reader<'_>,
        disks: [Option<Disk>; DRIVES],
    ) -> Result<(), StateError> {
        let Self {
            drives,
            lines,
            active,
            data_drive,
            dmacon_enabled,
            adkcon,
            dsksync,
            dsklen,
            started,
            synced,
            shift,
            bit_count,
            out_bits,
            second_half,
            first_half,
            byte,
            byte_ready,
            word_equal,
            fifo,
            fifo_len,
            data_buffer,
            dskblk,
            dsksyn,
            index_pulse,
        } = self;
        for (drive, disk) in drives.iter_mut().zip(disks) {
            drive.load_state(r, disk)?;
        }
        *lines = ControlLines(r.u8()?);
        *active = r.u8()?;
        ensure(*active < 1 << DRIVES, "a fifth drive is turning")?;
        *data_drive = r.u8()?;
        ensure(
            *data_drive == NO_DRIVE || usize::from(*data_drive) < DRIVES,
            "a fifth drive is selected",
        )?;
        *dmacon_enabled = r.bool()?;
        *adkcon = r.u16()?;
        ensure(
            *adkcon & !ADKCON_DISK_BITS == 0,
            "ADKCON has bits that are not the disk's",
        )?;
        *dsksync = r.u16()?;
        *dsklen = r.u16()?;
        *started = r.bool()?;
        *synced = r.bool()?;
        *shift = r.u16()?;
        *bit_count = r.u8()?;
        ensure(*bit_count < 16, "the disk shift register is over-full")?;
        *out_bits = r.u8()?;
        ensure(*out_bits <= 16, "the disk shift register is over-full")?;
        *second_half = r.bool()?;
        *first_half = r.bool()?;
        *byte = r.u8()?;
        *byte_ready = r.bool()?;
        *word_equal = r.bool()?;
        r.u16s(fifo)?;
        *fifo_len = r.u8()?;
        ensure(
            usize::from(*fifo_len) <= DMA_FIFO_WORDS,
            "the disk buffer is over-full",
        )?;
        *data_buffer = r.u16()?;
        *dskblk = r.bool()?;
        *dsksyn = r.bool()?;
        *index_pulse = r.bool()?;
        Ok(())
    }
}
