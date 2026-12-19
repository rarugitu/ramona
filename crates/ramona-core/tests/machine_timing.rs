//! How long things take in the machine: bus cycles in ROM, on the chip bus
//! and to the 8520s, and who gets which slot of the chip bus.

mod common;
mod machine_common;

use ramona_core::agnus::Slot;
use ramona_core::machine::{ChipBusEvent, ChipBusUser, Machine};

use common::asm::{jmp, lea, move_, moveq, nop, tst};
use common::{Ea, Sz};
use machine_common::{Asm, CIAA, CUSTOM, ROM, SLOW, a500_with, peek_chip, poke_words, reg, run_to};

/// The processor's events of a log.
fn processor(log: &[ChipBusEvent]) -> Vec<ChipBusEvent> {
    log.iter()
        .copied()
        .filter(|event| event.user == ChipBusUser::Processor)
        .collect()
}

/// The events of the first whole field in a log: from the first event
/// after the line number falls to the last before it falls again.
fn one_field(log: &[ChipBusEvent]) -> &[ChipBusEvent] {
    let mut starts = (1..log.len()).filter(|&i| log[i].line < log[i - 1].line);
    let first = starts.next().expect("a first field start");
    let second = starts.next().expect("a second field start");
    &log[first..second]
}

#[test]
fn a_program_in_rom_takes_exactly_the_clocks_of_the_manuals_tables() {
    // MOVEQ 4; ten times NOP 4; DBRA 10 when it branches, 14 when it does
    // not (UM Tables 8-4, 8-9 and 8-11).
    let mut asm = Asm::new();
    asm.put(moveq(9, 0));
    let top = asm.here();
    asm.put(nop());
    asm.dbra(0, top);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.record_chip_bus(true);
    let start = machine.clock();
    let mut total = 0u64;
    while machine.cpu().pc() != end {
        total += u64::from(machine.step_instruction());
    }
    assert_eq!(total, 4 + 10 * 4 + 9 * 10 + 14);
    assert_eq!(machine.clock() - start, total);
    assert_eq!(machine.colour_clocks(), machine.clock() / 2);
    assert_eq!(machine.instructions(), 21);
    assert!(
        machine.chip_bus_log().is_empty(),
        "ROM is not on the chip bus"
    );
    // And for a long time: 100,000 times BRA.S * is a million clocks.
    let start = machine.clock();
    for _ in 0..100_000 {
        machine.step_instruction();
    }
    assert_eq!(machine.clock() - start, 1_000_000);
    assert_eq!(machine.colour_clocks(), machine.clock() / 2);
}

#[test]
fn time_is_the_same_at_any_granularity() {
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    assert_eq!(machine.clock_hz(), 7_093_790);
    let ran = machine.run_clocks(1_000);
    assert_eq!(ran, 1_000);
    // A PAL field is 312 lines of 227 colour clocks.
    machine.run_frame();
    let start = machine.clock();
    let frames = machine.frames();
    machine.run_frame();
    let field = machine.clock() - start;
    assert_eq!(machine.frames(), frames + 1);
    // BRA.S * is ten clocks long, so the field ends within one of them.
    assert!(field.abs_diff(312 * 227 * 2) < 10, "{field}");
    for _ in 0..49 {
        machine.run_frame();
    }
    let fifty = machine.clock() - start;
    assert!(fifty.abs_diff(50 * 312 * 227 * 2) < 10, "{fifty}");
}

