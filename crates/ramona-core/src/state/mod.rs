//! Save states: the complete state of a machine as bytes, and back.
//!
//! [`Machine::save_state`] writes everything that makes a machine go on as
//! it does: the processor, every chip, the memory, the drives with what was
//! written to their disks, the keyboard, the clocks and the wires between
//! them. [`Machine::from_state`] and [`Machine::load_state`] build the
//! machine again, and it continues exactly as the original would have:
//! the same pictures, the same samples, the same state after any number of
//! fields (PRD, requirements SAVE-1 and C4).
//!
//! The format is Ramona's own. It follows no other program's files.
//!
//! [`Machine::save_state`]: crate::machine::Machine::save_state
//! [`Machine::from_state`]: crate::machine::Machine::from_state
//! [`Machine::load_state`]: crate::machine::Machine::load_state
//!
//! # When a state can be saved
//!
//! Whenever the host has the machine in its hands. Every call that lets
//! time pass ([`run_frame`], [`run_clocks`], [`step_instruction`]) returns
//! between two instructions, so a state is always the state between two
//! instructions: there is no state "inside" an instruction that could be
//! saved or would have to be refused. Between two instructions the chips
//! can be in the middle of anything: a blit, a disk transfer, a sample, a
//! key code on its way, a line half drawn. All of that is in the state.
//!
//! [`run_frame`]: crate::machine::Machine::run_frame
//! [`run_clocks`]: crate::machine::Machine::run_clocks
//! [`step_instruction`]: crate::machine::Machine::step_instruction
//!
//! # What a state refers to and does not contain
//!
//! A state does not contain the ROM, and it does not contain the disk
//! images its disks were made from (requirement SAVE-4). It names them by
//! an [`ImageId`]: the length of the file and its CRC-32. The host gives
//! the same files again when it loads the state; [`inspect`] says which
//! ones a state needs, without loading it.
//!
//! - **The ROM** is the image exactly as it was given to
//!   [`Machine::new`](crate::machine::Machine::new).
//! - **A disk** is the plain disk image (901,120 bytes) exactly as it was
//!   given to [`Disk::from_adf_bytes`](crate::floppy::Disk::from_adf_bytes):
//!   the original, as the host's library keeps it. Every track that differs
//!   from that image is in the state: tracks the machine has written,
//!   whether the host has stored them elsewhere since or not, and tracks
//!   the host has replaced with
//!   [`Disk::with_track`](crate::floppy::Disk::with_track). A track is kept
//!   as its eleven sectors if those give exactly its bit cells when they
//!   are encoded again, and as its bit cells otherwise, so that nothing of
//!   a track that is no standard track is lost. A disk that was not made
//!   from an image ([`Disk::from_tracks`](crate::floppy::Disk::from_tracks),
//!   [`Disk::unformatted`](crate::floppy::Disk::unformatted)) is in the
//!   state as a whole, and needs no file.
//!
//! The CRC-32 is the one of gzip and ZIP (RFC 1952, section 8), the value
//! that `ramona_disk::crc32` gives; [`ImageId::of`] computes it. It is there
//! to catch a mix-up of files, not to resist an attack: two files of the
//! same length can be made to have the same CRC-32 on purpose. A host that
//! keeps its files under a strong hash goes on doing so, and keeps the
//! `ImageId` next to it to find the file a state asks for.
//!
//! # What is not in a state
//!
//! - **The records for tests and debuggers**: the record of chip bus uses
//!   ([`record_chip_bus`]) and the record of accesses ([`record_accesses`],
//!   [`watch_io`]). They describe how a machine got where it is and take no
//!   part in how it goes on. A machine that comes from a state has both
//!   switched off, as a machine has after [`power_on`]. So a machine that
//!   records does not compare equal to the machine its state gives; one
//!   that does not record does.
//! - **What follows from the configuration**: sizes, masks, the timing of
//!   the keyboard and the drives, the kind of each chip.
//! - **What follows from other state**: the table of DMA slots of the line
//!   (from the line's settings), Denise's decoded modes (from its
//!   registers), the length of the track under a drive's head (from the
//!   disk). These are built again when the state is loaded, which also
//!   means that a state cannot make them disagree with their source.
//!   The levels of the wires between the chips (the lines to the drives,
//!   the reset line, the interrupt lines, and so on) are in a state, but
//!   they follow from the chips that drive them, and when a state is loaded
//!   they are taken from there.
//!
//! The two frame buffers and the audio samples the host has not taken yet
//! **are** in the state. The field that is being drawn has to be: the lines
//! drawn so far are part of the next picture. The last complete field is
//! what [`frame_buffer`] shows, and a machine that comes from a state shows
//! it at once, before it has run. Both are written as runs of equal pixels,
//! twelve bits of colour each, and a line of the field in progress that
//! equals the line of the complete field is written as one byte.
//!
//! [`record_chip_bus`]: crate::machine::Machine::record_chip_bus
//! [`record_accesses`]: crate::machine::Machine::record_accesses
//! [`watch_io`]: crate::machine::Machine::watch_io
//! [`power_on`]: crate::machine::Machine::power_on
//! [`frame_buffer`]: crate::machine::Machine::frame_buffer
//!
//! # A state is untrusted input
//!
//! A state comes from storage that the user, another program or a damaged
//! disk may have changed (PRD 7.3). Reading one never panics, whatever the
//! bytes are, and gives a machine or a [`StateError`]:
//!
//! - A file of more than [`MAX_STATE_BYTES`] is refused before it is looked
//!   at. Every size is limited before anything is allocated. Memory and
//!   the frame buffers are allocated from the configuration, after that
//!   has been checked against what a machine can be; packed bytes are
//!   unpacked into a buffer the reader already has, and a length that is
//!   not the length of that buffer is refused. Two buffers get their size
//!   from the file: the cells of a track, of at most twice the usual
//!   length, and the audio samples, of at most one second at the rate of
//!   the configuration.
//! - The CRC-32 at the end of the file catches accidental damage.
//! - Every value is checked on its own: a truth value is 0 or 1, the number
//!   of a state of a state machine is one that exists, a register holds
//!   only bits it has, a counter is in its range, an index is inside its
//!   buffer. What the chips rely on between each other is checked as well
//!   (the two clocks agree, the E clock is due within its period, and so
//!   on). A state that passes cannot make the machine panic, index outside
//!   a buffer, overflow a counter or run without end later.
//! - Loading is all or nothing. The machine is built completely beside the
//!   one that exists, and takes its place only when everything has been
//!   read and checked.
//!
//! # Format
//!
//! All numbers are little-endian. A truth value is one byte, 0 or 1.
//!
//! | Offset | Size | What |
//! |-------:|-----:|------|
//! | 0 | 8 | [`MAGIC`] |
//! | 8 | 4 | the version of the format, [`FORMAT_VERSION`] |
//! | 12 | 4 | the length of the whole file in bytes |
//! | 16 | … | sections, one after the other |
//! | end - 4 | 4 | the CRC-32 of all bytes before it |
//!
//! A **section** is the state of one part of the machine:
//!
//! | Offset | Size | What |
//! |-------:|-----:|------|
//! | 0 | 4 | the name, four characters |
//! | 4 | 2 | the version of the section's contents |
//! | 6 | 4 | the length of the contents in bytes |
//! | 10 | … | the contents |
//!
//! The sections of the format, in the order they are written
//! (a reader finds them by name, in any order):
//!
//! | Name | Contents |
//! |------|----------|
//! | `CONF` | the configuration of the machine |
//! | `MDIA` | the [`ImageId`] of the ROM, and what is in each drive |
//! | `MACH` | the machine's own counters |
//! | `CPU ` | the processor |
//! | `BORD` | the board: clocks, wires between the chips, latches |
//! | `CHIP` | Chip memory |
//! | `SLOW` | slow memory, and whether the ROM is over the bottom of the address space |
//! | `AGNS` | Agnus: beam, DMA control, pointers, Copper, sprite channels |
//! | `DENI` | Denise |
//! | `PAUL` | Paula: interrupts, audio, serial port, pots |
//! | `AUDP` | the audio pointers of Agnus |
//! | `BLIT` | the blitter |
//! | `CIAA`, `CIAB` | the two 8520s |
//! | `DISK` | the disk controller and the mechanism of the four drives |
//! | `DSK0` to `DSK3` | the disk in a drive; left out if the drive is empty |
//! | `KEYB` | the keyboard |
//! | `CLCK` | the battery-backed clock; left out if the machine has none. A state of an A500 Plus from before there was a clock has none either, and its clock begins when the state is loaded |
//! | `VIDE` | the two frame buffers and what is known of their fields |
//! | `AUDO` | the audio output: where in a sample it is, and the samples not taken yet |
//!
//! The contents of a section are the fields of that part in the order of
//! its `save_state` function, which is the documentation of the layout.
//! They have fixed sizes except where a count comes first.
//!
//! **Packed bytes** are used for memory, tracks, sectors and samples.
//! They begin with the length of the data as four bytes, followed by
//! tokens until that many bytes are made. A token is a number of variable length (seven
//! bits to a byte, the lowest first, the top bit of a byte set if another
//! byte follows). If its lowest bit is 0, the rest plus one is a count of
//! bytes that follow as they are. If its lowest bit is 1, the rest plus
//! four is how many times the one byte that follows is repeated.
//!
//! # Versions
//!
//! The sections are in version 1, but for these:
//!
//! | Section | Version | What is new in it | What a machine from an older state gets |
//! |---------|--------:|-------------------|------------------------------------------|
//! | `CPU ` | 2 | the model of the processor, and the registers, the pipe and the instruction cache of the MC68EC020 if it is one | an MC68000 |
//! | `BORD` | 2 | the right mouse button and the second fire button of each port, the setting of fast loading, the time until which the machine counts as loading | the right button as Paula's pin 9 shows it, the second button released, fast loading off, not loading until the next word from a disk |
//! | `AGNS` | 2 | the registers of the programmable blanking and sync signals of the Enhanced Chip Set | 0 in them, the value before a program writes them |
//! | `DENI` | 2 | for each sprite, the pixel that a sprite half a pixel late still has to show | none left over: version 1 had no such sprites |
//! | `LISA` | 2 | when the last piece of the bit-planes arrived, which says where it is shown | one that came in time: version 1 showed every piece at once |
//!
//! Every state carries the version of the format and a version for each
//! section (requirements C5 and SAVE-5, decision D56). A state is refused
//! with [`StateError::UnsupportedVersion`] if the format has a version this
//! build does not know, if a section has a newer version than this build
//! reads, or if there is a section this build has never heard of: any of
//! these means that there is state in the file that would be dropped, and a
//! state is never loaded in part.
//!
//! What a later version of this code must do to go on reading the states
//! of version 1:
//!
//! 1. **Leave the frame alone.** The 16 bytes in front, the layout of a
//!    section, the packed bytes and the CRC-32 at the end stay as they are
//!    for as long as [`FORMAT_VERSION`] is 1. A change to any of them is a
//!    new format version, and the reader keeps the old path.
//! 2. **A part that gains state gets a new section version.** Add the new
//!    fields at the end of the section, raise the version in the list of
//!    sections (`tag` in this module), and in the part's `load_state` read
//!    them only if `Reader::version` says they are there. For an older
//!    section give them the values with which the part behaves as it did
//!    before it had them. The exhaustive patterns in `save_state` and
//!    `load_state` (`let Self { a, b, c } = self;`) make a new field a
//!    compile error until both functions name it.
//! 3. **A part that changes its meaning keeps a translation.** If a field
//!    of an old section no longer exists, the reader of the old version
//!    turns it into the new state. If that cannot be done exactly, the old
//!    version is refused with `UnsupportedVersion`; it is never guessed.
//! 4. **A new part gets a new section**, and the reader accepts a state
//!    without it by giving the part its power-on state, if that is how a
//!    machine without the part behaved. A build that does not know the
//!    section refuses the file, as said above.
//! 5. **Never reuse** a section name or a number of an enumeration for
//!    another meaning.
//! 6. **Keep states of every version in the tests**, as bytes made by the
//!    version that wrote them, once states are promised to last (from
//!    1.0).
//!
//! Until 1.0 a change may also simply raise a version without a reader for
//! the old one: the old state is then refused with a message, which is
//! what decision D56 allows, and it is never loaded wrongly.

