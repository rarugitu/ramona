//! The board of the Amiga 1200: the MC68EC020 with its clock, the 32-bit
//! paths to Chip memory and the ROM, the 16-bit ones to the registers, and
//! saved states.

mod common;
mod machine_common;

use ramona_core::cpu::Model as Processor;
use ramona_core::machine::{Machine, MachineConfig, MachineError, Model};
use ramona_core::state;

use common::asm::{lea, move_};
use common::{Ea, Sz};
use machine_common::{Asm, CUSTOM, reg, rom_of, run_to};

/// An A1200 that has run `program` up to its final loop.
fn a1200(program: impl FnOnce(&mut Asm)) -> Machine {
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(0x7_F000), 7));
    program(&mut asm);
    let end = asm.here();
    asm.halt();
    let mut machine = Machine::new(MachineConfig::a1200(), rom_of(&asm)).expect("a valid machine");
    run_to(&mut machine, end, 100_000);
    machine
}

/// MOVEC CACR,D0 (PRM: opcode $4E7A; D0, control register 2).
const CACR_TO_D0: [u16; 2] = [0x4E7A, 0x0002];

#[test]
fn the_processor_is_an_mc68ec020_at_four_clocks_per_colour_clock() {
    let mut machine = a1200(|asm| {
        asm.put(CACR_TO_D0.to_vec());
    });
    assert_eq!(machine.cpu().model(), Processor::Mc68ec020);
    assert_eq!(machine.cpu().d(0), 0, "no exception, and the cache is off");
    // Half of the oscillator of 28.37516 MHz.
    assert_eq!(machine.clock_hz(), 14_187_580);
    // A field lasts as long as on the other models.
    machine.run_frame();
    let (clock, ccks) = (machine.clock(), machine.colour_clocks());
    machine.run_frame();
    let field = machine.colour_clocks() - ccks;
    assert!((312 * 227 - 20..312 * 227 + 20).contains(&field), "{field}");
    assert!((machine.clock() - clock).abs_diff(4 * field) < 8);
    assert_eq!(machine.clock() / 4, machine.colour_clocks());
}

#[test]
fn chip_memory_has_two_megabytes_and_takes_every_size_at_every_address() {
    let mut machine = a1200(|asm| {
        asm.put(move_(Sz::L, Ea::Imm(0x0102_0304), Ea::AbsL(0x1F_FFF0)));
        asm.put(move_(Sz::L, Ea::Imm(0x1112_1314), Ea::AbsL(0x1F_FFE1)));
        asm.put(move_(Sz::W, Ea::Imm(0x2122), Ea::AbsL(0x1F_FFDB)));
        asm.put(move_(Sz::B, Ea::Imm(0x31), Ea::AbsL(0x1F_FFD2)));
        asm.put(move_(Sz::L, Ea::AbsL(0x1F_FFE1), Ea::D(1)));
        asm.put(move_(Sz::L, Ea::AbsL(0x1F_FFDA), Ea::D(2)));
        asm.put(move_(Sz::B, Ea::AbsL(0x1F_FFF3), Ea::D(3)));
    });
    assert_eq!(machine.chip_memory().len(), 0x20_0000);
    let memory = &machine.chip_memory_mut()[0x1F_FFD0..0x1F_FFF4];
    assert_eq!(memory[..4], [0, 0, 0x31, 0]);
    assert_eq!(memory[8..16], [0, 0, 0, 0x21, 0x22, 0, 0, 0]);
    assert_eq!(memory[16..24], [0, 0x11, 0x12, 0x13, 0x14, 0, 0, 0]);
    assert_eq!(memory[32..], [1, 2, 3, 4]);
    assert_eq!(machine.cpu().d(1), 0x1112_1314);
    assert_eq!(machine.cpu().d(2), 0x0021_2200);
    assert_eq!(machine.cpu().d(3) & 0xFF, 4);
}

