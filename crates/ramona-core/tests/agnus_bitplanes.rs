//! The bitplane sequencer: pointers, modulos, the vertical display window.
//!
//! Sources: Hardware Reference Manual chapter 3, "Telling the System How to
//! Fetch and Display Data" (Figures 3-10 and 3-11 and the text between them),
//! "Modulo in Interlaced Mode", "Specifying the Modulo" (Figures 3-15, 3-16),
//! "Specifying the Modulo in Horizontal Scrolling"; Appendix A, BPLxDAT,
//! BPLxMOD, DDFSTRT.
//!
//! The test memory holds in every word its own word index, so the word at
//! address `a` reads as `a / 2`.

#[path = "agnus_common/mod.rs"]
mod common;

use common::{Machine, Memory};
use ramona_core::agnus::dma::{DMAF_BPLEN, DMAF_DMAEN, DMAF_SETCLR};
use ramona_core::agnus::{Slot, reg};

const BPL1DAT: u16 = 0x110;
const BPL2DAT: u16 = 0x112;
const BPL3DAT: u16 = 0x114;

/// A PAL machine with numbered memory, the normal display window (lines $2C
/// to $12B) and the normal low-resolution data fetch.
fn machine(bplcon0: u16) -> Machine {
    let mut machine = Machine::pal();
    machine.memory = Memory::numbered();
    machine.write(reg::BPLCON0, bplcon0);
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0x2CC1);
    machine.write(reg::DDFSTRT, 0x0038);
    machine.write(reg::DDFSTOP, 0x00D0);
    machine
}

/// The values written to one BPLxDAT register on one line.
fn line_words(machine: &Machine, register: u16, line: u16) -> Vec<u16> {
    machine
        .writes_to(register)
        .into_iter()
        .filter(|&(v, _, _)| v == line)
        .map(|(_, _, value)| value)
        .collect()
}

/// The word indices `count` words from byte address `start`.
fn words_from(start: u32, count: u32) -> Vec<u16> {
    (0..count).map(|index| (start / 2 + index) as u16).collect()
}

#[test]
fn first_and_second_line_with_modulo_zero() {
    // Figures 3-10 and 3-11: the first line is fetched from START to
    // START+38; "After the first line is fetched, the bitplane pointers
    // BPLxPTH and BPLxPTL contain the value START+40. The modulo (in this
    // case, 0) is added ... The data for the next line begins at memory
    // location START+40."
    const START: u32 = 0x1_0000;
    let mut machine = machine(0x1200);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.write(reg::BPL1MOD, 0);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x2C, 0);
    assert_eq!(machine.agnus.bitplane_pointer(1), START);
    machine.run_to(0x2D, 0);
    assert_eq!(line_words(&machine, BPL1DAT, 0x2C), words_from(START, 20));
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 40);
    machine.run_to(0x2E, 0);
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x2D),
        words_from(START + 40, 20)
    );
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 80);
}

#[test]
fn modulo_forty_skips_every_other_line() {
    // Figures 3-15 and 3-16, and "Modulo in Interlaced Mode": with a modulo
    // of 40 the second line begins at START+80.
    const START: u32 = 0x1_0000;
    let mut machine = machine(0x1200);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.write(reg::BPL1MOD, 40);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x30, 0);
    for line in 0..4u32 {
        let words = line_words(&machine, BPL1DAT, 0x2C + line as u16);
        assert_eq!(words, words_from(START + 80 * line, 20), "line {line}");
    }
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 4 * 80);
}

