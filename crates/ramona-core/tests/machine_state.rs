//! Saved states: a machine that is saved and loaded is the machine that
//! was saved, at whatever moment, and goes on like it; and bytes that are
//! not a state this build can load completely are refused with the reason,
//! whatever they are.
//!
//! The states with disks in them are in `machine_disk.rs`, next to the
//! routines that read and write disks; states at random moments of random
//! programs are in `machine_fuzz.rs`.

mod common;
mod machine_common;

use ramona_core::agnus::VideoStandard;
use ramona_core::cpu::State;
use ramona_core::floppy::Disk;
use ramona_core::machine::{Joystick, Machine, MachineConfig};
use ramona_core::state::{
    self, FORMAT_VERSION, ImageId, MAGIC, MAX_STATE_BYTES, StateDisk, StateError, crc32,
};

use common::asm::{addq, andi, illegal, lea, move_, move_to_sr, ori, rte, stop, subq};
use common::{Ea, Rng, Sz};
use machine_common::{
    Asm, CIAA, CIAB, CODE, CUSTOM, SLOW, a500, a500_with, busy_rom, cc, reg, rom_image,
};

// ----- What the tests do with a machine -----

/// Saves `machine`, builds a machine from the state and checks that it is
/// the machine that was saved, to the last bit, and that it gives the same
/// state again. Returns the new machine.
fn reloaded(machine: &Machine) -> Machine {
    let state = machine.save_state();
    let loaded = match Machine::from_state(&state, machine.rom().to_vec(), &[]) {
        Ok(loaded) => loaded,
        Err(error) => panic!("the state does not load: {error}"),
    };
    assert!(loaded == *machine, "the loaded machine is another machine");
    // What a host shows and plays at once.
    assert!(loaded.frame_buffer() == machine.frame_buffer());
    assert!(loaded.audio_samples() == machine.audio_samples());
    assert!(loaded.save_state() == state, "the state of the state");
    loaded
}

/// Runs two machines that are equal for `frames` fields and checks after
/// each that they still are, with the same picture and the same sound.
fn run_alike(first: &mut Machine, second: &mut Machine, frames: u32) {
    for frame in 0..frames {
        assert_eq!(first.run_frame(), second.run_frame());
        assert!(
            first.frame_buffer() == second.frame_buffer(),
            "the picture of field {frame}"
        );
        assert!(
            first.audio_samples() == second.audio_samples(),
            "the sound of field {frame}"
        );
        assert_eq!(first.clock(), second.clock());
        assert!(first == second, "the machines after field {frame}");
        if frame % 2 == 1 {
            first.clear_audio();
            second.clear_audio();
        }
    }
}

/// What a host does between two calls, drawn from `rng`.
fn random_input(machine: &mut Machine, rng: &mut Rng) {
    match rng.next() % 10 {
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
        6 => machine.clear_audio(),
        _ => {}
    }
}

/// The long word at `address` of slow memory.
fn slow_long(machine: &Machine, address: u32) -> u32 {
    let at = (address - SLOW) as usize;
    u32::from_be_bytes(machine.slow_memory()[at..at + 4].try_into().unwrap())
}

// ----- Round trips -----

#[test]
fn a_busy_machine_is_the_same_after_saving_and_loading_at_many_moments() {
    let mut machine = a500(busy_rom());
    let mut rng = Rng::new(0x5A7E);
    let mut blits = 0;
    let mut sounds = 0;
    let mut in_picture = 0;
    let mut copper_at_work = 0;
    let mut sprites = 0;
    for moment in 0..48 {
        random_input(&mut machine, &mut rng);
        // Anywhere in a field, and not on the boundary of anything.
        machine.run_clocks(u64::from(rng.next() % 60_000) + 1);
        for _ in 0..rng.next() % 5 {
            machine.step_instruction();
        }
        let mut loaded = reloaded(&machine);
        blits += u32::from(machine.agnus().dmaconr() & 0x4000 != 0);
        sounds += u32::from(!machine.audio_samples().is_empty());
        let (line, _) = machine.beam();
        in_picture += u32::from((0x30..0x100).contains(&line));
        let copper = machine.agnus().copper();
        copper_at_work += u32::from(copper.pc != copper.location[0]);
        sprites += u32::from(machine.agnus().sprite(0).active);
        if moment % 6 == 0 {
            // And the machine from the state goes on like a copy of the
            // original.
            let mut copy = machine.clone();
            run_alike(&mut copy, &mut loaded, 3);
        }
    }
    // The moments were in the middle of things.
    assert!(blits >= 2, "moments with a blit in progress: {blits}");
    assert!(sounds >= 10, "moments with samples waiting: {sounds}");
    assert!(in_picture >= 10, "moments in the picture: {in_picture}");
    assert!(copper_at_work >= 10, "{copper_at_work}");
    assert!(sprites >= 1, "moments inside the sprite: {sprites}");
}

#[test]
fn a_state_can_be_taken_between_any_two_instructions() {
    let mut machine = a500(busy_rom());
    for _ in 0..4 {
        machine.run_frame();
    }
    // To the vertical blank interrupt, and then instruction by instruction
    // through the interrupt routine, which starts a blit, and beyond its
    // end.
    while machine.paula().ipl() == 0 {
        machine.step_instruction();
    }
    // Here the interrupt is requested and not taken yet.
    assert!(machine.paula().ipl() > machine.cpu().interrupt_mask());
    let exceptions = machine.cpu().exception_count();
    let mut in_handler = 0;
    let mut blits = 0;
    let mut loaded = reloaded(&machine);
    for _ in 0..120 {
        assert_eq!(machine.step_instruction(), loaded.step_instruction());
        loaded = reloaded(&machine);
        in_handler += u32::from(machine.cpu().interrupt_mask() == 3);
        blits += u32::from(machine.agnus().dmaconr() & 0x4000 != 0);
    }
    assert_eq!(loaded.cpu().exception_count(), exceptions + 1);
    assert!(in_handler >= 10, "{in_handler}");
    assert!(blits >= 20, "instructions during the blit: {blits}");
    run_alike(&mut machine, &mut loaded, 2);
}