pub(crate) mod codec;
mod crc;

use std::fmt;

use crate::floppy::DRIVES;
use crate::machine::{MachineConfig, Model};

use codec::{Reader, Tag, Writer, ensure};

pub use crc::crc32;

/// The first eight bytes of a state: the name, and a byte that is no text.
pub const MAGIC: [u8; 8] = *b"RAMONAS\x1A";

/// The version of the format that this build writes, and the only one it
/// reads.
pub const FORMAT_VERSION: u32 = 1;

/// The longest state that is looked at, in bytes: 32 MiB.
///
/// The longest state there can be is far shorter: 1 MB of Chip memory, 1.5
/// MB of slow memory, two frame buffers of 0.8 MB at the worst, one second
/// of samples, and four disks with every track changed and twice as long
/// as a track usually is (16 MB).
pub const MAX_STATE_BYTES: usize = 32 << 20;

/// The most sections a state can have. Version 1 has at most 23.
const MAX_SECTIONS: usize = 64;

/// The length of what stands in front of the sections.
const HEADER_BYTES: usize = 16;
/// The length of the CRC-32 at the end.
const TRAILER_BYTES: usize = 4;
/// The length of what stands in front of the contents of a section.
const SECTION_HEADER_BYTES: usize = 10;

/// The names and versions of the sections.
pub(crate) mod tag {
    use super::Tag;

