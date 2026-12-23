//! Reading of gzip files, written from RFC 1952.
//!
//! An ADZ file is an ADF compressed with gzip. Section numbers in the
//! comments refer to RFC 1952.

use std::fmt;

use crate::crc32::crc32;
use crate::inflate::{InflateError, inflate};

/// The two bytes every gzip member starts with (section 2.3.1).
pub const GZIP_MAGIC: [u8; 2] = [0x1F, 0x8B];

/// The only compression method the format defines: DEFLATE.
const METHOD_DEFLATE: u8 = 8;

// The bits of the flags byte (section 2.3.1).
const FLAG_HEADER_CRC: u8 = 0x02;
const FLAG_EXTRA: u8 = 0x04;
const FLAG_NAME: u8 = 0x08;
const FLAG_COMMENT: u8 = 0x10;
const FLAGS_RESERVED: u8 = 0xE0;

/// The fixed part of a member header: magic, method, flags, time, extra
/// flags and operating system.
const FIXED_HEADER_SIZE: usize = 10;
/// The trailer of a member: CRC-32 and size of the uncompressed data.
const TRAILER_SIZE: usize = 8;

/// The most members that a file may have. Almost every file has one. Packers
/// that work on several parts at once make one for each part of 64 KB or
/// more, which gives a disk image about fourteen.
pub const MAX_MEMBERS: usize = 64;

/// Why a gzip file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GzipError {
    /// The data does not start with the gzip magic bytes.
    NotGzip,
    /// The file ends inside a header or before the trailer.
    Truncated,
    /// The compression method is not DEFLATE.
    UnsupportedMethod(u8),
    /// A reserved flag bit is set, which the RFC says must not be accepted.
    ReservedFlags,
    /// The checksum of the header (the optional CRC16) is wrong.
    HeaderChecksum,
    /// The compressed data is not valid.
    Inflate(InflateError),
    /// The CRC-32 of the decompressed data is not the one in the trailer.
    Checksum,
    /// The size of the decompressed data is not the one in the trailer.
    Size,
    /// The decompressed data would be larger than the caller allows.
    TooLarge,
    /// The file has more than [`MAX_MEMBERS`] members.
    TooManyMembers,
}

impl fmt::Display for GzipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GzipError::NotGzip => f.write_str("this is not a gzip file"),
            GzipError::Truncated => f.write_str("the gzip file is cut short"),
            GzipError::UnsupportedMethod(method) => {
                write!(
                    f,
                    "the gzip file uses the unknown compression method {method}"
                )
            }
            GzipError::ReservedFlags => f.write_str("the gzip file has unknown flags set"),
            GzipError::HeaderChecksum => f.write_str("the gzip header fails its checksum"),
            GzipError::Inflate(error) => write!(f, "{error}"),
            GzipError::Checksum => f.write_str("the decompressed data fails its checksum"),
            GzipError::Size => f.write_str("the decompressed data has the wrong size"),
            GzipError::TooLarge => f.write_str("the decompressed data is larger than allowed"),
            GzipError::TooManyMembers => f.write_str("the gzip file has too many parts"),
        }
    }
}

impl std::error::Error for GzipError {}

/// A gzip file that was read successfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gunzipped {
    /// The decompressed data of all members, one after another.
    pub data: Vec<u8>,
    /// The original file name stored in the first member, if there is one.
    /// The RFC defines it as ISO 8859-1 text.
    pub original_name: Option<String>,
    /// The number of members. A gzip file is a series of members
    /// (section 2.2); almost every file has exactly one.
    pub members: usize,
    /// The number of bytes after the last member that are not a member.
    /// They are ignored.
    pub trailing_bytes: usize,
}

/// Whether `data` starts like a gzip file.
pub fn is_gzip(data: &[u8]) -> bool {
    data.starts_with(&GZIP_MAGIC)
}

