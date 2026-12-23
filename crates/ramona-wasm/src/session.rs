//! One emulated machine and the disks around it, as the shell drives them.
//!
//! A [`Session`] is everything the shell can hold in its hands: the machine,
//! which is there between "power on" and "power off", and the disks, which
//! are there whether the machine is on or not. All of it is safe code that
//! is tested natively; the exported functions in `abi` only pass numbers and
//! bytes through.
//!
//! # Disks
//!
//! A disk is put into one of [`DRIVE_SLOTS`] drives from the bytes of a file
//! (ADF, ADZ or ZIP: `ramona_disk::inspect` reads it, and the first disk image
//! found is the one that goes in). While the machine is off the disk waits
//! in its drive, and it is in the machine while that is on. Turning the
//! machine off and on again loses nothing that was written to a disk, as
//! with a real disk.
//!
//! What the machine writes stays in memory, in the disk's tracks.
//! [`Session::export_disk`] makes a standard disk image from it: the image
//! that was inserted, with every track written since then that still is a
//! standard track. Tracks that were written in another format cannot be held
//! by such an image; the report names them and they stay marked as changed.
//!
//! # Disks from the library
//!
//! The shell's game library keeps every imported image as it was, and what
//! machines wrote to it beside it (requirement DISK-3). For that it needs
//! three things from here:
//!
//! - [`Session::inspect_file`] reads a file as the user supplied it and
//!   says which disk images it holds, each with its volume name, and what
//!   was left out; the shell then takes the images one by one.
//! - [`Session::insert_image`] puts a plain image into a drive together
//!   with the changes that are stored for it.
//! - [`Session::collect_changes`] hands over the tracks that were written
//!   since the last call, as a block of [`crate::changes`]. A standard
//!   track comes as its sectors; any other track comes as its bit cells, so
//!   that it is kept as well, although no ADF file could hold it.
//!
//! The session never stores anything itself: where the changes are kept,
//! and "restore original disk", are the shell's business.
//!
//! A disk that comes with stored changes is built as the core asks for it:
//! the imported image first, then each stored track in its place
//! (`Disk::from_adf_bytes` and `Disk::with_track`). The disk then knows
//! which image it came from and which tracks differ from it, so a saved
//! state holds those tracks only and names the image.
//!
//! # Fast loading
//!
//! [`Session::set_fast_loading`] switches the option on and off, and
//! [`Session::may_run_unthrottled`] says after a field whether the shell may
//! run the next one at once instead of waiting for its time (requirement
//! DISK-5). What the machine does is the same either way: only the waiting
//! is left out. The setting belongs to the machine: it starts switched off
//! with every machine that is built, and a saved state carries it, so the
//! shell sets it again after a start and after a load.
//!
//! # Saved states
//!
//! The state of the running machine as bytes, and back: see [`saved`].
//!
//! # The status block
//!
//! The shell wants the state of the lights after every field. A text would
//! have to be built and parsed fifty times a second, so the state is a small
//! block of bytes at a fixed place instead: [`STATUS_LEN`] bytes, numbers in
//! little-endian order (the order of WebAssembly memory).
//!
//! | Offset | Size | What |
//! |-------:|-----:|------|
//! | 0 | 4 | [`STATUS_VERSION`]: the layout of this block |
//! | 4 | 4 | flags, see below |
//! | 8 | 8 | fields completed since power-on |
//! | 16 | 8 | clock periods of the processor since power-on |
//! | 24 | 4 | clock periods per second |
//! | 28 | 4 | audio samples per second |
//! | 32 | 4 | stereo samples lost because nobody took them (stops at the largest number) |
//! | 36 | 4 | number of drives of the machine (0 while it is off) |
//! | 40 | 4 × 4 | one entry per drive, DF0 first: flags, cylinder, side, 0 |
//! | 56 | 2 | the first row of the frame buffer that shows bit-planes |
//! | 58 | 2 | the row after the last one that does; 0 if there is none |
//!
//! Flags of the machine: bit 0 [`FLAG_ON`], bit 1 [`FLAG_POWER_LED`], bit 2
//! [`FLAG_INTERLACE`], bit 3 [`FLAG_LONG_FRAME`], bit 4 [`FLAG_FIELD_ENDED`],
//! bit 5 [`FLAG_AUDIO_FILTER`], bit 6 [`FLAG_CAPS_LOCK`], bit 7
//! [`FLAG_FAST_LOADING`], bit 8 [`FLAG_LOADING`].
//!
//! Flags of a drive: bit 0 [`DRIVE_CONNECTED`], bit 1 [`DRIVE_HAS_DISK`], bit
//! 2 [`DRIVE_MOTOR`], bit 3 [`DRIVE_WRITE_PROTECTED`], bit 4
//! [`DRIVE_UNSAVED`], bit 5 [`DRIVE_MODIFIED`].

use std::collections::{BTreeMap, BTreeSet};

use ramona_core::agnus::VideoStandard;
use ramona_core::floppy::{Disk, TrackContent};
use ramona_core::keyboard::{KEY_TABLE, raw_key_from_code};
use ramona_core::machine::{
    BYTES_PER_PIXEL, FRAME_HEIGHT, FRAME_WIDTH, Joystick, Machine, MachineConfig, MachineError,
};
use ramona_disk::adf::{ADF_SIZE, TRACK_SIZE};
use ramona_disk::mfm::{MfmTrack, encode_track};
use ramona_disk::{
    DiskDate, FoundImage, Packing, SkipReason, UnsupportedFormat, VolumeNameError, blank_data_disk,
};

use crate::changes::{self, TrackChange};
use crate::json::JsonWriter;

pub mod saved;

/// How many drives a session has room for: DF0 to DF3.
pub const DRIVE_SLOTS: usize = ramona_core::floppy::DRIVES;

/// The length of the status block in bytes.
pub const STATUS_LEN: usize = 60;
/// The layout of the status block. It changes when the block does.
pub const STATUS_VERSION: u32 = 2;

/// Where the fields of the status block are.
pub mod offset {
    pub const VERSION: usize = 0;
    pub const FLAGS: usize = 4;
    pub const FRAMES: usize = 8;
    pub const CLOCK: usize = 16;
    pub const CLOCK_HZ: usize = 24;
    pub const AUDIO_RATE: usize = 28;
    pub const AUDIO_DROPPED: usize = 32;
    pub const DRIVES: usize = 36;
    pub const DRIVE_TABLE: usize = 40;
    /// The size of one entry of the drive table.
    pub const DRIVE_ENTRY: usize = 4;
    pub const PICTURE_ROWS: usize = 56;
}

/// A machine exists: the power is on.
pub const FLAG_ON: u32 = 1 << 0;
/// The power light is bright.
pub const FLAG_POWER_LED: u32 = 1 << 1;
/// The field in the frame buffer belongs to an interlaced picture.
pub const FLAG_INTERLACE: u32 = 1 << 2;
/// The field in the frame buffer is a long one: its lines lie above those
/// of the short field that follows.
pub const FLAG_LONG_FRAME: u32 = 1 << 3;
/// The last [`Session::run_frame`] ended with a complete field.
pub const FLAG_FIELD_ENDED: u32 = 1 << 4;
/// The switchable low-pass filter is in the signal path.
pub const FLAG_AUDIO_FILTER: u32 = 1 << 5;
/// The light in the Caps Lock key is on.
pub const FLAG_CAPS_LOCK: u32 = 1 << 6;
/// The fast loading option is switched on.
pub const FLAG_FAST_LOADING: u32 = 1 << 7;
/// The machine is loading from a disk, as far as the core can tell (see
/// `Machine::is_loading`), whether the option is on or not.
pub const FLAG_LOADING: u32 = 1 << 8;

/// The machine has this drive.
pub const DRIVE_CONNECTED: u8 = 1 << 0;
/// A disk is in the drive.
pub const DRIVE_HAS_DISK: u8 = 1 << 1;
/// The motor is on, and with it the drive's light.
pub const DRIVE_MOTOR: u8 = 1 << 2;
/// The disk's write-protect tab is open.
pub const DRIVE_WRITE_PROTECTED: u8 = 1 << 3;
/// The disk has tracks that were written and not exported since.
pub const DRIVE_UNSAVED: u8 = 1 << 4;
/// The disk is no longer the image that was inserted: changes were exported.
pub const DRIVE_MODIFIED: u8 = 1 << 5;

/// Joystick switches as the shell passes them: bits of one number.
pub mod joystick {
    pub const UP: u32 = 1 << 0;
    pub const DOWN: u32 = 1 << 1;
    pub const LEFT: u32 = 1 << 2;
    pub const RIGHT: u32 = 1 << 3;
    pub const FIRE: u32 = 1 << 4;
    /// The second fire button (requirement IN-8).
    pub const FIRE2: u32 = 1 << 5;
}

/// Mouse buttons as the shell passes them: bits of one number.
pub mod mouse {
    pub const LEFT: u32 = 1 << 0;
    pub const RIGHT: u32 = 1 << 1;
    pub const MIDDLE: u32 = 1 << 2;
}

/// The most counts one call moves the mouse along an axis. The counters
/// behind JOYxDAT have eight bits; software reads them once per field and
/// can tell a movement of up to 127 counts (see `Machine::move_mouse`).
pub const MOUSE_STEP_LIMIT: i32 = 127;

/// The configuration of a machine preset, by the name the shell uses for it
/// (`a500`, `a500plus`, `a1200`), or `None` if this version of the core
/// cannot start it.
///
/// All three start.
pub fn preset_config(preset: &str) -> Option<MachineConfig> {
    match preset {
        "a500" => Some(MachineConfig::a500()),
        "a500plus" => Some(MachineConfig::a500_plus()),
        "a1200" => Some(MachineConfig::a1200()),
        _ => None,
    }
}

/// The smallest amount by which memory is varied: chip memory has at least
/// this much, and slow memory is a multiple of it (see
/// `ramona_core::machine::MachineConfig`).
const MEMORY_STEP: usize = 0x4_0000;

/// What may be chosen about the machine of a preset, and what it has if
/// nothing is chosen (requirement ADV-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetOptions {
    /// The sizes of chip memory the model can have, in bytes, smallest first.
    pub chip_memory: Vec<usize>,
    /// The chip memory of the preset.
    pub default_chip_memory: usize,
    /// The sizes of slow memory, in bytes, smallest first; the first is 0.
    pub slow_memory: Vec<usize>,
    /// The slow memory of the preset.
    pub default_slow_memory: usize,
    /// The television standards, the preset's own first.
    pub video: Vec<VideoStandard>,
    /// The most floppy drives.
    pub max_drives: usize,
}

/// The options of a machine preset, or `None` if this version of the core
/// cannot start it. Every combination of them builds a machine.
pub fn preset_options(preset: &str) -> Option<PresetOptions> {
    let config = preset_config(preset)?;
    let chip_memory = std::iter::successors(Some(MEMORY_STEP), |size| size.checked_mul(2))
        .take_while(|&size| size <= config.model.chip_memory_max())
        .collect();
    Some(PresetOptions {
        chip_memory,
        default_chip_memory: config.chip_memory,
        slow_memory: (0..=config.model.slow_memory_max())
            .step_by(MEMORY_STEP)
            .collect(),
        default_slow_memory: config.slow_memory,
        video: vec![VideoStandard::Pal, VideoStandard::Ntsc],
        max_drives: DRIVE_SLOTS,
    })
}

/// The name of a television standard in the JSON documents.
pub fn video_name(video: VideoStandard) -> &'static str {
    match video {
        VideoStandard::Pal => "pal",
        VideoStandard::Ntsc => "ntsc",
    }
}

/// What the user has chosen about the machine to start. `None` takes what
/// the preset has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MachineChoice {
    /// Bytes of chip memory.
    pub chip_memory: Option<usize>,
    /// Bytes of slow memory.
    pub slow_memory: Option<usize>,
    pub video: Option<VideoStandard>,
}

/// The number that stands for "as the preset has it" where a choice crosses
/// the boundary as a number.
pub const PRESET_DEFAULT: u32 = u32::MAX;

impl MachineChoice {
    /// Reads a choice from the numbers of `ramona_machine_start`: sizes in
    /// bytes, and 0 for PAL or 1 for NTSC; [`PRESET_DEFAULT`] leaves a
    /// choice to the preset.
    ///
    /// # Errors
    ///
    /// [`StartError::Config`] if there is no such television standard. The
    /// sizes are checked when the machine is built.
    pub fn from_numbers(
        chip_memory: u32,
        slow_memory: u32,
        video: u32,
    ) -> Result<Self, StartError> {
        let bytes = |size: u32| (size != PRESET_DEFAULT).then_some(size as usize);
        Ok(Self {
            chip_memory: bytes(chip_memory),
            slow_memory: bytes(slow_memory),
            video: match video {
                PRESET_DEFAULT => None,
                0 => Some(VideoStandard::Pal),
                1 => Some(VideoStandard::Ntsc),
                other => {
                    return Err(StartError::Config(format!(
                        "{other} is not a television standard (0 is PAL, 1 is NTSC)"
                    )));
                }
            },
        })
    }
}

