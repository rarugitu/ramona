//! A formatted, empty AmigaDOS disk, for games that save on a disk of their
//! own (requirement DISK-6).
//!
//! # Sources
//!
//! *Amiga Disk Drives Inside and Out* (Abacus, 1989), called "the book"
//! below, where it describes the layout in words and tables: section 6.2.1
//! "The boot block", 6.2.3 "The root block", 6.2.8 "The calculation of the
//! checksum", 6.3 "Connections between the blocks" and 6.5 "The bitmap".
//! For the checksum of the boot block and the epoch of dates also the
//! *Amiga ROM Kernel Reference Manual: Devices* (third edition), called RKM:
//! appendix C "Floppy Boot Process and Physical Layout", and the chapter
//! "Timer Device" ("midnight, January 1, 1978").
//!
//! A block is 512 bytes, 128 longwords, the highest byte of each first.
//!
//! # The disk
//!
//! | Block | What |
//! |------:|------|
//! | 0, 1 | the boot block |
//! | 880 | the root block |
//! | 881 | the bitmap |
//! | others | free, all zeros |
//!
//! **Boot block.** "Longword 1: the ASCII identification of the disk
//! terminated with null": `DOS\0`, the file system that the book describes.
//! "Longword 2: the checksum." "Longword 3: a pointer to the root block
//! (normally $370 = 880)." "To allow the disk to start, certain data must be
//! written into it by using the Install command": this disk is a data disk,
//! so there is no boot program and the checksum is not the one that starts a
//! disk.
//!
//! **Root block.** Longwords counted from the start, and from the end as
//! `size - n` with a size of 128:
//!
//! | Longword | Contents |
//! |---------:|----------|
//! | 0 | type, `T.SHORT` = 2 |
//! | 1, 2 | "always 0" |
//! | 3 | size of the hash table, size - 56 = 72 |
//! | 4 | "always 0" |
//! | 5 | checksum: the sum of all longwords is 0 |
//! | 6 to 77 | hash table: pointers to files and directories; none here |
//! | size - 50 | "<>0: bitmap is valid" |
//! | size - 49 on | pointers to bitmap blocks: "only the first is occupied" |
//! | size - 23 to size - 21 | last write access: day, minutes, ticks |
//! | size - 20 on | the name as a BCPL string, at most 30 characters |
//! | size - 7 to size - 5 | creation date: day, minutes, ticks |
//! | size - 4 to size - 2 | "always 0" |
//! | size - 1 | secondary type, `ST.ROOT` = 1 |
//!
//! **Bitmap.** "Every bit represents a block. If a bit is set, the block is
//! available." "The bitmap starts at the second longword, since the first
//! longword is a checksum for the block. The lowest bit of the second
//! longword represents the second block": block 2, because "the two boot
//! blocks are always occupied" and "do not even appear". The checksum is
//! calculated as for the other blocks (6.5: it "differs only by the position
//! where it is entered into the block").
//!
//! # What the sources leave open
//!
//! Each is marked `UNDOCUMENTED:` in the code: the place of the bitmap
//! block, the value that says that the bitmap is valid, the bits of the
//! bitmap after the last block of the disk, the checksum in the boot block
//! of a disk that does not start, and the longwords of the root block that
//! the table of the book does not list.

use std::error::Error;
use std::fmt;

use crate::adf::{ADF_SIZE, BLOCKS, SECTOR_SIZE};
use crate::amigados::ROOT_BLOCK;

/// The longwords of a block: the "size" of the tables in the book.
const SIZE: usize = SECTOR_SIZE / 4;

/// The block with the bitmap.
///
/// UNDOCUMENTED: the root block points to it, so it can be anywhere, and the
/// book does not say where a formatted disk has it. Here it is the block
/// after the root block, where the head is already.
const BITMAP_BLOCK: usize = ROOT_BLOCK + 1;

/// The first block that has a bit in the bitmap.
const FIRST_MAPPED_BLOCK: usize = 2;

/// The value that says that the bitmap is valid.
///
/// UNDOCUMENTED: the book says only "<>0". All bits set is different from 0
/// for a program that looks at any part of it.
const BITMAP_VALID: u32 = 0xFFFF_FFFF;

/// The longest name of a volume.
const MAX_NAME_LENGTH: usize = 30;

/// Ticks per second: "the 1/50 seconds elapsed in this minute" (the book,
/// `DateStamp`).
const TICKS_PER_SECOND: u32 = 50;

/// A date and time as AmigaDOS keeps it.
///
/// The crate never asks a clock: the caller passes the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DiskDate {
    days: u32,
    minutes: u32,
    ticks: u32,
}

impl DiskDate {
    /// The date from `seconds` since the start of 1 January 1978, the epoch
    /// of the Amiga, in the local time of the user: an Amiga knows no time
    /// zones. "The number of days passed since January 1978, the number of
    /// minutes passed since midnight, and the 1/50 seconds elapsed in this
    /// minute", which is always a whole number of seconds.
    #[must_use]
    pub const fn from_amiga_seconds(seconds: u32) -> DiskDate {
        DiskDate {
            days: seconds / 86_400,
            minutes: seconds % 86_400 / 60,
            ticks: seconds % 60 * TICKS_PER_SECOND,
        }
    }

    /// The date from `seconds` since the start of 1 January 1970, as most
    /// hosts count them, **shifted to local time** by the caller. What is
    /// before 1978 becomes the first moment of 1978, and what is too late
    /// for a count of 32 bits (in 2114) the last moment it can hold.
    #[must_use]
    pub const fn from_unix_seconds(seconds: i64) -> DiskDate {
        // Eight years, two of them leap years (1972 and 1976).
        const EPOCH: i64 = (8 * 365 + 2) * 86_400;
        let since = seconds.saturating_sub(EPOCH);
        DiskDate::from_amiga_seconds(if since < 0 {
            0
        } else if since > u32::MAX as i64 {
            u32::MAX
        } else {
            since as u32
        })
    }

