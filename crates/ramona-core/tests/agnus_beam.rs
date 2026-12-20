//! Beam counters: line and field lengths for PAL and NTSC, interlace, the
//! read and write registers, the events and the strobes.
//!
//! The expected numbers are from the Hardware Reference Manual: chapter 2,
//! "Horizontal Beam Position" and "Vertical Beam Position"; chapter 7,
//! "Beam Position Detection" and "Vertical Blanking Interrupt"; Appendix C,
//! "Determining Chip Revisions".

#[path = "agnus_common/mod.rs"]
mod common;

use common::{Bus, Machine, Memory};
use ramona_core::agnus::{
    Agnus, CCK_PER_LONG_LINE, CCK_PER_SHORT_LINE, ChipSet, VideoStandard, cck_per_frame,
    cck_per_line, lines_per_frame, reg,
};

const BPLCON0_LACE: u16 = 0x0004;

/// Steps through one field and returns the length of each line in colour
/// clocks. The machine must be at the start of a field.
fn field(machine: &mut Machine) -> Vec<u32> {
    assert_eq!(machine.agnus.beam(), (0, 0));
    let mut lines = Vec::new();
    let mut length = 0;
    loop {
        let record = machine.step();
        length += 1;
        assert_eq!(record.events.line_start, record.h == 0);
        assert_eq!(record.events.frame_start, record.h == 0 && record.v == 0);
        if machine.agnus.beam().1 == 0 {
            lines.push(length);
            length = 0;
            if machine.agnus.beam().0 == 0 {
                return lines;
            }
        }
    }
}

#[test]
fn pal_line_has_227_colour_clocks() {
    // "The horizontal beam position has a value of $0 to $E2"; "In PAL, they
    // are all 227 long."
    let mut machine = Machine::pal();
    for h in 0..227 {
        assert_eq!(machine.agnus.beam(), (0, h));
        machine.step();
    }
    assert_eq!(machine.agnus.beam(), (1, 0));
    machine.run(226);
    assert_eq!(machine.agnus.beam(), (1, 0xE2));
    machine.step();
    assert_eq!(machine.agnus.beam(), (2, 0));
}

#[test]
fn pal_field_has_312_lines_without_interlace() {
    let mut machine = Machine::pal();
    for _ in 0..3 {
        let lines = field(&mut machine);
        assert_eq!(lines.len(), 312);
        assert!(lines.iter().all(|&length| length == 227));
        assert!(!machine.agnus.long_frame());
    }
    assert_eq!(machine.log.len(), 3 * 312 * 227);
}

#[test]
fn pal_last_position_of_a_field() {
    let mut machine = Machine::pal();
    machine.run(312 * 227 - 1);
    assert_eq!(machine.agnus.beam(), (311, 0xE2));
    machine.step();
    assert_eq!(machine.agnus.beam(), (0, 0));
}

#[test]
fn pal_interlace_alternates_312_and_313_lines() {
    // "In NTSC, the fields are 262, then 263 lines and in PAL, 312, then 313
    // lines." LOF is the "auto toggle control bit in BPLCON0" (LACE).
    let mut machine = Machine::pal();
    machine.write(reg::BPLCON0, BPLCON0_LACE);
    let mut lengths = Vec::new();
    let mut lof = Vec::new();
    for _ in 0..4 {
        lof.push(machine.agnus.read_register(reg::VPOSR).unwrap() & 0x8000 != 0);
        lengths.push(field(&mut machine).len());
    }
    assert_eq!(lengths, [312, 313, 312, 313]);
    assert_eq!(lof, [false, true, false, true]);

    // Without LACE the frame flop stays as it is.
    machine.write(reg::BPLCON0, 0);
    let long = machine.agnus.long_frame();
    let expected = if long { 313 } else { 312 };
    assert_eq!(field(&mut machine).len(), expected);
    assert_eq!(field(&mut machine).len(), expected);
}

#[test]
fn long_frame_can_be_set_through_vposw() {
    let mut machine = Machine::pal();
    machine.write(reg::VPOSW, 0x8000);
    assert!(machine.agnus.long_frame());
    assert_eq!(field(&mut machine).len(), 313);
    assert_eq!(field(&mut machine).len(), 313);
    machine.write(reg::VPOSW, 0x0000);
    assert_eq!(field(&mut machine).len(), 312);
}

