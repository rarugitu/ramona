//! The two ports of the 8520, their direction registers, and the PC
//! handshake output.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F, "I/O
//! Ports (PRA, PRB, DDRA, DDRB)" and "Handshaking".

mod cia_common;

use cia_common::{Rng, ticks};
use ramona_core::cia::{Cia, PortOutput, reg};

#[test]
fn direction_registers_read_back_what_was_written() {
    let mut cia = Cia::new();
    for value in 0..=255 {
        cia.write(reg::DDRA, value);
        cia.write(reg::DDRB, !value);
        assert_eq!(cia.read(reg::DDRA), value);
        assert_eq!(cia.read(reg::DDRB), !value);
    }
}

#[test]
fn a_direction_bit_of_1_makes_the_pin_an_output() {
    // "If a bit in the DDR is set to a 1, the corresponding bit position in
    // the PR becomes an output. If a DDR bit is set to a 0, the
    // corresponding PR bit is defined as an input."
    let mut cia = Cia::new();
    cia.write(reg::PRA, 0b1100_1010);
    cia.write(reg::DDRA, 0b0000_1111);
    assert_eq!(
        cia.port_a_output(),
        PortOutput {
            levels: 0b1111_1010,
            driven: 0b0000_1111,
        }
    );
    cia.write(reg::PRB, 0b0011_0101);
    cia.write(reg::DDRB, 0b1111_0000);
    assert_eq!(
        cia.port_b_output(),
        PortOutput {
            levels: 0b0011_1111,
            driven: 0b1111_0000,
        }
    );
}

#[test]
fn reading_a_port_gives_the_pins_for_inputs_and_outputs_alike() {
    // "When you READ a PR register, you read the actual current state of
    // the I/O pins (PA0-PA7, PB0-PB7), regardless of whether you have set
    // them to be inputs or outputs."
    let mut rng = Rng::new(1);
    let mut cia = Cia::new();
    for _ in 0..2000 {
        let (pra, ddra, pa) = (rng.byte(), rng.byte(), rng.byte());
        let (prb, ddrb, pb) = (rng.byte(), rng.byte(), rng.byte());
        cia.write(reg::PRA, pra);
        cia.write(reg::DDRA, ddra);
        cia.set_port_a_inputs(pa);
        cia.write(reg::PRB, prb);
        cia.write(reg::DDRB, ddrb);
        cia.set_port_b_inputs(pb);
        let expected_a = (pra & ddra) | (pa & !ddra);
        let expected_b = (prb & ddrb) | (pb & !ddrb);
        assert_eq!(cia.read(reg::PRA), expected_a);
        assert_eq!(cia.port_a_pins(), expected_a);
        assert_eq!(cia.read(reg::PRB), expected_b);
        assert_eq!(cia.port_b_pins(), expected_b);
    }
}

#[test]
fn undriven_pins_read_high_through_the_pull_ups() {
    // RES: "a read of the ports will return all highs because of passive
    // pull-ups". With half the pins as outputs driven low, the other half
    // still reads high.
    let mut cia = Cia::new();
    cia.write(reg::DDRA, 0x0F);
    cia.write(reg::DDRB, 0xF0);
    assert_eq!(cia.read(reg::PRA), 0xF0);
    assert_eq!(cia.read(reg::PRB), 0x0F);
}

#[test]
fn a_value_written_while_a_pin_is_an_input_appears_when_it_becomes_an_output() {
    let mut cia = Cia::new();
    cia.set_port_a_inputs(0x00);
    cia.write(reg::PRA, 0xA5);
    assert_eq!(cia.read(reg::PRA), 0x00);
    cia.write(reg::DDRA, 0xFF);
    assert_eq!(cia.read(reg::PRA), 0xA5);
    cia.write(reg::DDRA, 0x00);
    assert_eq!(cia.read(reg::PRA), 0x00);
}

#[test]
fn the_two_ports_are_independent() {
    let mut cia = Cia::new();
    cia.write(reg::DDRA, 0xFF);
    cia.write(reg::PRA, 0x12);
    assert_eq!(cia.read(reg::PRB), 0xFF);
    assert_eq!(cia.read(reg::DDRB), 0x00);
    cia.write(reg::DDRB, 0xFF);
    cia.write(reg::PRB, 0x34);
    assert_eq!(cia.read(reg::PRA), 0x12);
    assert_eq!(cia.read(reg::PRB), 0x34);
}

/// The level of PC after each of the next `n` ticks.
fn pc_after_ticks(cia: &mut Cia, n: usize) -> Vec<bool> {
    (0..n)
        .map(|_| {
            cia.tick();
            cia.pc_output()
        })
        .collect()
}

#[test]
fn pc_goes_low_on_the_third_cycle_after_a_write_to_port_b() {
    // "PC will go low on the third cycle after a port B access." The pulse
    // lasts one cycle (MOS Technology data sheet of the 6526: "PC will go
    // low for one cycle following a read or write of PORT B").
    let mut cia = Cia::new();
    cia.write(reg::PRB, 0x00);
    assert!(cia.pc_output());
    assert_eq!(
        pc_after_ticks(&mut cia, 6),
        [true, true, false, true, true, true]
    );
}

#[test]
fn pc_goes_low_on_the_third_cycle_after_a_read_of_port_b() {
    let mut cia = Cia::new();
    cia.read(reg::PRB);
    assert!(cia.pc_output());
    assert_eq!(
        pc_after_ticks(&mut cia, 6),
        [true, true, false, true, true, true]
    );
}

#[test]
fn only_port_b_accesses_pulse_pc() {
    let mut cia = Cia::new();
    cia.read(reg::PRA);
    cia.write(reg::PRA, 0x55);
    cia.read(reg::DDRB);
    cia.write(reg::DDRB, 0xFF);
    cia.write(reg::DDRA, 0xFF);
    for register in reg::TALO..=reg::CRB {
        cia.read(register);
    }
    assert_eq!(pc_after_ticks(&mut cia, 6), [true; 6]);
}

#[test]
fn peeking_at_port_b_does_not_pulse_pc() {
    let mut cia = Cia::new();
    let _ = cia.peek(reg::PRB);
    let _ = cia.port_b_pins();
    assert_eq!(pc_after_ticks(&mut cia, 6), [true; 6]);
}

#[test]
fn a_second_access_before_the_pulse_starts_the_count_again() {
    // Model: the count of cycles starts again with each access.
    let mut cia = Cia::new();
    cia.write(reg::PRB, 0x01);
    ticks(&mut cia, 2);
    cia.write(reg::PRB, 0x02);
    assert_eq!(pc_after_ticks(&mut cia, 5), [true, true, false, true, true]);
}

#[test]
fn every_access_gives_one_pulse() {
    let mut cia = Cia::new();
    let mut low_cycles = 0;
    for round in 0..10 {
        if round % 2 == 0 {
            cia.write(reg::PRB, round);
        } else {
            cia.read(reg::PRB);
        }
        low_cycles += pc_after_ticks(&mut cia, 8)
            .iter()
            .filter(|high| !**high)
            .count();
    }
    assert_eq!(low_cycles, 10);
}

#[test]
fn the_pc_pulse_is_announced_by_cycles_until_event() {
    let mut cia = Cia::new();
    assert_eq!(cia.cycles_until_event(), None);
    cia.write(reg::PRB, 0x00);
    assert_eq!(cia.cycles_until_event(), Some(1));
    ticks(&mut cia, 4);
    assert_eq!(cia.cycles_until_event(), None);
}
