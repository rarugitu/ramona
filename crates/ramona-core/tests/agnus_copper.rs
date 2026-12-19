//! The Copper.
//!
//! Sources: Hardware Reference Manual chapter 2, "Coprocessor Hardware", and
//! Appendix A, COPCON and COPINS. Chapter 6 for the slots that bitplane DMA
//! takes from the Copper.
//!
//! The manual gives the cost of each instruction in slots (MOVE and SKIP
//! four colour clocks, WAIT six, "one extra memory cycle to wake up") and
//! says that the Copper has every second slot. It does not say in which slot
//! exactly a WAIT notices its position. Assertions that pin this module's
//! choice (the wake-up slot is the first Copper slot from the waited-for
//! position on) are marked PROVISIONAL; next to each stands an assertion
//! that holds whatever the choice.

#[path = "agnus_common/mod.rs"]
mod common;

use common::{Machine, Memory};
use ramona_core::agnus::dma::{DMAF_BPLEN, DMAF_COPEN, DMAF_DMAEN, DMAF_SETCLR};
use ramona_core::agnus::{ChipSet, CopperState, Slot, VideoStandard, reg};

const COLOR00: u16 = 0x180;
const COLOR01: u16 = 0x182;
const INTREQ: u16 = 0x09C;
const BLTCON0: u16 = 0x040;
const BPL1DAT: u16 = 0x110;

/// Address of the Copper list in the tests.
const LIST: u32 = 0x1000;

/// MOVE: "the first word contains the address of the destination register",
/// the second the data.
fn mov(register: u16, value: u16) -> [u16; 2] {
    [register, value]
}

/// WAIT for a line and a horizontal position, all comparison bits enabled.
fn wait(v: u16, h: u16) -> [u16; 2] {
    [(v << 8) | (h & 0xFE) | 1, 0xFFFE]
}

/// WAIT for a line, "with the horizontal position masked off" (the manual's
/// `DC.W $9601,$FF00`).
fn wait_line(v: u16) -> [u16; 2] {
    [(v << 8) | 1, 0xFF00]
}

/// SKIP if the line is reached, ignoring the horizontal position (the
/// manual's `DC.W $6401,$FF01`).
fn skip_line(v: u16) -> [u16; 2] {
    [(v << 8) | 1, 0xFF01]
}

/// "WAIT for VP = $FF and HP = $FE": the end of a list.
const END: [u16; 2] = [0xFFFF, 0xFFFE];

fn list(instructions: &[[u16; 2]]) -> Vec<u16> {
    instructions.iter().flatten().copied().collect()
}

/// Starts the Copper the way the manual says ("Starting the Copper After
/// Reset"): COP1LC, the strobe COPJMP1, then Copper DMA.
fn start(machine: &mut Machine, instructions: &[[u16; 2]]) {
    machine.memory.poke(LIST, &list(instructions));
    machine.write_pointer(reg::COP1LCH, LIST);
    machine.write(reg::COPJMP1, 0);
    machine.dma_on(DMAF_COPEN);
}

fn copper_slots(machine: &Machine) -> Vec<(u16, u16)> {
    machine
        .log
        .iter()
        .filter(|r| r.slot == Slot::Copper)
        .map(|r| (r.v, r.h))
        .collect()
}

#[test]
fn moves_at_the_start_of_a_field() {
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[mov(COLOR00, 0x0111), mov(COLOR01, 0x0222), END],
    );
    machine.run_frame();
    // Three instructions of two words: six slots, every second one ("a
    // two-cycle processor that requests the bus only during odd-numbered
    // memory cycles"; "four memory cycle times are required per
    // instruction"). The data is written in the slot of the second word.
    assert_eq!(
        copper_slots(&machine),
        [(0, 0), (0, 2), (0, 4), (0, 6), (0, 8), (0, 10)]
    );
    assert_eq!(
        machine.writes(),
        [(0, 2, COLOR00, 0x0111), (0, 6, COLOR01, 0x0222)]
    );
    assert_eq!(machine.memory.reads, 6);
    // The slots in between are not the Copper's: refresh at $01, $03 and
    // $05, free after that.
    let line0: Vec<Slot> = machine.log[..12].iter().map(|r| r.slot).collect();
    assert_eq!(
        line0,
        [
            Slot::Copper,
            Slot::Refresh,
            Slot::Copper,
            Slot::Refresh,
            Slot::Copper,
            Slot::Refresh,
            Slot::Copper,
            Slot::Free,
            Slot::Copper,
            Slot::Free,
            Slot::Copper,
            Slot::Free,
        ]
    );
    // "While waiting, the Copper is off the bus and not using memory
    // cycles": the rest of the field is free of it, also on line 255 ("the
    // largest number that will ever appear in the comparison is $FFE2").
    assert!(machine.log[12..].iter().all(|r| r.slot != Slot::Copper));
    assert_eq!(
        machine.agnus.copper().state,
        CopperState::FetchFirst,
        "restarted"
    );
    assert_eq!(machine.agnus.copper().pc, LIST);
}

