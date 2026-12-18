//! Identification of Kickstart ROM image files.
//!
//! A ROM is recognised by its content, never by its file name (requirement
//! ROM-3 in `docs/PRD.md`): the SHA-1 checksum of the file is looked up in a
//! built-in table. The table data comes from Cloanto's published list of
//! Kickstart versions, as recorded in `docs/rom-guide.md`; the `table`
//! module notes the source of every entry.
//!
//! No ROM image is part of this repository, and none may be added. The tests
//! work on synthetic data only.
//!
//! # How a file is judged
//!
//! [`identify`] applies these rules in order, and the first that fits decides:
//!
//! 1. The file starts with the text `AMIROMTYPE1`: [`RomKind::Encoded`].
//!    Encoded ROMs are never decoded (decision D26).
//! 2. The SHA-1 of the file is in the table: [`RomKind::Known`]. An entry
//!    without machines is a Kickstart for a model that Ramona does not
//!    emulate, which the ROM guide calls "ROM for another machine".
//! 3. The file is a faulty copy of an image in the table, see [`RomFault`]:
//!    [`RomKind::Unrecognised`], with the fault in [`RomInfo::fault`]
//!    (requirement ROM-12). The size of the file does not matter here.
//! 4. The file is exactly 262,144 or 524,288 bytes long, the two sizes of
//!    Kickstart images, and is not blank: [`RomKind::Unrecognised`]. A blank
//!    file is one in which every byte has the same value, as in a dump of an
//!    empty chip.
//! 5. Everything else: [`RomKind::NotARom`].
//!
//! Rule 4 is deliberately a rule about size alone. It follows the ROM guide
//! ("It looks like a ROM, but its checksum is not in the table") and keeps
//! requirement ROM-11 open: any other ROM may be used at the user's own
//! discretion. Smaller ROM files, such as the 8 KB boot ROM of the Amiga 1000,
//! are not Kickstarts and fall under rule 5.
//!
//! # The AROS ROM
//!
//! Requirement ROM-14 asks for the AROS ROM to be recognised from its
//! content. That is not implemented: no verified facts about the content of
//! those files were available when this was written, and nothing here is
//! guessed. Until then both AROS files come out as [`RomKind::Unrecognised`]
//! under rule 4 when their size fits, or as [`RomKind::NotARom`]. The place
//! to add the check is `classify`, between rules 2 and 3, together with a new
//! variant of [`RomKind`]; the facts have to come from an allowed source, for
//! example the AROS project's own documentation.

#![forbid(unsafe_code)]

mod crc32;
mod hex;
mod machine;
mod sha1;
mod table;

pub use crc32::crc32;
pub use hex::{crc32_hex, parse_crc32_hex, parse_sha1_hex, sha1_hex};
pub use machine::{AMIGA_FOREVER_ROM_FOLDER, MachineRoms, RomRole, machine_roms};
pub use sha1::{Sha1, sha1};

/// The size of a 256 KB Kickstart image in bytes (Kickstart 1.x).
pub const ROM_SIZE_256K: usize = 262_144;

/// The size of a 512 KB Kickstart image in bytes (Kickstart 2.0 and later).
pub const ROM_SIZE_512K: usize = 524_288;

/// The text an encoded Amiga Forever ROM file starts with
/// (`docs/rom-guide.md`, "Encoded ROMs").
pub const ENCODED_ROM_SIGNATURE: &[u8; 11] = b"AMIROMTYPE1";

/// A machine preset of Ramona that a Kickstart can serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Machine {
    /// Amiga 500 (requirement MACH-1).
    A500,
    /// Amiga 500 Plus (requirement MACH-3).
    A500Plus,
    /// Amiga 1200 (requirement MACH-2).
    A1200,
}

impl Machine {
    /// Every machine preset, in the order of the ROM guide.
    pub const ALL: [Machine; 3] = [Machine::A500, Machine::A500Plus, Machine::A1200];