#[test]
fn rom_cia_and_unmapped_cycles_are_not_on_the_chip_bus_and_the_rest_is() {
    let mut asm = Asm::new();
    asm.put(tst(Sz::W, Ea::AbsL(ROM)));
    asm.put(tst(Sz::W, Ea::AbsL(0x20_0000)));
    asm.put(tst(Sz::B, Ea::AbsL(CIAA)));
    asm.put(tst(Sz::W, Ea::AbsL(0))); // the ROM through the overlay
    let first = asm.here();
    asm.put(tst(Sz::W, Ea::AbsL(SLOW)));
    asm.put(tst(Sz::W, Ea::AbsL(CUSTOM + u32::from(reg::VHPOSR))));
    asm.put(move_(
        Sz::W,
        Ea::D(0),
        Ea::AbsL(CUSTOM + u32::from(reg::COLOR00)),
    ));
    asm.write_b(0x03, CIAA + 0x200);
    asm.write_b(0x02, CIAA);
    asm.put(tst(Sz::W, Ea::AbsL(0))); // now Chip memory
    asm.put(move_(Sz::B, Ea::D(0), Ea::AbsL(0x7_FFFF)));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.record_chip_bus(true);
    let start = machine.clock();
    run_to(&mut machine, first, 100);
    assert!(machine.chip_bus_log().is_empty());
    // TST xxx.L is 16 clocks (UM Table 8-7 with 8-1); the cycle to the
    // 8520 is 10 to 19 instead of 4.
    let elapsed = machine.clock() - start;
    assert!((3 * 16 + 22..=3 * 16 + 31).contains(&elapsed), "{elapsed}");
    run_to(&mut machine, end, 100);
    let log = machine.chip_bus_log();
    let addresses: Vec<(u32, bool)> = log.iter().map(|e| (e.address, e.write)).collect();
    assert_eq!(
        addresses,
        [
            (SLOW, false),
            (CUSTOM + 6, false),
            (CUSTOM + 0x180, true),
            (0, false),
            (0x7_FFFF, true)
        ]
    );
    assert!(log.iter().all(|e| e.user == ChipBusUser::Processor));
}

#[test]
fn a_chip_bus_cycle_ends_with_an_even_slot() {
    // TST.W of slow memory, with one to four NOPs between, on a machine
    // with all DMA off: the cycle waits for an even position at most.
    let mut asm = Asm::new();
    let mut steps = Vec::new();
    for round in 0..64 {
        for _ in 0..round % 4 {
            asm.put(nop());
        }
        steps.push(asm.here());
        asm.put(tst(Sz::W, Ea::AbsL(SLOW + 2 * round)));
    }
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.record_chip_bus(true);
    let mut durations = [0u32; 2];
    for &at in &steps {
        run_to(&mut machine, at, 10);
        machine.clear_chip_bus_log();
        let before = machine.clock();
        let clocks = u64::from(machine.step_instruction());
        let log = machine.chip_bus_log();
        assert_eq!(log.len(), 1);
        let event = log[0];
        assert_eq!(event.h % 2, 0, "even position");
        assert_eq!(event.slot, Slot::Free);
        // The data cycle is the third of the four bus cycles of TST xxx.L:
        // two fetches of four clocks come before it and one after.
        let begin = before + 8;
        let end = 2 * (event.cck + 1);
        assert_eq!(machine.clock(), end + 4);
        assert_eq!(clocks, 12 + (end - begin));
        // It was offered the first colour clock that began two clocks or
        // more after its start, and waited at most for the next.
        assert_eq!(2 * (event.cck - u64::from(event.waited)), begin + 2);
        match end - begin {
            4 => durations[0] += 1,
            6 => durations[1] += 1,
            other => panic!("a cycle of {other} clocks"),
        }
    }
    assert!(durations[0] > 0 && durations[1] > 0, "{durations:?}");
}

/// A machine that runs MOVE.W (A0),D0 for ever in Chip memory, with
/// `planes` low-resolution bit-planes on and the normal display window.
/// Every bus cycle of that instruction is on the chip bus and it has no
/// other time, so the processor takes every slot it can get.
fn sled(planes: u16, copper: Option<&[u16]>) -> Machine {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(reg::DDFSTRT, 0x0038);
    asm.custom(reg::DDFSTOP, 0x00D0);
    asm.custom(reg::BPLCON0, planes << 12 | 0x0200);
    let mut dmacon = 0x8300;
    if copper.is_some() {
        asm.custom_l(reg::COP1LCH, 0x400);
        dmacon |= 0x0080;
    }
    asm.custom(reg::DMACON, dmacon);
    asm.put(lea(Ea::AbsL(0x200), 0));
    asm.put(jmp(Ea::AbsL(0x1_0000)));
    let mut machine = a500_with(&asm);
    if let Some(list) = copper {
        poke_words(&mut machine, 0x400, list);
    }
    let code = vec![0x3010u16; 0x3_0000 / 2];
    poke_words(&mut machine, 0x1_0000, &code);
    machine
}

/// The processor's chip bus cycles in one whole field of a sled.
fn sled_field(machine: &mut Machine) -> Vec<ChipBusEvent> {
    machine.run_frame();
    machine.record_chip_bus(true);
    machine.run_frame();
    machine.run_frame();
    machine.run_frame();
    processor(one_field(machine.chip_bus_log()))
}

/// Even positions of a line that no fixed channel has: 114 even positions,
/// of which the last, $E2, is a memory refresh slot (HRM Figure 6-9).
const FREE_EVEN_SLOTS_PER_LINE: usize = 113;

