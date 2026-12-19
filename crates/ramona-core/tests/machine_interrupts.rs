//! Interrupts from their source to the handler: the vertical blank, the
//! timers of the 8520s, the Copper, and the order and masking of the levels.

mod common;
mod machine_common;

use ramona_core::machine::Machine;

use common::asm::{addq, move_, move_to_sr, nop, rte, stop};
use common::{Ea, Sz};
use machine_common::{Asm, CIAA, CIAB, CUSTOM, SLOW, a500, cc, poke_words, reg, rom_image, run_to};

/// The vector number of the autovector of a level (UM Table 6-2... the
/// exception vector assignment: 25 to 31 are the level 1 to 7 autovectors).
const fn autovector(level: usize) -> usize {
    24 + level
}

/// A counter in slow memory.
const COUNTER: u32 = SLOW + 0x100;
/// Where a handler stores the beam position.
const POSITION: u32 = SLOW + 0x104;

/// The raster line in a stored VPOSR/VHPOSR long word.
fn line_of(position: u32) -> u32 {
    (position >> 8) & 0x1FF
}

/// The horizontal count in a stored VPOSR/VHPOSR long word.
fn h_of(position: u32) -> u32 {
    position & 0xFF
}

fn slow_long(machine: &Machine, address: u32) -> u32 {
    let at = (address - SLOW) as usize;
    u32::from_be_bytes(machine.slow_memory()[at..at + 4].try_into().unwrap())
}

/// Appends a main loop that sleeps with STOP between interrupts.
fn sleep_loop(asm: &mut Asm) {
    let top = asm.here();
    asm.put(stop(0x2000));
    asm.branch(cc::T, top);
}

#[test]
fn the_vertical_blank_interrupt_counts_fields_at_level_3() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC020);
    sleep_loop(&mut asm);
    let handler = asm.here();
    asm.put(move_(Sz::L, Ea::AbsL(CUSTOM + 4), Ea::AbsL(POSITION)));
    asm.put(addq(Sz::L, 1, Ea::AbsL(COUNTER)));
    asm.custom(reg::INTREQ, 0x0020);
    asm.put(rte());
    let rom = rom_image(machine_common::CODE, &[(autovector(3), handler)], &[&asm]);
    let mut machine = a500(rom);
    machine.run_frame();
    let start = slow_long(&machine, COUNTER);
    assert_eq!(start, 0);
    for frame in 1..=10 {
        machine.run_frame();
        // When a field has just begun, the handler for it has not run yet:
        // the count is that of the fields before.
        assert_eq!(slow_long(&machine, COUNTER), frame);
    }
    machine.run_clocks(1000);
    assert_eq!(slow_long(&machine, COUNTER), 11);
    // The handler runs at the very start of the field (HRM chapter 7: "at
    // line 0 (start of vertical blank)"), after the exception sequence.
    let position = slow_long(&machine, POSITION);
    assert_eq!(line_of(position), 0);
    assert!(
        (0x10..0x40).contains(&h_of(position)),
        "{:#X}",
        h_of(position)
    );
    // It ran at interrupt level 3 and the main program is back at level 0.
    assert_eq!(machine.cpu().interrupt_mask(), 0);
}

/// Builds a machine that starts timer A of an 8520 in one-shot mode with
/// `count` and counts the interrupts; returns it at the point where the
/// timer has just been started, with the handler's address.
fn timer_machine(cia: u32, level: usize, intena: u16, count: u16) -> (Machine, u32) {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC000 | intena);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.write_b(0x7F, cia + 0xD00); // interrupt mask: all off
    asm.write_b(0x81, cia + 0xD00); // timer A on
    asm.write_b(count as u8, cia + 0x400);
    asm.write_b((count >> 8) as u8, cia + 0x500);
    asm.write_b(0x19, cia + 0xE00); // load, one-shot, start
    let started = asm.here();
    asm.halt();
    let handler = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(cia + 0xD00), Ea::D(7))); // read ICR: clears it
    asm.put(addq(Sz::L, 1, Ea::AbsL(COUNTER)));
    asm.custom(reg::INTREQ, intena);
    asm.put(rte());
    let rom = rom_image(
        machine_common::CODE,
        &[(autovector(level), handler)],
        &[&asm],
    );
    let mut machine = a500(rom);
    run_to(&mut machine, started, 10_000);
    (machine, handler)
}

