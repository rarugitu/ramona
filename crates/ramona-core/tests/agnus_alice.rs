//! Alice, the Agnus of the AGA chips: eight bitplanes, and fetches of one,
//! two and four words.

#[path = "agnus_common/mod.rs"]
mod common;

use ramona_core::agnus::dma::{DMAF_BPLEN, DMAF_SPREN};
use ramona_core::agnus::{ChipSet, FetchMode, Resolution, Slot, VideoStandard, reg};

use common::{Machine, Memory};

const HIRES: u16 = 0x8000;
const SHRES: u16 = 0x0040;
/// BPU3: eight planes.
const EIGHT: u16 = 0x0010;
/// The line the tests look at.
const LINE: u16 = 0x40;

fn alice() -> Machine {
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Aga);
    machine.memory = Memory::numbered();
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0x2CC1);
    machine.write(reg::DDFSTRT, 0x38);
    machine.write(reg::DDFSTOP, 0xD0);
    machine
}

fn planes_start(plane: u32) -> u32 {
    0x1000 * plane
}

/// Runs one line with bitplane DMA and returns its slots as plane numbers
/// (0: none), and how far each pointer went.
fn one_line(machine: &mut Machine) -> (Vec<u8>, [u32; 8]) {
    machine.run_to(LINE, 0);
    for plane in 0..8 {
        machine.write_pointer(reg::BPL1PTH + 4 * plane, planes_start(u32::from(plane) + 1));
    }
    machine.dma_on(DMAF_BPLEN);
    let slots = machine
        .run_line()
        .iter()
        .map(|record| match record.slot {
            Slot::Bitplane(plane) => plane,
            _ => 0,
        })
        .collect();
    let went = std::array::from_fn(|plane| {
        machine.agnus.bitplane_pointer(plane + 1) - planes_start(plane as u32 + 1)
    });
    (slots, went)
}

#[test]
fn eight_planes_fill_every_slot_of_a_low_resolution_unit() {
    let mut machine = alice();
    machine.write(reg::BPLCON0, EIGHT);
    let (slots, went) = one_line(&mut machine);
    assert_eq!(slots[0x38..0x40], [8, 4, 6, 2, 7, 3, 5, 1]);
    assert!(slots[0x38..0xD8].iter().all(|plane| *plane != 0));
    assert!(slots[0xD8..].iter().all(|plane| *plane == 0));
    assert_eq!(went, [40; 8]);
}

#[test]
fn wider_fetches_need_the_modulos_that_a_book_gives() {
    // Schimanski, page 570: the modulos are corrected by 0, -4 or -8. A
    // line of 320 pixels has 40 bytes.
    for (fmode, bytes) in [(0, 40), (1, 44), (2, 44), (3, 48)] {
        let mut machine = alice();
        machine.write(reg::BPLCON0, EIGHT);
        machine.write(reg::FMODE, fmode);
        let (_, went) = one_line(&mut machine);
        assert_eq!(went, [bytes; 8], "FMODE {fmode}");

        let mut machine = alice();
        machine.write(reg::BPLCON0, EIGHT);
        machine.write(reg::FMODE, fmode);
        let modulo = 40u16.wrapping_sub(bytes as u16);
        machine.write(reg::BPL1MOD, modulo);
        machine.write(reg::BPL2MOD, modulo);
        let (_, went) = one_line(&mut machine);
        assert_eq!(went, [40; 8], "FMODE {fmode} with modulos");
    }
}

#[test]
fn each_display_needs_the_width_that_how_to_code_lists() {
    // "Fetch mode required for displays": the planes a display can have
    // with one, two and four words in a slot.
    for (resolution, con0, planes) in [
        (Resolution::Lores, 0, [8, 8, 8]),
        (Resolution::Hires, HIRES, [4, 8, 8]),
        (Resolution::SuperHires, SHRES, [2, 4, 8]),
    ] {
        for (fmode, most) in [0, 1, 3].into_iter().zip(planes) {
            let mode = FetchMode::from_fmode(fmode);
            assert_eq!(mode.planes(resolution), most);
            let mut machine = alice();
            machine.write(reg::BPLCON0, EIGHT | con0);
            machine.write(reg::FMODE, fmode);
            let (slots, went) = one_line(&mut machine);
            assert_eq!(slots.iter().copied().max(), Some(most));
            for plane in 0..8u8 {
                let reads = slots.iter().filter(|slot| **slot == plane + 1).count();
                assert_eq!(
                    went[usize::from(plane)],
                    reads as u32 * 2 * u32::from(mode.words())
                );
                assert_eq!(reads > 0, plane < most, "{resolution:?}, FMODE {fmode}");
            }
            // As many pixels for each plane as the line shows, or a little
            // more.
            let shown = match resolution {
                Resolution::Lores => 40,
                Resolution::Hires => 80,
                Resolution::SuperHires => 160,
            };
            assert!((shown..=shown + 8).contains(&went[0]), "{went:?}");
        }
    }
}