#[test]
fn list_restarts_at_every_field() {
    // "every time vertical blanking occurs the Copper will restart at the
    // same location for each subsequent video screen".
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            mov(COLOR00, 0x0111),
            wait_line(0x64),
            mov(COLOR00, 0x0222),
            END,
        ],
    );
    machine.run_frame();
    let first = machine.writes();
    assert_eq!(first.len(), 2);
    for _ in 0..3 {
        machine.log.clear();
        machine.run_frame();
        assert_eq!(machine.writes(), first);
    }
    // Also in the middle of a WAIT that has not come true: "no matter what
    // the Copper is doing".
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            mov(COLOR00, 0x0111),
            [0xFF01, 0xFF00],
            mov(COLOR00, 0x0222),
            END,
        ],
    );
    machine.write(reg::VPOSW, 0x0000);
    machine.run_to(200, 0);
    assert_eq!(machine.agnus.copper().state, CopperState::Waiting);
    machine.run_to(0, 0);
    machine.log.clear();
    machine.run(8);
    assert_eq!(machine.writes(), [(0, 2, COLOR00, 0x0111)]);
}

#[test]
fn wait_for_a_line_and_for_a_position() {
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            wait_line(0x40),
            mov(COLOR00, 0x0AAA),
            wait(0x50, 0x60),
            mov(COLOR00, 0x0BBB),
            END,
        ],
    );
    machine.run_frame();
    let writes = machine.writes();
    assert_eq!(writes.len(), 2);
    // Whatever the exact slot: the MOVE after a WAIT comes on the line
    // waited for, not before the position, and soon after it.
    let (v, h, register, value) = writes[0];
    assert_eq!((v, register, value), (0x40, COLOR00, 0x0AAA));
    assert!(h < 0x10);
    let (v, h, register, value) = writes[1];
    assert_eq!((v, register, value), (0x50, COLOR00, 0x0BBB));
    assert!((0x60..0x70).contains(&h));
    // PROVISIONAL: the wake-up slot is the first Copper slot from the
    // position on, then come the two words of the MOVE.
    assert_eq!(
        writes,
        [(0x40, 0x04, COLOR00, 0x0AAA), (0x50, 0x64, COLOR00, 0x0BBB)]
    );
    assert_eq!(
        copper_slots(&machine),
        [
            (0, 0),
            (0, 2),
            (0x40, 0),
            (0x40, 2),
            (0x40, 4),
            (0x40, 6),
            (0x40, 8),
            (0x50, 0x60),
            (0x50, 0x62),
            (0x50, 0x64),
            (0x50, 0x66),
            (0x50, 0x68),
        ]
    );
}

#[test]
fn instruction_lengths() {
    // "The MOVE and SKIP instructions require two memory cycles ... four
    // memory cycle times are required per instruction. The WAIT instruction
    // requires three memory cycles and six memory cycle times; it takes one
    // extra memory cycle to wake up."
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            wait_line(0x40),
            mov(COLOR00, 1),
            mov(COLOR00, 2),
            // "At the time of the second WAIT in this sequence, the beam
            // counters will be greater than the position shown in the
            // instructions. Therefore, the second MOVE will also be
            // performed."
            wait_line(0x30),
            mov(COLOR00, 3),
            // Not taken: line $40 is below line 100.
            skip_line(100),
            mov(COLOR00, 4),
            mov(COLOR00, 5),
            END,
        ],
    );
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert!(writes.iter().all(|w| w.0 == 0x40));
    let positions: Vec<u16> = writes.iter().map(|w| w.1).collect();
    let gaps: Vec<u16> = positions.windows(2).map(|p| p[1] - p[0]).collect();
    // MOVE to MOVE: 4. Over a WAIT that is already true: 6 + 4. Over a SKIP:
    // 4 + 4. MOVE to MOVE: 4.
    assert_eq!(gaps, [4, 10, 8, 4]);
    assert_eq!(
        writes.iter().map(|w| w.2).collect::<Vec<u16>>(),
        [1, 2, 3, 4, 5]
    );
    // Three memory cycles for the WAIT: two words and the wake-up. Nine
    // instructions, one of them the WAIT that ends the list and never wakes:
    // 9 * 2 + 2 slots.
    assert_eq!(copper_slots(&machine).len(), 20);
    // Every Copper slot is on an even position.
    assert!(copper_slots(&machine).iter().all(|&(_, h)| h % 2 == 0));
    // Only the fetches read memory; the wake-up slot does not.
    assert_eq!(machine.memory.reads, 18);
}