#[test]
fn a_chain_of_states_ends_where_the_machine_that_was_never_saved_ends() {
    // One machine runs straight through. The other is replaced by the
    // machine from its own state again and again.
    let rom = busy_rom();
    let mut straight = a500(rom.clone());
    let mut chained = a500(rom);
    let mut rng = Rng::new(77);
    let mut inputs_straight = Rng::new(5);
    let mut inputs_chained = Rng::new(5);
    for _ in 0..30 {
        let clocks = u64::from(rng.next() % 90_000) + 1;
        random_input(&mut straight, &mut inputs_straight);
        random_input(&mut chained, &mut inputs_chained);
        straight.run_clocks(clocks);
        chained.run_clocks(clocks);
        chained = reloaded(&chained);
    }
    assert!(chained == straight);
    run_alike(&mut straight, &mut chained, 4);
    assert!(slow_long(&straight, SLOW + 0x14) >= 10, "the program ran");
}

/// A machine with a keyboard routine in its ROM: every byte that arrives
/// in the serial port of CIA-A is stored and answered with the handshake
/// (HRM Appendix G), which takes 120 turns of a loop. Returns the machine
/// and the address of that loop.
fn keyboard_machine() -> (Machine, u32) {
    let cra = CIAA + 0xE00;
    let icr = CIAA + 0xD00;
    let sdr = CIAA + 0xC00;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(SLOW + 0x400), 5));
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.write_b(0x7F, icr);
    asm.write_b(0x88, icr);
    asm.custom(reg::INTENA, 0xC008);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.halt();
    let handler = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(icr), Ea::D(7)));
    asm.put(move_(Sz::B, Ea::AbsL(sdr), Ea::Inc(5)));
    asm.put(ori(Sz::B, 0x40, Ea::AbsL(cra)));
    asm.put(move_(Sz::W, Ea::Imm(120), Ea::D(6)));
    let top = asm.here();
    asm.put(subq(Sz::W, 1, Ea::D(6)));
    asm.branch(cc::NE, top);
    asm.put(andi(Sz::B, 0xBF, Ea::AbsL(cra)));
    asm.custom(reg::INTREQ, 0x0008);
    asm.put(rte());
    let machine = a500(rom_image(CODE, &[(24 + 2, handler)], &[&asm]));
    (machine, top)
}

/// The bytes the keyboard routine has stored.
fn received(machine: &Machine) -> Vec<u8> {
    let count = (machine.cpu().a(5) - (SLOW + 0x400)) as usize;
    machine.slow_memory()[0x400..0x400 + count].to_vec()
}

#[test]
fn a_key_code_on_the_wire_and_a_handshake_in_flight_survive() {
    let (mut machine, handshake_loop) = keyboard_machine();
    // The keyboard's power-up stream: its two codes arrive.
    for _ in 0..300 {
        machine.run_frame();
        if received(&machine).len() >= 2 {
            break;
        }
    }
    let start = received(&machine).len();
    assert!(start >= 2, "the keyboard has started");
    machine.run_frame();
    machine.key_down(0x45);
    machine.key_up(0x45);
    machine.key_down(0x20);
    // In small steps through the two codes that follow: a bit takes about
    // 420 clock periods, the handshake about 1,200.
    let mut clock_low = 0;
    let mut data_low = 0;
    let mut handshakes = 0;
    let mut loaded = reloaded(&machine);
    for _ in 0..260 {
        machine.run_clocks(97);
        loaded.run_clocks(97);
        loaded = reloaded(&machine);
        clock_low += u32::from(!machine.keyboard().kclk());
        data_low += u32::from(!machine.keyboard().kdat());
        handshakes += u32::from(machine.cpu().pc() == handshake_loop);
    }
    assert!(clock_low >= 5, "moments with the clock low: {clock_low}");
    assert!(data_low >= 5, "moments with a 1 on the line: {data_low}");
    assert!(handshakes >= 5, "moments in the handshake: {handshakes}");
    // The third code is still to come, and comes to both.
    run_alike(&mut machine, &mut loaded, 3);
    let codes: Vec<u8> = received(&loaded)[start..]
        .iter()
        .map(|&raw| (!raw).rotate_right(1))
        .collect();
    assert_eq!(codes, [0x45, 0xC5, 0x20]);
}

#[test]
fn a_keyboard_that_is_not_answered_survives_too() {
    // No program listens: the keyboard waits for a handshake that does
    // not come, gives up and tries to get back in step, again and again.
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    let mut rng = Rng::new(3);
    for _ in 0..12 {
        machine.run_clocks(u64::from(rng.next() % 400_000) + 1);
        machine.key_down((rng.next() % 0x60) as u8);
        reloaded(&machine);
        machine.run_clocks(u64::from(rng.next() % 3_000) + 1);
        reloaded(&machine);
        machine.key_up((rng.next() % 0x60) as u8);
    }
    // Typed faster than it is sent: the buffer fills and overflows.
    for code in 0..40 {
        machine.key_down(code);
        machine.key_up(code);
    }
    let mut loaded = reloaded(&machine);
    run_alike(&mut machine, &mut loaded, 5);
}

#[test]
fn a_stopped_processor_stays_stopped_and_wakes_at_the_same_time() {
    let count = SLOW + 0x20;
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC020);
    let top = asm.here();
    asm.put(stop(0x2000));
    asm.branch(cc::T, top);
    let handler = asm.here();
    asm.custom(reg::INTREQ, 0x0020);
    asm.put(addq(Sz::L, 1, Ea::AbsL(count)));
    asm.put(rte());
    let mut machine = a500(rom_image(CODE, &[(24 + 3, handler)], &[&asm]));
    for _ in 0..3 {
        machine.run_frame();
    }
    machine.run_clocks(50_001);
    assert_eq!(machine.cpu().state(), State::Stopped);
    let mut loaded = reloaded(&machine);
    assert_eq!(loaded.cpu().state(), State::Stopped);
    let before = slow_long(&machine, count);
    run_alike(&mut machine, &mut loaded, 4);
    // The fourth interrupt has been taken when the fourth field ends, and
    // its routine has not counted yet.
    let counted = slow_long(&loaded, count) - before;
    assert!((3..=4).contains(&counted), "{counted}");
}

#[test]
fn a_halted_processor_stays_halted() {
    // The supervisor stack pointer is odd, and the first instruction is
    // illegal: the exception cannot write its stack frame, the address
    // error that follows cannot either, and the processor halts (UM 6.3.9:
    // a double bus fault).
    let mut asm = Asm::new();
    asm.put(illegal());
    asm.halt();
    let mut rom = rom_image(CODE, &[], &[&asm]);
    rom[0..4].copy_from_slice(&(SLOW + 0x1001).to_be_bytes());
    let mut machine = a500(rom);
    machine.run_clocks(10_000);
    assert_eq!(machine.cpu().state(), State::Halted);
    let instructions = machine.instructions();
    let mut loaded = reloaded(&machine);
    assert_eq!(loaded.cpu().state(), State::Halted);
    run_alike(&mut machine, &mut loaded, 3);
    assert_eq!(loaded.cpu().state(), State::Halted);
    assert!(loaded.instructions() > instructions, "time passes");
}