#[test]
fn ntsc_lines_alternate_between_228_and_227() {
    // "Every other line is a long line (228 color clocks, 0-$E3), with the
    // others being 227 color clocks long."
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    let lines = field(&mut machine);
    assert_eq!(lines.len(), 262);
    for pair in lines.chunks(2) {
        assert_eq!(pair[0] + pair[1], 227 + 228);
        assert_ne!(pair[0], pair[1]);
    }
    let total: u32 = lines.iter().sum();
    assert_eq!(total, 262 * 227 + 131);
}

#[test]
fn ntsc_long_line_reaches_position_e3() {
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    let mut last = Vec::new();
    for _ in 0..4 {
        let line = machine.run_line();
        last.push(line.last().unwrap().h);
    }
    last.sort_unstable();
    assert_eq!(last, [0xE2, 0xE2, 0xE3, 0xE3]);
}

#[test]
fn ntsc_interlace_gives_the_four_field_pattern() {
    // Chapter 2, "Vertical Beam Position": "This alternation of lines and
    // fields produces the standard NTSC 4 field repeating pattern: short
    // field ending on short line, long field ending on long line, short
    // field ending on long line, long field ending on short line, and back
    // to the beginning..."
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    machine.write(reg::BPLCON0, BPLCON0_LACE);
    let mut pattern = Vec::new();
    for _ in 0..8 {
        let lines = field(&mut machine);
        pattern.push((lines.len(), *lines.last().unwrap()));
    }
    let expected = [(262, 227), (263, 228), (262, 228), (263, 227)];
    assert_eq!(pattern[..4], expected);
    assert_eq!(pattern[4..], expected);
}

#[test]
fn geometry_helpers() {
    assert_eq!(CCK_PER_SHORT_LINE, 227);
    assert_eq!(CCK_PER_LONG_LINE, 228);
    assert_eq!(cck_per_line(VideoStandard::Pal, false), 227);
    assert_eq!(cck_per_line(VideoStandard::Pal, true), 227);
    assert_eq!(cck_per_line(VideoStandard::Ntsc, false), 227);
    assert_eq!(cck_per_line(VideoStandard::Ntsc, true), 228);
    assert_eq!(lines_per_frame(VideoStandard::Pal, false), 312);
    assert_eq!(lines_per_frame(VideoStandard::Pal, true), 313);
    assert_eq!(lines_per_frame(VideoStandard::Ntsc, false), 262);
    assert_eq!(lines_per_frame(VideoStandard::Ntsc, true), 263);
    assert_eq!(cck_per_frame(VideoStandard::Pal, false, false), 312 * 227);
    assert_eq!(cck_per_frame(VideoStandard::Pal, true, true), 313 * 227);
    assert_eq!(
        cck_per_frame(VideoStandard::Ntsc, false, true),
        262 * 227 + 131
    );
    assert_eq!(
        cck_per_frame(VideoStandard::Ntsc, false, false),
        262 * 227 + 131
    );
    assert_eq!(
        cck_per_frame(VideoStandard::Ntsc, true, true),
        263 * 227 + 132
    );
    assert_eq!(
        cck_per_frame(VideoStandard::Ntsc, true, false),
        263 * 227 + 131
    );
}

#[test]
fn geometry_helpers_agree_with_the_counters() {
    for standard in [VideoStandard::Pal, VideoStandard::Ntsc] {
        let mut machine = Machine::new(standard, ChipSet::Ocs);
        machine.write(reg::BPLCON0, BPLCON0_LACE);
        for _ in 0..4 {
            let long_frame = machine.agnus.long_frame();
            let first_long = machine.agnus.long_line();
            assert_eq!(
                machine.agnus.frame_lines(),
                lines_per_frame(standard, long_frame)
            );
            assert_eq!(
                machine.agnus.line_length(),
                cck_per_line(standard, first_long)
            );
            let lines = field(&mut machine);
            let total: u32 = lines.iter().sum();
            assert_eq!(total, cck_per_frame(standard, long_frame, first_long));
        }
    }
}

