//! Reading of ZIP archives, written from PKWARE's "APPNOTE.TXT - .ZIP File
//! Format Specification".
//!
//! Section numbers in the comments refer to that document. What is read:
//! the end of central directory record, the central directory, and files
//! that are stored (method 0) or deflated (method 8). What is recognised
//! and refused with a reason: ZIP64 archives, archives split over several
//! volumes, encrypted files and other compression methods.
//!
//! The archive is untrusted input. Every offset and size is checked against
//! the data before it is used, the number of entries is limited, and no
//! memory is reserved on the word of a size field.

use std::fmt;

use crate::crc32::crc32;
use crate::inflate::{InflateError, inflate, inflate_prefix};

// Record signatures (sections 4.3.7, 4.3.12, 4.3.16, 4.3.15 and 8.5.3).
const LOCAL_HEADER_SIGNATURE: [u8; 4] = *b"PK\x03\x04";
const CENTRAL_HEADER_SIGNATURE: [u8; 4] = *b"PK\x01\x02";
const END_RECORD_SIGNATURE: [u8; 4] = *b"PK\x05\x06";
const ZIP64_LOCATOR_SIGNATURE: [u8; 4] = *b"PK\x06\x07";
const SPLIT_ARCHIVE_SIGNATURE: [u8; 4] = *b"PK\x07\x08";

/// Sizes of the fixed parts of the records.
const LOCAL_HEADER_SIZE: usize = 30;
const CENTRAL_HEADER_SIZE: usize = 46;
const END_RECORD_SIZE: usize = 22;
const ZIP64_LOCATOR_SIZE: usize = 20;
/// The archive comment that may follow the end record is at most this long,
/// because its length is a 16-bit field (section 4.3.16).
const MAX_COMMENT_SIZE: usize = 0xFFFF;

/// General purpose flag bit 0: the file is encrypted (section 4.4.4).
const FLAG_ENCRYPTED: u16 = 0x0001;
/// General purpose flag bit 11: name and comment are UTF-8 (section 4.4.4 and
/// appendix D).
const FLAG_UTF8: u16 = 0x0800;

/// Compression method 0: the file is stored without compression.
pub const METHOD_STORED: u16 = 0;
/// Compression method 8: the file is deflated.
pub const METHOD_DEFLATED: u16 = 8;

/// Why a ZIP archive, or one file in it, could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipError {
    /// There is no end of central directory record: the data is not a ZIP
    /// archive, or its end is missing.
    NoEndRecord,
    /// The central directory lies outside the file, or an entry in it is
    /// malformed.
    BadDirectory,
    /// The archive uses the ZIP64 extensions.
    Zip64,
    /// The archive is one part of an archive split over several volumes.
    Split,
    /// The archive has more entries than the caller allows.
    TooManyEntries,
    /// The header in front of a file's data is missing or lies outside the
    /// archive, or the data does.
    BadLocalHeader,
    /// The file is encrypted.
    Encrypted,
    /// The file is compressed with a method other than "stored" and
    /// "deflated". The value is the method number of section 4.4.5.
    UnsupportedMethod(u16),
    /// The compressed data of the file is not valid.
    Inflate(InflateError),
    /// The size of the file's data is not the size the directory gives.
    Size,
    /// The CRC-32 of the file's data is not the one the directory gives.
    Checksum,
    /// The file is larger than the caller allows.
    TooLarge,
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::NoEndRecord => {
                f.write_str("the ZIP archive has no directory; its end may be missing")
            }
            ZipError::BadDirectory => f.write_str("the directory of the ZIP archive is damaged"),
            ZipError::Zip64 => f.write_str("the archive is in the ZIP64 format"),
            ZipError::Split => f.write_str("the archive is one part of a split ZIP archive"),
            ZipError::TooManyEntries => f.write_str("the ZIP archive has too many entries"),
            ZipError::BadLocalHeader => {
                f.write_str("the file's place in the ZIP archive is damaged")
            }
            ZipError::Encrypted => f.write_str("the file is encrypted"),
            ZipError::UnsupportedMethod(method) => {
                write!(
                    f,
                    "the file is compressed with the unsupported method {method}"
                )
            }
            ZipError::Inflate(error) => write!(f, "{error}"),
            ZipError::Size => f.write_str("the file's data has the wrong size"),
            ZipError::Checksum => f.write_str("the file's data fails its checksum"),
            ZipError::TooLarge => f.write_str("the file is larger than allowed"),
        }
    }
}

impl std::error::Error for ZipError {}

/// One entry of the central directory (section 4.3.12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    /// The path of the file inside the archive, with `/` between folders.
    /// See [`decode_name`] for the character set. The name is a label only:
    /// this crate never uses it as a path on a real file system.
    pub name: String,
    /// The general purpose bit flags.
    pub flags: u16,
    /// The compression method.
    pub method: u16,
    /// The CRC-32 of the uncompressed data.
    pub crc32: u32,
    /// The size of the data as it is in the archive.
    pub compressed_size: u32,
    /// The size of the data after decompression.
    pub uncompressed_size: u32,
    /// Where the local header of the file starts in the archive.
    pub header_offset: u32,
}