    /// Days since 1 January 1978.
    #[must_use]
    pub const fn days(self) -> u32 {
        self.days
    }

    /// Minutes since midnight.
    #[must_use]
    pub const fn minutes(self) -> u32 {
        self.minutes
    }

    /// Fiftieths of a second in the minute.
    #[must_use]
    pub const fn ticks(self) -> u32 {
        self.ticks
    }
}

/// Why a text cannot be the name of a disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeNameError {
    /// The name has no characters.
    Empty,
    /// The name has more than 30 characters.
    TooLong {
        /// How many it has.
        length: usize,
    },
    /// The name has a character that a name on an Amiga cannot have: one
    /// that is not in ISO 8859-1, a control character, or one of `:`, `/`,
    /// `#` and `?`, which "have special significance in AmigaDOS" (the book,
    /// section 4.2).
    Character(char),
}

impl fmt::Display for VolumeNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VolumeNameError::Empty => write!(f, "the disk has no name"),
            VolumeNameError::TooLong { length } => write!(
                f,
                "the name of the disk has {length} characters, and {MAX_NAME_LENGTH} is the most"
            ),
            VolumeNameError::Character(character) => {
                write!(f, "the name of a disk cannot contain {character:?}")
            }
        }
    }
}

impl Error for VolumeNameError {}

/// Makes an empty, formatted 880 KB AmigaDOS data disk with the name `name`,
/// formatted at `created`, and returns it as a plain disk image of
/// [`ADF_SIZE`] bytes. The same arguments always give the same bytes. See
/// the [module documentation](self) for the layout and its sources.
///
/// The disk has the original file system (`DOS\0`), which every version of
/// the operating system reads, and does not start a computer.
///
/// # Errors
///
/// Returns a [`VolumeNameError`] if `name` cannot be the name of a disk.
pub fn blank_data_disk(name: &str, created: DiskDate) -> Result<Vec<u8>, VolumeNameError> {
    let name = encode_name(name)?;
    let mut disk = vec![0; ADF_SIZE];

    let mut boot = [0u32; SIZE];
    boot[0] = u32::from_be_bytes(*b"DOS\0");
    // UNDOCUMENTED: the checksum of a disk that does not start. The RKM
    // says what makes it correct (a sum of $FFFFFFFF with the carries added
    // back in); 0 is not correct here, so the disk is never taken for one
    // with a boot program.
    boot[1] = 0;
    boot[2] = ROOT_BLOCK as u32;
    put_block(&mut disk, 0, &boot);

    let mut root = [0u32; SIZE];
    root[0] = 2; // T.SHORT
    root[3] = (SIZE - 56) as u32;
    root[SIZE - 50] = BITMAP_VALID;
    root[SIZE - 49] = BITMAP_BLOCK as u32;
    // "AmigaDOS also makes a note here of the last time the disk was
    // written": that was when it was formatted.
    for date in [SIZE - 23, SIZE - 7] {
        root[date] = created.days;
        root[date + 1] = created.minutes;
        root[date + 2] = created.ticks;
    }
    for (index, &byte) in name.iter().enumerate() {
        root[SIZE - 20 + index / 4] |= u32::from(byte) << (24 - 8 * (index % 4));
    }
    root[SIZE - 1] = 1; // ST.ROOT
    // UNDOCUMENTED: the longwords between the end of the name and size - 7
    // are not in the table of the book. They stay 0.
    root[5] = checksum(&root);
    put_block(&mut disk, ROOT_BLOCK, &root);

    // UNDOCUMENTED: the bits after the one of the last block. They stay 0,
    // which says "occupied": there is nothing there to be given to a file.
    let mut bitmap = [0u32; SIZE];
    for block in FIRST_MAPPED_BLOCK..BLOCKS {
        if block != ROOT_BLOCK && block != BITMAP_BLOCK {
            let bit = block - FIRST_MAPPED_BLOCK;
            bitmap[1 + bit / 32] |= 1 << (bit % 32);
        }
    }
    bitmap[0] = checksum(&bitmap);
    put_block(&mut disk, BITMAP_BLOCK, &bitmap);

    Ok(disk)
}

/// The name as a BCPL string: a byte with the length, then the characters
/// in ISO 8859-1.
fn encode_name(name: &str) -> Result<Vec<u8>, VolumeNameError> {
    let length = name.chars().count();
    if length == 0 {
        return Err(VolumeNameError::Empty);
    }
    if length > MAX_NAME_LENGTH {
        return Err(VolumeNameError::TooLong { length });
    }
    let mut bytes = vec![length as u8];
    for character in name.chars() {
        match u8::try_from(character) {
            Ok(byte) if !character.is_control() && !":/#?".contains(character) => bytes.push(byte),
            _ => return Err(VolumeNameError::Character(character)),
        }
    }
    Ok(bytes)
}

/// The value that makes the sum of all longwords of `block` 0, if the place
/// for it is still 0.
fn checksum(block: &[u32; SIZE]) -> u32 {
    block
        .iter()
        .fold(0u32, |sum, longword| sum.wrapping_sub(*longword))
}

/// Writes `block` to the disk as block number `number`.
fn put_block(disk: &mut [u8], number: usize, block: &[u32; SIZE]) {
    let bytes = &mut disk[number * SECTOR_SIZE..(number + 1) * SECTOR_SIZE];
    for (place, longword) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(block) {
        *place = longword.to_be_bytes();
    }
}
