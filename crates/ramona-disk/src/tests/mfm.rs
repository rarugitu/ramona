//! Tests of the track encoding.
//!
//! The expected values come from the manuals that `mfm.rs` names, not from
//! the code under test: the MFM table, the words `$AAAA` and `$4489`, the
//! layout of a sector and the example of the sector offsets are all in
//! *Amiga ROM Kernel Reference Manual: Devices* (third edition), appendix C.
//! Where a test needs to read an encoded track, it does so with the small
//! readers below, which follow the wording of the appendix bit by bit and
//! share no code with the decoder.
//!
//! One thing is not from the Commodore manuals, because it is not in them:
//! the algorithm of the checksums. It is from "Amiga Disk Drives Inside and
//! Out" (Abacus, 1988), section 9.3.3, and the tests compute it on the
//! encoded cells of the track, as the book defines it.
//!
//! All sector data is made up by a pseudo-random generator.

use crate::adf::{ADF_SIZE, Adf, SECTOR_SIZE, SECTORS_PER_TRACK, TRACK_SIZE, TRACKS};
use crate::mfm::{
    BIT_CELL_NANOSECONDS, DecodeError, DecodedTrack, FORMAT_BYTE, LABEL_SIZE, MfmTrack,
    NOMINAL_GAP_BYTES, NOMINAL_TRACK_BITS, REVOLUTIONS_PER_MINUTE, SECTOR_MFM_BITS,
    SECTOR_MFM_BYTES, SYNC_WORD, SectorHeader, SectorSource, SectorStatus, checksum, decode_track,
    encode_sectors, encode_track, merge_odd_even, mfm_decode, mfm_decode_word, mfm_encode,
    mfm_encode_byte, split_odd_even,
};
use crate::testutil::{Random, random_disk};

// ---------------------------------------------------------------------------
// Helpers that follow the manual, independent of the code under test
// ---------------------------------------------------------------------------

/// Where the sectors of a nominal track start: after the gap.
const GAP_BITS: usize = NOMINAL_TRACK_BITS - SECTORS_PER_TRACK * SECTOR_MFM_BITS;

// The parts of a sector in bit cells from its first null byte (appendix C,
// "Per-sector Organization": 2 nulls, 2 sync bytes, a longword, 16 bytes,
// two longwords and 512 bytes, each twice as long in MFM).
const SYNC_CELLS: usize = 32;
const INFO_CELLS: usize = 64;
const LABEL_CELLS: usize = INFO_CELLS + 64;
const HEADER_CHECKSUM_CELLS: usize = LABEL_CELLS + 16 * LABEL_SIZE;
const DATA_CHECKSUM_CELLS: usize = HEADER_CHECKSUM_CELLS + 64;
const DATA_CELLS: usize = DATA_CHECKSUM_CELLS + 64;

/// The MFM table of the manuals, applied to one bit after another:
/// `1 -> 01`, `0 -> 10` if following a 0, `0 -> 00` if following a 1.
/// Returns the cells as a string of digits.
fn mfm_by_the_table(bits: &[bool], previous_bit: bool) -> String {
    let mut cells = String::new();
    let mut previous = previous_bit;
    for &bit in bits {
        cells.push_str(match (previous, bit) {
            (_, true) => "01",
            (false, false) => "10",
            (true, false) => "00",
        });
        previous = bit;
    }
    cells
}

/// The bits of a byte, the most significant first.
fn bits_of(byte: u8) -> Vec<bool> {
    (0..8).rev().map(|bit| byte >> bit & 1 != 0).collect()
}

/// The cells of a word as a string of digits.
fn digits(word: u16) -> String {
    format!("{word:016b}")
}

/// Reads `count` data bits from the cells that start at `position`: every
/// second cell, after its clock cell.
fn data_bits(track: &MfmTrack, position: usize, count: usize) -> Vec<bool> {
    (0..count)
        .map(|index| track.bit(position + 2 * index + 1))
        .collect()
}

/// Reads a longword or a block of `len` bytes that starts at `position`:
/// first all odd-numbered bits, then all even-numbered bits (appendix C,
/// "MFM Track Encoding").
fn read_block(track: &MfmTrack, position: usize, len: usize) -> Vec<u8> {
    let odd = data_bits(track, position, 4 * len);
    let even = data_bits(track, position + 8 * len, 4 * len);
    (0..len)
        .map(|byte| {
            let mut value = 0;
            for index in 0..4 {
                // Bits 7, 5, 3, 1 come from the first half, bits 6, 4, 2, 0
                // from the second.
                value |= u8::from(odd[4 * byte + index]) << (7 - 2 * index);
                value |= u8::from(even[4 * byte + index]) << (6 - 2 * index);
            }
            value
        })
        .collect()
}

/// The checksum as the book defines it, on the encoded form: the area is
/// encoded as its odd bits followed by its even bits, each data bit in the
/// low cell of a pair, and the encoded longwords are combined by
/// exclusive-or and masked with `$55555555`. (Clock bits are left out here;
/// the mask would remove them.) `data` is padded with zeros to a longword.
fn xor_of_longwords(data: &[u8]) -> u32 {
    let mut padded = data.to_vec();
    padded.resize(data.len().div_ceil(4) * 4, 0);
    // The data bits of the area, in order.
    let bits: Vec<bool> = padded
        .iter()
        .flat_map(|byte| (0..8).map(move |bit| byte & (0x80 >> bit) != 0))
        .collect();
    // Odd bits are the first, third, ... of each pair counted from the top
    // bit (bit 31 is odd); they come first, then the even bits.
    let odd = bits.iter().step_by(2);
    let even = bits.iter().skip(1).step_by(2);
    let cells: Vec<bool> = odd.chain(even).flat_map(|&bit| [false, bit]).collect();
    let mut sum = 0u32;
    for long in cells.chunks(32) {
        let word = long
            .iter()
            .fold(0u32, |word, &cell| word << 1 | u32::from(cell));
        sum ^= word;
    }
    sum & 0x5555_5555
}

/// The positions of the clock cells that do not follow the MFM rule, on a
/// ring whose first cell is a clock cell.
fn clock_violations(track: &MfmTrack) -> Vec<usize> {
    let len = track.bit_len();
    assert_eq!(len % 2, 0);
    (0..len)
        .step_by(2)
        .filter(|&position| {
            let before = track.bit(position + len - 1);
            let after = track.bit(position + 1);
            track.bit(position) != (!before && !after)
        })
        .collect()
}

/// The longest run of zero cells and the longest run of one cells on the
/// ring.
fn longest_runs(track: &MfmTrack) -> (usize, usize) {
    let len = track.bit_len();
    // Start behind a change of value, so that no run is cut in two.
    let start = (0..len)
        .find(|&position| track.bit(position) != track.bit(position + 1))
        .map_or(0, |position| position + 1);
    let mut longest = [0, 0];
    let mut run = 0;
    for offset in 0..len {
        let position = start + offset;
        if offset > 0 && track.bit(position) != track.bit(position - 1) {
            run = 0;
        }
        run += 1;
        let value = usize::from(track.bit(position));
        longest[value] = longest[value].max(run);
    }
    (longest[0], longest[1])
}

/// Every position at which the 16 cells are the sync word.
fn sync_positions(track: &MfmTrack) -> Vec<usize> {
    (0..track.bit_len())
        .filter(|&position| track.word(position) == SYNC_WORD)
        .collect()
}

fn random_track_data(random: &mut Random) -> [u8; TRACK_SIZE] {
    let mut data = [0; TRACK_SIZE];
    data.copy_from_slice(&random.bytes(TRACK_SIZE));
    data
}

fn flip(track: &mut MfmTrack, position: usize) {
    let value = track.bit(position);
    track.set_bit(position, !value);
}

/// A made-up sector for a track that the tests lay out themselves.
struct TestSector {
    header: SectorHeader,
    label: [u8; LABEL_SIZE],
    data: [u8; SECTOR_SIZE],
}

