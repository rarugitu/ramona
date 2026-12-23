//! What the machine writes to a disk comes back out of the session as a
//! standard disk image, and survives the power switch.
//!
//! The machine runs a small program that turns the drive on and writes one
//! whole track by DMA, as a game's own save routine would. The program is
//! assembled with the instruction encoder of the core's tests, which this
//! file borrows; the ROM and the disk are made up here.

#[path = "../../ramona-core/tests/common/mod.rs"]
mod common;
#[path = "../../ramona-core/tests/machine_common/mod.rs"]
mod machine_common;

use ramona_disk::mfm::encode_track;
use ramona_wasm::changes::{self, TrackChange};
use ramona_wasm::session::{
    DRIVE_CONNECTED, DRIVE_HAS_DISK, DRIVE_MODIFIED, DRIVE_UNSAVED, InsertError, Session, offset,
};

use common::asm::{BTST, bit_static, move_, subq};
use common::{Ea, Rng, Sz};
use machine_common::{Asm, CIAA, CIAB, CUSTOM, cc, poke_words, reg, rom_of};

/// Bytes of a track in a disk image: 11 sectors of 512 bytes.
const TRACK_BYTES: usize = 11 * 512;
/// Bytes of a disk image: 160 tracks.
const IMAGE_BYTES: usize = 160 * TRACK_BYTES;
/// Where the program takes the track from, in Chip memory.
const BUFFER: u32 = 0x1_0000;
/// Port B of CIA-B: the drive control lines (HRM chapter 8, Table 8-5),
/// all active low.
const PRB: u32 = CIAB + 0x100;
const MOTOR: u8 = 0x80;
const SELECT_0: u8 = 0x08;

/// The words to write a whole track with: a gap, the eleven sectors of
/// `data` as track `number`, and a gap that reaches round to the first.
fn track_words(data: &[u8; TRACK_BYTES], number: u8) -> Vec<u16> {
    let encoded = encode_track(data, number);
    let total = encoded.bit_len() / 16;
    let word = |n: usize| encoded.word(16 * (n % total));
    // The sectors begin two words before the first pair of sync words.
    let first = (0..total)
        .find(|&n| word(n) == 0x4489 && word(n + 1) == 0x4489)
        .expect("a sync mark");
    let mut words = vec![0xAAAA; 250];
    words.extend((0..11 * 544).map(|n| word(first + total - 2 + n)));
    words.extend([0xAAAA; 250]);
    words
}

/// A program that selects drive 0 with its motor on, waits until it is
/// ready, and writes `words` words from [`BUFFER`] to the track under the
/// head: cylinder 0, the lower side, which is track 0. It ends in a loop
/// at the returned address.
fn write_track_program(words: u16) -> (Asm, u32) {
    let mut asm = Asm::new();
    asm.boot();
    asm.write_b(0xFF, CIAB + 0x300); // port B: all outputs
    asm.write_b(0xFF, PRB);
    // The motor line first, then the select line: the drive takes the
    // motor state over when it is selected.
    asm.write_b(!MOTOR, PRB);
    asm.write_b(!MOTOR & !SELECT_0, PRB);
    // Ready: port A of CIA-A, bit 5, low.
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    // A pause of about 15 ms for the head to settle: 14 clocks a turn.
    asm.put(move_(Sz::L, Ea::Imm(7_600), Ea::D(0)));
    let top = asm.here();
    asm.put(subq(Sz::L, 1, Ea::D(0)));
    asm.branch(cc::NE, top);
    // The transfer (HRM chapter 8): MFM with precompensation, the buffer,
    // disk DMA on, and the length written twice with the write bit.
    asm.custom(reg::DSKLEN, 0x4000);
    asm.custom(reg::ADKCON, 0x7F00);
    asm.custom(reg::ADKCON, 0x9100);
    asm.custom_l(reg::DSKPTH, BUFFER);
    asm.custom(reg::INTREQ, 0x0002);
    asm.custom(reg::DMACON, 0x8210);
    asm.custom(reg::DSKLEN, 0xC000 | words);
    asm.custom(reg::DSKLEN, 0xC000 | words);
    // DSKBLK, bit 1 of INTREQR, says that the last word is out.
    let wait = asm.here();
    asm.put(bit_static(
        BTST,
        1,
        Ea::AbsL(CUSTOM + u32::from(reg::INTREQR) + 1),
    ));
    asm.branch(cc::EQ, wait);
    asm.custom(reg::DSKLEN, 0x4000);
    let end = asm.here();
    asm.halt();
    (asm, end)
}