#[test]
fn a_long_word_goes_to_chip_memory_in_one_cycle_and_to_registers_in_two() {
    let mut asm = Asm::new();
    asm.boot();
    let start = asm.here();
    asm.put(move_(Sz::L, Ea::Imm(0x0007_1234), Ea::AbsL(0x1000)));
    asm.put(move_(Sz::L, Ea::Imm(0x0007_1234), Ea::AbsL(0x1006)));
    asm.put(move_(Sz::L, Ea::Imm(0x0007_1234), Ea::AbsL(CUSTOM + 0x080)));
    let end = asm.here();
    asm.halt();
    let mut machine = Machine::new(MachineConfig::a1200(), rom_of(&asm)).unwrap();
    run_to(&mut machine, start, 1000);
    machine.record_chip_bus(true);
    run_to(&mut machine, end, 1000);
    let writes: Vec<u32> = machine
        .chip_bus_log()
        .iter()
        .filter(|event| event.write)
        .map(|event| event.address)
        .collect();
    assert_eq!(
        writes,
        [0x1000, 0x1006, 0x1008, CUSTOM + 0x080, CUSTOM + 0x082]
    );
    // Two cycles of the processor are never in neighbouring colour clocks.
    let log = machine.chip_bus_log();
    assert!(log.windows(2).all(|pair| pair[1].cck - pair[0].cck >= 2));
}

#[test]
fn the_processor_keeps_running_while_the_copper_loads_colours() {
    const LIST: usize = 0x3000;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(move_(Sz::L, Ea::Imm(LIST as u32), Ea::AbsL(CUSTOM + 0x080)));
    asm.put(move_(Sz::W, Ea::Imm(0x8280), Ea::AbsL(CUSTOM + 0x096)));
    let end = asm.here();
    // MOVE.W D0,$2000.L and BRA.S back to it.
    asm.put(vec![0x33C0, 0x0000, 0x2000, 0x60F8]);
    let mut machine = Machine::new(MachineConfig::a1200(), rom_of(&asm)).unwrap();
    // 560 times MOVE to COLOR00, about as many as it takes to load all 256
    // colours in 24 bits with their banks, and the end of the list.
    let list = &mut machine.chip_memory_mut()[LIST..];
    for entry in list.as_chunks_mut::<4>().0.iter_mut().take(560) {
        entry.copy_from_slice(&[0x01, 0x80, 0x00, 0x0F]);
    }
    list[560 * 4..561 * 4].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFE]);
    run_to(&mut machine, end, 1000);
    machine.run_frame();
    // From before the list starts, at the top of the field, to its end.
    machine.record_chip_bus(true);
    machine.run_frame();
    machine.run_frame();
    let log = machine.chip_bus_log();
    let writes = log.iter().filter(|event| event.address == 0x2000);
    let longest = writes.map(|event| event.waited).max();
    assert!(longest < Some(16), "waited {longest:?} colour clocks");
}

#[test]
fn a_program_that_asks_the_chips_finds_aga() {
    let machine = a1200(|asm| {
        asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x004), Ea::D(1)));
        asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x07C), Ea::D(2)));
    });
    assert_eq!(machine.cpu().d(1) & 0x7F00, 0x2200);
    assert_eq!(machine.cpu().d(2) & 0x00FF, 0x00F8);
}

#[test]
fn the_rom_is_32_bits_wide_up_to_its_last_byte_and_cannot_be_written() {
    let machine = a1200(|asm| {
        asm.put(move_(Sz::L, Ea::AbsL(0xFF_FFFC), Ea::D(1)));
        asm.put(move_(Sz::B, Ea::Imm(0x55), Ea::AbsL(0xFF_FFFF)));
        asm.put(move_(Sz::W, Ea::Imm(0x5555), Ea::AbsL(0xFF_FFFD)));
        asm.put(move_(Sz::L, Ea::Imm(0x5555_5555), Ea::AbsL(0xFF_FFFC)));
        asm.put(move_(Sz::L, Ea::AbsL(0xFF_FFFC), Ea::D(2)));
        asm.put(move_(Sz::B, Ea::AbsL(0xFF_FFFF), Ea::D(3)));
    });
    let rom = machine.rom();
    let last = u32::from_be_bytes(rom[rom.len() - 4..].try_into().unwrap());
    assert_eq!(machine.cpu().d(1), last);
    assert_eq!(machine.cpu().d(2), last);
    assert_eq!(machine.cpu().d(3) & 0xFF, last & 0xFF);
}

