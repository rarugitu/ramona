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
//! SEAM (requirements DISK-3, ADV-2): keeping disks and their changes in the
//! browser's storage, and "restore original disk", belong to the library and
//! are not here. The shell would take the exported image and store it.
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
//!
//! Flags of the machine: bit 0 [`FLAG_ON`], bit 1 [`FLAG_POWER_LED`], bit 2
//! [`FLAG_INTERLACE`], bit 3 [`FLAG_LONG_FRAME`], bit 4 [`FLAG_FIELD_ENDED`],
//! bit 5 [`FLAG_AUDIO_FILTER`], bit 6 [`FLAG_CAPS_LOCK`].
//!
//! Flags of a drive: bit 0 [`DRIVE_CONNECTED`], bit 1 [`DRIVE_HAS_DISK`], bit
//! 2 [`DRIVE_MOTOR`], bit 3 [`DRIVE_WRITE_PROTECTED`], bit 4
//! [`DRIVE_UNSAVED`], bit 5 [`DRIVE_MODIFIED`].

use ramona_core::floppy::Disk;
use ramona_core::keyboard::{KEY_TABLE, raw_key_from_code};
use ramona_core::machine::{
    BYTES_PER_PIXEL, FRAME_HEIGHT, FRAME_WIDTH, Joystick, Machine, MachineConfig, MachineError,
};
use ramona_disk::Packing;

use crate::json::JsonWriter;

/// How many drives a session has room for: DF0 to DF3.
pub const DRIVE_SLOTS: usize = ramona_core::floppy::DRIVES;

/// The length of the status block in bytes.
pub const STATUS_LEN: usize = 56;
/// The layout of the status block. It changes when the block does.
pub const STATUS_VERSION: u32 = 1;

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
/// Only the Amiga 500 starts. The core has a configuration for the A500
/// Plus, but its chips implement the Enhanced Chip Set only in part, so that
/// preset is not offered yet; there is no Amiga 1200 at all.
pub fn preset_config(preset: &str) -> Option<MachineConfig> {
    match preset {
        "a500" => Some(MachineConfig::a500()),
        _ => None,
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
}

impl InsertError {
    pub fn name(self) -> &'static str {
        match self {
            InsertError::NoDrive => "no-drive",
            InsertError::NoImage => "no-image",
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
    /// The image: as it was inserted, and brought up to date by every
    /// export.
    image: Vec<u8>,
    /// The disk itself while no machine holds it.
    parked: Option<Disk>,
    /// An export has changed `image`.
    modified: bool,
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
    /// Whether the last `run_frame` ended with a complete field.
    field_ended: bool,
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
            field_ended: false,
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
        let facts = MachineFacts {
            preset: preset.to_owned(),
            frame_width: FRAME_WIDTH,
            frame_height: FRAME_HEIGHT,
            audio_rate: machine.audio_rate(),
            drives: machine.drives(),
            clock_hz: machine.clock_hz(),
        };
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
            image: image.data,
            parked,
            modified: false,
        });
        outcome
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
    /// the next export starts from.
    ///
    /// `None` if the drive is empty.
    pub fn export_disk(&mut self, drive: usize) -> Option<ExportReport> {
        let mut image = self.slots.get(drive)?.as_ref()?.image.clone();
        let disk = self.disk_mut(drive)?;
        let report = disk.save_dirty_tracks(&mut image)?;
        for &track in &report.saved {
            disk.mark_saved(track);
        }
        let slot = self.slots.get_mut(drive)?.as_mut()?;
        if !report.saved.is_empty() {
            slot.modified = true;
            slot.image.clone_from(&image);
        }
        self.export = image;
        Some(ExportReport {
            drive,
            name: slot.name.clone(),
            size: self.export.len(),
            saved: report.saved,
            non_standard: report.non_standard,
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
///  "audio_rate":48000,"drives":1,"clock_hz":7093790,"error":null,"message":null}
/// {"ok":false,"preset":"a1200","error":"not-available",
///  "message":"This machine is not available yet."}
/// ```
///
/// `error` is `unknown-preset`, `not-available`, `rom-size` or `config`.
pub fn start_json(preset: &str, result: &Result<MachineFacts, StartError>) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match result {
        Ok(facts) => {
            writer
                .key("ok")
                .boolean(true)
                .key("preset")
                .string(&facts.preset)
                .key("frame_width")
                .number(size(facts.frame_width))
                .key("frame_height")
                .number(size(facts.frame_height))
                .key("audio_rate")
                .number(u64::from(facts.audio_rate))
                .key("drives")
                .number(size(facts.drives))
                .key("clock_hz")
                .number(u64::from(facts.clock_hz))
                .key("error")
                .null()
                .key("message")
                .null();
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
    fn only_the_a500_starts() {
        assert!(preset_config("a500").is_some());
        for preset in ["a500plus", "a1200"] {
            assert!(preset_is_known(preset));
            let mut session = Session::new();
            let result = session.start(preset, test_rom(), 48_000, 1);
            assert_eq!(result, Err(StartError::NotAvailable), "{preset}");
            assert!(!session.is_on());
            assert_eq!(
                start_json(preset, &result),
                format!(
                    r#"{{"ok":false,"preset":"{preset}","error":"not-available","message":"This machine is not available yet."}}"#
                )
            );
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
                r#""audio_rate":44100,"drives":2,"clock_hz":7093790,"error":null,"message":null}"#
            )
        );
        assert!(session.is_on());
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
    fn the_status_block_has_the_documented_layout() {
        assert_eq!(
            STATUS_LEN,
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
        assert!(u64_at(&block, offset::CLOCK) < 100);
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
        assert!(u64_at(&block, offset::CLOCK) < 100);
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
}
