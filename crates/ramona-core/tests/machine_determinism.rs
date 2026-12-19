//! The machine is deterministic: the same ROM with the same inputs at the
//! same times gives the same machine, and a copy made in the middle of a
//! run goes on exactly like the original.

mod common;
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::{Joystick, Machine};

use common::Rng;
use machine_common::{a500, busy_rom};

/// What a host does between two fields, drawn from `rng`.
fn random_input(machine: &mut Machine, rng: &mut Rng) {
    match rng.next() % 12 {
        0 => {
            machine.key_down((rng.next() % 0x68) as u8);
        }
        1 => {
            machine.key_up((rng.next() % 0x68) as u8);
        }
        2 | 3 => machine.move_mouse(0, rng.next() as i8, rng.next() as i8),
        4 => {
            let bits = rng.next();
            let stick = Joystick {
                up: bits & 1 != 0,
                down: bits & 2 != 0,
                left: bits & 4 != 0,
                right: bits & 8 != 0,
            };
            machine.set_joystick(1, stick, bits & 16 != 0);
        }
        5 => {
            let bits = rng.next();
            machine.set_mouse_buttons(0, bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        }
        6 => {
            let mut disk = Disk::unformatted();
            disk.set_write_protected(rng.next() & 1 != 0);
            let _ = machine.insert_disk(0, disk);
        }
        7 => {
            machine.eject_disk(0);
        }
        _ => {}
    }
}

/// Runs `frames` fields with inputs from `rng`, and a few steps of other
/// sizes in between.
fn run(machine: &mut Machine, rng: &mut Rng, frames: u32) {
    for _ in 0..frames {
        random_input(machine, rng);
        machine.run_frame();
        if rng.next().is_multiple_of(4) {
            machine.run_clocks(u64::from(rng.next() % 50_000));
        }
        if rng.next().is_multiple_of(8) {
            machine.clear_audio();
        }
    }
}

#[test]
fn two_machines_with_the_same_inputs_stay_identical() {
    let rom = busy_rom();
    let mut first = a500(rom.clone());
    let mut second = a500(rom);
    let mut rng_first = Rng::new(11);
    let mut rng_second = Rng::new(11);
    for round in 0..10 {
        run(&mut first, &mut rng_first, 5);
        run(&mut second, &mut rng_second, 5);
        assert!(first == second, "round {round}");
        assert_eq!(first.clock(), second.clock());
        assert!(first.frame_buffer() == second.frame_buffer());
        assert_eq!(first.audio_samples(), second.audio_samples());
    }
    // The program did run: its interrupt has counted the fields, the
    // picture is not one colour and there is sound.
    let fields = u32::from_be_bytes(first.slow_memory()[0x14..0x18].try_into().unwrap());
    assert!(fields >= 40, "{fields}");
    let picture = first.frame_buffer();
    assert!(picture.chunks(4).any(|pixel| pixel != &picture[0..4]));
    first.clear_audio();
    first.run_frame();
    assert!(first.audio_samples().iter().any(|&sample| sample != 0));
}

#[test]
fn different_inputs_make_different_machines() {
    let rom = busy_rom();
    let mut first = a500(rom.clone());
    let mut second = a500(rom);
    for _ in 0..3 {
        first.run_frame();
        second.run_frame();
    }
    assert!(first == second);
    second.move_mouse(0, 1, 0);
    first.run_frame();
    second.run_frame();
    assert!(first != second);
}

#[test]
fn a_copy_made_in_the_middle_of_a_run_goes_on_like_the_original() {
    let rom = busy_rom();
    let mut original = a500(rom.clone());
    let mut rng = Rng::new(23);
    run(&mut original, &mut rng, 7);
    // Not on a field boundary, and in the middle of whatever is going on.
    original.run_clocks(123_457);
    for _ in 0..3 {
        original.step_instruction();
    }
    let mut copy = original.clone();
    assert!(copy == original);
    let mut rng_copy = Rng::new(99);
    let mut rng_original = Rng::new(99);
    run(&mut original, &mut rng_original, 12);
    run(&mut copy, &mut rng_copy, 12);
    assert!(copy == original);
    assert!(copy.frame_buffer() == original.frame_buffer());
    assert_eq!(copy.audio_samples(), original.audio_samples());
    assert_eq!(copy.clock(), original.clock());
    assert_eq!(copy.instructions(), original.instructions());

    // The copy is independent: running one does not move the other.
    let clock = original.clock();
    copy.run_frame();
    assert_eq!(original.clock(), clock);
    assert!(copy != original);

    // And a machine that ran straight through, without being copied, is
    // in the same state as the original.
    let mut straight = a500(rom);
    let mut rng = Rng::new(23);
    run(&mut straight, &mut rng, 7);
    straight.run_clocks(123_457);
    for _ in 0..3 {
        straight.step_instruction();
    }
    let mut rng = Rng::new(99);
    run(&mut straight, &mut rng, 12);
    assert!(straight == original);
}

#[test]
fn a_run_does_not_depend_on_how_it_is_cut_into_calls() {
    // The same stretch of time as fields, and instruction by instruction.
    let rom = busy_rom();
    let mut by_field = a500(rom.clone());
    let mut by_step = a500(rom);
    for _ in 0..4 {
        by_field.run_frame();
    }
    while by_step.clock() < by_field.clock() {
        by_step.step_instruction();
    }
    assert_eq!(by_step.clock(), by_field.clock());
    assert!(by_step == by_field);
}