    const fn version_1(name: &[u8; 4]) -> Tag {
        Tag {
            name: *name,
            version: 1,
        }
    }

    const fn version_2(name: &[u8; 4]) -> Tag {
        Tag {
            name: *name,
            version: 2,
        }
    }

    pub const CONFIG: Tag = version_1(b"CONF");
    pub const MEDIA: Tag = version_1(b"MDIA");
    pub const MACHINE: Tag = version_1(b"MACH");
    pub const CPU: Tag = version_2(b"CPU ");
    pub const BOARD: Tag = version_2(b"BORD");
    pub const CHIP_MEMORY: Tag = version_1(b"CHIP");
    pub const SLOW_MEMORY: Tag = version_1(b"SLOW");
    pub const AGNUS: Tag = version_2(b"AGNS");
    pub const DENISE: Tag = version_2(b"DENI");
    pub const PAULA: Tag = version_1(b"PAUL");
    pub const AUDIO_POINTERS: Tag = version_1(b"AUDP");
    pub const BLITTER: Tag = version_1(b"BLIT");
    pub const CIA_A: Tag = version_1(b"CIAA");
    pub const CIA_B: Tag = version_1(b"CIAB");
    pub const DISK_CONTROLLER: Tag = version_1(b"DISK");
    pub const DISKS: [Tag; 4] = [
        version_1(b"DSK0"),
        version_1(b"DSK1"),
        version_1(b"DSK2"),
        version_1(b"DSK3"),
    ];
    pub const KEYBOARD: Tag = version_1(b"KEYB");
    pub const BATTERY_CLOCK: Tag = version_1(b"CLCK");
    pub const VIDEO: Tag = version_1(b"VIDE");
    pub const AUDIO_OUT: Tag = version_1(b"AUDO");
    /// AGA, as the next two: what Alice has more than Agnus.
    pub const ALICE: Tag = version_1(b"ALIC");
    /// The display side of Lisa.
    pub const LISA: Tag = version_2(b"LISA");
    /// The lower four bits of the colours in the picture.
    pub const FINE_COLOURS: Tag = version_1(b"FINE");