#[test]
fn wait_out_of_order_does_not_lock_up() {
    // Chapter 2, "Putting Together a Copper Instruction List": WAIT (64,64),
    // MOVE, WAIT (60,60), MOVE: "the Copper will perform both moves, even
    // though the instructions are out of sequence."
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            wait(64, 64),
            mov(COLOR00, 1),
            wait(60, 60),
            mov(COLOR00, 2),
            END,
        ],
    );
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert_eq!(writes.len(), 2);
    assert_eq!((writes[0].0, writes[0].2), (64, 1));
    assert_eq!((writes[1].0, writes[1].2), (64, 2));
    assert_eq!(writes[1].1 - writes[0].1, 10);
}

#[test]
fn skip_taken_and_not_taken() {
    // "The SKIP instruction causes the Copper to skip the next instruction
    // if the video beam counters are equal to or greater than the value
    // given in the instruction."
    let program = |line: u16| {
        [
            wait_line(line),
            skip_line(100),
            mov(COLOR00, 0x0111),
            mov(COLOR01, 0x0222),
            END,
        ]
    };
    // Line 50: not taken, both MOVEs happen.
    let mut machine = Machine::pal();
    start(&mut machine, &program(50));
    machine.run_frame();
    assert_eq!(
        machine.writes(),
        [(50, 8, COLOR00, 0x0111), (50, 12, COLOR01, 0x0222)]
    );
    // Line 100: equal, taken. Line 101: greater, taken.
    for line in [100, 101, 200] {
        let mut machine = Machine::pal();
        start(&mut machine, &program(line));
        machine.run_frame();
        assert_eq!(
            machine.writes(),
            [(line, 8, COLOR01, 0x0222)],
            "line {line}"
        );
    }
    // With the horizontal position: taken from the position on.
    let program = |h: u16| {
        [
            wait(0x30, h),
            [0x3081, 0xFFFF], // SKIP if at or beyond line $30, position $80
            mov(COLOR00, 0x0111),
            mov(COLOR01, 0x0222),
            END,
        ]
    };
    let mut machine = Machine::pal();
    start(&mut machine, &program(0x20));
    machine.run_frame();
    assert_eq!(machine.writes().len(), 2);
    let mut machine = Machine::pal();
    start(&mut machine, &program(0x80));
    machine.run_frame();
    assert_eq!(machine.writes().len(), 1);
    assert_eq!(machine.writes()[0].2, COLOR01);
}

#[test]
fn loop_through_copjmp2() {
    // After the manual's "A Copper Loop Example": the loop body waits for
    // the end of the line ("wait for the horizontal position to be $E2 ...
    // This will force the Copper to the next line"), then a SKIP decides
    // whether to jump back through COPJMP2.
    const LOOP: u32 = 0x2000;
    let mut machine = Machine::pal();
    machine.memory.poke(
        LOOP,
        &list(&[
            mov(COLOR00, 0x0AAA),
            [0x00E3, 0x80FE], // "Wait for Horizontal $E2"
            skip_line(4),
            mov(reg::COPJMP2, 0),
            END,
        ]),
    );
    start(
        &mut machine,
        &[
            mov(reg::COP2LCH, (LOOP >> 16) as u16),
            mov(reg::COP2LCL, LOOP as u16),
            mov(reg::COPJMP2, 0),
            mov(COLOR00, 0x0FFF), // never reached
            END,
        ],
    );
    machine.run_frame();
    assert_eq!(machine.agnus.copper().location[1], LOOP);
    let colours = machine.writes_to(COLOR00);
    // Once on each of the lines 0 to 3; on line 4 the SKIP leaves the loop.
    assert_eq!(
        colours.iter().map(|w| w.0).collect::<Vec<u16>>(),
        [0, 1, 2, 3]
    );
    assert!(colours.iter().all(|w| w.2 == 0x0AAA));
    // The strobe is a register write like any other and reaches the bus.
    let jumps = machine.writes_to(reg::COPJMP2);
    assert_eq!(
        jumps.iter().map(|w| w.0).collect::<Vec<u16>>(),
        [0, 1, 2, 3]
    );
    // PROVISIONAL: exact slots. The jump costs no slot of its own.
    assert_eq!(jumps[0], (0, 10, 0));
    assert_eq!(
        colours,
        [
            (0, 14, 0x0AAA),
            (1, 12, 0x0AAA),
            (2, 12, 0x0AAA),
            (3, 12, 0x0AAA)
        ]
    );
    // The Copper is done on line 4 and the next field starts from COP1LC
    // again.
    assert!(copper_slots(&machine).iter().all(|&(v, _)| v <= 4));
    machine.log.clear();
    machine.run_frame();
    assert_eq!(machine.writes_to(COLOR00).len(), 4);
}

