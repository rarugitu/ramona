//! How fast the machine runs. A measurement, not a check:
//!
//! ```text
//! cargo test --release -p ramona-core --test machine_speed -- --ignored --nocapture
//! ```
//!
//! With `RAMONA_BUSY_ROM=<path>` in the environment the test also writes
//! its ROM to that file, for the `run` example.

mod common;
mod machine_common;

use std::time::Instant;

use machine_common::{a500, busy_rom};

#[test]
fn the_busy_rom_keeps_the_chips_busy() {
    let mut machine = a500(busy_rom());
    for _ in 0..12 {
        machine.run_frame();
    }
    // Bit-planes, Copper, blitter, sprites and audio channel 0 are on.
    assert_eq!(machine.agnus().dmacon(), 0x03E1);
    machine.clear_audio();
    machine.record_chip_bus(true);
    machine.run_frame();
    let log = machine.chip_bus_log();
    let blitter = log
        .iter()
        .filter(|event| event.user == ramona_core::machine::ChipBusUser::Blitter)
        .count();
    // The blit of 64 rows of 20 words, A to D: two bus cycles a word.
    assert_eq!(blitter, 64 * 20 * 2);
    assert!(log.len() > blitter + 5_000, "the processor is at work too");
    assert!(machine.audio_samples().iter().any(|&sample| sample != 0));
    // The Copper's colour bands and the bit-planes make a picture of many
    // colours.
    let (pixels, _) = machine.frame_buffer().as_chunks::<4>();
    let mut colours = pixels.to_vec();
    colours.sort_unstable();
    colours.dedup();
    assert!(colours.len() > 50, "{}", colours.len());
}

#[test]
#[ignore = "a measurement: run in release mode with --ignored --nocapture"]
fn speed_of_the_busy_rom() {
    let rom = busy_rom();
    if let Ok(path) = std::env::var("RAMONA_BUSY_ROM") {
        std::fs::write(&path, &rom).expect("the ROM file");
        println!("wrote {path}");
    }
    let mut machine = a500(rom);
    for _ in 0..10 {
        machine.run_frame();
    }
    let frames = 500;
    let instructions = machine.instructions();
    let start = Instant::now();
    for _ in 0..frames {
        machine.run_frame();
        machine.clear_audio();
    }
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "{frames} fields in {seconds:.3} s: {:.0} fields per second, {:.1} times real time, {:.1} million instructions per second",
        f64::from(frames) / seconds,
        f64::from(frames) / 50.08 / seconds,
        (machine.instructions() - instructions) as f64 / seconds / 1e6,
    );
}