    /// A stable identifier for stored data: `a500`, `a500plus` or `a1200`.
    pub const fn id(self) -> &'static str {
        match self {
            Machine::A500 => "a500",
            Machine::A500Plus => "a500plus",
            Machine::A1200 => "a1200",
        }
    }

    /// The machine with the identifier `id`, as [`Machine::id`] gives it.
    pub fn from_id(id: &str) -> Option<Machine> {
        Machine::ALL.into_iter().find(|machine| machine.id() == id)
    }

    /// The name shown to users: `Amiga 500`, `Amiga 500 Plus` or `Amiga 1200`.
    pub const fn name(self) -> &'static str {
        match self {
            Machine::A500 => "Amiga 500",
            Machine::A500Plus => "Amiga 500 Plus",
            Machine::A1200 => "Amiga 1200",
        }
    }
}

/// One entry of the built-in table of known Kickstart images.
#[derive(Debug, PartialEq, Eq)]
pub struct KnownRom {
    /// Stable identifier used in stored data, for example `kick-1.3-34.005-a500`.
    pub id: &'static str,
    /// Plain name shown to users, for example `Kickstart 1.3 (34.5) for Amiga 500`.
    pub name: &'static str,
    /// Kickstart version, for example `1.3`.
    pub version: &'static str,
    /// Revision as Cloanto's list writes it, for example `34.005`. Empty when
    /// the list does not give a full revision.
    pub revision: &'static str,
    /// Size of the plain image in bytes.
    pub size: usize,
    /// CRC-32 of the image (the zip variant), by which Cloanto's list names it.
    pub crc32: u32,
    /// SHA-1 of the image, by which a file is recognised.
    pub sha1: [u8; 20],
    /// The Ramona machine presets this ROM serves. Empty for a valid Kickstart
    /// of a model that Ramona does not emulate.
    pub machines: &'static [Machine],
    /// The name of the file in Amiga Forever's `Shared/rom` folder, if known.
    pub amiga_forever_file: Option<&'static str>,
}

impl KnownRom {
    /// The SHA-1 as 40 lower-case hexadecimal digits.
    pub fn sha1_hex(&self) -> String {
        sha1_hex(&self.sha1)
    }

    /// The CRC-32 as 8 upper-case hexadecimal digits.
    pub fn crc32_hex(&self) -> String {
        crc32_hex(self.crc32)
    }

    /// The revision in its short spelling, for example `34.5` for `34.005`.
    /// The ROM guide notes that both spellings mean the same revision.
    pub fn short_revision(&self) -> String {
        match self.revision.split_once('.') {
            Some((major, minor)) => {
                let minor = minor.trim_start_matches('0');
                let minor = if minor.is_empty() { "0" } else { minor };
                format!("{major}.{minor}")
            }
            None => self.revision.to_owned(),
        }
    }

    /// Whether this ROM can be used with `machine`.
    pub fn serves(&self, machine: Machine) -> bool {
        self.machines.contains(&machine)
    }

    /// Whether this is a Kickstart for a model that Ramona does not emulate:
    /// the ROM guide's "ROM for another machine".
    pub fn is_for_another_machine(&self) -> bool {
        self.machines.is_empty()
    }
}

/// What a file turned out to be.
#[derive(Debug, PartialEq, Eq)]
pub enum RomKind {
    /// A Kickstart image from the built-in table.
    Known(&'static KnownRom),
    /// An encoded Amiga Forever ROM (it starts with `AMIROMTYPE1`). Ramona does
    /// not decode encoded ROMs and does not use them (decision D26).
    Encoded,
    /// The size fits a ROM, but the checksum is not in the table. The same
    /// kind is given to a faulty copy of a known image, whatever its size;
    /// [`RomInfo::fault`] then says what is wrong with it.
    Unrecognised,
    /// Wrong size or content.
    NotARom,
}

/// A common fault of a ROM file, found by looking for an image of the table
/// inside the file (requirement ROM-12).
///
/// A file with a fault is never used as the ROM it resembles: its kind stays
/// [`RomKind::Unrecognised`], and the fault is the explanation to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomFault {
    /// Every two neighbouring bytes are exchanged. Putting them back gives
    /// the named image. This happens when a 16-bit ROM is read out with the
    /// wrong byte order.
    ByteSwapped(&'static KnownRom),
    /// The file is the named image written several times in a row, for
    /// example a 256 KB Kickstart doubled to 512 KB.
    Repeated {
        /// The image that is repeated.
        rom: &'static KnownRom,
        /// How many times it appears. At least 2.
        copies: usize,
    },
    /// The file starts with the named image and goes on with other data: a
    /// dump that is too long.
    OverDump {
        /// The image at the start of the file.
        rom: &'static KnownRom,
        /// The number of bytes after the image.
        extra_bytes: usize,
    },
}

impl RomFault {
    /// The image of the table that the faulty file contains.
    pub fn rom(&self) -> &'static KnownRom {
        match *self {
            RomFault::ByteSwapped(rom)
            | RomFault::Repeated { rom, .. }
            | RomFault::OverDump { rom, .. } => rom,
        }
    }

