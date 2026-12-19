//! Saved states through the session: saving, looking into a state, loading
//! one into the running machine or into a machine built for it, every
//! reason a load is refused, and what the session knows about its disks
//! afterwards.
//!
//! The machine runs the program of `disk_changes.rs`, which writes one
//! track to the disk in DF0 as a game's own save routine would. The ROM and
//! the disks are made up here.

#[path = "../../ramona-core/tests/common/mod.rs"]
mod common;
#[path = "../../ramona-core/tests/machine_common/mod.rs"]
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::{Machine, MachineConfig};
use ramona_core::state::{self, ImageId, StateDisk, StateError};
use ramona_disk::mfm::encode_track;
use ramona_wasm::changes::{self, TrackChange};
use ramona_wasm::session::saved::{
    RestoreError, preset_of, restore_json, save_json, state_error_name, state_info_json,
};
use ramona_wasm::session::{
    DRIVE_HAS_DISK, DRIVE_MODIFIED, DRIVE_UNSAVED, DRIVE_WRITE_PROTECTED, Session, offset,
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
    let first = (0..total)
        .find(|&n| word(n) == 0x4489 && word(n + 1) == 0x4489)
        .expect("a sync mark");
    let mut words = vec![0xAAAA; 250];
    words.extend((0..11 * 544).map(|n| word(first + total - 2 + n)));
    words.extend([0xAAAA; 250]);
    words
}