#[test]
fn copjmp_strobes_from_the_processor() {
    let mut machine = Machine::pal();
    machine
        .memory
        .poke(0x2000, &list(&[mov(COLOR00, 0x0222), END]));
    start(&mut machine, &[mov(COLOR00, 0x0111), END]);
    machine.write_pointer(reg::COP2LCH, 0x2000);
    machine.run_to(0x20, 0);
    // A write strobes.
    machine.write(reg::COPJMP2, 0);
    machine.run_to(0x30, 0);
    // A read strobes too: the manual starts the Copper with
    // "MOVE.W COPJMP1(a1),d0".
    assert_eq!(machine.agnus.read_register(reg::COPJMP1), None);
    machine.run_to(0x40, 0);
    assert_eq!(machine.agnus.read_register(reg::COPJMP2), None);
    machine.run_to(0x50, 0);
    assert_eq!(
        machine.writes(),
        [
            (0, 2, COLOR00, 0x0111),
            (0x20, 2, COLOR00, 0x0222),
            (0x30, 2, COLOR00, 0x0111),
            (0x40, 2, COLOR00, 0x0222),
        ]
    );
}

#[test]
fn danger_bit_guards_the_low_registers() {
    // Chapter 2, "Control Register": always writable are $80 and above;
    // "Those it cannot affect at all are numbered $00 to $3E inclusive ...
    // The rest of the registers, from $40 to $7E, are protected by a bit in
    // the Copper control register."
    // "Keep in mind that the CDANG bit is cleared after a reset."
    for (register, danger, allowed) in [
        (0x000, false, false),
        (0x020, false, false),
        (0x03E, false, false),
        (BLTCON0, false, false),
        (0x07E, false, false),
        (0x080, false, true),
        (0x000, true, false),
        (0x020, true, false),
        (0x03E, true, false),
        (BLTCON0, true, true),
        (0x07E, true, true),
        (0x080, true, true),
    ] {
        let mut machine = Machine::pal();
        start(&mut machine, &[mov(register, 0x0007), END]);
        if danger {
            machine.write(reg::COPCON, 0x0002);
        }
        machine.run_frame();
        let expected = if allowed {
            vec![(0, 2, register, 0x0007)]
        } else {
            vec![]
        };
        assert_eq!(
            machine.writes(),
            expected,
            "{register:#05X}, danger {danger}"
        );
        assert_eq!(machine.agnus.disk_pointer(), 0);
    }

    // The Copper cannot set the bit itself: COPCON is "within this group
    // ($00 to $3E)".
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[mov(reg::COPCON, 0x0002), mov(BLTCON0, 0x1234), END],
    );
    machine.run_frame();
    assert_eq!(machine.writes(), []);
    assert!(!machine.agnus.copper().danger);
}

#[test]
fn chosen_behaviour_a_forbidden_move_stops_the_copper() {
    // Not in the manual (marked UNDOCUMENTED in the Copper): the Copper
    // does not go on after a MOVE to a register it may not write.
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            mov(COLOR00, 0x0111),
            mov(BLTCON0, 0x1234),
            mov(COLOR00, 0x0222),
            END,
        ],
    );
    machine.run_frame();
    assert_eq!(machine.writes(), [(0, 2, COLOR00, 0x0111)]);
    // The vertical blank starts it again, and so does a jump strobe.
    machine.log.clear();
    machine.run_to(0x40, 0);
    assert_eq!(machine.writes(), [(0, 2, COLOR00, 0x0111)]);
    assert_eq!(machine.agnus.read_register(reg::COPJMP1), None);
    machine.run_frame();
    assert_eq!(
        machine.writes(),
        [(0, 2, COLOR00, 0x0111), (0x40, 2, COLOR00, 0x0111)]
    );

    // A Copper that is sent to empty memory, where every instruction is a
    // MOVE to register 0, does not run on into what lies behind it.
    let empty = [mov(0x000, 0x0000); 64];
    let mut program = empty.to_vec();
    program.push(mov(COLOR00, 0x0333));
    program.push(END);
    let mut machine = Machine::pal();
    start(&mut machine, &program);
    machine.run_frame();
    assert_eq!(machine.writes(), []);
    assert_eq!(copper_slots(&machine).len(), 2);
}

#[test]
fn ecs_danger_bit_opens_all_registers() {
    // Appendix C, "Interpretational Differences": "in the ECS, if this bit
    // is set, the Copper can access all of the Amiga chip registers."
    let program = [
        mov(0x020, 0x0007),
        mov(0x022, 0x1000),
        mov(BLTCON0, 0x1234),
        END,
    ];
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Ecs);
    start(&mut machine, &program);
    machine.run_frame();
    assert_eq!(machine.writes(), []);
    machine.write(reg::COPCON, 0x0002);
    machine.run_frame();
    assert_eq!(machine.writes().len(), 3);
    assert_eq!(machine.agnus.disk_pointer(), 0x0007_1000);
}

