//! How long it takes to save and to load a state, and how large a state
//! is. A measurement, not a check:
//!
//! ```text
//! cargo test --release -p ramona-core --test machine_state_speed -- --ignored --nocapture
//! ```
//!
//! The product has to save in 0.3 seconds and load in 0.5 seconds in a
//! browser (PRD 7.2). Natively a few milliseconds are what leaves room for
//! that.

mod common;
mod machine_common;

use std::time::Instant;

use ramona_core::floppy::Disk;
use ramona_core::machine::Machine;
use ramona_disk::mfm::MfmTrack;

use machine_common::{Asm, a500, a500_with, busy_rom};

/// The mean time of `repeats` calls of `work`, in milliseconds.
fn milliseconds<T>(repeats: u32, mut work: impl FnMut() -> T) -> f64 {
    let start = Instant::now();
    for _ in 0..repeats {
        std::hint::black_box(work());
    }
    start.elapsed().as_secs_f64() * 1000.0 / f64::from(repeats)
}

/// Prints one line of the table for `machine`, whose disks were made
/// from `images`.
fn measure(name: &str, machine: &mut Machine, images: &[Option<&[u8]>]) {
    let rom = machine.rom().to_vec();
    let state = machine.save_state();
    let repeats = 200;
    let save = milliseconds(repeats, || machine.save_state());
    let load_new = milliseconds(repeats, || {
        Machine::from_state(&state, rom.clone(), images).expect("the state")
    });
    let twin = machine.clone();
    let load = milliseconds(repeats, || {
        machine.load_state(&state, images).expect("the state");
    });
    assert!(*machine == twin);
    println!(
        "{name:<44} {:>9} bytes   save {save:>6.3} ms   load {load:>6.3} ms   new machine {load_new:>6.3} ms",
        state.len()
    );
}

#[test]
#[ignore = "a measurement: run in release mode with --ignored --nocapture"]
fn time_and_size_of_states() {
    // An A500 with 512 KB of Chip memory and 512 KB of slow memory, as
    // all machines here.
    let mut asm = Asm::new();
    asm.halt();
    let mut idle = a500_with(&asm);
    for _ in 0..10 {
        idle.run_frame();
        idle.clear_audio();
    }
    measure("idle, memory empty", &mut idle, &[]);

    let mut busy = a500(busy_rom());
    for _ in 0..10 {
        busy.run_frame();
        busy.clear_audio();
    }
    busy.run_clocks(70_000);
    measure("busy: picture, sound, a blit", &mut busy, &[]);

    // Memory that does not pack: the worst case for the size.
    let mut full = a500(busy_rom());
    for _ in 0..10 {
        full.run_frame();
        full.clear_audio();
    }
    let mut seed = 0x1234_5678u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as u8
    };
    full.chip_memory_mut()[0x2_0000..].fill_with(&mut noise);
    full.slow_memory_mut()[0x1000..].fill_with(&mut noise);
    measure("busy, all memory random bytes", &mut full, &[]);

    // With a disk: the image is given again on loading, and encoded
    // again.
    let image: Vec<u8> = (0..901_120u32)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 11) as u8)
        .collect();
    let mut with_disk = busy.clone();
    with_disk
        .insert_disk(0, Disk::from_adf_bytes(&image).unwrap())
        .unwrap();
    measure(
        "busy, a disk, no track changed",
        &mut with_disk,
        &[Some(&image)],
    );

    // Ten tracks changed, as a program leaves them that saves a game.
    let mut disk = Disk::from_adf_bytes(&image).unwrap();
    for track in 40..50 {
        let cells = disk.track(track + 1).unwrap().clone();
        let turned: Vec<u16> = (0..cells.bit_len() / 16)
            .map(|n| cells.word(16 * (n + 77)))
            .collect();
        disk = disk
            .with_track(track, MfmTrack::from_words(&turned))
            .unwrap();
    }
    let mut changed = busy.clone();
    changed.insert_disk(0, disk).unwrap();
    measure(
        "busy, a disk, ten tracks changed",
        &mut changed,
        &[Some(&image)],
    );

    // A disk made from no image: all 160 tracks are in the state.
    let tracks: Vec<MfmTrack> = (0..160)
        .map(|track| with_disk.disk(0).unwrap().track(track).unwrap().clone())
        .collect();
    let mut whole = busy.clone();
    whole
        .insert_disk(0, Disk::from_tracks(tracks).unwrap())
        .unwrap();
    measure("busy, a disk that is in the state whole", &mut whole, &[]);
}