impl TestSector {
    fn random(random: &mut Random, track: u8, sector: u8, sectors_until_gap: u8) -> TestSector {
        let mut label = [0; LABEL_SIZE];
        label.copy_from_slice(&random.bytes(LABEL_SIZE));
        let mut data = [0; SECTOR_SIZE];
        data.copy_from_slice(&random.bytes(SECTOR_SIZE));
        TestSector {
            header: SectorHeader {
                format: FORMAT_BYTE,
                track,
                sector,
                sectors_until_gap,
            },
            label,
            data,
        }
    }
}

fn encode_test_sectors(gap_bytes: usize, sectors: &[TestSector]) -> MfmTrack {
    let sources: Vec<SectorSource<'_>> = sectors
        .iter()
        .map(|sector| SectorSource {
            header: sector.header,
            label: sector.label,
            data: &sector.data,
        })
        .collect();
    encode_sectors(gap_bytes, &sources)
}

/// What must hold for the result of decoding any track at all.
fn check_invariants(track: &MfmTrack, decoded: &DecodedTrack) {
    let len = track.bit_len();
    let mut last_position = None;
    for sector in &decoded.sectors {
        assert!(sector.bit_position < len);
        assert!(last_position < Some(sector.bit_position));
        last_position = Some(sector.bit_position);
        assert_eq!(track.word(sector.bit_position), SYNC_WORD);
        assert_eq!(track.word(sector.bit_position + 16), SYNC_WORD);
        assert_ne!(track.word(sector.bit_position + 32), SYNC_WORD);

        let mut header_area = sector.header.to_bytes().to_vec();
        header_area.extend_from_slice(&sector.label);
        let header_fits = xor_of_longwords(&header_area) == sector.header_checksum;
        let fields_fit = sector.header.format == FORMAT_BYTE
            && usize::from(sector.header.sector) < SECTORS_PER_TRACK;
        let data_fits = xor_of_longwords(&sector.data) == sector.data_checksum;
        let expected = match (header_fits, fields_fit, data_fits) {
            (false, _, _) => SectorStatus::HeaderChecksum,
            (true, false, _) => SectorStatus::HeaderFields,
            (true, true, false) => SectorStatus::DataChecksum,
            (true, true, true) => SectorStatus::Good,
        };
        assert_eq!(sector.status, expected);
        assert_eq!(sector.is_good(), expected == SectorStatus::Good);

        // The accessors agree with the list.
        let track_number = sector.header.track;
        assert!(decoded.good_count(track_number) <= SECTORS_PER_TRACK);
        if sector.is_good() {
            let first = decoded
                .good_sector(track_number, sector.header.sector)
                .expect("a good sector is found by its number");
            assert!(first.bit_position <= sector.bit_position);
        }
        if let Some(data) = decoded.track_data(track_number) {
            assert_eq!(decoded.good_count(track_number), SECTORS_PER_TRACK);
            assert_eq!(data.len(), TRACK_SIZE);
        }
    }
}

// ---------------------------------------------------------------------------
// The numbers
// ---------------------------------------------------------------------------

#[test]
fn the_numbers() {
    // Appendix C: 2 + 2 + 4 + 16 + 4 + 4 + 512 bytes, doubled by MFM.
    assert_eq!(SECTOR_MFM_BYTES, 1_088);
    assert_eq!(SECTOR_MFM_BITS, 8_704);
    assert_eq!(LABEL_SIZE, 16);
    assert_eq!(SYNC_WORD, 0x4489);
    assert_eq!(FORMAT_BYTE, 0xFF);
    // Two microseconds per cell (AHRM, ADKCON), 200 ms per revolution.
    assert_eq!(BIT_CELL_NANOSECONDS, 2_000);
    assert_eq!(REVOLUTIONS_PER_MINUTE, 300);
    assert_eq!(NOMINAL_TRACK_BITS, 100_000);
    // What 11 sectors leave of 12,500 bytes is the gap.
    assert_eq!(NOMINAL_GAP_BYTES, 266);
    assert_eq!(
        2 * NOMINAL_GAP_BYTES + SECTORS_PER_TRACK * SECTOR_MFM_BYTES,
        12_500
    );
    assert_eq!(GAP_BITS, 4_256);
}

// ---------------------------------------------------------------------------
// The MFM rule
// ---------------------------------------------------------------------------

#[test]
fn mfm_rule_for_every_pair_of_data_bits() {
    // The four cases of the table, each seen in a byte worked out by hand.
    //
    // A 0 after a 0 is 10: eight zeros after a zero are $AAAA, the value
    // appendix C gives for a null byte.
    assert_eq!(mfm_encode_byte(0x00, false), 0xAAAA);
    // A 0 after a 1 is 00: only the first pair changes.
    assert_eq!(mfm_encode_byte(0x00, true), 0x2AAA);
    // A 1 is 01, whatever comes before it.
    assert_eq!(mfm_encode_byte(0xFF, false), 0x5555);
    assert_eq!(mfm_encode_byte(0xFF, true), 0x5555);
    // 1000 0000 after a 0: 01 00 10 10 10 10 10 10.
    assert_eq!(mfm_encode_byte(0x80, false), 0b0100_1010_1010_1010);
    // 0000 0001 after a 1: 00 10 10 10 10 10 10 01.
    assert_eq!(mfm_encode_byte(0x01, true), 0b0010_1010_1010_1001);
    // 0101 1010 after a 0: 10 01 00 01 01 00 01 00.
    assert_eq!(mfm_encode_byte(0x5A, false), 0b1001_0001_0100_0100);
    // 1010 0001 after a 0: 01 00 01 00 10 10 10 01.
    assert_eq!(mfm_encode_byte(0xA1, false), 0x44A9);

    // Every byte after either bit, against the table applied bit by bit.
    for byte in 0..=255u8 {
        for previous in [false, true] {
            assert_eq!(
                digits(mfm_encode_byte(byte, previous)),
                mfm_by_the_table(&bits_of(byte), previous),
                "byte {byte:#04x} after {previous}"
            );
            assert_eq!(mfm_decode_word(mfm_encode_byte(byte, previous)), byte);
        }
    }
}

#[test]
fn mfm_never_has_two_ones_together_or_four_zeros() {
    // A consequence of the table, checked for every pair of bytes: a 1 cell
    // has zeros on both sides, and at most three zeros are in a row.
    for first in 0..=255u8 {
        for second in 0..=255u8 {
            for previous in [false, true] {
                let cells = mfm_encode(&[first, second], previous);
                let cells = u32::from_be_bytes([cells[0], cells[1], cells[2], cells[3]]);
                assert_eq!(cells & cells << 1, 0);
                let zeros = !cells;
                assert_eq!(zeros & zeros << 1 & zeros << 2 & zeros << 3, 0);
            }
        }
    }
}

#[test]
fn the_sync_word_is_a1_without_one_clock_bit() {
    // Appendix C: "MFM encoded A1 without a clock pulse (MFM = $4489)".
    let regular = mfm_encode_byte(0xA1, false);
    assert_eq!(regular, 0x44A9);
    let missing = regular ^ SYNC_WORD;
    assert_eq!(missing.count_ones(), 1);
    // The missing cell is a clock cell, and the data bits on both sides of
    // it are zeros: by the table it should be a 1.
    assert_eq!(missing & 0xAAAA, missing);
    assert_eq!(regular & missing, missing);
    assert_eq!(SYNC_WORD & (missing << 1 | missing >> 1), 0);
    // The data bits are untouched.
    assert_eq!(mfm_decode_word(SYNC_WORD), 0xA1);

    // So the sync word is not the MFM of any byte...
    for byte in 0..=255u8 {
        for previous in [false, true] {
            assert_ne!(mfm_encode_byte(byte, previous), SYNC_WORD);
        }
    }
    // ...and does not appear in the MFM of any three bytes at any position,
    // whether its cells are read as clock and data or as data and clock.
    let mut random = Random::new(0x4489);
    for _ in 0..20_000 {
        let bytes = random.bytes(3);
        let track = MfmTrack::from_bytes(mfm_encode(&bytes, random.below(2) == 1));
        for position in 0..=32 {
            assert_ne!(track.word(position), SYNC_WORD, "{bytes:02x?}");
        }
    }
}