#[test]
fn copper_dma_off_stops_the_copper() {
    // "You can also stop the Copper by disabling its ability to use DMA for
    // retrieving instructions or placing data."
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            mov(COLOR00, 0x0111),
            wait_line(0x40),
            mov(COLOR00, 0x0222),
            END,
        ],
    );
    machine.write(reg::DMACON, DMAF_COPEN);
    machine.run_frame();
    assert_eq!(machine.memory.reads, 0);
    assert_eq!(copper_slots(&machine), []);
    // COPEN without the master enable.
    machine.write(reg::DMACON, DMAF_DMAEN);
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_COPEN);
    machine.run_frame();
    assert_eq!(copper_slots(&machine), []);
    // Switched on in the middle of a field, the Copper runs from where it
    // stands: the start of the list, loaded at the start of the field.
    machine.run_to(0x80, 0x21);
    machine.write(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN);
    machine.run_frame();
    // (The WAIT for line $40 is true at once on line $80.)
    assert_eq!(
        machine.writes(),
        [(0x80, 0x24, COLOR00, 0x0111), (0x80, 0x2E, COLOR00, 0x0222)]
    );
    assert_eq!(machine.agnus.copper().pc, LIST);
    machine.log.clear();
    machine.run_frame();
    assert_eq!(
        machine.writes(),
        [(0, 2, COLOR00, 0x0111), (0x40, 4, COLOR00, 0x0222)]
    );
}

#[test]
fn copper_can_switch_itself_off() {
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[mov(reg::DMACON, DMAF_COPEN), mov(COLOR00, 0x0111), END],
    );
    machine.run_frame();
    // DMACON is a register of Agnus, Denise and Paula: the write takes
    // effect here and goes to the bus.
    assert_eq!(machine.writes(), [(0, 2, reg::DMACON, DMAF_COPEN)]);
    assert!(!machine.agnus.dma_enabled(DMAF_COPEN));
    assert_eq!(copper_slots(&machine), [(0, 0), (0, 2)]);
    machine.run_frame();
    assert_eq!(machine.writes().len(), 1);
}

/// A machine with a one-plane display on numbered memory, plane 1 at
/// `$10000`.
fn display_machine(bplcon0: u16) -> Machine {
    let mut machine = Machine::pal();
    machine.memory = Memory::numbered();
    machine.write(reg::BPLCON0, bplcon0);
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0x2CC1);
    let hires = bplcon0 & 0x8000 != 0;
    machine.write(reg::DDFSTRT, if hires { 0x3C } else { 0x38 });
    machine.write(reg::DDFSTOP, if hires { 0xD4 } else { 0xD0 });
    machine.write_pointer(reg::BPL1PTH, 0x1_0000);
    machine.dma_on(DMAF_BPLEN);
    machine
}

fn line_words(machine: &Machine, line: u16) -> Vec<u16> {
    machine
        .writes_to(BPL1DAT)
        .into_iter()
        .filter(|w| w.0 == line)
        .map(|w| w.2)
        .collect()
}

#[test]
fn move_to_a_bitplane_pointer_in_the_middle_of_a_field() {
    // A MOVE to a register of Agnus takes effect in Agnus: "the bitplane
    // pointers used in playfield displays ... must be rewritten during the
    // vertical blanking interval ... This can be done with a Copper
    // instruction list".
    let mut machine = display_machine(0x1200);
    start(
        &mut machine,
        &[
            mov(reg::BPL1PTH, 0x0001),
            mov(reg::BPL1PTH + 2, 0x0000),
            wait_line(0x60),
            mov(reg::BPL1PTH, 0x0001),
            mov(reg::BPL1PTH + 2, 0x8000),
            END,
        ],
    );
    for _ in 0..2 {
        machine.log.clear();
        machine.run_frame();
        let first: Vec<u16> = (0..20).map(|i| (0x1_0000u32 / 2 + i) as u16).collect();
        assert_eq!(line_words(&machine, 0x2C), first);
        let before: Vec<u16> = (0..20)
            .map(|i| ((0x1_0000u32 + 0x33 * 40) / 2 + i) as u16)
            .collect();
        assert_eq!(line_words(&machine, 0x5F), before);
        // The two MOVEs are done long before the data fetch of line $60
        // begins at $38.
        let moved: Vec<u16> = (0..20).map(|i| (0x1_8000u32 / 2 + i) as u16).collect();
        assert_eq!(line_words(&machine, 0x60), moved);
        let next: Vec<u16> = (0..20)
            .map(|i| ((0x1_8000u32 + 40) / 2 + i) as u16)
            .collect();
        assert_eq!(line_words(&machine, 0x61), next);
        // The writes also went to the bus.
        assert_eq!(machine.writes_to(reg::BPL1PTH + 2).len(), 2);
    }
}