#[test]
fn a_wide_fetch_leaves_the_other_slots_free() {
    let mut machine = alice();
    machine.write(reg::BPLCON0, EIGHT);
    machine.write(reg::FMODE, 3);
    let (slots, _) = one_line(&mut machine);
    assert!(slots[0x38..0x40].iter().all(|plane| *plane != 0));
    assert!(slots[0x40..0x58].iter().all(|plane| *plane == 0));
    assert!(slots[0x58..0x60].iter().all(|plane| *plane != 0));
}

#[test]
fn wide_sprites_have_control_words_in_wide_pieces() {
    for (fmode, words) in [(0x0, 1u32), (0x4, 2), (0x8, 2), (0xC, 4)] {
        let mut machine = alice();
        machine.write(reg::FMODE, fmode);
        let start = 0x2000;
        let mut data = vec![0u16; 8 * 4];
        // From line $40 to $42, then the end.
        data[0] = 0x4050;
        data[words as usize] = 0x4200;
        machine.memory.poke(start, &data);
        machine.run_to(10, 0);
        for sprite in 0..8 {
            machine.write_pointer(
                reg::SPR0PTH + 4 * sprite,
                if sprite == 0 { start } else { 0x3000 },
            );
        }
        machine.memory.poke(0x3000, &[0; 8]);
        machine.dma_on(DMAF_SPREN);
        machine.run_to(0x50, 0);
        // Two control words, two lines of data and two control words more.
        assert_eq!(machine.agnus.sprite(0).pointer, start + 4 * 2 * 2 * words);
        let lines: Vec<u16> = machine
            .writes_to(reg::SPR0DATA)
            .iter()
            .map(|(line, ..)| *line)
            .collect();
        assert_eq!(lines, [0x40, 0x41], "FMODE {fmode:#x}");
    }
}

#[test]
fn the_lines_of_a_sprite_have_a_tenth_bit() {
    let lines = |chip_set, control: u16| {
        let mut machine = Machine::new(VideoStandard::Pal, chip_set);
        machine.memory.poke(0x2000, &[0x4050, control]);
        machine.memory.poke(0x3000, &[0; 8]);
        machine.run_to(10, 0);
        for sprite in 0..8 {
            let start = if sprite == 0 { 0x2000 } else { 0x3000 };
            machine.write_pointer(reg::SPR0PTH + 4 * sprite, start);
        }
        machine.dma_on(DMAF_SPREN);
        machine.run_to(0x50, 0);
        let lines: Vec<u16> = machine
            .writes_to(reg::SPR0DATA)
            .iter()
            .map(|(line, ..)| *line)
            .collect();
        lines
    };
    assert_eq!(lines(ChipSet::Aga, 0x4200), [0x40, 0x41]);
    // E9: it begins at line $240, which no field has.
    assert_eq!(lines(ChipSet::Aga, 0x4240), []);
    // L9: it ends after line $241, so it is still on.
    assert_eq!(
        lines(ChipSet::Aga, 0x4220),
        (0x40..0x50).collect::<Vec<u16>>()
    );
    assert_eq!(lines(ChipSet::Ecs, 0x4260), [0x40, 0x41]);
}

#[test]
fn the_other_chips_have_none_of_it() {
    for chip_set in [ChipSet::Ocs, ChipSet::Ecs] {
        let mut machine = Machine::new(VideoStandard::Pal, chip_set);
        assert!(!machine.agnus.owns_register(reg::FMODE));
        assert!(!machine.agnus.owns_register(reg::BPL8PTL));
        machine.write(reg::BPLCON0, EIGHT);
        machine.write(reg::FMODE, 3);
        machine.write_pointer(reg::BPL1PTH + 4 * 7, 0x1234);
        assert_eq!(machine.agnus.bitplane_pointer(8), 0);
        assert_eq!(machine.agnus.line_settings().fetch, FetchMode::Agnus);
        assert_eq!(machine.agnus.line_settings().planes, 0);
    }
}