#[test]
fn mfm_sequences() {
    assert_eq!(mfm_encode(&[], false), []);
    assert_eq!(mfm_encode(&[], true), []);
    // Two null bytes: "MFM = $AAAA each".
    assert_eq!(mfm_encode(&[0, 0], false), [0xAA, 0xAA, 0xAA, 0xAA]);
    // The last bit of a byte decides the first clock bit of the next one.
    assert_eq!(mfm_encode(&[0xFF, 0x00], false), [0x55, 0x55, 0x2A, 0xAA]);
    assert_eq!(mfm_encode(&[0xFE, 0x00], false), [0x55, 0x54, 0xAA, 0xAA]);
    assert_eq!(mfm_encode(&[0x00, 0x00], true), [0x2A, 0xAA, 0xAA, 0xAA]);

    assert_eq!(mfm_decode(&[]), []);
    assert_eq!(mfm_decode(&[0xAA]), []);
    assert_eq!(mfm_decode(&[0x44, 0x89]), [0xA1]);
    assert_eq!(mfm_decode(&[0x44, 0xA9, 0x55]), [0xA1]);
    // The clock cells do not matter to the decoder.
    assert_eq!(mfm_decode(&[0xFF, 0xFF, 0x00, 0x00]), [0xFF, 0x00]);

    let mut random = Random::new(1);
    for _ in 0..500 {
        let len = random.below(40);
        let data = random.bytes(len);
        let previous = random.below(2) == 1;
        let cells = mfm_encode(&data, previous);
        assert_eq!(cells.len(), 2 * data.len());
        assert_eq!(mfm_decode(&cells), data);
        // The whole sequence against the table.
        let bits: Vec<bool> = data.iter().flat_map(|&byte| bits_of(byte)).collect();
        let expected = mfm_by_the_table(&bits, previous);
        let found: String = cells.iter().map(|byte| format!("{byte:08b}")).collect();
        assert_eq!(found, expected);
    }
}

// ---------------------------------------------------------------------------
// Odd and even bits
// ---------------------------------------------------------------------------

#[test]
fn odd_and_even_bits_of_a_longword() {
    // Single bits: bit 31 is the first odd bit, bit 30 the first even bit,
    // bit 1 the last odd bit and bit 0 the last even bit.
    assert_eq!(split_odd_even(0x8000_0000), (0x8000, 0x0000));
    assert_eq!(split_odd_even(0x4000_0000), (0x0000, 0x8000));
    assert_eq!(split_odd_even(0x0000_0002), (0x0001, 0x0000));
    assert_eq!(split_odd_even(0x0000_0001), (0x0000, 0x0001));
    // All odd bits, all even bits.
    assert_eq!(split_odd_even(0xAAAA_AAAA), (0xFFFF, 0x0000));
    assert_eq!(split_odd_even(0x5555_5555), (0x0000, 0xFFFF));
    assert_eq!(split_odd_even(0), (0, 0));
    assert_eq!(split_odd_even(0xFFFF_FFFF), (0xFFFF, 0xFFFF));
    // The header of sector 0 of track 0: $FF, 0, 0, 11.
    //   1111 1111 0000 0000 0000 0000 0000 1011
    // odd bits (31, 29, ...):  1111 0000 0000 0011
    // even bits (30, 28, ...): 1111 0000 0000 0001
    assert_eq!(split_odd_even(0xFF00_000B), (0xF003, 0xF001));
    //   0001 0010 0011 0100 0101 0110 0111 1000
    // Of every byte, bits 7, 5, 3, 1 and bits 6, 4, 2, 0:
    //   $12: 0001 and 0100    $34: 0100 and 0110
    //   $56: 0001 and 1110    $78: 0110 and 1100
    assert_eq!(split_odd_even(0x1234_5678), (0x1416, 0x46EC));

    assert_eq!(merge_odd_even(0xF003, 0xF001), 0xFF00_000B);
    assert_eq!(merge_odd_even(0x1416, 0x46EC), 0x1234_5678);
    assert_eq!(merge_odd_even(0xFFFF, 0), 0xAAAA_AAAA);
    assert_eq!(merge_odd_even(0, 0xFFFF), 0x5555_5555);

    let mut random = Random::new(2);
    for _ in 0..2_000 {
        let long = random.next() as u32;
        let (odd, even) = split_odd_even(long);
        assert_eq!(merge_odd_even(odd, even), long);
        assert_eq!(odd.count_ones() + even.count_ones(), long.count_ones());
        let (odd, even) = (random.next() as u16, random.next() as u16);
        assert_eq!(split_odd_even(merge_odd_even(odd, even)), (odd, even));
    }
}

// ---------------------------------------------------------------------------
// The checksum ("Amiga Disk Drives Inside and Out", section 9.3.3)
// ---------------------------------------------------------------------------

#[test]
fn the_checksum_of_a_hand_computed_block() {
    assert_eq!(checksum(&[]), 0);
    // $80000000: one odd bit (bit 31). Encoded, the odd half is $40000000
    // and the even half is 0.
    assert_eq!(checksum(&[0x80, 0, 0, 0]), 0x4000_0000);
    // $00000001: one even bit (bit 0), which stays where it is.
    assert_eq!(checksum(&[0, 0, 0, 1]), 0x0000_0001);
    // $00000003: bit 1 (odd) lands on bit 0 as well, and the two cancel.
    assert_eq!(checksum(&[0, 0, 0, 3]), 0);
    // $FF000000: odd half $55000000, even half $55000000: they cancel.
    assert_eq!(checksum(&[0xFF, 0, 0, 0]), 0);
    // $AA000000 has only odd bits: $55000000. $55000000 has only even bits.
    assert_eq!(checksum(&[0xAA, 0, 0, 0]), 0x5500_0000);
    assert_eq!(checksum(&[0x55, 0, 0, 0]), 0x5500_0000);
    // $12345678: the odd bits, moved one place down, are $01100114; the
    // even bits are $10145450. $01100114 xor $10145450 = $11045544.
    assert_eq!(checksum(&[0x12, 0x34, 0x56, 0x78]), 0x1104_5544);
    // A longword twice cancels out.
    assert_eq!(
        checksum(&[1, 2, 3, 4, 0xAA, 0, 0, 1, 1, 2, 3, 4]),
        0x5500_0001
    );
    // Bytes that do not fill a longword count as if zeros followed.
    assert_eq!(checksum(&[0xAA]), 0x5500_0000);
    assert_eq!(checksum(&[0, 0, 0, 1, 0xAA, 0x55]), 0x5555_0001);
    // The result never has a bit in a clock position.
    assert_eq!(checksum(&[0xFF; 512]) & 0xAAAA_AAAA, 0);

    // Any single wrong bit changes the checksum.
    let mut random = Random::new(3);
    let mut block = random.bytes(SECTOR_SIZE);
    let sum = checksum(&block);
    assert_eq!(sum, xor_of_longwords(&block));
    for bit in 0..8 * SECTOR_SIZE {
        block[bit / 8] ^= 0x80 >> (bit % 8);
        assert_ne!(checksum(&block), sum);
        block[bit / 8] ^= 0x80 >> (bit % 8);
    }
}

// ---------------------------------------------------------------------------
// The bit stream
// ---------------------------------------------------------------------------

#[test]
fn track_accessors() {
    let track = MfmTrack::from_bytes(vec![0x44, 0x89, 0xAA]);
    assert_eq!(track.bit_len(), 24);
    assert!(!track.is_empty());
    assert_eq!(track.as_bytes(), [0x44, 0x89, 0xAA]);
    assert!(!track.bit(0));
    assert!(track.bit(1));
    assert!(track.bit(15));
    assert!(track.bit(16));
    assert!(!track.bit(23));
    // Around the ring.
    assert_eq!(track.bit(24), track.bit(0));
    assert_eq!(track.bit(25), track.bit(1));
    assert_eq!(track.word(0), 0x4489);
    assert_eq!(track.word(8), 0x89AA);
    assert_eq!(track.word(4), 0x489A);
    assert_eq!(track.word(16), 0xAA44);
    assert_eq!(track.word(20), 0xA448);
    assert_eq!(track.word(24), 0x4489);
    assert_eq!(track.word(24 * 1_000 + 8), 0x89AA);
    // Positions at the end of the number range do not upset anything.
    let _ = track.bit(usize::MAX);
    let _ = track.word(usize::MAX);
    let mut bytes = [0; 5];
    track.read_bytes(8, &mut bytes);
    assert_eq!(bytes, [0x89, 0xAA, 0x44, 0x89, 0xAA]);
    track.read_bytes(usize::MAX, &mut bytes);

    assert_eq!(
        MfmTrack::from_words(&[0x4489, 0xAAAA]).as_bytes(),
        [0x44, 0x89, 0xAA, 0xAA]
    );
    assert_eq!(MfmTrack::from_words(&[]).bit_len(), 0);
}