/// Whether `preset` names a machine that Ramona knows, startable or not.
pub fn preset_is_known(preset: &str) -> bool {
    ramona_rom::Machine::ALL
        .into_iter()
        .any(|machine| crate::report::machine_name(machine) == preset)
}

/// Why a machine could not be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// There is no preset of this name.
    UnknownPreset,
    /// The preset exists, and this version of the core cannot start it yet.
    NotAvailable,
    /// The ROM image has a size no Kickstart has.
    RomSize(usize),
    /// The machine cannot be built this way: the sentence says why.
    Config(String),
}

impl StartError {
    /// The name of the error in the JSON document.
    pub fn name(&self) -> &'static str {
        match self {
            StartError::UnknownPreset => "unknown-preset",
            StartError::NotAvailable => "not-available",
            StartError::RomSize(_) => "rom-size",
            StartError::Config(_) => "config",
        }
    }

    /// One sentence for a person.
    pub fn message(&self) -> String {
        match self {
            StartError::UnknownPreset => "There is no machine of this name.".to_owned(),
            StartError::NotAvailable => "This machine is not available yet.".to_owned(),
            StartError::RomSize(size) => {
                format!("The ROM image has {size} bytes; a Kickstart has 262144 or 524288.")
            }
            StartError::Config(reason) => format!("The machine cannot be built: {reason}."),
        }
    }
}

/// What the shell needs to know about a machine that has started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineFacts {
    pub preset: String,
    /// Pixels per row of the frame buffer.
    pub frame_width: usize,
    /// Rows of the frame buffer: the raster lines of one field.
    pub frame_height: usize,
    pub audio_rate: u32,
    pub drives: usize,
    pub clock_hz: u32,
    pub video: VideoStandard,
    /// Bytes of chip memory.
    pub chip_memory: usize,
    /// Bytes of slow memory.
    pub slow_memory: usize,
}

impl MachineFacts {
    /// The facts of a machine that was built for `preset`.
    fn of(preset: &str, machine: &Machine) -> Self {
        let config = machine.config();
        Self {
            preset: preset.to_owned(),
            frame_width: FRAME_WIDTH,
            frame_height: FRAME_HEIGHT,
            audio_rate: machine.audio_rate(),
            drives: machine.drives(),
            clock_hz: machine.clock_hz(),
            video: config.video,
            chip_memory: config.chip_memory,
            slow_memory: config.slow_memory,
        }
    }

    /// Writes the facts as members of the object that `writer` is in.
    fn write_members(&self, writer: &mut JsonWriter) {
        writer
            .key("preset")
            .string(&self.preset)
            .key("frame_width")
            .number(size(self.frame_width))
            .key("frame_height")
            .number(size(self.frame_height))
            .key("audio_rate")
            .number(u64::from(self.audio_rate))
            .key("drives")
            .number(size(self.drives))
            .key("clock_hz")
            .number(u64::from(self.clock_hz))
            .key("video")
            .string(video_name(self.video))
            .key("chip_memory")
            .number(size(self.chip_memory))
            .key("slow_memory")
            .number(size(self.slow_memory));
    }
}

/// Something that was left out when a disk file was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedFile {
    pub name: String,
    /// The reason in one plain sentence, from `ramona_disk`.
    pub reason: String,
}

/// Why no disk went into a drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertError {
    /// There is no such drive.
    NoDrive,
    /// The file holds no disk image: see what was skipped.
    NoImage,
    /// The changes that came with an image are not a well-formed block, or
    /// do not make a disk.
    BadChanges,
}

impl InsertError {
    pub fn name(self) -> &'static str {
        match self {
            InsertError::NoDrive => "no-drive",
            InsertError::NoImage => "no-image",
            InsertError::BadChanges => "bad-changes",
        }
    }
}

/// What became of a file that was offered as a disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertOutcome {
    pub drive: usize,
    /// The name of the image that went into the drive, or `None` if none
    /// did.
    pub inserted: Option<String>,
    /// How the inserted image was packed: `plain`, `gzip` or `zip`.
    pub packing: Option<&'static str>,
    /// The names of all disk images found in the file, in order. The first
    /// one is the one that was inserted.
    pub images: Vec<String>,
    /// What was left out, and why.
    pub skipped: Vec<SkippedFile>,
    /// A disk was in the drive and has been taken out.
    pub replaced: bool,
    pub error: Option<InsertError>,
}

/// What [`Session::export_disk`] made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportReport {
    pub drive: usize,
    /// The name of the image.
    pub name: String,
    /// The size of the image in bytes.
    pub size: usize,
    /// The written tracks that are in the image now.
    pub saved: Vec<usize>,
    /// The written tracks that are not standard tracks and are therefore
    /// not in the image.
    pub non_standard: Vec<usize>,
}

/// A disk in a drive.
#[derive(Debug, Clone)]
struct Slot {
    /// The name of the image.
    name: String,
    /// The image that an export gives.
    image: SlotImage,
    /// The disk itself while no machine holds it.
    parked: Option<Disk>,
    /// `image` is no longer what was inserted: an export or a collection
    /// of changes has brought it up to date, or the disk came with changes.
    modified: bool,
}

/// The image of a disk in a drive: as it was inserted, and brought up to date
/// by every export and every collection of changes.
#[derive(Debug, Clone)]
struct SlotImage {
    /// The bytes, of the size of a standard image.
    bytes: Vec<u8>,
    /// What the image was imported with in the tracks that have been replaced
    /// since.
    imported: BTreeMap<usize, Vec<u8>>,
    /// The tracks that are no standard tracks and so are not in `bytes`: they
    /// were handed to the shell as bit cells, or came from it so.
    bit_cell_tracks: BTreeSet<usize>,
}

impl SlotImage {
    /// The image as it was imported.
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            imported: BTreeMap::new(),
            bit_cell_tracks: BTreeSet::new(),
        }
    }

    /// Track `track` is a standard track with these sectors now. `None`, and
    /// no change, if there is no such track or `data` is not one.
    fn put_sectors(&mut self, track: usize, data: &[u8]) -> Option<()> {
        let at = track * TRACK_SIZE;
        let place = self.bytes.get_mut(at..at + TRACK_SIZE)?;
        if data.len() != TRACK_SIZE {
            return None;
        }
        self.imported.entry(track).or_insert_with(|| place.to_vec());
        place.copy_from_slice(data);
        self.bit_cell_tracks.remove(&track);
        Some(())
    }

    /// Track `track` is no standard track now, and no image can hold it. The
    /// image shows the track as it was imported, and not sectors that were on
    /// it in between: the shell does the same with the changes it has stored.
    fn put_bit_cells(&mut self, track: usize) {
        if let Some(imported) = self.imported.remove(&track) {
            let at = track * TRACK_SIZE;
            self.bytes[at..at + TRACK_SIZE].copy_from_slice(&imported);
        }
        self.bit_cell_tracks.insert(track);
    }
}

/// The machine, if it is on, and the disks. See the [module text](self).
#[derive(Debug)]
pub struct Session {
    machine: Option<Machine>,
    preset: String,
    slots: [Option<Slot>; DRIVE_SLOTS],
    status: [u8; STATUS_LEN],
    /// The image of the last export, until the shell has taken it.
    export: Vec<u8>,
    /// The block of the last [`Session::collect_changes`], until the shell
    /// has taken it.
    changes: Vec<u8>,
    /// The disk images of the last [`Session::inspect_file`], until the
    /// shell has taken them.
    inspected: Vec<FoundImage>,
    /// The picture of the RP9 package of that inspection; empty without one.
    inspected_picture: Vec<u8>,
    /// The image of the last [`Session::format_disk`], until the shell has
    /// taken it.
    formatted: Vec<u8>,
    /// Whether the last `run_frame` ended with a complete field.
    field_ended: bool,
    /// The state of the last [`Session::save_state`], until the shell has
    /// taken it.
    saved: Vec<u8>,
    /// The disk images the shell has offered for the next
    /// [`Session::restore_state`], by drive.
    offered: [Option<saved::OfferedDisk>; DRIVE_SLOTS],
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// No machine and no disks.
    pub fn new() -> Self {
        Self {
            machine: None,
            preset: String::new(),
            slots: [const { None }; DRIVE_SLOTS],
            status: [0; STATUS_LEN],
            export: Vec::new(),
            formatted: Vec::new(),
            changes: Vec::new(),
            inspected: Vec::new(),
            inspected_picture: Vec::new(),
            field_ended: false,
            saved: Vec::new(),
            offered: [const { None }; DRIVE_SLOTS],
        }
    }

    // ----- The machine -----

    /// Builds the machine of a preset and turns it on. A machine that is
    /// already on is turned off first. The disks in the first `drives`
    /// drives go into the new machine.
    ///
    /// # Errors
    ///
    /// [`StartError`]; the session is then without a machine, and the disks
    /// stay where they are.
    pub fn start(
        &mut self,
        preset: &str,
        rom: Vec<u8>,
        audio_rate: u32,
        drives: usize,
    ) -> Result<MachineFacts, StartError> {
        self.start_with(preset, rom, audio_rate, drives, MachineChoice::default())
    }

    /// Like [`start`](Self::start), with the user's choice of memory and
    /// television standard in place of the preset's.
    ///
    /// # Errors
    ///
    /// [`StartError`], as for [`start`](Self::start); a choice the model
    /// does not allow is a [`StartError::Config`].
    pub fn start_with(
        &mut self,
        preset: &str,
        rom: Vec<u8>,
        audio_rate: u32,
        drives: usize,
        choice: MachineChoice,
    ) -> Result<MachineFacts, StartError> {
        self.power_off();
        let Some(mut config) = preset_config(preset) else {
            return Err(if preset_is_known(preset) {
                StartError::NotAvailable
            } else {
                StartError::UnknownPreset
            });
        };
        config.audio_rate = audio_rate;
        config.drives = drives;
        config.chip_memory = choice.chip_memory.unwrap_or(config.chip_memory);
        config.slow_memory = choice.slow_memory.unwrap_or(config.slow_memory);
        config.video = choice.video.unwrap_or(config.video);
        let mut machine = Machine::new(config, rom).map_err(|error| match error {
            MachineError::RomSize(size) => StartError::RomSize(size),
            other => StartError::Config(other.to_string()),
        })?;
        for (drive, slot) in self.slots.iter_mut().enumerate() {
            let Some(slot) = slot else { continue };
            if drive >= machine.drives() {
                continue;
            }
            if let Some(disk) = slot.parked.take() {
                // The drive exists and is empty: the machine is new.
                if let Err(disk) = machine.insert_disk(drive, disk) {
                    slot.parked = Some(disk);
                }
            }
        }
        let facts = MachineFacts::of(preset, &machine);
        self.machine = Some(machine);
        self.preset = preset.to_owned();
        self.field_ended = false;
        Ok(facts)
    }

    /// Turns the machine off. The disks stay in their drives, with
    /// everything that was written to them.
    pub fn power_off(&mut self) {
        let Some(mut machine) = self.machine.take() else {
            return;
        };
        for (drive, slot) in self.slots.iter_mut().enumerate() {
            let disk = machine.eject_disk(drive);
            if let Some(slot) = slot
                && disk.is_some()
            {
                slot.parked = disk;
            }
        }
        self.field_ended = false;
    }

    /// Whether a machine is on.
    pub fn is_on(&self) -> bool {
        self.machine.is_some()
    }

    /// The machine, for tests and tools.
    pub fn machine(&self) -> Option<&Machine> {
        self.machine.as_ref()
    }

    /// The machine, for tests and tools.
    pub fn machine_mut(&mut self) -> Option<&mut Machine> {
        self.machine.as_mut()
    }

    /// Runs the machine to the start of the next field. `None` if it is
    /// off; otherwise whether a field ended (see `Machine::run_frame`).
    pub fn run_frame(&mut self) -> Option<bool> {
        let machine = self.machine.as_mut()?;
        self.field_ended = machine.run_frame();
        Some(self.field_ended)
    }

    /// The last completed field: `frame_height` rows of `frame_width`
    /// pixels of four bytes, red, green, blue, alpha. Empty while the
    /// machine is off.
    pub fn frame(&self) -> &[u8] {
        match &self.machine {
            Some(machine) => machine.frame_buffer(),
            None => &[],
        }
    }

    /// The number of bytes of a frame.
    pub const fn frame_len() -> usize {
        FRAME_WIDTH * FRAME_HEIGHT * BYTES_PER_PIXEL
    }