    /// Every section this build knows.
    pub const ALL: [Tag; 26] = [
        CONFIG,
        MEDIA,
        MACHINE,
        CPU,
        BOARD,
        CHIP_MEMORY,
        SLOW_MEMORY,
        AGNUS,
        DENISE,
        PAULA,
        AUDIO_POINTERS,
        BLITTER,
        CIA_A,
        CIA_B,
        DISK_CONTROLLER,
        DISKS[0],
        DISKS[1],
        DISKS[2],
        DISKS[3],
        KEYBOARD,
        BATTERY_CLOCK,
        VIDEO,
        AUDIO_OUT,
        ALICE,
        LISA,
        FINE_COLOURS,
    ];
}

// ---------------------------------------------------------------------------
// What a state names
// ---------------------------------------------------------------------------

/// What a state knows of a file it does not contain: a ROM image or a disk
/// image. See "What a state refers to" in the [module text](self).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId {
    /// The CRC-32 of the file's bytes (RFC 1952, section 8), as
    /// [`crc32`] and `ramona_disk::crc32` compute it.
    pub crc32: u32,
    /// The length of the file in bytes.
    pub len: u32,
}

impl ImageId {
    /// The identification of the file with the bytes `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            crc32: crc32(bytes),
            // No ROM and no disk image comes near four gigabytes.
            len: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
        }
    }

    pub(crate) fn save_state(self, w: &mut Writer) {
        let Self { crc32, len } = self;
        w.u32(crc32);
        w.u32(len);
    }

    pub(crate) fn load_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        Ok(Self {
            crc32: r.u32()?,
            len: r.u32()?,
        })
    }
}