#[test]
fn registers_and_the_8520s_are_reached_with_words_and_bytes() {
    let machine = a1200(|asm| {
        // INTENA and back through INTENAR.
        asm.custom(reg::INTENA, 0xC008);
        asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x01C), Ea::D(1)));
        asm.put(move_(Sz::B, Ea::AbsL(CUSTOM + 0x01C), Ea::D(2)));
        asm.put(move_(Sz::B, Ea::AbsL(CUSTOM + 0x01D), Ea::D(3)));
        // The low byte of timer A's latch, loaded while it is stopped.
        asm.put(move_(Sz::B, Ea::Imm(0x5A), Ea::AbsL(0xBF_E401)));
        asm.put(move_(Sz::B, Ea::Imm(0xA5), Ea::AbsL(0xBF_E501)));
        asm.put(move_(Sz::B, Ea::AbsL(0xBF_E401), Ea::D(4)));
        asm.put(move_(Sz::B, Ea::Imm(0x3C), Ea::AbsL(0xBF_D400)));
        asm.put(move_(Sz::B, Ea::Imm(0xC3), Ea::AbsL(0xBF_D500)));
        asm.put(move_(Sz::B, Ea::AbsL(0xBF_D500), Ea::D(5)));
    });
    assert_eq!(machine.cpu().d(1) & 0xFFFF, 0x4008);
    assert_eq!(machine.cpu().d(2) & 0xFF, 0x40);
    assert_eq!(machine.cpu().d(3) & 0xFF, 0x08);
    assert_eq!(machine.cpu().d(4) & 0xFF, 0x5A);
    assert_eq!(machine.cpu().d(5) & 0xFF, 0xC3);
}

#[test]
fn the_8520s_are_at_their_own_addresses_and_nowhere_else() {
    let machine = a1200(|asm| {
        asm.put(move_(Sz::B, Ea::Imm(0x3C), Ea::AbsL(0xBF_D400)));
        asm.put(move_(Sz::B, Ea::Imm(0x5A), Ea::AbsL(0xBF_D500)));
        // The same registers where an A500 has them as well.
        asm.put(move_(Sz::B, Ea::Imm(0x77), Ea::AbsL(0xA0_1500)));
        asm.put(move_(Sz::B, Ea::Imm(0x77), Ea::AbsL(0xBE_D500)));
        asm.put(move_(Sz::B, Ea::AbsL(0xBF_D500), Ea::D(1)));
        asm.put(move_(Sz::B, Ea::AbsL(0xA0_1500), Ea::D(2)));
    });
    assert_eq!(machine.cpu().d(1) & 0xFF, 0x5A);
    assert_eq!(machine.cpu().d(2) & 0xFF, 0);
}

#[test]
fn a_state_brings_the_machine_back_and_belongs_to_its_model() {
    let mut asm = Asm::new();
    asm.boot();
    let again = asm.here();
    asm.put(move_(Sz::L, Ea::AbsL(0x1000), Ea::D(1)));
    asm.put(move_(Sz::L, Ea::D(1), Ea::AbsL(0x1002)));
    asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x006), Ea::AbsL(0x1000)));
    asm.put(vec![0x6000, (again.wrapping_sub(asm.here() + 2)) as u16]);
    let rom = rom_of(&asm);
    let mut machine = Machine::new(MachineConfig::a1200(), rom.clone()).unwrap();
    machine.run_clocks(123_457);
    let saved = machine.save_state();
    assert_eq!(
        state::inspect(&saved).unwrap().config,
        MachineConfig::a1200()
    );
    let mut back = Machine::from_state(&saved, rom.clone(), &[]).expect("its own state");
    assert_eq!(back, machine);
    machine.run_clocks(500_000);
    back.run_clocks(500_000);
    assert_eq!(back, machine);
    let mut other = Machine::new(MachineConfig::a500_plus(), rom).unwrap();
    assert!(other.load_state(&saved, &[]).is_err());
}

