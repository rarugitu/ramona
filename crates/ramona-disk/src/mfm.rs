//! The raw bit stream of a standard AmigaDOS floppy track (MFM).
//!
//! An ADF holds the data of a disk as the operating system sees it. The
//! drive, however, delivers bit cells: the track as it is recorded. This
//! module turns the eleven sectors of one track into that bit stream
//! ([`encode_track`]) and finds the sectors in a bit stream again
//! ([`decode_track`]), so that the emulated drive can show a track to the
//! disk controller and take a rewritten track back into the image.
//!
//! # Sources
//!
//! Everything here is derived from two manuals. The short names in the
//! comments of this module refer to them:
//!
//! - **RKM Devices, appendix C**: *Amiga ROM Kernel Reference Manual:
//!   Devices* (third edition, Addison-Wesley 1991), appendix C "Floppy Boot
//!   Process and Physical Layout", sections "Commodore-Amiga Disk Format"
//!   and "MFM Track Encoding".
//! - **RKM Devices, Trackdisk**: the same manual, chapter "Trackdisk
//!   Device", sections "About Amiga Floppy Disks", "Reading Raw Data from a
//!   Disk", "Limitations for Sync'ed Reads and Writes" and "Trackdisk Device
//!   Errors".
//! - **AHRM, chapter 8**: *Amiga Hardware Reference Manual* (third edition,
//!   Addison-Wesley 1991), chapter 8 "Interface Hardware", section "Floppy
//!   Disk Controller" (the registers ADKCON and DSKSYNC and the MFM table).
//!
//! # What the manuals define
//!
//! A track is a gap of nulls followed by the sectors, with no gaps between
//! the sectors (RKM Devices, appendix C, "Per-track Organization"). Before
//! encoding, a sector is (same appendix, "Per-sector Organization"):
//!
//! | Bytes | Content | Encoded as |
//! |------:|---------|------------|
//! | 2 | `00` | single bytes, MFM `$AAAA` each |
//! | 2 | `A1` without one clock pulse, the sync mark | MFM `$4489` each |
//! | 4 | format byte, track, sector, sectors until end of write | one longword |
//! | 16 | sector label ("OS recovery info") | one block of 16 bytes |
//! | 4 | header checksum | one longword |
//! | 4 | data-area checksum | one longword |
//! | 512 | data | one block of 512 bytes |
//!
//! That is 544 bytes, which become 1,088 bytes of MFM.
//!
//! A longword or a block is not encoded bit after bit: first all its
//! odd-numbered bits are encoded, then all its even-numbered bits (same
//! appendix, "MFM Track Encoding"). The MFM rule itself is given in both
//! manuals: a 1 becomes `01`, a 0 becomes `10` after a 0 and `00` after a 1.
//!
//! # What the manuals leave open
//!
//! Every choice this module had to make without a statement in the manuals
//! is marked `UNDOCUMENTED:` where it is made.
//!
//! The Commodore manuals do not say how the two checksums are computed:
//! appendix C names them and gives their size, and the Trackdisk chapter
//! lists the errors for a wrong one. The algorithm of [`checksum`] is taken
//! from a book instead: "Amiga Disk Drives Inside and Out" (Abacus, 1988),
//! sections 9.3.1 and 9.3.3.

use std::fmt;

use crate::adf::{Adf, SECTOR_SIZE, SECTORS_PER_TRACK, TRACK_SIZE, TRACKS};

// ---------------------------------------------------------------------------
// The numbers of the format
// ---------------------------------------------------------------------------

/// The sync mark as it appears in the bit stream: `$4489`.
///
/// RKM Devices, appendix C: "two bytes of A1* ('standard sync byte' -- MFM
/// encoded A1 without a clock pulse) (MFM = $4489 each)". AHRM, chapter 8,
/// "DSKSYNC": "Typically the DSKSYNC will be set to the magic MFM sync mark
/// value, $4489."
///
/// By the MFM rule the byte `$A1` after a 0 is `$44A9`. The sync mark is the
/// same word with the clock bit between the third and the fourth zero taken
/// out, so it cannot turn up in correctly encoded data.
pub const SYNC_WORD: u16 = 0x4489;

/// The format byte of a standard sector header.
///
/// RKM Devices, appendix C: "one byte of format byte (Amiga 1.0 format =
/// $FF)".
pub const FORMAT_BYTE: u8 = 0xFF;

/// The size of the label area of a sector in bytes.
///
/// RKM Devices, appendix C: "16 bytes of OS recovery info"; Trackdisk, "About
/// Amiga Floppy Disks": "TD_LABELSIZE (16) bytes of label area".
pub const LABEL_SIZE: usize = 16;

