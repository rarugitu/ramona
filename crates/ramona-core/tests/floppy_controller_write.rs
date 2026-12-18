//! Writing, and getting what was written back out of the disk.
//!
//! "AHRM" is the Amiga Hardware Reference Manual, third edition; its
//! chapter 8, section "Floppy Disk Controller", unless another place is
//! given.

#[path = "floppy_common/mod.rs"]
mod common;

use common::*;
use ramona_core::floppy::{Disk, DiskDma, SaveReport, TrackContent};
use ramona_disk::adf::TRACK_SIZE;
use ramona_disk::mfm::{MfmTrack, decode_track, encode_track};

/// Where the tests keep the words to write, and where they read back to.
const WRITE_BUFFER: usize = 0x1000;
const READ_BUFFER: usize = 0x8000;

/// A track is 6,250 words. One word more is written: "the last three bits
/// of data sent to the disk" are lost (AHRM), and Abacus, section 9.4.3,
/// draws the conclusion: "the user must always transmit one word more than
/// the required data."
const TRACK_WRITE_WORDS: u16 = 6251;

/// Puts the bit stream of a freshly encoded track into memory, followed by
/// a word of gap.
fn load_track(m: &mut Machine, data: &[u8], track: usize) -> MfmTrack {
    let sectors: &[u8; TRACK_SIZE] = data.try_into().unwrap();
    let encoded = encode_track(sectors, track as u8);
    let mut words = words_from(&encoded, 0, 6250);
    words.push(0xAAAA);
    m.memory[WRITE_BUFFER..WRITE_BUFFER + words.len()].copy_from_slice(&words);
    encoded
}

/// Writes `words` words from the write buffer by DMA.
fn write_dma(m: &mut Machine, words: u16) {
    m.start_dma(WRITE_BUFFER, words, true);
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS), "DSKBLK never came");
    // "After the DMA is complete, set the DSKLEN register back to $4000".
    m.stop_dma();
}

/// Reads a track by DMA with WORDSYNC and decodes it.
fn read_track_data(m: &mut Machine, track: usize) -> Option<[u8; TRACK_SIZE]> {
    let words = 6250 + 544 + 16;
    m.write_reg(DSKSYNC, SYNC);
    m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
    m.start_dma(READ_BUFFER, words as u16, false);
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS), "DSKBLK never came");
    m.stop_dma();
    let read = MfmTrack::from_words(&m.memory[READ_BUFFER..READ_BUFFER + words]);
    decode_track(&read).unwrap().track_data(track as u8)
}

// Table 8-6: "WRITE Disk write (RAM -> disk if 1)". The words from memory
// go to the track as they are, a read brings the new sectors back, and the
// disk reports the track as written, so that the host can store it.
#[test]
fn written_track_reads_back_and_is_reported() {
    let old = synthetic_adf(200);
    let new = synthetic_adf(201);
    for slots in [SLOTS_FIGURE, SLOTS_SPREAD] {
        for (cylinder, side) in [(0u8, 0u8), (17, 1), (79, 1)] {
            let track = 2 * usize::from(cylinder) + usize::from(side);
            let mut m = Machine::with_disk(&old);
            m.slots = slots;
            m.enable_mfm();
            m.spin_up(0, cylinder, side);
            m.run(77_777);
            assert!(!m.ctl.disk(0).unwrap().has_dirty_tracks());

            load_track(&mut m, track_of(&new, track), track);
            write_dma(&mut m, TRACK_WRITE_WORDS);
            assert_eq!(m.words_moved, u64::from(TRACK_WRITE_WORDS));

            // The drive reads the new data.
            let read = read_track_data(&mut m, track).expect("eleven good sectors");
            assert_eq!(&read[..], track_of(&new, track));

            // The disk knows which track changed, and only that one did.
            let disk = m.ctl.disk(0).unwrap();
            assert_eq!(disk.dirty_tracks().collect::<Vec<_>>(), [track]);
            assert!(disk.is_dirty(track) && disk.has_dirty_tracks());
            let untouched = Disk::from_adf_bytes(&old).unwrap();
            for other in (0..160).filter(|&other| other != track) {
                assert_eq!(disk.track(other), untouched.track(other), "track {other}");
            }
            assert_eq!(disk.track(track).unwrap().bit_len(), 100_000);

            // The host gets the sectors of the track ...
            match disk.track_content(track) {
                Some(TrackContent::Standard(data)) => assert_eq!(&data[..], track_of(&new, track)),
                other => panic!("track {track}: {other:?}"),
            }
            // ... or lets the disk bring the image up to date.
            let mut image = old.clone();
            let report = disk.save_dirty_tracks(&mut image).unwrap();
            assert_eq!(
                report,
                SaveReport {
                    saved: vec![track],
                    non_standard: vec![]
                }
            );
            let mut expected = old.clone();
            expected[track * TRACK_SIZE..(track + 1) * TRACK_SIZE]
                .copy_from_slice(track_of(&new, track));
            assert!(image == expected);

            // Once stored, the track is no longer reported.
            let disk = m.ctl.disk_mut(0).unwrap();
            disk.mark_saved(track);
            assert_eq!(disk.dirty_tracks().count(), 0);
            assert!(!disk.has_dirty_tracks());

            // The disk that comes out of the drive carries the new track.
            let ejected = m.ctl.eject_disk(0).unwrap();
            assert!(matches!(
                ejected.track_content(track),
                Some(TrackContent::Standard(_))
            ));
        }
    }
}