/// Clocks from the start of the timer to the moment the 8520 raises its
/// interrupt line (as seen between two instructions of ten clocks), and to
/// the first instruction of the handler.
fn timer_delay(cia: u32, level: usize, intena: u16, count: u16) -> (u64, u64) {
    let (mut machine, handler) = timer_machine(cia, level, intena, count);
    // The write to the control register ended four clocks ago: the
    // instruction ends with a fetch.
    let started = machine.clock() - 4;
    assert_eq!(started % 10, 0, "an 8520 cycle ends on the E clock");
    let irq = |machine: &Machine| {
        if cia == CIAA {
            machine.cia_a().irq()
        } else {
            machine.cia_b().irq()
        }
    };
    let mut raised = None;
    while machine.cpu().pc() != handler {
        machine.step_instruction();
        if raised.is_none() && irq(&machine) {
            raised = Some(machine.clock() - started);
        }
        assert!(machine.clock() - started < 2_000_000, "no interrupt");
    }
    assert_eq!(machine.cpu().interrupt_mask(), level as u8);
    let delay = machine.clock() - started;
    // It is taken once, and the main program goes on.
    machine.run_clocks(100_000);
    assert_eq!(slow_long(&machine, COUNTER), 1);
    assert_eq!(machine.cpu().interrupt_mask(), 0);
    assert!(!irq(&machine), "reading the ICR took the request back");
    (raised.expect("the line was raised"), delay)
}

#[test]
fn a_cia_a_timer_interrupts_at_level_2_after_its_count_of_e_clocks() {
    let short = timer_delay(CIAA, 2, 0x0008, 100);
    let long = timer_delay(CIAA, 2, 0x0008, 1100);
    let longer = timer_delay(CIAA, 2, 0x0008, 5100);
    // An E clock is ten clocks, and the main program is a loop of ten
    // clocks: the line goes up exactly that much later.
    assert_eq!(long.0 - short.0, 1000 * 10);
    assert_eq!(longer.0 - short.0, 5000 * 10);
    // The timer needs a few E clocks to start (HRM Appendix F), and the
    // line is seen at the end of an instruction.
    let start_up = short.0 - 100 * 10;
    assert!(start_up <= 50, "{start_up}");
    // The handler begins after the exception sequence: 44 clocks (UM Table
    // 8-14), with an acknowledge cycle that waits for the E clock and
    // three pushes onto a stack in slow memory, which wait for the chip
    // bus.
    for (raised, handler) in [short, long, longer] {
        let latency = handler - raised;
        assert!((44..=44 + 15 + 3 * 4).contains(&latency), "{latency}");
    }
}

#[test]
fn a_cia_b_timer_interrupts_at_level_6() {
    let short = timer_delay(CIAB, 6, 0x2000, 50);
    let long = timer_delay(CIAB, 6, 0x2000, 2050);
    assert_eq!(long.0 - short.0, 2000 * 10);
    assert!(long.1 - long.0 <= 44 + 15 + 3 * 4);
}

#[test]
fn a_cia_interrupt_that_intena_masks_stays_pending() {
    let (mut machine, handler) = timer_machine(CIAA, 2, 0x0000, 10);
    for _ in 0..1000 {
        machine.step_instruction();
        assert_ne!(machine.cpu().pc(), handler);
    }
    // The 8520 has its request up and Paula shows it in INTREQ, but PORTS
    // is not enabled.
    assert!(machine.cia_a().irq());
    assert_ne!(machine.paula().interrupts().intreq() & 0x0008, 0);
    assert_eq!(machine.paula().ipl(), 0);
}

#[test]
fn the_copper_interrupts_at_the_line_it_waits_for() {
    for line in [50u16, 100, 200] {
        let mut asm = Asm::new();
        asm.boot();
        asm.custom(reg::INTENA, 0x7FFF);
        asm.custom(reg::INTREQ, 0x7FFF);
        asm.custom(reg::INTENA, 0xC010);
        asm.custom_l(reg::COP1LCH, 0x400);
        asm.custom(reg::COPJMP1, 0);
        asm.custom(reg::DMACON, 0x8280);
        sleep_loop(&mut asm);
        let handler = asm.here();
        asm.put(move_(Sz::L, Ea::AbsL(CUSTOM + 4), Ea::AbsL(POSITION)));
        asm.put(addq(Sz::L, 1, Ea::AbsL(COUNTER)));
        asm.custom(reg::INTREQ, 0x0010);
        asm.put(rte());
        let rom = rom_image(machine_common::CODE, &[(autovector(3), handler)], &[&asm]);
        let mut machine = a500(rom);
        // WAIT for the line at horizontal position $20; MOVE #$8010,INTREQ;
        // end of list.
        poke_words(
            &mut machine,
            0x400,
            &[
                line << 8 | 0x21,
                0xFFFE,
                reg::INTREQ,
                0x8010,
                0xFFFF,
                0xFFFE,
            ],
        );
        for _ in 0..5 {
            machine.run_frame();
        }
        let count = slow_long(&machine, COUNTER);
        assert!((4..=5).contains(&count), "{count}");
        let position = slow_long(&machine, POSITION);
        assert_eq!(line_of(position), u32::from(line));
        // The Copper sets the request a few colour clocks after position
        // $20; the handler reads the position after the exception sequence.
        assert!(
            (0x30..0x60).contains(&h_of(position)),
            "{:#X}",
            h_of(position)
        );
    }
}