#[test]
fn the_processor_gets_only_free_even_slots() {
    for planes in [0, 4, 6] {
        let mut machine = sled(planes, None);
        let field = sled_field(&mut machine);
        assert!(!field.is_empty());
        let mut last = None;
        for event in &field {
            assert_eq!(event.h % 2, 0, "{event:?}");
            assert_eq!(event.slot, Slot::Free, "{event:?}");
            assert_ne!(event.h, 0xE2, "the refresh slot: {event:?}");
            assert!(event.h <= 0xE0);
            assert!(last < Some(event.cck), "one cycle per colour clock");
            last = Some(event.cck);
            // Six low-resolution planes: in the lines of the display
            // window and from the data fetch start to the end of the last
            // fetch, planes 6 and 5 are fetched in the third and seventh
            // colour clock of every eight (HRM Figure 6-9, and chapter 6:
            // "the 68000 ... loses half of its cycles").
            let display_line = (0x2C..0x12C).contains(&event.line);
            let fetching = (0x38..0xD8).contains(&event.h);
            if planes == 6 && display_line && fetching {
                assert!(matches!((event.h - 0x38) % 8, 0 | 4), "{event:?}");
            }
        }
    }
}

#[test]
fn six_planes_cost_the_processor_what_the_slot_chart_says() {
    let free = 312 * FREE_EVEN_SLOTS_PER_LINE;
    let none = sled_field(&mut sled(0, None)).len();
    let four = sled_field(&mut sled(4, None)).len();
    let five = sled_field(&mut sled(5, None)).len();
    let six = sled_field(&mut sled(6, None)).len();
    // Up to four planes are fetched in odd positions and cost nothing.
    assert_eq!(none, free);
    assert_eq!(four, free);
    // 256 lines, 20 fetches of 16 pixels in each: the fifth plane takes one
    // even slot per fetch, the sixth another.
    assert_eq!(five, free - 256 * 20);
    assert_eq!(six, free - 256 * 20 * 2);
}

#[test]
fn the_copper_takes_its_slots_before_the_processor() {
    // 100 MOVEs to COLOR00 and the end of the list: 202 words, each
    // fetched in an even slot that the processor would have had.
    let mut list = Vec::new();
    for colour in 0..100 {
        list.extend([reg::COLOR00, colour]);
    }
    list.extend([0xFFFF, 0xFFFE]);
    let mut machine = sled(0, Some(&list));
    let field = sled_field(&mut machine);
    assert_eq!(field.len(), 312 * FREE_EVEN_SLOTS_PER_LINE - 202);
    assert!(field.iter().all(|event| event.slot == Slot::Free));
}

#[test]
fn a_cycle_to_an_8520_waits_for_the_e_clock() {
    // MOVE.B $BFE001,D0 with zero to nine NOPs in front. The cycle to the
    // chip ends on an edge of the E clock, every ten clocks, and takes ten
    // clocks at least.
    let mut asm = Asm::new();
    let mut steps = Vec::new();
    for round in 0..40 {
        for _ in 0..round % 10 {
            asm.put(nop());
        }
        steps.push(asm.here());
        asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(0)));
    }
    asm.halt();
    let mut machine = a500_with(&asm);
    let mut seen = [false; 20];
    for &at in &steps {
        run_to(&mut machine, at, 20);
        let before = machine.clock();
        let clocks = machine.step_instruction();
        // Two fetches, the cycle to the 8520, one fetch.
        let cycle = clocks - 12;
        assert!((10..=19).contains(&cycle), "{cycle}");
        let end = before + 8 + u64::from(cycle);
        assert_eq!(end % 10, 0, "the 8520s count at multiples of ten clocks");
        seen[cycle as usize] = true;
    }
    // All times are even here, so the even lengths occur, and all of them.
    for cycle in [10, 12, 14, 16, 18] {
        assert!(seen[cycle], "no cycle of {cycle} clocks");
    }
}