// AHRM, appendix H, WPRO-: a "write-protected diskette". The transfer runs,
// and the disk stays as it was.
#[test]
fn write_to_a_protected_disk_changes_nothing() {
    let old = synthetic_adf(202);
    let new = synthetic_adf(203);
    let mut m = Machine::with_disk(&old);
    m.ctl.disk_mut(0).unwrap().set_write_protected(true);
    m.enable_mfm();
    m.spin_up(0, 10, 0);
    assert!(m.low(WPRO));
    let before = m.ctl.disk(0).unwrap().clone();

    load_track(&mut m, track_of(&new, 20), 20);
    m.start_dma(WRITE_BUFFER, TRACK_WRITE_WORDS, true);
    m.run(2 * REVOLUTION_CCKS);
    m.stop_dma();

    let disk = m.ctl.disk(0).unwrap();
    assert!(*disk == before, "not a bit cell has changed");
    assert!(!disk.has_dirty_tracks());
    let read = read_track_data(&mut m, 20).unwrap();
    assert_eq!(&read[..], track_of(&old, 20));

    // The same write with the tab closed goes through.
    m.ctl.disk_mut(0).unwrap().set_write_protected(false);
    write_dma(&mut m, TRACK_WRITE_WORDS);
    let read = read_track_data(&mut m, 20).unwrap();
    assert_eq!(&read[..], track_of(&new, 20));
}

/// The positions of the bit cells of track 0 that hold a 1.
fn ones(m: &Machine) -> Vec<usize> {
    let track = m.ctl.disk(0).unwrap().track(0).unwrap();
    (0..track.bit_len()).filter(|&at| track.bit(at)).collect()
}

// "There is a hardware bug that causes the last three bits of data sent to
// the disk to be lost."
#[test]
fn the_last_three_bits_of_a_write_are_lost() {
    for words in [1u16, 2, 5] {
        let mut m = Machine::new();
        m.ctl.insert_disk(0, Disk::unformatted()).unwrap();
        m.enable_mfm();
        m.spin_up(0, 0, 0);
        m.run(40_000);
        assert!(ones(&m).is_empty());
        m.memory[WRITE_BUFFER..WRITE_BUFFER + 8].fill(0xFFFF);
        write_dma(&mut m, words);
        // Let the disk turn on: nothing more may reach it.
        m.run(REVOLUTION_CCKS / 3);

        let written = ones(&m);
        assert_eq!(written.len(), 16 * usize::from(words) - 3);
        // One unbroken run of bit cells.
        assert!(
            written.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{written:?}"
        );
        assert_eq!(m.words_moved, u64::from(words));
        assert_eq!(m.dskblk_count, 1);
    }
}

// The words go to the disk in the order of memory, the most significant bit
// first, one bit per bit cell: "The raw MFM data that must be presented to
// the disk controller will be twice as large as the unencoded data" - the
// controller does not encode.
#[test]
fn written_words_lie_on_the_track_bit_for_bit() {
    let mut m = Machine::new();
    m.ctl.insert_disk(0, Disk::unformatted()).unwrap();
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    m.run(123_456);
    let mut rng = Rng(204);
    let mut words: Vec<u16> = (0..300).map(|_| rng.next() as u16).collect();
    words[0] |= 0x8000;
    words.push(0);
    m.memory[WRITE_BUFFER..WRITE_BUFFER + words.len()].copy_from_slice(&words);
    write_dma(&mut m, 301);

    let start = ones(&m)[0];
    let track = m.ctl.disk(0).unwrap().track(0).unwrap();
    assert_eq!(words_from(track, start, 300), &words[..300]);
    // Nothing else on the track.
    let count: u32 = words.iter().map(|word| word.count_ones()).sum();
    assert_eq!(ones(&m).len() as u32, count);
}

