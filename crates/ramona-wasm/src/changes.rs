//! What a machine changed on a disk, as bytes that cross the boundary to
//! the shell (requirement DISK-3: "changes are stored beside" the imported
//! image, which itself is never changed).
//!
//! The shell keeps the changes of a disk track by track and hands them back
//! when the disk goes into a drive again. A track is kept in one of two
//! forms:
//!
//! - **Sectors**: the data of a standard track, as a disk image holds it:
//!   eleven sectors of 512 bytes. This is what a save in the operating
//!   system's format looks like, and what an ADF file can take.
//! - **Bit cells**: the track exactly as it lies on the disk, for a track
//!   that is no standard track (a game's own format, or a track that was
//!   only written in part). An ADF file cannot hold it; this form is how it
//!   survives all the same.
//!
//! # The block
//!
//! A block is a row of records, one per track, with nothing before, between
//! or after them. Numbers are little-endian, the order of WebAssembly
//! memory.
//!
//! | Offset | Size | What |
//! |-------:|-----:|------|
//! | 0 | 2 | the track, 0 to 159 (`2 * cylinder + side`) |
//! | 2 | 1 | the form: [`FORM_SECTORS`] or [`FORM_BIT_CELLS`] |
//! | 3 | 1 | 0 |
//! | 4 | 4 | bit cells: their number; sectors: 0 |
//! | 8 | 4 | the length of the data in bytes |
//! | 12 | … | the data |
//!
//! This layout is Ramona's own. It is used between the core and the shell of
//! one build only; what the shell stores is the records, not the block.

use ramona_core::floppy::MAX_TRACK_BITS;
use ramona_disk::adf::{TRACK_SIZE, TRACKS};

/// The form of a record: the sectors of a standard track.
pub const FORM_SECTORS: u8 = 1;
/// The form of a record: the bit cells of a track.
pub const FORM_BIT_CELLS: u8 = 2;
/// The length of the fixed part of a record.
pub const RECORD_HEADER: usize = 12;

/// One changed track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackChange {
    /// A standard track: its data, sector 0 first.
    Sectors {
        /// The track, 0 to 159.
        track: usize,
        /// [`TRACK_SIZE`] bytes.
        data: Vec<u8>,
    },
    /// Any other track: its bit cells, the first in the top bit of the
    /// first byte.
    BitCells {
        /// The track, 0 to 159.
        track: usize,
        /// The number of bit cells.
        bits: usize,
        /// As many bytes as the bit cells need.
        bytes: Vec<u8>,
    },
}

impl TrackChange {
    /// The track this change belongs to.
    pub fn track(&self) -> usize {
        match self {
            TrackChange::Sectors { track, .. } | TrackChange::BitCells { track, .. } => *track,
        }
    }
}

/// Writes changes as a block.
pub fn encode(changes: &[TrackChange]) -> Vec<u8> {
    let mut block = Vec::new();
    for change in changes {
        let (form, bits, data) = match change {
            TrackChange::Sectors { data, .. } => (FORM_SECTORS, 0, data),
            TrackChange::BitCells { bits, bytes, .. } => (FORM_BIT_CELLS, *bits, bytes),
        };
        // Lossless: a track number is below 160, and a track is far
        // shorter than four gigabytes.
        block.extend_from_slice(&(change.track() as u16).to_le_bytes());
        block.push(form);
        block.push(0);
        block.extend_from_slice(&(bits as u32).to_le_bytes());
        block.extend_from_slice(&(data.len() as u32).to_le_bytes());
        block.extend_from_slice(data);
    }
    block
}

/// Reads a block. `None` if it is not a well-formed block: a record that is
/// cut short, a track that does not exist, an unknown form, sectors of the
/// wrong length, or more bit cells than a track may have or than the data
/// holds. The block comes from the shell's storage and is checked like any
/// file.
pub fn decode(block: &[u8]) -> Option<Vec<TrackChange>> {
    let mut changes = Vec::new();
    let mut rest = block;
    while !rest.is_empty() {
        let header = rest.get(..RECORD_HEADER)?;
        let track = usize::from(u16::from_le_bytes([header[0], header[1]]));
        let form = header[2];
        let bits = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let length = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
        let data = rest.get(RECORD_HEADER..RECORD_HEADER.checked_add(length)?)?;
        if track >= TRACKS {
            return None;
        }
        changes.push(match form {
            FORM_SECTORS if length == TRACK_SIZE => TrackChange::Sectors {
                track,
                data: data.to_vec(),
            },
            FORM_BIT_CELLS if bits <= MAX_TRACK_BITS && length == bits.div_ceil(8) => {
                TrackChange::BitCells {
                    track,
                    bits,
                    bytes: data.to_vec(),
                }
            }
            _ => return None,
        });
        rest = &rest[RECORD_HEADER + length..];
    }
    Some(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<TrackChange> {
        vec![
            TrackChange::Sectors {
                track: 0,
                data: (0..TRACK_SIZE).map(|n| (n % 251) as u8).collect(),
            },
            TrackChange::BitCells {
                track: 159,
                bits: 21,
                bytes: vec![0xAA, 0x55, 0xA8],
            },
        ]
    }

    #[test]
    fn a_block_reads_back_as_it_was_written() {
        let block = encode(&sample());
        assert_eq!(block.len(), 2 * RECORD_HEADER + TRACK_SIZE + 3);
        assert_eq!(decode(&block), Some(sample()));
        assert_eq!(decode(&[]), Some(Vec::new()));
        assert_eq!(encode(&[]), Vec::<u8>::new());
    }

    #[test]
    fn the_layout_is_the_documented_one() {
        let block = encode(&[TrackChange::BitCells {
            track: 0x0102 % TRACKS,
            bits: 12,
            bytes: vec![0xFF, 0xF0],
        }]);
        let track = (0x0102 % TRACKS) as u16;
        let mut expected = track.to_le_bytes().to_vec();
        expected.extend([FORM_BIT_CELLS, 0, 12, 0, 0, 0, 2, 0, 0, 0, 0xFF, 0xF0]);
        assert_eq!(block, expected);
    }

    #[test]
    fn a_malformed_block_is_refused() {
        let good = encode(&sample());
        // Cut short anywhere: inside a header, inside the data.
        for length in [1, RECORD_HEADER - 1, RECORD_HEADER + 5, good.len() - 1] {
            assert_eq!(decode(&good[..length]), None, "{length} bytes");
        }
        // A track that does not exist.
        let mut block = good.clone();
        block[0] = 160;
        assert_eq!(decode(&block), None);
        // An unknown form.
        let mut block = good.clone();
        block[2] = 9;
        assert_eq!(decode(&block), None);
        // Sectors of the wrong length.
        let short = TrackChange::Sectors {
            track: 1,
            data: vec![0; TRACK_SIZE - 1],
        };
        assert_eq!(decode(&encode(&[short])), None);
        // More bit cells than the data holds, and more than a track has.
        let lying = TrackChange::BitCells {
            track: 1,
            bits: 17,
            bytes: vec![0; 2],
        };
        assert_eq!(decode(&encode(&[lying])), None);
        let bits = MAX_TRACK_BITS + 8;
        let long = TrackChange::BitCells {
            track: 1,
            bits,
            bytes: vec![0; bits / 8],
        };
        assert_eq!(decode(&encode(&[long])), None);
        // A length that reaches past the end of anything.
        let mut block = good;
        block[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&block), None);
    }
}