fn made_up_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    (0..len).map(|_| rng.next() as u8).collect()
}

fn drive_flags(session: &mut Session, drive: usize) -> u8 {
    session.status()[offset::DRIVE_TABLE + drive * offset::DRIVE_ENTRY]
}

/// Runs fields until the program is in its last loop.
fn run_to_end(session: &mut Session, end: u32) {
    for _ in 0..200 {
        session.run_frame();
        if session.machine().unwrap().cpu().pc() == end {
            return;
        }
    }
    panic!("the program did not finish");
}

#[test]
fn a_written_track_is_in_the_exported_image_and_survives_the_power_switch() {
    let original = made_up_bytes(11, IMAGE_BYTES);
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(12, TRACK_BYTES));
    let words = track_words(&data, 0);
    let (program, end) = write_track_program(words.len() as u16);
    let rom = rom_of(&program);

    let mut session = Session::new();
    assert_eq!(
        session.insert_disk(0, "Save.adf", &original, false).error,
        None
    );
    session.start("a500", rom.clone(), 48_000, 1).unwrap();
    poke_words(session.machine_mut().unwrap(), BUFFER, &words);
    assert_eq!(
        drive_flags(&mut session, 0),
        DRIVE_CONNECTED | DRIVE_HAS_DISK
    );
    run_to_end(&mut session, end);

    // The disk has a change that exists only in memory.
    assert_eq!(drive_flags(&mut session, 0) & DRIVE_UNSAVED, DRIVE_UNSAVED);
    assert_eq!(drive_flags(&mut session, 0) & DRIVE_MODIFIED, 0);

    // It is still there after the machine was off.
    session.power_off();
    assert_eq!(drive_flags(&mut session, 0), DRIVE_HAS_DISK | DRIVE_UNSAVED);
    session.start("a500", rom, 48_000, 1).unwrap();
    assert_eq!(drive_flags(&mut session, 0) & DRIVE_UNSAVED, DRIVE_UNSAVED);

    // The export holds the new track, and the rest as it was inserted.
    let report = session.export_disk(0).expect("a disk is in the drive");
    assert_eq!(report.saved, [0]);
    assert!(report.non_standard.is_empty());
    assert_eq!(report.size, IMAGE_BYTES);
    let image = session.exported().to_vec();
    assert!(image[..TRACK_BYTES] == data[..], "the written track");
    assert!(
        image[TRACK_BYTES..] == original[TRACK_BYTES..],
        "the others"
    );
    session.release_export();

    // From here on the change counts as saved, and the disk as modified.
    let flags = drive_flags(&mut session, 0);
    assert_eq!(flags & DRIVE_UNSAVED, 0);
    assert_eq!(flags & DRIVE_MODIFIED, DRIVE_MODIFIED);
    // A second export gives the same image: the change is not lost by
    // having been exported once.
    let again = session.export_disk(0).unwrap();
    assert!(again.saved.is_empty());
    assert!(session.exported() == image.as_slice());
}

#[test]
fn a_write_protected_disk_stays_as_it_was() {
    let original = made_up_bytes(13, IMAGE_BYTES);
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(14, TRACK_BYTES));
    let words = track_words(&data, 0);
    let (program, end) = write_track_program(words.len() as u16);

    let mut session = Session::new();
    session.start("a500", rom_of(&program), 48_000, 1).unwrap();
    assert_eq!(
        session.insert_disk(0, "Game.adf", &original, true).error,
        None
    );
    poke_words(session.machine_mut().unwrap(), BUFFER, &words);
    run_to_end(&mut session, end);

    assert_eq!(
        drive_flags(&mut session, 0) & (DRIVE_UNSAVED | DRIVE_MODIFIED),
        0
    );
    let report = session.export_disk(0).unwrap();
    assert!(report.saved.is_empty() && report.non_standard.is_empty());
    assert!(session.exported() == original.as_slice());
}

// ---------------------------------------------------------------------------
// For the game library: the changes leave the session track by track, and
// come back with the image when the disk goes in again.
// ---------------------------------------------------------------------------

/// Runs the writing program on `original` and returns the session with the
/// machine still on.
fn written(original: &[u8], words: &[u16]) -> Session {
    let (program, end) = write_track_program(words.len() as u16);
    let mut session = Session::new();
    assert_eq!(
        session
            .insert_image(0, "Save.adf", original, &[], false)
            .error,
        None
    );
    session
        .start("a500", rom_of(&program), 48_000, 1)
        .expect("the program starts");
    poke_words(session.machine_mut().unwrap(), BUFFER, words);
    run_to_end(&mut session, end);
    session
}

