//! A little knowledge of what is on a disk, for the game library: the boot
//! block, and the volume name of an AmigaDOS disk. Nothing is ever written.
//!
//! Many game disks are not AmigaDOS disks at all: they carry their own
//! loader and their own layout. For those, only the boot block says anything.
//!
//! # Sources
//!
//! Boot block:
//!
//! - *Amiga ROM Kernel Reference Manual: Devices* (third edition), appendix C
//!   "Floppy Boot Process and Physical Layout": the first two sectors of a
//!   floppy hold the boot information; they begin with three longwords, the
//!   disk type, a checksum and a third that the system reserves; the type has
//!   to be the DOS type and the checksum correct, "an additive carry
//!   wraparound sum of 0xffffffff"; execution starts at byte 12.
//! - The same manual, chapter "Expansion", "BootBlock Booting": the boot
//!   blocks have to "start with the three characters DOS and pass the
//!   longword checksum (with carry wraparound)".
//! - Wikipedia, "Amiga Fast File System": the fourth byte of the type tells
//!   the variants of the file system apart, `DOS\0` to `DOS\7`.
//!
//! Root block:
//!
//! - *AmigaDOS Technical Reference Manual* (Commodore-Amiga, 1985), section
//!   1.1.1 "Root Block" with figure 1-A, and *The AmigaDOS Manual* (third
//!   edition, Bantam, 1991), chapter 9 with figures 9-A and 9-B: a block is
//!   a row of 32-bit words; word 0 is the type `T.SHORT`, the last word is
//!   the secondary type `ST.ROOT`, word 5 is a checksum chosen so that "the
//!   sum (ignoring overflow) of all the words in the block is zero", and the
//!   word 20 from the end starts the volume name, "a BCPL string of <= 30
//!   characters". The third edition gives the values: `T.SHORT` is 2 and
//!   `ST.ROOT` is 1, and it defines a BCPL string as a length byte followed
//!   by the characters.
//! - *Amiga Disk Drives Inside and Out* (Abacus, 1988), chapter 6.2: the
//!   root block "is located in cylinder 40, upper side sector zero. This is
//!   block 880".

use crate::adf::{Adf, SECTOR_SIZE};

/// The boot block is the first two sectors of the disk.
pub const BOOT_BLOCK_SIZE: usize = 2 * SECTOR_SIZE;
/// The block number of the root block on a double-density disk.
pub const ROOT_BLOCK: usize = 880;

/// The primary type of a root block, `T.SHORT`.
const TYPE_SHORT: u32 = 2;
/// The secondary type of a root block, `ST.ROOT`.
const SECONDARY_TYPE_ROOT: u32 = 1;
/// The byte at which the volume name starts: 20 words before the end.
const NAME_OFFSET: usize = SECTOR_SIZE - 20 * 4;
/// The longest volume name.
const MAX_NAME_LENGTH: usize = 30;

/// The variant of the AmigaDOS file system that a disk says it has, from the
/// fourth byte of its boot block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSystem {
    /// `DOS\0`: the original file system (OFS).
    Ofs,
    /// `DOS\1`: the Fast File System (FFS).
    Ffs,
    /// `DOS\2`: OFS in international mode.
    OfsInternational,
    /// `DOS\3`: FFS in international mode.
    FfsInternational,
    /// `DOS\4`: OFS with a directory cache.
    OfsDirectoryCache,
    /// `DOS\5`: FFS with a directory cache.
    FfsDirectoryCache,
    /// `DOS\6`: OFS with long file names.
    OfsLongNames,
    /// `DOS\7`: FFS with long file names.
    FfsLongNames,
}

impl FileSystem {
    /// The file system for the fourth byte of a `DOS` boot block.
    pub fn from_flags(flags: u8) -> Option<FileSystem> {
        Some(match flags {
            0 => FileSystem::Ofs,
            1 => FileSystem::Ffs,
            2 => FileSystem::OfsInternational,
            3 => FileSystem::FfsInternational,
            4 => FileSystem::OfsDirectoryCache,
            5 => FileSystem::FfsDirectoryCache,
            6 => FileSystem::OfsLongNames,
            7 => FileSystem::FfsLongNames,
            _ => return None,
        })
    }

    /// A short name for the user interface, for example `OFS` or
    /// `FFS, international`.
    pub fn name(self) -> &'static str {
        match self {
            FileSystem::Ofs => "OFS",
            FileSystem::Ffs => "FFS",
            FileSystem::OfsInternational => "OFS, international",
            FileSystem::FfsInternational => "FFS, international",
            FileSystem::OfsDirectoryCache => "OFS, directory cache",
            FileSystem::FfsDirectoryCache => "FFS, directory cache",
            FileSystem::OfsLongNames => "OFS, long names",
            FileSystem::FfsLongNames => "FFS, long names",
        }
    }
}