    /// The samples made since [`clear_audio`](Self::clear_audio): signed
    /// 16-bit, interleaved left, right. Empty while the machine is off.
    pub fn audio(&self) -> &[i16] {
        match &self.machine {
            Some(machine) => machine.audio_samples(),
            None => &[],
        }
    }

    /// Empties the sample buffer, after the shell has taken the samples.
    pub fn clear_audio(&mut self) {
        if let Some(machine) = &mut self.machine {
            machine.clear_audio();
        }
    }

    /// Says what time it is for the host (see `Machine::set_host_time`).
    /// `false` if the machine is off or has no battery-backed clock.
    pub fn set_host_time(&mut self, seconds: u64) -> bool {
        self.machine
            .as_mut()
            .is_some_and(|machine| machine.set_host_time(seconds))
    }

    /// Switches fast loading on or off (see `Machine::set_fast_loading`).
    /// `false` if the machine is off.
    pub fn set_fast_loading(&mut self, on: bool) -> bool {
        match &mut self.machine {
            Some(machine) => {
                machine.set_fast_loading(on);
                true
            }
            None => false,
        }
    }

    /// Whether the shell may run the next field at once: fast loading is
    /// on and the machine is loading. The answer holds for one field; the
    /// shell asks again after each.
    pub fn may_run_unthrottled(&self) -> bool {
        self.machine
            .as_ref()
            .is_some_and(Machine::may_run_unthrottled)
    }

    /// Pulls the reset line. `false` if the machine is off.
    pub fn reset(&mut self) -> bool {
        match &mut self.machine {
            Some(machine) => {
                machine.reset();
                true
            }
            None => false,
        }
    }

    /// Turns the machine off and on again: memory is cleared, the disks
    /// stay in. `false` if the machine is off.
    pub fn power_cycle(&mut self) -> bool {
        match &mut self.machine {
            Some(machine) => {
                machine.power_on();
                self.field_ended = false;
                true
            }
            None => false,
        }
    }

    // ----- Input -----

    /// Sets the switches of a joystick in controller port `port` (0 or 1;
    /// 1 is the usual joystick port) from the bits of [`joystick`]. `false`
    /// if the machine is off or there is no such port.
    pub fn set_joystick(&mut self, port: usize, bits: u32) -> bool {
        let Some(machine) = self.machine.as_mut().filter(|_| port < 2) else {
            return false;
        };
        let directions = Joystick {
            up: bits & joystick::UP != 0,
            down: bits & joystick::DOWN != 0,
            left: bits & joystick::LEFT != 0,
            right: bits & joystick::RIGHT != 0,
        };
        machine.set_joystick(port, directions, bits & joystick::FIRE != 0);
        machine.set_second_fire(port, bits & joystick::FIRE2 != 0);
        true
    }

    /// Moves a mouse in controller port `port` by `dx` counts to the right
    /// and `dy` counts towards the user. A movement of more than
    /// [`MOUSE_STEP_LIMIT`] counts is cut to that. Returns the movement
    /// that was made, or `None` if the machine is off or there is no such
    /// port.
    pub fn move_mouse(&mut self, port: usize, dx: i32, dy: i32) -> Option<(i8, i8)> {
        let machine = self.machine.as_mut().filter(|_| port < 2)?;
        let dx = clamp_step(dx);
        let dy = clamp_step(dy);
        machine.move_mouse(port, dx, dy);
        Some((dx, dy))
    }

    /// Sets the buttons of a mouse in controller port `port` from the bits
    /// of [`mouse`]. `false` if the machine is off or there is no such port.
    pub fn set_mouse_buttons(&mut self, port: usize, bits: u32) -> bool {
        let Some(machine) = self.machine.as_mut().filter(|_| port < 2) else {
            return false;
        };
        machine.set_mouse_buttons(
            port,
            bits & mouse::LEFT != 0,
            bits & mouse::RIGHT != 0,
            bits & mouse::MIDDLE != 0,
        );
        true
    }

    /// A key goes down or up, by its raw key code. `false` if the machine
    /// is off or there is no key with that code.
    pub fn key(&mut self, raw: u32, down: bool) -> bool {
        let (Some(machine), Ok(code)) = (self.machine.as_mut(), u8::try_from(raw)) else {
            return false;
        };
        if down {
            machine.key_down(code)
        } else {
            machine.key_up(code)
        }
    }

    /// A key goes down or up, by the `code` of a browser's keyboard event.
    /// Returns the raw key code it stands for, or `None` if the machine is
    /// off or no Amiga key belongs to that code.
    pub fn key_by_code(&mut self, code: &str, down: bool) -> Option<u8> {
        let raw = raw_code(code)?;
        self.key(u32::from(raw), down).then_some(raw)
    }

    // ----- Disks -----

    /// The disk in a drive, wherever it is at the moment.
    fn disk(&self, drive: usize) -> Option<&Disk> {
        let slot = self.slots.get(drive)?.as_ref()?;
        match &slot.parked {
            Some(disk) => Some(disk),
            None => self.machine.as_ref()?.disk(drive),
        }
    }

    fn disk_mut(&mut self, drive: usize) -> Option<&mut Disk> {
        let slot = self.slots.get_mut(drive)?.as_mut()?;
        match &mut slot.parked {
            Some(disk) => Some(disk),
            None => self.machine.as_mut()?.disk_mut(drive),
        }
    }

    /// Whether `drive` can take a disk now: one of the machine's drives
    /// while it is on, any of the [`DRIVE_SLOTS`] while it is off.
    fn drive_exists(&self, drive: usize) -> bool {
        match &self.machine {
            Some(machine) => drive < machine.drives(),
            None => drive < DRIVE_SLOTS,
        }
    }

    /// Reads a file as the user supplied it and puts the first disk image
    /// in it into drive `drive`. A disk that is in the drive is taken out
    /// first, with whatever was written to it: the shell asks before.
    ///
    /// Nothing changes if the file holds no disk image or there is no such
    /// drive; the outcome then says so.
    pub fn insert_disk(
        &mut self,
        drive: usize,
        file_name: &str,
        data: &[u8],
        write_protected: bool,
    ) -> InsertOutcome {
        let mut outcome = InsertOutcome {
            drive,
            inserted: None,
            packing: None,
            images: Vec::new(),
            skipped: Vec::new(),
            replaced: false,
            error: None,
        };
        if !self.drive_exists(drive) {
            outcome.error = Some(InsertError::NoDrive);
            return outcome;
        }
        let report = ramona_disk::inspect(file_name, data);
        outcome.skipped = report
            .skipped
            .iter()
            .map(|item| SkippedFile {
                name: item.name.clone(),
                reason: item.reason.to_string(),
            })
            .collect();
        outcome.images = report
            .images
            .iter()
            .map(|image| image.name.clone())
            .collect();
        let mut images = report.images.into_iter();
        // `inspect` only reports images of the standard size, so the first
        // one always makes a disk; a later kind of image that does not is
        // treated like a file without an image.
        let Some((image, mut disk)) = images
            .next()
            .and_then(|image| Disk::from_adf_bytes(&image.data).map(|disk| (image, disk)))
        else {
            outcome.error = Some(InsertError::NoImage);
            return outcome;
        };
        disk.set_write_protected(write_protected);
        outcome.replaced = self.eject_disk(drive);
        let parked = match &mut self.machine {
            Some(machine) => machine.insert_disk(drive, disk).err(),
            None => Some(disk),
        };
        outcome.packing = Some(match image.packing {
            Packing::Plain => "plain",
            Packing::Gzip => "gzip",
            Packing::Zip => "zip",
        });
        outcome.inserted = Some(image.name.clone());
        self.slots[drive] = Some(Slot {
            name: image.name,
            image: SlotImage::new(image.data),
            parked,
            modified: false,
        });
        outcome
    }

    /// Puts a plain disk image into drive `drive`, with the changes that
    /// the shell has stored for it: a block of [`crate::changes`], which may
    /// be empty. A disk that is in the drive is taken out first.
    ///
    /// The disk is the image with every stored track in its place: sectors
    /// are laid out as a standard track, bit cells are taken as they are.
    /// Nothing counts as written afterwards: these changes are stored
    /// already.
    ///
    /// Nothing changes if there is no such drive, if `image` does not have
    /// the size of a standard image, or if the block is malformed; the
    /// outcome then says so.
    pub fn insert_image(
        &mut self,
        drive: usize,
        name: &str,
        image: &[u8],
        stored: &[u8],
        write_protected: bool,
    ) -> InsertOutcome {
        let mut outcome = InsertOutcome {
            drive,
            inserted: None,
            packing: None,
            images: Vec::new(),
            skipped: Vec::new(),
            replaced: false,
            error: None,
        };
        if !self.drive_exists(drive) {
            outcome.error = Some(InsertError::NoDrive);
            return outcome;
        }
        if image.len() != ADF_SIZE {
            outcome.error = Some(InsertError::NoImage);
            return outcome;
        }
        let Some((image, mut disk, changed)) = changed_disk(image, stored) else {
            outcome.error = Some(InsertError::BadChanges);
            return outcome;
        };
        disk.set_write_protected(write_protected);
        outcome.replaced = self.eject_disk(drive);
        let parked = match &mut self.machine {
            Some(machine) => machine.insert_disk(drive, disk).err(),
            None => Some(disk),
        };
        outcome.packing = Some("plain");
        outcome.inserted = Some(name.to_owned());
        outcome.images = vec![name.to_owned()];
        self.slots[drive] = Some(Slot {
            name: name.to_owned(),
            image,
            parked,
            modified: changed,
        });
        outcome
    }

    /// Gathers the tracks of the disk in drive `drive` that were written
    /// since they were last gathered or exported, as a block of
    /// [`crate::changes`] for the shell to take with
    /// [`changes`](Self::changes). Returns the number of tracks; 0 if there
    /// are none or the drive is empty.
    ///
    /// The tracks count as saved from here on: the shell stores what it is
    /// given. A standard track also goes into the image that the next
    /// export starts from.
    pub fn collect_changes(&mut self, drive: usize) -> usize {
        self.gather(drive, false)
    }

    /// Like [`collect_changes`](Self::collect_changes), for every track of
    /// the disk that differs from the image it was made from, whether it
    /// was written lately or not: everything the shell has to have stored
    /// for the disk to be this disk again. Nothing counts as written
    /// afterwards.
    ///
    /// This is what the shell asks for after a state was loaded
    /// ([`Session::restore_state`]): the tracks a state carries are the
    /// truth for the disk from then on, and the shell brings what it has
    /// stored in line with them.
    pub fn collect_all_changes(&mut self, drive: usize) -> usize {
        self.gather(drive, true)
    }

    /// Gathers tracks of the disk in drive `drive` as a block: those that
    /// differ from its image if `all` is set, those written since the last
    /// time otherwise.
    fn gather(&mut self, drive: usize, all: bool) -> usize {
        self.changes = Vec::new();
        let Some(disk) = self.disk(drive) else {
            return 0;
        };
        let mut found = Vec::new();
        for track in 0..ramona_disk::adf::TRACKS {
            let wanted = if all {
                disk.is_changed(track)
            } else {
                disk.is_dirty(track)
            };
            if !wanted {
                continue;
            }
            found.push(match disk.track_content(track) {
                Some(TrackContent::Standard(data)) => TrackChange::Sectors {
                    track,
                    data: data.to_vec(),
                },
                _ => {
                    let Some(cells) = disk.track(track) else {
                        continue;
                    };
                    TrackChange::BitCells {
                        track,
                        bits: cells.bit_len(),
                        bytes: cells.as_bytes().to_vec(),
                    }
                }
            });
        }
        if let Some(disk) = self.disk_mut(drive) {
            if all {
                disk.mark_all_saved();
            } else {
                for change in &found {
                    disk.mark_saved(change.track());
                }
            }
        }
        if found.is_empty() {
            return 0;
        }
        if let Some(Some(slot)) = self.slots.get_mut(drive) {
            slot.modified = true;
            for change in &found {
                match change {
                    TrackChange::Sectors { track, data } => {
                        slot.image.put_sectors(*track, data);
                    }
                    TrackChange::BitCells { track, .. } => {
                        slot.image.put_bit_cells(*track);
                    }
                }
            }
        }
        self.changes = changes::encode(&found);
        found.len()
    }

    /// The block of the last [`collect_changes`](Self::collect_changes).
    pub fn changes(&self) -> &[u8] {
        &self.changes
    }

    /// Forgets the block of the last collection, once the shell has taken
    /// it.
    pub fn release_changes(&mut self) {
        self.changes = Vec::new();
    }

    // ----- Looking into files -----

