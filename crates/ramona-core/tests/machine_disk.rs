//! The disk drive from the processor's side: a routine in the test ROM
//! turns the motor on, seeks, and reads and writes whole tracks by DMA.
//!
//! The disk is a synthetic ADF image of random bytes.

mod common;
mod machine_common;

use ramona_core::floppy::{Disk, DiskError};
use ramona_core::machine::Machine;
use ramona_core::state::{self, ImageId, StateDisk, StateError};
use ramona_disk::mfm::{MfmTrack, decode_track, encode_track};

use common::asm::{BTST, addq, bit_static, move_, move_to_sr, moveq, or, rte};
use common::{Ea, Rng, Sz};
use machine_common::{
    Asm, CIAA, CIAB, CUSTOM, SLOW, a500, cc, peek_chip, poke_words, reg, rom_image, run_to,
};

/// Bytes of a track in an ADF image: 11 sectors of 512 bytes.
const TRACK_BYTES: usize = 11 * 512;
/// Bytes of an ADF image: 160 tracks.
const ADF_BYTES: usize = 160 * TRACK_BYTES;
/// Where the routines read to and write from.
const BUFFER: u32 = 0x1_0000;
/// Port B of CIA-B: the drive control lines (HRM chapter 8, Table 8-5).
const PRB: u32 = CIAB + 0x100;

// The lines of port B, all active low but the direction and the side.
const MOTOR: u8 = 0x80;
const SELECT_0: u8 = 0x08;
const SIDE_0: u8 = 0x04; // high: the lower head
const OUTWARD: u8 = 0x02;
const STEP: u8 = 0x01;

/// An ADF image of random bytes.
fn random_adf(seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    (0..ADF_BYTES).map(|_| rng.next() as u8).collect()
}

/// A delay loop of about `milliseconds`: DBRA to itself is ten clocks.
fn delay(asm: &mut Asm, milliseconds: u32) {
    let iterations = milliseconds * 7_094 / 10;
    asm.put(move_(Sz::L, Ea::Imm(iterations), Ea::D(0)));
    let top = asm.here();
    asm.put(common::asm::subq(Sz::L, 1, Ea::D(0)));
    asm.branch(cc::NE, top);
}

/// Appends: drive 0 selected with its motor on, waited until it is ready,
/// heads moved to cylinder `cylinder`, side `side` chosen.
fn start_drive(asm: &mut Asm, cylinder: u32, side: u8) {
    asm.write_b(0xFF, CIAB + 0x300); // port B: all outputs
    asm.write_b(0xFF, PRB);
    // The motor line first, then the select line: the drive takes the
    // motor state over when it is selected.
    asm.write_b(!MOTOR, PRB);
    let idle = !MOTOR & !SELECT_0;
    asm.write_b(idle, PRB);
    // Ready: port A of CIA-A, bit 5, low.
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    // Outward until the track 0 sensor answers (bit 4, low).
    let home = asm.here();
    asm.put(bit_static(BTST, 4, Ea::AbsL(CIAA)));
    let at_zero = asm.branch_forward(cc::EQ);
    asm.write_b(idle & !STEP, PRB);
    asm.write_b(idle, PRB);
    delay(asm, 3);
    asm.branch(cc::T, home);
    asm.land(at_zero);
    // Inward to the cylinder.
    if cylinder > 0 {
        let inward = idle & !OUTWARD;
        asm.put(moveq(cylinder as i8 - 1, 1));
        let top = asm.here();
        asm.write_b(inward & !STEP, PRB);
        asm.write_b(inward, PRB);
        delay(asm, 3);
        asm.dbra(1, top);
    }
    let side_line = if side == 0 { idle } else { idle & !SIDE_0 };
    asm.write_b(side_line & !OUTWARD, PRB);
    delay(asm, 15);
}

/// Appends: a DMA transfer of `words` words at [`BUFFER`], a read with
/// word synchronisation on $4489 or a write, and the wait for its end.
fn transfer(asm: &mut Asm, words: u16, write: bool) {
    asm.custom(reg::DSKLEN, 0x4000);
    asm.custom(reg::DSKSYNC, 0x4489);
    asm.custom(reg::ADKCON, 0x7F00);
    // MFM precompensation, word sync (for a read), fast (MFM) clock rate.
    asm.custom(reg::ADKCON, if write { 0x9100 } else { 0x9500 });
    asm.custom_l(reg::DSKPTH, BUFFER);
    asm.custom(reg::INTREQ, 0x0002);
    asm.custom(reg::DMACON, 0x8210);
    let length = 0x8000 | if write { 0x4000 } else { 0 } | words;
    // "The DSKLEN register must be written twice" (HRM chapter 8).
    asm.custom(reg::DSKLEN, length);
    asm.custom(reg::DSKLEN, length);
    // DSKBLK: bit 1 of INTREQR.
    let wait = asm.here();
    asm.put(bit_static(
        BTST,
        1,
        Ea::AbsL(CUSTOM + u32::from(reg::INTREQR) + 1),
    ));
    asm.branch(cc::EQ, wait);
    asm.custom(reg::DSKLEN, 0x4000);
}

/// Runs to `end`, a loop that the program stays in, for at most `frames`
/// fields.
fn run_until(machine: &mut Machine, end: u32, frames: u32) {
    for _ in 0..frames {
        machine.run_frame();
        if machine.cpu().pc() == end {
            return;
        }
    }
    panic!("the routine is still at {:#X}", machine.cpu().pc());
}

/// The words a read left in the buffer, as a track that can be decoded.
/// The controller starts the transfer after the sync word it found; two
/// sync words are put in front again.
fn read_back(machine: &Machine, words: u32) -> MfmTrack {
    let mut data: Vec<u16> = (0..words)
        .map(|n| peek_chip(machine, BUFFER + 2 * n))
        .collect();
    let syncs = data.iter().take_while(|&&word| word == 0x4489).count();
    data.drain(..syncs);
    let mut track = vec![0xAAAA, 0xAAAA, 0x4489, 0x4489];
    track.extend(data);
    MfmTrack::from_words(&track)
}

