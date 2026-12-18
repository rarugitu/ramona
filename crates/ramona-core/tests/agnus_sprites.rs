//! The sprite DMA channels.
//!
//! Sources: Hardware Reference Manual chapter 4, "Forming a Sprite" (the
//! data structure, "End-of-data Words"), "Displaying a Sprite", "Reusing
//! Sprite DMA Channels" and "Sprite Hardware Details".
//!
//! One thing in these tests is not from the manual: the line on which a
//! channel reads its first control words (line 25 in PAL, line 20 in NTSC;
//! see `sprite_first_line`). It is marked PROVISIONAL below.

#[path = "agnus_common/mod.rs"]
mod common;

use common::Machine;
use ramona_core::agnus::dma::{DMAF_BPLEN, DMAF_DMAEN, DMAF_SETCLR, DMAF_SPREN};
use ramona_core::agnus::{ChipSet, Slot, VideoStandard, reg, sprite_first_line};

const SPR0POS: u16 = 0x140;
const SPR0CTL: u16 = 0x142;
const SPR0DATA: u16 = 0x144;
const SPR0DATB: u16 = 0x146;

/// Address of the sprite under test.
const SPRITE: u32 = 0x2_0000;
/// Address of a sprite that is never shown: two zero words.
const NULL_SPRITE: u32 = 0x3_0000;

/// A sprite with three vertical usages, the second and third being reuses of
/// the channel lower on the screen (chapter 4, Figure 4-10). The third lies
/// below line 255, so it needs the high bits of VSTART and VSTOP in SPRxCTL
/// (bits 2 and 1).
const STRUCTURE: [u16; 22] = [
    0x4050, 0x4300, // VSTART = $40, HSTART = $50; VSTOP = $43
    0x1111, 0xAAA1, // line $40
    0x2222, 0xAAA2, // line $41
    0x3333, 0xAAA3, // line $42
    0x5060, 0x5200, // VSTART = $50, VSTOP = $52
    0x4444, 0xBBB1, // line $50
    0x5555, 0xBBB2, // line $51
    0x2070, 0x2206, // VSTART = $120, VSTOP = $122
    0x6666, 0xCCC1, // line $120
    0x7777, 0xCCC2, // line $121
    0x0000, 0x0000, // end of sprite
];

/// A PAL machine with the structure in memory, all eight pointers set (the
/// other seven to the null sprite: "all eight sprite pointers must be
/// initialized to either a real sprite or a safe null sprite") and sprite
/// DMA on.
fn machine() -> Machine {
    let mut machine = Machine::pal();
    machine.memory.poke(SPRITE, &STRUCTURE);
    set_pointers(&mut machine);
    machine.dma_on(DMAF_SPREN);
    machine
}

fn set_pointers(machine: &mut Machine) {
    machine.write_pointer(reg::SPR0PTH, SPRITE);
    for sprite in 1..8 {
        machine.write_pointer(reg::SPR0PTH + 4 * sprite, NULL_SPRITE);
    }
}

/// The writes to the registers of sprite 0 in the log: (line, position,
/// register, value).
fn sprite0_writes(machine: &Machine) -> Vec<(u16, u16, u16, u16)> {
    machine
        .writes()
        .into_iter()
        .filter(|w| (SPR0POS..=SPR0DATB).contains(&w.2))
        .collect()
}

