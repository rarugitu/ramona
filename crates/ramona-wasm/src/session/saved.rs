//! Saved states of the session's machine: saving, looking into a state, and
//! loading one (PRD requirements SAVE-1, SAVE-4 and SAVE-5).
//!
//! The state itself is the core's (`ramona_core::state`): everything that
//! makes the machine go on as it does, without the ROM and without the disk
//! images its disks were made from. Those are named in the state by their
//! length and CRC-32 (`ImageId`), and the shell, which keeps them, gives
//! them again when the state is loaded.
//!
//! # Saving
//!
//! [`Session::save_state`] writes the state of the running machine and
//! keeps the bytes until the shell has taken them ([`Session::saved_state`],
//! [`Session::release_saved_state`]). The answer says what the state needs,
//! as [`state_info_json`] does for any state.
//!
//! # Loading
//!
//! The shell first offers, drive by drive, the disk image of every disk the
//! state names, as it was imported ([`Session::offer_disk`]), and then calls
//! [`Session::restore_state`]:
//!
//! - **without a ROM**, the state goes into the machine that is on. That
//!   machine has to have the ROM and the configuration of the state; the
//!   rate of its sound is its own.
//! - **with a ROM**, a machine of the state's configuration is built on
//!   that ROM, with the rate of sound the shell asks for, and takes the
//!   place of the one that is on, if any.
//!
//! Either way the load is all or nothing: after an error the session is as
//! it was, machine and disks, and what was offered is forgotten. The error
//! says what is wrong in a form the shell can act on: which drive lacks its
//! disk image, which image or ROM is needed ([`restore_json`]).
//!
//! # The session after a load
//!
//! The drives hold what the state says, all four of them: a drive that is
//! empty in the state is empty afterwards, also one the new machine does
//! not have. For each disk the session keeps the name the shell offered
//! with its image, and its image for exports is the offered one with every
//! standard track of the state in place. The write-protect tab is where
//! the shell said when it offered the image: the tab belongs to the disk
//! in the shell's library, and the state only knows where it was.
//!
//! The tracks a state carries are the truth for its disks from then on.
//! The shell fetches them, all of them, with
//! [`Session::collect_all_changes`], and brings what it has stored for the
//! disk in line with them; after that nothing counts as written.
//!
//! A state with a disk that was not made from a disk image is refused
//! ([`RestoreError::WholeDisk`]). This session never makes such a disk, so
//! no state it saved has one, and the shell has no place in its library for
//! a disk without an image.

use ramona_core::floppy::{Disk, TrackContent};
use ramona_core::machine::{
    FRAME_HEIGHT, FRAME_WIDTH, Machine, MachineConfig, MachineError, Model,
};
use ramona_core::state::{self, ImageId, StateDisk, StateError, StateInfo};
use ramona_disk::adf::{ADF_SIZE, TRACK_SIZE};
use std::collections::BTreeSet;

use super::{DRIVE_SLOTS, MachineFacts, Session, Slot, size};
use crate::json::JsonWriter;

/// A disk image that the shell has offered for the next load.
#[derive(Debug, Clone)]
pub(super) struct OfferedDisk {
    /// The name of the image.
    name: String,
    /// The image as it was imported.
    image: Vec<u8>,
    /// Where the disk's write-protect tab is to be after the load.
    write_protected: bool,
}

/// Why a state was not loaded. Nothing has changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// The core refused the state.
    State(StateError),
    /// No ROM was given and no machine is on to take the state.
    NoMachine,
    /// The state has a disk in drive `drive` that was not made from a disk
    /// image.
    WholeDisk { drive: usize },
    /// No machine can be built for the state: the sentence says why.
    Machine(String),
}

impl From<StateError> for RestoreError {
    fn from(error: StateError) -> Self {
        RestoreError::State(error)
    }
}