    /// Reads a file as the user supplied it (ADF, ADZ, ZIP or RP9) and keeps the
    /// disk images found in it for the shell to take with
    /// [`inspected_image`](Self::inspected_image). Returns a JSON document
    /// about them and about what was left out (see [`inspect_json`]).
    /// Images of an earlier call are forgotten. No drive is touched.
    pub fn inspect_file(&mut self, file_name: &str, data: &[u8]) -> String {
        let report = ramona_disk::inspect(file_name, data);
        let json = inspect_json(&report);
        self.inspected = report.images;
        self.inspected_picture = report
            .package
            .and_then(|package| package.picture)
            .unwrap_or_default();
        json
    }

    /// The plain image number `index` of the last inspection, or nothing if
    /// there is no such image.
    pub fn inspected_image(&self, index: usize) -> &[u8] {
        self.inspected
            .get(index)
            .map_or(&[], |image| image.data.as_slice())
    }

    /// The picture that came with the RP9 package of the last inspection, or
    /// nothing.
    pub fn inspected_picture(&self) -> &[u8] {
        &self.inspected_picture
    }

    /// Forgets the images of the last inspection, once the shell has taken
    /// them.
    pub fn release_inspection(&mut self) {
        self.inspected = Vec::new();
        self.inspected_picture = Vec::new();
    }

    /// Takes the disk out of drive `drive`. Whatever was written to it and
    /// not exported is gone. `false` if the drive was empty.
    pub fn eject_disk(&mut self, drive: usize) -> bool {
        let Some(slot) = self.slots.get_mut(drive) else {
            return false;
        };
        if slot.take().is_none() {
            return false;
        }
        if let Some(machine) = &mut self.machine {
            machine.eject_disk(drive);
        }
        true
    }

    /// Opens or closes the write-protect tab of the disk in drive `drive`.
    /// `false` if the drive is empty.
    pub fn set_write_protected(&mut self, drive: usize, protected: bool) -> bool {
        match self.disk_mut(drive) {
            Some(disk) => {
                disk.set_write_protected(protected);
                true
            }
            None => false,
        }
    }

    /// The name of the image in drive `drive`.
    pub fn disk_name(&self, drive: usize) -> Option<&str> {
        Some(self.slots.get(drive)?.as_ref()?.name.as_str())
    }

    /// Makes a standard disk image of the disk in drive `drive` as it is
    /// now, for the shell to take with [`exported`](Self::exported): the
    /// image that was inserted, with every written track that is a standard
    /// track. Those tracks count as saved from here on; the image is what
    /// the next export starts from. A written track that is no standard track
    /// is in the image as it was when the image was inserted, and is named in
    /// the report.
    ///
    /// `None` if the drive is empty.
    pub fn export_disk(&mut self, drive: usize) -> Option<ExportReport> {
        let mut image = self.slots.get(drive)?.as_ref()?.image.bytes.clone();
        let disk = self.disk_mut(drive)?;
        let report = disk.save_dirty_tracks(&mut image)?;
        for &track in &report.saved {
            disk.mark_saved(track);
        }
        let slot = self.slots.get_mut(drive)?.as_mut()?;
        if !report.saved.is_empty() {
            slot.modified = true;
        }
        for &track in &report.saved {
            let at = track * TRACK_SIZE;
            slot.image.put_sectors(track, &image[at..at + TRACK_SIZE]);
        }
        for &track in &report.non_standard {
            slot.image.put_bit_cells(track);
        }
        // A track that was handed to the shell as bit cells is missing from
        // the image just like one that is written and not saved, unless it
        // has become a standard track since.
        let non_standard = slot.image.bit_cell_tracks.iter().copied().collect();
        self.export.clone_from(&slot.image.bytes);
        Some(ExportReport {
            drive,
            name: slot.name.clone(),
            size: self.export.len(),
            saved: report.saved,
            non_standard,
        })
    }

    /// The image of the last [`export_disk`](Self::export_disk).
    pub fn exported(&self) -> &[u8] {
        &self.export
    }

    /// Forgets the image of the last export, once the shell has taken it.
    pub fn release_export(&mut self) {
        self.export = Vec::new();
    }

    /// Makes the image of an empty, formatted disk with the name `name`
    /// (requirement DISK-6), for the shell to take with
    /// [`formatted`](Self::formatted). `seconds` is the time since the start
    /// of 1 January 1970 as the user's clock shows it, so shifted to local
    /// time: an Amiga knows no time zones. No drive is touched.
    ///
    /// # Errors
    ///
    /// [`VolumeNameError`] if an Amiga disk cannot have this name; there is
    /// no image then.
    pub fn format_disk(&mut self, name: &str, seconds: i64) -> Result<(), VolumeNameError> {
        self.formatted = Vec::new();
        self.formatted = blank_data_disk(name, DiskDate::from_unix_seconds(seconds))?;
        Ok(())
    }

    /// The image of the last [`format_disk`](Self::format_disk).
    pub fn formatted(&self) -> &[u8] {
        &self.formatted
    }

    /// Forgets the image of the last [`format_disk`](Self::format_disk),
    /// once the shell has taken it.
    pub fn release_formatted(&mut self) {
        self.formatted = Vec::new();
    }

    // ----- Status -----

    /// Brings the status block up to date and returns it. See the
    /// [module text](self) for its layout.
    pub fn status(&mut self) -> &[u8; STATUS_LEN] {
        let mut block = [0u8; STATUS_LEN];
        put_u32(&mut block, offset::VERSION, STATUS_VERSION);
        let mut flags = 0;
        if let Some(machine) = &self.machine {
            flags |= FLAG_ON;
            for (flag, on) in [
                (FLAG_POWER_LED, machine.power_led()),
                (FLAG_INTERLACE, machine.interlace()),
                (FLAG_LONG_FRAME, machine.long_frame()),
                (FLAG_FIELD_ENDED, self.field_ended),
                (FLAG_AUDIO_FILTER, machine.audio_filter()),
                (FLAG_CAPS_LOCK, machine.caps_lock_led()),
                (FLAG_FAST_LOADING, machine.fast_loading()),
                (FLAG_LOADING, machine.is_loading()),
            ] {
                if on {
                    flags |= flag;
                }
            }
            put_u64(&mut block, offset::FRAMES, machine.frames());
            put_u64(&mut block, offset::CLOCK, machine.clock());
            put_u32(&mut block, offset::CLOCK_HZ, machine.clock_hz());
            put_u32(&mut block, offset::AUDIO_RATE, machine.audio_rate());
            let dropped = u32::try_from(machine.audio_samples_dropped()).unwrap_or(u32::MAX);
            put_u32(&mut block, offset::AUDIO_DROPPED, dropped);
            // At most four.
            put_u32(&mut block, offset::DRIVES, machine.drives() as u32);
            let (first, end) = machine.picture_rows().unwrap_or((0, 0));
            let rows = u32::from(first) | u32::from(end) << 16;
            put_u32(&mut block, offset::PICTURE_ROWS, rows);
        }
        put_u32(&mut block, offset::FLAGS, flags);
        for drive in 0..DRIVE_SLOTS {
            let mut bits = 0;
            let at = offset::DRIVE_TABLE + drive * offset::DRIVE_ENTRY;
            if let Some(unit) = self.machine.as_ref().and_then(|m| m.drive(drive)) {
                bits |= DRIVE_CONNECTED;
                if unit.motor_on() {
                    bits |= DRIVE_MOTOR;
                }
                block[at + 1] = unit.cylinder();
                block[at + 2] = unit.side();
            }
            if let Some(disk) = self.disk(drive) {
                bits |= DRIVE_HAS_DISK;
                if disk.is_write_protected() {
                    bits |= DRIVE_WRITE_PROTECTED;
                }
                if disk.has_dirty_tracks() {
                    bits |= DRIVE_UNSAVED;
                }
            }
            if self.slots[drive].as_ref().is_some_and(|slot| slot.modified) {
                bits |= DRIVE_MODIFIED;
            }
            block[at] = bits;
        }
        self.status = block;
        &self.status
    }
}

fn clamp_step(delta: i32) -> i8 {
    // Lossless: the value is within -127 to 127.
    delta.clamp(-MOUSE_STEP_LIMIT, MOUSE_STEP_LIMIT) as i8
}