/// The machine reads track `cylinder`, `side` of a random disk; the result
/// is checked against the image.
fn read_track(cylinder: u32, side: u8, seed: u64) {
    let words = 0x1A00u16; // more than one revolution: 6334 words
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, cylinder, side);
    transfer(&mut asm, words, false);
    let end = asm.here();
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    let image = random_adf(seed);
    let disk = Disk::from_adf_bytes(&image).expect("an ADF image");
    assert!(machine.insert_disk(0, disk).unwrap().is_none());
    run_until(&mut machine, end, 150);

    let drive = machine.drive(0).unwrap();
    assert!(drive.motor_on() && drive.is_ready());
    assert_eq!(u32::from(drive.cylinder()), cylinder);
    assert_eq!(drive.side(), side);
    // The disk pointer has moved past the buffer.
    assert_eq!(
        machine.agnus().disk_pointer(),
        BUFFER + 2 * u32::from(words)
    );

    let number = (2 * cylinder + u32::from(side)) as u8;
    let decoded = decode_track(&read_back(&machine, u32::from(words))).unwrap();
    assert_eq!(decoded.good_count(number), 11, "track {number}");
    let data = decoded.track_data(number).expect("eleven good sectors");
    let at = usize::from(number) * TRACK_BYTES;
    assert!(data[..] == image[at..at + TRACK_BYTES], "track {number}");
    // Reading does not change the disk.
    assert!(!machine.disk(0).unwrap().has_dirty_tracks());
}

#[test]
fn the_rom_routine_reads_track_0() {
    read_track(0, 0, 1);
}

#[test]
fn the_rom_routine_reads_the_other_side() {
    read_track(0, 1, 2);
}

#[test]
fn the_rom_routine_seeks_and_reads_cylinder_40() {
    read_track(40, 1, 3);
}

#[test]
fn the_index_pulse_interrupts_through_cia_b() {
    let count = SLOW + 0x100;
    let flags = SLOW + 0x104;
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    start_drive(&mut asm, 0, 0);
    asm.put(move_(Sz::B, Ea::AbsL(CIAB + 0xD00), Ea::D(0))); // clear the ICR
    asm.write_b(0x7F, CIAB + 0xD00);
    asm.write_b(0x90, CIAB + 0xD00); // the FLAG interrupt
    asm.custom(reg::INTREQ, 0x2000);
    asm.custom(reg::INTENA, 0xE000);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    let end = asm.here();
    asm.halt();
    let handler = asm.here();
    asm.put(moveq(0, 7));
    asm.put(move_(Sz::B, Ea::AbsL(CIAB + 0xD00), Ea::D(7)));
    asm.put(move_(Sz::L, Ea::AbsL(flags), Ea::D(6)));
    asm.put(or(Sz::L, Ea::D(7), 6));
    asm.put(move_(Sz::L, Ea::D(6), Ea::AbsL(flags)));
    asm.put(addq(Sz::L, 1, Ea::AbsL(count)));
    asm.custom(reg::INTREQ, 0x2000);
    asm.put(rte());
    let rom = rom_image(machine_common::CODE, &[(24 + 6, handler)], &[&asm]);
    let mut machine = a500(rom);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&random_adf(4)).unwrap())
        .unwrap();
    run_until(&mut machine, end, 100);
    let long = |machine: &Machine, address: u32| {
        let at = (address - SLOW) as usize;
        u32::from_be_bytes(machine.slow_memory()[at..at + 4].try_into().unwrap())
    };
    let before = long(&machine, count);
    // The disk turns five times a second: in 100 fields (1.997 s) the
    // index mark passes ten times.
    for _ in 0..100 {
        machine.run_frame();
    }
    let pulses = long(&machine, count) - before;
    assert!((9..=10).contains(&pulses), "{pulses}");
    // Bit 4 of the ICR is FLAG, bit 7 says the chip interrupted.
    assert_eq!(long(&machine, flags), 0x90);
    assert_eq!(machine.cpu().interrupt_mask(), 0);
}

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
    let sectors = 11 * 544;
    let mut words = vec![0xAAAA; 250];
    words.extend((0..sectors).map(|n| word(first + total - 2 + n)));
    words.extend([0xAAAA; 250]);
    assert!(words.len() > total, "longer than the track");
    words
}

#[test]
fn a_written_track_is_reported_dirty_and_decodes() {
    let cylinder = 3u32;
    let number = 2 * cylinder as u8;
    let mut rng = Rng::new(77);
    let mut data = [0u8; TRACK_BYTES];
    data.fill_with(|| rng.next() as u8);
    let words = track_words(&data, number);

    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, cylinder, 0);
    // Write protection: port A of CIA-A, bit 3, low if protected.
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(5)));
    transfer(&mut asm, words.len() as u16, true);
    let written = asm.here();
    // Read it back with the machine as well.
    transfer(&mut asm, 0x1A00, false);
    let end = asm.here();
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    let mut image = random_adf(5);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    poke_words(&mut machine, BUFFER, &words);
    run_to(&mut machine, written, 50_000_000);
    assert_ne!(machine.cpu().d(5) & 0x08, 0, "not write-protected");

    let disk = machine.disk(0).unwrap();
    assert!(disk.has_dirty_tracks());
    assert_eq!(
        disk.dirty_tracks().collect::<Vec<_>>(),
        [usize::from(number)]
    );
    assert!(disk.is_dirty(usize::from(number)));
    // The host saves the dirty track into its image.
    let original = image.clone();
    disk.save_dirty_tracks(&mut image)
        .expect("an image of the right size");
    let at = usize::from(number) * TRACK_BYTES;
    assert!(
        image[at..at + TRACK_BYTES] == data[..],
        "the new data is in the image"
    );
    assert!(
        image[..at] == original[..at],
        "the tracks before are untouched"
    );
    assert!(image[at + TRACK_BYTES..] == original[at + TRACK_BYTES..]);
    machine.disk_mut(0).unwrap().mark_all_saved();
    assert!(!machine.disk(0).unwrap().has_dirty_tracks());

    // And the machine reads back what it wrote.
    run_until(&mut machine, end, 150);
    let decoded = decode_track(&read_back(&machine, 0x1A00)).unwrap();
    assert!(decoded.track_data(number).expect("eleven good sectors")[..] == data[..]);
    assert!(!machine.disk(0).unwrap().has_dirty_tracks());
}

