//! `advance(n)` against n calls of `tick()`, the look-ahead, and robustness
//! against arbitrary register accesses.
//!
//! These are property tests over random programs: sequences of register
//! writes and reads, input changes and stretches of time, generated with a
//! small deterministic generator so that every run tests the same cases.

mod cia_common;

use cia_common::Rng;
use ramona_core::cia::{Cia, PortOutput, cr, reg};

/// Everything the machine can observe of a chip without changing it.
#[derive(Debug, PartialEq, Eq)]
struct Observed {
    registers: [u8; 16],
    port_a: PortOutput,
    port_b: PortOutput,
    sp: bool,
    cnt: bool,
    pc: bool,
    irq: bool,
}

fn observe(cia: &Cia) -> Observed {
    let mut registers = [0; 16];
    for (index, value) in registers.iter_mut().enumerate() {
        *value = cia.peek(index as u8);
    }
    Observed {
        registers,
        port_a: cia.port_a_output(),
        port_b: cia.port_b_output(),
        sp: cia.sp_output(),
        cnt: cia.cnt_output(),
        pc: cia.pc_output(),
        irq: cia.irq(),
    }
}

/// What is observed apart from the four timer counter registers.
fn observe_without_counters(cia: &Cia) -> Observed {
    let mut observed = observe(cia);
    for register in reg::TALO..=reg::TBHI {
        observed.registers[usize::from(register)] = 0;
    }
    observed
}

/// A value for a register write, chosen so that interesting states are
/// common: short timer periods, timers that run, every mode.
fn value_for(rng: &mut Rng, register: u8) -> u8 {
    match register & 0x0F {
        reg::TALO | reg::TBLO => match rng.below(4) {
            0 => 0,
            1 => rng.below(4) as u8,
            2 => rng.below(40) as u8,
            _ => rng.byte(),
        },
        reg::TAHI | reg::TBHI => match rng.below(8) {
            0 => rng.below(3) as u8,
            1 => rng.byte(),
            _ => 0,
        },
        reg::CRA | reg::CRB => {
            let value = rng.byte();
            // Started more often than not.
            if rng.below(3) == 0 {
                value
            } else {
                value | cr::START
            }
        }
        _ => rng.byte(),
    }
}

/// One step of a random program that is not a stretch of time, applied to
/// both chips alike.
fn random_access(rng: &mut Rng, chips: [&mut Cia; 2]) {
    let kind = rng.below(100);
    let register = rng.below(16) as u8;
    let value = value_for(rng, register);
    let level = rng.flag();
    let [first, second] = chips;
    let mut results = Vec::new();
    for cia in [first, second] {
        match kind {
            0..=44 => cia.write(register, value),
            45..=59 => results.push(cia.read(register)),
            60..=71 => cia.set_cnt(level),
            72..=77 => cia.set_sp(level),
            78..=83 => cia.pulse_tod(),
            84..=87 => cia.pulse_flag(),
            88..=92 => cia.set_port_a_inputs(value),
            93..=97 => cia.set_port_b_inputs(value),
            98 => cia.write(reg::SDR, value),
            _ => cia.reset(),
        }
    }
    if let [a, b] = results[..] {
        assert_eq!(a, b, "read of register {register}");
    }
}

/// Puts both chips into the same random state with both timers set up, so
/// that a program starts in the middle of things: short periods, timers
/// mostly running, any mode, some interrupts enabled, perhaps a byte to
/// send.
fn random_setup(rng: &mut Rng, chips: [&mut Cia; 2]) {
    let mut writes = Vec::new();
    for register in [reg::TALO, reg::TAHI, reg::TBLO, reg::TBHI] {
        writes.push((register, value_for(rng, register)));
    }
    writes.push((reg::ICR, rng.byte()));
    writes.push((reg::DDRB, rng.byte()));
    writes.push((reg::CRB, value_for(rng, reg::CRB) | cr::LOAD));
    writes.push((reg::CRA, value_for(rng, reg::CRA) | cr::LOAD));
    writes.push((reg::SDR, rng.byte()));
    for cia in chips {
        for (register, value) in &writes {
            cia.write(*register, *value);
        }
    }
}