#[test]
fn move_to_dmacon_switches_bitplane_dma() {
    let mut machine = display_machine(0x1200);
    start(
        &mut machine,
        &[
            wait_line(0x70),
            mov(reg::DMACON, DMAF_BPLEN),
            wait_line(0x80),
            mov(reg::DMACON, DMAF_SETCLR | DMAF_BPLEN),
            END,
        ],
    );
    machine.run_frame();
    let mut lines: Vec<u16> = machine.writes_to(BPL1DAT).iter().map(|w| w.0).collect();
    lines.dedup();
    let expected: Vec<u16> = (0x2C..0x70).chain(0x80..0x12C).collect();
    assert_eq!(lines, expected);
    // The pointer stood still in between.
    let resumed: Vec<u16> = (0..20)
        .map(|i| ((0x1_0000u32 + 0x44 * 40) / 2 + i) as u16)
        .collect();
    assert_eq!(line_words(&machine, 0x80), resumed);
}

#[test]
fn move_to_cop1lc_changes_the_list_of_the_next_field() {
    // Chapter 2, "Using the Copper in Interlaced Mode": "you change the
    // contents of the COP1LC location register to point to the second list".
    let mut machine = Machine::pal();
    machine.memory.poke(
        0x3000,
        &list(&[
            mov(reg::COP1LCH, 0),
            mov(reg::COP1LCL, LIST as u16),
            mov(COLOR00, 0x0BBB),
            END,
        ]),
    );
    start(
        &mut machine,
        &[
            mov(reg::COP1LCH, 0),
            mov(reg::COP1LCL, 0x3000),
            mov(COLOR00, 0x0AAA),
            END,
        ],
    );
    let mut colours = Vec::new();
    for _ in 0..4 {
        machine.log.clear();
        machine.run_frame();
        colours.extend(machine.writes_to(COLOR00));
    }
    assert_eq!(
        colours,
        [
            (0, 10, 0x0AAA),
            (0, 10, 0x0BBB),
            (0, 10, 0x0AAA),
            (0, 10, 0x0BBB)
        ]
    );
}

/// Copper slots in the fetch area (`$38` to `$DB`) of line `$60` when the
/// Copper has work for every slot it can get.
fn busy_copper_slots(bplcon0: u16) -> Vec<u16> {
    let mut machine = display_machine(bplcon0);
    let mut program = vec![wait(0x60, 0x20)];
    program.extend(std::iter::repeat_n(mov(COLOR00, 0x0123), 60));
    program.push(END);
    start(&mut machine, &program);
    machine.run_to(0x61, 0);
    copper_slots(&machine)
        .into_iter()
        .filter(|&(v, h)| v == 0x60 && (0x38..0xDC).contains(&h))
        .map(|(_, h)| h)
        .collect()
}

#[test]
fn bitplane_dma_takes_slots_from_the_copper() {
    // Chapter 6: with four low-resolution planes or fewer the alternate
    // slots stay open; with six planes "bitplane DMA steals 50 percent of
    // the open slots"; four high-resolution planes lock out "the 68000 (as
    // well as the blitter or Copper) from any memory access during the
    // display".
    let four = busy_copper_slots(0x4200);
    assert_eq!(four.len(), 82, "every second slot from $38 to $DA");
    assert_eq!(four, (0x38..0xDC).step_by(2).collect::<Vec<u16>>());
    let five = busy_copper_slots(0x5200);
    assert_eq!(five.len(), 82 - 20);
    let six = busy_copper_slots(0x6200);
    assert_eq!(six.len(), 82 - 40);
    assert!(six.iter().all(|h| four.contains(h)));
    let hires_two = busy_copper_slots(0xA200);
    assert_eq!(hires_two.len(), 82);
    let hires_four = busy_copper_slots(0xC200);
    assert_eq!(
        hires_four,
        [0x38, 0x3A],
        "only before the fetch starts at $3C"
    );
}

#[test]
fn wait_inside_a_high_resolution_line_ends_after_the_fetch() {
    let mut machine = display_machine(0xC200);
    start(&mut machine, &[wait(0x60, 0x40), mov(COLOR00, 0x0123), END]);
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, 0x60);
    assert!(
        writes[0].1 >= 0xDC,
        "not before the last bitplane slot at $DB"
    );
    // PROVISIONAL: wake-up at $DC, the two words at $DE and $E0.
    assert_eq!(writes[0].1, 0xE0);
}