impl RestoreError {
    /// The name of the error in the JSON document: one per kind.
    pub fn name(&self) -> &'static str {
        match self {
            RestoreError::State(error) => state_error_name(error),
            RestoreError::NoMachine => "no-machine",
            RestoreError::WholeDisk { .. } => "whole-disk",
            RestoreError::Machine(_) => "machine",
        }
    }

    /// One sentence, for a developer: the shell has its own words for
    /// people.
    pub fn message(&self) -> String {
        match self {
            RestoreError::State(error) => error.to_string(),
            RestoreError::NoMachine => {
                "no machine is on, and no ROM was given to build one".to_owned()
            }
            RestoreError::WholeDisk { drive } => format!(
                "the state holds a disk in drive DF{drive} that was not made from a disk image"
            ),
            RestoreError::Machine(reason) => {
                format!("no machine can be built for the state: {reason}")
            }
        }
    }
}

/// The name of a [`StateError`] in the JSON documents: one per variant.
pub fn state_error_name(error: &StateError) -> &'static str {
    match error {
        StateError::NotAState => "not-a-state",
        StateError::UnsupportedVersion { .. } => "unsupported-version",
        StateError::Damaged(_) => "damaged",
        StateError::TooLarge { .. } => "too-large",
        StateError::WrongConfiguration { .. } => "wrong-configuration",
        StateError::WrongRom { .. } => "wrong-rom",
        StateError::MissingDisk { .. } => "missing-disk",
        StateError::WrongDisk { .. } => "wrong-disk",
    }
}

/// The name the shell uses for the preset of a model.
pub fn preset_of(model: Model) -> &'static str {
    match model {
        Model::A500 => "a500",
        Model::A500Plus => "a500plus",
    }
}

/// What a load did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// The machine that holds the state now.
    pub facts: MachineFacts,
    /// A machine was built for the state; `false`: the state went into the
    /// machine that was on.
    pub built: bool,
    /// The disks in the drives, DF0 first.
    pub disks: [Option<RestoredDisk>; DRIVE_SLOTS],
}

/// A disk in a drive after a load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredDisk {
    /// The name the shell offered with the image.
    pub name: String,
    /// How many tracks differ from the image.
    pub changed_tracks: usize,
    pub write_protected: bool,
}

impl Session {
    /// Writes the state of the running machine, for the shell to take with
    /// [`saved_state`](Self::saved_state), and says what it needs. `None`
    /// if the machine is off.
    ///
    /// The machine is always between two instructions when the shell holds
    /// it, so this works at any moment (requirement SAVE-1).
    pub fn save_state(&mut self) -> Option<StateInfo> {
        let machine = self.machine.as_ref()?;
        self.saved = machine.save_state();
        // The state was written a moment ago by this build.
        state::inspect(&self.saved).ok()
    }

    /// The state of the last [`save_state`](Self::save_state).
    pub fn saved_state(&self) -> &[u8] {
        &self.saved
    }

    /// Forgets the state of the last save, once the shell has taken it.
    pub fn release_saved_state(&mut self) {
        self.saved = Vec::new();
    }

    /// Takes the disk image for drive `drive` of the next
    /// [`restore_state`](Self::restore_state): the image as it was
    /// imported, the name of the disk, and where its write-protect tab is
    /// to be. `false`, and nothing kept, if there is no such drive or the
    /// image does not have the size of a standard image.
    pub fn offer_disk(
        &mut self,
        drive: usize,
        name: &str,
        image: &[u8],
        write_protected: bool,
    ) -> bool {
        let Some(place) = self.offered.get_mut(drive) else {
            return false;
        };
        if image.len() != ADF_SIZE {
            return false;
        }
        *place = Some(OfferedDisk {
            name: name.to_owned(),
            image: image.to_vec(),
            write_protected,
        });
        true
    }

