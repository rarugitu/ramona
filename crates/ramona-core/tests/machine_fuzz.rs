//! Random ROMs and random inputs: whatever a program does, the machine
//! must not panic, must keep its clocks in step and must keep delivering
//! fields.

mod common;
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::{FRAME_HEIGHT, FRAME_WIDTH, Joystick, Machine, MachineConfig};

use common::Rng;
use machine_common::{CODE, ROM, STACK};

/// Random input between two fields.
fn random_input(machine: &mut Machine, rng: &mut Rng, adf: &[u8]) {
    for _ in 0..rng.next() % 4 {
        match rng.next() % 10 {
            0 => {
                machine.key_down(rng.next() as u8);
            }
            1 => {
                machine.key_up(rng.next() as u8);
            }
            2 => machine.move_mouse(
                (rng.next() % 2) as usize,
                rng.next() as i8,
                rng.next() as i8,
            ),
            3 => {
                let bits = rng.next();
                let stick = Joystick {
                    up: bits & 1 != 0,
                    down: bits & 2 != 0,
                    left: bits & 4 != 0,
                    right: bits & 8 != 0,
                };
                machine.set_joystick((bits >> 8 & 1) as usize, stick, bits & 16 != 0);
            }
            4 => {
                let bits = rng.next();
                machine.set_mouse_buttons(
                    (bits >> 8 & 1) as usize,
                    bits & 1 != 0,
                    bits & 2 != 0,
                    bits & 4 != 0,
                );
            }
            5 => {
                let mut disk = if rng.next().is_multiple_of(2) {
                    Disk::from_adf_bytes(adf).expect("an ADF image")
                } else {
                    Disk::unformatted()
                };
                disk.set_write_protected(rng.next().is_multiple_of(2));
                let _ = machine.insert_disk((rng.next() % 5) as usize, disk);
            }
            6 => {
                machine.eject_disk((rng.next() % 5) as usize);
            }
            7 if rng.next().is_multiple_of(16) => machine.reset(),
            8 if rng.next().is_multiple_of(64) => machine.power_on(),
            _ => {}
        }
    }
}