#[test]
fn wait_for_the_end_of_a_line() {
    // "Position $E2 is horizontal position 113 for the Copper and the last
    // real horizontal position available. This will force the Copper to the
    // next line before the next WAIT."
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            wait_line(0x20),
            mov(COLOR00, 1),
            [0x00E3, 0x80FE],
            mov(COLOR00, 2),
            END,
        ],
    );
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert_eq!(writes.len(), 2);
    assert_eq!((writes[0].0, writes[0].2), (0x20, 1));
    assert_eq!((writes[1].0, writes[1].2), (0x21, 2));
    assert!(writes[1].1 < 0x10, "early in the next line");
}

#[test]
fn wait_for_an_impossible_horizontal_position_ends_on_the_next_line() {
    // "You may be tempted to wait for horizontal position $FE (since it will
    // never happen), and put a smaller number into the vertical position
    // field. This will not lead to the desired result ... as soon as the
    // line number becomes higher than the entered number, the comparison
    // will evaluate to true and the wait will end."
    let mut machine = Machine::pal();
    start(&mut machine, &[[0x40FF, 0xFFFE], mov(COLOR00, 1), END]);
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, 0x41);
    assert_eq!(writes[0], (0x41, 4, 1), "PROVISIONAL: exact slot");
}

#[test]
fn lines_beyond_255() {
    // Chapter 2, "Vertical Beam Position": "WAIT for position (0,255). At
    // this point, the vertical counter appears to wrap to 0 because the
    // comparison works on the least significant bits of the vertical count.
    // WAIT for any horizontal position with vertical position 0 through 5,
    // covering the last 6 lines of the scan".
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[wait(255, 0xDE), wait_line(4), mov(COLOR00, 0x0260), END],
    );
    machine.run_frame();
    let writes = machine.writes_to(COLOR00);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, 260);
    assert_eq!(writes[0], (260, 4, 0x0260), "PROVISIONAL: exact slot");
    // Without the first WAIT the same instruction ends on line 4.
    let mut machine = Machine::pal();
    start(&mut machine, &[wait_line(4), mov(COLOR00, 0x0004), END]);
    machine.run_frame();
    assert_eq!(machine.writes_to(COLOR00), [(4, 4, 0x0004)]);
}

#[test]
fn a_copper_busy_over_the_end_of_line_255_is_on_line_256() {
    // "The WAIT instruction requires three memory cycles": the two words, and
    // one in which it wakes up if the position is there already. Moves carry
    // the Copper over the end of line 255 here, so that the second word of
    // the next WAIT falls on each of the last slots of the line and on the
    // first ones of line 256. Slot $E2 is the memory refresh's. A WAIT whose
    // third cycle comes on line 256, which "will appear as a zero in the
    // comparison", must not see the end of line 255.
    for (first, second_word) in [(0xCE, 0xDE), (0xD0, 0xE0), (0xD2, 0x00), (0xD4, 0x02)] {
        for (next, expected) in [
            // A line beyond 255.
            (wait_line(4), Some(260)),
            // A position at the end of line 255, gone by then.
            (wait(255, 0xDC), None),
        ] {
            let mut machine = Machine::pal();
            start(
                &mut machine,
                // Wake-up at `first`, six slots for the moves, and then the
                // two words of the WAIT.
                &[
                    wait(255, first),
                    mov(COLOR01, 1),
                    mov(COLOR01, 2),
                    mov(COLOR01, 3),
                    next,
                    mov(COLOR00, 0x0123),
                    END,
                ],
            );
            machine.run_frame();
            let slots: Vec<(u16, u16)> = copper_slots(&machine);
            let wake = slots.iter().position(|&s| s == (255, first)).unwrap();
            assert_eq!(slots[wake + 8].1, second_word, "wake-up at {first:X}");
            let lines: Vec<u16> = machine.writes_to(COLOR00).iter().map(|w| w.0).collect();
            if second_word == 0xDE {
                // The third cycle is still on line 255, where both are true.
                assert_eq!(lines, [256], "wake-up at {first:X}");
            } else {
                assert_eq!(lines, Vec::from_iter(expected), "wake-up at {first:X}");
            }
        }
    }
}