#[test]
fn a_machine_that_the_keyboard_holds_in_reset_stays_held() {
    let (mut machine, _) = keyboard_machine();
    for _ in 0..3 {
        machine.run_frame();
    }
    // Ctrl, left Amiga, right Amiga.
    for key in [0x63, 0x66, 0x67] {
        machine.key_down(key);
    }
    // Between the keys going down and the processor noticing.
    let mut loaded = reloaded(&machine);
    run_alike(&mut machine, &mut loaded, 2);
    assert!(machine.in_reset());
    let mut loaded = reloaded(&machine);
    assert!(loaded.in_reset());
    run_alike(&mut machine, &mut loaded, 3);
    for key in [0x63, 0x66, 0x67] {
        machine.key_up(key);
        loaded.key_up(key);
    }
    // The line is held for half a second more, and in the middle of that:
    machine.run_clocks(1_000_000);
    loaded.run_clocks(1_000_000);
    assert!(loaded == machine);
    let mut loaded = reloaded(&machine);
    assert!(loaded.in_reset());
    run_alike(&mut machine, &mut loaded, 30);
    assert!(!loaded.in_reset(), "the program has started again");
}

#[test]
fn the_other_configurations_save_and_load() {
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 4;
    let mut ntsc = MachineConfig::a500();
    ntsc.video = VideoStandard::Ntsc;
    ntsc.audio_rate = 44_100;
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.slow_memory = 0x4_0000;
    small.drives = 2;
    small.audio_rate = 8_000;
    for config in [plus, ntsc, small] {
        let mut machine = Machine::new(config, busy_rom()).expect("a valid machine");
        // A disk that was made from no image is in the state as a whole.
        let mut disk = Disk::unformatted();
        disk.set_write_protected(true);
        machine.insert_disk(config.drives - 1, disk).unwrap();
        for _ in 0..3 {
            machine.run_frame();
        }
        machine.run_clocks(77_777);
        let mut loaded = reloaded(&machine);
        assert_eq!(*loaded.config(), config);
        let info = state::inspect(&machine.save_state()).unwrap();
        assert_eq!(info.config, config);
        for (drive, disk) in info.disks.iter().enumerate() {
            let expected = if drive == config.drives - 1 {
                StateDisk::Whole
            } else {
                StateDisk::Empty
            };
            assert_eq!(*disk, expected, "drive {drive}");
        }
        assert!(loaded.disk(config.drives - 1).unwrap().is_write_protected());
        run_alike(&mut machine, &mut loaded, 3);
    }
}

#[test]
fn a_machine_at_power_on_and_one_after_a_reset_save_and_load() {
    let mut machine = a500(busy_rom());
    let mut loaded = reloaded(&machine);
    run_alike(&mut machine, &mut loaded, 2);
    machine.run_clocks(33_333);
    machine.reset();
    let mut loaded = reloaded(&machine);
    run_alike(&mut machine, &mut loaded, 2);
    machine.power_on();
    let mut loaded = reloaded(&machine);
    run_alike(&mut machine, &mut loaded, 2);
}

// ----- Loading into a machine that exists -----

#[test]
fn a_machine_goes_back_to_a_state_of_its_own() {
    let mut machine = a500(busy_rom());
    for _ in 0..3 {
        machine.run_frame();
    }
    machine.run_clocks(40_000);
    let state = machine.save_state();
    let mut twin = machine.clone();
    // On, with input, to somewhere else.
    machine.move_mouse(0, 5, -7);
    machine.key_down(0x45);
    for _ in 0..3 {
        machine.run_frame();
    }
    assert!(machine != twin);
    machine.load_state(&state, &[]).expect("its own state");
    assert!(machine == twin);
    run_alike(&mut machine, &mut twin, 3);
}