#[test]
fn track_lengths_that_are_not_whole_bytes() {
    assert!(MfmTrack::new(vec![0xFF], 9).is_none());
    assert!(MfmTrack::new(vec![], 1).is_none());
    assert!(MfmTrack::new(vec![0xFF; 2], usize::MAX).is_none());
    assert_eq!(MfmTrack::new(vec![], 0), Some(MfmTrack::default()));

    // 13 cells: 1111 1111 1111 1, the rest is dropped.
    let track = MfmTrack::new(vec![0xFF, 0xFF, 0xFF], 13).expect("enough bits");
    assert_eq!(track.bit_len(), 13);
    assert_eq!(track.as_bytes(), [0xFF, 0xF8]);
    // 3 cells: 101, then around again: 101 101 101 101 101 1.
    let track = MfmTrack::new(vec![0b1010_0000], 3).expect("enough bits");
    assert_eq!(track.word(0), 0b1011_0110_1101_1011);
    assert_eq!(track.word(1), 0b0110_1101_1011_0110);
    assert!(track.bit(3));
    assert!(!track.bit(4));
    let mut bytes = [0; 2];
    track.read_bytes(2, &mut bytes);
    assert_eq!(bytes, [0b1101_1011, 0b0110_1101]);
}

#[test]
fn an_empty_track_reads_as_zeros() {
    let mut track = MfmTrack::default();
    assert!(track.is_empty());
    assert_eq!(track.bit_len(), 0);
    assert_eq!(track.as_bytes(), []);
    assert!(!track.bit(0));
    assert!(!track.bit(usize::MAX));
    assert_eq!(track.word(0), 0);
    assert_eq!(track.word(12_345), 0);
    let mut bytes = [0xFF; 3];
    track.read_bytes(7, &mut bytes);
    assert_eq!(bytes, [0; 3]);
    track.set_bit(5, true);
    track.write_word(5, 0xFFFF);
    assert!(track.is_empty());
    assert!(track.rotated(3).is_empty());
    assert_eq!(MfmTrack::from_bytes(Vec::new()), track);
}

#[test]
fn words_bytes_and_rotation_agree_with_single_bits() {
    let mut random = Random::new(4);
    for round in 0..300 {
        let bit_len = 1 + random.below(if round < 150 { 70 } else { 700 });
        let track = MfmTrack::new(random.bytes(bit_len.div_ceil(8)), bit_len).expect("enough bits");
        assert_eq!(track.bit_len(), bit_len);
        for position in 0..bit_len + 20 {
            let mut word = 0;
            for offset in 0..16 {
                word = word << 1 | u16::from(track.bit(position + offset));
            }
            assert_eq!(track.word(position), word);
        }
        let position = random.below(3 * bit_len);
        let mut bytes = [0; 7];
        track.read_bytes(position, &mut bytes);
        for (index, byte) in bytes.iter().enumerate() {
            assert_eq!(*byte, (track.word(position + 8 * index) >> 8) as u8);
        }

        let by = random.below(3 * bit_len);
        let rotated = track.rotated(by);
        assert_eq!(rotated.bit_len(), bit_len);
        for position in 0..bit_len {
            assert_eq!(rotated.bit(position), track.bit(position + by));
        }
        assert_eq!(rotated.rotated(bit_len - by % bit_len), track);
        assert_eq!(track.rotated(0), track);
        assert_eq!(track.rotated(bit_len), track);
    }
}

#[test]
fn writing_bits_and_words() {
    let mut track = MfmTrack::from_bytes(vec![0; 4]);
    track.set_bit(0, true);
    track.set_bit(9, true);
    track.set_bit(31 + 32, true);
    assert_eq!(track.as_bytes(), [0x80, 0x40, 0x00, 0x01]);
    track.set_bit(0, false);
    track.set_bit(0, false);
    assert_eq!(track.as_bytes(), [0x00, 0x40, 0x00, 0x01]);
    track.write_word(4, 0x4489);
    assert_eq!(track.as_bytes(), [0x04, 0x48, 0x90, 0x01]);
    assert_eq!(track.word(4), 0x4489);
    // Across the end of the ring.
    track.write_word(24, 0xF00F);
    assert_eq!(track.as_bytes(), [0x0F, 0x48, 0x90, 0xF0]);
    assert_eq!(track.word(24), 0xF00F);

    // On a ring that is not made of whole bytes, the spare bits stay zero.
    let mut track = MfmTrack::new(vec![0; 3], 19).expect("enough bits");
    track.write_word(10, 0xFFFF);
    assert_eq!(track.as_bytes(), [0xFE, 0x3F, 0xE0]);
    let mut random = Random::new(5);
    for _ in 0..200 {
        let position = random.below(100);
        let word = random.next() as u16;
        track.write_word(position, word);
        assert_eq!(track.word(position), word);
        assert_eq!(track.as_bytes()[2] & 0x1F, 0);
    }
}

// ---------------------------------------------------------------------------
// The structure of an encoded track
// ---------------------------------------------------------------------------

/// A few tracks with different data and numbers.
fn sample_tracks() -> Vec<([u8; TRACK_SIZE], u8)> {
    let mut random = Random::new(6);
    let mut tracks = vec![
        ([0x00; TRACK_SIZE], 0),
        ([0xFF; TRACK_SIZE], 0),
        ([0x00; TRACK_SIZE], 159),
        ([0xFF; TRACK_SIZE], 255),
        ([0x55; TRACK_SIZE], 1),
        ([0xAA; TRACK_SIZE], 2),
    ];
    for track_number in [0, 1, 2, 79, 80, 158, 159] {
        tracks.push((random_track_data(&mut random), track_number));
    }
    tracks
}

#[test]
fn length_gap_and_start_of_every_sector() {
    for (data, track_number) in sample_tracks() {
        let track = encode_track(&data, track_number);
        assert_eq!(track.bit_len(), 100_000);
        assert_eq!(track.as_bytes().len(), 12_500);

        // "Nulls written as a gap, then 11 ... sectors of data." A null is
        // $AAAA; only the very first cell depends on what comes before it,
        // which on a ring is the end of the track.
        let gap = &track.as_bytes()[..GAP_BITS / 8];
        assert!(gap[0] == 0xAA || gap[0] == 0x2A);
        assert!(gap[1..].iter().all(|&byte| byte == 0xAA));

        // "No gaps written between sectors": each sector follows the one
        // before it, and starts with two nulls and two sync words.
        for sector in 0..SECTORS_PER_TRACK {
            let start = GAP_BITS + sector * SECTOR_MFM_BITS;
            let first = track.word(start);
            if sector == 0 {
                // After the nulls of the gap.
                assert_eq!(first, 0xAAAA);
            } else {
                // After the last data bit of the sector before: bit 0 of
                // its last byte, since the even bits come last.
                let last_bit = data[sector * SECTOR_SIZE - 1] & 1 != 0;
                assert_eq!(first, if last_bit { 0x2AAA } else { 0xAAAA });
            }
            assert_eq!(track.word(start + 16), 0xAAAA);
            assert_eq!(track.word(start + 32), 0x4489);
            assert_eq!(track.word(start + 48), 0x4489);
        }
    }
}