// "A track that no longer decodes as a standard track must be reported as
// such": a write that leaves the track in a state an ADF cannot hold.
#[test]
fn a_track_that_is_no_longer_standard_is_reported_not_dropped() {
    let old = synthetic_adf(205);
    let mut m = Machine::with_disk(&old);
    m.enable_mfm();
    m.spin_up(0, 2, 1);
    m.run(300_000);
    // 700 words of something that is not a sector, over more than one
    // sector of the track.
    m.memory[WRITE_BUFFER..WRITE_BUFFER + 700].fill(0x9254);
    write_dma(&mut m, 700);

    let disk = m.ctl.disk(0).unwrap();
    assert_eq!(disk.dirty_tracks().collect::<Vec<_>>(), [5]);
    match disk.track_content(5) {
        Some(TrackContent::NonStandard {
            sectors_found,
            sectors_good,
        }) => {
            assert!(
                (8..11).contains(&sectors_good),
                "{sectors_good} good sectors"
            );
            assert!(sectors_found >= sectors_good);
        }
        other => panic!("{other:?}"),
    }
    let mut image = old.clone();
    let report = disk.save_dirty_tracks(&mut image).unwrap();
    assert_eq!(
        report,
        SaveReport {
            saved: vec![],
            non_standard: vec![5]
        }
    );
    assert!(image == old, "the image is not touched for such a track");
    assert!(disk.is_dirty(5), "and the track stays reported");

    // A buffer of the wrong size is refused.
    assert_eq!(disk.save_dirty_tracks(&mut image[1..]), None);
    // Tracks that do not exist have no content.
    assert_eq!(disk.track_content(160), None);
    assert!(disk.track(160).is_none());
    // An untouched track is standard.
    match disk.track_content(4) {
        Some(TrackContent::Standard(data)) => assert_eq!(&data[..], track_of(&old, 4)),
        other => panic!("{other:?}"),
    }
}

// Several tracks written, on both sides and on two drives: each disk keeps
// its own record.
#[test]
fn written_tracks_are_recorded_per_disk() {
    let old = synthetic_adf(206);
    let new = synthetic_adf(207);
    let mut m = Machine::four_drives();
    m.insert(0, &old);
    m.insert(1, &old);
    m.enable_mfm();
    for (unit, cylinder, side) in [(0, 70, 1), (0, 3, 0), (1, 40, 0)] {
        let track = 2 * usize::from(cylinder) + usize::from(side);
        m.spin_up(unit, cylinder, side);
        m.run(100_000);
        load_track(&mut m, track_of(&new, track), track);
        write_dma(&mut m, TRACK_WRITE_WORDS);
        m.motor(unit, false);
    }
    fn written(m: &Machine, unit: usize) -> Vec<usize> {
        m.ctl.disk(unit).unwrap().dirty_tracks().collect()
    }
    assert_eq!(written(&m, 0), [6, 141]);
    assert_eq!(written(&m, 1), [80]);

    let mut image = old.clone();
    let report = m
        .ctl
        .disk(0)
        .unwrap()
        .save_dirty_tracks(&mut image)
        .unwrap();
    assert_eq!(report.saved, [6, 141]);
    for track in 0..160 {
        let source = if track == 6 || track == 141 {
            &new
        } else {
            &old
        };
        assert!(
            track_of(&image, track) == track_of(source, track),
            "track {track}"
        );
    }
    m.ctl.disk_mut(0).unwrap().mark_all_saved();
    assert!(written(&m, 0).is_empty());
    assert_eq!(written(&m, 1), [80]);
}