/// The size of one encoded sector in bytes of MFM: 1,088.
///
/// A sector is 2 + 2 + 4 + 16 + 4 + 4 + 512 = 544 bytes before encoding (RKM
/// Devices, appendix C, "Per-sector Organization"), and "the raw MFM data
/// ... will be twice as large as the unencoded data" (same appendix, "MFM
/// Track Encoding").
pub const SECTOR_MFM_BYTES: usize = 2 * (2 + 2 + 4 + LABEL_SIZE + 4 + 4 + SECTOR_SIZE);

/// The size of one encoded sector in bit cells: 8,704.
pub const SECTOR_MFM_BITS: usize = 8 * SECTOR_MFM_BYTES;

/// The length of one bit cell in nanoseconds.
///
/// AHRM, chapter 8, table 8-8 (ADKCON), bit FAST: "Value of 1 selects two
/// microseconds per bit cell (usually MFM)." RKM Devices, Trackdisk,
/// "Limitations for Sync'ed Reads and Writes", agrees: it counts "4
/// microsecs/bit" of user data, and a data bit takes two cells.
pub const BIT_CELL_NANOSECONDS: u32 = 2_000;

/// The number of revolutions of the disk per minute.
///
// UNDOCUMENTED: neither manual gives the speed of the drive. 300
// revolutions per minute is the figure the project gave when it ordered
// this module; it is not taken from a manual, and the nominal length of a
// track rests on it.
pub const REVOLUTIONS_PER_MINUTE: u32 = 300;

/// The nominal length of a track in bit cells: 100,000.
///
/// One revolution takes 60 s / 300 = 200 ms, and a bit cell 2 microseconds
/// (see [`REVOLUTIONS_PER_MINUTE`] and [`BIT_CELL_NANOSECONDS`]).
pub const NOMINAL_TRACK_BITS: usize =
    (60_000_000_000u64 / REVOLUTIONS_PER_MINUTE as u64 / BIT_CELL_NANOSECONDS as u64) as usize;

/// The number of null bytes in the gap of a nominal track, before encoding:
/// 266, which are 532 bytes of MFM.
///
// UNDOCUMENTED: the manuals give no length for the gap ("Nulls written as a
// gap, then 11 or 22 sectors of data", RKM Devices, appendix C). Here the
// gap is what the eleven sectors leave of the nominal track.
pub const NOMINAL_GAP_BYTES: usize =
    (NOMINAL_TRACK_BITS / 8 - SECTORS_PER_TRACK * SECTOR_MFM_BYTES) / 2;

// The places of the parts of a sector, in bytes of MFM from the first sync
// word (RKM Devices, appendix C, "Per-sector Organization"). The two null
// bytes come before, at -4.
const SYNC_MFM_BYTES: usize = 4;
const INFO_AT: usize = SYNC_MFM_BYTES;
const LABEL_AT: usize = INFO_AT + 8;
const HEADER_CHECKSUM_AT: usize = LABEL_AT + 2 * LABEL_SIZE;
const DATA_CHECKSUM_AT: usize = HEADER_CHECKSUM_AT + 8;
const DATA_AT: usize = DATA_CHECKSUM_AT + 8;
/// From the first sync word to the end of the sector.
const SYNC_TO_END_MFM_BYTES: usize = DATA_AT + 2 * SECTOR_SIZE;

/// Two sync words in a row, as the decoder looks for them.
const SYNC_PAIR: u32 = (SYNC_WORD as u32) << 16 | SYNC_WORD as u32;

// ---------------------------------------------------------------------------
// The MFM rule
// ---------------------------------------------------------------------------

/// The cells that hold data in a byte of MFM: every second one, the last
/// cell included. The others hold the clock bits.
const DATA_CELLS: u8 = 0x55;

/// Fills in the clock cells of a byte of MFM whose four data cells are set.
///
/// The rule is the table of AHRM, chapter 8 (after table 8-8), repeated in
/// RKM Devices, appendix C, "MFM Track Encoding":
///
/// ```text
/// 1 -> 01
/// 0 -> 10    ;if following a 0
/// 0 -> 00    ;if following a 1
/// ```
///
/// So the first cell of each pair, the clock, is 1 only between two zeros.
/// `previous_bit` is the data bit before the first one of this byte.
fn add_clocks(data_cells: u8, previous_bit: bool) -> u8 {
    let data = data_cells & DATA_CELLS;
    // For every clock cell: the data bit before it and the one after it.
    let before = data >> 1 | u8::from(previous_bit) << 7;
    let after = data << 1;
    data | !(before | after) & !DATA_CELLS
}

/// Moves the four bits of a nibble apart, into the data cells of a byte.
fn spread(nibble: u8) -> u8 {
    (0..4).fold(0, |cells, bit| cells | (nibble >> bit & 1) << (2 * bit))
}