#[test]
fn a_state_that_does_not_load_leaves_the_machine_as_it_was() {
    let mut machine = a500(busy_rom());
    for _ in 0..2 {
        machine.run_frame();
    }
    let state = machine.save_state();
    machine.run_clocks(90_000);
    let before = machine.clone();
    // Damaged in the last section, which is read after all the others.
    let mut damaged = state.clone();
    let at = damaged.len() - 12;
    damaged[at] ^= 0x55;
    assert!(matches!(
        machine.load_state(&damaged, &[]),
        Err(StateError::Damaged(_))
    ));
    assert!(machine == before);
    // The same with the checksum put right: now the contents are refused.
    let mut wrong = state.clone();
    let phase = section(&wrong, b"AUDO").contents.start;
    wrong[phase..phase + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    fix_checksum(&mut wrong);
    assert!(matches!(
        machine.load_state(&wrong, &[]),
        Err(StateError::Damaged(_))
    ));
    assert!(machine == before);
    machine.load_state(&state, &[]).expect("the state itself");
    assert!(machine != before);
}

#[test]
fn a_state_loads_into_a_machine_with_another_audio_rate() {
    let mut saved = a500(busy_rom());
    for _ in 0..3 {
        saved.run_frame();
    }
    saved.run_clocks(20_000);
    assert!(!saved.audio_samples().is_empty());
    let state = saved.save_state();
    let mut config = MachineConfig::a500();
    config.audio_rate = 22_050;
    let mut machine = Machine::new(config, busy_rom()).unwrap();
    machine
        .load_state(&state, &[])
        .expect("only the rate differs");
    assert_eq!(machine.audio_rate(), 22_050);
    // The samples of the other rate are gone; everything else is there.
    assert!(machine.audio_samples().is_empty());
    assert!(machine.frame_buffer() == saved.frame_buffer());
    saved.clear_audio();
    for _ in 0..3 {
        saved.run_frame();
        machine.run_frame();
        assert_eq!(machine.clock(), saved.clock());
        assert!(machine.cpu() == saved.cpu());
        assert!(machine.chip_memory() == saved.chip_memory());
        assert!(machine.frame_buffer() == saved.frame_buffer());
    }
    // Three fields are 0.06 seconds of sound, at either rate.
    let seconds = |machine: &Machine| {
        machine.audio_samples().len() as f64 / 2.0 / f64::from(machine.audio_rate())
    };
    assert!((seconds(&machine) - seconds(&saved)).abs() < 0.001);
    assert!(machine.audio_samples().iter().any(|&sample| sample != 0));
    // `from_state` takes the rate of the state.
    let loaded = Machine::from_state(&state, busy_rom(), &[]).unwrap();
    assert_eq!(loaded.audio_rate(), 48_000);
}

// ----- What is not in a state -----

#[test]
fn the_records_for_tests_are_not_in_a_state_and_are_off_after_a_load() {
    let mut machine = a500(busy_rom());
    machine.run_frame();
    machine.record_chip_bus(true);
    machine.record_accesses(true);
    machine.watch_io(true);
    machine.run_frame();
    assert!(!machine.chip_bus_log().is_empty());
    assert!(machine.access_log().is_some());
    let state = machine.save_state();
    let mut loaded = Machine::from_state(&state, busy_rom(), &[]).unwrap();
    assert!(loaded.chip_bus_log().is_empty());
    assert!(loaded.access_log().is_none());
    // So the two differ by their records, and by nothing else.
    assert!(loaded != machine);
    machine.record_chip_bus(false);
    machine.record_accesses(false);
    assert!(loaded == machine);
    assert!(machine.save_state() == state, "recording changes no state");
    // A machine that records and takes a state has stopped recording.
    machine.record_chip_bus(true);
    machine.run_clocks(1_000);
    machine.load_state(&state, &[]).unwrap();
    assert!(machine.chip_bus_log().is_empty());
    machine.run_frame();
    assert!(machine.chip_bus_log().is_empty());
    loaded.run_frame();
    assert!(loaded == machine);
}

#[test]
fn a_state_names_its_rom_and_does_not_contain_it() {
    let rom = busy_rom();
    let machine = a500(rom.clone());
    let state = machine.save_state();
    let info = state::inspect(&state).unwrap();
    assert_eq!(info.version, FORMAT_VERSION);
    assert_eq!(info.config, MachineConfig::a500());
    assert_eq!(info.rom, ImageId::of(&rom));
    assert_eq!(info.rom.len, 0x8_0000);
    assert_eq!(info.rom.crc32, ramona_disk::crc32(&rom));
    assert_eq!(info.disks, [StateDisk::Empty; 4]);
    // A machine that has just been turned on: all memory is zero, both
    // pictures are black.
    assert!(state.len() < 4_096, "{} bytes", state.len());
    // Saving is a function of the machine.
    assert!(machine.save_state() == state);
}

// ----- The layout, as the module text of `state` gives it -----

/// One section of a state.
struct Section {
    name: [u8; 4],
    /// Where the version of the section is.
    version_at: usize,
    version: u16,
    /// Where the contents are.
    contents: std::ops::Range<usize>,
}

/// The sections of a state, found as the description of the format says.
fn sections(state: &[u8]) -> Vec<Section> {
    assert_eq!(state[..8], MAGIC);
    assert_eq!(state[8..12], FORMAT_VERSION.to_le_bytes());
    assert_eq!(state[12..16], (state.len() as u32).to_le_bytes());
    let end = state.len() - 4;
    assert_eq!(state[end..], crc32(&state[..end]).to_le_bytes());
    let mut found = Vec::new();
    let mut at = 16;
    while at < end {
        let length = u32::from_le_bytes(state[at + 6..at + 10].try_into().unwrap()) as usize;
        found.push(Section {
            name: state[at..at + 4].try_into().unwrap(),
            version_at: at + 4,
            version: u16::from_le_bytes([state[at + 4], state[at + 5]]),
            contents: at + 10..at + 10 + length,
        });
        at += 10 + length;
    }
    assert_eq!(at, end, "the sections fill the state");
    found
}

/// The section `name` of a state.
fn section(state: &[u8], name: &[u8; 4]) -> Section {
    sections(state)
        .into_iter()
        .find(|section| section.name == *name)
        .expect("the section")
}

/// Puts the length and the checksum of a state right after a change.
fn fix_checksum(state: &mut [u8]) {
    let length = state.len() as u32;
    state[12..16].copy_from_slice(&length.to_le_bytes());
    let end = state.len() - 4;
    let checksum = crc32(&state[..end]);
    state[end..].copy_from_slice(&checksum.to_le_bytes());
}

#[test]
fn a_state_is_laid_out_as_described() {
    let mut machine = a500(busy_rom());
    machine.run_frame();
    let state = machine.save_state();
    let names: Vec<String> = sections(&state)
        .iter()
        .map(|section| {
            // The table in the documentation of `state`, "Versions".
            let version = match &section.name {
                b"CPU " | b"BORD" | b"AGNS" | b"DENI" => 2,
                _ => 1,
            };
            assert_eq!(section.version, version);
            String::from_utf8(section.name.to_vec()).unwrap()
        })
        .collect();
    assert_eq!(
        names,
        [
            "CONF", "MDIA", "MACH", "CPU ", "BORD", "CHIP", "SLOW", "AGNS", "DENI", "PAUL", "AUDP",
            "BLIT", "CIAA", "CIAB", "DISK", "KEYB", "VIDE", "AUDO"
        ]
    );
    // The checksum is the one of gzip and ZIP.
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    // The order of the sections does not matter to a reader.
    let found = sections(&state);
    let mut turned = state[..16].to_vec();
    for section in found.iter().rev() {
        turned.extend(&state[section.version_at - 4..section.contents.end]);
    }
    turned.extend([0; 4]);
    fix_checksum(&mut turned);
    assert!(turned != state);
    let loaded = Machine::from_state(&turned, busy_rom(), &[]).unwrap();
    assert!(loaded == machine);
}

// ----- Bytes that are not a state this build can load -----

/// A small machine with something going on, and its state: a few
/// thousand bytes, so that every one of them can be tried.
fn small_state() -> (Vec<u8>, Vec<u8>) {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::BPLCON0, 0x1200);
    asm.custom(reg::DDFSTRT, 0x0038);
    asm.custom(reg::DDFSTOP, 0x00D0);
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom_l(reg::BPL1PTH, 0x1000);
    asm.custom(reg::COLOR01, 0x0FFF);
    asm.custom_l(reg::AUD0LCH, 0x0400);
    asm.custom(reg::AUD0LEN, 4);
    asm.custom(reg::AUD0PER, 400);
    asm.custom(reg::AUD0VOL, 64);
    asm.custom(reg::DMACON, 0x8301);
    let top = asm.here();
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::VHPOSR)),
        Ea::D(0),
    ));
    asm.put(addq(Sz::L, 1, Ea::AbsL(0x2000)));
    asm.branch(cc::T, top);
    let mut rom = rom_image(CODE, &[], &[&asm]);
    // A 256 KB image: the first half of the 512 KB one, which the machine
    // shows twice in the ROM area.
    rom.truncate(0x4_0000);
    let mut config = MachineConfig::a500();
    config.chip_memory = 0x4_0000;
    config.slow_memory = 0x4_0000;
    let mut machine = Machine::new(config, rom.clone()).expect("a valid machine");
    machine.key_down(0x45);
    machine.run_frame();
    machine.run_clocks(60_000);
    machine.clear_audio();
    machine.run_clocks(2_000);
    let state = machine.save_state();
    assert!(Machine::from_state(&state, rom.clone(), &[]).is_ok());
    (state, rom)
}