/// Starts a blit of `rows` rows of 16 words that copies A to D with all
/// four channels on (BLTCON0 = $0FF0: every cycle of the blit but one is a
/// bus cycle, HRM Table 6-2), then reads slow memory 400 times. Returns the
/// machine at the end of that with its log, and the address after the
/// write to BLTSIZE.
fn blit_and_read(nasty: bool, rows: u16) -> (Machine, u32) {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::BLTCON0, 0x0FF0);
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTAPTH, 0x1000);
    asm.custom_l(reg::BLTBPTH, 0x2000);
    asm.custom_l(reg::BLTCPTH, 0x3000);
    asm.custom_l(reg::BLTDPTH, 0x4000);
    for modulo in [reg::BLTAMOD, reg::BLTBMOD, reg::BLTCMOD, reg::BLTDMOD] {
        asm.custom(modulo, 0);
    }
    asm.custom(reg::DMACON, if nasty { 0x8640 } else { 0x8240 });
    asm.custom(reg::BLTSIZE, rows << 6 | 16);
    let started = asm.here();
    for _ in 0..400 {
        asm.put(tst(Sz::W, Ea::AbsL(SLOW)));
    }
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    let source: Vec<u16> = (0..16 * rows).map(|n| 0xA000 | n).collect();
    poke_words(&mut machine, 0x1000, &source);
    run_to(&mut machine, started - 8, 10_000);
    machine.record_chip_bus(true);
    run_to(&mut machine, end, 10_000);
    (machine, started)
}

#[test]
fn a_nasty_blit_keeps_the_processor_off_the_chip_bus() {
    let rows = 8;
    let (machine, _) = blit_and_read(true, rows);
    let log = machine.chip_bus_log();
    let blitter: Vec<_> = log
        .iter()
        .filter(|e| e.user == ChipBusUser::Blitter)
        .collect();
    // Four bus cycles per word: A, B, C and D.
    assert_eq!(blitter.len(), usize::from(rows) * 16 * 4);
    let first = blitter[0].cck;
    let last = blitter[blitter.len() - 1].cck;
    // The blitter uses even and odd slots alike, and only free ones.
    assert!(blitter.iter().any(|e| e.h % 2 == 0));
    assert!(blitter.iter().any(|e| e.h % 2 == 1));
    assert!(blitter.iter().all(|e| e.slot == Slot::Free));
    // The write to BLTSIZE is the first event; the processor's next cycle
    // on the chip bus comes when the blit is over, but for the one cycle
    // in which the blitter does not use the bus.
    assert_eq!(log[0].address, CUSTOM + u32::from(reg::BLTSIZE));
    let during: Vec<_> = processor(log)
        .into_iter()
        .filter(|e| e.cck > first && e.cck < last)
        .collect();
    assert!(during.len() <= 1, "{during:?}");
    let after = processor(log).into_iter().filter(|e| e.cck > last).count();
    assert!(after >= 398);
    // The blit used nearly every colour clock: four refresh slots a line
    // are all it had to leave out.
    let span = (last - first + 1) as usize;
    assert!(span <= blitter.len() + blitter.len() / 50 + 8, "{span}");
    // No colour clock has two users.
    for pair in log.windows(2) {
        assert!(pair[0].cck < pair[1].cck);
    }
    // The copy is right.
    for n in 0..16 * u32::from(rows) {
        assert_eq!(peek_chip(&machine, 0x4000 + 2 * n), 0xA000 | n as u16);
    }
}

#[test]
fn a_blit_that_is_not_nasty_yields_after_three_missed_cycles() {
    let rows = 32;
    let (nasty, _) = blit_and_read(true, rows);
    let (machine, _) = blit_and_read(false, rows);
    let log = machine.chip_bus_log();
    let blitter: Vec<_> = log
        .iter()
        .filter(|e| e.user == ChipBusUser::Blitter)
        .collect();
    assert_eq!(blitter.len(), usize::from(rows) * 16 * 4);
    let first = blitter[0].cck;
    let last = blitter[blitter.len() - 1].cck;
    let during: Vec<_> = processor(log)
        .into_iter()
        .filter(|e| e.cck > first && e.cck < last)
        .collect();
    assert!(during.len() > 150, "{}", during.len());
    for event in &during {
        assert_eq!(event.h % 2, 0);
        // Three colour clocks missed, and one more if the fourth is odd;
        // a refresh slot in between adds to it.
        assert!((3..=6).contains(&event.waited), "{event:?}");
    }
    assert!(during.iter().filter(|e| e.waited <= 4).count() * 10 > during.len() * 9);
    for pair in log.windows(2) {
        assert!(pair[0].cck < pair[1].cck);
    }
    // Every slot the processor got made the blit one colour clock longer.
    let nasty_log = nasty.chip_bus_log();
    let nasty_blit: Vec<_> = nasty_log
        .iter()
        .filter(|e| e.user == ChipBusUser::Blitter)
        .collect();
    let nasty_span = nasty_blit[nasty_blit.len() - 1].cck - nasty_blit[0].cck;
    let span = last - first;
    assert!(
        span.abs_diff(nasty_span + during.len() as u64) <= 8,
        "{span} {nasty_span}"
    );
    // The copy is right all the same.
    for n in 0..16 * u32::from(rows) {
        assert_eq!(peek_chip(&machine, 0x4000 + 2 * n), 0xA000 | n as u16);
    }
}