impl fmt::Display for ImageId {
    /// For example `901120 bytes, CRC-32 1A2B3C4D`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes, CRC-32 {:08X}", self.len, self.crc32)
    }
}

/// What a state has in one drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StateDisk {
    /// No disk.
    Empty,
    /// A disk that was made from this disk image. The host gives the image
    /// when it loads the state.
    Image(ImageId),
    /// A disk that was not made from an image. It is in the state as a
    /// whole, and the host gives nothing.
    Whole,
}

/// What [`inspect`] finds out about a state without loading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateInfo {
    /// The version of the format.
    pub version: u32,
    /// The configuration of the machine the state was saved from.
    pub config: MachineConfig,
    /// The ROM of that machine.
    pub rom: ImageId,
    /// What is in each of the four places for a drive, DF0 first.
    pub disks: [StateDisk; DRIVES],
}

/// Why a state was not loaded. In every case nothing has changed: the
/// machine that was to take the state is as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    /// The bytes are not a state: they do not begin with [`MAGIC`].
    NotAState,
    /// The state was written by a version of the program that this one
    /// cannot read: usually a newer one.
    UnsupportedVersion {
        /// `None` if it is the format as a whole; otherwise the name of
        /// the section that is too new or not known.
        section: Option<[u8; 4]>,
        /// The version that was found.
        found: u32,
    },
    /// The state is cut short, has changed since it was written, or holds
    /// a value that no machine can have. The text says what was noticed
    /// first; it is meant for a developer.
    Damaged(&'static str),
    /// The state is longer than [`MAX_STATE_BYTES`].
    TooLarge {
        /// The length that was given.
        size: usize,
        /// The longest that is accepted.
        limit: usize,
    },
    /// The state was saved from a machine of another configuration than
    /// the one that was to take it ([`Machine::load_state`]).
    ///
    /// [`Machine::load_state`]: crate::machine::Machine::load_state
    WrongConfiguration {
        /// The configuration in the state.
        state: MachineConfig,
        /// The configuration of the machine.
        machine: MachineConfig,
    },
    /// The ROM is not the one the state was saved with.
    WrongRom {
        /// The ROM the state needs.
        needed: ImageId,
        /// The ROM that was given.
        given: ImageId,
    },
    /// The state has a disk in a drive and no disk image was given for it.
    MissingDisk {
        /// The drive, 0 for DF0.
        drive: usize,
        /// The disk image the state needs.
        needed: ImageId,
    },
    /// The disk image given for a drive is not the one the state's disk
    /// was made from.
    WrongDisk {
        /// The drive, 0 for DF0.
        drive: usize,
        /// The disk image the state needs.
        needed: ImageId,
        /// The disk image that was given.
        given: ImageId,
    },
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            StateError::NotAState => write!(f, "this is not a saved state"),
            StateError::UnsupportedVersion {
                section: None,
                found,
            } => write!(
                f,
                "the state has version {found} of the format; this program reads version {FORMAT_VERSION}"
            ),
            StateError::UnsupportedVersion {
                section: Some(name),
                found,
            } => write!(
                f,
                "the state has a part \"{}\" in version {found}, which this program cannot read",
                name.escape_ascii()
            ),
            StateError::Damaged(what) => write!(f, "the state is damaged: {what}"),
            StateError::TooLarge { size, limit } => {
                write!(f, "the state has {size} bytes; a state has at most {limit}")
            }
            StateError::WrongConfiguration { state, machine } => write!(
                f,
                "the state is of another machine: {state:?}, and this machine is {machine:?}"
            ),
            StateError::WrongRom { needed, given } => write!(
                f,
                "the state needs another ROM ({needed}); the ROM given has {given}"
            ),
            StateError::MissingDisk { drive, needed } => write!(
                f,
                "the state needs the disk image of the disk in drive DF{drive} ({needed})"
            ),
            StateError::WrongDisk {
                drive,
                needed,
                given,
            } => write!(
                f,
                "the state needs another disk image for drive DF{drive} ({needed}); the image given has {given}"
            ),
        }
    }
}