/// A program that selects drive 0 with its motor on, waits until it is
/// ready, and writes `words` words from [`BUFFER`] to track 0. It ends in
/// a loop at the returned address.
fn write_track_program(words: u16) -> (Asm, u32) {
    let mut asm = Asm::new();
    asm.boot();
    asm.write_b(0xFF, CIAB + 0x300);
    asm.write_b(0xFF, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(!MOTOR & !SELECT_0, PRB);
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    asm.put(move_(Sz::L, Ea::Imm(7_600), Ea::D(0)));
    let top = asm.here();
    asm.put(subq(Sz::L, 1, Ea::D(0)));
    asm.branch(cc::NE, top);
    asm.custom(reg::DSKLEN, 0x4000);
    asm.custom(reg::ADKCON, 0x7F00);
    asm.custom(reg::ADKCON, 0x9100);
    asm.custom_l(reg::DSKPTH, BUFFER);
    asm.custom(reg::INTREQ, 0x0002);
    asm.custom(reg::DMACON, 0x8210);
    asm.custom(reg::DSKLEN, 0xC000 | words);
    asm.custom(reg::DSKLEN, 0xC000 | words);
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

fn track_data(seed: u64) -> [u8; TRACK_BYTES] {
    let mut data = [0u8; TRACK_BYTES];
    data.copy_from_slice(&made_up_bytes(seed, TRACK_BYTES));
    data
}

fn drive_flags(session: &mut Session, drive: usize) -> u8 {
    session.status()[offset::DRIVE_TABLE + drive * offset::DRIVE_ENTRY]
}

fn run_to_end(session: &mut Session, end: u32) {
    for _ in 0..200 {
        session.run_frame();
        if session.machine().unwrap().cpu().pc() == end {
            return;
        }
    }
    panic!("the program did not finish");
}

/// What a test needs of a machine that is about to write a track.
struct Writer {
    session: Session,
    rom: Vec<u8>,
    original: Vec<u8>,
    data: [u8; TRACK_BYTES],
    end: u32,
}

/// A session with `original` in DF0 and the writing program started, the
/// words of the track in Chip memory, and nothing run yet.
fn about_to_write(seed: u64, drives: usize) -> Writer {
    let original = made_up_bytes(seed, IMAGE_BYTES);
    let data = track_data(seed + 1);
    let words = track_words(&data, 0);
    let (program, end) = write_track_program(words.len() as u16);
    let rom = rom_of(&program);
    let mut session = Session::new();
    assert_eq!(
        session
            .insert_image(0, "Save.adf", &original, &[], false)
            .error,
        None
    );
    session
        .start("a500", rom.clone(), 48_000, drives)
        .expect("the program starts");
    poke_words(session.machine_mut().unwrap(), BUFFER, &words);
    Writer {
        session,
        rom,
        original,
        data,
        end,
    }
}

fn saved(session: &mut Session) -> Vec<u8> {
    session.save_state().expect("the machine is on");
    let state = session.saved_state().to_vec();
    session.release_saved_state();
    assert!(session.saved_state().is_empty());
    state
}

/// The state of the session's machine as it is now, without going through
/// the session: for comparing.
fn state_now(session: &Session) -> Vec<u8> {
    session.machine().expect("the machine is on").save_state()
}

fn error_name(
    result: &Result<ramona_wasm::session::saved::Restored, RestoreError>,
) -> &'static str {
    result.as_ref().expect_err("the load is refused").name()
}

#[test]
fn a_state_is_saved_inspected_and_loaded_into_the_running_machine() {
    let mut w = about_to_write(31, 1);
    let session = &mut w.session;
    for _ in 0..3 {
        session.run_frame();
    }

    let info = session.save_state().expect("the machine is on");
    let state = session.saved_state().to_vec();
    let rom_id = ImageId::of(&w.rom);
    let disk_id = ImageId::of(&w.original);
    assert_eq!(info.rom, rom_id);
    assert_eq!(info.disks[0], StateDisk::Image(disk_id));
    assert_eq!(info.disks[1..], [StateDisk::Empty; 3]);
    assert_eq!(info.config.drives, 1);

    // The answer to the save and the answer to an inspection say the same.
    let json = save_json(Some(&info), state.len());
    assert_eq!(
        json,
        format!(
            concat!(
                r#"{{"ok":true,"size":{size},"version":1,"preset":"a500","#,
                r#""config":{{"model":"a500","video":"pal","chip_memory":524288,"#,
                r#""slow_memory":524288,"drives":1,"audio_rate":48000}},"#,
                r#""rom":{{"crc32":"{rom:08x}","len":524288}},"#,
                r#""disks":[{{"kind":"image","crc32":"{disk:08x}","len":901120}},null,null,null]}}"#
            ),
            size = state.len(),
            rom = rom_id.crc32,
            disk = disk_id.crc32,
        )
    );
    assert_eq!(
        state_info_json(&state),
        json.replace(&format!(r#""size":{},"#, state.len()), "")
    );
    session.release_saved_state();

    // The machine goes on; then the state brings the earlier moment back.
    let clock = session.machine().unwrap().clock();
    for _ in 0..5 {
        session.run_frame();
    }
    assert_ne!(session.machine().unwrap().clock(), clock);
    assert_ne!(state_now(session), state);

    assert!(session.offer_disk(0, "Save.adf", &w.original, false));
    let restored = session
        .restore_state(&state, None, 44_100)
        .expect("the state loads");
    assert!(!restored.built);
    assert_eq!(restored.facts.preset, "a500");
    // The machine keeps its own rate of sound.
    assert_eq!(restored.facts.audio_rate, 48_000);
    assert_eq!(restored.facts.drives, 1);
    assert_eq!(session.machine().unwrap().clock(), clock);
    assert_eq!(state_now(session), state, "the machine is the saved one");
    assert_eq!(
        restore_json(&Ok(restored)),
        concat!(
            r#"{"ok":true,"built":false,"preset":"a500","frame_width":736,"frame_height":284,"#,
            r#""audio_rate":48000,"drives":1,"clock_hz":7093790,"video":"pal","chip_memory":524288,"slow_memory":524288,"#,
            r#""disks":[{"name":"Save.adf","changed_tracks":0,"write_protected":false},null,null,null]}"#
        )
    );

    // And it goes on from there exactly as the first one did.
    let mut twin = Machine::from_state(&state, w.rom.clone(), &[Some(&w.original[..])]).unwrap();
    for _ in 0..4 {
        session.run_frame();
        twin.run_frame();
    }
    assert_eq!(state_now(session), twin.save_state());
}

#[test]
fn a_machine_is_built_for_a_state_and_gets_the_rate_of_sound_it_is_asked_for() {
    let mut w = about_to_write(33, 2);
    w.session.run_frame();
    let state = saved(&mut w.session);

    // A session with nothing in it, as after the page was opened again.
    let mut later = Session::new();
    assert!(later.offer_disk(0, "Save.adf", &w.original, false));
    let restored = later
        .restore_state(&state, Some(w.rom.clone()), 44_100)
        .expect("the state loads");
    assert!(restored.built);
    assert_eq!(restored.facts.audio_rate, 44_100);
    assert_eq!(restored.facts.drives, 2);
    assert!(later.is_on());
    assert_eq!(later.disk_name(0), Some("Save.adf"));
    // It runs, and writes its track as the first machine would have.
    run_to_end(&mut later, w.end);
    assert_eq!(later.collect_changes(0), 1);
    assert_eq!(
        changes::decode(later.changes()),
        Some(vec![TrackChange::Sectors {
            track: 0,
            data: w.data.to_vec(),
        }])
    );

    // A machine that is on gives way to the one built for the state, even
    // if it is another one: here it has one drive, the state's has two.
    let mut other = about_to_write(35, 1);
    other.session.run_frame();
    assert!(other.session.offer_disk(0, "Save.adf", &w.original, false));
    assert_eq!(
        error_name(&other.session.restore_state(&state, None, 48_000)),
        "wrong-configuration"
    );
    assert!(other.session.offer_disk(0, "Save.adf", &w.original, false));
    let restored = other
        .session
        .restore_state(&state, Some(w.rom.clone()), 48_000)
        .expect("the state loads");
    assert!(restored.built);
    assert_eq!(restored.facts.drives, 2);
    assert_eq!(state_now(&other.session), state);
}

#[test]
fn every_reason_to_refuse_a_state_has_its_own_name_and_leaves_the_machine_alone() {
    let mut w = about_to_write(41, 1);
    w.session.run_frame();
    let state = saved(&mut w.session);
    w.session.run_frame();
    let before = state_now(&w.session);
    let rom_id = ImageId::of(&w.rom);
    let disk_id = ImageId::of(&w.original);
    let other_disk = made_up_bytes(99, IMAGE_BYTES);
    let other_rom = {
        let mut rom = w.rom.clone();
        rom[0x100] ^= 0xFF;
        rom
    };

    // Not a state at all.
    let result = w.session.restore_state(b"something else", None, 48_000);
    assert_eq!(result, Err(RestoreError::State(StateError::NotAState)));
    let json = restore_json(&result);
    assert!(json.starts_with(r#"{"ok":false,"error":"not-a-state","message":"this is not a saved state","drive":null,"needed":null,"given":null,"found":null,"section":null,"size":null,"limit":null}"#), "{json}");

    // A newer version of the format: reported as that, whatever else is in it.
    let mut newer = state.clone();
    newer[8..12].copy_from_slice(&2u32.to_le_bytes());
    let result = w.session.restore_state(&newer, None, 48_000);
    assert_eq!(error_name(&result), "unsupported-version");
    let json = restore_json(&result);
    assert!(json.contains(r#""found":2,"section":null"#), "{json}");
    assert!(state_info_json(&newer).contains(r#""ok":false,"error":"unsupported-version""#));

    // A part of the state in a newer version: the version field of the
    // first section, and the checksum made to fit.
    let mut part = state.clone();
    part[20..22].copy_from_slice(&9u16.to_le_bytes());
    let end = part.len() - 4;
    let checksum = state::crc32(&part[..end]);
    part[end..].copy_from_slice(&checksum.to_le_bytes());
    let result = w.session.restore_state(&part, None, 48_000);
    assert_eq!(error_name(&result), "unsupported-version");
    assert!(restore_json(&result).contains(r#""found":9,"section":"CONF""#));

    // Damaged: one byte changed, and one cut off.
    let mut damaged = state.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0x10;
    for bytes in [&damaged[..], &state[..state.len() - 1]] {
        let result = w.session.restore_state(bytes, None, 48_000);
        assert_eq!(error_name(&result), "damaged");
        assert!(
            restore_json(&result)
                .contains(r#""error":"damaged","message":"the state is damaged: "#)
        );
    }

    // Too large to be looked at.
    let huge = vec![0u8; state::MAX_STATE_BYTES + 1];
    let result = w.session.restore_state(&huge, None, 48_000);
    assert_eq!(error_name(&result), "too-large");
    assert!(restore_json(&result).contains(&format!(
        r#""size":{},"limit":{}"#,
        state::MAX_STATE_BYTES + 1,
        state::MAX_STATE_BYTES
    )));

    // No disk image offered for the disk in DF0.
    let result = w.session.restore_state(&state, None, 48_000);
    assert_eq!(
        result,
        Err(RestoreError::State(StateError::MissingDisk {
            drive: 0,
            needed: disk_id
        }))
    );
    let json = restore_json(&result);
    assert!(
        json.contains(&format!(
            r#""error":"missing-disk","message":"the state needs the disk image of the disk in drive DF0 (901120 bytes, CRC-32 {:08X})","drive":0,"needed":{{"crc32":"{:08x}","len":901120}},"given":null"#,
            disk_id.crc32, disk_id.crc32
        )),
        "{json}"
    );

    // Another disk image than the one the disk was made from.
    assert!(w.session.offer_disk(0, "Other.adf", &other_disk, false));
    let result = w.session.restore_state(&state, None, 48_000);
    assert_eq!(error_name(&result), "wrong-disk");
    let json = restore_json(&result);
    assert!(
        json.contains(&format!(
            r#""drive":0,"needed":{{"crc32":"{:08x}","len":901120}},"given":{{"crc32":"{:08x}","len":901120}}"#,
            disk_id.crc32,
            ImageId::of(&other_disk).crc32
        )),
        "{json}"
    );
    // What was offered is forgotten after a load, also after one that failed.
    assert_eq!(
        error_name(&w.session.restore_state(&state, None, 48_000)),
        "missing-disk"
    );

    // Another ROM than the one the state was saved with.
    assert!(w.session.offer_disk(0, "Save.adf", &w.original, false));
    let result = w
        .session
        .restore_state(&state, Some(other_rom.clone()), 48_000);
    assert_eq!(error_name(&result), "wrong-rom");
    let json = restore_json(&result);
    assert!(
        json.contains(&format!(
            r#""needed":{{"crc32":"{:08x}","len":524288}},"given":{{"crc32":"{:08x}","len":524288}}"#,
            rom_id.crc32,
            ImageId::of(&other_rom).crc32
        )),
        "{json}"
    );

    // A rate of sound that no machine has.
    assert!(w.session.offer_disk(0, "Save.adf", &w.original, false));
    let result = w.session.restore_state(&state, Some(w.rom.clone()), 10);
    assert_eq!(error_name(&result), "machine");

    // Through all of this the machine and its disk stayed as they were.
    assert_eq!(state_now(&w.session), before);
    assert_eq!(w.session.disk_name(0), Some("Save.adf"));

    // The machine that is on has another ROM, or another configuration.
    let mut other = Session::new();
    other.start("a500", other_rom, 48_000, 1).unwrap();
    assert!(other.offer_disk(0, "Save.adf", &w.original, false));
    assert_eq!(
        error_name(&other.restore_state(&state, None, 48_000)),
        "wrong-rom"
    );
    let mut two_drives = Session::new();
    two_drives.start("a500", w.rom.clone(), 48_000, 2).unwrap();
    assert!(two_drives.offer_disk(0, "Save.adf", &w.original, false));
    let result = two_drives.restore_state(&state, None, 48_000);
    assert_eq!(error_name(&result), "wrong-configuration");
    assert!(matches!(
        result,
        Err(RestoreError::State(StateError::WrongConfiguration { .. }))
    ));

    // No machine is on, and no ROM is given to build one.
    let mut off = Session::new();
    assert!(off.offer_disk(0, "Save.adf", &w.original, false));
    let result = off.restore_state(&state, None, 48_000);
    assert_eq!(result, Err(RestoreError::NoMachine));
    assert!(restore_json(&result).contains(r#""error":"no-machine""#));
    assert!(!off.is_on());
    assert_eq!(save_json(None, 0), restore_json(&result));

    // A disk that was not made from a disk image: the session never makes
    // one, and refuses a state that has one.
    let mut machine = Machine::new(MachineConfig::a500(), w.rom.clone()).unwrap();
    assert!(machine.insert_disk(0, Disk::unformatted()).is_ok());
    let whole = machine.save_state();
    assert!(state_info_json(&whole).contains(r#""disks":[{"kind":"whole"},null,null,null]"#));
    let result = off.restore_state(&whole, Some(w.rom.clone()), 48_000);
    assert_eq!(result, Err(RestoreError::WholeDisk { drive: 0 }));
    assert!(restore_json(&result).contains(r#""error":"whole-disk","message":"the state holds a disk in drive DF0 that was not made from a disk image","drive":0"#));
    assert!(!off.is_on());

    // One name per variant of the core's error.
    let names = [
        state_error_name(&StateError::NotAState),
        state_error_name(&StateError::UnsupportedVersion {
            section: None,
            found: 2,
        }),
        state_error_name(&StateError::Damaged("")),
        state_error_name(&StateError::TooLarge { size: 2, limit: 1 }),
        state_error_name(&StateError::WrongConfiguration {
            state: MachineConfig::a500(),
            machine: MachineConfig::a500_plus(),
        }),
        state_error_name(&StateError::WrongRom {
            needed: rom_id,
            given: rom_id,
        }),
        state_error_name(&StateError::MissingDisk {
            drive: 0,
            needed: disk_id,
        }),
        state_error_name(&StateError::WrongDisk {
            drive: 0,
            needed: disk_id,
            given: disk_id,
        }),
    ];
    assert_eq!(
        names,
        [
            "not-a-state",
            "unsupported-version",
            "damaged",
            "too-large",
            "wrong-configuration",
            "wrong-rom",
            "missing-disk",
            "wrong-disk"
        ]
    );
    assert_eq!(preset_of(MachineConfig::a500_plus().model), "a500plus");
}

#[test]
fn a_disk_with_stored_changes_gives_a_small_state_that_names_its_image() {
    let original = made_up_bytes(51, IMAGE_BYTES);
    let stored = changes::encode(&[
        TrackChange::Sectors {
            track: 3,
            data: track_data(52).to_vec(),
        },
        TrackChange::BitCells {
            track: 80,
            bits: 100_000,
            bytes: vec![0xAA; 12_500],
        },
    ]);
    let (program, _) = write_track_program(100);
    let rom = rom_of(&program);

    let mut plain = Session::new();
    plain.insert_image(0, "Game.adf", &original, &[], false);
    plain.start("a500", rom.clone(), 48_000, 1).unwrap();
    let without = saved(&mut plain);

    let mut session = Session::new();
    assert_eq!(
        session
            .insert_image(0, "Game.adf", &original, &stored, false)
            .error,
        None
    );
    session.start("a500", rom.clone(), 48_000, 1).unwrap();
    let disk = session.machine().unwrap().disk(0).unwrap();
    assert_eq!(disk.image_id(), Some(ImageId::of(&original)));
    assert_eq!(disk.changed_tracks().collect::<Vec<_>>(), [3, 80]);
    assert!(!disk.has_dirty_tracks(), "stored changes are not unsaved");

    let info = session.save_state().unwrap();
    assert_eq!(info.disks[0], StateDisk::Image(ImageId::of(&original)));
    let with = session.saved_state().to_vec();
    // The state holds the two tracks that differ, and not the other 158:
    // a disk as a whole would be a megabyte.
    let extra = with.len() - without.len();
    assert!(
        extra < 2 * 13_000,
        "the two tracks take {extra} bytes of the state"
    );
    assert!(extra > 5_000);
    assert!(with.len() < 400_000, "the state has {} bytes", with.len());

    // The state gives the same disk again from the imported image alone.
    let mut later = Session::new();
    assert!(later.offer_disk(0, "Game.adf", &original, false));
    let restored = later.restore_state(&with, Some(rom), 48_000).unwrap();
    assert_eq!(restored.disks[0].as_ref().unwrap().changed_tracks, 2);
    assert_eq!(later.collect_all_changes(0), 2);
    assert_eq!(changes::decode(later.changes()), changes::decode(&stored));
}

#[test]
fn after_a_load_the_session_knows_its_disks_and_hands_over_every_track_the_state_carries() {
    let mut w = about_to_write(61, 2);
    let session = &mut w.session;
    // A second disk waits in DF1, write-protected.
    let second = made_up_bytes(63, IMAGE_BYTES);
    assert_eq!(
        session.insert_image(1, "Two.adf", &second, &[], true).error,
        None
    );
    let before_write = saved(session);

    run_to_end(session, w.end);
    assert_eq!(drive_flags(session, 0) & DRIVE_UNSAVED, DRIVE_UNSAVED);
    // The state is saved while the track is written and not handed over.
    let after_write = saved(session);
    assert_eq!(session.collect_changes(0), 1);
    let written = session.changes().to_vec();
    assert_eq!(
        changes::decode(&written),
        Some(vec![TrackChange::Sectors {
            track: 0,
            data: w.data.to_vec(),
        }])
    );

    // Back to the moment before the write: the disk in DF0 is the imported
    // image again, and the session says so.
    assert!(session.offer_disk(0, "Save again.adf", &w.original, true));
    assert!(session.offer_disk(1, "Two.adf", &second, false));
    let restored = session.restore_state(&before_write, None, 48_000).unwrap();
    let disks = &restored.disks;
    assert_eq!(disks[0].as_ref().unwrap().name, "Save again.adf");
    assert_eq!(disks[0].as_ref().unwrap().changed_tracks, 0);
    // The write-protect tab is where the shell said, not where the state had it.
    assert!(disks[0].as_ref().unwrap().write_protected);
    assert!(!disks[1].as_ref().unwrap().write_protected);
    assert!(disks[2].is_none() && disks[3].is_none());
    assert_eq!(session.disk_name(0), Some("Save again.adf"));
    assert_eq!(session.disk_name(1), Some("Two.adf"));
    assert_eq!(
        drive_flags(session, 0) & (DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED | DRIVE_MODIFIED),
        DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED
    );
    assert_eq!(drive_flags(session, 1) & DRIVE_WRITE_PROTECTED, 0);
    // Nothing differs from the image, so there is nothing to hand over.
    assert_eq!(session.collect_all_changes(0), 0);
    assert!(session.changes().is_empty());
    session.export_disk(0).unwrap();
    assert!(session.exported() == w.original.as_slice());

    // Forward again, to the moment after the write: the state carries the
    // track, as the bit cells the program wrote.
    assert!(session.offer_disk(0, "Save.adf", &w.original, false));
    assert!(session.offer_disk(1, "Two.adf", &second, true));
    let restored = session.restore_state(&after_write, None, 48_000).unwrap();
    assert_eq!(restored.disks[0].as_ref().unwrap().changed_tracks, 1);
    assert_eq!(
        drive_flags(session, 0) & DRIVE_MODIFIED,
        DRIVE_MODIFIED,
        "the disk is not the imported image"
    );
    // The state was saved before the track was handed over, so the track
    // still counts as written; either way of asking gives it.
    assert_eq!(drive_flags(session, 0) & DRIVE_UNSAVED, DRIVE_UNSAVED);
    assert_eq!(session.collect_all_changes(0), 1);
    assert_eq!(session.changes(), written.as_slice());
    session.release_changes();
    // After that nothing counts as written, and a second asking gives the
    // track again: it still differs from the image.
    assert_eq!(drive_flags(session, 0) & DRIVE_UNSAVED, 0);
    assert_eq!(session.collect_changes(0), 0);
    assert_eq!(session.collect_all_changes(0), 1);
    // An export holds the track.
    let report = session.export_disk(0).unwrap();
    assert!(report.non_standard.is_empty());
    assert!(session.exported()[..TRACK_BYTES] == w.data[..]);
    assert!(session.exported()[TRACK_BYTES..] == w.original[TRACK_BYTES..]);

    // The disks stay through the power switch, as any disk does.
    session.power_off();
    assert_eq!(session.disk_name(0), Some("Save.adf"));
    assert_eq!(
        drive_flags(session, 1) & (DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED),
        DRIVE_HAS_DISK | DRIVE_WRITE_PROTECTED
    );
    session.start("a500", w.rom.clone(), 48_000, 2).unwrap();
    assert_eq!(session.collect_all_changes(0), 1);
}

#[test]
fn a_load_empties_the_drives_the_state_has_empty() {
    let (program, _) = write_track_program(100);
    let rom = rom_of(&program);
    let mut session = Session::new();
    session.start("a500", rom.clone(), 48_000, 1).unwrap();
    let empty = saved(&mut session);

    let disk = made_up_bytes(71, IMAGE_BYTES);
    session.insert_image(0, "Game.adf", &disk, &[], false);
    // A disk in a drive the machine does not have waits there.
    session.power_off();
    session.insert_image(2, "Spare.adf", &disk, &[], false);
    session.start("a500", rom, 48_000, 1).unwrap();
    assert_eq!(
        drive_flags(&mut session, 2) & DRIVE_HAS_DISK,
        DRIVE_HAS_DISK
    );

    // An offer for a drive the state has empty is not used.
    assert!(session.offer_disk(0, "Game.adf", &disk, false));
    assert!(!session.offer_disk(4, "Game.adf", &disk, false));
    assert!(!session.offer_disk(1, "Short.adf", &disk[..1000], false));
    let restored = session.restore_state(&empty, None, 48_000).unwrap();
    assert!(restored.disks.iter().all(Option::is_none));
    for drive in 0..4 {
        assert_eq!(session.disk_name(drive), None);
        assert_eq!(drive_flags(&mut session, drive) & DRIVE_HAS_DISK, 0);
    }
    assert!(session.machine().unwrap().disk(0).is_none());
}