#[test]
fn the_blitter_reports_busy_and_interrupts_when_done() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::BLTCON0, 0x09F0); // A to D
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTAPTH, 0x1000);
    asm.custom_l(reg::BLTDPTH, 0x4000);
    asm.custom(reg::BLTAMOD, 0);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::DMACON, 0x8240);
    asm.custom(reg::BLTSIZE, 4 << 6 | 8);
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::DMACONR)),
        Ea::D(0),
    ));
    // The manual's wait loop: BTST #14-8,DMACONR; BNE.
    let wait = asm.here();
    asm.put(common::asm::bit_static(
        common::asm::BTST,
        6,
        Ea::AbsL(CUSTOM + u32::from(reg::DMACONR)),
    ));
    asm.branch(machine_common::cc::NE, wait);
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::DMACONR)),
        Ea::D(1),
    ));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::INTREQR)),
        Ea::D(2),
    ));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    let source: Vec<u16> = (0..32).map(|n| 0x5000 | n).collect();
    poke_words(&mut machine, 0x1000, &source);
    run_to(&mut machine, end, 100_000);
    assert_ne!(machine.cpu().d(0) & 0x4000, 0, "busy right after BLTSIZE");
    assert_eq!(machine.cpu().d(1) & 0x4000, 0);
    assert_ne!(machine.cpu().d(2) & 0x0040, 0, "the BLIT interrupt request");
    assert!(!machine.blitter().busy());
    for n in 0..32 {
        assert_eq!(peek_chip(&machine, 0x4000 + 2 * n), 0x5000 | n as u16);
    }
}

#[test]
fn a_blit_waits_while_blitter_dma_is_off() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::BLTCON0, 0x01FF); // D only, all ones
    asm.custom(reg::BLTCON1, 0);
    asm.custom_l(reg::BLTDPTH, 0x4000);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(reg::DMACON, 0x0240);
    asm.custom(reg::BLTSIZE, 1 << 6 | 4);
    for _ in 0..100 {
        asm.put(nop());
    }
    let off = asm.here();
    asm.custom(reg::DMACON, 0x8240);
    for _ in 0..100 {
        asm.put(nop());
    }
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, off, 10_000);
    assert!(machine.blitter().busy());
    assert_eq!(peek_chip(&machine, 0x4000), 0);
    run_to(&mut machine, end, 10_000);
    assert!(!machine.blitter().busy());
    for n in 0..4 {
        assert_eq!(peek_chip(&machine, 0x4000 + 2 * n), 0xFFFF);
    }
}

#[test]
fn a_copper_that_never_waits_cannot_hang_the_machine() {
    // A Copper list that jumps to itself takes every even slot. The
    // manual gives the processor no way in; the machine lets a cycle
    // through after a field's worth of waiting, so that it stays usable.
    let mut asm = Asm::new();
    asm.boot();
    asm.custom_l(reg::COP1LCH, 0x400);
    asm.custom(reg::COPJMP1, 0);
    asm.custom(reg::DMACON, 0x8280);
    for _ in 0..8 {
        asm.put(nop());
    }
    let read = asm.here();
    asm.put(tst(Sz::W, Ea::AbsL(SLOW)));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    poke_words(
        &mut machine,
        0x400,
        &[reg::COLOR00, 0x0123, reg::COPJMP1, 0],
    );
    run_to(&mut machine, read, 10_000);
    machine.record_chip_bus(true);
    let clocks = u64::from(machine.step_instruction());
    assert_eq!(machine.cpu().pc(), end);
    let limit = u64::from(ramona_core::machine::CHIP_BUS_WAIT_LIMIT_CCKS);
    assert!(clocks >= 2 * limit && clocks < 2 * limit + 32, "{clocks}");
    // That cycle was not a regular one and is not in the record.
    assert!(machine.chip_bus_log().is_empty());
    // Frames still end.
    let frames = machine.frames();
    machine.run_frame();
    machine.run_frame();
    assert_eq!(machine.frames(), frames + 2);
}