#[test]
fn sprite_with_two_reuses() {
    let mut machine = machine();
    machine.run_frame();
    // PROVISIONAL: the line of the first control words.
    let first = sprite_first_line(VideoStandard::Pal);
    assert_eq!(first, 25);
    let expected = [
        // The first two words go to SPRxPOS and SPRxCTL.
        (first, 0x15, SPR0POS, 0x4050),
        (first, 0x17, SPR0CTL, 0x4300),
        // From VSTART on, two words per line: "The first word is stored in
        // SPRxDATA and the second word in SPRxDATB."
        (0x40, 0x15, SPR0DATA, 0x1111),
        (0x40, 0x17, SPR0DATB, 0xAAA1),
        (0x41, 0x15, SPR0DATA, 0x2222),
        (0x41, 0x17, SPR0DATB, 0xAAA2),
        (0x42, 0x15, SPR0DATA, 0x3333),
        (0x42, 0x17, SPR0DATB, 0xAAA3),
        // "When the vertical position of the beam counter is equal to the
        // VSTOP value in the sprite control words, the next two words
        // fetched from the sprite data structure are written into the sprite
        // control registers instead of being sent to the color registers."
        (0x43, 0x15, SPR0POS, 0x5060),
        (0x43, 0x17, SPR0CTL, 0x5200),
        (0x50, 0x15, SPR0DATA, 0x4444),
        (0x50, 0x17, SPR0DATB, 0xBBB1),
        (0x51, 0x15, SPR0DATA, 0x5555),
        (0x51, 0x17, SPR0DATB, 0xBBB2),
        (0x52, 0x15, SPR0POS, 0x2070),
        (0x52, 0x17, SPR0CTL, 0x2206),
        (0x120, 0x15, SPR0DATA, 0x6666),
        (0x120, 0x17, SPR0DATB, 0xCCC1),
        (0x121, 0x15, SPR0DATA, 0x7777),
        (0x121, 0x17, SPR0DATB, 0xCCC2),
        // The end-of-data words: "this sprite will not be reused in this
        // display field".
        (0x122, 0x15, SPR0POS, 0x0000),
        (0x122, 0x17, SPR0CTL, 0x0000),
    ];
    assert_eq!(sprite0_writes(&machine), expected);
    // "These pointers are dynamic; they are incremented by the sprite DMA
    // channel to point first to the control words, then to the data words,
    // and finally to the end-of-data words."
    assert_eq!(machine.agnus.sprite(0).pointer, SPRITE + 2 * 22);
    // The other channels read their two control words and rest.
    for sprite in 1..8 {
        assert_eq!(machine.agnus.sprite(sprite).pointer, NULL_SPRITE + 4);
        let base = SPR0POS + 8 * sprite as u16;
        let slot = 0x15 + 4 * sprite as u16;
        assert_eq!(machine.writes_to(base), [(first, slot, 0)]);
        assert_eq!(machine.writes_to(base + 2), [(first, slot + 2, 0)]);
        assert_eq!(machine.writes_to(base + 4), []);
        assert_eq!(machine.writes_to(base + 6), []);
    }
    assert_eq!(machine.memory.reads, 22 + 7 * 2);
    // A channel has its slots only on the lines on which it fetches.
    let lines: Vec<u16> = machine
        .log
        .iter()
        .filter(|r| r.slot == Slot::Sprite(0))
        .map(|r| r.v)
        .collect();
    let fetch_lines = [
        first, 0x40, 0x41, 0x42, 0x43, 0x50, 0x51, 0x52, 0x120, 0x121, 0x122,
    ];
    let expected: Vec<u16> = fetch_lines.iter().flat_map(|&v| [v, v]).collect();
    assert_eq!(lines, expected);
    for record in machine.log.iter().filter(|r| r.h == 0x15 || r.h == 0x17) {
        let fetching = fetch_lines.contains(&record.v);
        assert_eq!(record.slot == Slot::Sprite(0), fetching);
        assert_eq!(record.slot.is_free(), !fetching);
    }
}

#[test]
fn pointers_must_be_rewritten_every_field() {
    // Chapter 4, "Resetting the Address Pointers": "If you want the sprite
    // to be displayed in subsequent display fields, you must rewrite the
    // contents of the sprite pointers during each vertical blanking
    // interval. This is necessary because during the display field, the
    // pointers are incremented".
    let mut machine = machine();
    machine.run_frame();
    let first_field = sprite0_writes(&machine);

    // Rewritten: the same again.
    machine.log.clear();
    set_pointers(&mut machine);
    machine.run_frame();
    assert_eq!(sprite0_writes(&machine), first_field);

    // Not rewritten: the channel goes on behind the structure, where the
    // test memory holds zeros.
    machine.log.clear();
    machine.run_frame();
    let first = sprite_first_line(VideoStandard::Pal);
    assert_eq!(
        sprite0_writes(&machine),
        [(first, 0x15, SPR0POS, 0), (first, 0x17, SPR0CTL, 0)]
    );
    assert_eq!(machine.agnus.sprite(0).pointer, SPRITE + 2 * 22 + 4);
}

#[test]
fn no_sprite_dma_before_the_first_line() {
    // The pointers are written "during the vertical blanking interval"; the
    // channel must not use them before. PROVISIONAL: the line.
    let mut machine = machine();
    let first = sprite_first_line(VideoStandard::Pal);
    machine.run_to(first, 0);
    assert_eq!(machine.memory.reads, 0);
    assert!(
        machine
            .log
            .iter()
            .all(|r| !matches!(r.slot, Slot::Sprite(_)))
    );
    // Pointers written late in the vertical blanking are still in time.
    let mut late = Machine::pal();
    late.memory.poke(SPRITE, &STRUCTURE);
    late.dma_on(DMAF_SPREN);
    late.run_to(first - 1, 0xE0);
    set_pointers(&mut late);
    late.run_frame();
    assert_eq!(sprite0_writes(&late).len(), 22);
}