/// Encodes one byte as 16 bit cells of MFM, most significant bit first.
///
/// `previous_bit` is the data bit that comes before the byte in the stream:
/// the clock cell in front of a 0 depends on it (see the rule in AHRM,
/// chapter 8, and RKM Devices, appendix C). The order of the bits follows
/// from the same appendix: it gives `$4489` for the sync byte `$A1`, which
/// is the MFM of that byte less one clock bit only when the most significant
/// bit is encoded first.
pub fn mfm_encode_byte(data: u8, previous_bit: bool) -> u16 {
    let high = add_clocks(spread(data >> 4), previous_bit);
    let low = add_clocks(spread(data & 0x0F), data & 0x10 != 0);
    u16::from(high) << 8 | u16::from(low)
}

/// Takes the eight data bits out of 16 bit cells of MFM.
///
/// The clock cells are not looked at, so the sync mark `$4489` decodes to
/// `$A1` like the regular `$44A9`.
pub fn mfm_decode_word(cells: u16) -> u8 {
    (0..8).fold(0, |data, bit| {
        data | ((cells >> (2 * bit) & 1) as u8) << bit
    })
}

/// Encodes a sequence of bytes, bit after bit, as MFM. The result is twice
/// as long as `data`.
///
/// `previous_bit` is the data bit that comes before the sequence.
pub fn mfm_encode(data: &[u8], previous_bit: bool) -> Vec<u8> {
    let mut cells = Vec::with_capacity(2 * data.len());
    let mut previous = previous_bit;
    for &byte in data {
        cells.extend_from_slice(&mfm_encode_byte(byte, previous).to_be_bytes());
        previous = byte & 1 != 0;
    }
    cells
}

/// Takes the data bits out of a sequence of MFM bytes. The result is half
/// as long as `cells`; a last single byte is left out.
pub fn mfm_decode(cells: &[u8]) -> Vec<u8> {
    cells
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| mfm_decode_word(u16::from_be_bytes(*pair)))
        .collect()
}

// ---------------------------------------------------------------------------
// Odd and even bits
// ---------------------------------------------------------------------------

/// Splits a longword into its odd-numbered and its even-numbered bits.
///
/// RKM Devices, appendix C, "MFM Track Encoding": "When the data is encoded,
/// the odd bits are encoded first, then the even bits of the block. ... Make
/// a block of bytes formed from all odd bits of the block ... Make a block
/// of bytes formed from all even bits of the block".
///
/// Bits are numbered as everywhere in the Amiga manuals, with bit 0 the
/// least significant (the register tables of AHRM, chapter 8, number the
/// most significant bit of a word 15). The first value returned holds bits
/// 31, 29, ... 1 of `long`, the second holds bits 30, 28, ... 0, each with
/// the higher bits first.
pub fn split_odd_even(long: u32) -> (u16, u16) {
    let mut odd = 0;
    let mut even = 0;
    for bit in 0..16 {
        odd |= ((long >> (2 * bit + 1) & 1) as u16) << bit;
        even |= ((long >> (2 * bit) & 1) as u16) << bit;
    }
    (odd, even)
}

/// Puts a longword together again from its odd-numbered and its
/// even-numbered bits: the reverse of [`split_odd_even`].
pub fn merge_odd_even(odd: u16, even: u16) -> u32 {
    let mut long = 0;
    for bit in 0..16 {
        long |= u32::from(odd >> bit & 1) << (2 * bit + 1);
        long |= u32::from(even >> bit & 1) << (2 * bit);
    }
    long
}

// ---------------------------------------------------------------------------
// The checksum
// ---------------------------------------------------------------------------

/// The checksum of a header or of a data area.
///
/// `data` is the area before encoding. The sum is defined on the encoded
/// area: the exclusive-or of all its MFM longwords, with the clock bits
/// masked out (`$55555555`). An area is encoded as its odd bits followed by
/// its even bits, so each longword of `data` contributes its odd bits, moved
/// one place down, and its even bits. That is what is computed here, without
/// encoding first. A last group of fewer than four bytes counts as if zeros
/// followed.
///
/// The result has bits only in the even positions, and is itself stored on
/// the track as a longword split into odd and even bits.
///
// Source: "Amiga Disk Drives Inside and Out" (Abacus, 1988). Section 9.3.1:
// "Both sums are formed by the coded data and is also stored in MFM format".
// Section 9.3.3: "The checksum for a block header is calculated only for the
// information part and the 16 unused bytes. The sync mark isn't included.
// This results in a byte count of 40 ($28). For the data block the checksum
// is calculated for all 1,024 ($400)", and it describes the sum as the
// exclusive-or of the longwords, after which the "invalid bits" are removed
// with the mask $55555555. The Commodore manuals (RKM Devices, appendix C,
// and the Trackdisk chapter) name the checksums without defining them.
pub fn checksum(data: &[u8]) -> u32 {
    /// The data bits of an MFM longword; the others are clock bits.
    const DATA_BITS: u32 = 0x5555_5555;
    let fold = |sum: u32, long: u32| sum ^ (((long >> 1) ^ long) & DATA_BITS);
    let (longs, rest) = data.as_chunks::<4>();
    let mut sum = longs
        .iter()
        .fold(0, |sum, long| fold(sum, u32::from_be_bytes(*long)));
    if !rest.is_empty() {
        let mut last = [0; 4];
        last[..rest.len()].copy_from_slice(rest);
        sum = fold(sum, u32::from_be_bytes(last));
    }
    sum
}