impl std::error::Error for StateError {}

// ---------------------------------------------------------------------------
// The frame: header, sections, checksum
// ---------------------------------------------------------------------------

/// Writes a state: the header, what `body` writes as sections, and the
/// checksum.
pub(crate) fn write_state(capacity: usize, body: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut w = Writer::with_capacity(capacity);
    w.raw(&MAGIC);
    w.u32(FORMAT_VERSION);
    w.u32(0);
    body(&mut w);
    let mut bytes = w.into_bytes();
    let length = bytes.len() + TRAILER_BYTES;
    // A state is a few megabytes at most.
    debug_assert!(length <= MAX_STATE_BYTES);
    bytes[12..16].copy_from_slice(&(length as u32).to_le_bytes());
    let checksum = crc32(&bytes);
    bytes.extend_from_slice(&checksum.to_le_bytes());
    bytes
}

/// The sections of a state whose frame has been checked.
#[derive(Debug)]
pub(crate) struct Sections<'a> {
    /// Name, version and contents.
    found: Vec<(Tag, &'a [u8])>,
}

impl<'a> Sections<'a> {
    /// Checks the frame of `state` and finds its sections.
    ///
    /// The order of the checks decides which error a file gets: the size,
    /// the magic, the version of the format, the stated length, the
    /// checksum, and then the sections. So a state of a newer format is
    /// reported as that even if this build cannot tell whether it is
    /// intact.
    pub fn parse(state: &'a [u8]) -> Result<Self, StateError> {
        if state.len() > MAX_STATE_BYTES {
            return Err(StateError::TooLarge {
                size: state.len(),
                limit: MAX_STATE_BYTES,
            });
        }
        match state.get(..MAGIC.len()) {
            Some(magic) if magic == MAGIC => {}
            // The start of the magic and nothing else: a state that was cut
            // off. Anything else is some other file.
            None if !state.is_empty() && MAGIC.starts_with(state) => {
                return Err(StateError::Damaged("the state ends in its first bytes"));
            }
            _ => return Err(StateError::NotAState),
        }
        let header = state
            .first_chunk::<HEADER_BYTES>()
            .ok_or(StateError::Damaged("the state ends in its first bytes"))?;
        let version = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        if version != FORMAT_VERSION {
            return Err(StateError::UnsupportedVersion {
                section: None,
                found: version,
            });
        }
        let length = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
        ensure(
            length as usize == state.len() && state.len() >= HEADER_BYTES + TRAILER_BYTES,
            "the state does not have the length it states",
        )?;
        let (body, trailer) = state.split_at(state.len() - TRAILER_BYTES);
        let stated = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
        ensure(crc32(body) == stated, "the checksum does not match")?;

        let mut found: Vec<(Tag, &[u8])> = Vec::new();
        let mut rest = &body[HEADER_BYTES..];
        while !rest.is_empty() {
            let (header, after) = rest
                .split_first_chunk::<SECTION_HEADER_BYTES>()
                .ok_or(StateError::Damaged("a section ends too early"))?;
            let name = [header[0], header[1], header[2], header[3]];
            let version = u16::from_le_bytes([header[4], header[5]]);
            let length = u32::from_le_bytes([header[6], header[7], header[8], header[9]]);
            let (contents, after) = after
                .split_at_checked(length as usize)
                .ok_or(StateError::Damaged("a section ends too early"))?;
            rest = after;
            let known = tag::ALL.iter().find(|tag| tag.name == name);
            let readable = known.is_some_and(|tag| (1..=tag.version).contains(&version));
            if !readable {
                // A version of 0 was never written by anything.
                ensure(known.is_none() || version != 0, "a section has version 0")?;
                return Err(StateError::UnsupportedVersion {
                    section: Some(name),
                    found: u32::from(version),
                });
            }
            ensure(
                found.iter().all(|(tag, _)| tag.name != name),
                "a section is there twice",
            )?;
            ensure(found.len() < MAX_SECTIONS, "too many sections")?;
            found.push((Tag { name, version }, contents));
        }
        Ok(Self { found })
    }