#[test]
fn several_planes_over_a_whole_field() {
    // Three planes: planes 1 and 3 use BPL1MOD, plane 2 uses BPL2MOD ("There
    // are two modulo registers: BPL1MOD for the odd-numbered bitplanes and
    // BPL2MOD for the even-numbered bitplanes"). The modulo is a signed
    // number; a negative one is tried here as well.
    const P1: u32 = 0x1_0000;
    const P2: u32 = 0x1_4000;
    const P3: u32 = 0x1_8000;
    let mut machine = machine(0x3200);
    machine.write_pointer(reg::BPL1PTH, P1);
    machine.write_pointer(reg::BPL1PTH + 4, P2);
    machine.write_pointer(reg::BPL1PTH + 8, P3);
    machine.write(reg::BPL1MOD, 4);
    machine.write(reg::BPL2MOD, 0xFFFE);
    machine.dma_on(DMAF_BPLEN);
    machine.run_frame();

    // Nothing is fetched outside the vertical display window: Appendix A,
    // DDFSTRT, "The vertical bitplane DMA timing is identical to the display
    // windows".
    for register in [BPL1DAT, BPL2DAT, BPL3DAT] {
        let writes = machine.writes_to(register);
        assert_eq!(writes.len(), 256 * 20);
        assert!(writes.iter().all(|&(v, _, _)| (0x2C..0x12C).contains(&v)));
        // Every word lies between the data fetch start and the end of the
        // last fetch unit.
        assert!(writes.iter().all(|&(_, h, _)| (0x38..0xD8).contains(&h)));
    }
    assert_eq!(machine.writes_to(0x116), [], "plane 4 is not in use");
    assert_eq!(machine.memory.reads, 3 * 256 * 20);
    for line in 0..256u32 {
        let v = 0x2C + line as u16;
        assert_eq!(
            line_words(&machine, BPL1DAT, v),
            words_from(P1 + line * 44, 20)
        );
        assert_eq!(
            line_words(&machine, BPL2DAT, v),
            words_from(P2 + line * 38, 20)
        );
        assert_eq!(
            line_words(&machine, BPL3DAT, v),
            words_from(P3 + line * 44, 20)
        );
    }
    assert_eq!(machine.agnus.bitplane_pointer(1), P1 + 256 * 44);
    assert_eq!(machine.agnus.bitplane_pointer(2), P2 + 256 * 38);
    assert_eq!(machine.agnus.bitplane_pointer(3), P3 + 256 * 44);
    assert_eq!(
        machine.agnus.bitplane_pointer(4),
        0,
        "an unused plane keeps its pointer"
    );

    // The pointers are not reset by the chip: "This pointer must be
    // reinitialized by the processor or copper to point to the beginning of
    // bitplane data every vertical blank time" (Appendix A, BPLxPT).
    machine.log.clear();
    machine.run_to(0x2D, 0);
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x2C),
        words_from(P1 + 256 * 44, 20)
    );
}

#[test]
fn plane_one_is_written_last_in_each_word() {
    // Appendix A, BPLxDAT: "The parallel-to-serial conversion is triggered
    // whenever bitplane #1 is written, indicating the completion of all
    // bitplanes for that word (16 pixels)."
    let mut machine = machine(0x6200);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x40, 0);
    let line = machine.run_line();
    let mut seen = Vec::new();
    let mut words = 0;
    for record in &line {
        if let Slot::Bitplane(plane) = record.slot {
            assert_eq!(record.write.unwrap().0, BPL1DAT + 2 * u16::from(plane - 1));
            seen.push(plane);
            if plane == 1 {
                seen.sort_unstable();
                assert_eq!(seen, [1, 2, 3, 4, 5, 6], "all planes before plane 1");
                seen.clear();
                words += 1;
            }
        }
    }
    assert!(seen.is_empty());
    assert_eq!(words, 20);
}

#[test]
fn high_resolution_fetches_forty_words() {
    // Chapter 3, "Data Fetch In High resolution Mode": "you need to fetch 80
    // bytes for each line, instead of 40."
    const P1: u32 = 0x1_0000;
    const P2: u32 = 0x1_8000;
    let mut machine = machine(0xA200);
    machine.write(reg::DDFSTRT, 0x003C);
    machine.write(reg::DDFSTOP, 0x00D4);
    machine.write_pointer(reg::BPL1PTH, P1);
    machine.write_pointer(reg::BPL1PTH + 4, P2);
    machine.write(reg::BPL1MOD, 80);
    machine.write(reg::BPL2MOD, 0);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x2E, 0);
    assert_eq!(line_words(&machine, BPL1DAT, 0x2C), words_from(P1, 40));
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x2D),
        words_from(P1 + 160, 40)
    );
    assert_eq!(line_words(&machine, BPL2DAT, 0x2C), words_from(P2, 40));
    assert_eq!(line_words(&machine, BPL2DAT, 0x2D), words_from(P2 + 80, 40));
}