// ---------------------------------------------------------------------------
// The sector header
// ---------------------------------------------------------------------------

/// The four bytes that identify a sector on its track.
///
/// RKM Devices, appendix C, "Per-sector Organization": "one byte of format
/// byte ... one byte of track number, one byte of sector number, one byte of
/// sectors until end of write [above 4 bytes treated as one longword for
/// purposes of MFM encoding]".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectorHeader {
    /// The format byte: [`FORMAT_BYTE`] on a standard disk.
    pub format: u8,
    /// The number of the track, 0 to 159 (see [`Adf::mfm_track`]).
    pub track: u8,
    /// The number of the sector on its track, 0 to 10.
    pub sector: u8,
    /// How many sectors follow without a gap, this one included: 11 for the
    /// first sector after the gap, 1 for the last one before it.
    ///
    /// RKM Devices, appendix C: "The sector offset value tells the disk
    /// software how many more sectors remain before the gap", with the
    /// example of a first write: sector 0 has 11, sector 1 has 10, and so on
    /// to sector 10, which has 1.
    pub sectors_until_gap: u8,
}

impl SectorHeader {
    /// The header as its four bytes, in the order they have on the disk.
    pub fn to_bytes(self) -> [u8; 4] {
        [self.format, self.track, self.sector, self.sectors_until_gap]
    }

    /// The header made of its four bytes.
    pub fn from_bytes(bytes: [u8; 4]) -> SectorHeader {
        SectorHeader {
            format: bytes[0],
            track: bytes[1],
            sector: bytes[2],
            sectors_until_gap: bytes[3],
        }
    }
}

/// The checksum of a sector header.
///
// It covers the four header bytes and the 16 bytes of the label: 40 bytes
// once encoded ("Amiga Disk Drives Inside and Out", section 9.3.3, quoted at
// `checksum`). The data-area checksum covers the 512 bytes of data.
fn header_checksum(header: SectorHeader, label: &[u8; LABEL_SIZE]) -> u32 {
    let mut covered = [0; 4 + LABEL_SIZE];
    covered[..4].copy_from_slice(&header.to_bytes());
    covered[4..].copy_from_slice(label);
    checksum(&covered)
}

// ---------------------------------------------------------------------------
// The bit stream of a track
// ---------------------------------------------------------------------------

/// The bit cells of one track, as they pass under the head.
///
/// The track is a ring: position 0 follows the last position, and every
/// reading wraps around. Positions count bit cells. Cell 0 is the most
/// significant bit of the first byte: RKM Devices, appendix C, writes the
/// cells of the sync mark, which come in the order of the MFM table, as the
/// word `$4489`, so the first cell of a word is its most significant bit.
///
/// The length need not be a multiple of 8, because a real track has no
/// reason to be one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MfmTrack {
    /// `bit_len` bits, the first in the top bit of the first byte. The
    /// vector is exactly as long as the bits need, and unused bits of the
    /// last byte are zero.
    bytes: Vec<u8>,
    bit_len: usize,
}

impl MfmTrack {
    /// A track made of the first `bit_len` bits of `bytes`.
    ///
    /// Returns `None` if `bytes` holds fewer bits than that. Bytes and bits
    /// beyond `bit_len` are dropped.
    pub fn new(mut bytes: Vec<u8>, bit_len: usize) -> Option<MfmTrack> {
        if bit_len > bytes.len().saturating_mul(8) {
            return None;
        }
        bytes.truncate(bit_len.div_ceil(8));
        if let Some(last) = bytes.last_mut()
            && !bit_len.is_multiple_of(8)
        {
            *last &= 0xFF << (8 - bit_len % 8);
        }
        Some(MfmTrack { bytes, bit_len })
    }