#[test]
fn a_write_protected_disk_is_not_written() {
    let mut rng = Rng::new(78);
    let mut data = [0u8; TRACK_BYTES];
    data.fill_with(|| rng.next() as u8);
    let words = track_words(&data, 0);
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, 0, 0);
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(5)));
    transfer(&mut asm, words.len() as u16, true);
    let end = asm.here();
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    let image = random_adf(6);
    let mut disk = Disk::from_adf_bytes(&image).unwrap();
    disk.set_write_protected(true);
    machine.insert_disk(0, disk).unwrap();
    poke_words(&mut machine, BUFFER, &words);
    run_until(&mut machine, end, 150);
    assert_eq!(
        machine.cpu().d(5) & 0x08,
        0,
        "the write-protect line is low"
    );
    let disk = machine.disk(0).unwrap();
    assert!(!disk.has_dirty_tracks());
    let mut saved = image.clone();
    disk.save_dirty_tracks(&mut saved);
    assert!(saved == image);
}

#[test]
fn disks_go_in_and_out_and_the_change_line_tells() {
    // The program selects the drive and keeps reading port A of CIA-A.
    let mut asm = Asm::new();
    asm.write_b(0xFF, CIAB + 0x300);
    asm.write_b(0xFF, PRB);
    asm.write_b(!SELECT_0, PRB);
    let top = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(0)));
    asm.branch(cc::T, top);
    let mut machine = machine_common::a500_with(&asm);
    let status = |machine: &mut Machine| {
        machine.run_clocks(200);
        machine.cpu().d(0) as u8
    };
    // No disk: the change line (bit 2) is low. Track 0 (bit 4) is low:
    // the heads are there.
    let empty = status(&mut machine);
    assert_eq!(empty & 0x04, 0, "{empty:#04X}");
    assert_eq!(empty & 0x10, 0);
    assert!(machine.disk(0).is_none());
    assert!(machine.eject_disk(0).is_none());
    // A disk in a drive that is not there is given back.
    assert!(machine.insert_disk(1, Disk::unformatted()).is_err());
    assert_eq!(machine.drives(), 1);
    assert!(machine.drive(1).is_none());
    // Insert: the line stays low until a step (HRM chapter 8, Table 8-5:
    // "the signal goes high ... when a disk is in the drive and a step
    // pulse is received").
    machine.insert_disk(0, Disk::unformatted()).unwrap();
    assert!(machine.disk(0).is_some());
    assert!(machine.drive(0).unwrap().has_disk());
    assert_eq!(status(&mut machine) & 0x04, 0);
    // Replacing a disk gives the old one back.
    let mut protected = Disk::unformatted();
    protected.set_write_protected(true);
    let old = machine.insert_disk(0, protected).unwrap();
    assert!(old.is_some_and(|disk| !disk.is_write_protected()));
    assert_eq!(status(&mut machine) & 0x08, 0, "write-protected: bit 3 low");
    let out = machine.eject_disk(0).expect("the disk");
    assert!(out.is_write_protected());
    assert!(!machine.drive(0).unwrap().has_disk());
}

// ----- Saved states with disks -----
//
// A state names the disk image a disk was made from and holds the tracks
// that differ from it. The host gives the image again when it loads.

/// Saves `machine` and loads the state with `images` as the disk images
/// of the drives: the result must be the machine that was saved.
fn reloaded(machine: &Machine, images: &[Option<&[u8]>]) -> Machine {
    let state = machine.save_state();
    let loaded = match Machine::from_state(&state, machine.rom().to_vec(), images) {
        Ok(loaded) => loaded,
        Err(error) => panic!("the state does not load: {error}"),
    };
    assert!(loaded == *machine, "the loaded machine is another machine");
    assert!(loaded.save_state() == state);
    loaded
}