impl ZipEntry {
    /// Whether the entry is a folder: by convention its name ends with a
    /// slash and it has no data.
    pub fn is_directory(&self) -> bool {
        self.name.ends_with('/')
    }

    /// Whether the file is encrypted.
    pub fn is_encrypted(&self) -> bool {
        self.flags & FLAG_ENCRYPTED != 0
    }
}

/// A ZIP archive whose directory has been read.
#[derive(Debug)]
pub struct ZipArchive<'a> {
    data: &'a [u8],
    entries: Vec<ZipEntry>,
}

/// Whether `data` starts like a ZIP archive: with a local file header, with
/// the end record of an empty archive, or with the marker of a split archive.
pub fn is_zip(data: &[u8]) -> bool {
    data.starts_with(&LOCAL_HEADER_SIGNATURE)
        || data.starts_with(&END_RECORD_SIGNATURE)
        || data.starts_with(&SPLIT_ARCHIVE_SIGNATURE)
}

fn u16_at(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

impl<'a> ZipArchive<'a> {
    /// Reads the directory of the archive in `data`.
    ///
    /// An archive with more than `max_entries` entries is refused.
    pub fn open(data: &'a [u8], max_entries: usize) -> Result<Self, ZipError> {
        let end_offset = find_end_record(data).ok_or(ZipError::NoEndRecord)?;
        let end = &data[end_offset..end_offset + END_RECORD_SIZE];

        // The fields of the end record (section 4.3.16).
        let disk_number = u16_at(end, 4);
        let directory_disk = u16_at(end, 6);
        let entries_on_disk = u16_at(end, 8);
        let entry_count = u16_at(end, 10);
        let directory_size = u32_at(end, 12);
        let directory_offset = u32_at(end, 16);

        // ZIP64 (section 4.3.15): a locator record sits right before the end
        // record, and fields too small for their value hold all ones
        // (section 4.4.1.4).
        let has_locator = end_offset
            .checked_sub(ZIP64_LOCATOR_SIZE)
            .and_then(|start| data.get(start..end_offset))
            .is_some_and(|locator| locator.starts_with(&ZIP64_LOCATOR_SIGNATURE));
        if has_locator
            || entry_count == u16::MAX
            || entries_on_disk == u16::MAX
            || directory_size == u32::MAX
            || directory_offset == u32::MAX
        {
            return Err(ZipError::Zip64);
        }
        if disk_number != 0 || directory_disk != 0 || entries_on_disk != entry_count {
            return Err(ZipError::Split);
        }

        let entry_count = usize::from(entry_count);
        let directory_start = directory_offset as usize;
        let directory_end = directory_start
            .checked_add(directory_size as usize)
            .filter(|&end| end <= end_offset)
            .ok_or(ZipError::BadDirectory)?;
        let directory = &data[directory_start..directory_end];
        // Every entry takes at least its fixed part, so a count that the
        // directory cannot hold is a lie.
        if entry_count > directory.len() / CENTRAL_HEADER_SIZE {
            return Err(ZipError::BadDirectory);
        }
        if entry_count > max_entries {
            return Err(ZipError::TooManyEntries);
        }

        let mut entries = Vec::with_capacity(entry_count);
        let mut position = 0;
        for _ in 0..entry_count {
            let header = directory
                .get(position..)
                .and_then(|rest| rest.get(..CENTRAL_HEADER_SIZE))
                .ok_or(ZipError::BadDirectory)?;
            if !header.starts_with(&CENTRAL_HEADER_SIGNATURE) {
                return Err(ZipError::BadDirectory);
            }
            // The fields of a central directory header (section 4.3.12).
            let flags = u16_at(header, 8);
            let method = u16_at(header, 10);
            let crc32 = u32_at(header, 16);
            let compressed_size = u32_at(header, 20);
            let uncompressed_size = u32_at(header, 24);
            let name_length = usize::from(u16_at(header, 28));
            let extra_length = usize::from(u16_at(header, 30));
            let comment_length = usize::from(u16_at(header, 32));
            let first_disk = u16_at(header, 34);
            let header_offset = u32_at(header, 42);

            if compressed_size == u32::MAX
                || uncompressed_size == u32::MAX
                || header_offset == u32::MAX
            {
                return Err(ZipError::Zip64);
            }
            if first_disk != 0 {
                return Err(ZipError::Split);
            }

            let name_start = position + CENTRAL_HEADER_SIZE;
            let name = directory
                .get(name_start..name_start + name_length)
                .ok_or(ZipError::BadDirectory)?;
            position = name_start + name_length + extra_length + comment_length;
            if position > directory.len() {
                return Err(ZipError::BadDirectory);
            }

            entries.push(ZipEntry {
                name: decode_name(name, flags),
                flags,
                method,
                crc32,
                compressed_size,
                uncompressed_size,
                header_offset,
            });
        }
        Ok(ZipArchive { data, entries })
    }

    /// The entries of the archive, in the order of its directory.
    pub fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    /// The data of `entry` as it is in the archive: still compressed if the
    /// entry is.
    fn raw_data(&self, entry: &ZipEntry) -> Result<&'a [u8], ZipError> {
        if entry.is_encrypted() {
            return Err(ZipError::Encrypted);
        }
        // The local file header (section 4.3.7) repeats the name and may
        // carry extra fields of its own, so its two lengths are read from
        // the header itself. The sizes are taken from the directory: with a
        // data descriptor (section 4.3.9) the local header holds zeros.
        let header_start = entry.header_offset as usize;
        let header = self
            .data
            .get(header_start..)
            .and_then(|rest| rest.get(..LOCAL_HEADER_SIZE))
            .ok_or(ZipError::BadLocalHeader)?;
        if !header.starts_with(&LOCAL_HEADER_SIGNATURE) {
            return Err(ZipError::BadLocalHeader);
        }
        let name_length = usize::from(u16_at(header, 26));
        let extra_length = usize::from(u16_at(header, 28));
        header_start
            .checked_add(LOCAL_HEADER_SIZE + name_length + extra_length)
            .and_then(|data_start| self.data.get(data_start..))
            .and_then(|rest| rest.get(..entry.compressed_size as usize))
            .ok_or(ZipError::BadLocalHeader)
    }

    /// Reads the file `entry` describes and verifies its size and CRC-32.
    ///
    /// A file larger than `max_size` bytes is refused with
    /// [`ZipError::TooLarge`], without being decompressed if the directory
    /// already says so.
    pub fn read(&self, entry: &ZipEntry, max_size: usize) -> Result<Vec<u8>, ZipError> {
        let raw = self.raw_data(entry)?;
        let expected_size = entry.uncompressed_size as usize;
        let contents = match entry.method {
            METHOD_STORED => {
                if raw.len() != expected_size {
                    return Err(ZipError::Size);
                }
                if raw.len() > max_size {
                    return Err(ZipError::TooLarge);
                }
                raw.to_vec()
            }
            METHOD_DEFLATED => {
                if expected_size > max_size {
                    return Err(ZipError::TooLarge);
                }
                // The stated size is the limit for the decoder: data that
                // goes beyond it is wrong whatever else it holds.
                match inflate(raw, expected_size) {
                    Ok(inflated) => inflated.data,
                    Err(InflateError::OutputTooLarge) => return Err(ZipError::Size),
                    Err(error) => return Err(ZipError::Inflate(error)),
                }
            }
            other => return Err(ZipError::UnsupportedMethod(other)),
        };
        if contents.len() != expected_size {
            return Err(ZipError::Size);
        }
        if crc32(&contents) != entry.crc32 {
            return Err(ZipError::Checksum);
        }
        Ok(contents)
    }

    /// Reads at most the first `len` bytes of the file `entry` describes,
    /// without verifying anything beyond them. This is for looking at the
    /// signature of a file before deciding whether to read it.
    pub fn read_prefix(&self, entry: &ZipEntry, len: usize) -> Result<Vec<u8>, ZipError> {
        let raw = self.raw_data(entry)?;
        match entry.method {
            METHOD_STORED => Ok(raw[..raw.len().min(len)].to_vec()),
            METHOD_DEFLATED => inflate_prefix(raw, len).map_err(ZipError::Inflate),
            other => Err(ZipError::UnsupportedMethod(other)),
        }
    }
}