    /// One sentence that explains the fault to a user.
    pub fn describe(&self) -> String {
        match *self {
            RomFault::ByteSwapped(rom) => {
                format!("This is {} with every pair of bytes swapped.", rom.name)
            }
            RomFault::Repeated { rom, copies } => format!(
                "This is {} repeated {copies} times; a correct file holds it once ({} bytes).",
                rom.name, rom.size
            ),
            RomFault::OverDump { rom, extra_bytes } => format!(
                "This starts with {} but is {extra_bytes} bytes too long; a correct file is {} bytes.",
                rom.name, rom.size
            ),
        }
    }
}

/// The result of examining one file.
#[derive(Debug, PartialEq, Eq)]
pub struct RomInfo {
    /// What the file is.
    pub kind: RomKind,
    /// The size of the file in bytes.
    pub size: usize,
    /// The CRC-32 of the whole file (the zip variant).
    pub crc32: u32,
    /// The SHA-1 of the whole file.
    pub sha1: [u8; 20],
    /// For an unrecognised file that is a faulty copy of a known image, the
    /// fault. `None` for every other file.
    pub fault: Option<RomFault>,
}

impl RomInfo {
    /// The SHA-1 of the file as 40 lower-case hexadecimal digits, for the
    /// report on an unrecognised file (requirement ROM-11).
    pub fn sha1_hex(&self) -> String {
        sha1_hex(&self.sha1)
    }

    /// The CRC-32 of the file as 8 upper-case hexadecimal digits.
    pub fn crc32_hex(&self) -> String {
        crc32_hex(self.crc32)
    }

    /// The table entry, if the file is a known image.
    pub fn known(&self) -> Option<&'static KnownRom> {
        match self.kind {
            RomKind::Known(rom) => Some(rom),
            _ => None,
        }
    }

    /// Whether the file is a known image that one of Ramona's machines uses.
    pub fn is_usable(&self) -> bool {
        self.known()
            .is_some_and(|rom| !rom.is_for_another_machine())
    }

    /// What Ramona says about the file, in the words of the ROM guide ("If
    /// Ramona does not recognise a file"): the plain name of a usable ROM,
    /// `ROM for another machine` followed by the name, `Encoded ROM`,
    /// `Unrecognised ROM` or `Not a ROM`.
    pub fn summary(&self) -> String {
        match self.kind {
            RomKind::Known(rom) if rom.is_for_another_machine() => {
                format!("ROM for another machine: {}", rom.name)
            }
            RomKind::Known(rom) => rom.name.to_owned(),
            RomKind::Encoded => "Encoded ROM".to_owned(),
            RomKind::Unrecognised => "Unrecognised ROM".to_owned(),
            RomKind::NotARom => "Not a ROM".to_owned(),
        }
    }
}

/// Examines the content of a file and says what it is.
///
/// The rules are given at the top of this crate's documentation. The file
/// name plays no part. The work is proportional to the size of `data`, which
/// is read a few times at most; nothing is decoded and nothing is kept.
pub fn identify(data: &[u8]) -> RomInfo {
    identify_with_table(data, known_roms())
}

/// Like [`identify`], with `table` in place of the built-in table.
///
/// This exists for tests. No real ROM may be in the repository, so a test
/// that wants to see a file recognised makes up images, builds a table from
/// their checksums and passes it here.
pub fn identify_with_table(data: &[u8], table: &'static [KnownRom]) -> RomInfo {
    let digest = sha1(data);
    let (kind, fault) = classify(data, &digest, table);
    RomInfo {
        kind,
        size: data.len(),
        crc32: crc32(data),
        sha1: digest,
        fault,
    }
}