// A write transfer asks for words and never offers any, and it does not ask
// for more than its length.
#[test]
fn a_write_requests_exactly_its_length() {
    let mut m = Machine::new();
    m.ctl.insert_disk(0, Disk::unformatted()).unwrap();
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    m.write_reg(DSKLEN, 0x4000);
    m.write_reg(DSKLEN, 0xC000 | 40);
    assert_eq!(m.ctl.disk_dma_request(), None, "one write of DSKLEN");
    m.write_reg(DSKLEN, 0xC000 | 40);
    assert_eq!(
        m.ctl.read_register(DSKBYTR).unwrap() & 0x6000,
        0x6000,
        "DMAON and DISKWRITE"
    );

    let mut given = 0;
    for _ in 0..REVOLUTION_CCKS {
        m.ctl.tick();
        match m.ctl.disk_dma_request() {
            Some(DiskDma::Write) => {
                m.ctl.disk_dma_write_word(0x4489);
                given += 1;
            }
            Some(DiskDma::Read) => panic!("a write transfer has nothing for memory"),
            None => {}
        }
    }
    assert_eq!(given, 40);
    assert!(m.ctl.take_dskblk());
    assert_eq!(m.ctl.words_remaining(), 0);
    // $4489 has five ones, and its last bit is one of the three that are
    // lost at the end.
    assert_eq!(ones(&m).len(), 40 * 5 - 1);
}

// ---------------------------------------------------------------------------
// Behaviour that no manual determines: what the model chose.
// ---------------------------------------------------------------------------

// Chosen: DSKBLK of a write comes when the last word has gone to the disk
// (less three bits), not when it was fetched from memory. Software that
// clears DSKLEN in the interrupt, as the manual tells it to, loses nothing:
// `written_track_reads_back_and_is_reported` does exactly that. Here the
// order of the two events is checked.
#[test]
fn chosen_write_dskblk_comes_after_the_data_is_on_the_disk() {
    let mut m = Machine::new();
    m.ctl.insert_disk(0, Disk::unformatted()).unwrap();
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    m.memory[WRITE_BUFFER..WRITE_BUFFER + 10].fill(0xFFFF);
    m.start_dma(WRITE_BUFFER, 10, true);
    let mut last_word_at = 0;
    while m.dskblk_count == 0 {
        let moved = m.words_moved;
        m.tick();
        if m.words_moved != moved {
            last_word_at = m.now;
        }
        assert!(m.now < 10 * PAL_CLOCK);
    }
    assert_eq!(m.words_moved, 10);
    assert!(m.dskblk_at.unwrap() > last_word_at);
    assert_eq!(
        ones(&m).len(),
        157,
        "all of it is on the disk at the interrupt"
    );
}

// Chosen: at the slow bit rate a bit is written as two bit cells, the bit
// and an empty cell.
#[test]
fn chosen_slow_rate_writes_two_cells_per_bit() {
    let mut m = Machine::new();
    m.ctl.insert_disk(0, Disk::unformatted()).unwrap();
    m.ctl.set_dmacon(DMACON_DISK);
    m.spin_up(0, 0, 0);
    let words = [0xC0DE, 0x1234, 0xFFFF, 0x0001, 0];
    m.memory[WRITE_BUFFER..WRITE_BUFFER + 5].copy_from_slice(&words);
    write_dma(&mut m, 5);

    let start = ones(&m)[0];
    let track = m.ctl.disk(0).unwrap().track(0).unwrap();
    for (n, word) in words[..4].iter().enumerate() {
        for bit in 0..16 {
            let cell = start + 2 * (16 * n + bit);
            assert_eq!(
                track.bit(cell),
                word >> (15 - bit) & 1 != 0,
                "word {n} bit {bit}"
            );
            assert!(!track.bit(cell + 1), "word {n} bit {bit}: the second cell");
        }
    }
}

// Chosen: while a write transfer is on, nothing is shifted in: no bytes in
// DSKBYTR and no DSKSYN.
#[test]
fn chosen_no_input_during_a_write() {
    let image = synthetic_adf(208);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    m.write_reg(DSKSYNC, SYNC);
    m.ctl.disk_mut(0).unwrap().set_write_protected(true);
    m.ctl.read_register(DSKBYTR);
    m.dsksyn_count = 0;
    m.ctl.take_dsksyn();
    m.start_dma(WRITE_BUFFER, 7000, true);
    for _ in 0..REVOLUTION_CCKS {
        m.tick();
        assert_eq!(m.ctl.read_register(DSKBYTR).unwrap() & 0x8000, 0);
    }
    assert_eq!(m.dsksyn_count, 0);
}