/// A chip after a random setup (three times out of four) and `accesses`
/// random accesses.
fn random_chip(rng: &mut Rng, accesses: u32) -> Cia {
    let mut cia = Cia::new();
    let mut twin = Cia::new();
    if rng.below(4) != 0 {
        random_setup(rng, [&mut cia, &mut twin]);
    }
    for _ in 0..accesses {
        if rng.below(5) == 0 {
            let cycles = random_cycles(rng);
            cia.advance(cycles);
            twin.advance(cycles);
        } else {
            random_access(rng, [&mut cia, &mut twin]);
        }
    }
    assert_eq!(cia, twin);
    cia
}

/// The length of a stretch of time: mostly short, sometimes long enough to
/// cross many underflows.
fn random_cycles(rng: &mut Rng) -> u32 {
    match rng.below(10) {
        0 => 0,
        1 => 1,
        2..=5 => rng.below(20),
        6..=8 => rng.below(600),
        _ => rng.below(20_000),
    }
}

#[test]
fn advance_gives_the_same_state_as_single_ticks_for_random_programs() {
    let mut rng = Rng::new(0x8520);
    let mut stretches = 0u32;
    for case in 0..4000 {
        let mut fast = Cia::new();
        let mut slow = Cia::new();
        if case % 4 != 0 {
            random_setup(&mut rng, [&mut fast, &mut slow]);
        }
        for step in 0..50 {
            if rng.below(4) == 0 {
                let cycles = random_cycles(&mut rng);
                fast.advance(cycles);
                for _ in 0..cycles {
                    slow.tick();
                }
                stretches += 1;
            } else {
                random_access(&mut rng, [&mut fast, &mut slow]);
            }
            assert_eq!(fast, slow, "case {case}, step {step}");
            assert_eq!(observe(&fast), observe(&slow), "case {case}, step {step}");
        }
    }
    // The test is only worth something if it compared many stretches.
    assert!(stretches > 40_000, "{stretches}");
}

#[test]
fn advance_in_two_parts_equals_advance_in_one() {
    let mut rng = Rng::new(0x1985);
    for case in 0..3000 {
        let mut whole = random_chip(&mut rng, 30);
        let mut parts = whole.clone();
        let first = random_cycles(&mut rng);
        let second = random_cycles(&mut rng);
        whole.advance(first + second);
        parts.advance(first);
        parts.advance(second);
        assert_eq!(whole, parts, "case {case}: {first} + {second}");
    }
}

#[test]
fn advance_of_zero_cycles_changes_nothing() {
    let mut rng = Rng::new(3);
    let mut cia = Cia::new();
    for _ in 0..2000 {
        let mut twin = cia.clone();
        random_access(&mut rng, [&mut cia, &mut twin]);
        let before = cia.clone();
        cia.advance(0);
        assert_eq!(cia, before);
    }
}

#[test]
fn nothing_observable_changes_before_the_cycle_that_cycles_until_event_names() {
    let mut rng = Rng::new(0xC1A);
    let mut finite = 0u32;
    let mut forever = 0u32;
    for case in 0..4000 {
        let accesses = rng.below(40);
        let mut cia = random_chip(&mut rng, accesses);
        match cia.cycles_until_event() {
            None => {
                // The clock changes nothing at all.
                let before = cia.clone();
                for _ in 0..50 {
                    cia.tick();
                    assert_eq!(cia, before, "case {case}");
                }
                forever += 1;
            }
            Some(cycles) => {
                assert!(cycles >= 1, "case {case}");
                // Up to the cycle before the event only the timer counters
                // move, and they move by one per cycle.
                let before = observe_without_counters(&cia);
                let counters = [cia_common::timer_a(&cia), cia_common::timer_b(&cia)];
                for _ in 1..cycles {
                    cia.tick();
                    assert_eq!(observe_without_counters(&cia), before, "case {case}");
                }
                for (was, is) in counters
                    .into_iter()
                    .zip([cia_common::timer_a(&cia), cia_common::timer_b(&cia)])
                {
                    let moved = u32::from(was - is);
                    assert!(moved == 0 || moved == cycles - 1, "case {case}");
                }
                finite += 1;
            }
        }
    }
    assert!(finite > 500, "{finite}");
    assert!(forever > 500, "{forever}");
}