    /// A reader of the section `tag`, if the state has it.
    pub fn find(&self, tag: Tag) -> Option<Reader<'a>> {
        self.found
            .iter()
            .find(|(found, _)| found.name == tag.name)
            .map(|(found, contents)| Reader::new(contents, found.version))
    }

    /// A reader of the section `tag`, which every state has.
    pub fn open(&self, tag: Tag) -> Result<Reader<'a>, StateError> {
        self.find(tag)
            .ok_or(StateError::Damaged("a section is missing"))
    }

    /// Reads the section `tag` with `read` and checks that nothing of it
    /// is left over.
    pub fn read<T>(
        &self,
        tag: Tag,
        read: impl FnOnce(&mut Reader<'a>) -> Result<T, StateError>,
    ) -> Result<T, StateError> {
        let mut reader = self.open(tag)?;
        let value = read(&mut reader)?;
        reader.end()?;
        Ok(value)
    }
}

// ---------------------------------------------------------------------------
// The first two sections: what a state is of and what it needs
// ---------------------------------------------------------------------------

/// Writes the section with the configuration.
pub(crate) fn save_config(config: &MachineConfig, w: &mut Writer) {
    let MachineConfig {
        model,
        video,
        chip_memory,
        slow_memory,
        drives,
        audio_rate,
    } = *config;
    w.u8(match model {
        Model::A500 => 0,
        Model::A500Plus => 1,
        Model::A1200 => 2,
    });
    w.u8(match video {
        crate::agnus::VideoStandard::Pal => 0,
        crate::agnus::VideoStandard::Ntsc => 1,
    });
    // A machine has at most 2 MB of Chip memory, 1.5 MB of slow memory and
    // four drives.
    w.u32(chip_memory as u32);
    w.u32(slow_memory as u32);
    w.u8(drives as u8);
    w.u32(audio_rate);
}

