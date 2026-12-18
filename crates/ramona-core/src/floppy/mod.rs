//! The floppy disk drives and the disk controller.
//!
//! Two things are modelled here, and they meet at one wire:
//!
//! - [`Drive`] is the mechanism: a disk that turns, a head on one of 80
//!   cylinders, a motor, and the handful of lines on the drive cable. It
//!   hands out bit cells as they pass under the head and takes bit cells to
//!   record. [`Disk`] is what is in the drive: 160 tracks of bit cells.
//! - [`DiskController`] is the disk part of the Paula chip: the shift
//!   register that the bit cells run through, the registers `DSKLEN`,
//!   `DSKBYTR`, `DSKSYNC`, `DSKDAT`, `DSKDATR` and the disk bits of `ADKCON`,
//!   the word synchronisation, the buffer in front of the DMA slots, and the
//!   two interrupts. It owns the four drives, because the lines of the drive
//!   cable reach all of them at once.
//!
//! # Sources
//!
//! The short names in the comments of this module refer to these texts:
//!
//! - **AHRM, chapter 8**: *Amiga Hardware Reference Manual* (third edition,
//!   Addison-Wesley 1991), chapter 8 "Interface Hardware", section "Floppy
//!   Disk Controller" with tables 8-5 to 8-8.
//! - **AHRM, chapter 6**: the same manual, chapter 6 "Blitter Hardware",
//!   the list of DMA time slots per line and figure 6-9 "DMA Time Slot
//!   Allocation".
//! - **AHRM, appendix A**: "Register Summary", the entries `ADKCON`,
//!   `DMACON`, `DSKBYTR`, `DSKDAT`, `DSKDATR`, `DSKLEN`, `DSKSYNC`.
//! - **AHRM, appendix E**: "I/O Connectors and Interfaces", "External Disk
//!   Interface Connector Specification".
//! - **AHRM, appendix H**: "External Disk Connector Interface".
//! - **RKM Devices**: *Amiga ROM Kernel Reference Manual: Devices* (third
//!   edition, Addison-Wesley 1991), chapter "Trackdisk Device" and appendix
//!   C.
//! - **Abacus**: "Amiga Disk Drives Inside and Out" (Abacus, 1989), cited by
//!   section. Only its prose is used, and only where the manuals of
//!   Commodore are silent.
//!
//! The manual was read as text recognised from a scan, with the scanned
//! pages beside it for the figures and for the tables that the recognition
//! garbled: figure 6-9 (page 195), figures 8-7 and 8-8 (pages 242 and 243),
//! table 8-5 (pages 244 and 245), table 8-8 (page 249), the pin list of
//! appendix E (page 334) and the list of identifications of appendix H
//! (page 371). Where the two differed, the page counts: the text has "PAS"
//! and "PBS" for the port bits PA5 and PB5 of table 8-5, has lost the bit
//! numbers 12 to 8 of table 8-8, and has "1111 1121" in the identification
//! of a standard drive, which is all ones.
//!
//! Every choice that no text determines is marked `UNDOCUMENTED:` where it
//! is made, and kept in a named constant where it is a number.
//!
//! # Time
//!
//! The unit of time is the colour clock (CCK), the clock of the DMA slots:
//! "One horizontal count takes one cycle of the system clock ... PAL -
//! 3,546,895 Hz" (AHRM, chapter 2). The machine calls
//! [`DiskController::tick`] once per CCK.
//!
//! A disk turns [`REVOLUTIONS_PER_SECOND`] times a second, so a track of `L`
//! bit cells delivers `5 * L` cells in 3,546,895 CCKs. Neither number
//! divides the other, and nothing is rounded: every drive keeps a fraction
//! accumulator. Each CCK adds `5 * L` to it, and each time it reaches the
//! number of CCKs per second, that number is taken off and one bit cell has
//! passed under the head. For the nominal track of 100,000 cells a cell
//! takes 7.09379 CCKs on average (2 microseconds), and one revolution takes
//! exactly 709,379 CCKs, with no drift however long the motor runs. All of
//! it is integer arithmetic.
//!
//! # DMA
//!
//! The controller never touches memory and does not hold the pointer
//! `DSKPT`. See [`DiskController`] for the protocol between it and the chip
//! that owns the DMA slots.

#![warn(missing_docs)]

mod controller;
mod drive;

pub use controller::{
    ADKCON_DISK_BITS, DMA_FIFO_WORDS, DiskController, DiskDma, REG_ADKCON, REG_DSKBYTR, REG_DSKDAT,
    REG_DSKDATR, REG_DSKLEN, REG_DSKSYNC, WRITE_LOST_BITS,
};
pub use drive::{
    Disk, DiskError, Drive, DriveKind, HEAD_STEP_CCKS, MAX_TRACK_BITS, SPIN_UP_MILLISECONDS,
    SaveReport, TrackContent,
};

/// The number of colour clocks per second of a PAL machine.
///
/// AHRM, chapter 2: "One horizontal count takes one cycle of the system
/// clock (processor is twice this). NTSC - 3,579,545 Hz, PAL - 3,546,895
/// Hz".
pub const PAL_CCKS_PER_SECOND: u32 = 3_546_895;