/// Runs a machine on `rom` for `frames` fields with random inputs and
/// checks what must hold whatever happens.
fn torture(config: MachineConfig, rom: Vec<u8>, seed: u64, frames: u32) {
    let mut rng = Rng::new(seed);
    let adf: Vec<u8> = (0..901_120)
        .map(|n| (n as u32).wrapping_mul(2_654_435_761) as u8)
        .collect();
    let mut machine = Machine::new(config, rom).expect("a valid machine");
    for _ in 0..frames {
        random_input(&mut machine, &mut rng, &adf);
        let clock = machine.clock();
        let fields = machine.frames();
        let ended = machine.run_frame();
        // A field has ended, or the call has given up after two fields'
        // time. (An instruction can end more than one field if it waits
        // for the chip bus as long as the machine lets it.)
        assert_eq!(ended, machine.frames() > fields);
        // Not more than the limit and the longest wait of one instruction
        // on top: a field for each of its bus cycles.
        let elapsed = machine.clock() - clock;
        assert!(elapsed <= (2 + 40) * 313 * 228 * 2, "{elapsed}");
        assert_eq!(machine.colour_clocks(), machine.clock() / 2);
        assert_eq!(machine.frame_buffer().len(), FRAME_WIDTH * FRAME_HEIGHT * 4);
        assert!(
            machine
                .frame_buffer()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        let (line, h) = machine.beam();
        assert!(line < 314 && h < 228);
        if rng.next().is_multiple_of(3) {
            machine.clear_audio();
        }
        if rng.next().is_multiple_of(8) {
            let copy = machine.clone();
            assert!(copy == machine);
            machine = copy;
        }
    }
}

/// An image of random bytes.
fn random_bytes(rng: &mut Rng, size: usize) -> Vec<u8> {
    (0..size).map(|_| rng.next() as u8).collect()
}

/// Gives a random image reset vectors and exception vectors that lead
/// into the ROM, so that the processor keeps running whatever it meets.
fn with_vectors(mut image: Vec<u8>, rng: &mut Rng) -> Vec<u8> {
    let base = if image.len() == 0x4_0000 {
        0xFC_0000
    } else {
        ROM
    };
    for vector in 0..256usize {
        let target = base + 0x400 + ((rng.next() % 0x3_0000) & !1);
        image[4 * vector..4 * vector + 4].copy_from_slice(&target.to_be_bytes());
    }
    image[0..4].copy_from_slice(&STACK.to_be_bytes());
    image[4..8].copy_from_slice(&(base + 0x400).to_be_bytes());
    image
}

/// A program of random instructions that mostly write random values to
/// the custom chip registers and the 8520s, between random other words.
fn register_storm(rng: &mut Rng, size: usize) -> Vec<u8> {
    let mut image = vec![0u8; size];
    let mut program: Vec<u16> = Vec::new();
    let mut put = |_: &mut Vec<u8>, word: u16| program.push(word);
    // Overlay off first, in most images.
    if !rng.next().is_multiple_of(4) {
        for word in [
            0x13FC, 0x0003, 0x00BF, 0xE201, 0x13FC, 0x0002, 0x00BF, 0xE001,
        ] {
            put(&mut image, word);
        }
    }
    for _ in 0..0x3000 {
        match rng.next() % 16 {
            // MOVE.W #random,$DFFxxx
            0..=7 => {
                let register = (rng.next() % 0x100 * 2) as u16;
                for word in [0x33FC, rng.next() as u16, 0x00DF, 0xF000 | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.B #random,$BFDx00 or $BFEx01
            8..=9 => {
                let register = (rng.next() % 16 * 0x100) as u16;
                let low = if rng.next().is_multiple_of(2) {
                    0xD000
                } else {
                    0xE001
                };
                for word in [0x13FC, rng.next() as u16 & 0xFF, 0x00BF, low | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.W $DFFxxx,D0 and MOVE.B from an 8520
            10 => {
                for word in [0x3039, 0x00DF, 0xF000 | (rng.next() % 0x100 * 2) as u16] {
                    put(&mut image, word);
                }
            }
            11 => {
                let register = (rng.next() % 16 * 0x100) as u16;
                let low = if rng.next().is_multiple_of(2) {
                    0xD000
                } else {
                    0xE001
                };
                for word in [0x1039, 0x00BF, low | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.L #random,address in Chip memory
            12..=13 => {
                let address = (rng.next() % 0x8_0000) & !1;
                for word in [
                    0x23FC,
                    rng.next() as u16,
                    rng.next() as u16,
                    (address >> 16) as u16,
                    address as u16,
                ] {
                    put(&mut image, word);
                }
            }
            // MOVE #random,SR with the supervisor bit kept: interrupts.
            14 => {
                for word in [0x46FC, 0x2000 | (rng.next() as u16 & 0x0700)] {
                    put(&mut image, word);
                }
            }
            _ => put(&mut image, rng.next() as u16),
        }
    }
    // Back to the start.
    for word in [0x4EF9, 0x00F8, 0x0400] {
        put(&mut image, word);
    }
    for (index, word) in program.iter().enumerate() {
        let at = 0x400 + 2 * index;
        image[at..at + 2].copy_from_slice(&word.to_be_bytes());
    }
    // Vectors: random even addresses in the program.
    let base = if size == 0x4_0000 { 0xFC_0000 } else { ROM };
    for vector in 2..256usize {
        let target = base + 0x400 + ((rng.next() % 0x1_0000) & !1);
        image[4 * vector..4 * vector + 4].copy_from_slice(&target.to_be_bytes());
    }
    image[0..4].copy_from_slice(&STACK.to_be_bytes());
    image[4..8].copy_from_slice(&CODE.to_be_bytes());
    image
}

/// How many times each test repeats its runs with other seeds: 1, or the
/// number in the environment variable `RAMONA_FUZZ_ROUNDS` for a longer
/// search (`RAMONA_FUZZ_ROUNDS=50 cargo test --release ...`).
fn rounds() -> u64 {
    std::env::var("RAMONA_FUZZ_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

#[test]
fn roms_of_random_bytes() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xF00D + round);
        for seed in 0..6u64 {
            let size = if seed.is_multiple_of(2) {
                0x8_0000
            } else {
                0x4_0000
            };
            let image = random_bytes(&mut rng, size);
            torture(MachineConfig::a500(), image, 1000 * round + seed, 12);
        }
    }
}

#[test]
fn random_roms_with_vectors_that_keep_the_processor_running() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xBEEF + round);
        for seed in 0..8u64 {
            let size = if seed.is_multiple_of(2) {
                0x8_0000
            } else {
                0x4_0000
            };
            let image = with_vectors(random_bytes(&mut rng, size), &mut rng);
            torture(MachineConfig::a500(), image, 1000 * round + 100 + seed, 12);
        }
    }
}

#[test]
fn storms_of_random_register_writes() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xC0FFEE + round);
        for seed in 0..12 {
            let image = register_storm(&mut rng, 0x8_0000);
            torture(MachineConfig::a500(), image, 1000 * round + 200 + seed, 15);
        }
    }
}

#[test]
fn storms_on_other_configurations() {
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 4;
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.slow_memory = 0;
    small.drives = 2;
    small.audio_rate = 22_050;
    let mut ntsc = MachineConfig::a500();
    ntsc.video = ramona_core::agnus::VideoStandard::Ntsc;
    for round in 0..rounds() {
        let mut rng = Rng::new(0xABCD + round);
        for (seed, config) in [plus, small, ntsc, plus, small, ntsc]
            .into_iter()
            .enumerate()
        {
            let image = register_storm(&mut rng, 0x8_0000);
            torture(config, image, 1000 * round + 300 + seed as u64, 12);
        }
    }
}