#[test]
fn vposr_and_vhposr_show_the_beam() {
    // Chapter 7, Table 7-5. VPOSR: bit 15 LOF, bit 0 V8. VHPOSR: bits 15-8
    // are V7-V0, bits 7-0 are H8-H1.
    let mut machine = Machine::pal();
    assert_eq!(machine.agnus.read_register(reg::VPOSR), Some(0x0000));
    assert_eq!(machine.agnus.read_register(reg::VHPOSR), Some(0x0000));
    machine.run_to(0x2C, 0x81);
    assert_eq!(machine.agnus.read_register(reg::VPOSR), Some(0x0000));
    assert_eq!(machine.agnus.read_register(reg::VHPOSR), Some(0x2C81));
    machine.run_to(255, 0xE2);
    assert_eq!(machine.agnus.read_register(reg::VPOSR), Some(0x0000));
    assert_eq!(machine.agnus.read_register(reg::VHPOSR), Some(0xFFE2));
    machine.step();
    // Line 256: "Allows PAL line counts (313) to appear".
    assert_eq!(machine.agnus.read_register(reg::VPOSR), Some(0x0001));
    assert_eq!(machine.agnus.read_register(reg::VHPOSR), Some(0x0000));
    machine.run_to(300, 0x50);
    assert_eq!(machine.agnus.read_register(reg::VPOSR), Some(0x0001));
    assert_eq!(machine.agnus.read_register(reg::VHPOSR), Some(0x2C50));
    assert_eq!(machine.agnus.vposr(), 0x0001);
    assert_eq!(machine.agnus.vhposr(), 0x2C50);
}

#[test]
fn vposr_identifies_the_chip() {
    // Appendix C, "Determining Chip Revisions": bits 14-8 are $10 for the
    // NTSC Agnus, $00 for the PAL Agnus, $20 (PAL) or $30 (NTSC) for the
    // high-resolution Agnus.
    let id = |standard, chip_set| Agnus::new(standard, chip_set).vposr() & 0x7F00;
    assert_eq!(id(VideoStandard::Pal, ChipSet::Ocs), 0x0000);
    assert_eq!(id(VideoStandard::Ntsc, ChipSet::Ocs), 0x1000);
    assert_eq!(id(VideoStandard::Pal, ChipSet::Ecs), 0x2000);
    assert_eq!(id(VideoStandard::Ntsc, ChipSet::Ecs), 0x3000);
    // Alice: at least $20, with one of the two lowest bits set.
    assert_eq!(id(VideoStandard::Pal, ChipSet::Aga), 0x2200);
    assert_eq!(id(VideoStandard::Ntsc, ChipSet::Aga), 0x3200);
}

#[test]
fn ecs_vposr_shows_the_long_line() {
    // Appendix C, VPOSR: bit 7 is LOL.
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ecs);
    for _ in 0..6 {
        let long = machine.agnus.line_length() == 228;
        assert_eq!(machine.agnus.vposr() & 0x0080 != 0, long);
        machine.run_line();
    }
    // The original chip does not have the bit (chapter 7: "Bits 14-1
    // Unused").
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    for _ in 0..4 {
        assert_eq!(machine.agnus.vposr() & 0x0080, 0);
        machine.run_line();
    }
}

#[test]
fn vposw_and_vhposw_set_the_counters() {
    let mut machine = Machine::pal();
    machine.write(reg::VHPOSW, 0x2010);
    assert_eq!(machine.agnus.beam(), (0x20, 0x10));
    machine.write(reg::VPOSW, 0x0001);
    assert_eq!(machine.agnus.beam(), (0x120, 0x10));
    assert_eq!(machine.agnus.vposr(), 0x0001);
    assert_eq!(machine.agnus.vhposr(), 0x2010);
    // The counters go on from there.
    machine.step();
    assert_eq!(machine.agnus.beam(), (0x120, 0x11));
    machine.run_to(0x121, 0);
    // A write as a long word sets both, with the frame flop.
    machine.write(reg::VPOSW, 0x8000);
    machine.write(reg::VHPOSW, 0x0520);
    assert_eq!(machine.agnus.beam(), (5, 0x20));
    assert!(machine.agnus.long_frame());
}