/// The number of colour clocks per second of an NTSC machine (see
/// [`PAL_CCKS_PER_SECOND`]).
pub const NTSC_CCKS_PER_SECOND: u32 = 3_579_545;

/// The number of revolutions of a disk per second: 5.
///
/// This is `ramona_disk::mfm::REVOLUTIONS_PER_MINUTE` (300) in the unit the
/// arithmetic of this module needs. The figure is not from a manual; see
/// the note at that constant.
pub const REVOLUTIONS_PER_SECOND: u32 = ramona_disk::mfm::REVOLUTIONS_PER_MINUTE / 60;

// The accumulator arithmetic relies on a whole number of revolutions per
// second.
const _: () = assert!(ramona_disk::mfm::REVOLUTIONS_PER_MINUTE.is_multiple_of(60));

/// The number of drives the controller can address: the internal one (DF0)
/// and three external ones.
///
/// AHRM, chapter 8: "The built-in disk controller in the system can handle
/// up to four MFM-type devices."
pub const DRIVES: usize = 4;

/// The eight lines from port B of CIA-B (`$BFD100`) to the drives, as the
/// byte that the port puts out.
///
/// AHRM, chapter 8, table 8-5:
///
/// | Bit | Line | Meaning |
/// |----:|------|---------|
/// | 7 | `DSKMOTOR*` | motor control, active low, latched by a drive when its select line turns on |
/// | 6 to 3 | `DSKSEL3*` to `DSKSEL0*` | select drive 3 to 0, active low |
/// | 2 | `DSKSIDE` | "Zero indicates the upper head" |
/// | 1 | `DSKDIREC` | "Zero implies seek towards the center spindle" |
/// | 0 | `DSKSTEP*` | step pulse: "high, momentarily low, then high" |
///
/// A line that is active low is at 0 when it is asserted. The methods of
/// this type give the meaning, not the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlLines(pub u8);

impl ControlLines {
    /// All lines high: no drive selected, motor line off, no step.
    pub const IDLE: ControlLines = ControlLines(0xFF);

    /// The bit of `DSKMOTOR*`.
    pub const MOTOR: u8 = 0x80;
    /// The bit of `DSKSEL0*`, the select line of the internal drive. The
    /// lines of drives 1 to 3 are the next higher bits.
    pub const SELECT_0: u8 = 0x08;
    /// The bit of `DSKSIDE`.
    pub const SIDE: u8 = 0x04;
    /// The bit of `DSKDIREC`.
    pub const DIRECTION: u8 = 0x02;
    /// The bit of `DSKSTEP*`.
    pub const STEP: u8 = 0x01;

    /// Whether the motor line asks for a running motor (`DSKMOTOR*` low).
    pub fn motor(self) -> bool {
        self.0 & Self::MOTOR == 0
    }

    /// Whether drive `unit` (0 to 3) is selected (`DSKSELx*` low). There is
    /// no select line for any other number.
    pub fn selected(self, unit: usize) -> bool {
        unit < DRIVES && self.0 & (Self::SELECT_0 << unit) == 0
    }

    /// The side of the disk that the line picks: 0 or 1.
    ///
    /// The level is 0 for side 1. AHRM, appendix H: "The system drives this
    /// signal to all disk drives - low for side 1, high for side 0", and
    /// chapter 8, table 8-5: "Zero indicates the upper head".
    pub fn side(self) -> u8 {
        u8::from(self.0 & Self::SIDE == 0)
    }

    /// Whether a step moves the heads outward, towards cylinder 0.
    ///
    /// AHRM, appendix H: "Low means step in (to higher-numbered track); high
    /// means step out", and chapter 8, table 8-5: "Zero implies seek towards
    /// the center spindle. Track zero is at the outside of the disk."
    pub fn steps_outward(self) -> bool {
        self.0 & Self::DIRECTION != 0
    }

    /// Whether the step line is asserted (`DSKSTEP*` low).
    pub fn step(self) -> bool {
        self.0 & Self::STEP == 0
    }
}

/// `DSKRDY*` in port A of CIA-A (`$BFE001`), bit 5.
///
/// AHRM, chapter 8, table 8-5, gives the four lines from the drives: `PA5
/// DSKRDY*`, `PA4 DSKTRACK0*`, `PA3 DSKPROT*`, `PA2 DSKCHANGE*`, all active
/// low.
pub const STATUS_READY: u8 = 0x20;
/// `DSKTRACK0*` in port A of CIA-A, bit 4 (see [`STATUS_READY`]).
pub const STATUS_TRACK_0: u8 = 0x10;
/// `DSKPROT*` in port A of CIA-A, bit 3 (see [`STATUS_READY`]).
pub const STATUS_PROTECTED: u8 = 0x08;
/// `DSKCHANGE*` in port A of CIA-A, bit 2 (see [`STATUS_READY`]).
pub const STATUS_CHANGE: u8 = 0x04;