    /// A track made of whole bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> MfmTrack {
        let bit_len = bytes.len().saturating_mul(8);
        MfmTrack { bytes, bit_len }
    }

    /// A track made of 16-bit words, as the disk controller moves them to
    /// and from memory (AHRM, chapter 8, "Disk DMA Channel Control"). The
    /// most significant bit of each word comes first.
    pub fn from_words(words: &[u16]) -> MfmTrack {
        MfmTrack::from_bytes(words.iter().flat_map(|word| word.to_be_bytes()).collect())
    }

    /// The length of the track in bit cells.
    pub fn bit_len(&self) -> usize {
        self.bit_len
    }

    /// Whether the track has no bit cells at all.
    pub fn is_empty(&self) -> bool {
        self.bit_len == 0
    }

    /// The bit cells as bytes, the first cell in the most significant bit of
    /// the first byte. If the length is not a multiple of 8, the unused low
    /// bits of the last byte are zero.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bit cell at `position`, counted around the ring. An empty track
    /// reads as zeros.
    pub fn bit(&self, position: usize) -> bool {
        if self.bit_len == 0 {
            return false;
        }
        self.bit_within(position % self.bit_len)
    }

    /// The bit at a position that is known to be less than the length.
    fn bit_within(&self, position: usize) -> bool {
        let byte = self.bytes.get(position / 8).copied().unwrap_or(0);
        byte >> (7 - position % 8) & 1 != 0
    }

    /// The 16 bit cells that start at `position`, the first one in the most
    /// significant bit, counted around the ring. An empty track reads as
    /// zeros.
    pub fn word(&self, position: usize) -> u16 {
        if self.bit_len == 0 {
            return 0;
        }
        let start = position % self.bit_len;
        if self.bit_len - start >= 16 {
            // No wrap: the word lies in at most three bytes.
            let at = |index: usize| u32::from(self.bytes.get(index).copied().unwrap_or(0));
            let first = start / 8;
            let three = at(first) << 16 | at(first + 1) << 8 | at(first + 2);
            return (three >> (8 - start % 8)) as u16;
        }
        let mut word = 0;
        let mut position = start;
        for _ in 0..16 {
            word = word << 1 | u16::from(self.bit_within(position));
            position += 1;
            if position == self.bit_len {
                position = 0;
            }
        }
        word
    }

    /// Fills `out` with the bit cells that start at `position`, eight to a
    /// byte, counted around the ring.
    pub fn read_bytes(&self, position: usize, out: &mut [u8]) {
        if self.bit_len == 0 {
            out.fill(0);
            return;
        }
        let mut position = position % self.bit_len;
        for byte in out {
            *byte = (self.word(position) >> 8) as u8;
            position = (position + 8) % self.bit_len;
        }
    }

    /// Sets the bit cell at `position`, counted around the ring. Does
    /// nothing on an empty track.
    pub fn set_bit(&mut self, position: usize, value: bool) {
        if self.bit_len == 0 {
            return;
        }
        let position = position % self.bit_len;
        if let Some(byte) = self.bytes.get_mut(position / 8) {
            let mask = 0x80 >> (position % 8);
            if value {
                *byte |= mask;
            } else {
                *byte &= !mask;
            }
        }
    }

    /// Writes 16 bit cells from `position` on, the most significant bit of
    /// `word` first, counted around the ring.
    pub fn write_word(&mut self, position: usize, word: u16) {
        if self.bit_len == 0 {
            return;
        }
        let mut position = position % self.bit_len;
        for bit in (0..16).rev() {
            self.set_bit(position, word >> bit & 1 != 0);
            position += 1;
            if position == self.bit_len {
                position = 0;
            }
        }
    }

    /// The same ring, started `bits` cells later: cell 0 of the result is
    /// cell `bits` of this track.
    pub fn rotated(&self, bits: usize) -> MfmTrack {
        let mut bytes = vec![0; self.bytes.len()];
        self.read_bytes(bits, &mut bytes);
        // Reading wrapped around inside the last byte if the length is not
        // a multiple of 8; `new` clears those bits again.
        MfmTrack::new(bytes, self.bit_len).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// One sector as it goes onto a track.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SectorSource<'a> {
    /// The four identifying bytes.
    pub header: SectorHeader,
    /// The label area.
    pub label: [u8; LABEL_SIZE],
    /// The 512 bytes of data.
    pub data: &'a [u8; SECTOR_SIZE],
}

/// Writes whole bytes of MFM and remembers the last data bit, which the
/// next clock bit depends on.
struct Encoder {
    bytes: Vec<u8>,
    last_bit: bool,
}

impl Encoder {
    /// Four data bits, given in the data cells of a byte.
    fn cells(&mut self, data_cells: u8) {
        self.bytes.push(add_clocks(data_cells, self.last_bit));
        self.last_bit = data_cells & 1 != 0;
    }