#[test]
fn counters_wrap_when_written_beyond_their_end() {
    // Not in the manual (see `advance_beam`): the test only makes sure that
    // the beam comes back.
    let mut machine = Machine::pal();
    machine.write(reg::VHPOSW, 0x00FF);
    machine.step();
    assert_eq!(machine.agnus.beam(), (1, 0));
    machine.write(reg::VPOSW, 0x0001);
    machine.write(reg::VHPOSW, 0xFF00);
    assert_eq!(machine.agnus.beam(), (511, 0));
    machine.run(227);
    assert_eq!(machine.agnus.beam(), (0, 0));
}

#[test]
fn events_mark_the_first_slot_of_line_and_field() {
    // Chapter 7: VERTB "causes an interrupt at line 0 (start of vertical
    // blank)".
    let mut machine = Machine::pal();
    machine.run(2 * 312 * 227 + 10);
    let frames: Vec<usize> = machine
        .log
        .iter()
        .enumerate()
        .filter(|(_, r)| r.events.frame_start)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(frames, [0, 312 * 227, 2 * 312 * 227]);
    let lines = machine.log.iter().filter(|r| r.events.line_start).count();
    assert_eq!(lines, 2 * 312 + 1);
    for record in &machine.log {
        assert_eq!(record.events.line_start, record.h == 0);
        assert_eq!(record.events.frame_start, record.h == 0 && record.v == 0);
    }
}

#[test]
fn reset_restores_the_initial_state() {
    let mut machine = Machine::pal();
    let fresh = machine.agnus.clone();
    machine.dma_on(0x01FF);
    machine.write(reg::BPLCON0, 0x4204);
    machine.run(100_000);
    assert_ne!(machine.agnus, fresh);
    machine.agnus.reset();
    assert_eq!(machine.agnus, fresh);
    assert_eq!(
        Agnus::default(),
        Agnus::new(VideoStandard::Pal, ChipSet::Ocs)
    );
}

/// The strobes that went to the bus in one field: (line, position, offset).
fn strobes(machine: &mut Machine) -> Vec<(u16, u16, u16)> {
    machine.hide_strobes = false;
    machine.log.clear();
    field(machine);
    machine
        .log
        .iter()
        .filter_map(|r| r.write.map(|(offset, _)| (r.v, r.h, offset)))
        .collect()
}

#[test]
fn pal_strobes() {
    // Appendix A: one of STREQU, STRVBL, STRHOR goes out "during the first
    // refresh time slot" of every line. Which of the four refresh slots is
    // the first, and which lines get STRVBL, is this module's reading (see
    // `Agnus::refresh_slot`): the slot at the end of a line announces the
    // next line, and STRVBL is used for the vertical blanking area of Table
    // 3-13, lines 0 to 28 in PAL.
    let mut machine = Machine::pal();
    let strobes = strobes(&mut machine);
    assert_eq!(strobes.len(), 312, "one strobe per line");
    for &(v, h, offset) in &strobes {
        assert_eq!(h, 0xE2);
        let next = (v + 1) % 312;
        let expected = if next < 29 { reg::STRVBL } else { reg::STRHOR };
        assert_eq!(offset, expected, "after line {v}");
    }
}

#[test]
fn ntsc_strobes_mark_long_lines() {
    // Appendix A: STRLONG "is used during the second refresh time slot of
    // every other line to identify lines with long counts (228)".
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    let strobes = strobes(&mut machine);
    let long: Vec<u16> = strobes
        .iter()
        .filter(|s| s.2 == reg::STRLONG)
        .map(|s| s.0)
        .collect();
    assert_eq!(long.len(), 131);
    for record in machine.log.iter().filter(|r| r.h == 0xE3) {
        assert!(long.contains(&record.v), "line {} is long", record.v);
    }
    let sync = strobes.iter().filter(|s| s.2 != reg::STRLONG).count();
    assert_eq!(sync, 262);
    for &(v, _, offset) in strobes.iter().filter(|s| s.2 != reg::STRLONG) {
        let next = (v + 1) % 262;
        let expected = if next < 21 { reg::STRVBL } else { reg::STRHOR };
        assert_eq!(offset, expected, "after line {v}");
    }
}