#[test]
fn the_cycle_that_cycles_until_event_names_is_not_later_than_any_change() {
    // The other direction: whenever a tick changes something that can be
    // observed apart from the counters, the look-ahead before that tick
    // said 1.
    let mut rng = Rng::new(0xE);
    let mut events = 0u32;
    for _ in 0..1500 {
        let mut cia = random_chip(&mut rng, 10);
        for _ in 0..200 {
            // Reading the interrupt data register now and then keeps later
            // underflows visible in it.
            if rng.below(3) == 0 {
                cia.read(reg::ICR);
            }
            let ahead = cia.cycles_until_event();
            let before = observe_without_counters(&cia);
            cia.tick();
            if observe_without_counters(&cia) != before {
                assert_eq!(ahead, Some(1));
                events += 1;
            }
        }
    }
    assert!(events > 10_000, "{events}");
}

#[test]
fn advance_handles_the_largest_cycle_count() {
    // Nothing clocked: returns at once.
    let mut cia = Cia::new();
    cia.advance(u32::MAX);
    assert_eq!(cia, Cia::new());

    // A timer with the longest period: 65536 cycles each, 65535 underflows
    // and 65535 cycles into the next period.
    let mut cia = Cia::new();
    cia.write(reg::CRA, cr::START | cr::LOAD);
    cia.advance(u32::MAX);
    assert_eq!(cia_common::timer_a(&cia), 0);
    let mut twin = cia.clone();
    twin.tick();
    assert_eq!(cia_common::timer_a(&twin), 0xFFFF);
}

#[test]
fn only_the_low_four_bits_of_the_register_number_are_used() {
    // The chip has four register select lines.
    let mut rng = Rng::new(4);
    let mut cia = Cia::new();
    for _ in 0..5000 {
        let mut twin = cia.clone();
        if rng.below(4) == 0 {
            random_access(&mut rng, [&mut cia, &mut twin]);
            continue;
        }
        let register = rng.byte();
        if rng.flag() {
            let value = value_for(&mut rng, register);
            cia.write(register, value);
            twin.write(register & 0x0F, value);
        } else {
            assert_eq!(cia.peek(register), twin.peek(register & 0x0F));
            assert_eq!(cia.read(register), twin.read(register & 0x0F));
        }
        assert_eq!(cia, twin, "register {register:#04x}");
    }
}

#[test]
fn every_register_number_and_value_is_accepted_in_many_states() {
    let mut rng = Rng::new(5);
    for _ in 0..40 {
        let accesses = rng.below(60);
        let mut cia = random_chip(&mut rng, accesses);
        cia.advance(rng.below(100));
        for register in 0..=255u8 {
            for value in 0..=255u8 {
                let mut probe = cia.clone();
                probe.write(register, value);
                let _ = probe.peek(register);
                let _ = probe.read(register);
                probe.tick();
            }
        }
        // And a long random run of everything on the one chip.
        for _ in 0..3000 {
            let register = rng.byte();
            let value = rng.byte();
            match rng.below(8) {
                0..=2 => cia.write(register, value),
                3..=4 => {
                    cia.read(register);
                }
                5 => cia.set_cnt(rng.flag()),
                6 => cia.pulse_tod(),
                _ => cia.advance(rng.below(300)),
            }
        }
    }
}

#[test]
fn reads_have_no_side_effects_except_the_three_documented_ones() {
    // Reading the interrupt data register clears it, reading the high or
    // low byte of the event counter moves the read latch, reading port B
    // starts the PC pulse. Every other read leaves the chip as it was.
    let mut rng = Rng::new(6);
    let mut cia = Cia::new();
    for _ in 0..5000 {
        let mut twin = cia.clone();
        random_access(&mut rng, [&mut cia, &mut twin]);
        for register in 0..16 {
            if matches!(register, reg::PRB | reg::TODLO | reg::TODHI | reg::ICR) {
                continue;
            }
            let before = cia.clone();
            let value = cia.read(register);
            assert_eq!(cia, before, "register {register}");
            assert_eq!(value, cia.peek(register));
        }
        // And peek never changes anything, for any register.
        let before = cia.clone();
        for register in 0..=255 {
            let _ = cia.peek(register);
        }
        assert_eq!(cia, before);
    }
}

#[test]
fn equal_chips_stay_equal() {
    // Determinism: the state is all there is.
    let mut rng = Rng::new(7);
    let mut first = Cia::new();
    let mut second = Cia::new();
    for _ in 0..20_000 {
        if rng.below(5) == 0 {
            let cycles = random_cycles(&mut rng);
            first.advance(cycles);
            second.advance(cycles);
        } else {
            random_access(&mut rng, [&mut first, &mut second]);
        }
        assert_eq!(first, second);
    }
}
