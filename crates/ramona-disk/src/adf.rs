//! Plain floppy disk images (ADF).
//!
//! An ADF file is the data of a disk as the Amiga's operating system reads
//! it, one track after another, with nothing added: no header and no
//! checksums of its own.
//!
//! Sources for the numbers and the layout:
//!
//! - *Amiga ROM Kernel Reference Manual: Devices* (third edition), chapter
//!   "Trackdisk Device", section "About Amiga Floppy Disks": a standard
//!   3.5 inch disk has tracks of 11 sectors of 512 usable bytes, 2 tracks
//!   per cylinder and 80 cylinders, which gives 880 KB. The same chapter
//!   defines how the operating system addresses the disk: by the byte offset
//!   from its start, where a track begins at its track number times the
//!   bytes per track. "Think tracks, not cylinders."
//! - The same manual, appendix C "Floppy Boot Process and Physical Layout":
//!   a track holds "11 or 22 sectors of data"; 22 is a high-density disk.
//! - *Amiga Disk Drives Inside and Out* (Abacus, 1989), on the structure of
//!   a disk: 80 cylinders x 2 tracks x 11 sectors x 512 bytes are 901,120
//!   bytes; a block is a sector, and the blocks of a disk are "numbered
//!   sequentially from 0 to 1,759", first the 11 of one side, then the 11 of
//!   the other, cylinder after cylinder.
//!
//! This module deliberately speaks of track numbers 0 to 159, as the
//! operating system does. Which head reads the even-numbered tracks is a
//! matter for the drive emulation and is not decided here.

/// The size of a sector, and of an AmigaDOS block, in bytes.
pub const SECTOR_SIZE: usize = 512;
/// The number of sectors on a track of a double-density disk.
pub const SECTORS_PER_TRACK: usize = 11;
/// The number of cylinders of a standard disk.
pub const CYLINDERS: usize = 80;
/// The number of tracks per cylinder: one for each head.
pub const HEADS: usize = 2;
/// The number of tracks of a standard disk.
pub const TRACKS: usize = CYLINDERS * HEADS;
/// The size of one track of a double-density disk in bytes.
pub const TRACK_SIZE: usize = SECTORS_PER_TRACK * SECTOR_SIZE;
/// The number of blocks of a double-density disk.
pub const BLOCKS: usize = TRACKS * SECTORS_PER_TRACK;
/// The size of a standard double-density disk image: 901,120 bytes.
pub const ADF_SIZE: usize = TRACKS * TRACK_SIZE;
/// The size of a high-density disk image, with 22 sectors per track:
/// 1,802,240 bytes.
pub const ADF_HD_SIZE: usize = 2 * ADF_SIZE;

/// What the size of a file says about it as a disk image.
///
/// The rule is strict on purpose (requirement DISK-1 speaks of standard
/// double-density images): only a file of exactly [`ADF_SIZE`] bytes is a
/// disk image that Ramona uses. Every other size is named here so that the
/// import can say why a file was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeClass {
    /// No data at all.
    Empty,
    /// Smaller than a double-density image, for example a dump that was cut
    /// short. `missing` is the number of bytes that are not there.
    Short {
        /// How many bytes are missing to a full image.
        missing: usize,
    },
    /// Exactly the size of a standard double-density image.
    StandardDd,
    /// Larger than a double-density image and smaller than a high-density
    /// one, for example a dump of more than 80 cylinders.
    Long {
        /// How many bytes follow the first 901,120.
        extra: usize,
    },
    /// Exactly the size of a high-density image. Ramona 1.0 does not use
    /// high-density disks.
    HighDensity,
    /// Larger than a high-density image.
    Oversize {
        /// How many bytes follow the first 1,802,240.
        extra: usize,
    },
}

impl SizeClass {
    /// Classifies a file of `len` bytes.
    pub fn of(len: usize) -> SizeClass {
        if len == 0 {
            SizeClass::Empty
        } else if len < ADF_SIZE {
            SizeClass::Short {
                missing: ADF_SIZE - len,
            }
        } else if len == ADF_SIZE {
            SizeClass::StandardDd
        } else if len < ADF_HD_SIZE {
            SizeClass::Long {
                extra: len - ADF_SIZE,
            }
        } else if len == ADF_HD_SIZE {
            SizeClass::HighDensity
        } else {
            SizeClass::Oversize {
                extra: len - ADF_HD_SIZE,
            }
        }
    }
}

/// A read-only view of a standard double-density disk image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adf<'a> {
    data: &'a [u8],
}

impl<'a> Adf<'a> {
    /// Wraps `data` if it has exactly the size of a standard image.
    pub fn new(data: &'a [u8]) -> Option<Adf<'a>> {
        (data.len() == ADF_SIZE).then_some(Adf { data })
    }

    /// The whole image.
    pub fn as_bytes(&self) -> &'a [u8] {
        self.data
    }