#[test]
fn vertical_blank_area() {
    // Chapter 3, Table 3-13: "Vertical Blank Stop $15 (21)" for NTSC, "$1D
    // (29)" for PAL.
    let mut machine = Machine::pal();
    machine.run_to(28, 0);
    assert!(machine.agnus.in_vertical_blank());
    machine.run_to(29, 0);
    assert!(!machine.agnus.in_vertical_blank());
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    machine.run_to(20, 0);
    assert!(machine.agnus.in_vertical_blank());
    machine.run_to(21, 0);
    assert!(!machine.agnus.in_vertical_blank());
}

#[test]
fn ecs_beamcon0_switches_between_pal_and_ntsc() {
    // Appendix C: BEAMCON0 has a "Programmable pal mode enable" bit;
    // "Programmable changes between PAL and NTSC modes are new for V2.0."
    const BEAMCON0_PAL: u16 = 0x0020;
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Ecs);
    assert_eq!(field(&mut machine).len(), 312);
    machine.write(reg::BEAMCON0, 0);
    let lines = field(&mut machine);
    assert_eq!(lines.len(), 262);
    assert!(lines.contains(&228));
    machine.write(reg::BEAMCON0, BEAMCON0_PAL);
    machine.run_line();
    let lines = field_from_line(&mut machine);
    assert!(lines.iter().all(|&length| length == 227));
    assert_eq!(field(&mut machine).len(), 312);

    // The original chip has no such register.
    let mut machine = Machine::pal();
    machine.write(reg::BEAMCON0, 0);
    assert!(!machine.agnus.owns_register(reg::BEAMCON0));
    assert_eq!(field(&mut machine).len(), 312);
}

/// Steps to the end of the present field from the start of any line and
/// returns the line lengths.
fn field_from_line(machine: &mut Machine) -> Vec<u32> {
    assert_eq!(machine.agnus.beam().1, 0);
    let mut lines = Vec::new();
    while machine.agnus.beam() != (0, 0) || lines.is_empty() {
        lines.push(machine.run_line().len() as u32);
    }
    lines
}

#[test]
fn ecs_long_line_toggle_can_be_disabled() {
    // Appendix C: BEAMCON0 LOLDIS, "Disable long line/short line toggle".
    const BEAMCON0_LOLDIS: u16 = 0x0800;
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ecs);
    machine.write(reg::BEAMCON0, BEAMCON0_LOLDIS);
    machine.run_line();
    let lines = field_from_line(&mut machine);
    assert!(lines.iter().all(|&length| length == 227));
}

#[test]
fn ecs_programmable_totals() {
    // Appendix C: HTOTAL is the "highest number count in horizontal line"
    // and VTOTAL the "highest numbered vertical line", both with
    // VARBEAMEN = 1.
    const BEAMCON0_VARBEAMEN: u16 = 0x0080;
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Ecs);
    machine.write(reg::HTOTAL, 0x71);
    machine.write(reg::VTOTAL, 524);
    // Without VARBEAMEN nothing changes.
    assert_eq!(machine.agnus.line_length(), 227);
    assert_eq!(machine.agnus.frame_lines(), 312);
    machine.write(reg::BEAMCON0, BEAMCON0_VARBEAMEN | 0x0020);
    assert_eq!(machine.agnus.line_length(), 0x72);
    assert_eq!(machine.agnus.frame_lines(), 525);
    let lines = field(&mut machine);
    assert_eq!(lines.len(), 525);
    assert!(lines.iter().all(|&length| length == 0x72));
}

#[test]
fn state_is_plain_data() {
    // Clone and compare; two machines given the same input stay equal.
    let mut a = Agnus::default();
    let mut b = a.clone();
    let mut memory_a = Memory::numbered();
    let mut memory_b = Memory::numbered();
    for agnus in [&mut a, &mut b] {
        agnus.write_register(reg::DMACON, 0x83FF);
        agnus.write_register(reg::BPLCON0, 0x3200);
        agnus.write_register(reg::DDFSTRT, 0x38);
        agnus.write_register(reg::DDFSTOP, 0xD0);
        agnus.write_register(reg::DIWSTRT, 0x2C81);
        agnus.write_register(reg::DIWSTOP, 0x2CC1);
    }
    for _ in 0..80_000 {
        let slot_a = a.step(&mut memory_a, &mut Bus::default());
        let slot_b = b.step(&mut memory_b, &mut Bus::default());
        assert_eq!(slot_a, slot_b);
    }
    assert_eq!(a, b);
}