#[test]
fn the_configurations_an_a1200_can_have() {
    let rom = || vec![0; 0x8_0000];
    let config = MachineConfig::a1200();
    assert_eq!(config.model, Model::A1200);
    let slow = MachineConfig {
        slow_memory: 0x8_0000,
        ..config
    };
    assert_eq!(
        Machine::new(slow, rom()).unwrap_err(),
        MachineError::SlowMemorySize(0x8_0000)
    );
    let plus = MachineConfig {
        chip_memory: 0x20_0000,
        ..MachineConfig::a500_plus()
    };
    assert_eq!(
        Machine::new(plus, rom()).unwrap_err(),
        MachineError::ChipMemorySize(0x20_0000)
    );
}

/// Bytes in a row of the test picture: 320 pixels.
const ROW: usize = 40;
/// Where its eight planes are, one behind the other.
const PICTURE: usize = 0x4_0000;
const ROWS: usize = 64;
const PLANE: usize = 0x2000;

/// A picture of eight planes whose pixels have pseudo-random numbers.
fn picture() -> Vec<u8> {
    let mut seed = 0x1234_5678u32;
    (0..8 * PLANE)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
        .collect()
}

/// The number of the colour at a pixel of the picture.
fn pixel_of(picture: &[u8], x: usize, y: usize) -> usize {
    pixel_in(picture, 8, ROW, x, y)
}

/// The same for a picture of `planes` planes with `row` bytes in a row.
fn pixel_in(picture: &[u8], planes: usize, row: usize, x: usize, y: usize) -> usize {
    (0..planes)
        .map(|plane| {
            let byte = picture[plane * PLANE + y * row + x / 8];
            usize::from(byte >> (7 - x % 8) & 1) << plane
        })
        .sum()
}

fn colour_of(n: usize) -> [u8; 3] {
    [n as u8, (n * 3 + 1) as u8, 255 - n as u8]
}

/// An A1200 that shows the picture with fetches as `fmode` says.
fn showing(fmode: u16) -> (Machine, Vec<u8>) {
    let bytes = [40u16, 44, 44, 48][usize::from(fmode & 3)];
    let modulo = (ROW as u16).wrapping_sub(bytes);
    showing_as(fmode, 0x0210, (0x0038, 0x00D0), modulo)
}

/// The same with a choice of BPLCON0, the data-fetch registers and the
/// modulos.
fn showing_as(fmode: u16, bplcon0: u16, fetch: (u16, u16), modulo: u16) -> (Machine, Vec<u8>) {
    scrolled(fmode, bplcon0, fetch, modulo, 0)
}

/// The same with a choice of BPLCON1.
fn scrolled(
    fmode: u16,
    bplcon0: u16,
    fetch: (u16, u16),
    modulo: u16,
    bplcon1: u16,
) -> (Machine, Vec<u8>) {
    let picture = picture();
    let mut asm = Asm::new();
    asm.boot();
    for n in 0..256usize {
        let [red, green, blue] = colour_of(n).map(u16::from);
        let bank = (n as u16 / 32) << 13 | 0x0C00;
        let address = 0x180 + 2 * (n as u16 % 32);
        asm.custom(0x106, bank);
        asm.custom(address, (red >> 4) << 8 | (green >> 4) << 4 | blue >> 4);
        asm.custom(0x106, bank | 0x0200);
        asm.custom(address, (red & 15) << 8 | (green & 15) << 4 | blue & 15);
    }
    for (offset, value) in [
        (0x106, 0x0C00),
        (0x10C, 0x0011),
        (0x1FC, fmode),
        (reg::DIWSTRT, 0x2C81),
        (reg::DIWSTOP, 0x6CC1),
        (reg::DDFSTRT, fetch.0),
        (reg::DDFSTOP, fetch.1),
        (reg::BPLCON0, bplcon0),
        (reg::BPLCON1, bplcon1),
        (reg::BPLCON2, 0x0000),
        (reg::BPL1MOD, modulo),
        (reg::BPL2MOD, modulo),
        (reg::COP1LCH, 0x0000),
        (reg::COP1LCL, 0x2000),
        (reg::DMACON, 0x8380),
    ] {
        asm.custom(offset, value);
    }
    let end = asm.here();
    asm.halt();
    let mut machine = Machine::new(MachineConfig::a1200(), rom_of(&asm)).unwrap();
    // The Copper puts the pointers back in every field.
    let mut list = Vec::new();
    for plane in 0..8 {
        let address = (PICTURE + plane * PLANE) as u32;
        let register = 0x0E0 + 4 * plane as u16;
        list.extend([
            register,
            (address >> 16) as u16,
            register + 2,
            address as u16,
        ]);
    }
    list.extend([0xFFFF, 0xFFFE]);
    let memory = machine.chip_memory_mut();
    for (n, word) in list.iter().enumerate() {
        memory[0x2000 + 2 * n..][..2].copy_from_slice(&word.to_be_bytes());
    }
    memory[PICTURE..][..picture.len()].copy_from_slice(&picture);
    run_to(&mut machine, end, 100_000);
    machine.run_frame();
    machine.run_frame();
    (machine, picture)
}