    /// One byte, encoded bit after bit.
    fn byte(&mut self, data: u8) {
        let cells = mfm_encode_byte(data, self.last_bit);
        self.bytes.extend_from_slice(&cells.to_be_bytes());
        self.last_bit = data & 1 != 0;
    }

    /// 16 bit cells that are written as they are: the sync mark. Its last
    /// cell is a data cell, and the clock bit that follows depends on it
    /// like on any other data bit.
    fn raw_word(&mut self, cells: u16) {
        self.bytes.extend_from_slice(&cells.to_be_bytes());
        self.last_bit = cells & 1 != 0;
    }

    /// A longword or a block: first the odd-numbered bits of all its bytes,
    /// then the even-numbered ones (RKM Devices, appendix C, "MFM Track
    /// Encoding").
    ///
    /// The odd bits of one byte are four data bits and fill one byte of
    /// MFM; shifted right by one they stand in its data cells. The even bits
    /// stand there already. (The manual puts it the other way round, "Even
    /// bits are shifted left one bit position before being encoded": that
    /// brings both halves to the same places before an encoder that works
    /// on those. The result is the same.)
    fn block(&mut self, data: &[u8]) {
        for &byte in data {
            self.cells(byte >> 1 & DATA_CELLS);
        }
        for &byte in data {
            self.cells(byte & DATA_CELLS);
        }
    }

    /// A whole sector (RKM Devices, appendix C, "Per-sector Organization").
    fn sector(&mut self, sector: &SectorSource<'_>) {
        // "two bytes of 00 data (MFM = $AAAA each)". The first clock bit is
        // 0 instead if the data bit before it is a 1: the MFM rule holds
        // across the boundary.
        self.byte(0);
        self.byte(0);
        // "two bytes of A1* ... (MFM = $4489 each)".
        self.raw_word(SYNC_WORD);
        self.raw_word(SYNC_WORD);
        self.block(&sector.header.to_bytes());
        self.block(&sector.label);
        self.block(&header_checksum(sector.header, &sector.label).to_be_bytes());
        self.block(&checksum(sector.data).to_be_bytes());
        self.block(sector.data);
    }
}

/// Encodes a track of `gap_bytes` null bytes followed by `sectors`, in the
/// order given.
///
/// RKM Devices, appendix C, "Per-track Organization": "Nulls written as a
/// gap, then 11 or 22 sectors of data. No gaps written between sectors."
pub(crate) fn encode_sectors(gap_bytes: usize, sectors: &[SectorSource<'_>]) -> MfmTrack {
    let mut encoder = Encoder {
        bytes: Vec::with_capacity(2 * gap_bytes + sectors.len() * SECTOR_MFM_BYTES),
        last_bit: false,
    };
    for _ in 0..gap_bytes {
        encoder.byte(0);
    }
    for sector in sectors {
        encoder.sector(sector);
    }
    // The track is a ring, so the first clock bit follows the last data bit
    // of the track. The first byte is half a null byte, of the gap or of the
    // first sector, and is encoded again now that the bit before it is
    // known.
    //
    // UNDOCUMENTED: the manuals do not describe the place where the end of
    // a written track meets its beginning. Here the ring is seamless: the
    // MFM rule holds across the wrap as everywhere else.
    if let Some(first) = encoder.bytes.first_mut() {
        *first = add_clocks(*first, encoder.last_bit);
    }
    MfmTrack::from_bytes(encoder.bytes)
}

/// Encodes the eleven sectors of one track of a double-density disk as the
/// bit stream of the track.
///
/// `sectors` is the data of the track as an ADF holds it, sector 0 first.
/// `track_number` goes into every sector header.
///
/// The result has [`NOMINAL_TRACK_BITS`] bit cells and is laid out as RKM
/// Devices, appendix C, shows "the first-ever write of the track":
///
/// ```text
/// <GAP>|sector0|sector1|sector2|......|sector10|
///         11      10      9     ......    1       sectors until end of write
/// ```
///
/// The clock bits follow the MFM rule everywhere, also from one part of a
/// sector to the next, from one sector to the next and from the end of the
/// track to its beginning. The only exceptions are the sync words, which
/// are written as `$4489`.
///
// UNDOCUMENTED: where the track starts in relation to the index pulse of
// the drive. Here position 0 of the bit stream is the first cell of the
// gap, so the sectors end where the track ends.
//
// UNDOCUMENTED: what the label areas of a freshly written disk hold. An ADF
// does not store them, and the manual only calls them "operating system
// dependent data ... Reserved for future use". They are written as zeros.
pub fn encode_track(sectors: &[u8; TRACK_SIZE], track_number: u8) -> MfmTrack {
    let (data, _) = sectors.as_chunks::<SECTOR_SIZE>();
    let sources: Vec<SectorSource<'_>> = data
        .iter()
        .enumerate()
        .map(|(number, data)| SectorSource {
            header: SectorHeader {
                format: FORMAT_BYTE,
                track: track_number,
                sector: number as u8,
                sectors_until_gap: (SECTORS_PER_TRACK - number) as u8,
            },
            label: [0; LABEL_SIZE],
            data,
        })
        .collect();
    encode_sectors(NOMINAL_GAP_BYTES, &sources)
}

impl Adf<'_> {
    /// The bit stream of track `track` (0 to 159) of the image, or `None`
    /// if there is no such track.
    ///
    /// The track number of the sector headers is `track` itself. RKM
    /// Devices, appendix C, gives the disk "80 cylinders/160 tracks" and the
    /// header "one byte of track number"; the Trackdisk chapter numbers the
    /// tracks in the same way as an ADF does, by the offset of their data
    /// from the start of the disk ("To read track 15, you would multiply 15
    /// by ..."; "Think tracks, not cylinders").
    ///
    // UNDOCUMENTED: the appendix does not spell out that the track number
    // of the header is this number, counted from 0. It is the reading that
    // needs no further rule.
    pub fn mfm_track(&self, track: usize) -> Option<MfmTrack> {
        if track >= TRACKS {
            return None;
        }
        let sectors: &[u8; TRACK_SIZE] = self.track(track)?.try_into().ok()?;
        Some(encode_track(sectors, track as u8))
    }
}