#[test]
fn scrolling_fetches_one_word_more() {
    // Chapter 3, "Specifying the Modulo in Horizontal Scrolling": DDFSTRT =
    // $30, "the data for each line will be 42 bytes long"; with a picture 40
    // bytes wide the modulo is -2 ("two counts less").
    const START: u32 = 0x1_0000;
    let mut machine = machine(0x1200);
    machine.write(reg::DDFSTRT, 0x0030);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.write(reg::BPL1MOD, 0xFFFE);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x2E, 0);
    assert_eq!(line_words(&machine, BPL1DAT, 0x2C), words_from(START, 21));
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x2D),
        words_from(START + 40, 21)
    );
}

#[test]
fn nothing_is_fetched_with_dma_off() {
    const START: u32 = 0x1_0000;
    // BPLEN without the master enable.
    let mut machine = machine(0x2200);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_BPLEN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert_eq!(machine.writes(), []);
    assert_eq!(machine.agnus.bitplane_pointer(1), START);
    assert!(
        machine
            .log
            .iter()
            .all(|r| !matches!(r.slot, Slot::Bitplane(_)))
    );
    // The master enable without BPLEN.
    machine.write(reg::DMACON, DMAF_BPLEN);
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert_eq!(machine.agnus.bitplane_pointer(1), START);
    // No bitplanes selected in BPLCON0.
    machine.write(reg::BPLCON0, 0x0200);
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_BPLEN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert!(!machine.agnus.bitplane_dma_line());
    // And now with everything on.
    machine.write(reg::BPLCON0, 0x1200);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 256 * 20);
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 256 * 40);
}

#[test]
fn dma_switched_on_and_off_between_lines() {
    const START: u32 = 0x1_0000;
    let mut machine = machine(0x1200);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x30, 0);
    assert!(machine.agnus.bitplane_dma_line());
    machine.write(reg::DMACON, DMAF_BPLEN);
    assert!(!machine.agnus.bitplane_dma_line());
    machine.run_to(0x40, 0);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x42, 0);
    let lines: Vec<u16> = machine.writes_to(BPL1DAT).iter().map(|w| w.0).collect();
    let mut fetched = lines.clone();
    fetched.dedup();
    assert_eq!(fetched, [0x2C, 0x2D, 0x2E, 0x2F, 0x40, 0x41]);
    // The pointer went on from where it was.
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x40),
        words_from(START + 4 * 40, 20)
    );
}

#[test]
fn window_and_fetch_state_for_denise() {
    let mut machine = machine(0x1200);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x2B, 0);
    assert!(!machine.agnus.vertical_window_open());
    assert!(!machine.agnus.bitplane_dma_line());
    assert_eq!(machine.agnus.fetch_window(), None);
    machine.run_to(0x2C, 0);
    assert!(machine.agnus.vertical_window_open());
    assert!(machine.agnus.bitplane_dma_line());
    let window = machine.agnus.fetch_window().unwrap();
    assert_eq!((window.start, window.end), (0x38, 0xD8));
    machine.run_to(0x12B, 0xE2);
    assert!(machine.agnus.bitplane_dma_line());
    machine.step();
    assert!(!machine.agnus.vertical_window_open());
    assert!(!machine.agnus.bitplane_dma_line());
}