#[test]
fn ntsc_first_line() {
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    machine.memory.poke(SPRITE, &STRUCTURE[..14]);
    set_pointers(&mut machine);
    machine.dma_on(DMAF_SPREN);
    machine.run_frame();
    let writes = sprite0_writes(&machine);
    assert_eq!(writes[0], (20, 0x15, SPR0POS, 0x4050));
    assert_eq!(writes[1], (20, 0x17, SPR0CTL, 0x4300));
    assert_eq!(writes.len(), 2 + 6 + 2 + 4 + 2);
}

#[test]
fn height_zero_fetches_the_next_control_words() {
    // "Sprite Hardware Details": "If the count of VSTOP - VSTART equals
    // zero, no sprite output occurs. The next data word pair will be
    // fetched, but it will not be stored into the sprite data registers. It
    // will instead become the next pair of data words for SPRxPOS and
    // SPRxCTL."
    let mut machine = Machine::pal();
    machine.memory.poke(
        SPRITE,
        &[
            0x4050, 0x4000, // VSTART = VSTOP = $40
            0x6050, 0x6100, // VSTART = $60, VSTOP = $61
            0x1234, 0x5678, // line $60
            0x0000, 0x0000,
        ],
    );
    set_pointers(&mut machine);
    machine.dma_on(DMAF_SPREN);
    machine.run_frame();
    let expected = [
        (25, 0x15, SPR0POS, 0x4050),
        (25, 0x17, SPR0CTL, 0x4000),
        (0x40, 0x15, SPR0POS, 0x6050),
        (0x40, 0x17, SPR0CTL, 0x6100),
        (0x60, 0x15, SPR0DATA, 0x1234),
        (0x60, 0x17, SPR0DATB, 0x5678),
        (0x61, 0x15, SPR0POS, 0x0000),
        (0x61, 0x17, SPR0CTL, 0x0000),
    ];
    assert_eq!(sprite0_writes(&machine), expected);
}

#[test]
fn start_line_already_passed_is_not_displayed() {
    // "End-of-data Words": "If the VSTART value contained in these words is
    // lower than the current beam position, this sprite will not be reused
    // in this display field."
    let mut machine = Machine::pal();
    machine.memory.poke(
        SPRITE,
        &[
            0x4050, 0x4100, // VSTART = $40, VSTOP = $41
            0x1234, 0x5678, // line $40
            0x3050, 0x3800, // VSTART = $30, VSTOP = $38: above the first use
            0x9999, 0x9999,
        ],
    );
    set_pointers(&mut machine);
    machine.dma_on(DMAF_SPREN);
    machine.run_frame();
    let expected = [
        (25, 0x15, SPR0POS, 0x4050),
        (25, 0x17, SPR0CTL, 0x4100),
        (0x40, 0x15, SPR0DATA, 0x1234),
        (0x40, 0x17, SPR0DATB, 0x5678),
        (0x41, 0x15, SPR0POS, 0x3050),
        (0x41, 0x17, SPR0CTL, 0x3800),
    ];
    assert_eq!(sprite0_writes(&machine), expected);
    assert_eq!(machine.agnus.sprite(0).pointer, SPRITE + 12);
}

#[test]
fn reuse_needs_one_line_between_the_usages() {
    // "Reusing Sprite DMA Channels": "the bottom line of one usage of a
    // sprite must be separated from the top line of the next usage by at
    // least one horizontal scan line ... The sprite channel needs the time
    // during the blank line to fetch the control word describing the next
    // usage of the sprite."
    let run = |second_vstart: u16| {
        let mut machine = Machine::pal();
        machine.memory.poke(
            SPRITE,
            &[
                0x4050,
                0x4100, // VSTART = $40, VSTOP = $41: one line
                0x1111,
                0x2222,
                second_vstart << 8,
                (second_vstart + 1) << 8, // one line
                0x3333,
                0x4444,
                0x0000,
                0x0000,
            ],
        );
        set_pointers(&mut machine);
        machine.dma_on(DMAF_SPREN);
        machine.run_frame();
        machine.writes_to(SPR0DATA)
    };
    // The control words are read on line $41, so the next usage can begin on
    // line $42 at the earliest.
    assert_eq!(run(0x42), [(0x40, 0x15, 0x1111), (0x42, 0x15, 0x3333)]);
    assert_eq!(run(0x41), [(0x40, 0x15, 0x1111)]);
}

#[test]
fn no_fetch_with_sprite_dma_off() {
    let mut machine = Machine::pal();
    machine.memory.poke(SPRITE, &STRUCTURE);
    set_pointers(&mut machine);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert_eq!(machine.agnus.sprite(0).pointer, SPRITE);
    // SPREN without the master enable.
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_SPREN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert!(
        machine
            .log
            .iter()
            .all(|r| !matches!(r.slot, Slot::Sprite(_)))
    );
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 22 + 14);
}