fn put_u32(block: &mut [u8; STATUS_LEN], at: usize, value: u32) {
    block[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u64(block: &mut [u8; STATUS_LEN], at: usize, value: u64) {
    block[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

/// The raw key code of the Amiga key that the host's physical key `code`
/// acts as: the mapping of `ramona_core::keyboard::KEY_TABLE`, passed
/// through.
pub fn raw_code(code: &str) -> Option<u8> {
    raw_key_from_code(code).map(|key| key.code())
}

// ---------------------------------------------------------------------------
// JSON documents
// ---------------------------------------------------------------------------

/// The answer to a start: the facts of the machine, or the error.
///
/// ```json
/// {"ok":true,"preset":"a500","frame_width":736,"frame_height":284,
///  "audio_rate":48000,"drives":1,"clock_hz":7093790,"video":"pal",
///  "chip_memory":524288,"slow_memory":524288,"error":null,"message":null}
/// {"ok":false,"preset":"a500","error":"rom-size","message":"…"}
/// ```
///
/// `error` is `unknown-preset`, `not-available`, `rom-size` or `config`.
/// `not-available` is for a machine of the ROM table that this version of
/// the core cannot build; at present there is none.
pub fn start_json(preset: &str, result: &Result<MachineFacts, StartError>) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match result {
        Ok(facts) => {
            writer.key("ok").boolean(true);
            facts.write_members(&mut writer);
            writer.key("error").null().key("message").null();
        }
        Err(error) => {
            writer
                .key("ok")
                .boolean(false)
                .key("preset")
                .string(preset)
                .key("error")
                .string(error.name())
                .key("message")
                .string(&error.message());
        }
    }
    writer.end_object();
    writer.finish()
}

/// What became of a file that was offered as a disk.
///
/// ```json
/// {"drive":0,"inserted":"Game.adf","packing":"zip","images":["Game.adf","Extra.adf"],
///  "skipped":[{"name":"readme.txt","reason":"Not a disk image."}],
///  "replaced":false,"error":null}
/// ```
///
/// `inserted` and `packing` are `null` if nothing went into the drive, and
/// `error` then is `no-image` or `no-drive`. `packing` is `plain`, `gzip` or
/// `zip`. `images` names every disk image in the file; the first is the one
/// that was inserted.
pub fn insert_json(outcome: &InsertOutcome) -> String {
    let mut writer = JsonWriter::new();
    writer
        .begin_object()
        .key("drive")
        .number(size(outcome.drive))
        .key("inserted")
        .optional_string(outcome.inserted.as_deref())
        .key("packing")
        .optional_string(outcome.packing)
        .key("images")
        .begin_array();
    for name in &outcome.images {
        writer.string(name);
    }
    writer.end_array().key("skipped").begin_array();
    for item in &outcome.skipped {
        writer
            .begin_object()
            .key("name")
            .string(&item.name)
            .key("reason")
            .string(&item.reason)
            .end_object();
    }
    writer
        .end_array()
        .key("replaced")
        .boolean(outcome.replaced)
        .key("error")
        .optional_string(outcome.error.map(InsertError::name))
        .end_object();
    writer.finish()
}

/// The disk that an image and its stored changes make: the image with the
/// stored sectors in place, the disk, and whether there were any changes. `None` if the image does not
/// have the size of a standard image, if the block is malformed, or if the
/// tracks do not make a disk.
///
/// The disk is made from the image as it was imported, and each stored
/// track is then put in its place. So the disk knows its image
/// (`Disk::image_id`) and which tracks differ from it
/// (`Disk::changed_tracks`): a saved state holds those tracks and names the
/// image, where a disk made of 160 loose tracks would be in the state as a
/// whole.
fn changed_disk(image: &[u8], stored: &[u8]) -> Option<(SlotImage, Disk, bool)> {
    let stored = changes::decode(stored)?;
    let mut disk = Disk::from_adf_bytes(image)?;
    let mut image = SlotImage::new(image.to_vec());
    // Later records win, as they would if they had been written in turn.
    for change in &stored {
        match change {
            TrackChange::Sectors { track, data } => {
                let sectors: &[u8; TRACK_SIZE] = data.as_slice().try_into().ok()?;
                image.put_sectors(*track, data)?;
                let number = u8::try_from(*track).ok()?;
                disk = disk
                    .with_track(*track, encode_track(sectors, number))
                    .ok()?;
            }
            TrackChange::BitCells { track, bits, bytes } => {
                disk = disk
                    .with_track(*track, MfmTrack::new(bytes.clone(), *bits)?)
                    .ok()?;
                image.put_bit_cells(*track);
            }
        }
    }
    Some((image, disk, !stored.is_empty()))
}

/// What a file holds, for the game library.
///
/// ```json
/// {"images":[{"name":"Game (Disk 1).adf","packing":"zip","size":901120,
///             "volume":"Game1","dos":true,"bootable":true}],
///  "skipped":[{"name":"Game.dms","kind":"unsupported","format":"dms",
///              "reason":"Unsupported format: DMS files are not supported yet."}]}
/// ```
///
/// `packing` is `plain`, `gzip` or `zip`. `volume` is the volume name of an
/// AmigaDOS disk, or `null`: many game disks have none. `dos` says whether
/// the disk starts with the characters `DOS`, and `bootable` whether its
/// boot block also has a correct checksum.
///
/// For an RP9 package there is a third member, with what its manifest says in
/// its own words; each is `null` if it says nothing:
///
/// ```json
/// "package":{"title":"Game","system":"a-500","rom":"130","video":null}
/// ```
///
/// `kind` puts the reason into one of seven groups: `empty`,
/// `not-a-disk-image`, `wrong-size`, `unsupported`, `damaged`, `too-large`
/// or `missing`. `format` is `null` unless the kind is `unsupported`; then it
/// is `dms`, `ipf`, `hard-disk`, `no-floppy`, `high-density`, `zip64`, `split-zip`, `encrypted`,
/// `compression-method` or `nested-archive`. `reason` is the sentence of
/// `ramona_disk`.
pub fn inspect_json(report: &ramona_disk::ImportReport) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object().key("images").begin_array();
    for image in &report.images {
        let info = ramona_disk::disk_info(&image.data);
        writer
            .begin_object()
            .key("name")
            .string(&image.name)
            .key("packing")
            .string(match image.packing {
                Packing::Plain => "plain",
                Packing::Gzip => "gzip",
                Packing::Zip => "zip",
            })
            .key("size")
            .number(size(image.data.len()))
            .key("volume")
            .optional_string(info.as_ref().and_then(|info| info.volume_name.as_deref()))
            .key("dos")
            .boolean(info.as_ref().is_some_and(|info| {
                matches!(info.boot.kind, ramona_disk::BootBlockKind::Dos { .. })
            }))
            .key("bootable")
            .boolean(info.as_ref().is_some_and(|info| info.boot.is_bootable()))
            .end_object();
    }
    writer.end_array().key("skipped").begin_array();
    for item in &report.skipped {
        let (kind, format) = match item.reason {
            SkipReason::Empty => ("empty", None),
            SkipReason::NotADiskImage => ("not-a-disk-image", None),
            SkipReason::WrongSize(_) => ("wrong-size", None),
            SkipReason::Unsupported(format) => (
                "unsupported",
                Some(match format {
                    UnsupportedFormat::Dms => "dms",
                    UnsupportedFormat::HardDisk => "hard-disk",
                    UnsupportedFormat::NoFloppy => "no-floppy",
                    UnsupportedFormat::Ipf => "ipf",
                    UnsupportedFormat::HighDensity => "high-density",
                    UnsupportedFormat::Zip64 => "zip64",
                    UnsupportedFormat::SplitZip => "split-zip",
                    UnsupportedFormat::Encrypted => "encrypted",
                    UnsupportedFormat::CompressionMethod(_) => "compression-method",
                    UnsupportedFormat::NestedArchive => "nested-archive",
                }),
            ),
            SkipReason::Damaged(_) => ("damaged", None),
            SkipReason::TooLarge(_) => ("too-large", None),
            SkipReason::Missing => ("missing", None),
        };
        writer
            .begin_object()
            .key("name")
            .string(&item.name)
            .key("kind")
            .string(kind)
            .key("format")
            .optional_string(format)
            .key("reason")
            .string(&item.reason.to_string())
            .end_object();
    }
    writer.end_array();
    if let Some(package) = &report.package {
        writer.key("package").begin_object();
        for (key, value) in [
            ("title", &package.title),
            ("system", &package.system),
            ("rom", &package.rom),
            ("video", &package.video),
        ] {
            writer.key(key).optional_string(value.as_deref());
        }
        writer.end_object();
    }
    writer.end_object();
    writer.finish()
}

/// What an export made, or `{"ok":false}` if the drive is empty.
///
/// ```json
/// {"ok":true,"drive":0,"name":"Game.adf","size":901120,"saved":[0,1],"non_standard":[80]}
/// ```
///
/// `saved` and `non_standard` hold track numbers, 0 to 159 (`2 * cylinder +
/// side`).
pub fn export_json(report: Option<&ExportReport>) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match report {
        None => {
            writer.key("ok").boolean(false);
        }
        Some(report) => {
            writer
                .key("ok")
                .boolean(true)
                .key("drive")
                .number(size(report.drive))
                .key("name")
                .string(&report.name)
                .key("size")
                .number(size(report.size));
            for (key, tracks) in [
                ("saved", &report.saved),
                ("non_standard", &report.non_standard),
            ] {
                writer.key(key).begin_array();
                for &track in tracks {
                    writer.number(size(track));
                }
                writer.end_array();
            }
        }
    }
    writer.end_object();
    writer.finish()
}

/// The answer to [`Session::format_disk`].
///
/// ```json
/// {"ok":true,"size":901120,"error":null,"message":null}
/// {"ok":false,"size":0,"error":"character",
///  "message":"the name of a disk cannot contain ':'"}
/// ```
///
/// `error` is `empty`, `too-long` or `character`; `message` is the core's
/// own sentence about it, without a capital letter or a full stop.
pub fn format_json(result: &Result<(), VolumeNameError>, length: usize) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object().key("ok").boolean(result.is_ok());
    match result {
        Ok(()) => {
            writer.key("size").number(size(length));
            writer.key("error").null().key("message").null();
        }
        Err(error) => {
            let name = match error {
                VolumeNameError::Empty => "empty",
                VolumeNameError::TooLong { .. } => "too-long",
                VolumeNameError::Character(_) => "character",
            };
            writer.key("size").number(0).key("error").string(name);
            writer.key("message").string(&error.to_string());
        }
    }
    writer.end_object();
    writer.finish()
}

/// The keys of the Amiga keyboard and the keys of the host that act as
/// them: `ramona_core::keyboard::KEY_TABLE` as a document, so that the shell
/// has no table of its own.
///
/// ```json
/// {"keys":[{"raw":32,"legend":"A","codes":["KeyA"]}]}
/// ```
///
/// `raw` is the raw key code, `codes` the `code` values of a browser's
/// keyboard events.
pub fn key_map_json() -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object().key("keys").begin_array();
    for info in &KEY_TABLE {
        writer
            .begin_object()
            .key("raw")
            .number(u64::from(info.key.code()))
            .key("legend")
            .string(info.legend)
            .key("codes")
            .begin_array();
        for code in info.host_codes {
            writer.string(code);
        }
        writer.end_array().end_object();
    }
    writer.end_array().end_object();
    writer.finish()
}