#[test]
fn a_standard_track_is_collected_as_sectors_and_comes_back_with_the_image() {
    let original = made_up_bytes(21, IMAGE_BYTES);
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(22, TRACK_BYTES));
    let mut session = written(&original, &track_words(&data, 0));
    assert_eq!(drive_flags(&mut session, 0) & DRIVE_UNSAVED, DRIVE_UNSAVED);

    // The written track, and only it, is handed over, as its sectors.
    assert_eq!(session.collect_changes(0), 1);
    let block = session.changes().to_vec();
    assert_eq!(
        changes::decode(&block),
        Some(vec![TrackChange::Sectors {
            track: 0,
            data: data.to_vec(),
        }])
    );
    session.release_changes();
    assert!(session.changes().is_empty());

    // It counts as saved now, and a second collection has nothing.
    let flags = drive_flags(&mut session, 0);
    assert_eq!(flags & DRIVE_UNSAVED, 0);
    assert_eq!(flags & DRIVE_MODIFIED, DRIVE_MODIFIED);
    assert_eq!(session.collect_changes(0), 0);
    assert!(session.changes().is_empty());

    // An export after the collection still holds the change.
    let report = session.export_disk(0).unwrap();
    assert!(report.saved.is_empty() && report.non_standard.is_empty());
    let changed = session.exported().to_vec();
    assert!(changed[..TRACK_BYTES] == data[..]);
    assert!(changed[TRACK_BYTES..] == original[TRACK_BYTES..]);

    // Another session, as after the page was closed: the original image and
    // the stored block make the changed disk again.
    let mut later = Session::new();
    let outcome = later.insert_image(1, "Save.adf", &original, &block, true);
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.inserted.as_deref(), Some("Save.adf"));
    assert_eq!(later.disk_name(1), Some("Save.adf"));
    let flags = drive_flags(&mut later, 1);
    assert_eq!(flags & DRIVE_UNSAVED, 0, "stored changes are not unsaved");
    assert_eq!(flags & DRIVE_MODIFIED, DRIVE_MODIFIED);
    assert_eq!(later.collect_changes(1), 0);
    later.export_disk(1).unwrap();
    assert!(later.exported() == changed.as_slice());

    // Without the block it is the original again.
    assert_eq!(
        later
            .insert_image(1, "Save.adf", &original, &[], false)
            .error,
        None
    );
    assert_eq!(drive_flags(&mut later, 1) & DRIVE_MODIFIED, 0);
    later.export_disk(1).unwrap();
    assert!(later.exported() == original.as_slice());
}

#[test]
fn a_track_that_is_no_standard_track_is_kept_as_its_bit_cells() {
    let original = made_up_bytes(23, IMAGE_BYTES);
    // Clock bits only: no sector is on this track afterwards.
    let mut session = written(&original, &[0xAAAA; 6500]);

    assert_eq!(session.collect_changes(0), 1);
    let block = session.changes().to_vec();
    let decoded = changes::decode(&block).expect("a well-formed block");
    let [TrackChange::BitCells { track, bits, bytes }] = decoded.as_slice() else {
        panic!("one track of bit cells, not {decoded:?}");
    };
    assert_eq!(*track, 0);
    let on_disk = session
        .machine()
        .unwrap()
        .disk(0)
        .unwrap()
        .track(0)
        .unwrap();
    assert_eq!(*bits, on_disk.bit_len());
    assert!(bytes.as_slice() == on_disk.as_bytes());
    let cells = on_disk.clone();
    assert_eq!(drive_flags(&mut session, 0) & DRIVE_UNSAVED, 0);

    // An ADF cannot hold it: the export says so although nothing is unsaved.
    let report = session.export_disk(0).unwrap();
    assert!(report.saved.is_empty());
    assert_eq!(report.non_standard, [0]);
    assert!(session.exported() == original.as_slice());

    // The image and the block make the same disk again, bit for bit.
    let mut later = Session::new();
    assert_eq!(
        later
            .insert_image(0, "Save.adf", &original, &block, false)
            .error,
        None
    );
    later
        .start("a500", rom_of(&write_track_program(1).0), 48_000, 1)
        .unwrap();
    let disk = later.machine().unwrap().disk(0).unwrap();
    assert!(disk.track(0) == Some(&cells));
    assert!(!disk.has_dirty_tracks());
    assert_eq!(later.export_disk(0).unwrap().non_standard, [0]);
}