    /// The 5,632 bytes of track `track`, numbered 0 to 159 from the start of
    /// the image.
    pub fn track(&self, track: usize) -> Option<&'a [u8]> {
        if track >= TRACKS {
            return None;
        }
        self.data.get(track * TRACK_SIZE..(track + 1) * TRACK_SIZE)
    }

    /// The 512 bytes of sector `sector` (0 to 10) of track `track` (0 to 159).
    pub fn sector(&self, track: usize, sector: usize) -> Option<&'a [u8]> {
        if track >= TRACKS || sector >= SECTORS_PER_TRACK {
            return None;
        }
        self.block(track * SECTORS_PER_TRACK + sector)
    }

    /// The 512 bytes of block `block`, numbered 0 to 1,759 from the start of
    /// the image, as AmigaDOS numbers them.
    pub fn block(&self, block: usize) -> Option<&'a [u8]> {
        if block >= BLOCKS {
            return None;
        }
        self.data
            .get(block * SECTOR_SIZE..(block + 1) * SECTOR_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers() {
        assert_eq!(TRACK_SIZE, 5_632);
        assert_eq!(TRACKS, 160);
        assert_eq!(BLOCKS, 1_760);
        assert_eq!(ADF_SIZE, 901_120);
        assert_eq!(ADF_SIZE, 880 * 1024);
        assert_eq!(ADF_HD_SIZE, 1_802_240);
    }

    #[test]
    fn size_classes() {
        assert_eq!(SizeClass::of(0), SizeClass::Empty);
        assert_eq!(SizeClass::of(1), SizeClass::Short { missing: 901_119 });
        assert_eq!(SizeClass::of(901_119), SizeClass::Short { missing: 1 });
        assert_eq!(SizeClass::of(901_120), SizeClass::StandardDd);
        assert_eq!(SizeClass::of(901_121), SizeClass::Long { extra: 1 });
        // A dump of 82 cylinders.
        assert_eq!(
            SizeClass::of(82 * 2 * 5_632),
            SizeClass::Long { extra: 22_528 }
        );
        assert_eq!(SizeClass::of(1_802_239), SizeClass::Long { extra: 901_119 });
        assert_eq!(SizeClass::of(1_802_240), SizeClass::HighDensity);
        assert_eq!(SizeClass::of(1_802_241), SizeClass::Oversize { extra: 1 });
        assert_eq!(
            SizeClass::of(usize::MAX),
            SizeClass::Oversize {
                extra: usize::MAX - 1_802_240
            }
        );
    }

    #[test]
    fn only_the_standard_size_is_wrapped() {
        assert!(Adf::new(&[]).is_none());
        assert!(Adf::new(&vec![0; ADF_SIZE - 1]).is_none());
        assert!(Adf::new(&vec![0; ADF_SIZE + 1]).is_none());
        assert!(Adf::new(&vec![0; ADF_HD_SIZE]).is_none());
        assert!(Adf::new(&vec![0; ADF_SIZE]).is_some());
    }

    #[test]
    fn tracks_sectors_and_blocks() {
        // Every block is filled with its own number, low byte and high byte
        // in turn, so that a slice shows where it came from.
        let mut data = vec![0u8; ADF_SIZE];
        for (block, bytes) in data.chunks_mut(SECTOR_SIZE).enumerate() {
            for pair in bytes.chunks_mut(2) {
                pair[0] = block as u8;
                pair[1] = (block >> 8) as u8;
            }
        }
        let adf = Adf::new(&data).expect("standard size");
        assert_eq!(adf.as_bytes().len(), ADF_SIZE);
        let number = |bytes: &[u8]| usize::from(bytes[0]) | usize::from(bytes[1]) << 8;

        for block in [0, 1, 10, 11, 879, 880, 1_759] {
            let bytes = adf.block(block).expect("in range");
            assert_eq!(bytes.len(), SECTOR_SIZE);
            assert_eq!(number(bytes), block);
            assert_eq!(number(&bytes[510..]), block);
        }
        assert!(adf.block(1_760).is_none());
        assert!(adf.block(usize::MAX).is_none());

        // Track 15 starts 84,480 bytes into the disk: the worked example of
        // the trackdisk chapter.
        let track = adf.track(15).expect("in range");
        assert_eq!(track.len(), TRACK_SIZE);
        assert_eq!(track.as_ptr(), data[84_480..].as_ptr());
        assert_eq!(number(track), 15 * 11);
        assert_eq!(number(&track[TRACK_SIZE - 2..]), 15 * 11 + 10);
        assert!(adf.track(159).is_some());
        assert!(adf.track(160).is_none());
        assert!(adf.track(usize::MAX).is_none());

        assert_eq!(number(adf.sector(0, 0).expect("in range")), 0);
        assert_eq!(number(adf.sector(0, 10).expect("in range")), 10);
        assert_eq!(number(adf.sector(1, 0).expect("in range")), 11);
        assert_eq!(number(adf.sector(80, 0).expect("in range")), 880);
        assert_eq!(number(adf.sector(159, 10).expect("in range")), 1_759);
        assert!(adf.sector(0, 11).is_none());
        assert!(adf.sector(160, 0).is_none());
        assert!(adf.sector(usize::MAX, usize::MAX).is_none());
    }
}