/// Decompresses a gzip file.
///
/// The decompressed data may be up to `max_output` bytes long in total; a
/// file that would give more is refused with [`GzipError::TooLarge`]. The
/// CRC-32 and the size in the trailer of every member are verified. A file
/// of more than [`MAX_MEMBERS`] members is refused: a member may be empty, so
/// their number would not be limited by `max_output`.
pub fn gunzip(input: &[u8], max_output: usize) -> Result<Gunzipped, GzipError> {
    if !is_gzip(input) {
        return Err(GzipError::NotGzip);
    }
    let mut data = Vec::new();
    let mut original_name = None;
    let mut members = 0;
    let mut rest = input;
    // A file is a series of members (section 2.2). What follows the last
    // member without being one, such as padding, is left alone.
    while is_gzip(rest) {
        if members == MAX_MEMBERS {
            return Err(GzipError::TooManyMembers);
        }
        let member = read_member(rest, max_output - data.len())?;
        if members == 0 {
            // The first member decides the name, and its data is taken over
            // as it is: the usual case costs no copy.
            original_name = member.original_name;
            data = member.data;
        } else {
            data.extend_from_slice(&member.data);
        }
        members += 1;
        rest = rest.get(member.size..).ok_or(GzipError::Truncated)?;
    }
    Ok(Gunzipped {
        data,
        original_name,
        members,
        trailing_bytes: rest.len(),
    })
}

/// One member of a gzip file.
struct Member {
    data: Vec<u8>,
    original_name: Option<String>,
    /// The number of input bytes the member occupies.
    size: usize,
}

/// Reads the member at the start of `input` (section 2.3).
fn read_member(input: &[u8], max_output: usize) -> Result<Member, GzipError> {
    let header = input.get(..FIXED_HEADER_SIZE).ok_or(GzipError::Truncated)?;
    if header[..2] != GZIP_MAGIC {
        return Err(GzipError::NotGzip);
    }
    let method = header[2];
    if method != METHOD_DEFLATE {
        return Err(GzipError::UnsupportedMethod(method));
    }
    let flags = header[3];
    if flags & FLAGS_RESERVED != 0 {
        return Err(GzipError::ReservedFlags);
    }
    // Bytes 4 to 9 are the modification time, the extra flags and the
    // operating system. None of them matters for reading the data.

    let mut position = FIXED_HEADER_SIZE;
    if flags & FLAG_EXTRA != 0 {
        let length = input
            .get(position..position + 2)
            .ok_or(GzipError::Truncated)?;
        let length = usize::from(u16::from_le_bytes([length[0], length[1]]));
        position += 2 + length;
        if position > input.len() {
            return Err(GzipError::Truncated);
        }
    }
    let mut original_name = None;
    if flags & FLAG_NAME != 0 {
        let name = read_zero_terminated(input, &mut position)?;
        // ISO 8859-1: every byte is the character with the same number.
        original_name = Some(name.iter().map(|&byte| char::from(byte)).collect());
    }
    if flags & FLAG_COMMENT != 0 {
        read_zero_terminated(input, &mut position)?;
    }
    if flags & FLAG_HEADER_CRC != 0 {
        // The CRC16 is the lower half of the CRC-32 of the header so far.
        let stored = input
            .get(position..position + 2)
            .ok_or(GzipError::Truncated)?;
        let stored = u16::from_le_bytes([stored[0], stored[1]]);
        if crc32(&input[..position]) as u16 != stored {
            return Err(GzipError::HeaderChecksum);
        }
        position += 2;
    }

    let compressed = input.get(position..).ok_or(GzipError::Truncated)?;
    let inflated = inflate(compressed, max_output).map_err(|error| match error {
        InflateError::OutputTooLarge => GzipError::TooLarge,
        InflateError::UnexpectedEnd => GzipError::Truncated,
        other => GzipError::Inflate(other),
    })?;
    position += inflated.consumed;

    let trailer = input
        .get(position..)
        .and_then(|rest| rest.get(..TRAILER_SIZE))
        .ok_or(GzipError::Truncated)?;
    let stored_crc = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let stored_size = u32::from_le_bytes([trailer[4], trailer[5], trailer[6], trailer[7]]);
    // The size is stored modulo 2^32 (section 2.3.1).
    if stored_size != inflated.data.len() as u32 {
        return Err(GzipError::Size);
    }
    if stored_crc != crc32(&inflated.data) {
        return Err(GzipError::Checksum);
    }
    Ok(Member {
        data: inflated.data,
        original_name,
        size: position + TRAILER_SIZE,
    })
}

/// Reads bytes up to a zero byte, and moves `position` past that zero.
fn read_zero_terminated<'a>(input: &'a [u8], position: &mut usize) -> Result<&'a [u8], GzipError> {
    let rest = input.get(*position..).ok_or(GzipError::Truncated)?;
    let length = rest
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(GzipError::Truncated)?;
    *position += length + 1;
    Ok(&rest[..length])
}