/// The built-in table of known Kickstart images.
pub fn known_roms() -> &'static [KnownRom] {
    &table::KNOWN_ROMS
}

/// The entry of the built-in table with the identifier `id`.
pub fn find_by_id(id: &str) -> Option<&'static KnownRom> {
    known_roms().iter().find(|rom| rom.id == id)
}

/// The entry of the built-in table with the SHA-1 `digest`.
pub fn find_by_sha1(digest: &[u8; 20]) -> Option<&'static KnownRom> {
    known_roms().iter().find(|rom| rom.sha1 == *digest)
}

/// Applies the rules listed in the crate documentation. `digest` is the SHA-1
/// of `data`.
fn classify(
    data: &[u8],
    digest: &[u8; 20],
    table: &'static [KnownRom],
) -> (RomKind, Option<RomFault>) {
    // Rule 1: encoded ROMs. This comes first so that an encoded file is never
    // examined further.
    if data.starts_with(ENCODED_ROM_SIGNATURE) {
        return (RomKind::Encoded, None);
    }
    // Rule 2: known images.
    if let Some(rom) = lookup(table, data.len(), digest) {
        return (RomKind::Known(rom), None);
    }
    // (The AROS ROM would be recognised here: see the crate documentation.)
    // Rule 3: faulty copies of known images.
    if let Some(fault) = find_fault(data, table) {
        return (RomKind::Unrecognised, Some(fault));
    }
    // Rule 4: the size of a Kickstart image, and not blank.
    if is_rom_size(data.len()) && !is_blank(data) {
        return (RomKind::Unrecognised, None);
    }
    // Rule 5.
    (RomKind::NotARom, None)
}

/// Finds the image with the given size and SHA-1.
fn lookup(table: &'static [KnownRom], size: usize, digest: &[u8; 20]) -> Option<&'static KnownRom> {
    table
        .iter()
        .find(|rom| rom.size == size && rom.sha1 == *digest)
}

/// Whether `size` is one of the two sizes of Kickstart images.
fn is_rom_size(size: usize) -> bool {
    size == ROM_SIZE_256K || size == ROM_SIZE_512K
}

/// Whether every byte of `data` has the same value.
fn is_blank(data: &[u8]) -> bool {
    match data.split_first() {
        Some((first, rest)) => rest.iter().all(|byte| byte == first),
        None => true,
    }
}

/// Looks for a known image inside a file that is not itself known.
fn find_fault(data: &[u8], table: &'static [KnownRom]) -> Option<RomFault> {
    let len = data.len();

    // Swapped bytes: the file has the size of an image, and exchanging every
    // two neighbouring bytes gives a known image.
    if is_rom_size(len)
        && let Some(rom) = lookup(table, len, &sha1_of_swapped_pairs(data))
    {
        return Some(RomFault::ByteSwapped(rom));
    }

    // A known image at the start of a longer file. If the rest of the file is
    // that same image again and again, the image was repeated; otherwise the
    // dump is too long.
    for unit in [ROM_SIZE_256K, ROM_SIZE_512K] {
        if len <= unit {
            continue;
        }
        let (image, rest) = data.split_at(unit);
        let Some(rom) = lookup(table, unit, &sha1(image)) else {
            continue;
        };
        let repeated =
            len.is_multiple_of(unit) && rest.chunks_exact(unit).all(|copy| copy == image);
        return Some(if repeated {
            RomFault::Repeated {
                rom,
                copies: len / unit,
            }
        } else {
            RomFault::OverDump {
                rom,
                extra_bytes: len - unit,
            }
        });
    }
    None
}

/// The SHA-1 of `data` with every two neighbouring bytes exchanged. A last
/// byte without a partner stays where it is.
fn sha1_of_swapped_pairs(data: &[u8]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    let mut buffer = [0u8; 256];
    for chunk in data.chunks(buffer.len()) {
        let swapped = &mut buffer[..chunk.len()];
        swapped.copy_from_slice(chunk);
        for pair in swapped.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
        hasher.update(swapped);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests;