#[test]
fn the_first_bytes_of_a_track_worked_out_by_hand() {
    // Sector 0 of track 0, up to the end of its label. None of this depends
    // on the checksums.
    let track = encode_track(&[0; TRACK_SIZE], 0);
    let mut expected = vec![
        // Two nulls, two sync words.
        0xAA, 0xAA, 0xAA, 0xAA, 0x44, 0x89, 0x44, 0x89,
        // $FF, 0, 0, 11. Odd bits 1111 0000 0000 0011 after the 1 that ends
        // the sync word: 01 01 01 01 00 10 10 10 10 10 10 10 10 10 01 01.
        0x55, 0x2A, 0xAA, 0xA5,
        // Even bits 1111 0000 0000 0001 after a 1:
        // 01 01 01 01 00 10 10 10 10 10 10 10 10 10 10 01.
        0x55, 0x2A, 0xAA, 0xA9,
        // 16 bytes of label, all zero, after a 1: 00 10 10 10 and so on.
        0x2A,
    ];
    expected.resize(8 + 8 + 32, 0xAA);
    let mut found = vec![0; expected.len()];
    track.read_bytes(GAP_BITS, &mut found);
    assert_eq!(found, expected);
}

#[test]
fn exactly_22_sync_words() {
    for (data, track_number) in sample_tracks() {
        let track = encode_track(&data, track_number);
        // Searched at every bit position, not only at whole bytes.
        let expected: Vec<usize> = (0..SECTORS_PER_TRACK)
            .flat_map(|sector| {
                let start = GAP_BITS + sector * SECTOR_MFM_BITS;
                [start + 32, start + 48]
            })
            .collect();
        assert_eq!(expected.len(), 22);
        assert_eq!(sync_positions(&track), expected);
    }
}

#[test]
fn clock_bits_follow_the_rule_everywhere_but_in_the_sync_words() {
    for (data, track_number) in sample_tracks() {
        let track = encode_track(&data, track_number);
        // The rule is checked for every clock cell of the ring: between the
        // parts of a sector, between the sectors, between the last sector
        // and the gap across the end of the track. The only cells that break
        // it are the 22 missing clock bits of the sync words, the eleventh
        // cell of each.
        let expected: Vec<usize> = (0..SECTORS_PER_TRACK)
            .flat_map(|sector| {
                let start = GAP_BITS + sector * SECTOR_MFM_BITS;
                [start + 32 + 10, start + 48 + 10]
            })
            .collect();
        let violations = clock_violations(&track);
        assert_eq!(violations, expected);
        for position in violations {
            assert!(!track.bit(position - 1));
            assert!(!track.bit(position));
            assert!(!track.bit(position + 1));
        }
        // Never two ones together and never more than three zeros in a
        // row, the sync words included.
        let (zeros, ones) = longest_runs(&track);
        assert_eq!(ones, 1);
        assert!(zeros <= 3, "{zeros} zero cells in a row");
    }
}

#[test]
fn the_end_of_the_track_meets_its_start() {
    // The first cell of the track is the clock bit of a null. The data bit
    // before it is the last one of the track: bit 0 of the last data byte.
    let mut data = [0; TRACK_SIZE];
    assert_eq!(encode_track(&data, 0).as_bytes()[0], 0xAA);
    data[TRACK_SIZE - 1] = 0x01;
    assert_eq!(encode_track(&data, 0).as_bytes()[0], 0x2A);
    data[TRACK_SIZE - 1] = 0xFE;
    assert_eq!(encode_track(&data, 0).as_bytes()[0], 0xAA);
    // The last cell of the track is that data bit.
    assert!(!encode_track(&data, 0).bit(NOMINAL_TRACK_BITS - 1));
    data[TRACK_SIZE - 1] = 0xFF;
    assert!(encode_track(&data, 0).bit(NOMINAL_TRACK_BITS - 1));
}