    /// Loads a state: into the machine that is on if `rom` is `None`, into
    /// a machine built for it on `rom` otherwise, with `audio_rate` samples
    /// per second. The disk images come from
    /// [`offer_disk`](Self::offer_disk); what was offered is forgotten
    /// whatever the outcome. See the [module text](self).
    ///
    /// # Errors
    ///
    /// [`RestoreError`]. The session is then as it was: the machine, if one
    /// is on, goes on as if nothing had been asked.
    pub fn restore_state(
        &mut self,
        state: &[u8],
        rom: Option<Vec<u8>>,
        audio_rate: u32,
    ) -> Result<Restored, RestoreError> {
        let mut offered = std::mem::replace(&mut self.offered, [const { None }; DRIVE_SLOTS]);
        let info = state::inspect(state)?;
        if let Some(drive) = info.disks.iter().position(|disk| *disk == StateDisk::Whole) {
            return Err(RestoreError::WholeDisk { drive });
        }
        let images: Vec<Option<&[u8]>> = offered
            .iter()
            .map(|disk| disk.as_ref().map(|disk| disk.image.as_slice()))
            .collect();

        let built = rom.is_some();
        match rom {
            None => {
                let machine = self.machine.as_mut().ok_or(RestoreError::NoMachine)?;
                // All or nothing: after an error the machine is as it was.
                machine.load_state(state, &images)?;
            }
            Some(rom) => {
                let given = ImageId::of(&rom);
                if given != info.rom {
                    return Err(StateError::WrongRom {
                        needed: info.rom,
                        given,
                    }
                    .into());
                }
                let config = MachineConfig {
                    audio_rate,
                    ..info.config
                };
                let mut machine = Machine::new(config, rom).map_err(|error| match error {
                    MachineError::RomSize(size) => RestoreError::Machine(format!(
                        "the ROM image has {size} bytes, which no Kickstart has"
                    )),
                    other => RestoreError::Machine(other.to_string()),
                })?;
                machine.load_state(state, &images)?;
                // Only now does the machine that was on go, with its disks.
                self.machine = Some(machine);
            }
        }
        drop(images);

        // From here on nothing fails: the session follows the machine.
        self.preset = preset_of(info.config.model).to_owned();
        self.field_ended = false;
        let mut disks = [const { None }; DRIVE_SLOTS];
        for drive in 0..DRIVE_SLOTS {
            let offer = offered.get_mut(drive).and_then(Option::take);
            let disk = self.machine.as_mut().and_then(|m| m.disk_mut(drive));
            let (Some(disk), Some(offer)) = (disk, offer) else {
                // A disk without an offered image cannot be: the core asks
                // for the image of every disk of a state. If it were, the
                // drive would be emptied here, so that session and machine
                // never disagree.
                if let Some(machine) = &mut self.machine {
                    machine.eject_disk(drive);
                }
                self.slots[drive] = None;
                continue;
            };
            disk.set_write_protected(offer.write_protected);
            let changed_tracks = disk.changed_tracks().count();
            disks[drive] = Some(RestoredDisk {
                name: offer.name.clone(),
                changed_tracks,
                write_protected: offer.write_protected,
            });
            self.slots[drive] = Some(slot_of(offer, disk));
        }

        let machine = self.machine.as_ref().ok_or(RestoreError::NoMachine)?;
        Ok(Restored {
            facts: MachineFacts {
                preset: self.preset.clone(),
                frame_width: FRAME_WIDTH,
                frame_height: FRAME_HEIGHT,
                audio_rate: machine.audio_rate(),
                drives: machine.drives(),
                clock_hz: machine.clock_hz(),
            },
            built,
            disks,
        })
    }
}

/// What the session keeps about a disk that came out of a state: the image
/// for exports is the offered one with every changed track that is a
/// standard track in its place.
fn slot_of(offer: OfferedDisk, disk: &Disk) -> Slot {
    let mut image = offer.image;
    let mut bit_cell_tracks = BTreeSet::new();
    let mut modified = false;
    for track in disk.changed_tracks() {
        modified = true;
        match disk.track_content(track) {
            Some(TrackContent::Standard(data)) => {
                let at = track * TRACK_SIZE;
                if let Some(place) = image.get_mut(at..at + TRACK_SIZE) {
                    place.copy_from_slice(&data[..]);
                }
            }
            _ => {
                bit_cell_tracks.insert(track);
            }
        }
    }
    Slot {
        name: offer.name,
        image,
        parked: None,
        modified,
        bit_cell_tracks,
    }
}

// ---------------------------------------------------------------------------
// JSON documents
// ---------------------------------------------------------------------------

/// Eight small hexadecimal digits.
fn crc_text(crc32: u32) -> String {
    format!("{crc32:08x}")
}