/// The characters 128 to 255 of IBM code page 437, which appendix D names as
/// the character set of names that are not UTF-8.
#[rustfmt::skip]
const CODE_PAGE_437: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{A0}',
];

/// Decodes the name of a file.
///
/// Appendix D knows two character sets: UTF-8 if [`FLAG_UTF8`] is set, and
/// IBM code page 437 if it is not. Many packers write UTF-8 and leave the flag
/// out, so a name that is valid UTF-8 is taken as that in any case: text in
/// the code page is hardly ever valid UTF-8 by chance, unless it is plain
/// ASCII, which is the same in both. In a name that has the flag and is not
/// valid, the wrong bytes become the Unicode replacement character.
fn decode_name(name: &[u8], flags: u16) -> String {
    match std::str::from_utf8(name) {
        Ok(name) => name.to_owned(),
        Err(_) if flags & FLAG_UTF8 != 0 => String::from_utf8_lossy(name).into_owned(),
        Err(_) => name
            .iter()
            .map(|&byte| match byte {
                0..=0x7F => char::from(byte),
                _ => CODE_PAGE_437[usize::from(byte - 0x80)],
            })
            .collect(),
    }
}

/// Finds the end of central directory record (section 4.3.16).
///
/// The record is at the very end of the archive, followed only by a comment
/// of up to 65,535 bytes. The search goes backwards from the end and takes
/// the first record whose comment length fits what follows it.
fn find_end_record(data: &[u8]) -> Option<usize> {
    let last_start = data.len().checked_sub(END_RECORD_SIZE)?;
    let first_start = last_start.saturating_sub(MAX_COMMENT_SIZE);
    (first_start..=last_start).rev().find(|&start| {
        data[start..].starts_with(&END_RECORD_SIGNATURE) && {
            let comment_length = usize::from(u16_at(data, start + 20));
            start + END_RECORD_SIZE + comment_length <= data.len()
        }
    })
}