#[test]
fn a_state_in_the_middle_of_a_read_goes_on_reading() {
    let (cylinder, side) = (7u32, 1u8);
    let words = 0x1A00u16;
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, cylinder, side);
    transfer(&mut asm, words, false);
    let end = asm.here();
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    let image = random_adf(21);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    let images = [Some(&image[..])];

    // Through the spin-up of the motor and the steps of the head, and then
    // through the transfer: a state every few thousand colour clocks.
    let mut spinning_up = 0;
    let mut seeking = 0;
    let mut transferring = 0;
    let mut loaded = reloaded(&machine, &images);
    for moment in 0.. {
        assert!(moment < 2_000, "the routine does not end");
        let pointer = machine.agnus().disk_pointer();
        let in_transfer = pointer > BUFFER && pointer < BUFFER + 2 * u32::from(words);
        // Close together while words are moved, further apart before.
        let clocks = if in_transfer { 60_013 } else { 262_139 };
        machine.run_clocks(clocks);
        loaded.run_clocks(clocks);
        assert!(loaded == machine, "moment {moment}");
        loaded = reloaded(&machine, &images);
        let drive = machine.drive(0).unwrap();
        spinning_up += u32::from(drive.motor_on() && !drive.is_ready());
        seeking += u32::from(drive.cylinder() > 0 && u32::from(drive.cylinder()) < cylinder);
        transferring += u32::from(in_transfer);
        if machine.cpu().pc() == end {
            break;
        }
    }
    assert!(spinning_up >= 1, "moments while the motor spins up");
    assert!(seeking >= 1, "moments between two steps");
    assert!(
        transferring >= 15,
        "moments in the transfer: {transferring}"
    );

    // The machine that came out of the last of all those states has read
    // the track.
    assert_eq!(loaded.agnus().disk_pointer(), BUFFER + 2 * u32::from(words));
    let number = (2 * cylinder + u32::from(side)) as u8;
    let decoded = decode_track(&read_back(&loaded, u32::from(words))).unwrap();
    let data = decoded.track_data(number).expect("eleven good sectors");
    let at = usize::from(number) * TRACK_BYTES;
    assert!(data[..] == image[at..at + TRACK_BYTES]);

    // The state names the image and does not hold the disk: nothing on it
    // has changed.
    let state = loaded.save_state();
    let info = state::inspect(&state).unwrap();
    assert_eq!(info.disks[0], StateDisk::Image(ImageId::of(&image)));
    assert_eq!(info.disks[1..], [StateDisk::Empty; 3]);
    // What it does hold is mostly the track in Chip memory. (The second
    // of silence that nobody has taken packs to nothing.)
    assert!(state.len() < 20_000, "{} bytes", state.len());
    let disk = loaded.disk(0).unwrap();
    assert_eq!(disk.image_id(), Some(ImageId::of(&image)));
    assert_eq!(disk.changed_tracks().count(), 0);
}

#[test]
fn a_state_in_the_middle_of_a_write_goes_on_writing() {
    let cylinder = 3u32;
    let number = 2 * cylinder as u8;
    let mut rng = Rng::new(177);
    let mut data = [0u8; TRACK_BYTES];
    data.fill_with(|| rng.next() as u8);
    let words = track_words(&data, number);

    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, cylinder, 0);
    transfer(&mut asm, words.len() as u16, true);
    let written = asm.here();
    transfer(&mut asm, 0x1A00, false);
    let end = asm.here();
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    let image = random_adf(22);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    poke_words(&mut machine, BUFFER, &words);
    let images = [Some(&image[..])];

    // To the write, and then through it in small steps.
    let last = BUFFER + 2 * words.len() as u32;
    while machine.agnus().disk_pointer() == BUFFER {
        machine.run_clocks(20_011);
    }
    let mut loaded = reloaded(&machine, &images);
    let mut half_written = 0;
    let mut next = machine.clock();
    while machine.cpu().pc() != written {
        assert_eq!(machine.step_instruction(), loaded.step_instruction());
        if machine.clock() < next {
            continue;
        }
        next = machine.clock() + 60_013;
        assert!(loaded == machine);
        loaded = reloaded(&machine, &images);
        let pointer = machine.agnus().disk_pointer();
        if pointer > BUFFER && pointer < last {
            half_written += 1;
            // The track is partly the old one and partly the new one: no
            // standard track, and in the state as it is.
            let disk = loaded.disk(0).unwrap();
            assert_eq!(disk.changed_tracks().collect::<Vec<_>>(), [number.into()]);
            assert!(disk.is_dirty(number.into()));
        }
    }
    assert!(loaded == machine);
    assert!(half_written >= 15, "moments in the write: {half_written}");

    // The machine from the states has written the track, and its disk
    // says so like the other one.
    let disk = loaded.disk(0).unwrap();
    assert_eq!(disk.dirty_tracks().collect::<Vec<_>>(), [number.into()]);
    assert_eq!(disk.image_id(), Some(ImageId::of(&image)));
    let mut saved = image.clone();
    disk.save_dirty_tracks(&mut saved).unwrap();
    let at = usize::from(number) * TRACK_BYTES;
    assert!(saved[at..at + TRACK_BYTES] == data[..]);

    // The host stores the track and says so. The disk still differs from
    // its image, and the state still holds the track.
    loaded.disk_mut(0).unwrap().mark_all_saved();
    machine.disk_mut(0).unwrap().mark_all_saved();
    let mut loaded = reloaded(&loaded, &images);
    let disk = loaded.disk(0).unwrap();
    assert!(!disk.has_dirty_tracks());
    assert!(disk.is_changed(number.into()));
    assert!(!disk.is_changed(0));
    // And it reads back what was written, like the machine that was never
    // saved.
    run_until(&mut loaded, end, 150);
    run_until(&mut machine, end, 150);
    assert!(loaded == machine);
    let decoded = decode_track(&read_back(&loaded, 0x1A00)).unwrap();
    assert!(decoded.track_data(number).expect("eleven good sectors")[..] == data[..]);
}