fn size(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use ramona_disk::ADF_SIZE;

    use super::*;
    use ramona_core::machine::PROCESSOR_START_CLOCKS;

    /// A ROM image of 256 KB made for these tests: the reset vectors, a
    /// program that sets the background colour, and nothing else. No real
    /// ROM is part of this repository.
    ///
    /// ```text
    /// 000000  00C1 0000            initial stack pointer: in slow memory
    /// 000004  00F8 0008            initial program counter
    /// 000008  33FC 0F80 00DF F180  MOVE.W #$0F80,$DFF180   COLOR00
    /// 000010  60FE                 BRA.S   *
    /// ```
    fn test_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x4_0000];
        let words: [u16; 9] = [
            0x00C1, 0x0000, 0x00F8, 0x0008, 0x33FC, 0x0F80, 0x00DF, 0xF180, 0x60FE,
        ];
        for (index, word) in words.iter().enumerate() {
            rom[2 * index..2 * index + 2].copy_from_slice(&word.to_be_bytes());
        }
        rom
    }

    /// A made-up disk image: bytes from a fixed formula.
    fn made_up_disk(seed: u32) -> Vec<u8> {
        let mut state = seed;
        (0..ADF_SIZE)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    fn started() -> Session {
        let mut session = Session::new();
        session
            .start("a500", test_rom(), 48_000, 1)
            .expect("the test ROM starts");
        session
    }

    fn u32_at(block: &[u8; STATUS_LEN], at: usize) -> u32 {
        u32::from_le_bytes(block[at..at + 4].try_into().unwrap())
    }

    fn u64_at(block: &[u8; STATUS_LEN], at: usize) -> u64 {
        u64::from_le_bytes(block[at..at + 8].try_into().unwrap())
    }

    fn drive_flags(session: &mut Session, drive: usize) -> u8 {
        session.status()[offset::DRIVE_TABLE + drive * offset::DRIVE_ENTRY]
    }

    #[test]
    fn every_preset_starts_and_an_unknown_one_does_not() {
        for preset in ["a500", "a500plus", "a1200"] {
            assert!(preset_is_known(preset) && preset_config(preset).is_some());
            let mut session = Session::new();
            let facts = session
                .start(preset, test_rom(), 48_000, 1)
                .expect("the preset starts");
            assert_eq!(facts.preset, preset);
            assert_eq!(session.run_frame(), Some(true), "{preset}");
        }
        let mut session = Session::new();
        assert_eq!(
            session.start("a4000", test_rom(), 48_000, 1),
            Err(StartError::UnknownPreset)
        );
        assert!(!preset_is_known("a4000"));
    }

    #[test]
    fn a_start_reports_the_facts_of_the_machine() {
        let mut session = Session::new();
        let result = session.start("a500", test_rom(), 44_100, 2);
        let facts = result.clone().expect("the test ROM starts");
        assert_eq!(facts.frame_width, 736);
        assert_eq!(facts.frame_height, 284);
        assert_eq!(facts.audio_rate, 44_100);
        assert_eq!(facts.drives, 2);
        assert_eq!(facts.clock_hz, 7_093_790);
        assert_eq!(
            start_json("a500", &result),
            concat!(
                r#"{"ok":true,"preset":"a500","frame_width":736,"frame_height":284,"#,
                r#""audio_rate":44100,"drives":2,"clock_hz":7093790,"video":"pal","#,
                r#""chip_memory":524288,"slow_memory":524288,"error":null,"message":null}"#
            )
        );
        assert!(session.is_on());
    }

    #[test]
    fn the_a500_plus_is_an_enhanced_chip_set_machine_with_one_megabyte() {
        let mut session = Session::new();
        // A Kickstart 2.04 has 512 KB; the preset takes a ROM of either size.
        let mut rom = test_rom();
        rom.resize(0x8_0000, 0);
        let facts = session.start("a500plus", rom, 48_000, 1).expect("starts");
        assert_eq!(facts.chip_memory, 0x10_0000);
        assert_eq!(facts.slow_memory, 0);
        assert_eq!(facts.video, VideoStandard::Pal);
        let model = session.machine().expect("on").config().model;
        assert_eq!(model, MachineConfig::a500_plus().model);
    }

    #[test]
    fn the_a1200_has_two_megabytes_and_twice_the_clock() {
        let mut session = Session::new();
        let mut rom = test_rom();
        rom.resize(0x8_0000, 0);
        let facts = session.start("a1200", rom, 48_000, 1).expect("starts");
        assert_eq!(facts.chip_memory, 0x20_0000);
        assert_eq!(facts.slow_memory, 0);
        assert_eq!(facts.clock_hz, 2 * 7_093_790);
        assert_eq!((facts.frame_width, facts.frame_height), (736, 284));
        let model = session.machine().expect("on").config().model;
        assert_eq!(model, MachineConfig::a1200().model);
    }

    #[test]
    fn a_wrong_rom_or_configuration_is_an_error_and_not_a_panic() {
        let mut session = Session::new();
        let result = session.start("a500", vec![0; 1000], 48_000, 1);
        assert_eq!(result, Err(StartError::RomSize(1000)));
        assert!(start_json("a500", &result).contains(r#""error":"rom-size""#));
        for (rate, drives) in [(1_000, 1), (48_000, 0), (48_000, 5), (500_000, 1)] {
            let result = session.start("a500", test_rom(), rate, drives);
            assert!(
                matches!(result, Err(StartError::Config(_))),
                "{rate} Hz, {drives} drives: {result:?}"
            );
            assert_eq!(result.unwrap_err().name(), "config");
        }
        assert!(!session.is_on());
        assert!(session.frame().is_empty());
        assert!(session.audio().is_empty());
        assert_eq!(session.run_frame(), None);
    }

    #[test]
    fn every_option_of_a_preset_builds_a_machine_and_nothing_else_does() {
        assert_eq!(preset_options("a4000"), None);
        check_options("a500", &[0x4_0000, 0x8_0000], 0x8_0000, 0x8_0000);
        let sizes = [0x4_0000, 0x8_0000, 0x10_0000];
        check_options("a500plus", &sizes, 0x10_0000, 0);
        let sizes = [0x4_0000, 0x8_0000, 0x10_0000, 0x20_0000];
        check_options("a1200", &sizes, 0x20_0000, 0);
    }

    /// Builds every machine the options of `preset` offer, and some that
    /// they do not. `chip` are the sizes of chip memory it can have;
    /// `default_chip` and `default_slow` are the preset's own memory.
    fn check_options(preset: &str, chip: &[usize], default_chip: usize, default_slow: usize) {
        let options = preset_options(preset).expect("the preset starts");
        assert_eq!(options.chip_memory, chip);
        assert_eq!(options.default_chip_memory, default_chip);
        assert_eq!(options.default_slow_memory, default_slow);
        assert_eq!(options.slow_memory.first(), Some(&0));
        let most_slow = if preset == "a1200" { 0 } else { 0x18_0000 };
        assert_eq!(options.slow_memory.last(), Some(&most_slow));
        assert!(options.slow_memory.contains(&options.default_slow_memory));
        assert_eq!(options.max_drives, 4);

        let mut session = Session::new();
        let mut start = |chip: usize, slow: usize, video, drives| {
            let choice = MachineChoice {
                chip_memory: Some(chip),
                slow_memory: Some(slow),
                video: Some(video),
            };
            session.start_with(preset, test_rom(), 48_000, drives, choice)
        };
        for &chip in &options.chip_memory {
            for &slow in &options.slow_memory {
                for &video in &options.video {
                    for drives in 1..=options.max_drives {
                        let facts = start(chip, slow, video, drives).expect("an offered machine");
                        assert_eq!(
                            (
                                facts.chip_memory,
                                facts.slow_memory,
                                facts.video,
                                facts.drives
                            ),
                            (chip, slow, video, drives)
                        );
                    }
                }
            }
        }
        for (chip, slow, drives) in [
            (0, 0, 1),
            (0x2_0000, 0, 1),
            (0x6_0000, 0, 1),
            (2 * chip.last().expect("a size"), 0, 1),
            (0x8_0000, 0x1_0000, 1),
            (0x8_0000, 0x1C_0000, 1),
            (0x8_0000, 0, 5),
        ] {
            let result = start(chip, slow, VideoStandard::Pal, drives);
            assert!(
                matches!(result, Err(StartError::Config(_))),
                "{chip:#x} {slow:#x} {drives}: {result:?}"
            );
        }
        // What is not chosen is the preset's.
        let facts = session.start(preset, test_rom(), 48_000, 1).unwrap();
        assert_eq!(
            (facts.chip_memory, facts.slow_memory, facts.video),
            (default_chip, default_slow, VideoStandard::Pal)
        );
    }

    /// A program that shows the lines of the second fire buttons in the
    /// background colour.
    ///
    /// The second button is on pin 9 of a port. It is read at POTGOR
    /// ($DFF016): bit 14 for port 1 and bit 10 for port 0, low while pressed,
    /// after POTGO ($DFF034) has made the lines outputs and set them high
    /// (Amiga Hardware Reference Manual, chapter 8 and appendix A).
    ///
    /// ```text
    /// 000008  41F9 00DF F000  LEA    $DFF000,A0
    /// 00000E  317C FF00 0034  MOVE.W #$FF00,$34(A0)   POTGO: outputs, high
    /// 000014  3028 0016       MOVE.W $16(A0),D0       POTGOR
    /// 000018  E048            LSR.W  #8,D0
    /// 00001A  3140 0180       MOVE.W D0,$180(A0)      COLOR00
    /// 00001E  60F4            BRA.S  $000014
    /// ```
    fn second_fire_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x4_0000];
        let words: [u16; 16] = [
            0x00C1, 0x0000, 0x00F8, 0x0008, 0x41F9, 0x00DF, 0xF000, 0x317C, 0xFF00, 0x0034, 0x3028,
            0x0016, 0xE048, 0x3140, 0x0180, 0x60F4,
        ];
        for (index, word) in words.iter().enumerate() {
            rom[2 * index..2 * index + 2].copy_from_slice(&word.to_be_bytes());
        }
        rom
    }

    #[test]
    fn the_second_fire_button_is_a_line_of_its_own_in_each_port() {
        let mut session = Session::new();
        session
            .start("a500", second_fire_rom(), 48_000, 1)
            .expect("the test ROM starts");
        // Bits 14 and 10 arrive as bits 6 and 2 of the colour: green and blue.
        let mut lines = |port: usize, bits: u32| {
            assert!(session.set_joystick(port, bits));
            for _ in 0..3 {
                session.run_frame();
            }
            let at = (140 * FRAME_WIDTH + 300) * BYTES_PER_PIXEL;
            let frame = session.frame();
            let (green, blue) = (frame[at + 1] / 17, frame[at + 2] / 17);
            (blue & 4 == 0, green & 4 == 0)
        };
        assert_eq!(lines(1, 0), (false, false));
        assert_eq!(lines(1, joystick::FIRE2), (false, true));
        assert_eq!(lines(0, joystick::FIRE2 | joystick::UP), (true, true));
        assert_eq!(lines(1, joystick::FIRE), (true, false));
        assert_eq!(lines(0, 0), (false, false));
    }

    #[test]
    fn fast_loading_is_off_until_it_is_switched_on_and_needs_a_machine() {
        let mut session = Session::new();
        assert!(!session.set_fast_loading(true));
        assert!(!session.may_run_unthrottled());
        let mut session = started();
        let flags = |session: &mut Session| u32_at(session.status(), offset::FLAGS);
        assert_eq!(flags(&mut session) & (FLAG_FAST_LOADING | FLAG_LOADING), 0);
        assert!(session.set_fast_loading(true));
        assert_eq!(
            flags(&mut session) & (FLAG_FAST_LOADING | FLAG_LOADING),
            FLAG_FAST_LOADING
        );
        // On, but nothing is being loaded.
        session.run_frame();
        assert!(!session.may_run_unthrottled());
        // It stays over a reset and a power cycle, and not over a new start.
        session.reset();
        session.power_cycle();
        assert_ne!(flags(&mut session) & FLAG_FAST_LOADING, 0);
        session.start("a500", test_rom(), 48_000, 1).unwrap();
        assert_eq!(flags(&mut session) & FLAG_FAST_LOADING, 0);
    }

    #[test]
    fn a_formatted_disk_has_its_name_and_is_handed_over_once() {
        let mut session = Session::new();
        let result = session.format_disk("Saves", 0);
        assert_eq!(
            format_json(&result, session.formatted().len()),
            r#"{"ok":true,"size":901120,"error":null,"message":null}"#
        );
        let image = session.formatted().to_vec();
        let report = session.inspect_file("disk.adf", &image);
        assert!(report.contains(r#""volume":"Saves""#), "{report}");
        session.release_formatted();
        assert!(session.formatted().is_empty());
        for (name, error) in [
            ("", "empty"),
            ("1234567890123456789012345678901", "too-long"),
            ("A:B", "character"),
        ] {
            let result = session.format_disk(name, 0);
            let text = format_json(&result, 0);
            assert!(text.contains(&format!(r#""error":"{error}""#)), "{text}");
            assert!(session.formatted().is_empty());
        }
    }

    #[test]
    fn a_choice_is_read_from_numbers() {
        let default = MachineChoice::from_numbers(PRESET_DEFAULT, PRESET_DEFAULT, PRESET_DEFAULT);
        assert_eq!(default, Ok(MachineChoice::default()));
        assert_eq!(
            MachineChoice::from_numbers(0x4_0000, 0, 1),
            Ok(MachineChoice {
                chip_memory: Some(0x4_0000),
                slow_memory: Some(0),
                video: Some(VideoStandard::Ntsc),
            })
        );
        assert_eq!(
            MachineChoice::from_numbers(0, 0, 0).map(|choice| choice.video),
            Ok(Some(VideoStandard::Pal))
        );
        let error = MachineChoice::from_numbers(0, 0, 2).unwrap_err();
        assert_eq!(error.name(), "config");
        assert!(error.message().contains("television standard"));
    }

    /// A ROM that shows one bit-plane, every bit of it set, in the normal
    /// display window of `lines` lines: green inside, blue around it.
    /// Registers and values: Amiga Hardware Reference Manual, chapters 2
    /// and 3 and Appendix B. DIWSTRT `$2C81` and DIWSTOP `$xxC1` are the
    /// normal window; `$38` and `$D0` the fetch for it.
    fn window_rom(first: u16, lines: u16) -> Vec<u8> {
        let start = (first << 8) | 0x81;
        let stop = ((first + lines) << 8) | 0xC1;
        let mut words: Vec<u16> = vec![
            0x00C1, 0x0000, 0x00F8, 0x0008, // stack pointer, program counter
            0x41F9, 0x00DF, 0xF000, // LEA $DFF000,A0
            0x13FC, 0x0003, 0x00BF, 0xE201, // MOVE.B #3,$BFE201
            0x13FC, 0x0000, 0x00BF, 0xE001, // MOVE.B #0,$BFE001: ROM overlay off
            0x43F9, 0x0002, 0x0000, // LEA $20000,A1
            0x303C, 0x13FF, // MOVE.W #5119,D0
            0x32FC, 0xFFFF, // MOVE.W #$FFFF,(A1)+
            0x51C8, 0xFFFA, // DBRA D0,back to the MOVE
        ];
        // The Copper list at $1000: the bit-plane pointer anew in every field.
        for (at, value) in [
            (0x1000u16, 0x00E0_0002u32),
            (0x1004, 0x00E2_0000),
            (0x1008, 0xFFFF_FFFE),
        ] {
            // MOVE.L #value,at
            words.extend([0x23FC, (value >> 16) as u16, value as u16, 0x0000, at]);
        }
        // MOVE.L #$1000,COP1LC(A0)
        words.extend([0x217C, 0x0000, 0x1000, 0x0080]);
        for (register, value) in [
            (0x08E, start),
            (0x090, stop),
            (0x092, 0x0038),
            (0x094, 0x00D0),
            (0x100, 0x1200),
            (0x102, 0x0000),
            (0x104, 0x0000),
            (0x108, 0x0000),
            (0x180, 0x000F),
            (0x182, 0x00F0),
            (0x088, 0x0000),
            (0x096, 0x8380),
        ] {
            // MOVE.W #value,register(A0)
            words.extend([0x317C, value, register]);
        }
        words.push(0x60FE); // BRA.S *
        let mut rom = vec![0u8; 0x4_0000];
        for (index, word) in words.iter().enumerate() {
            rom[2 * index..2 * index + 2].copy_from_slice(&word.to_be_bytes());
        }
        rom
    }

    /// The picture of both television standards, row by row: where the
    /// normal display window lies in the frame buffer, which the shell crops
    /// the picture to (`web/src/app/picture-area.ts`), and that its edges are
    /// straight, although the lines of NTSC are 227 and 228 colour clocks
    /// long by turns.
    #[test]
    fn the_normal_window_is_where_the_shell_crops_the_picture() {
        const BLACK: [u8; 4] = [0, 0, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        // The standard, the lines of its window, the first row of the
        // window, the rows a field of the standard fills (short, long).
        for (video, lines, top, filled) in [
            (VideoStandard::Pal, 256u16, 15usize, [283usize, 284]),
            (VideoStandard::Ntsc, 200, 23, [241, 242]),
        ] {
            let mut session = Session::new();
            let choice = MachineChoice {
                video: Some(video),
                ..MachineChoice::default()
            };
            session
                .start_with("a500", window_rom(0x2C, lines), 48_000, 1, choice)
                .expect("the test ROM starts");
            for _ in 0..12 {
                assert_eq!(session.run_frame(), Some(true));
            }
            for field in 0..4 {
                assert_eq!(session.run_frame(), Some(true));
                let long = session.machine().expect("on").long_frame();
                let filled = filled[usize::from(long)];
                assert_eq!(picture_rows(&mut session), (top, top + usize::from(lines)));
                let frame = session.frame();
                for row in 0..FRAME_HEIGHT {
                    for column in 0..FRAME_WIDTH {
                        let at = (row * FRAME_WIDTH + column) * BYTES_PER_PIXEL;
                        let inside = (top..top + usize::from(lines)).contains(&row)
                            && (48..688).contains(&column);
                        let expected = if row >= filled {
                            BLACK
                        } else if inside {
                            GREEN
                        } else {
                            BLUE
                        };
                        assert_eq!(
                            frame[at..at + 4],
                            expected,
                            "{video:?}, field {field}, row {row}, column {column}"
                        );
                    }
                }
            }
        }
    }

    /// The rows with bit-planes, as the status block gives them.
    fn picture_rows(session: &mut Session) -> (usize, usize) {
        let rows = u32_at(session.status(), offset::PICTURE_ROWS);
        ((rows & 0xFFFF) as usize, (rows >> 16) as usize)
    }

    #[test]
    fn the_status_block_says_where_a_program_puts_its_picture() {
        // The first line and the lines of the window, and the rows.
        for (first, lines, rows) in [
            (0x24u16, 240u16, (7, 247)),
            (0x2C, 200, (15, 215)),
            (0x38, 250, (27, 277)),
            // From above the frame buffer to its last row but one, which is
            // the last line of a short field.
            (0x1A, 300, (0, 283)),
        ] {
            let mut session = Session::new();
            session
                .start("a500", window_rom(first, lines), 48_000, 1)
                .expect("the test ROM starts");
            for _ in 0..14 {
                assert_eq!(session.run_frame(), Some(true));
            }
            assert_eq!(picture_rows(&mut session), rows, "{first:#X}, {lines}");
        }
        // A picture without bit-planes.
        let mut session = started();
        for _ in 0..3 {
            session.run_frame();
        }
        assert_eq!(picture_rows(&mut session), (0, 0));
    }

    #[test]
    fn an_ntsc_machine_makes_sixty_fields_a_second() {
        for (video, rate) in [(VideoStandard::Pal, 50.0), (VideoStandard::Ntsc, 60.0)] {
            let mut session = Session::new();
            let choice = MachineChoice {
                video: Some(video),
                ..MachineChoice::default()
            };
            let facts = session
                .start_with("a500", test_rom(), 48_000, 1, choice)
                .expect("the test ROM starts");
            session.run_frame();
            let before = session.machine().expect("on").clock();
            for _ in 0..50 {
                session.run_frame();
            }
            let periods = session.machine().expect("on").clock() - before;
            let measured = 50.0 * f64::from(facts.clock_hz) / periods as f64;
            assert!(
                (measured - rate).abs() < 0.3,
                "{video:?}: {measured} fields a second"
            );
        }
    }

    #[test]
    fn the_status_block_has_the_documented_layout() {
        assert_eq!(
            STATUS_LEN,
            offset::DRIVE_TABLE + DRIVE_SLOTS * offset::DRIVE_ENTRY + 4
        );
        assert_eq!(
            offset::PICTURE_ROWS,
            offset::DRIVE_TABLE + DRIVE_SLOTS * offset::DRIVE_ENTRY
        );
        let mut session = Session::new();
        let block = *session.status();
        assert_eq!(u32_at(&block, offset::VERSION), STATUS_VERSION);
        // Off: nothing but the version.
        assert!(block[4..].iter().all(|&byte| byte == 0), "{block:?}");

        session.start("a500", test_rom(), 48_000, 2).unwrap();
        let block = *session.status();
        assert_eq!(u32_at(&block, offset::FLAGS) & FLAG_ON, FLAG_ON);
        assert_eq!(u32_at(&block, offset::FLAGS) & FLAG_FIELD_ENDED, 0);
        assert_eq!(u64_at(&block, offset::FRAMES), 0);
        // The reset sequence of the processor has run, and nothing else.
        let started = u64::from(PROCESSOR_START_CLOCKS);
        assert!((started..started + 100).contains(&u64_at(&block, offset::CLOCK)));
        assert_eq!(u32_at(&block, offset::CLOCK_HZ), 7_093_790);
        assert_eq!(u32_at(&block, offset::AUDIO_RATE), 48_000);
        assert_eq!(u32_at(&block, offset::AUDIO_DROPPED), 0);
        assert_eq!(u32_at(&block, offset::DRIVES), 2);
        assert_eq!(block[offset::DRIVE_TABLE], DRIVE_CONNECTED);
        assert_eq!(block[offset::DRIVE_TABLE + 4], DRIVE_CONNECTED);
        assert_eq!(block[offset::DRIVE_TABLE + 8], 0);
        assert_eq!(block[offset::DRIVE_TABLE + 12], 0);

        for _ in 0..3 {
            assert_eq!(session.run_frame(), Some(true));
        }
        let block = *session.status();
        assert_eq!(u64_at(&block, offset::FRAMES), 3);
        assert_eq!(
            u32_at(&block, offset::FLAGS) & FLAG_FIELD_ENDED,
            FLAG_FIELD_ENDED
        );
        assert_eq!(
            u32_at(&block, offset::FLAGS) & (FLAG_INTERLACE | FLAG_LONG_FRAME),
            0
        );
        // Three PAL fields of 312 lines of 227 colour clocks of two periods,
        // and the rest of the instruction that was running at the end.
        let clock = u64_at(&block, offset::CLOCK);
        assert!((3 * 141_648..3 * 141_648 + 500).contains(&clock), "{clock}");
    }

    #[test]
    fn the_frame_shows_what_the_rom_draws() {
        let mut session = started();
        assert_eq!(session.frame().len(), Session::frame_len());
        assert_eq!(Session::frame_len(), 736 * 284 * 4);
        for _ in 0..2 {
            session.run_frame();
        }
        // COLOR00 is $F80: each component is widened by multiplying with 17.
        let frame = session.frame();
        let middle = (140 * FRAME_WIDTH + 300) * BYTES_PER_PIXEL;
        assert_eq!(frame[middle..middle + 4], [0xFF, 0x88, 0x00, 0xFF]);
    }

    #[test]
    fn audio_is_made_and_drained() {
        let mut session = started();
        session.run_frame();
        // One PAL field at 48,000 Hz: 958 or 959 stereo samples.
        let samples = session.audio().len();
        assert!((2 * 950..=2 * 965).contains(&samples), "{samples}");
        session.clear_audio();
        assert!(session.audio().is_empty());
        session.run_frame();
        assert!(!session.audio().is_empty());
    }

    #[test]
    fn reset_and_power_cycle_need_a_machine() {
        let mut session = Session::new();
        assert!(!session.reset());
        assert!(!session.power_cycle());
        let mut session = started();
        for _ in 0..5 {
            session.run_frame();
        }
        assert!(session.reset());
        assert_eq!(u64_at(&session.status().clone(), offset::FRAMES), 5);
        assert!(session.power_cycle());
        let block = *session.status();
        assert_eq!(u64_at(&block, offset::FRAMES), 0);
        assert!(u64_at(&block, offset::CLOCK) < u64::from(PROCESSOR_START_CLOCKS) + 100);
        assert_eq!(session.run_frame(), Some(true));
    }

    #[test]
    fn key_codes_pass_through_the_core_s_table() {
        // The mapping is the core's; this only checks that it is passed on.
        assert_eq!(raw_code("KeyA"), Some(0x20));
        assert_eq!(raw_code("Escape"), Some(0x45));
        assert_eq!(raw_code("F1"), Some(0x50));
        assert_eq!(raw_code("ArrowUp"), Some(0x4C));
        assert_eq!(raw_code("F12"), None);
        assert_eq!(raw_code(""), None);
        for info in &KEY_TABLE {
            for code in info.host_codes {
                assert_eq!(raw_code(code), Some(info.key.code()), "{code}");
            }
        }

        let mut session = Session::new();
        assert_eq!(
            session.key_by_code("KeyA", true),
            None,
            "the machine is off"
        );
        assert!(!session.key(0x20, true));
        let mut session = started();
        assert_eq!(session.key_by_code("KeyA", true), Some(0x20));
        assert_eq!(session.key_by_code("KeyA", false), Some(0x20));
        assert_eq!(session.key_by_code("F12", true), None);
        assert!(session.key(0x45, true));
        assert!(session.key(0x45, false));
        // No key has these codes.
        assert!(!session.key(0x68, true));
        assert!(!session.key(0x1_0020, true));
    }

    #[test]
    fn the_key_map_lists_every_key_once() {
        let text = key_map_json();
        assert!(text.starts_with(r#"{"keys":[{"raw":0,"legend":"` ~","codes":["Backquote"]}"#));
        assert!(
            text.contains(r#"{"raw":32,"legend":"A","codes":["KeyA"]}"#),
            "{text}"
        );
        assert!(text.contains(r#""codes":["ControlLeft","ControlRight"]"#));
        assert_eq!(text.matches(r#""raw":"#).count(), KEY_TABLE.len());
    }

    #[test]
    fn controllers_need_a_machine_and_a_port() {
        let mut session = Session::new();
        assert!(!session.set_joystick(1, joystick::UP));
        assert_eq!(session.move_mouse(0, 1, 1), None);
        assert!(!session.set_mouse_buttons(0, mouse::LEFT));

        let mut session = started();
        assert!(session.set_joystick(1, joystick::UP | joystick::FIRE));
        assert!(session.set_joystick(0, 0));
        assert!(!session.set_joystick(2, joystick::UP));
        assert!(session.set_mouse_buttons(0, mouse::LEFT | mouse::RIGHT | mouse::MIDDLE));
        assert!(!session.set_mouse_buttons(7, 0));
        assert_eq!(session.move_mouse(0, 5, -3), Some((5, -3)));
        // More than the counters can tell is cut.
        assert_eq!(session.move_mouse(0, 1_000, -1_000), Some((127, -127)));
        assert_eq!(session.move_mouse(0, i32::MIN, i32::MAX), Some((-127, 127)));
        assert_eq!(session.move_mouse(2, 1, 1), None);
    }

    #[test]
    fn a_disk_goes_in_while_the_machine_is_off_and_stays_through_power() {
        let mut session = Session::new();
        let image = made_up_disk(1);
        let outcome = session.insert_disk(0, "Game.adf", &image, false);
        assert_eq!(outcome.inserted.as_deref(), Some("Game.adf"));
        assert_eq!(outcome.packing, Some("plain"));
        assert_eq!(outcome.images, ["Game.adf"]);
        assert!(outcome.skipped.is_empty());
        assert!(!outcome.replaced);
        assert_eq!(outcome.error, None);
        assert_eq!(
            insert_json(&outcome),
            concat!(
                r#"{"drive":0,"inserted":"Game.adf","packing":"plain","images":["Game.adf"],"#,
                r#""skipped":[],"replaced":false,"error":null}"#
            )
        );
        // Off: the disk is there, the drive is not.
        assert_eq!(drive_flags(&mut session, 0), DRIVE_HAS_DISK);
        assert_eq!(session.disk_name(0), Some("Game.adf"));

        session.start("a500", test_rom(), 48_000, 1).unwrap();
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );
        assert!(session.machine().unwrap().disk(0).is_some());
        session.run_frame();
        assert!(session.power_cycle());
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );
        session.power_off();
        assert!(!session.is_on());
        assert_eq!(drive_flags(&mut session, 0), DRIVE_HAS_DISK);
        // And on again.
        session.start("a500", test_rom(), 48_000, 1).unwrap();
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );

        // The image comes back as it went in: nothing was written.
        let report = session.export_disk(0).expect("a disk is in the drive");
        assert_eq!(report.name, "Game.adf");
        assert_eq!(report.size, ADF_SIZE);
        assert!(report.saved.is_empty() && report.non_standard.is_empty());
        assert!(session.exported() == image.as_slice());
        assert_eq!(
            export_json(Some(&report)),
            r#"{"ok":true,"drive":0,"name":"Game.adf","size":901120,"saved":[],"non_standard":[]}"#
        );
        session.release_export();
        assert!(session.exported().is_empty());
        assert_eq!(
            drive_flags(&mut session, 0) & (DRIVE_UNSAVED | DRIVE_MODIFIED),
            0
        );
    }

    #[test]
    fn a_file_that_is_no_disk_is_reported_with_the_reason() {
        let mut session = started();
        let outcome = session.insert_disk(0, "notes.txt", b"hello", false);
        assert_eq!(outcome.inserted, None);
        assert_eq!(outcome.error, Some(InsertError::NoImage));
        assert_eq!(
            outcome.skipped,
            [SkippedFile {
                name: "notes.txt".to_owned(),
                reason: "Not a disk image.".to_owned(),
            }]
        );
        assert_eq!(
            insert_json(&outcome),
            concat!(
                r#"{"drive":0,"inserted":null,"packing":null,"images":[],"#,
                r#""skipped":[{"name":"notes.txt","reason":"Not a disk image."}],"#,
                r#""replaced":false,"error":"no-image"}"#
            )
        );
        assert_eq!(drive_flags(&mut session, 0), DRIVE_CONNECTED);

        // A disk image cut short says so.
        let outcome = session.insert_disk(0, "short.adf", &made_up_disk(2)[..1000], false);
        assert_eq!(outcome.error, Some(InsertError::NoImage));
        assert!(
            outcome.skipped[0]
                .reason
                .contains("900120 bytes are missing")
        );
        // An empty file as well.
        let outcome = session.insert_disk(0, "empty.adf", &[], false);
        assert_eq!(outcome.skipped[0].reason, "The file is empty.");
    }

    #[test]
    fn a_file_that_is_no_disk_leaves_the_disk_in_the_drive() {
        let mut session = started();
        session.insert_disk(0, "First.adf", &made_up_disk(3), false);
        let outcome = session.insert_disk(0, "notes.txt", b"hello", false);
        assert_eq!(outcome.error, Some(InsertError::NoImage));
        assert!(!outcome.replaced);
        assert_eq!(session.disk_name(0), Some("First.adf"));
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );
    }

    #[test]
    fn a_second_disk_replaces_the_first() {
        let mut session = started();
        session.insert_disk(0, "First.adf", &made_up_disk(3), false);
        let second = made_up_disk(4);
        let outcome = session.insert_disk(0, "Second.adf", &second, true);
        assert!(outcome.replaced);
        assert_eq!(session.disk_name(0), Some("Second.adf"));
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED
        );
        session.export_disk(0).unwrap();
        assert!(session.exported() == second.as_slice());
    }

    #[test]
    fn there_are_only_the_drives_of_the_machine() {
        let image = made_up_disk(5);
        let mut session = started();
        let outcome = session.insert_disk(1, "Game.adf", &image, false);
        assert_eq!(outcome.error, Some(InsertError::NoDrive));
        assert_eq!(outcome.inserted, None);
        assert!(insert_json(&outcome).ends_with(r#""replaced":false,"error":"no-drive"}"#));
        assert_eq!(
            session.insert_disk(4, "Game.adf", &image, false).error,
            Some(InsertError::NoDrive)
        );
        assert!(!session.eject_disk(1));
        assert!(!session.eject_disk(9));
        assert!(!session.set_write_protected(1, true));
        assert_eq!(session.export_disk(1), None);
        assert_eq!(export_json(None), r#"{"ok":false}"#);

        // Off, a disk can wait in any of the four drives; it goes into the
        // machine only if that has the drive.
        session.power_off();
        assert_eq!(
            session.insert_disk(1, "Game.adf", &image, false).error,
            None
        );
        assert_eq!(
            session.insert_disk(4, "Game.adf", &image, false).error,
            Some(InsertError::NoDrive)
        );
        session.start("a500", test_rom(), 48_000, 1).unwrap();
        assert_eq!(drive_flags(&mut session, 1), DRIVE_HAS_DISK);
        assert!(session.machine().unwrap().disk(0).is_none());
        session.start("a500", test_rom(), 48_000, 2).unwrap();
        assert_eq!(
            drive_flags(&mut session, 1),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );
        assert!(session.machine().unwrap().disk(1).is_some());
    }

    #[test]
    fn eject_and_the_write_protect_tab() {
        let mut session = started();
        assert!(!session.eject_disk(0));
        session.insert_disk(0, "Game.adf", &made_up_disk(6), false);
        assert!(session.set_write_protected(0, true));
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED
        );
        assert!(
            session
                .machine()
                .unwrap()
                .disk(0)
                .unwrap()
                .is_write_protected()
        );
        assert!(session.set_write_protected(0, false));
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_CONNECTED | DRIVE_HAS_DISK
        );
        assert!(session.eject_disk(0));
        assert_eq!(drive_flags(&mut session, 0), DRIVE_CONNECTED);
        assert!(session.machine().unwrap().disk(0).is_none());
        assert_eq!(session.disk_name(0), None);
        assert!(!session.eject_disk(0));

        // The tab can be moved while the machine is off as well.
        session.power_off();
        session.insert_disk(0, "Game.adf", &made_up_disk(6), true);
        assert_eq!(
            drive_flags(&mut session, 0),
            DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED
        );
        assert!(session.set_write_protected(0, false));
        assert_eq!(drive_flags(&mut session, 0), DRIVE_HAS_DISK);
        assert!(session.eject_disk(0));
        assert_eq!(drive_flags(&mut session, 0), 0);
    }

    /// A gzip file (RFC 1952) whose content is not compressed: "stored"
    /// blocks of deflate (RFC 1951, section 3.2.4).
    fn stored_gzip(data: &[u8]) -> Vec<u8> {
        let mut file = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
        let mut chunks = data.chunks(0xFFFF).peekable();
        while let Some(chunk) = chunks.next() {
            file.push(u8::from(chunks.peek().is_none()));
            file.extend((chunk.len() as u16).to_le_bytes());
            file.extend((!(chunk.len() as u16)).to_le_bytes());
            file.extend(chunk);
        }
        file.extend(ramona_disk::crc32(data).to_le_bytes());
        file.extend((data.len() as u32).to_le_bytes());
        file
    }

    /// A ZIP archive (PKWARE's APPNOTE) whose files are not compressed.
    fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut directory = Vec::new();
        for (name, data) in files {
            let offset = archive.len() as u32;
            // Shared by both headers: version needed, flags, method, time,
            // date, checksum, the two sizes, name length, extra length.
            let mut common = Vec::new();
            common.extend(20u16.to_le_bytes());
            common.extend([0; 8]);
            common.extend(ramona_disk::crc32(data).to_le_bytes());
            common.extend((data.len() as u32).to_le_bytes());
            common.extend((data.len() as u32).to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend(0u16.to_le_bytes());
            archive.extend(0x0403_4B50u32.to_le_bytes());
            archive.extend(&common);
            archive.extend(name.as_bytes());
            archive.extend(*data);
            directory.extend(0x0201_4B50u32.to_le_bytes());
            directory.extend(20u16.to_le_bytes());
            directory.extend(&common);
            // Comment length, disk number, two kinds of attributes.
            directory.extend([0; 10]);
            directory.extend(offset.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let start = archive.len() as u32;
        let count = files.len() as u16;
        archive.extend(&directory);
        archive.extend(0x0605_4B50u32.to_le_bytes());
        archive.extend([0; 4]);
        archive.extend(count.to_le_bytes());
        archive.extend(count.to_le_bytes());
        archive.extend((directory.len() as u32).to_le_bytes());
        archive.extend(start.to_le_bytes());
        archive.extend(0u16.to_le_bytes());
        archive
    }

    #[test]
    fn a_compressed_image_goes_in_under_the_name_of_the_plain_one() {
        let image = made_up_disk(7);
        let mut session = started();
        let outcome = session.insert_disk(0, "Game.adz", &stored_gzip(&image), false);
        assert_eq!(outcome.error, None, "{outcome:?}");
        assert_eq!(outcome.inserted.as_deref(), Some("Game.adf"));
        assert_eq!(outcome.packing, Some("gzip"));
        session.export_disk(0).unwrap();
        assert!(session.exported() == image.as_slice());
    }

    #[test]
    fn the_first_image_of_an_archive_goes_in_and_the_rest_is_reported() {
        let first = made_up_disk(8);
        let second = made_up_disk(9);
        let archive = stored_zip(&[
            ("readme.txt", b"hello"),
            ("disks/Game 1.adf", &first),
            ("disks/Game 2.adf", &second),
        ]);
        let mut session = started();
        let outcome = session.insert_disk(0, "Game.zip", &archive, false);
        assert_eq!(outcome.error, None, "{outcome:?}");
        assert_eq!(outcome.inserted.as_deref(), Some("disks/Game 1.adf"));
        assert_eq!(outcome.packing, Some("zip"));
        assert_eq!(outcome.images, ["disks/Game 1.adf", "disks/Game 2.adf"]);
        assert_eq!(
            outcome.skipped,
            [SkippedFile {
                name: "readme.txt".to_owned(),
                reason: "Not a disk image.".to_owned(),
            }]
        );
        assert_eq!(
            insert_json(&outcome),
            concat!(
                r#"{"drive":0,"inserted":"disks/Game 1.adf","packing":"zip","#,
                r#""images":["disks/Game 1.adf","disks/Game 2.adf"],"#,
                r#""skipped":[{"name":"readme.txt","reason":"Not a disk image."}],"#,
                r#""replaced":false,"error":null}"#
            )
        );
        session.export_disk(0).unwrap();
        assert!(session.exported() == first.as_slice());

        // An archive without a disk image changes nothing.
        let archive = stored_zip(&[("readme.txt", b"hello")]);
        let outcome = session.insert_disk(0, "Notes.zip", &archive, false);
        assert_eq!(outcome.error, Some(InsertError::NoImage));
        assert_eq!(session.disk_name(0), Some("disks/Game 1.adf"));
    }

    /// A made-up AmigaDOS disk with a volume name: the type `DOS\0` in the
    /// boot block and a root block in the middle of the disk, laid out as
    /// `ramona_disk::amigados` describes it. Everything else is zero.
    fn named_disk(name: &str) -> Vec<u8> {
        let mut image = vec![0u8; ADF_SIZE];
        image[..4].copy_from_slice(b"DOS\0");
        let root = 880 * 512;
        image[root..root + 4].copy_from_slice(&2u32.to_be_bytes());
        image[root + 508..root + 512].copy_from_slice(&1u32.to_be_bytes());
        image[root + 432] = name.len() as u8;
        image[root + 433..root + 433 + name.len()].copy_from_slice(name.as_bytes());
        // The checksum makes the words of the block add up to zero.
        let sum = image[root..root + 512].chunks(4).fold(0u32, |sum, word| {
            sum.wrapping_add(u32::from_be_bytes(word.try_into().unwrap()))
        });
        image[root + 20..root + 24].copy_from_slice(&sum.wrapping_neg().to_be_bytes());
        image
    }

    #[test]
    fn a_file_is_inspected_for_the_library_without_touching_a_drive() {
        let first = named_disk("Made Up 1");
        let second = made_up_disk(11);
        let archive = stored_zip(&[
            ("Game (Disk 1).adf", &first),
            ("notes.txt", b"hello"),
            ("Game (Disk 2).adf", &second),
            ("Old.dms", b"DMS! and so on"),
        ]);
        let mut session = started();
        let json = session.inspect_file("Game.zip", &archive);
        assert_eq!(
            json,
            concat!(
                r#"{"images":["#,
                r#"{"name":"Game (Disk 1).adf","packing":"zip","size":901120,"#,
                r#""volume":"Made Up 1","dos":true,"bootable":false},"#,
                r#"{"name":"Game (Disk 2).adf","packing":"zip","size":901120,"#,
                r#""volume":null,"dos":false,"bootable":false}],"#,
                r#""skipped":["#,
                r#"{"name":"notes.txt","kind":"not-a-disk-image","format":null,"#,
                r#""reason":"Not a disk image."},"#,
                r#"{"name":"Old.dms","kind":"unsupported","format":"dms","#,
                r#""reason":"Unsupported format: DMS files are not supported yet."}]}"#
            )
        );
        assert!(session.inspected_image(0) == first.as_slice());
        assert!(session.inspected_image(1) == second.as_slice());
        assert!(session.inspected_image(2).is_empty());
        // No drive was touched.
        assert_eq!(drive_flags(&mut session, 0), DRIVE_CONNECTED);
        session.release_inspection();
        assert!(session.inspected_image(0).is_empty());

        // A compressed image, and the kinds of reasons.
        let json = session.inspect_file("Game.adz", &stored_gzip(&second));
        assert!(
            json.contains(r#""name":"Game.adf","packing":"gzip""#),
            "{json}"
        );
        assert!(session.inspected_image(0) == second.as_slice());
        for (name, data, kind) in [
            ("empty.adf", &b""[..], "empty"),
            ("short.adf", &second[..1000], "wrong-size"),
            ("broken.zip", &archive[..archive.len() - 30], "damaged"),
        ] {
            let json = session.inspect_file(name, data);
            assert!(json.starts_with(r#"{"images":[],"#), "{name}: {json}");
            assert!(
                json.contains(&format!(r#""kind":"{kind}""#)),
                "{name}: {json}"
            );
            assert!(session.inspected_image(0).is_empty());
        }

        // An RP9 package (requirement LIB-17): what it says, and its picture.
        let picture = b"\x89PNG\r\n\x1A\nmade up";
        let manifest = "<rp9><application><description><title>A \"Game\"</title></description>\
            <configuration><system>a-500</system></configuration>\
            <media><floppy>1.adf</floppy></media></application></rp9>";
        let package = stored_zip(&[
            ("1.adf", &first),
            ("rp9-manifest.xml", manifest.as_bytes()),
            ("rp9-preview.png", picture),
        ]);
        let json = session.inspect_file("Game.rp9", &package);
        assert!(
            json.ends_with(concat!(
                r#""skipped":[],"package":{"title":"A \"Game\"","system":"a-500","#,
                r#""rom":null,"video":null}}"#
            )),
            "{json}"
        );
        assert!(session.inspected_image(0) == first.as_slice());
        assert_eq!(session.inspected_picture(), picture);
        session.release_inspection();
        assert!(session.inspected_picture().is_empty());
    }
}
