//! The register map of the 8520.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F, "Chip
//! Register Map" and the two address maps.

mod cia_common;

use cia_common::{set_timer_a, set_timer_b, ticks, write_tod};
use ramona_core::cia::{Cia, cr, icr, reg};

#[test]
fn register_numbers_follow_the_chip_register_map() {
    // RS3-RS0 as a hex digit, with the names of the manual: 0 pra, 1 prb,
    // 2 ddra, 3 ddrb, 4 talo, 5 tahi, 6 tblo, 7 tbhi, 8 todlow, 9 todmid,
    // A todhi, B no connect, C sdr, D icr, E cra, F crb.
    let map = [
        reg::PRA,
        reg::PRB,
        reg::DDRA,
        reg::DDRB,
        reg::TALO,
        reg::TAHI,
        reg::TBLO,
        reg::TBHI,
        reg::TODLO,
        reg::TODMID,
        reg::TODHI,
        reg::UNUSED,
        reg::SDR,
        reg::ICR,
        reg::CRA,
        reg::CRB,
    ];
    for (number, register) in map.into_iter().enumerate() {
        assert_eq!(usize::from(register), number);
    }
}

/// A chip in which each register reads as a different, known value.
fn distinct() -> Cia {
    let mut cia = Cia::new();
    cia.write(reg::DDRA, 0xF0);
    cia.write(reg::DDRB, 0x0F);
    cia.write(reg::PRA, 0x1F);
    cia.write(reg::PRB, 0xF2);
    cia.set_port_a_inputs(0xF3);
    cia.set_port_b_inputs(0x4F);
    set_timer_a(&mut cia, 0x5566);
    set_timer_b(&mut cia, 0x7788);
    write_tod(&mut cia, 0xBB_AA99);
    cia.write(reg::SDR, 0xCC);
    cia.pulse_flag();
    cia.write(reg::CRA, cr::RUNMODE | cr::OUTMODE);
    cia.write(reg::CRB, cr::CRB_ALARM | cr::CRB_INMODE_TA);
    cia
}

#[test]
fn each_register_reads_its_own_value() {
    let cia = distinct();
    let values: Vec<u8> = (0..16).map(|register| cia.peek(register)).collect();
    assert_eq!(
        values,
        [
            0x13, // PRA: outputs PA7-PA4 show 1, inputs PA3-PA0 show 3
            0x42, // PRB: inputs PB7-PB4 show 4, outputs PB3-PB0 show 2
            0xF0, // DDRA
            0x0F, // DDRB
            0x66, // TALO
            0x55, // TAHI
            0x88, // TBLO
            0x77, // TBHI
            0x99, // TODLO
            0xAA, // TODMID
            0xBB, // TODHI
            0x00, // not used
            0xCC, // SDR
            icr::FLG,
            cr::RUNMODE | cr::OUTMODE,
            cr::CRB_ALARM | cr::CRB_INMODE_TA,
        ]
    );
    // A read gives the same as a peek, register by register.
    for register in 0..16 {
        let mut cia = cia.clone();
        assert_eq!(cia.read(register), values[usize::from(register)]);
    }
}

#[test]
fn the_register_number_wraps_every_sixteen() {
    let cia = distinct();
    for number in 0..=255u8 {
        assert_eq!(cia.peek(number), cia.peek(number % 16), "{number}");
        let mut high = cia.clone();
        let mut low = cia.clone();
        assert_eq!(high.read(number), low.read(number % 16), "{number}");
        assert_eq!(high, low, "{number}");
        high.write(number, 0x5A);
        low.write(number % 16, 0x5A);
        assert_eq!(high, low, "{number}");
    }
}

#[test]
fn the_unused_register_reads_zero_and_ignores_writes() {
    // Register 11 is "not used" in both address maps. Model: it reads 0 and
    // a write does nothing.
    let mut cia = distinct();
    let before = cia.clone();
    for value in 0..=255 {
        cia.write(reg::UNUSED, value);
        assert_eq!(cia.read(reg::UNUSED), 0);
    }
    assert_eq!(cia, before);
    // Still so with everything running.
    cia.write(reg::CRA, cr::START);
    cia.write(reg::CRB, cr::START);
    ticks(&mut cia, 1000);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::UNUSED), 0);
}

/// A register, the value written to it, and the registers that read
/// differently afterwards, each with its new value.
type Case = (u8, u8, &'static [(u8, u8)]);

#[test]
fn a_write_to_one_register_does_not_show_in_the_others() {
    // For each writable register that reads back what was written (the
    // ports as outputs, the direction registers, a stopped timer, the
    // stopped event counter, the serial data register): write a new value
    // and compare all sixteen registers with the expectation.
    let cases: [Case; 9] = [
        // Writing PRA changes the output pins PA7-PA4 only.
        (reg::PRA, 0xE5, &[(reg::PRA, 0xE3)]),
        (reg::PRB, 0x37, &[(reg::PRB, 0x47)]),
        // All of port A becomes input: the pins show the outside.
        (reg::DDRA, 0x00, &[(reg::DDRA, 0x00), (reg::PRA, 0xF3)]),
        (reg::DDRB, 0xFF, &[(reg::DDRB, 0xFF), (reg::PRB, 0xF2)]),
        // One-shot mode: the high byte loads the counter and starts timer
        // A, which shows in the control register.
        (
            reg::TAHI,
            0x01,
            &[
                (reg::TAHI, 0x01),
                (reg::CRA, cr::RUNMODE | cr::OUTMODE | cr::START),
            ],
        ),
        // Continuous mode, stopped: the high byte loads the counter.
        (reg::TBHI, 0x02, &[(reg::TBHI, 0x02)]),
        // The low byte goes to the latch only.
        (reg::TBLO, 0x03, &[]),
        // The alarm bit is set: the write goes to the alarm.
        (reg::TODMID, 0x04, &[]),
        (reg::SDR, 0x05, &[(reg::SDR, 0x05)]),
    ];
    for (register, value, changes) in cases {
        let mut cia = distinct();
        let mut expected: Vec<u8> = (0..16).map(|r| cia.peek(r)).collect();
        for (changed, new) in changes {
            expected[usize::from(*changed)] = *new;
        }
        cia.write(register, value);
        let after: Vec<u8> = (0..16).map(|r| cia.peek(r)).collect();
        assert_eq!(after, expected, "write to register {register}");
    }
}