fn image_id(writer: &mut JsonWriter, id: ImageId) {
    writer
        .begin_object()
        .key("crc32")
        .string(&crc_text(id.crc32))
        .key("len")
        .number(u64::from(id.len))
        .end_object();
}

fn optional_image_id(writer: &mut JsonWriter, id: Option<ImageId>) {
    match id {
        Some(id) => image_id(writer, id),
        None => {
            writer.null();
        }
    }
}

/// The members that say what a state is of and what it needs.
fn info_members(writer: &mut JsonWriter, info: &StateInfo) {
    let config = &info.config;
    writer
        .key("version")
        .number(u64::from(info.version))
        .key("preset")
        .string(preset_of(config.model))
        .key("config")
        .begin_object()
        .key("model")
        .string(preset_of(config.model))
        .key("video")
        .string(match config.video {
            ramona_core::agnus::VideoStandard::Pal => "pal",
            ramona_core::agnus::VideoStandard::Ntsc => "ntsc",
        })
        .key("chip_memory")
        .number(size(config.chip_memory))
        .key("slow_memory")
        .number(size(config.slow_memory))
        .key("drives")
        .number(size(config.drives))
        .key("audio_rate")
        .number(u64::from(config.audio_rate))
        .end_object()
        .key("rom");
    image_id(writer, info.rom);
    writer.key("disks").begin_array();
    for disk in &info.disks {
        match *disk {
            StateDisk::Empty => {
                writer.null();
            }
            StateDisk::Image(id) => {
                writer
                    .begin_object()
                    .key("kind")
                    .string("image")
                    .key("crc32")
                    .string(&crc_text(id.crc32))
                    .key("len")
                    .number(u64::from(id.len))
                    .end_object();
            }
            StateDisk::Whole => {
                writer
                    .begin_object()
                    .key("kind")
                    .string("whole")
                    .end_object();
            }
        }
    }
    writer.end_array();
}

/// The members that say why a state was refused.
fn error_members(writer: &mut JsonWriter, error: &RestoreError) {
    let mut drive = None;
    let mut needed = None;
    let mut given = None;
    let mut found = None;
    let mut section = None;
    let mut bytes = None;
    let mut limit = None;
    match error {
        RestoreError::State(StateError::UnsupportedVersion {
            section: name,
            found: version,
        }) => {
            found = Some(u64::from(*version));
            section = name.map(|name| name.escape_ascii().to_string());
        }
        RestoreError::State(StateError::TooLarge {
            size: length,
            limit: most,
        }) => {
            bytes = Some(size(*length));
            limit = Some(size(*most));
        }
        RestoreError::State(StateError::WrongRom {
            needed: wanted,
            given: got,
        }) => {
            needed = Some(*wanted);
            given = Some(*got);
        }
        RestoreError::State(StateError::MissingDisk {
            drive: at,
            needed: wanted,
        }) => {
            drive = Some(size(*at));
            needed = Some(*wanted);
        }
        RestoreError::State(StateError::WrongDisk {
            drive: at,
            needed: wanted,
            given: got,
        }) => {
            drive = Some(size(*at));
            needed = Some(*wanted);
            given = Some(*got);
        }
        RestoreError::WholeDisk { drive: at } => drive = Some(size(*at)),
        RestoreError::State(
            StateError::NotAState | StateError::Damaged(_) | StateError::WrongConfiguration { .. },
        )
        | RestoreError::NoMachine
        | RestoreError::Machine(_) => {}
    }
    writer
        .key("error")
        .string(error.name())
        .key("message")
        .string(&error.message())
        .key("drive")
        .optional_number(drive)
        .key("needed");
    optional_image_id(writer, needed);
    writer.key("given");
    optional_image_id(writer, given);
    writer
        .key("found")
        .optional_number(found)
        .key("section")
        .optional_string(section.as_deref())
        .key("size")
        .optional_number(bytes)
        .key("limit")
        .optional_number(limit);
}