#[test]
fn dma_switched_off_in_a_sprite_stops_the_fetch() {
    // Chapter 4, "Displaying a Sprite": "If sprite DMA is turned off while a
    // sprite is being displayed (that is, after VSTART but before VSTOP),
    // the system will continue to display the line of sprite data that was
    // most recently fetched." Agnus fetches no more; the pointer stays.
    let mut machine = machine();
    machine.run_to(0x41, 0);
    machine.write(reg::DMACON, DMAF_SPREN);
    machine.run_to(0x60, 0);
    assert_eq!(machine.writes_to(SPR0DATA), [(0x40, 0x15, 0x1111)]);
    assert_eq!(machine.agnus.sprite(0).pointer, SPRITE + 8);
}

#[test]
fn processor_writes_reach_the_vertical_comparison() {
    // SPRxPOS and SPRxCTL are registers of Agnus as well as Denise (Appendix
    // B: "A D"): "they may be loaded by either processor at any time". A
    // channel resting after its end-of-data words is started again by
    // writing a new VSTART and VSTOP and a pointer.
    let mut machine = machine();
    machine.run_to(0x130, 0);
    machine
        .memory
        .poke(0x2_8000, &[0xD1D1, 0xD2D2, 0xD3D3, 0xD4D4, 0x0000, 0x0000]);
    machine.write_pointer(reg::SPR0PTH, 0x2_8000);
    machine.write(SPR0POS, 0x3480); // VSTART = $134
    machine.write(SPR0CTL, 0x3606); // VSTOP = $136, with both high bits
    machine.log.clear();
    machine.run_to(0, 0);
    let expected = [
        (0x134, 0x15, SPR0DATA, 0xD1D1),
        (0x134, 0x17, SPR0DATB, 0xD2D2),
        (0x135, 0x15, SPR0DATA, 0xD3D3),
        (0x135, 0x17, SPR0DATB, 0xD4D4),
        (0x136, 0x15, SPR0POS, 0x0000),
        (0x136, 0x17, SPR0CTL, 0x0000),
    ];
    assert_eq!(sprite0_writes(&machine), expected);

    // "Writing into the SPRxCTL register disabled the sprite": a write in
    // the middle of a sprite ends the fetching of its data.
    let mut machine = self::machine();
    machine.run_to(0x41, 0x80);
    machine.write(SPR0CTL, 0x4300);
    machine.run_to(0x43, 0);
    assert_eq!(
        machine.writes_to(SPR0DATA),
        [(0x40, 0x15, 0x1111), (0x41, 0x15, 0x2222)]
    );
}

#[test]
fn wide_display_takes_the_slots_of_the_last_sprites() {
    // Chapter 3: a data fetch start of $30 "will disable sprite 7". Chapter
    // 4: "some sprites can become unusable when additional DMA cycles are
    // allocated to displaying the screen".
    let mut machine = Machine::pal();
    let image = [
        0x4050u16, 0x4200, 0x1111, 0x2222, 0x3333, 0x4444, 0x0000, 0x0000,
    ];
    for sprite in 0..8u32 {
        machine.memory.poke(SPRITE + 0x100 * sprite, &image);
        machine.write_pointer(reg::SPR0PTH + 4 * sprite as u16, SPRITE + 0x100 * sprite);
    }
    machine.write(reg::BPLCON0, 0x1200);
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0x2CC1);
    machine.write(reg::DDFSTRT, 0x0030);
    machine.write(reg::DDFSTOP, 0x00D0);
    machine.dma_on(DMAF_SPREN | DMAF_BPLEN);
    machine.run_frame();
    for sprite in 0..7u16 {
        let data = machine.writes_to(SPR0DATA + 8 * sprite);
        assert_eq!(data.len(), 2, "sprite {sprite}");
        assert_eq!(
            machine.agnus.sprite(usize::from(sprite)).pointer,
            SPRITE + 0x100 * u32::from(sprite) + 16
        );
    }
    // Sprite 7 read its control words above the display window, and then
    // lost its slots to the bitplanes.
    assert_eq!(machine.writes_to(SPR0POS + 8 * 7).len(), 1);
    assert_eq!(machine.writes_to(SPR0DATA + 8 * 7), []);
    assert_eq!(machine.agnus.sprite(7).pointer, SPRITE + 0x700 + 4);
    assert!(
        machine
            .log
            .iter()
            .filter(|r| r.v >= 0x2C && r.v < 0x12C)
            .all(|r| r.slot != Slot::Sprite(7))
    );
}
