//! The disk drive from the processor's side: a routine in the test ROM
//! turns the motor on, seeks, and reads and writes whole tracks by DMA.
//!
//! The disk is a synthetic ADF image of random bytes.

mod common;
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::Machine;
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