/// What a state is of and what it needs, or why it is no state this build
/// can read (requirement SAVE-4). Nothing is loaded.
///
/// ```json
/// {"ok":true,"version":1,"preset":"a500",
///  "config":{"model":"a500","video":"pal","chip_memory":524288,
///            "slow_memory":524288,"drives":1,"audio_rate":48000},
///  "rom":{"crc32":"1a2b3c4d","len":262144},
///  "disks":[{"kind":"image","crc32":"0badf00d","len":901120},null,null,null]}
/// {"ok":false,"error":"unsupported-version","message":"…","drive":null,
///  "needed":null,"given":null,"found":2,"section":null,"size":null,"limit":null}
/// ```
///
/// `disks` has four entries, DF0 first: `null` for an empty drive, the
/// identification of the disk image the disk was made from, or
/// `{"kind":"whole"}` for a disk that is in the state as a whole.
///
/// `error` is one name per reason: `not-a-state`, `unsupported-version`
/// (`found` is the version, `section` the part of the state it belongs to
/// or `null` for the format as a whole), `damaged`, `too-large` (`size`
/// and `limit` in bytes). [`restore_json`] has more.
pub fn state_info_json(state: &[u8]) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match state::inspect(state) {
        Ok(info) => {
            writer.key("ok").boolean(true);
            info_members(&mut writer, &info);
        }
        Err(error) => {
            writer.key("ok").boolean(false);
            error_members(&mut writer, &RestoreError::State(error));
        }
    }
    writer.end_object();
    writer.finish()
}

/// The answer to a save: the size of the state and what it needs, as in
/// [`state_info_json`], or the error `no-machine`.
///
/// ```json
/// {"ok":true,"size":176304,"version":1,"preset":"a500","config":{…},"rom":{…},"disks":[…]}
/// {"ok":false,"error":"no-machine","message":"…", …}
/// ```
pub fn save_json(info: Option<&StateInfo>, bytes: usize) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match info {
        Some(info) => {
            writer
                .key("ok")
                .boolean(true)
                .key("size")
                .number(size(bytes));
            info_members(&mut writer, info);
        }
        None => {
            writer.key("ok").boolean(false);
            error_members(&mut writer, &RestoreError::NoMachine);
        }
    }
    writer.end_object();
    writer.finish()
}

/// The answer to a load: the machine that holds the state and its disks,
/// or why nothing was loaded.
///
/// ```json
/// {"ok":true,"built":false,"preset":"a500","frame_width":736,"frame_height":284,
///  "audio_rate":48000,"drives":1,"clock_hz":7093790,
///  "disks":[{"name":"Game.adf","changed_tracks":2,"write_protected":false},null,null,null]}
/// {"ok":false,"error":"missing-disk","message":"…","drive":0,
///  "needed":{"crc32":"0badf00d","len":901120},"given":null,
///  "found":null,"section":null,"size":null,"limit":null}
/// ```
///
/// `built` says whether a machine was built for the state.
///
/// `error` is one of the names of [`state_info_json`], or
/// `wrong-configuration` (the machine that is on is another one than the
/// state's), `wrong-rom` (`needed` and `given`), `missing-disk` (`drive`
/// and `needed`: no image was offered for that drive), `wrong-disk`
/// (`drive`, `needed`, `given`), `no-machine` (no machine is on and no ROM
/// was given), `whole-disk` (`drive`) or `machine` (no machine can be
/// built for the state). The fields that do not apply are `null`.
/// `message` is a sentence for a developer.
pub fn restore_json(result: &Result<Restored, RestoreError>) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object();
    match result {
        Ok(restored) => {
            let facts = &restored.facts;
            writer
                .key("ok")
                .boolean(true)
                .key("built")
                .boolean(restored.built)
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
                .key("disks")
                .begin_array();
            for disk in &restored.disks {
                match disk {
                    None => {
                        writer.null();
                    }
                    Some(disk) => {
                        writer
                            .begin_object()
                            .key("name")
                            .string(&disk.name)
                            .key("changed_tracks")
                            .number(size(disk.changed_tracks))
                            .key("write_protected")
                            .boolean(disk.write_protected)
                            .end_object();
                    }
                }
            }
            writer.end_array();
        }
        Err(error) => {
            writer.key("ok").boolean(false);
            error_members(&mut writer, error);
        }
    }
    writer.end_object();
    writer.finish()
}