#[test]
fn header_fields_checksums_and_data_of_every_sector() {
    let mut random = Random::new(7);
    for track_number in [0, 1, 2, 3, 78, 79, 80, 81, 158, 159, 200, 255] {
        let data = random_track_data(&mut random);
        let track = encode_track(&data, track_number);
        for sector in 0..SECTORS_PER_TRACK {
            let start = GAP_BITS + sector * SECTOR_MFM_BITS;
            // Format byte, track number, sector number, and the sectors
            // until the end of the write: 11, 10, 9 ... 1 as in the example
            // of appendix C.
            let info = read_block(&track, start + INFO_CELLS, 4);
            assert_eq!(
                info,
                [0xFF, track_number, sector as u8, (11 - sector) as u8],
                "track {track_number}, sector {sector}"
            );
            let label = read_block(&track, start + LABEL_CELLS, LABEL_SIZE);
            assert_eq!(label, [0; LABEL_SIZE]);
            let stored = &data[sector * SECTOR_SIZE..(sector + 1) * SECTOR_SIZE];
            assert_eq!(read_block(&track, start + DATA_CELLS, SECTOR_SIZE), stored);

            // The checksums, as the book defines them.
            let header_checksum = read_block(&track, start + HEADER_CHECKSUM_CELLS, 4);
            let mut header_area = info.clone();
            header_area.extend_from_slice(&label);
            assert_eq!(
                header_checksum,
                xor_of_longwords(&header_area).to_be_bytes()
            );
            let data_checksum = read_block(&track, start + DATA_CHECKSUM_CELLS, 4);
            assert_eq!(data_checksum, xor_of_longwords(stored).to_be_bytes());

            // The same once more, straight from the cells of the track: the
            // exclusive-or of the 40 encoded bytes of the header (10
            // longwords) and of the 1,024 encoded bytes of the data (256
            // longwords), with the clock bits masked out.
            let sum_of_cells = |from: usize, longs: usize| {
                (0..longs).fold(0u32, |sum, index| {
                    let high = u32::from(track.word(from + 32 * index));
                    let low = u32::from(track.word(from + 32 * index + 16));
                    sum ^ (high << 16 | low)
                }) & 0x5555_5555
            };
            assert_eq!(
                header_checksum,
                sum_of_cells(start + INFO_CELLS, 10).to_be_bytes()
            );
            assert_eq!(
                data_checksum,
                sum_of_cells(start + DATA_CELLS, 256).to_be_bytes()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------

#[test]
fn round_trip() {
    let mut random = Random::new(8);
    for track_number in [0, 1, 40, 79, 80, 159, 255] {
        let data = random_track_data(&mut random);
        let track = encode_track(&data, track_number);
        let decoded = decode_track(&track).expect("long enough");
        check_invariants(&track, &decoded);

        assert_eq!(decoded.sectors.len(), SECTORS_PER_TRACK);
        for (number, sector) in decoded.sectors.iter().enumerate() {
            assert_eq!(sector.status, SectorStatus::Good);
            assert!(sector.is_good());
            assert_eq!(
                sector.bit_position,
                GAP_BITS + number * SECTOR_MFM_BITS + SYNC_CELLS
            );
            assert_eq!(
                sector.header,
                SectorHeader {
                    format: 0xFF,
                    track: track_number,
                    sector: number as u8,
                    sectors_until_gap: (11 - number) as u8,
                }
            );
            assert_eq!(sector.label, [0; LABEL_SIZE]);
            assert_eq!(
                sector.data,
                data[number * SECTOR_SIZE..(number + 1) * SECTOR_SIZE]
            );
            let found = decoded
                .good_sector(track_number, number as u8)
                .expect("every sector is there");
            assert_eq!(found, sector);
        }
        assert_eq!(decoded.good_count(track_number), 11);
        assert_eq!(decoded.track_data(track_number), Some(data));

        // Asked for another track, the sectors are not there.
        let other = track_number.wrapping_add(1);
        assert_eq!(decoded.good_count(other), 0);
        assert!(decoded.good_sector(other, 0).is_none());
        assert!(decoded.track_data(other).is_none());
        assert!(decoded.good_sector(track_number, 11).is_none());
    }
}

#[test]
fn round_trip_at_any_bit_offset() {
    // "The Amiga does a full track read starting at a random position on
    // the track" (appendix C).
    let mut random = Random::new(9);
    let data = random_track_data(&mut random);
    let track = encode_track(&data, 33);
    let mut offsets = vec![
        1,
        2,
        7,
        8,
        9,
        15,
        16,
        17,
        31,
        GAP_BITS - 1,
        GAP_BITS,
        GAP_BITS + 1,
        GAP_BITS + SYNC_CELLS + 5,
        GAP_BITS + 3 * SECTOR_MFM_BITS + 4_001,
        NOMINAL_TRACK_BITS - 1,
        NOMINAL_TRACK_BITS,
        NOMINAL_TRACK_BITS + 3,
    ];
    for _ in 0..25 {
        offsets.push(random.below(NOMINAL_TRACK_BITS));
    }
    for offset in offsets {
        let rotated = track.rotated(offset);
        let decoded = decode_track(&rotated).expect("long enough");
        check_invariants(&rotated, &decoded);
        assert_eq!(decoded.sectors.len(), 11, "offset {offset}");
        assert_eq!(decoded.track_data(33), Some(data), "offset {offset}");
        for sector in &decoded.sectors {
            let original =
                GAP_BITS + usize::from(sector.header.sector) * SECTOR_MFM_BITS + SYNC_CELLS;
            assert_eq!(
                sector.bit_position,
                (original + NOMINAL_TRACK_BITS - offset % NOMINAL_TRACK_BITS) % NOMINAL_TRACK_BITS
            );
        }
    }
}

#[test]
fn a_track_length_that_is_not_whole_bytes() {
    // Three more cells than the nominal track, so that after a rotation the
    // sectors lie across the byte boundaries of the buffer and the ring
    // closes inside a byte.
    let mut random = Random::new(10);
    let data = random_track_data(&mut random);
    let mut bytes = encode_track(&data, 5).as_bytes().to_vec();
    bytes.push(0);
    let track = MfmTrack::new(bytes, NOMINAL_TRACK_BITS + 3).expect("enough bits");
    for offset in [0, 1, 5, 50_001, 99_999, 100_002] {
        let rotated = track.rotated(offset);
        assert_eq!(rotated.bit_len(), 100_003);
        let decoded = decode_track(&rotated).expect("long enough");
        check_invariants(&rotated, &decoded);
        assert_eq!(decoded.track_data(5), Some(data), "offset {offset}");
    }
}

#[test]
fn a_rewritten_track_starts_with_another_sector() {
    // Appendix C: after "a sample read of this track" that began with
    // sector 9, the "result of track re-aligning" is
    //   <GAP>|sector9|sector10|sector0|...|sector8|
    // with the "new sectors till end of write" 11, 10, 9 ... 1.
    let mut random = Random::new(11);
    let order = [9u8, 10, 0, 1, 2, 3, 4, 5, 6, 7, 8];
    let sectors: Vec<TestSector> = order
        .iter()
        .enumerate()
        .map(|(place, &number)| TestSector::random(&mut random, 17, number, (11 - place) as u8))
        .collect();
    let track = encode_test_sectors(NOMINAL_GAP_BYTES, &sectors);
    assert_eq!(track.bit_len(), NOMINAL_TRACK_BITS);
    assert_eq!(clock_violations(&track).len(), 22);

    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    assert_eq!(decoded.sectors.len(), 11);
    for (place, (found, written)) in decoded.sectors.iter().zip(&sectors).enumerate() {
        assert_eq!(found.status, SectorStatus::Good);
        assert_eq!(found.header, written.header);
        assert_eq!(found.header.sector, order[place]);
        assert_eq!(usize::from(found.header.sectors_until_gap), 11 - place);
        // The labels come back as well.
        assert_eq!(found.label, written.label);
        assert_eq!(found.data, written.data);
    }
    // The data comes out in the order of the sector numbers.
    let data = decoded.track_data(17).expect("all sectors are good");
    for written in &sectors {
        let at = usize::from(written.header.sector) * SECTOR_SIZE;
        assert_eq!(data[at..at + SECTOR_SIZE], written.data);
    }
}

#[test]
fn fewer_sectors_than_a_track_has() {
    let mut random = Random::new(12);
    let sectors = [
        TestSector::random(&mut random, 3, 4, 3),
        TestSector::random(&mut random, 3, 5, 2),
        TestSector::random(&mut random, 3, 6, 1),
    ];
    let track = encode_test_sectors(100, &sectors);
    assert_eq!(track.bit_len(), 8 * 200 + 3 * SECTOR_MFM_BITS);
    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    assert_eq!(decoded.sectors.len(), 3);
    assert_eq!(decoded.good_count(3), 3);
    assert!(decoded.track_data(3).is_none());
    for written in &sectors {
        let found = decoded
            .good_sector(3, written.header.sector)
            .expect("the sector is there");
        assert_eq!(found.data, written.data);
        assert_eq!(found.label, written.label);
    }
    assert!(decoded.good_sector(3, 0).is_none());

    // A ring of exactly one sector, without any gap: the smallest track
    // that is searched.
    let single = [TestSector::random(&mut random, 9, 10, 1)];
    let track = encode_test_sectors(0, &single);
    assert_eq!(track.bit_len(), SECTOR_MFM_BITS);
    assert!(clock_violations(&track).len() == 2);
    for offset in [0, 1, 63, 64, 4_000, 8_703] {
        let rotated = track.rotated(offset);
        let decoded = decode_track(&rotated).expect("long enough");
        check_invariants(&rotated, &decoded);
        assert_eq!(decoded.sectors.len(), 1);
        assert_eq!(decoded.sectors[0].status, SectorStatus::Good);
        assert_eq!(decoded.sectors[0].data, single[0].data);
    }
}

#[test]
fn the_same_sector_twice() {
    // The first good one on the track is the one that is used.
    let mut random = Random::new(13);
    let sectors = [
        TestSector::random(&mut random, 1, 2, 2),
        TestSector::random(&mut random, 1, 2, 1),
    ];
    let mut track = encode_test_sectors(4, &sectors);
    let decoded = decode_track(&track).expect("long enough");
    assert_eq!(decoded.sectors.len(), 2);
    assert_eq!(decoded.good_count(1), 1);
    assert_eq!(
        decoded.good_sector(1, 2).expect("found").data,
        sectors[0].data
    );
    // With the first one damaged, it is the second.
    flip(&mut track, 8 * 8 + DATA_CELLS + 1);
    let decoded = decode_track(&track).expect("long enough");
    assert_eq!(decoded.sectors[0].status, SectorStatus::DataChecksum);
    assert_eq!(
        decoded.good_sector(1, 2).expect("found").data,
        sectors[1].data
    );
}

#[test]
fn headers_that_are_not_of_a_standard_sector() {
    let mut random = Random::new(14);
    // The checksums of these sectors are right; the fields are not.
    let mut other_format = TestSector::random(&mut random, 0, 0, 3);
    other_format.header.format = 0x00;
    let sector_eleven = TestSector::random(&mut random, 0, 11, 2);
    let sector_255 = TestSector::random(&mut random, 0, 255, 1);
    let good = TestSector::random(&mut random, 0, 10, 0);
    let track = encode_test_sectors(10, &[other_format, sector_eleven, sector_255, good]);
    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    let statuses: Vec<SectorStatus> = decoded.sectors.iter().map(|found| found.status).collect();
    assert_eq!(
        statuses,
        [
            SectorStatus::HeaderFields,
            SectorStatus::HeaderFields,
            SectorStatus::HeaderFields,
            SectorStatus::Good,
        ]
    );
    assert_eq!(decoded.sectors[0].header.format, 0x00);
    assert_eq!(decoded.sectors[1].header.sector, 11);
    assert_eq!(decoded.good_count(0), 1);
    assert!(decoded.good_sector(0, 0).is_none());
    assert!(decoded.good_sector(0, 11).is_none());
    assert!(decoded.good_sector(0, 255).is_none());
    // The sectors-until-gap value is reported and not judged.
    assert_eq!(decoded.sectors[3].header.sectors_until_gap, 0);
}

#[test]
fn more_than_two_sync_words_in_a_row() {
    let mut random = Random::new(15);
    let data = random_track_data(&mut random);
    let mut track = encode_track(&data, 0);
    // The second null byte of sector 4 becomes a third sync word, and the
    // whole preamble of sector 7 becomes two more.
    let fourth = GAP_BITS + 4 * SECTOR_MFM_BITS;
    track.write_word(fourth + 16, SYNC_WORD);
    let seventh = GAP_BITS + 7 * SECTOR_MFM_BITS;
    track.write_word(seventh, SYNC_WORD);
    track.write_word(seventh + 16, SYNC_WORD);
    assert_eq!(sync_positions(&track).len(), 25);

    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    assert_eq!(decoded.sectors.len(), 11);
    assert_eq!(decoded.sectors[4].bit_position, fourth + SYNC_CELLS);
    assert_eq!(decoded.sectors[7].bit_position, seventh + SYNC_CELLS);
    assert_eq!(decoded.track_data(0), Some(data));
}

#[test]
fn a_single_sync_word_is_not_a_sector() {
    let mut random = Random::new(16);
    let data = random_track_data(&mut random);
    let mut track = encode_track(&data, 0);
    // One sync word in the gap, and the first sync word of sector 2 gone.
    track.write_word(100, SYNC_WORD);
    track.write_word(GAP_BITS + 2 * SECTOR_MFM_BITS + SYNC_CELLS, 0xAAAA);
    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    assert_eq!(decoded.sectors.len(), 10);
    assert_eq!(decoded.good_count(0), 10);
    assert!(decoded.good_sector(0, 2).is_none());
    assert!(decoded.track_data(0).is_none());
}

/// What a single wrong bit cell at `offset` cells into a sector must lead
/// to, by the part of the sector it is in.
#[derive(Debug, PartialEq)]
enum Expected {
    /// The data bits are untouched, and the sector is as good as before.
    Unharmed,
    /// A sync word is broken: the sector is not found at all.
    Missing,
    /// A bit of the header, of the label or of the header checksum.
    HeaderChecksum,
    /// A bit of the data or of the data-area checksum.
    DataChecksum,
}

fn expected_after_flip(offset: usize) -> Expected {
    if offset < SYNC_CELLS {
        // The two null bytes are not looked at by the decoder.
        Expected::Unharmed
    } else if offset < INFO_CELLS {
        Expected::Missing
    } else if offset.is_multiple_of(2) {
        // A clock cell: the decoder reads the data cells only.
        Expected::Unharmed
    } else if offset < DATA_CHECKSUM_CELLS {
        Expected::HeaderChecksum
    } else {
        Expected::DataChecksum
    }
}

#[test]
fn every_single_wrong_bit_of_a_sector() {
    // A short track of a gap and two sectors. Every bit cell of the first
    // sector and of the gap is turned over, one at a time.
    let mut random = Random::new(17);
    let sectors = [
        TestSector::random(&mut random, 42, 6, 2),
        TestSector::random(&mut random, 42, 7, 1),
    ];
    let gap_cells = 8 * 2 * 6;
    let pristine = encode_test_sectors(6, &sectors);
    assert_eq!(pristine.bit_len(), gap_cells + 2 * SECTOR_MFM_BITS);
    let mut seen = [0usize; 4];

    for position in 0..gap_cells + SECTOR_MFM_BITS {
        let mut track = pristine.clone();
        flip(&mut track, position);
        let decoded = decode_track(&track).expect("long enough");

        // Whatever happened, nothing wrong is passed off as good.
        for found in &decoded.sectors {
            if found.is_good() {
                let written = &sectors[usize::from(found.header.sector) - 6];
                assert_eq!(found.header, written.header, "cell {position}");
                assert_eq!(found.label, written.label, "cell {position}");
                assert_eq!(found.data, written.data, "cell {position}");
            }
        }
        // The second sector is not touched.
        assert!(decoded.good_sector(42, 7).is_some(), "cell {position}");

        let expected = if position < gap_cells {
            Expected::Unharmed
        } else {
            expected_after_flip(position - gap_cells)
        };
        match expected {
            Expected::Unharmed => {
                assert_eq!(decoded.sectors.len(), 2, "cell {position}");
                assert_eq!(decoded.good_count(42), 2, "cell {position}");
                seen[0] += 1;
            }
            Expected::Missing => {
                assert_eq!(decoded.sectors.len(), 1, "cell {position}");
                assert_eq!(decoded.sectors[0].header.sector, 7);
                seen[1] += 1;
            }
            Expected::HeaderChecksum => {
                assert_eq!(decoded.sectors.len(), 2, "cell {position}");
                assert_eq!(
                    decoded.sectors[0].status,
                    SectorStatus::HeaderChecksum,
                    "cell {position}"
                );
                assert!(decoded.good_sector(42, 6).is_none());
                seen[2] += 1;
            }
            Expected::DataChecksum => {
                assert_eq!(decoded.sectors.len(), 2, "cell {position}");
                assert_eq!(
                    decoded.sectors[0].status,
                    SectorStatus::DataChecksum,
                    "cell {position}"
                );
                // The header is still right and says which sector is bad.
                assert_eq!(decoded.sectors[0].header, sectors[0].header);
                assert!(decoded.good_sector(42, 6).is_none());
                seen[3] += 1;
            }
        }
    }
    // Gap, nulls and all clock cells after the sync words; the sync words;
    // the data cells of header, label and header checksum; the data cells
    // of data checksum and data.
    assert_eq!(seen, [96 + 32 + 4_320, 32, 192, 4_128]);
}

#[test]
fn single_wrong_bits_on_a_whole_track() {
    let mut random = Random::new(18);
    let data = random_track_data(&mut random);
    let pristine = encode_track(&data, 77);
    for _ in 0..150 {
        let position = random.below(NOMINAL_TRACK_BITS);
        let mut track = pristine.clone();
        flip(&mut track, position);
        let decoded = decode_track(&track).expect("long enough");
        check_invariants(&track, &decoded);

        // Every sector that is reported as good is right.
        for found in &decoded.sectors {
            if found.is_good() {
                let at = usize::from(found.header.sector) * SECTOR_SIZE;
                assert_eq!(found.header.track, 77);
                assert_eq!(found.data, data[at..at + SECTOR_SIZE]);
            }
        }
        // At most the sector that was hit is lost, and it is lost exactly
        // when a sync word or a data cell was hit.
        let hit = position.checked_sub(GAP_BITS).map(|cells| {
            (
                cells / SECTOR_MFM_BITS,
                expected_after_flip(cells % SECTOR_MFM_BITS),
            )
        });
        match hit {
            None | Some((_, Expected::Unharmed)) => {
                assert_eq!(decoded.track_data(77), Some(data), "cell {position}");
            }
            Some((sector, _)) => {
                assert_eq!(decoded.good_count(77), 10, "cell {position}");
                assert!(decoded.good_sector(77, sector as u8).is_none());
                assert!(decoded.track_data(77).is_none());
            }
        }
    }
}

#[test]
fn tracks_too_short_to_hold_a_sector() {
    assert_eq!(
        decode_track(&MfmTrack::default()),
        Err(DecodeError::TooShort { bits: 0 })
    );
    assert_eq!(
        decode_track(&MfmTrack::from_bytes(vec![0x44, 0x89, 0x44, 0x89])),
        Err(DecodeError::TooShort { bits: 32 })
    );
    let almost = MfmTrack::new(vec![0xAA; SECTOR_MFM_BYTES], SECTOR_MFM_BITS - 1).expect("enough");
    let error = decode_track(&almost).expect_err("one cell short");
    assert_eq!(error, DecodeError::TooShort { bits: 8_703 });
    assert_eq!(
        error.to_string(),
        "the track has 8703 bit cells, fewer than the 8704 of one sector"
    );
    let enough = MfmTrack::from_bytes(vec![0xAA; SECTOR_MFM_BYTES]);
    assert_eq!(decode_track(&enough), Ok(DecodedTrack::default()));
}

#[test]
fn tracks_without_any_sector() {
    for byte in [0x00, 0xFF, 0xAA, 0x55, 0x44, 0x89] {
        let track = MfmTrack::from_bytes(vec![byte; 12_500]);
        assert_eq!(decode_track(&track), Ok(DecodedTrack::default()));
    }
    // Sync words and nothing else: there is no last one to start a sector.
    let track = MfmTrack::from_words(&[SYNC_WORD; 6_250]);
    assert_eq!(decode_track(&track), Ok(DecodedTrack::default()));

    // Pairs of sync words with zeros behind them: many sectors are found,
    // and none is good.
    let words: Vec<u16> = (0..6_250)
        .map(|index| if index % 3 == 2 { 0 } else { SYNC_WORD })
        .collect();
    let track = MfmTrack::from_words(&words);
    let decoded = decode_track(&track).expect("long enough");
    check_invariants(&track, &decoded);
    assert_eq!(decoded.sectors.len(), 6_250 / 3);
    assert!(decoded.sectors.iter().all(|found| !found.is_good()));
}

#[test]
fn random_garbage_does_not_upset_the_decoder() {
    let mut random = Random::new(19);
    for round in 0..300 {
        let len = match round % 6 {
            0 => random.below(64),
            1 => SECTOR_MFM_BYTES - 2 + random.below(5),
            2 => 12_500,
            _ => random.below(4_000),
        };
        let mut bytes = random.bytes(len);
        // Plant a few sync marks, so that there is something to decode.
        for _ in 0..random.below(6) {
            if len >= 4 {
                let at = random.below(len - 3);
                bytes[at..at + 4].copy_from_slice(&[0x44, 0x89, 0x44, 0x89]);
            }
        }
        let spare = random.below(8).min(8 * len);
        let track = MfmTrack::new(bytes, 8 * len - spare).expect("enough bits");
        match decode_track(&track) {
            Ok(decoded) => {
                assert!(track.bit_len() >= SECTOR_MFM_BITS);
                check_invariants(&track, &decoded);
            }
            Err(DecodeError::TooShort { bits }) => {
                assert_eq!(bits, track.bit_len());
                assert!(bits < SECTOR_MFM_BITS);
            }
        }
    }
}

/// The number of rounds of a fuzz-style test: `rounds`, unless the
/// environment variable `RAMONA_FUZZ_SCALE` gives a factor (see `fuzz.rs`).
fn scaled(rounds: usize) -> usize {
    let scale: usize = std::env::var("RAMONA_FUZZ_SCALE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    rounds * scale
}

#[test]
fn fuzz_damaged_tracks() {
    // Short valid tracks are changed at random, thousands of times, and
    // decoded. Nothing may panic, and every result must be consistent with
    // the bits that were decoded.
    let mut random = Random::new(20);
    let mut seeds = Vec::new();
    for count in 1..=3u8 {
        let sectors: Vec<TestSector> = (0..count)
            .map(|place| TestSector::random(&mut random, 100, place, count - place))
            .collect();
        seeds.push(encode_test_sectors(random.below(40), &sectors));
    }

    for _ in 0..scaled(3_000) {
        let seed = &seeds[random.below(seeds.len())];
        let mut bytes = seed.as_bytes().to_vec();
        let mut bit_len = seed.bit_len();
        for _ in 0..1 + random.below(3) {
            if bytes.is_empty() {
                break;
            }
            let at = random.below(bytes.len());
            match random.below(9) {
                0 => bytes[at] ^= 1 << random.below(8),
                1 => bytes[at] = random.byte(),
                2 => {
                    // A sync mark somewhere, on a byte boundary.
                    for (slot, byte) in bytes[at..].iter_mut().zip([0x44, 0x89, 0x44, 0x89]) {
                        *slot = byte;
                    }
                }
                3 => {
                    // A sync mark somewhere, at any bit position.
                    let mut track = MfmTrack::from_bytes(bytes);
                    let position = random.below(8 * track.as_bytes().len());
                    track.write_word(position, SYNC_WORD);
                    track.write_word(position + 16, SYNC_WORD);
                    bytes = track.as_bytes().to_vec();
                }
                4 => {
                    bytes.truncate(at);
                    bit_len = bit_len.min(8 * at);
                }
                5 => {
                    let end = (at + 1 + random.below(8)).min(bytes.len());
                    bytes.drain(at..end);
                    bit_len = bit_len.min(8 * bytes.len());
                }
                6 => {
                    let count = 1 + random.below(8);
                    let extra = random.bytes(count);
                    bit_len += 8 * extra.len();
                    bytes.splice(at..at, extra);
                }
                7 => bit_len = bit_len.saturating_sub(random.below(8)),
                _ => {
                    let end = (at + random.below(600)).min(bytes.len());
                    bytes[at..end].fill(if random.below(2) == 0 { 0x00 } else { 0xAA });
                }
            }
        }
        let track = MfmTrack::new(bytes, bit_len)
            .expect("enough bits")
            .rotated(random.below(64));
        match decode_track(&track) {
            Ok(decoded) => check_invariants(&track, &decoded),
            Err(DecodeError::TooShort { bits }) => assert!(bits < SECTOR_MFM_BITS),
        }
    }
}

#[test]
fn fuzz_round_trips() {
    // Random layouts: any number of sectors in any order with any header
    // bytes, any gap, read from any bit position.
    let mut random = Random::new(21);
    for _ in 0..scaled(400) {
        let count = 1 + random.below(4);
        let track_number = random.byte();
        let sectors: Vec<TestSector> = (0..count)
            .map(|_| {
                let (number, until_gap) = (random.byte(), random.byte());
                let mut sector = TestSector::random(&mut random, track_number, number, until_gap);
                if random.below(8) == 0 {
                    sector.header.format = random.byte();
                }
                sector
            })
            .collect();
        let track = encode_test_sectors(random.below(50), &sectors);
        assert_eq!(clock_violations(&track).len(), 2 * count);
        // With the standard format byte the sync words are the only places
        // where the cells read $4489. Another format byte can make the
        // cells read so once more, seven cells into the second sync word:
        // the header then begins with the bits that end the pattern.
        let syncs = sync_positions(&track).len();
        if sectors
            .iter()
            .all(|sector| sector.header.format == FORMAT_BYTE)
        {
            assert_eq!(syncs, 2 * count);
        } else {
            assert!((2 * count..=3 * count).contains(&syncs));
        }
        let offset = random.below(track.bit_len());
        let rotated = track.rotated(offset);
        let decoded = decode_track(&rotated).expect("long enough");
        check_invariants(&rotated, &decoded);
        assert_eq!(decoded.sectors.len(), count);

        // The sectors come back in the order of the ring, starting behind
        // the place where the reading began.
        let first = decoded
            .sectors
            .iter()
            .position(|found| found.bit_position + offset >= track.bit_len())
            .unwrap_or(0);
        for (place, written) in sectors.iter().enumerate() {
            let found = &decoded.sectors[(first + place) % count];
            assert_eq!(found.header, written.header);
            assert_eq!(found.label, written.label);
            assert_eq!(found.data, written.data);
            let standard = written.header.format == FORMAT_BYTE
                && usize::from(written.header.sector) < SECTORS_PER_TRACK;
            assert_eq!(
                found.status,
                if standard {
                    SectorStatus::Good
                } else {
                    SectorStatus::HeaderFields
                }
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Tracks of a disk image
// ---------------------------------------------------------------------------

#[test]
fn every_track_of_a_disk_image() {
    let disk = random_disk(22);
    let adf = Adf::new(&disk).expect("standard size");
    let mut rebuilt = Vec::with_capacity(ADF_SIZE);
    for number in 0..TRACKS {
        let track = adf.mfm_track(number).expect("in range");
        assert_eq!(track.bit_len(), NOMINAL_TRACK_BITS);
        if number % 16 == 0 {
            // The same as encoding the bytes of the track directly, with
            // the track number of the image as the number in the headers.
            let bytes: &[u8; TRACK_SIZE] = adf
                .track(number)
                .and_then(|bytes| bytes.try_into().ok())
                .expect("a whole track");
            assert_eq!(track, encode_track(bytes, number as u8));
        }
        let decoded = decode_track(&track).expect("long enough");
        assert_eq!(decoded.sectors.len(), SECTORS_PER_TRACK);
        for (sector, found) in decoded.sectors.iter().enumerate() {
            assert_eq!(usize::from(found.header.track), number);
            assert_eq!(usize::from(found.header.sector), sector);
            assert_eq!(found.data, adf.sector(number, sector).expect("in range"));
        }
        let data = decoded
            .track_data(number as u8)
            .expect("all sectors are good");
        rebuilt.extend_from_slice(&data);
    }
    assert!(rebuilt == disk);

    assert!(adf.mfm_track(160).is_none());
    assert!(adf.mfm_track(256).is_none());
    assert!(adf.mfm_track(usize::MAX).is_none());
}