// ---------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------

/// Why a track could not be searched for sectors at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The track has fewer bit cells than one sector takes
    /// ([`SECTOR_MFM_BITS`]), so it cannot hold one. An empty track is the
    /// extreme case.
    TooShort {
        /// The length of the track in bit cells.
        bits: usize,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::TooShort { bits } => write!(
                f,
                "the track has {bits} bit cells, fewer than the {SECTOR_MFM_BITS} of one sector"
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

/// What the checks say about a sector that was found on a track.
///
/// The checks are made in the order of the variants, and the first one that
/// fails gives the status. The names follow the errors of the trackdisk
/// device (RKM Devices, Trackdisk, "Trackdisk Device Error Codes"): "Header
/// field has bad checksum", "Error in sector identifier", "Sector data field
/// has bad checksum".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectorStatus {
    /// The header checksum is wrong. Nothing in the header can be relied on,
    /// not even the sector number.
    HeaderChecksum,
    /// The header passes its checksum, but it is not the header of a sector
    /// of a standard disk: the format byte is not [`FORMAT_BYTE`], or the
    /// sector number is not one of 0 to 10.
    HeaderFields,
    /// The header is good, and the data-area checksum is wrong.
    DataChecksum,
    /// Header and data pass their checksums.
    Good,
}

/// A sector that was found on a track, whatever its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSector {
    /// Where the sector was found: the position of the first bit cell of its
    /// first sync word. The two null bytes come 32 cells before it, the
    /// header 32 cells after it.
    pub bit_position: usize,
    /// The four identifying bytes as read.
    pub header: SectorHeader,
    /// The label area as read.
    pub label: [u8; LABEL_SIZE],
    /// The header checksum as read from the track.
    pub header_checksum: u32,
    /// The data-area checksum as read from the track.
    pub data_checksum: u32,
    /// The 512 bytes of data as read. They are right only if `status` is
    /// [`SectorStatus::Good`].
    pub data: [u8; SECTOR_SIZE],
    /// What the checks say.
    pub status: SectorStatus,
}

impl DecodedSector {
    /// Whether header and data pass their checksums.
    pub fn is_good(&self) -> bool {
        self.status == SectorStatus::Good
    }
}

/// What was found on a track.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DecodedTrack {
    /// Every sector that follows a sync mark, in the order of their
    /// positions on the track, with its status. There may be fewer than 11,
    /// none at all, or more if the track holds something else than a
    /// standard track.
    pub sectors: Vec<DecodedSector>,
}

impl DecodedTrack {
    /// The good sector with the number `sector` of track `track_number`, if
    /// one was found. If there are several, it is the first on the track.
    pub fn good_sector(&self, track_number: u8, sector: u8) -> Option<&DecodedSector> {
        self.sectors.iter().find(|found| {
            found.is_good() && found.header.track == track_number && found.header.sector == sector
        })
    }

    /// How many of the 11 sectors of track `track_number` were found in a
    /// good state.
    pub fn good_count(&self, track_number: u8) -> usize {
        (0..SECTORS_PER_TRACK as u8)
            .filter(|&sector| self.good_sector(track_number, sector).is_some())
            .count()
    }