#[test]
fn interrupt_levels_are_served_from_the_highest_down_and_masked_by_intena_and_sr() {
    // Each handler writes its level to a log and clears its request.
    let mut asm = Asm::new();
    asm.boot();
    asm.put(common::asm::lea(Ea::AbsL(SLOW + 0x200), 5));
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    // Requests of all six levels, by software: EXTER, RBF, AUD0, VERTB,
    // PORTS, SOFT (HRM chapter 7, the table of interrupt priorities).
    asm.custom(
        reg::INTREQ,
        0x8000 | 0x2000 | 0x0800 | 0x0080 | 0x0020 | 0x0008 | 0x0004,
    );
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.put(nop());
    asm.put(nop());
    let nothing_yet = asm.here();
    // Enable all but level 4, without the master enable: still nothing.
    asm.custom(
        reg::INTENA,
        0x8000 | 0x2000 | 0x0800 | 0x0020 | 0x0008 | 0x0004,
    );
    asm.put(nop());
    asm.put(nop());
    let still_nothing = asm.here();
    asm.custom(reg::INTENA, 0xC000);
    asm.put(nop());
    asm.put(nop());
    asm.put(nop());
    asm.put(nop());
    // Level 4 now.
    asm.custom(reg::INTENA, 0x8080);
    asm.put(nop());
    asm.put(nop());
    // With the processor's mask at 3, of levels 2 and 5 only 5 gets in.
    asm.put(move_to_sr(Ea::Imm(0x2300)));
    asm.custom(reg::INTREQ, 0x8808);
    asm.put(nop());
    asm.put(nop());
    asm.put(move_(Sz::B, Ea::Imm(0xEE), Ea::Inc(5))); // a mark in the log
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.put(nop());
    asm.put(nop());
    let end = asm.here();
    asm.halt();
    let requests = [0x0004u16, 0x0008, 0x0020, 0x0080, 0x0800, 0x2000];
    let mut vectors = Vec::new();
    for (level, request) in (1..=6usize).zip(requests) {
        vectors.push((autovector(level), asm.here()));
        asm.put(move_(Sz::B, Ea::Imm(level as u32), Ea::Inc(5)));
        asm.custom(reg::INTREQ, request);
        asm.put(rte());
    }
    let rom = rom_image(machine_common::CODE, &vectors, &[&asm]);
    let mut machine = a500(rom);
    run_to(&mut machine, nothing_yet, 10_000);
    assert_eq!(machine.cpu().a(5), SLOW + 0x200);
    assert_eq!(machine.paula().interrupts().intreq(), 0x28AC);
    run_to(&mut machine, still_nothing, 100);
    assert_eq!(machine.cpu().a(5), SLOW + 0x200);
    run_to(&mut machine, end, 10_000);
    let log = &machine.slow_memory()[0x200..0x209];
    assert_eq!(log, &[6, 5, 3, 2, 1, 4, 5, 0xEE, 2]);
    assert_eq!(machine.paula().interrupts().intreq(), 0);
}

#[test]
fn the_tod_counters_count_fields_and_lines() {
    let mut asm = Asm::new();
    // Writing the low byte last starts the counter (HRM Appendix F, "Time
    // of Day Clock").
    for cia in [CIAA, CIAB] {
        asm.write_b(0, cia + 0xA00);
        asm.write_b(0, cia + 0x900);
        asm.write_b(0, cia + 0x800);
    }
    asm.halt();
    let mut machine = a500(machine_common::rom_of(&asm));
    machine.run_frame();
    let tod = |machine: &Machine, cia: u32| {
        let chip = if cia == CIAA {
            machine.cia_a()
        } else {
            machine.cia_b()
        };
        u32::from(chip.peek(10)) << 16 | u32::from(chip.peek(9)) << 8 | u32::from(chip.peek(8))
    };
    let fields = tod(&machine, CIAA);
    let lines = tod(&machine, CIAB);
    for _ in 0..7 {
        machine.run_frame();
    }
    // CIA-A counts vertical sync pulses, CIA-B horizontal ones (HRM
    // Appendix F): seven fields of 312 lines.
    assert_eq!(tod(&machine, CIAA) - fields, 7);
    assert_eq!(tod(&machine, CIAB) - lines, 7 * 312);
}