/// Reads the section with the configuration and checks that a machine can
/// have it.
pub(crate) fn load_config(r: &mut Reader<'_>) -> Result<MachineConfig, StateError> {
    let config = MachineConfig {
        model: match r.u8()? {
            0 => Model::A500,
            1 => Model::A500Plus,
            2 => Model::A1200,
            _ => return Err(StateError::Damaged("there is no such model")),
        },
        video: match r.u8()? {
            0 => crate::agnus::VideoStandard::Pal,
            1 => crate::agnus::VideoStandard::Ntsc,
            _ => return Err(StateError::Damaged("there is no such video standard")),
        },
        chip_memory: r.u32()? as usize,
        slow_memory: r.u32()? as usize,
        drives: usize::from(r.u8()?),
        audio_rate: r.u32()?,
    };
    ensure(
        config.validate().is_ok(),
        "no machine has this configuration",
    )?;
    Ok(config)
}

/// Writes the section that says which files the state needs.
pub(crate) fn save_media(rom: ImageId, disks: &[StateDisk; DRIVES], w: &mut Writer) {
    rom.save_state(w);
    for disk in disks {
        match *disk {
            StateDisk::Empty => w.u8(0),
            StateDisk::Image(image) => {
                w.u8(1);
                image.save_state(w);
            }
            StateDisk::Whole => w.u8(2),
        }
    }
}

/// Reads the section that says which files the state needs.
pub(crate) fn load_media(r: &mut Reader<'_>) -> Result<(ImageId, [StateDisk; DRIVES]), StateError> {
    let rom = ImageId::load_state(r)?;
    let mut disks = [StateDisk::Empty; DRIVES];
    for disk in &mut disks {
        *disk = match r.u8()? {
            0 => StateDisk::Empty,
            1 => StateDisk::Image(ImageId::load_state(r)?),
            2 => StateDisk::Whole,
            _ => return Err(StateError::Damaged("a drive holds what no drive can")),
        };
    }
    Ok((rom, disks))
}

/// Says what a state is of and which files it needs, without loading it:
/// the configuration of its machine, its ROM, and the disk image of the
/// disk in each drive.
///
/// The frame of the state is checked completely (magic, version, length,
/// checksum, sections), and of its contents the two sections that hold the
/// answer. That a state passes here does not mean that it loads: the rest
/// is checked when it is loaded.
///
/// # Errors
///
/// [`StateError`]: `NotAState`, `UnsupportedVersion`, `Damaged` or
/// `TooLarge`.
pub fn inspect(state: &[u8]) -> Result<StateInfo, StateError> {
    let sections = Sections::parse(state)?;
    inspect_sections(&sections)
}

/// [`inspect`] for a state whose frame has been checked.
pub(crate) fn inspect_sections(sections: &Sections<'_>) -> Result<StateInfo, StateError> {
    let config = sections.read(tag::CONFIG, load_config)?;
    let (rom, disks) = sections.read(tag::MEDIA, load_media)?;
    for (drive, disk) in disks.iter().enumerate() {
        ensure(
            *disk == StateDisk::Empty || drive < config.drives,
            "a disk is where the machine has no drive",
        )?;
        ensure(
            (*disk == StateDisk::Empty) == sections.find(tag::DISKS[drive]).is_none(),
            "the list of disks does not agree with the disks",
        )?;
    }
    Ok(StateInfo {
        version: FORMAT_VERSION,
        config,
        rom,
        disks,
    })
}
