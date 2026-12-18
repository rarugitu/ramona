//! Identification of Kickstart ROM image files.
//!
//! A ROM is recognised by its content, never by its file name (requirement
//! ROM-3 in `docs/PRD.md`): the SHA-1 checksum of the file is looked up in a
//! built-in table. The table data comes from Cloanto's published list of
//! Kickstart versions, as recorded in `docs/rom-guide.md`.
//!
//! No ROM image is part of this repository, and none may be added.

/// A machine preset of Ramona that a Kickstart can serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    A500,
    A500Plus,
    A1200,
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
    /// Revision as Cloanto's list writes it, for example `34.005`.
    pub revision: &'static str,
    /// Size of the plain image in bytes.
    pub size: usize,
    pub crc32: u32,
    pub sha1: [u8; 20],
    /// The Ramona machine presets this ROM serves. Empty for a valid Kickstart
    /// of a model that Ramona does not emulate.
    pub machines: &'static [Machine],
    /// The name of the file in Amiga Forever's `Shared/rom` folder, if known.
    pub amiga_forever_file: Option<&'static str>,
}

/// What a file turned out to be.
#[derive(Debug, PartialEq, Eq)]
pub enum RomKind {
    /// A Kickstart image from the built-in table.
    Known(&'static KnownRom),
    /// An encoded Amiga Forever ROM (it starts with `AMIROMTYPE1`). Ramona does
    /// not decode encoded ROMs and does not use them (decision D26).
    Encoded,
    /// The size fits a ROM, but the checksum is not in the table.
    Unrecognised,
    /// Wrong size or content.
    NotARom,
}

/// The result of examining one file.
#[derive(Debug, PartialEq, Eq)]
pub struct RomInfo {
    pub kind: RomKind,
    pub size: usize,
    pub crc32: u32,
    pub sha1: [u8; 20],
}

/// Examines the content of a file and says what it is.
pub fn identify(data: &[u8]) -> RomInfo {
    let _ = data;
    todo!("implemented by the ROM identification work")
}

/// The built-in table of known Kickstart images.
pub fn known_roms() -> &'static [KnownRom] {
    &[]
}