#[test]
fn the_changed_tracks_of_a_disk_travel_in_the_state() {
    let mut asm = Asm::new();
    asm.halt();
    let rom = machine_common::rom_of(&asm);
    let image = random_adf(23);
    let size = |disk: Disk| {
        let mut machine = a500(rom.clone());
        machine.insert_disk(0, disk).unwrap();
        machine.run_clocks(1_000);
        let loaded = reloaded(&machine, &[Some(&image)]);
        (machine.save_state().len(), loaded)
    };
    let (unchanged, _) = size(Disk::from_adf_bytes(&image).unwrap());

    // A track that the host has stored as sectors and puts back before
    // the disk goes into the drive: a standard track. The state holds its
    // 5,632 bytes of data.
    let mut rng = Rng::new(24);
    let mut data = [0u8; TRACK_BYTES];
    data.fill_with(|| rng.next() as u8);
    let standard = encode_track(&data, 5);
    let disk = Disk::from_adf_bytes(&image)
        .unwrap()
        .with_track(5, standard.clone())
        .unwrap();
    assert_eq!(disk.changed_tracks().collect::<Vec<_>>(), [5]);
    assert!(!disk.has_dirty_tracks(), "nothing for the host to store");
    assert_eq!(disk.image_id(), Some(ImageId::of(&image)));
    let (with_sectors, loaded) = size(disk);
    let disk = loaded.disk(0).unwrap();
    assert!(disk.track(5) == Some(&standard));
    assert!(disk.is_changed(5) && !disk.is_dirty(5));
    let more = with_sectors - unchanged;
    assert!((TRACK_BYTES..TRACK_BYTES + 100).contains(&more), "{more}");

    // A track that is no standard track: bit cells of an odd number, as a
    // copy protection may leave them. The state holds every cell.
    let bits = 100_003;
    let cells: Vec<u8> = (0..bits / 8 + 1).map(|_| rng.next() as u8).collect();
    let raw = MfmTrack::new(cells, bits).unwrap();
    let disk = Disk::from_adf_bytes(&image)
        .unwrap()
        .with_track(5, standard.clone())
        .unwrap()
        .with_track(159, raw.clone())
        .unwrap();
    let (with_cells, loaded) = size(disk);
    let disk = loaded.disk(0).unwrap();
    assert!(disk.track(159) == Some(&raw));
    assert!(disk.track(5) == Some(&standard));
    assert_eq!(disk.changed_tracks().collect::<Vec<_>>(), [5, 159]);
    let more = with_cells - with_sectors;
    assert!((bits / 8..bits / 8 + 200).contains(&more), "{more}");

    // A standard track that starts somewhere else on the disk is not the
    // track that its sectors give: it is kept as bit cells too.
    let turned: Vec<u16> = (0..standard.bit_len() / 16)
        .map(|n| standard.word(16 * (n + 100)))
        .collect();
    let turned = MfmTrack::from_words(&turned);
    let disk = Disk::from_adf_bytes(&image)
        .unwrap()
        .with_track(5, turned.clone())
        .unwrap();
    let (with_turned, loaded) = size(disk);
    assert!(loaded.disk(0).unwrap().track(5) == Some(&turned));
    assert!(with_turned > unchanged + 2 * TRACK_BYTES);

    // There is no track 160, and a track has a longest length.
    let disk = Disk::from_adf_bytes(&image).unwrap();
    assert_eq!(
        disk.clone().with_track(160, standard.clone()).unwrap_err(),
        DiskError::NoSuchTrack { track: 160 }
    );
    let long = MfmTrack::from_bytes(vec![0xAA; 30_000]);
    assert!(matches!(
        disk.with_track(0, long),
        Err(DiskError::TrackTooLong { track: 0, .. })
    ));
}

#[test]
fn a_disk_that_was_made_from_no_image_is_in_the_state_as_a_whole() {
    let mut asm = Asm::new();
    asm.halt();
    let rom = machine_common::rom_of(&asm);
    // Tracks as a host puts them together from somewhere else: the first
    // twenty are standard tracks, the others are empty.
    let mut rng = Rng::new(25);
    let tracks: Vec<MfmTrack> = (0..160u8)
        .map(|number| {
            if number < 20 {
                let mut data = [0u8; TRACK_BYTES];
                data.fill_with(|| rng.next() as u8);
                encode_track(&data, number)
            } else {
                MfmTrack::default()
            }
        })
        .collect();
    let disk = Disk::from_tracks(tracks).unwrap();
    assert_eq!(disk.image_id(), None);
    assert_eq!(disk.changed_tracks().count(), 160);
    let mut machine = a500(rom.clone());
    machine.insert_disk(0, disk.clone()).unwrap();
    machine.run_clocks(1_000);
    let state = machine.save_state();
    assert_eq!(state::inspect(&state).unwrap().disks[0], StateDisk::Whole);
    // No image is asked for, and one that is given is not looked at.
    let loaded = reloaded(&machine, &[]);
    assert!(loaded.disk(0) == Some(&disk));
    let other = random_adf(26);
    let loaded = reloaded(&machine, &[Some(&other)]);
    assert!(loaded.disk(0) == Some(&disk));
    // Twenty tracks of data, and little else.
    assert!(
        (20 * TRACK_BYTES..21 * TRACK_BYTES).contains(&state.len()),
        "{}",
        state.len()
    );
    // An unformatted disk is nearly nothing.
    let mut machine = a500(rom);
    machine.insert_disk(0, Disk::unformatted()).unwrap();
    let loaded = reloaded(&machine, &[]);
    assert!(loaded.disk(0) == Some(&Disk::unformatted()));
    assert!(machine.save_state().len() < 4_096);
}