    /// The data of the whole track as an ADF holds it, sector 0 first, if
    /// all 11 sectors of track `track_number` were found in a good state.
    pub fn track_data(&self, track_number: u8) -> Option<[u8; TRACK_SIZE]> {
        let mut data = [0; TRACK_SIZE];
        let (chunks, _) = data.as_chunks_mut::<SECTOR_SIZE>();
        for (sector, chunk) in chunks.iter_mut().enumerate() {
            *chunk = self.good_sector(track_number, sector as u8)?.data;
        }
        Some(data)
    }
}

/// Puts a longword or a block together again from its MFM: the first half
/// of `cells` holds the odd-numbered bits of every byte of `out`, the second
/// half the even-numbered ones (RKM Devices, appendix C, "MFM Track
/// Encoding"). `cells` is twice as long as `out`.
///
// UNDOCUMENTED: what a reader makes of clock bits that break the MFM rule.
// Here the clock cells are not looked at: only the data cells count.
fn merge_block(cells: &[u8], out: &mut [u8]) {
    let (odd, even) = cells.split_at(cells.len() / 2);
    for ((byte, odd), even) in out.iter_mut().zip(odd).zip(even) {
        *byte = (odd & DATA_CELLS) << 1 | even & DATA_CELLS;
    }
}

/// Decodes the sector whose first sync word starts at `position`.
fn decode_sector(track: &MfmTrack, position: usize) -> DecodedSector {
    let mut cells = [0; SYNC_TO_END_MFM_BYTES];
    track.read_bytes(position, &mut cells);

    let mut info = [0; 4];
    merge_block(&cells[INFO_AT..LABEL_AT], &mut info);
    let mut label = [0; LABEL_SIZE];
    merge_block(&cells[LABEL_AT..HEADER_CHECKSUM_AT], &mut label);
    let mut stored_header_checksum = [0; 4];
    merge_block(
        &cells[HEADER_CHECKSUM_AT..DATA_CHECKSUM_AT],
        &mut stored_header_checksum,
    );
    let mut stored_data_checksum = [0; 4];
    merge_block(&cells[DATA_CHECKSUM_AT..DATA_AT], &mut stored_data_checksum);
    let mut data = [0; SECTOR_SIZE];
    merge_block(&cells[DATA_AT..], &mut data);

    let header = SectorHeader::from_bytes(info);
    let stored_header_checksum = u32::from_be_bytes(stored_header_checksum);
    let stored_data_checksum = u32::from_be_bytes(stored_data_checksum);
    let status = if header_checksum(header, &label) != stored_header_checksum {
        SectorStatus::HeaderChecksum
    } else if header.format != FORMAT_BYTE || usize::from(header.sector) >= SECTORS_PER_TRACK {
        SectorStatus::HeaderFields
    } else if checksum(&data) != stored_data_checksum {
        SectorStatus::DataChecksum
    } else {
        SectorStatus::Good
    };
    DecodedSector {
        bit_position: position,
        header,
        label,
        header_checksum: stored_header_checksum,
        data_checksum: stored_data_checksum,
        data,
        status,
    }
}

/// Finds the sectors on a track and checks them.
///
/// The track is searched at every bit position, around the ring, for two
/// sync words `$4489` in a row; what follows them is decoded as a sector
/// (RKM Devices, appendix C, "Per-sector Organization"). The sectors need
/// not start on byte boundaries, need not be in order and need not be 11:
/// the appendix describes how a track is read "starting at a random
/// position" and how a rewritten track starts with whichever sector was
/// found first. Every sector found is reported with its status, the bad
/// ones as well. Nothing is assumed about the gap.
///
/// The function never panics, whatever the track holds, and its cost grows
/// with the length of the track only.
///
// UNDOCUMENTED: what the operating system requires of the two null bytes in
// front of the sync words (it has an error "Error in sector preamble", RKM
// Devices, Trackdisk, "Trackdisk Device Error Codes", without a definition).
// Here they are not looked at.
//
// UNDOCUMENTED: what happens with more than two sync words in a row. Here
// the sector starts after the last one: a pair that is followed by another
// sync word is passed over.
pub fn decode_track(track: &MfmTrack) -> Result<DecodedTrack, DecodeError> {
    let len = track.bit_len();
    if len < SECTOR_MFM_BITS {
        return Err(DecodeError::TooShort { bits: len });
    }
    let mut sectors = Vec::new();
    // The 32 cells that start at `position`, and the place of the cell that
    // enters the window next.
    let mut window = u32::from(track.word(0)) << 16 | u32::from(track.word(16));
    let mut next = 32 % len;
    for position in 0..len {
        if window == SYNC_PAIR && track.word(next) != SYNC_WORD {
            sectors.push(decode_sector(track, position));
        }
        window = window << 1 | u32::from(track.bit_within(next));
        next += 1;
        if next == len {
            next = 0;
        }
    }
    Ok(DecodedTrack { sectors })
}