#[test]
fn a_picture_of_256_colours_is_the_same_with_every_width_of_fetch() {
    for fmode in 0..4 {
        let (machine, picture) = showing(fmode);
        let frame = machine.frame_buffer();
        for y in 0..ROWS {
            for x in 0..320 {
                // The normal window begins at row 15 and column 48.
                let at = ((15 + y) * 736 + 48 + 2 * x) * 4;
                let expected = colour_of(pixel_of(&picture, x, y));
                assert_eq!(frame[at..at + 3], expected, "FMODE {fmode}, ({x}, {y})");
                assert_eq!(frame[at + 4..at + 7], expected);
            }
        }
    }
}

#[test]
fn a_high_resolution_picture_stays_in_its_place_with_every_width_of_fetch() {
    const HIRES: u16 = 0x8200;
    let normal = (0x003C, 0x00D4);
    let rounded = (0x0038, 0x00D0);
    for (fmode, planes, fetch, modulo) in [
        (0, 4, normal, 0),
        (1, 4, normal, 0),
        (2, 4, normal, 0),
        (3, 4, normal, -8i16),
        (1, 4, rounded, 0),
        (3, 4, rounded, -8),
        (1, 8, normal, 0),
        (3, 8, normal, -8),
    ] {
        let bplcon0 = HIRES | if planes == 8 { 0x0010 } else { 0x4000 };
        let (machine, picture) = showing_as(fmode, bplcon0, fetch, modulo as u16);
        let frame = machine.frame_buffer();
        for y in 0..ROWS {
            for x in 0..640 {
                let at = ((15 + y) * 736 + 48 + x) * 4;
                assert_eq!(
                    frame[at..at + 3],
                    colour_of(pixel_in(&picture, planes, 80, x, y)),
                    "FMODE {fmode}, {planes} planes, {fetch:X?}, ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn a_superhires_picture_is_the_same_with_fetches_of_two_and_four_words() {
    // Four planes need two words at least.
    let show = |fmode| showing_as(fmode, 0x4240, (0x003C, 0x00D4), 0).0;
    let (two, four) = (show(1), show(3));
    assert!(two.frame_buffer() == four.frame_buffer());
    let row = &two.frame_buffer()[(15 * 736 + 48) * 4..][..640 * 4];
    let first = &row[..4];
    assert!(row.chunks(4).any(|pixel| pixel != first), "a picture");
}

#[test]
fn a_wide_piece_that_comes_between_two_places_waits_for_the_next() {
    // FMODE, the data-fetch registers, BPLCON1, the bytes of a line, and the
    // low-resolution pixel of the normal window at which the line begins.
    for (fmode, fetch, scroll, bytes, left) in [
        // Four words: places 64 pixels apart.
        (3, (0x38, 0x78), 0x0000, 24, 0),
        (3, (0x48, 0x88), 0x0000, 24, 64),
        (3, (0x58, 0x98), 0x0000, 24, 64),
        // A delay of 8 pixels and one of 40, which the piece is in time for.
        (3, (0x48, 0x88), 0x0088, 24, 72),
        (3, (0x48, 0x88), 0x8888, 24, 40),
        // Two words: 32 pixels apart.
        (1, (0x38, 0x68), 0x0000, 16, 0),
        (1, (0x40, 0x70), 0x0000, 16, 32),
        // One word: any fetch unit.
        (0, (0x40, 0x68), 0x0000, 12, 16),
    ] {
        let (machine, picture) = scrolled(fmode, 0x0210, fetch, ROW as u16 - bytes, scroll);
        let frame = machine.frame_buffer();
        let what = format!("FMODE {fmode}, {fetch:x?}, BPLCON1 {scroll:04X}");
        for y in 0..ROWS {
            for x in 0..usize::from(8 * bytes) {
                let at = ((15 + y) * 736 + 48 + 2 * (left + x)) * 4;
                let expected = colour_of(pixel_of(&picture, x, y));
                assert_eq!(frame[at..at + 3], expected, "{what}: ({x}, {y})");
            }
        }
    }
}

#[test]
fn every_bit_of_a_sprite_position_comes_back_with_a_state() {
    let machine = a1200(|asm| {
        for sprite in 0..8 {
            asm.custom(0x140 + 8 * sprite, 0xFFFF);
            asm.custom(0x142 + 8 * sprite, 0xFFFF);
        }
    });
    let saved = machine.save_state();
    let back = Machine::from_state(&saved, machine.rom().to_vec(), &[]).expect("its own state");
    assert!(back == machine);
}

#[test]
fn the_watch_of_chip_memory_sees_both_halves_of_a_long_word() {
    use ramona_core::machine::access::ChipEvent;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(move_(Sz::L, Ea::Imm(1), Ea::AbsL(0x1_1000)));
    asm.put(move_(Sz::L, Ea::Imm(1), Ea::AbsL(0x1_1004)));
    let end = asm.here();
    asm.halt();
    let seen = |range| {
        let mut machine = Machine::new(MachineConfig::a1200(), rom_of(&asm)).unwrap();
        machine.watch_chip_memory(Some(range));
        run_to(&mut machine, end, 100_000);
        let events = machine.access_log().unwrap().chip_events();
        let writes: Vec<_> = events
            .iter()
            .filter_map(|event| match *event {
                ChipEvent::Write {
                    first, last, count, ..
                } => Some((first, last, count)),
                _ => None,
            })
            .collect();
        writes
    };
    assert_eq!(seen((0x1_1000, 0x1_10FF)), [(0x1_1000, 0x1_1006, 4)]);
    assert_eq!(seen((0x1_1002, 0x1_1003)), [(0x1_1002, 0x1_1002, 1)]);
}

#[test]
fn a_state_in_the_middle_of_a_picture_of_256_colours_goes_on_the_same() {
    for (fmode, fetch) in [(0, (0x38, 0xD0)), (3, (0x38, 0xD0)), (3, (0x48, 0x88))] {
        let (mut machine, _) = showing_as(fmode, 0x0210, fetch, 0);
        // Into the picture, in the middle of a line.
        machine.run_clocks(4 * (227 * 70 + 100));
        let saved = machine.save_state();
        let rom = machine.rom().to_vec();
        let mut back = Machine::from_state(&saved, rom, &[]).expect("its own state");
        assert!(back == machine);
        assert_eq!(back.save_state(), saved);
        machine.run_frame();
        back.run_frame();
        assert_eq!(back.frame_buffer(), machine.frame_buffer());
        assert!(back == machine);
    }
}

/// A measurement, not a check: see `machine_speed.rs`.
#[test]
#[ignore = "a measurement: run in release mode with --ignored --nocapture"]
fn speed_with_256_colours() {
    for fmode in [0, 3] {
        let (mut machine, _) = showing(fmode);
        let instructions = machine.instructions();
        let start = std::time::Instant::now();
        for _ in 0..500 {
            machine.run_frame();
            machine.clear_audio();
        }
        let seconds = start.elapsed().as_secs_f64();
        println!(
            "A1200, 256 colours, FMODE {fmode}: {:.0} fields per second, {:.1} million instructions per second",
            500.0 / seconds,
            (machine.instructions() - instructions) as f64 / seconds / 1e6,
        );
    }
}