#[test]
fn a_state_asks_for_the_disk_image_it_was_saved_with() {
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, 2, 0);
    asm.halt();
    let rom = machine_common::rom_of(&asm);
    let mut config = ramona_core::machine::MachineConfig::a500();
    config.drives = 3;
    let mut machine = Machine::new(config, rom.clone()).unwrap();
    let image = random_adf(27);
    let other = random_adf(28);
    let mut protected = Disk::from_adf_bytes(&other).unwrap();
    protected.set_write_protected(true);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    machine.insert_disk(2, protected).unwrap();
    for _ in 0..40 {
        machine.run_frame();
    }
    assert_eq!(machine.drive(0).unwrap().cylinder(), 2);
    let state = machine.save_state();
    let needed = ImageId::of(&image);
    let needed_2 = ImageId::of(&other);
    assert_eq!(needed.len, 901_120);
    assert_eq!(needed.crc32, ramona_disk::crc32(&image));

    // What the state says it needs.
    let info = state::inspect(&state).unwrap();
    assert_eq!(
        info.disks,
        [
            StateDisk::Image(needed),
            StateDisk::Empty,
            StateDisk::Image(needed_2),
            StateDisk::Empty
        ]
    );
    let load = |images: &[Option<&[u8]>]| Machine::from_state(&state, rom.clone(), images);
    let error = |images: &[Option<&[u8]>]| load(images).map(|_| ()).unwrap_err();

    // With both images it loads, and the mechanism is where it was.
    let loaded = load(&[Some(&image), None, Some(&other)]).unwrap();
    assert!(loaded == machine);
    let drive = loaded.drive(0).unwrap();
    assert!(drive.motor_on() && drive.is_ready() && drive.cylinder() == 2);
    assert!(loaded.disk(2).unwrap().is_write_protected());
    // An image for a drive that is empty in the state is not looked at.
    let loaded = load(&[Some(&image), Some(&[1, 2, 3]), Some(&other), Some(&image)]).unwrap();
    assert!(loaded == machine);

    // Without an image, by drive.
    assert_eq!(error(&[]), StateError::MissingDisk { drive: 0, needed });
    assert_eq!(
        error(&[None, None, Some(&other)]),
        StateError::MissingDisk { drive: 0, needed }
    );
    assert_eq!(
        error(&[Some(&image)]),
        StateError::MissingDisk {
            drive: 2,
            needed: needed_2
        }
    );
    // With another image, by drive: the two exchanged, one changed in one
    // byte, one that is no disk image at all.
    assert_eq!(
        error(&[Some(&other), None, Some(&image)]),
        StateError::WrongDisk {
            drive: 0,
            needed,
            given: needed_2
        }
    );
    let mut nearly = other.clone();
    nearly[500_000] ^= 0x10;
    assert_eq!(
        error(&[Some(&image), None, Some(&nearly)]),
        StateError::WrongDisk {
            drive: 2,
            needed: needed_2,
            given: ImageId::of(&nearly)
        }
    );
    assert_eq!(
        error(&[Some(&image[..1000]), None, Some(&other)]),
        StateError::WrongDisk {
            drive: 0,
            needed,
            given: ImageId::of(&image[..1000])
        }
    );
    let text = error(&[Some(&image)]).to_string();
    assert!(text.contains("DF2") && text.contains("901120"), "{text}");

    // A machine that is to take the state stays as it is, with its disks.
    let mut target = Machine::new(config, rom.clone()).unwrap();
    target.insert_disk(1, Disk::unformatted()).unwrap();
    target.run_clocks(10_000);
    let before = target.clone();
    assert_eq!(
        target.load_state(&state, &[Some(&image)]),
        Err(StateError::MissingDisk {
            drive: 2,
            needed: needed_2
        })
    );
    assert!(target == before);
    target
        .load_state(&state, &[Some(&image), None, Some(&other)])
        .unwrap();
    assert!(target == machine);
    assert!(target.disk(1).is_none(), "the state has no disk there");
}

/// Where the contents of the section `name` of a state are, found as the
/// description of the format in `ramona_core::state` says.
fn section(state: &[u8], name: &[u8; 4]) -> std::ops::Range<usize> {
    let mut at = 16;
    while at < state.len() - 4 {
        let length = u32::from_le_bytes(state[at + 6..at + 10].try_into().unwrap()) as usize;
        if state[at..at + 4] == *name {
            return at + 10..at + 10 + length;
        }
        at += 10 + length;
    }
    panic!("no section {}", name.escape_ascii());
}

/// Puts the checksum of a state right after a change.
fn fix_checksum(state: &mut [u8]) {
    let end = state.len() - 4;
    let checksum = state::crc32(&state[..end]);
    state[end..].copy_from_slice(&checksum.to_le_bytes());
}