/// What the first four bytes of a disk say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootBlockKind {
    /// The disk starts with the characters `DOS`. `flags` is the byte that
    /// follows them.
    Dos {
        /// The fourth byte of the disk.
        flags: u8,
    },
    /// The disk starts with something else. The operating system does not
    /// take it for one of its own disks.
    Other,
}

/// What the boot block of a disk says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootBlock {
    /// The type of the disk.
    pub kind: BootBlockKind,
    /// Whether the checksum over the two sectors is correct.
    pub checksum_valid: bool,
}

impl BootBlock {
    /// Reads the boot block from the first two sectors of `image`. Returns
    /// `None` if `image` is shorter than that.
    pub fn read(image: &[u8]) -> Option<BootBlock> {
        let block = image.get(..BOOT_BLOCK_SIZE)?;
        let kind = if block.starts_with(b"DOS") {
            BootBlockKind::Dos { flags: block[3] }
        } else {
            BootBlockKind::Other
        };
        Some(BootBlock {
            kind,
            checksum_valid: boot_block_sum(block) == u32::MAX,
        })
    }

    /// The file system the disk says it has, if it is a DOS disk with a
    /// known variant.
    pub fn file_system(&self) -> Option<FileSystem> {
        match self.kind {
            BootBlockKind::Dos { flags } => FileSystem::from_flags(flags),
            BootBlockKind::Other => None,
        }
    }

    /// Whether Kickstart would start this disk: the type is DOS and the
    /// checksum is correct. This says nothing about what the boot code does.
    pub fn is_bootable(&self) -> bool {
        matches!(self.kind, BootBlockKind::Dos { .. }) && self.checksum_valid
    }
}

/// The sum of the big-endian 32-bit words of `block`, where a carry out of
/// the top is added back in at the bottom. A correct boot block sums to
/// `0xFFFFFFFF`.
fn boot_block_sum(block: &[u8]) -> u32 {
    let mut sum = 0u32;
    for word in block.as_chunks::<4>().0 {
        let (next, carry) = sum.overflowing_add(u32::from_be_bytes(*word));
        sum = next.wrapping_add(u32::from(carry));
    }
    sum
}

/// What is known about the content of a disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    /// The boot block.
    pub boot: BootBlock,
    /// The volume name, if the disk is an AmigaDOS disk with a valid root
    /// block. See [`volume_name`].
    pub volume_name: Option<String>,
}

/// Looks at a standard double-density disk image. Returns `None` if `image`
/// is not one.
pub fn disk_info(image: &[u8]) -> Option<DiskInfo> {
    let adf = Adf::new(image)?;
    Some(DiskInfo {
        boot: BootBlock::read(image)?,
        volume_name: volume_name(&adf),
    })
}

/// Reads the volume name of an AmigaDOS disk from its root block.
///
/// The answer is `None` unless all of this holds:
///
/// - the boot block starts with `DOS` and names one of the six variants
///   `DOS\0` to `DOS\5`, the ones whose layout the AmigaDOS manuals describe
///   (the boot block's checksum does not matter: a data disk need not boot);
/// - block 880 has the type and the secondary type of a root block, and its
///   checksum is correct;
/// - the name is 1 to 30 characters long.
///
/// The name is read as ISO 8859-1, the character set of the Amiga. Control
/// characters are replaced by the Unicode replacement character, so the
/// result is safe to show.
pub fn volume_name(adf: &Adf<'_>) -> Option<String> {
    let boot = BootBlock::read(adf.as_bytes())?;
    match boot.file_system()? {
        FileSystem::Ofs
        | FileSystem::Ffs
        | FileSystem::OfsInternational
        | FileSystem::FfsInternational
        | FileSystem::OfsDirectoryCache
        | FileSystem::FfsDirectoryCache => {}
        // The long-name variants came later; the manuals used here do not
        // describe their blocks.
        FileSystem::OfsLongNames | FileSystem::FfsLongNames => return None,
    }

    let root = adf.block(ROOT_BLOCK)?;
    let (words, _) = root.as_chunks::<4>();
    let word = |index: usize| u32::from_be_bytes(words[index]);
    if word(0) != TYPE_SHORT || word(words.len() - 1) != SECONDARY_TYPE_ROOT {
        return None;
    }
    let sum = words.iter().fold(0u32, |sum, word| {
        sum.wrapping_add(u32::from_be_bytes(*word))
    });
    if sum != 0 {
        return None;
    }

    // A BCPL string: one byte with the length, then the characters.
    let length = usize::from(root[NAME_OFFSET]);
    if length == 0 || length > MAX_NAME_LENGTH {
        return None;
    }
    let characters = &root[NAME_OFFSET + 1..NAME_OFFSET + 1 + length];
    Some(
        characters
            .iter()
            .map(|&byte| {
                let character = char::from(byte);
                if character.is_control() {
                    char::REPLACEMENT_CHARACTER
                } else {
                    character
                }
            })
            .collect(),
    )
}