/// How many times the tests below repeat with other patterns: 1, or the
/// number in the environment variable `RAMONA_FUZZ_ROUNDS`.
fn rounds() -> u64 {
    std::env::var("RAMONA_FUZZ_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

/// Loads bytes that may be anything. If they load, the machine has to
/// run: `clocks` clock periods and then `frames` fields, with input,
/// without a panic and with its clocks in step.
fn load_and_run(bytes: &[u8], rom: &[u8], clocks: u64, frames: u32) -> Result<(), StateError> {
    let mut machine = Machine::from_state(bytes, rom.to_vec(), &[])?;
    machine.key_down(0x20);
    machine.move_mouse(0, 3, 3);
    let before = machine.clock();
    let passed = machine.run_clocks(clocks);
    machine.key_up(0x20);
    for _ in 0..frames {
        machine.run_frame();
    }
    assert!(passed >= clocks && machine.clock() >= before + clocks);
    assert_eq!(machine.colour_clocks(), machine.clock() / 2);
    if frames > 0 {
        assert!(
            machine
                .frame_buffer()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        // And it can be saved and loaded again, as the same machine: what
        // is checked on loading is what a running machine keeps.
        let again = machine.save_state();
        let loaded = Machine::from_state(&again, rom.to_vec(), &[]).expect("its own state");
        assert!(loaded == machine);
    }
    Ok(())
}

#[test]
fn a_state_cut_short_at_any_length_is_refused() {
    let (state, rom) = small_state();
    println!("the small state has {} bytes", state.len());
    assert!(state.len() < 8_192, "{} bytes", state.len());
    for length in 0..state.len() {
        match Machine::from_state(&state[..length], rom.clone(), &[]) {
            Err(StateError::NotAState) => assert_eq!(length, 0, "length {length}"),
            Err(StateError::Damaged(_)) => assert!(length > 0),
            other => panic!("length {length}: {:?}", other.map(|_| "a machine")),
        }
        // `inspect` reads the same bytes first.
        assert!(state::inspect(&state[..length]).is_err());
    }
    // And with the length and the checksum put right for what is left.
    for length in 20..state.len() {
        let mut cut = state[..length].to_vec();
        fix_checksum(&mut cut);
        match load_and_run(&cut, &rom, 20_000, 1) {
            Err(StateError::Damaged(_)) => {}
            other => panic!("length {length}: {other:?}"),
        }
    }
}

#[test]
fn a_state_with_one_byte_changed_is_refused() {
    let (state, rom) = small_state();
    for round in 0..rounds() {
        let mut rng = Rng::new(0xD1FF + round);
        for at in 0..state.len() {
            let mut changed = state.clone();
            // Every bit of the byte in the first round, anything after.
            let flip = if round == 0 {
                1 << (at % 8)
            } else {
                (rng.next() % 255 + 1) as u8
            };
            changed[at] ^= flip;
            match Machine::from_state(&changed, rom.clone(), &[]) {
                Err(StateError::NotAState) => assert!(at < 8, "byte {at}"),
                Err(StateError::UnsupportedVersion {
                    section: None,
                    found,
                }) => {
                    assert!((8..12).contains(&at), "byte {at}");
                    assert_ne!(found, FORMAT_VERSION);
                }
                // The length, or the checksum: it catches every change of
                // one byte.
                Err(StateError::Damaged(_)) => assert!(at >= 12, "byte {at}"),
                other => panic!("byte {at}: {:?}", other.map(|_| "a machine")),
            }
        }
    }
}

/// What the checksum cannot catch: a state that was changed on purpose,
/// or written by a program with a mistake. Every byte of the sections is
/// changed, one at a time; the state is then either refused, or it is a
/// machine that runs.
///
/// The work is cut into `PARTS` tests so that it runs on several
/// processors: this one does the bytes whose position leaves `part`.
fn changed_bytes_with_a_good_checksum(part: usize) {
    let (state, rom) = small_state();
    let mut loaded = 0;
    let mut refused = 0;
    for round in 0..rounds() {
        let mut rng = Rng::new(0xC4C + round);
        for at in (16..state.len() - 4).filter(|at| at % PARTS == part) {
            let mut changed = state.clone();
            let flip = match round {
                0 => 0xFF,
                1 => 0x80,
                2 => 0x01,
                _ => (rng.next() % 255 + 1) as u8,
            };
            changed[at] ^= flip;
            fix_checksum(&mut changed);
            // A part of a field for every byte, and two fields for every
            // thirty-second one, which are others in every round: with
            // `RAMONA_FUZZ_ROUNDS=32` every byte gets them.
            let frames = if (at as u64 / PARTS as u64 + round).is_multiple_of(32) {
                2
            } else {
                0
            };
            match load_and_run(&changed, &rom, 8_000, frames) {
                Ok(()) => loaded += 1,
                Err(StateError::Damaged(_) | StateError::UnsupportedVersion { .. }) => {
                    refused += 1;
                }
                // A change of the name of the ROM.
                Err(StateError::WrongRom { .. }) => refused += 1,
                Err(error) => panic!("byte {at}: {error:?}"),
            }
        }
    }
    println!("{loaded} changed states ran, {refused} were refused");
    assert!(loaded > 100 && refused > 100, "{loaded} ran, {refused} not");
}

/// Into how many tests the work above is cut.
const PARTS: usize = 4;

#[test]
fn a_changed_state_with_a_good_checksum_is_refused_or_runs_part_1() {
    changed_bytes_with_a_good_checksum(0);
}

#[test]
fn a_changed_state_with_a_good_checksum_is_refused_or_runs_part_2() {
    changed_bytes_with_a_good_checksum(1);
}

#[test]
fn a_changed_state_with_a_good_checksum_is_refused_or_runs_part_3() {
    changed_bytes_with_a_good_checksum(2);
}

#[test]
fn a_changed_state_with_a_good_checksum_is_refused_or_runs_part_4() {
    changed_bytes_with_a_good_checksum(3);
}

#[test]
fn sections_with_changed_contents_are_refused_or_run() {
    // More than one byte at a time: a whole section of random bytes, of
    // ones, of zeros; a few random bytes; and a number of two, four or
    // eight bytes at its highest value, which is where a counter would
    // overflow.
    let (state, rom) = small_state();
    let mut loaded = 0;
    for round in 0..rounds() {
        let mut rng = Rng::new(0x5EC7 + round);
        for section in sections(&state) {
            for attempt in 0..15 {
                let mut changed = state.clone();
                let contents = &mut changed[section.contents.clone()];
                match attempt {
                    0 => contents.fill_with(|| rng.next() as u8),
                    1 => contents.fill(0xFF),
                    2 => contents.fill(0),
                    3..=8 => {
                        for _ in 0..1 + rng.next() % 6 {
                            let at = rng.next() as usize % contents.len();
                            contents[at] = rng.next() as u8;
                        }
                    }
                    _ => {
                        let width = [2, 4, 8][rng.next() as usize % 3].min(contents.len());
                        let at = rng.next() as usize % (contents.len() - width + 1);
                        let value = [0xFF, 0x7F, 0x80][rng.next() as usize % 3];
                        contents[at..at + width].fill(0xFF);
                        // The most significant byte is the last.
                        contents[at + width - 1] = value;
                    }
                }
                fix_checksum(&mut changed);
                match load_and_run(&changed, &rom, 30_000, 1) {
                    Ok(()) => loaded += 1,
                    Err(StateError::Damaged(_) | StateError::WrongRom { .. }) => {}
                    Err(error) => panic!(
                        "{} attempt {attempt}: {error:?}",
                        section.name.escape_ascii()
                    ),
                }
            }
        }
    }
    println!("{loaded} states with a changed section ran");
    assert!(loaded > 20, "{loaded}");
}

/// The levels of the wires between the chips are in a state, but the chips
/// that drive them decide: a machine passes a level on only when it changes,
/// so a wrong one would stay. The processor would never leave the reset, or a
/// drive never see that it is selected.
#[test]
fn wrong_levels_of_wires_in_a_state_do_not_count() {
    // A program that selects drive 0 with its motor on and the upper head,
    // with the step line low and disk and audio DMA on.
    let mut asm = Asm::new();
    asm.boot();
    asm.write_b(0xFF, CIAB + 0x300);
    asm.write_b(0xFF, CIAB + 0x100);
    asm.write_b(0x73, CIAB + 0x100);
    asm.write_b(0x72, CIAB + 0x100);
    asm.custom(reg::DMACON, 0x8213);
    asm.halt();
    let mut working = a500_with(&asm);
    working.set_mouse_buttons(0, false, true, false);
    working.run_clocks(30_000);
    let drive = working.drive(0).unwrap();
    assert!(drive.is_selected() && drive.motor_on() && drive.side() == 1);
    // The keyboard sends its first bit at once; now it waits for an answer.
    let mut halted = Asm::new();
    halted.halt();
    let mut idle = a500_with(&halted);
    idle.run_clocks(30_000);
    let mut resetting = a500_with(&asm);
    for code in [0x63, 0x66, 0x67] {
        resetting.key_down(code);
    }
    resetting.run_frame();
    assert!(resetting.in_reset());
    // Section, place in it, what is changed there, and what it is.
    let places: [(&[u8; 4], usize, u8, &str); 32] = [
        (b"BORD", 44, 1, "SP as the keyboard sees it"),
        (b"BORD", 45, 0x08, "the lines to the drives"),
        (b"BORD", 48, 1, "the reset line"),
        (b"SLOW", 0, 1, "the overlay"),
        (b"AGNS", 8, 1, "the blitter is busy"),
        (b"AGNS", 9, 1, "the blitter gave zeros"),
        (b"PAUL", 4, 1, "INT2"),
        (b"PAUL", 5, 1, "INT6"),
        (b"PAUL", 78, 0x0F, "the audio DMA"),
        (b"PAUL", 119, 1, "RXD"),
        (b"CIAA", 4, 0x03, "the overlay and light pins"),
        (b"CIAA", 5, 0xFF, "the parallel port"),
        (b"CIAA", 40, 1, "CNT as the 8520 drives it"),
        (b"CIAA", 42, 1, "the data line of the keyboard"),
        (b"CIAB", 4, 0xFF, "port A of CIA-B"),
        (b"CIAB", 5, 0xFF, "port B of CIA-B"),
        (b"CIAB", 40, 1, "CNT as the 8520 drives it"),
        (b"CIAB", 41, 1, "CNT of CIA-B"),
        (b"CIAB", 42, 1, "SP of CIA-B"),
        (b"DISK", 0, 1, "drive 0 is selected"),
        (b"DISK", 1, 1, "its step line"),
        (b"DISK", 2, 1, "its side line"),
        (b"DISK", 27, 1, "a drive that is not there is selected"),
        (b"DISK", 31, 1, "and its motor is on"),
        (b"DISK", 108, 0xFF, "the lines at the controller"),
        (b"DISK", 109, 0x0F, "the drives that turn"),
        (b"DISK", 110, 0xFF, "the drive that gives the data"),
        (b"DISK", 111, 1, "the disk DMA"),
        (b"KEYB", 9, 1, "the clock line of the keyboard"),
        (b"KEYB", 8, 1, "its data line"),
        (b"KEYB", 10, 1, "the data line from the computer"),
        (b"KEYB", 0, 1, "the reset line at the keyboard"),
    ];
    for (name, machine) in [
        ("working", &working),
        ("idle", &idle),
        ("resetting", &resetting),
    ] {
        let state = machine.save_state();
        assert_eq!(section(&state, b"CIAA").contents.len(), 46);
        assert_eq!(section(&state, b"BORD").contents.len(), 63);
        for (tag, at, flip, what) in places {
            let contents = section(&state, tag).contents;
            // The last byte of the keyboard, behind its buffer.
            let at = if what == "the reset line at the keyboard" {
                contents.end - 1
            } else {
                contents.start + at
            };
            let mut changed = state.clone();
            changed[at] ^= flip;
            fix_checksum(&mut changed);
            match Machine::from_state(&changed, machine.rom().to_vec(), &[]) {
                Ok(loaded) => assert!(loaded == *machine, "{name}: {what}"),
                Err(error) => panic!("{name}: {what}: {error}"),
            }
        }
    }
}

#[test]
fn bytes_that_are_no_state_are_refused() {
    let (state, rom) = small_state();
    let load = |bytes: &[u8]| Machine::from_state(bytes, rom.clone(), &[]).map(|_| ());
    assert_eq!(load(&[]), Err(StateError::NotAState));
    assert_eq!(
        load(b"RAMONAS"),
        Err(StateError::Damaged("the state ends in its first bytes"))
    );
    assert_eq!(load(b"FORM\0\0\0\x20ILBM"), Err(StateError::NotAState));
    assert_eq!(load(&rom), Err(StateError::NotAState));
    assert_eq!(load(&[0; 64]), Err(StateError::NotAState));
    assert_eq!(state::inspect(&rom), Err(StateError::NotAState));
    for round in 0..rounds() {
        let mut rng = Rng::new(0xB17E5 + round);
        for _ in 0..200 {
            // Random bytes, of a random length up to twice the state's.
            let length = rng.next() as usize % (2 * state.len());
            let mut bytes: Vec<u8> = (0..length).map(|_| rng.next() as u8).collect();
            if !MAGIC.starts_with(&bytes[..length.min(8)]) {
                assert_eq!(load(&bytes), Err(StateError::NotAState));
            }
            // The same behind the right first bytes ...
            if length >= 20 {
                bytes[..8].copy_from_slice(&MAGIC);
                bytes[8..12].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
                assert!(matches!(load(&bytes), Err(StateError::Damaged(_))));
                // ... and with the right length and checksum.
                fix_checksum(&mut bytes);
                assert!(matches!(
                    load(&bytes),
                    Err(StateError::Damaged(_) | StateError::UnsupportedVersion { .. })
                ));
            }
        }
    }
    // The frame alone, with nothing in it.
    let mut empty = state[..16].to_vec();
    empty.extend([0; 4]);
    fix_checksum(&mut empty);
    assert_eq!(
        load(&empty),
        Err(StateError::Damaged("a section is missing"))
    );
}

#[test]
fn a_state_that_is_too_large_is_refused_unread() {
    let bytes = vec![0xAA; MAX_STATE_BYTES + 1];
    let expected = StateError::TooLarge {
        size: MAX_STATE_BYTES + 1,
        limit: MAX_STATE_BYTES,
    };
    assert_eq!(state::inspect(&bytes), Err(expected));
    assert_eq!(
        Machine::from_state(&bytes, busy_rom(), &[]).map(|_| ()),
        Err(expected)
    );
    // A state that claims more memory than its machine has, or more than
    // it holds itself, allocates nothing and is refused.
    let (state, rom) = small_state();
    let chip = section(&state, b"CHIP");
    let mut long = state.clone();
    // The length of the packed bytes, behind the two bytes of the latch.
    let at = chip.contents.start + 2;
    assert_eq!(long[at..at + 4], 0x4_0000u32.to_le_bytes());
    long[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    fix_checksum(&mut long);
    assert_eq!(
        Machine::from_state(&long, rom.clone(), &[]).map(|_| ()),
        Err(StateError::Damaged("packed bytes have the wrong length"))
    );
    // A run that is longer than the memory.
    let mut long = state.clone();
    let tokens = at + 4..chip.contents.end;
    long.splice(tokens, [0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x00]);
    long[chip.version_at + 2..chip.version_at + 6].copy_from_slice(&12u32.to_le_bytes());
    fix_checksum(&mut long);
    assert_eq!(
        Machine::from_state(&long, rom, &[]).map(|_| ()),
        Err(StateError::Damaged("packed bytes are too long"))
    );
}

#[test]
fn a_state_of_another_version_is_refused_by_name() {
    let (state, rom) = small_state();
    let load = |bytes: &[u8]| Machine::from_state(bytes, rom.clone(), &[]).map(|_| ());
    // The format as a whole: reported before the checksum is looked at,
    // because a later format may keep it elsewhere.
    for version in [0, 2, 3, 0x0100, u32::MAX] {
        let mut newer = state.clone();
        newer[8..12].copy_from_slice(&version.to_le_bytes());
        let expected = Err(StateError::UnsupportedVersion {
            section: None,
            found: version,
        });
        assert_eq!(load(&newer), expected);
        assert_eq!(state::inspect(&newer).map(|_| ()), expected);
        fix_checksum(&mut newer);
        assert_eq!(load(&newer), expected);
    }
    // Each section.
    for section in sections(&state) {
        let mut newer = state.clone();
        let next = section.version + 1;
        newer[section.version_at..section.version_at + 2].copy_from_slice(&next.to_le_bytes());
        assert!(matches!(load(&newer), Err(StateError::Damaged(_))));
        fix_checksum(&mut newer);
        assert_eq!(
            load(&newer),
            Err(StateError::UnsupportedVersion {
                section: Some(section.name),
                found: next.into(),
            }),
        );
        // No version 0 was ever written.
        newer[section.version_at..section.version_at + 2].copy_from_slice(&0u16.to_le_bytes());
        fix_checksum(&mut newer);
        assert_eq!(
            load(&newer),
            Err(StateError::Damaged("a section has version 0"))
        );
    }
    // A section this build has never heard of: there is state in the file
    // that would be dropped.
    let mut more = state[..state.len() - 4].to_vec();
    more.extend(b"RTC ");
    more.extend(1u16.to_le_bytes());
    more.extend(3u32.to_le_bytes());
    more.extend([1, 2, 3, 0, 0, 0, 0]);
    fix_checksum(&mut more);
    let expected = StateError::UnsupportedVersion {
        section: Some(*b"RTC "),
        found: 1,
    };
    assert_eq!(load(&more), Err(expected));
    assert!(expected.to_string().contains("RTC"), "{expected}");
    // A section twice, and a section that is not there.
    let cpu = section(&state, b"CPU ");
    let mut twice = state[..state.len() - 4].to_vec();
    twice.extend_from_slice(&state[cpu.version_at - 4..cpu.contents.end]);
    twice.extend([0; 4]);
    fix_checksum(&mut twice);
    assert_eq!(
        load(&twice),
        Err(StateError::Damaged("a section is there twice"))
    );
    let mut without = state.clone();
    without.drain(cpu.version_at - 4..cpu.contents.end);
    fix_checksum(&mut without);
    assert_eq!(
        load(&without),
        Err(StateError::Damaged("a section is missing"))
    );
    // A section with a byte too many.
    let mut longer = state.clone();
    longer.insert(cpu.contents.end, 0);
    let length = (cpu.contents.len() + 1) as u32;
    longer[cpu.version_at + 2..cpu.version_at + 6].copy_from_slice(&length.to_le_bytes());
    fix_checksum(&mut longer);
    assert_eq!(
        load(&longer),
        Err(StateError::Damaged("a section is longer than its contents"))
    );
}

#[test]
fn a_state_with_the_wrong_rom_is_refused_by_name() {
    let (state, rom) = small_state();
    let needed = ImageId::of(&rom);
    // Another ROM of the same size.
    let mut other = rom.clone();
    other[0x1234] ^= 1;
    let error = Machine::from_state(&state, other.clone(), &[]).map(|_| ());
    assert_eq!(
        error,
        Err(StateError::WrongRom {
            needed,
            given: ImageId::of(&other),
        })
    );
    let text = error.unwrap_err().to_string();
    assert!(text.contains("ROM") && text.contains("262144"), "{text}");
    // A ROM of another size, and no ROM.
    for other in [busy_rom(), Vec::new(), vec![0; 100]] {
        assert_eq!(
            Machine::from_state(&state, other.clone(), &[]).map(|_| ()),
            Err(StateError::WrongRom {
                needed,
                given: ImageId::of(&other),
            })
        );
    }
    // A machine with another ROM does not take the state either.
    let mut config = MachineConfig::a500();
    config.chip_memory = 0x4_0000;
    config.slow_memory = 0x4_0000;
    let mut machine = Machine::new(config, other).unwrap();
    let before = machine.clone();
    assert!(matches!(
        machine.load_state(&state, &[]),
        Err(StateError::WrongRom { .. })
    ));
    assert!(machine == before);
    // A state that names a ROM of a size that no machine takes, given
    // exactly that "ROM".
    let odd = vec![0x4E; 1000];
    let mut names = state.clone();
    let media = section(&names, b"MDIA").contents.start;
    names[media..media + 4].copy_from_slice(&crc32(&odd).to_le_bytes());
    names[media + 4..media + 8].copy_from_slice(&1000u32.to_le_bytes());
    fix_checksum(&mut names);
    assert!(matches!(
        Machine::from_state(&names, odd, &[]),
        Err(StateError::Damaged(_))
    ));
}

#[test]
fn a_state_of_another_configuration_is_refused_by_name() {
    let (state, rom) = small_state();
    let of_state = state::inspect(&state).unwrap().config;
    let mut more_memory = of_state;
    more_memory.chip_memory = 0x8_0000;
    let mut no_slow = of_state;
    no_slow.slow_memory = 0;
    let mut more_drives = of_state;
    more_drives.drives = 2;
    let mut ntsc = of_state;
    ntsc.video = VideoStandard::Ntsc;
    let mut plus = of_state;
    plus.model = ramona_core::machine::Model::A500Plus;
    for config in [more_memory, no_slow, more_drives, ntsc, plus] {
        let mut machine = Machine::new(config, rom.clone()).unwrap();
        machine.run_clocks(5_000);
        let before = machine.clone();
        let error = machine.load_state(&state, &[]);
        assert_eq!(
            error,
            Err(StateError::WrongConfiguration {
                state: of_state,
                machine: config,
            })
        );
        assert!(machine == before);
    }
    // The audio rate alone does not make another machine.
    let mut other_rate = of_state;
    other_rate.audio_rate = 96_000;
    let mut machine = Machine::new(other_rate, rom.clone()).unwrap();
    machine.load_state(&state, &[]).expect("the rate alone");
    // A state whose configuration no machine can have.
    let at = section(&state, b"CONF").contents.start;
    for (offset, bytes) in [
        (0, vec![3]),                            // no such model
        (1, vec![9]),                            // no such video standard
        (2, 0x4_0001u32.to_le_bytes().to_vec()), // Chip memory
        (2, 0x4000_0000u32.to_le_bytes().to_vec()),
        (2, 0x10_0000u32.to_le_bytes().to_vec()), // too much for an A500
        (6, 0x7FFF_0000u32.to_le_bytes().to_vec()), // slow memory
        (10, vec![0]),                            // drives
        (10, vec![5]),
        (11, 0u32.to_le_bytes().to_vec()), // audio rate
        (11, u32::MAX.to_le_bytes().to_vec()),
    ] {
        let mut impossible = state.clone();
        impossible[at + offset..at + offset + bytes.len()].copy_from_slice(&bytes);
        fix_checksum(&mut impossible);
        let expected = Err(StateError::Damaged("no machine has this configuration"));
        let expected = match offset {
            0 => Err(StateError::Damaged("there is no such model")),
            1 => Err(StateError::Damaged("there is no such video standard")),
            _ => expected,
        };
        assert_eq!(state::inspect(&impossible).map(|_| ()), expected);
        assert_eq!(
            Machine::from_state(&impossible, rom.clone(), &[]).map(|_| ()),
            expected
        );
    }
}

#[test]
fn the_errors_say_what_is_wrong() {
    let id = ImageId {
        crc32: 0x1A2B_3C4D,
        len: 901_120,
    };
    assert_eq!(id.to_string(), "901120 bytes, CRC-32 1A2B3C4D");
    let text = |error: StateError| error.to_string();
    assert!(text(StateError::NotAState).contains("not a saved state"));
    assert!(
        text(StateError::UnsupportedVersion {
            section: None,
            found: 7
        })
        .contains("version 7")
    );
    assert!(text(StateError::Damaged("the checksum does not match")).contains("checksum"));
    assert!(
        text(StateError::MissingDisk {
            drive: 1,
            needed: id
        })
        .contains("DF1")
    );
    let wrong = text(StateError::WrongDisk {
        drive: 2,
        needed: id,
        given: ImageId::of(&[]),
    });
    assert!(
        wrong.contains("DF2") && wrong.contains("1A2B3C4D"),
        "{wrong}"
    );
    let error: Box<dyn std::error::Error> = Box::new(StateError::NotAState);
    assert!(!error.to_string().is_empty());
}