/// How many times the test below repeats with other patterns: 1, or the
/// number in the environment variable `RAMONA_FUZZ_ROUNDS`.
fn rounds() -> u64 {
    std::env::var("RAMONA_FUZZ_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

/// A machine that reads and writes, by DMA, a track that is no standard
/// track and has an odd length, on a disk with two changed tracks. Then
/// its state is changed where the drives and the disk are, with the
/// checksum put right: whatever comes of it is refused or is a machine
/// that goes on turning its disk.
///
/// The work is cut into two tests so that it runs on two processors:
/// this one makes every second change, the even ones or the odd ones.
fn changed_states_of_drives_and_disks(odd: bool) {
    let (cylinder, side) = (1u32, 0u8);
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, cylinder, side);
    let top = asm.here();
    transfer(&mut asm, 0x0800, false);
    transfer(&mut asm, 0x0100, true);
    asm.branch(cc::T, top);
    let rom = machine_common::rom_of(&asm);
    let image = random_adf(31);
    let mut rng = Rng::new(32);
    let bits = 99_989;
    let mut cells: Vec<u8> = (0..bits / 8 + 1).map(|_| rng.next() as u8).collect();
    // Sync words here and there, for the controller to find.
    for at in (0..cells.len() - 2).step_by(997) {
        cells[at..at + 2].copy_from_slice(&[0x44, 0x89]);
    }
    let mut data = [0u8; TRACK_BYTES];
    data.fill_with(|| rng.next() as u8);
    let disk = Disk::from_adf_bytes(&image)
        .unwrap()
        .with_track(2, MfmTrack::new(cells, bits).unwrap())
        .unwrap()
        .with_track(9, encode_track(&data, 9))
        .unwrap();
    let mut machine = a500(rom.clone());
    machine.insert_disk(0, disk).unwrap();
    // To the second transfer: the first has ended with its interrupt, and
    // the controller writes.
    for _ in 0..200 {
        machine.run_frame();
        if machine.disk(0).unwrap().has_dirty_tracks() {
            break;
        }
    }
    assert!(machine.disk(0).unwrap().is_dirty(2), "the routine writes");
    machine.clear_audio();
    machine.run_clocks(40_000);
    let images = [Some(&image[..])];
    reloaded(&machine, &images);
    let state = machine.save_state();

    let mut loaded = 0;
    let mut refused = 0;
    let mut attempts = 0u32;
    let mut attempt = |changed: &mut Vec<u8>, what: &str| {
        attempts += 1;
        if (attempts % 2 == 1) != odd {
            return;
        }
        fix_checksum(changed);
        match Machine::from_state(changed, rom.clone(), &images) {
            Ok(mut machine) => {
                loaded += 1;
                machine.run_clocks(30_000);
                if loaded % 20 == 0 {
                    // A fifth of a second is a turn of the disk.
                    for _ in 0..10 {
                        machine.run_frame();
                    }
                }
                machine.eject_disk(0);
                machine.run_clocks(20_000);
                assert_eq!(machine.colour_clocks(), machine.clock() / 2, "{what}");
            }
            Err(
                StateError::Damaged(_)
                | StateError::MissingDisk { .. }
                | StateError::WrongDisk { .. }
                | StateError::WrongRom { .. },
            ) => refused += 1,
            Err(error) => panic!("{what}: {error:?}"),
        }
    };
    for round in 0..rounds() {
        let mut rng = Rng::new(0xD15C + round);
        // Every byte of the controller and the drives, and of the list of
        // what is in the drives.
        for name in [b"DISK", b"MDIA"] {
            for at in section(&state, name) {
                let mut changed = state.clone();
                changed[at] ^= match round {
                    0 => 0xFF,
                    1 => 0x01,
                    _ => (rng.next() % 255 + 1) as u8,
                };
                attempt(&mut changed, &format!("byte {at}"));
            }
        }
        // The disk: every byte of what comes before the first track, and
        // bytes anywhere in the tracks.
        let disk = section(&state, b"DSK0");
        let anywhere: Vec<usize> = (0..120)
            .map(|_| disk.start + rng.next() as usize % disk.len())
            .collect();
        for at in (disk.start..disk.start + 80).chain(anywhere) {
            let mut changed = state.clone();
            changed[at] ^= match round {
                0 => 0xFF,
                1 => 0x01,
                _ => (rng.next() % 255 + 1) as u8,
            };
            attempt(&mut changed, &format!("byte {at}"));
        }
        // Numbers at their highest value.
        for name in [b"DISK", b"DSK0"] {
            let contents = section(&state, name);
            for _ in 0..40 {
                let mut changed = state.clone();
                let width = [2, 4, 8][rng.next() as usize % 3];
                let at = contents.start + rng.next() as usize % (contents.len().min(200) - width);
                changed[at..at + width].fill(0xFF);
                attempt(&mut changed, &format!("number at {at}"));
            }
        }
    }
    println!("{loaded} changed states ran, {refused} were refused");
    assert!(loaded > 50 && refused > 50, "{loaded} ran, {refused} not");
}

#[test]
fn a_changed_state_of_drives_and_disks_is_refused_or_runs_part_1() {
    changed_states_of_drives_and_disks(false);
}

#[test]
fn a_changed_state_of_drives_and_disks_is_refused_or_runs_part_2() {
    changed_states_of_drives_and_disks(true);
}

// ----- Fast loading -----

/// A program that loads `tracks` tracks, one after the other from track 0
/// on, as a loader does: the motor on, then for each track a read of a
/// whole revolution and more, a pass over the words in the buffer, and the
/// other side or a step. Then it turns the motor off. Returns the program
/// and the address of its last loop.
fn loader(tracks: u32) -> (Asm, u32) {
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, 0, 0);
    for track in 0..tracks {
        transfer(&mut asm, 0x1A00, false);
        // Something to do with the words: their sum, in slow memory.
        asm.put(common::asm::lea(Ea::AbsL(BUFFER), 0));
        asm.put(move_(Sz::W, Ea::Imm(0x1A00 - 1), Ea::D(0)));
        asm.put(moveq(0, 2));
        let top = asm.here();
        asm.put(common::asm::add(Sz::W, Ea::Inc(0), 2));
        asm.dbra(0, top);
        asm.put(move_(Sz::W, Ea::D(2), Ea::AbsL(SLOW + 0x400 + 2 * track)));
        let idle = !MOTOR & !SELECT_0 & !OUTWARD;
        if track % 2 == 0 {
            asm.write_b(idle & !SIDE_0, PRB);
        } else {
            asm.write_b(idle & !STEP, PRB);
            asm.write_b(idle, PRB);
            delay(&mut asm, 18);
        }
    }
    asm.write_b(0xFF, PRB);
    asm.write_b(!SELECT_0, PRB);
    let end = asm.here();
    asm.halt();
    (asm, end)
}

#[test]
fn fast_loading_changes_nothing_in_the_machine() {
    let (asm, end) = loader(3);
    let image = random_adf(31);
    let mut slow = machine_common::a500_with(&asm);
    assert!(!slow.fast_loading(), "off in a new machine");
    slow.insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    let mut fast = slow.clone();
    let mut switched = slow.clone();
    fast.set_fast_loading(true);
    let mut loading = 0;
    for field in 0.. {
        assert!(field < 400, "the loader does not end");
        switched.set_fast_loading(field % 3 == 0);
        for machine in [&mut slow, &mut fast, &mut switched] {
            machine.run_frame();
        }
        // The whole machine, to the last bit, but for the switch itself.
        for machine in [&fast, &switched] {
            assert_eq!(machine.clock(), slow.clock());
            let mut same = machine.clone();
            same.set_fast_loading(false);
            assert!(same == slow, "field {field}");
        }
        assert!(!slow.may_run_unthrottled());
        assert_eq!(fast.is_loading(), slow.is_loading());
        assert_eq!(fast.may_run_unthrottled(), slow.is_loading());
        loading += u32::from(slow.is_loading());
        if slow.cpu().pc() == end && !slow.is_loading() {
            break;
        }
    }
    assert!(loading > 50, "fields while loading: {loading}");
}