#[test]
fn pointer_written_between_lines_takes_effect() {
    const START: u32 = 0x1_0000;
    const OTHER: u32 = 0x1_C000;
    let mut machine = machine(0x1200);
    machine.write_pointer(reg::BPL1PTH, START);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x50, 0);
    machine.write_pointer(reg::BPL1PTH, OTHER);
    machine.run_to(0x51, 0);
    assert_eq!(
        line_words(&machine, BPL1DAT, 0x4F),
        words_from(START + 35 * 40, 20)
    );
    assert_eq!(line_words(&machine, BPL1DAT, 0x50), words_from(OTHER, 20));
}

#[test]
fn pointers_wrap_at_the_end_of_the_address_range() {
    // 512 KB of addresses in the original chip set.
    let mut machine = machine(0x1200);
    machine.write_pointer(reg::BPL1PTH, 0x7_FFF0);
    machine.dma_on(DMAF_BPLEN);
    machine.run_to(0x2D, 0);
    assert_eq!(machine.agnus.bitplane_pointer(1), 0x0_0018);
    let words = line_words(&machine, BPL1DAT, 0x2C);
    assert_eq!(words[..8], words_from(0x7_FFF0, 8)[..]);
    assert_eq!(words[8..], words_from(0, 12)[..]);
}

#[test]
fn fetch_limits_written_after_the_fetch_count_from_the_next_line() {
    const START: u32 = 0x1_0000;
    let mut machine = machine(0x1200);
    machine.write(reg::DDFSTRT, 0x0048);
    machine.write(reg::DDFSTOP, 0x0088);
    for plane in 0..2 {
        machine.write_pointer(reg::BPL1PTH + 4 * plane, START + 0x1000 * u32::from(plane));
    }
    machine.dma_on(DMAF_BPLEN);
    // The fetch of the first line is over at $90. A wider one and a second
    // plane, written then, leave the pointers alone until the next line.
    machine.run_to(0x2C, 0xA0);
    machine.write(reg::DDFSTRT, 0x0038);
    machine.write(reg::DDFSTOP, 0x00B8);
    machine.write(reg::BPLCON0, 0x2200);
    machine.run_to(0x2D, 0);
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 18);
    assert_eq!(machine.agnus.bitplane_pointer(2), START + 0x1000);
    machine.run_to(0x2E, 0);
    assert_eq!(machine.agnus.bitplane_pointer(1), START + 18 + 34);
    assert_eq!(machine.agnus.bitplane_pointer(2), START + 0x1000 + 34);
}

#[test]
fn fetch_limits_count_when_the_beam_meets_them() {
    const START: u32 = 0x1_0000;
    // The words of a line with the fetch from $48 to $88, when one of the
    // two registers is written at a position of that line.
    let words = |h: u16, register: u16, value: u16| {
        let mut machine = machine(0x1200);
        machine.write(reg::DDFSTRT, 0x0048);
        machine.write(reg::DDFSTOP, 0x0088);
        machine.write_pointer(reg::BPL1PTH, START);
        machine.dma_on(DMAF_BPLEN);
        machine.run_to(0x2C, h);
        machine.write(register, value);
        machine.run_to(0x2D, 0);
        line_words(&machine, BPL1DAT, 0x2C).len()
    };
    // Before the fetch: a start ahead of the beam, and one behind it.
    assert_eq!(words(0x40, reg::DDFSTRT, 0x0058), 7);
    assert_eq!(words(0x40, reg::DDFSTRT, 0x0038), 0);
    // During the fetch: the start has had its effect.
    assert_eq!(words(0x60, reg::DDFSTRT, 0x0038), 9);
    assert_eq!(words(0x60, reg::DDFSTRT, 0x0070), 9);
    // A stop ahead of the beam, and one behind it: then the hardware stop.
    assert_eq!(words(0x60, reg::DDFSTOP, 0x0070), 6);
    assert_eq!(words(0x60, reg::DDFSTOP, 0x00A8), 13);
    assert_eq!(words(0x60, reg::DDFSTOP, 0x0050), 19);
    // After the fetch.
    assert_eq!(words(0xA0, reg::DDFSTOP, 0x00C8), 9);
}