#[test]
fn comparison_enable_bits() {
    // "A Copper Loop Example": a WAIT with the vertical mask $0F waits for
    // the next line whose low four bits are all set; a MOVE to INTREQ is the
    // Copper interrupt.
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            [0x0F01, 0x8F00], // "Wait for VP=0xxx1111"
            mov(INTREQ, 0x8010),
            [0x00E3, 0x80FE], // "Wait for Horizontal $E2"
            [0x0F01, 0x8F00],
            mov(INTREQ, 0x8010),
            [0x00E3, 0x80FE],
            [0x0F01, 0x8F00],
            mov(INTREQ, 0x8010),
            END,
        ],
    );
    machine.run_frame();
    let lines: Vec<u16> = machine.writes_to(INTREQ).iter().map(|w| w.0).collect();
    assert_eq!(lines, [15, 31, 47]);
    assert!(machine.writes_to(INTREQ).iter().all(|w| w.2 == 0x8010));

    // "the highest order bit cannot be masked, so it will always appear in
    // the comparisons. When the Copper is waiting for $0F and the vertical
    // position is past 128 (hex $80), this test will always be true."
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[wait_line(0x90), [0x0F01, 0x8F00], mov(COLOR00, 1), END],
    );
    machine.run_frame();
    assert_eq!(machine.writes_to(COLOR00)[0].0, 0x90);
    // With the high bit in the position as well, the second loop of the
    // example: "Wait for VP=1xxx1111".
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[wait_line(0x90), [0x8F01, 0x8F00], mov(COLOR00, 1), END],
    );
    machine.run_frame();
    assert_eq!(machine.writes_to(COLOR00)[0].0, 0x9F);

    // The horizontal bits can be masked as well: position bits 7 to 1 are
    // compared only where the enable bit is set.
    let mut machine = Machine::pal();
    start(
        &mut machine,
        &[
            wait_line(0x30),
            [0x0081, 0x8080], // any line below 128, horizontal bit H8 set
            mov(COLOR00, 1),
            END,
        ],
    );
    machine.run_frame();
    let write = machine.writes_to(COLOR00)[0];
    assert_eq!(write.0, 0x30);
    assert!((0x80..0x90).contains(&write.1));
}

#[test]
fn blitter_finished_disable_bit() {
    // "Using the Copper with the Blitter": "When the BFD bit is a 0 ... The
    // Copper will WAIT until the beam counter comparison is true and the
    // blitter has finished."
    let program = |ir2: u16| [[0x2001, ir2], mov(COLOR00, 0x0111), END];
    // BFD = 0, blitter busy until line $30.
    let mut machine = Machine::pal();
    start(&mut machine, &program(0x7F00));
    machine.agnus.set_blitter_status(true, false);
    machine.run_to(0x30, 0x50);
    assert_eq!(machine.writes(), []);
    assert_eq!(machine.agnus.copper().state, CopperState::Waiting);
    machine.agnus.set_blitter_status(false, false);
    machine.run_frame();
    let writes = machine.writes();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, 0x30);
    assert_eq!(
        writes[0],
        (0x30, 0x54, COLOR00, 0x0111),
        "PROVISIONAL: exact slot"
    );
    // BFD = 1: "only the beam counter comparisons control the WAIT".
    let mut machine = Machine::pal();
    start(&mut machine, &program(0xFF00));
    machine.agnus.set_blitter_status(true, false);
    machine.run_frame();
    assert_eq!(machine.writes(), [(0x20, 4, COLOR00, 0x0111)]);
    // BFD = 0 with an idle blitter: as with BFD = 1.
    let mut machine = Machine::pal();
    start(&mut machine, &program(0x7F00));
    machine.run_frame();
    assert_eq!(machine.writes(), [(0x20, 4, COLOR00, 0x0111)]);

    // SKIP (Appendix A, COPINS): "the Blitter Finished flag must be true
    // (in addition to the rest of the bit comparisons) before the Copper can
    // exit from its wait state or skip over an instruction".
    let program = [
        wait_line(0x20),
        [0x1001, 0x7F01], // SKIP if at or beyond line $10, BFD = 0
        mov(COLOR00, 0x0111),
        mov(COLOR01, 0x0222),
        END,
    ];
    let mut machine = Machine::pal();
    start(&mut machine, &program);
    machine.agnus.set_blitter_status(true, false);
    machine.run_frame();
    assert_eq!(machine.writes().len(), 2, "blitter busy: not skipped");
    let mut machine = Machine::pal();
    start(&mut machine, &program);
    machine.run_frame();
    assert_eq!(machine.writes().len(), 1, "blitter finished: skipped");
}

#[test]
fn copper_in_ntsc_long_and_short_lines() {
    // "the copper sees alternating long and short lines". On a long line
    // position $E2 is not the last one, and the Copper can have it.
    let mut machine = Machine::new(VideoStandard::Ntsc, ChipSet::Ocs);
    let mut program = vec![wait(0x30, 0xD0)];
    program.extend(std::iter::repeat_n(mov(COLOR00, 1), 120));
    program.push(END);
    start(&mut machine, &program);
    machine.run_to(0x32, 0);
    let last_of_line = |v: u16| {
        copper_slots(&machine)
            .into_iter()
            .filter(|&(line, _)| line == v)
            .map(|(_, h)| h)
            .max()
            .unwrap()
    };
    let long = machine.log.iter().any(|r| r.v == 0x30 && r.h == 0xE3);
    assert_eq!(last_of_line(0x30), if long { 0xE2 } else { 0xE0 });
    assert_eq!(last_of_line(0x31), if long { 0xE0 } else { 0xE2 });
}