#[test]
fn fast_loading_covers_the_whole_load_and_ends_with_it() {
    let (asm, end) = loader(6);
    let image = random_adf(32);
    let mut machine = machine_common::a500_with(&asm);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    // What the program makes of the tracks without the option.
    let mut plain = machine.clone();
    run_until(&mut plain, end, 400);
    machine.set_fast_loading(true);
    assert!(!machine.may_run_unthrottled(), "nothing has begun");
    // The fields the host waits for and those it runs through.
    let (mut waited, mut passed) = (0, 0);
    while machine.cpu().pc() != end {
        if machine.may_run_unthrottled() {
            passed += 1;
        } else {
            waited += 1;
        }
        machine.run_frame();
        assert!(waited + passed < 400, "the loader does not end");
    }
    // Half a second for the motor and six revolutions, and more for the
    // rest: two seconds at least, of which the user waits for the few
    // fields before the motor turns and the pause between the motor and
    // the first word.
    assert!(passed >= 100, "{passed} fields run through");
    assert!(waited <= 5, "{waited} fields waited for");
    // All tracks have arrived: the six sums are the same, and not those of
    // an empty buffer, and the last track is in the buffer.
    let sums = |machine: &Machine| machine.slow_memory()[0x400..0x40C].to_vec();
    assert_eq!(sums(&machine), sums(&plain));
    assert!(
        sums(&machine)
            .as_chunks::<2>()
            .0
            .iter()
            .all(|s| *s != [0, 0])
    );
    let decoded = decode_track(&read_back(&machine, 0x1A00)).unwrap();
    let data = decoded.track_data(5).expect("eleven good sectors");
    assert!(data[..] == image[5 * TRACK_BYTES..6 * TRACK_BYTES]);
    // A quarter of a second later the machine is back at its own speed,
    // and stays there.
    for _ in 0..14 {
        machine.run_frame();
    }
    for _ in 0..20 {
        assert!(!machine.may_run_unthrottled());
        machine.run_frame();
    }
}

#[test]
fn an_empty_drive_and_a_write_are_no_loading() {
    // A motor that turns without a disk.
    let mut asm = Asm::new();
    asm.boot();
    asm.write_b(0xFF, CIAB + 0x300);
    asm.write_b(0xFF, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(!MOTOR & !SELECT_0, PRB);
    asm.halt();
    let mut machine = machine_common::a500_with(&asm);
    machine.set_fast_loading(true);
    for _ in 0..10 {
        machine.run_frame();
        assert!(!machine.may_run_unthrottled());
    }

    // A track is written: the machine keeps its speed, and what it writes
    // is the same with the option and without.
    let mut data = [0u8; TRACK_BYTES];
    data.fill(0x5C);
    let words = track_words(&data, 0);
    let mut asm = Asm::new();
    asm.boot();
    start_drive(&mut asm, 0, 0);
    let start = asm.here();
    transfer(&mut asm, words.len() as u16, true);
    let end = asm.here();
    asm.halt();
    let written = [false, true].map(|fast| {
        let mut machine = machine_common::a500_with(&asm);
        machine.set_fast_loading(fast);
        let image = random_adf(33);
        machine
            .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
            .unwrap();
        poke_words(&mut machine, BUFFER, &words);
        run_to(&mut machine, start, 50_000_000);
        while machine.cpu().pc() != end {
            assert!(!machine.may_run_unthrottled());
            machine.run_frame();
        }
        let mut saved = image.clone();
        machine
            .disk(0)
            .unwrap()
            .save_dirty_tracks(&mut saved)
            .unwrap();
        assert!(saved[..TRACK_BYTES] == data[..]);
        (machine.clock(), saved)
    });
    assert!(written[0] == written[1]);
}

#[test]
fn a_state_and_a_power_cycle_keep_the_setting_of_fast_loading() {
    let (asm, _) = loader(2);
    let image = random_adf(34);
    let images = [Some(&image[..])];
    let mut machine = machine_common::a500_with(&asm);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    machine.set_fast_loading(true);
    let mut loading = 0;
    for _ in 0..60 {
        machine.run_frame();
        let loaded = reloaded(&machine, &images);
        assert!(loaded.fast_loading());
        assert_eq!(loaded.may_run_unthrottled(), machine.may_run_unthrottled());
        loading += u32::from(loaded.may_run_unthrottled());
    }
    assert!(loading > 20, "{loading}");
    machine.reset();
    assert!(machine.fast_loading());
    machine.power_on();
    assert!(machine.fast_loading());
    assert!(!machine.is_loading());
    machine.set_fast_loading(false);
    assert!(!reloaded(&machine, &images).fast_loading());
}

/// What fast loading gains on this computer. A measurement, not a check:
///
/// ```text
/// cargo test --release -p ramona-core --test machine_disk -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement: run in release mode with --ignored --nocapture"]
fn speed_of_a_load() {
    let tracks = 60;
    let (asm, end) = loader(tracks);
    let mut machine = machine_common::a500_with(&asm);
    machine
        .insert_disk(0, Disk::from_adf_bytes(&random_adf(35)).unwrap())
        .unwrap();
    machine.set_fast_loading(true);
    let field = 1.0 / 50.08;
    let (mut waited, mut passed) = (0u32, 0u32);
    let start = std::time::Instant::now();
    while machine.cpu().pc() != end {
        if machine.may_run_unthrottled() {
            passed += 1;
        } else {
            waited += 1;
        }
        machine.run_frame();
        machine.clear_audio();
    }
    let run = start.elapsed().as_secs_f64();
    // The fields the host waits for take their real time.
    let fast = f64::from(waited) * field + run;
    let slow = f64::from(waited + passed) * field;
    println!(
        "{tracks} tracks: {slow:.1} s at the speed of an Amiga, {fast:.1} s with fast loading \
         ({passed} fields run through, {waited} waited for), {:.1} times as fast",
        slow / fast
    );
}