#[test]
fn a_track_rewritten_in_the_standard_format_replaces_its_bit_cells() {
    let original = made_up_bytes(24, IMAGE_BYTES);
    let mut session = written(&original, &[0xAAAA; 6500]);
    assert_eq!(session.collect_changes(0), 1);
    let first = session.changes().to_vec();

    // The same track again, this time as eleven sectors.
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(25, TRACK_BYTES));
    let words = track_words(&data, 0);
    let (program, end) = write_track_program(words.len() as u16);
    session.start("a500", rom_of(&program), 48_000, 1).unwrap();
    poke_words(session.machine_mut().unwrap(), BUFFER, &words);
    run_to_end(&mut session, end);
    assert_eq!(session.collect_changes(0), 1);
    let second = session.changes().to_vec();
    assert!(matches!(
        changes::decode(&second).unwrap().as_slice(),
        [TrackChange::Sectors { track: 0, .. }]
    ));
    assert!(session.export_disk(0).unwrap().non_standard.is_empty());
    let changed = session.exported().to_vec();
    assert!(changed[..TRACK_BYTES] == data[..]);

    // Both records in the order they were made: the later one wins.
    let mut both = first;
    both.extend(&second);
    let mut later = Session::new();
    assert_eq!(
        later
            .insert_image(0, "Save.adf", &original, &both, false)
            .error,
        None
    );
    let report = later.export_disk(0).unwrap();
    assert!(report.non_standard.is_empty());
    assert!(later.exported() == changed.as_slice());
}

/// A track that had other sectors for a while and is no standard track now is
/// missing from the image, as the report says: the image has the track as it
/// was imported, not the sectors from in between.
#[test]
fn sectors_that_are_no_longer_on_the_disk_are_not_exported() {
    let original = made_up_bytes(31, IMAGE_BYTES);
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(41, TRACK_BYTES));
    assert!(data[..] != original[..TRACK_BYTES]);
    // How the shell learns of the sectors, and of the bit cells after them.
    for (collect_first, collect_second) in
        [(true, true), (true, false), (false, true), (false, false)]
    {
        let mut session = written(&original, &track_words(&data, 0));
        let mut both = Vec::new();
        if collect_first {
            assert_eq!(session.collect_changes(0), 1);
            both.extend(session.changes());
        } else {
            assert_eq!(session.export_disk(0).unwrap().saved, [0]);
            assert!(session.exported()[..TRACK_BYTES] == data[..]);
        }

        // The same track again, with clock bits only.
        let words = [0xAAAA; 6500];
        let (program, end) = write_track_program(words.len() as u16);
        session.start("a500", rom_of(&program), 48_000, 1).unwrap();
        poke_words(session.machine_mut().unwrap(), BUFFER, &words);
        run_to_end(&mut session, end);
        if collect_second {
            assert_eq!(session.collect_changes(0), 1);
            both.extend(session.changes());
        }
        // Once more after the power is off, when the disk is not in a machine.
        for _ in 0..2 {
            let report = session.export_disk(0).unwrap();
            assert!(report.saved.is_empty());
            assert_eq!(report.non_standard, [0]);
            assert!(
                session.exported() == original.as_slice(),
                "{collect_first} {collect_second}"
            );
            session.power_off();
        }

        // Both records in the order they were made.
        if collect_first && collect_second {
            let mut later = Session::new();
            let outcome = later.insert_image(0, "Save.adf", &original, &both, false);
            assert_eq!(outcome.error, None);
            assert_eq!(later.export_disk(0).unwrap().non_standard, [0]);
            assert!(later.exported() == original.as_slice());
        }
    }
}

#[test]
fn an_image_of_the_wrong_size_or_a_malformed_block_puts_nothing_in() {
    let original = made_up_bytes(31, IMAGE_BYTES);
    let mut session = Session::new();
    assert_eq!(
        session
            .insert_image(0, "First.adf", &original, &[], false)
            .error,
        None
    );

    let outcome = session.insert_image(0, "Short.adf", &original[..1000], &[], false);
    assert_eq!(outcome.error, Some(InsertError::NoImage));
    let outcome = session.insert_image(0, "Bad.adf", &original, &[1, 2, 3], false);
    assert_eq!(outcome.error, Some(InsertError::BadChanges));
    assert!(!outcome.replaced);
    let outcome = session.insert_image(9, "Nowhere.adf", &original, &[], false);
    assert_eq!(outcome.error, Some(InsertError::NoDrive));

    // The disk that was in the drive is still there.
    assert_eq!(session.disk_name(0), Some("First.adf"));
    assert_eq!(
        session.collect_changes(3),
        0,
        "an empty drive has no changes"
    );
}
