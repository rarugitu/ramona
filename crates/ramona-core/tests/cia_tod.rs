//! The event counter of the 8520 (the "time of day clock") and its alarm.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F, "Time
//! of Day Clock" and "Control Register B", bit 7.

mod cia_common;

use cia_common::{tod, write_tod};
use ramona_core::cia::{Cia, cr, icr, reg};

fn pulses(cia: &mut Cia, n: u32) {
    for _ in 0..n {
        cia.pulse_tod();
    }
}

/// Reads the counter the way the manual prescribes: high, middle, low.
fn read_tod(cia: &mut Cia) -> u32 {
    let high = cia.read(reg::TODHI);
    let middle = cia.read(reg::TODMID);
    let low = cia.read(reg::TODLO);
    u32::from_le_bytes([low, middle, high, 0])
}

fn set_alarm(cia: &mut Cia, value: u32) {
    let control = cia.peek(reg::CRB);
    cia.write(reg::CRB, control | cr::CRB_ALARM);
    write_tod(cia, value);
    cia.write(reg::CRB, control & !cr::CRB_ALARM);
}

#[test]
fn every_positive_edge_on_the_tod_pin_counts_one() {
    // "TOD consists of a 24-bit binary counter. Positive edge transitions
    // on this pin cause the binary counter to increment."
    let mut cia = Cia::new();
    for expected in 1..=1000 {
        cia.pulse_tod();
        assert_eq!(read_tod(&mut cia), expected);
    }
}

#[test]
fn the_clock_of_the_chip_does_not_move_the_counter() {
    let mut cia = Cia::new();
    cia.advance(1_000_000);
    assert_eq!(read_tod(&mut cia), 0);
}

#[test]
fn the_three_registers_are_the_three_bytes_of_the_counter() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0xAB_CDEF);
    assert_eq!(cia.read(reg::TODHI), 0xAB);
    assert_eq!(cia.read(reg::TODMID), 0xCD);
    assert_eq!(cia.read(reg::TODLO), 0xEF);
}

#[test]
fn carries_run_through_all_24_bits() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x00_00FF);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x00_0100);
    write_tod(&mut cia, 0x00_FFFF);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x01_0000);
    write_tod(&mut cia, 0x7F_FFFF);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x80_0000);
}

#[test]
fn the_counter_wraps_after_24_bits() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0xFF_FFFE);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0xFF_FFFF);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x00_0000);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x00_0001);
}

#[test]
fn a_full_turn_of_the_counter_takes_two_to_the_24_edges() {
    let mut cia = Cia::new();
    pulses(&mut cia, (1 << 24) - 1);
    assert_eq!(read_tod(&mut cia), 0xFF_FFFF);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0);
}

// ----------------------------------------------------------------------
// Reading
// ----------------------------------------------------------------------

#[test]
fn reading_the_high_byte_latches_all_three_registers() {
    // "All TOD registers latch on a read of MSB event and remain latched
    // until after a read of LSB event."
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x12_FFFE);
    assert_eq!(cia.read(reg::TODHI), 0x12);
    // A carry runs through all three bytes during the read sequence.
    pulses(&mut cia, 5);
    assert_eq!(cia.read(reg::TODMID), 0xFF);
    assert_eq!(cia.read(reg::TODMID), 0xFF, "still latched");
    assert_eq!(cia.read(reg::TODHI), 0x12, "still latched");
    assert_eq!(cia.read(reg::TODLO), 0xFE);
    // The read of the low byte has released the latch.
    assert_eq!(read_tod(&mut cia), 0x13_0003);
}

#[test]
fn the_counter_keeps_counting_while_the_registers_are_latched() {
    // "The TOD clock continues to count when the output registers are
    // latched."
    let mut cia = Cia::new();
    cia.read(reg::TODHI);
    pulses(&mut cia, 300);
    assert_eq!(cia.read(reg::TODMID), 0);
    assert_eq!(cia.read(reg::TODLO), 0);
    assert_eq!(read_tod(&mut cia), 300);
}

#[test]
fn the_latch_holds_until_the_low_byte_is_read_however_long_that_takes() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x00_0010);
    cia.read(reg::TODHI);
    pulses(&mut cia, 70_000);
    cia.advance(10_000);
    for _ in 0..3 {
        assert_eq!(cia.read(reg::TODMID), 0x00);
        assert_eq!(cia.read(reg::TODHI), 0x00);
    }
    assert_eq!(cia.read(reg::TODLO), 0x10);
    assert_eq!(read_tod(&mut cia), 0x10 + 70_000);
}

#[test]
fn single_registers_can_be_read_on_the_fly() {
    // "If only one register is to be read, there is no carry problem and
    // the register can be read 'on the fly' provided that any read of MSB
    // event is followed by a read of LSB Event to disable the latching."
    let mut cia = Cia::new();
    for expected in 1..=600u32 {
        cia.pulse_tod();
        assert_eq!(cia.read(reg::TODLO), expected.to_le_bytes()[0]);
        assert_eq!(cia.read(reg::TODMID), expected.to_le_bytes()[1]);
    }
}

#[test]
fn reading_the_middle_byte_does_not_latch() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x00_01FF);
    assert_eq!(cia.read(reg::TODMID), 0x01);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::TODLO), 0x00);
    assert_eq!(cia.read(reg::TODMID), 0x02);
}

#[test]
fn peeking_neither_latches_nor_releases() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x00_0005);
    let _ = cia.peek(reg::TODHI);
    cia.pulse_tod();
    assert_eq!(
        cia.peek(reg::TODLO),
        6,
        "a peek at the high byte does not latch"
    );
    cia.read(reg::TODHI);
    cia.pulse_tod();
    assert_eq!(cia.peek(reg::TODLO), 6, "a peek shows the latched value");
    assert_eq!(cia.peek(reg::TODLO), 6, "and does not release the latch");
    assert_eq!(cia.read(reg::TODLO), 6);
    assert_eq!(cia.peek(reg::TODLO), 7);
}

// ----------------------------------------------------------------------
// Writing
// ----------------------------------------------------------------------

#[test]
fn a_write_of_the_high_byte_stops_the_counter_until_the_low_byte_is_written() {
    // "TOD is automatically stopped whenever a write to the register
    // occurs. The clock will not start again until after a write to the LSB
    // event register. This assures that TOD will always start at the
    // desired time."
    let mut cia = Cia::new();
    pulses(&mut cia, 5);
    cia.write(reg::TODHI, 0x01);
    pulses(&mut cia, 10);
    assert_eq!(tod(&cia), 0x01_0005, "stopped");
    cia.write(reg::TODMID, 0x02);
    pulses(&mut cia, 10);
    assert_eq!(tod(&cia), 0x01_0205, "still stopped");
    cia.write(reg::TODLO, 0x03);
    assert_eq!(tod(&cia), 0x01_0203);
    pulses(&mut cia, 10);
    assert_eq!(tod(&cia), 0x01_020D, "running again");
}

#[test]
fn a_write_of_the_low_byte_alone_sets_the_byte_and_leaves_the_counter_running() {
    let mut cia = Cia::new();
    pulses(&mut cia, 0x0150);
    cia.write(reg::TODLO, 0xFF);
    assert_eq!(tod(&cia), 0x00_01FF);
    cia.pulse_tod();
    assert_eq!(tod(&cia), 0x00_0200);
}

#[test]
fn a_write_of_the_middle_byte_alone_does_not_stop_the_counter() {
    // Model: only the high byte stops. See `write_tod` in the module.
    let mut cia = Cia::new();
    cia.write(reg::TODMID, 0x04);
    pulses(&mut cia, 3);
    assert_eq!(tod(&cia), 0x00_0403);
}

#[test]
fn a_stopped_counter_can_still_be_read() {
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x33_2211);
    cia.write(reg::TODHI, 0x44);
    assert_eq!(read_tod(&mut cia), 0x44_2211);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x44_2211);
}

// ----------------------------------------------------------------------
// Alarm
// ----------------------------------------------------------------------

#[test]
fn with_the_alarm_bit_set_writes_go_to_the_alarm_and_reads_still_show_the_counter() {
    // "The alarm registers are located at the same addresses as the
    // corresponding TOD registers. Access to the alarm is governed by a
    // control register bit. The alarm is write-only; any read of a TOD
    // address will read time regardless of the state of the ALARM access
    // bit."
    let mut cia = Cia::new();
    write_tod(&mut cia, 0x00_0007);
    cia.write(reg::CRB, cr::CRB_ALARM);
    write_tod(&mut cia, 0x65_4321);
    assert_eq!(read_tod(&mut cia), 0x00_0007);
    cia.pulse_tod();
    assert_eq!(read_tod(&mut cia), 0x00_0008);
}

#[test]
fn the_alarm_interrupt_comes_when_the_counter_reaches_the_alarm_value() {
    // "A programmable alarm is provided for generating an interrupt at a
    // desired time."
    let mut cia = Cia::new();
    set_alarm(&mut cia, 0x00_0200);
    cia.write(reg::ICR, icr::SET_CLEAR | icr::ALRM);
    pulses(&mut cia, 0x1FF);
    assert!(!cia.irq());
    assert_eq!(cia.peek(reg::ICR), 0);
    cia.pulse_tod();
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::ALRM);
    // Not again on the following counts.
    pulses(&mut cia, 0x1000);
    assert_eq!(cia.read(reg::ICR), 0);
}

#[test]
fn the_alarm_compares_all_24_bits() {
    for alarm in [0x00_0001u32, 0x00_0100, 0x01_0000, 0x80_0000, 0xFF_FFFF] {
        // Counters that differ from the alarm in exactly one byte pass
        // without an interrupt.
        for wrong in [alarm ^ 0x00_0001, alarm ^ 0x00_0100, alarm ^ 0x01_0000] {
            let mut cia = Cia::new();
            set_alarm(&mut cia, alarm);
            write_tod(&mut cia, wrong.wrapping_sub(1) & 0xFF_FFFF);
            cia.pulse_tod();
            assert_eq!(tod(&cia), wrong);
            assert_eq!(cia.read(reg::ICR), 0, "{alarm:#08x} {wrong:#08x}");
        }
        let mut cia = Cia::new();
        set_alarm(&mut cia, alarm);
        write_tod(&mut cia, alarm - 1);
        cia.pulse_tod();
        assert_eq!(cia.read(reg::ICR), icr::ALRM, "{alarm:#08x}");
    }
}

#[test]
fn the_alarm_comes_again_after_a_full_turn_of_the_counter() {
    let mut cia = Cia::new();
    set_alarm(&mut cia, 0x00_0003);
    pulses(&mut cia, 3);
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
    pulses(&mut cia, (1 << 24) - 1);
    assert_eq!(cia.read(reg::ICR), 0);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
}

#[test]
fn the_alarm_bytes_can_be_written_one_at_a_time() {
    let mut cia = Cia::new();
    cia.write(reg::CRB, cr::CRB_ALARM);
    cia.write(reg::TODLO, 0x05);
    cia.write(reg::CRB, 0);
    pulses(&mut cia, 4);
    assert_eq!(cia.read(reg::ICR), 0);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
    // Changing the middle byte moves the alarm to $000105.
    cia.write(reg::CRB, cr::CRB_ALARM);
    cia.write(reg::TODMID, 0x01);
    cia.write(reg::CRB, 0);
    pulses(&mut cia, 0x100);
    assert_eq!(tod(&cia), 0x00_0105);
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
}

#[test]
fn writing_the_alarm_does_not_stop_the_counter() {
    // Model. See `write_tod` in the module.
    let mut cia = Cia::new();
    cia.write(reg::CRB, cr::CRB_ALARM);
    cia.write(reg::TODHI, 0x10);
    pulses(&mut cia, 9);
    assert_eq!(tod(&cia), 9);
}

#[test]
fn writing_the_low_alarm_byte_does_not_restart_a_stopped_counter() {
    // Model: alarm writes do not touch the counter at all.
    let mut cia = Cia::new();
    cia.write(reg::TODHI, 0x00);
    cia.write(reg::CRB, cr::CRB_ALARM);
    cia.write(reg::TODLO, 0x10);
    cia.write(reg::CRB, 0);
    pulses(&mut cia, 9);
    assert_eq!(tod(&cia), 0);
    cia.write(reg::TODLO, 0x00);
    pulses(&mut cia, 9);
    assert_eq!(tod(&cia), 9);
}

#[test]
fn a_write_that_makes_counter_and_alarm_equal_raises_no_interrupt() {
    // Model: the comparison follows a count. See `pulse_tod`.
    let mut cia = Cia::new();
    set_alarm(&mut cia, 0x00_1234);
    write_tod(&mut cia, 0x00_1234);
    assert_eq!(cia.read(reg::ICR), 0);
    set_alarm(&mut cia, 0x00_1234);
    assert_eq!(cia.read(reg::ICR), 0);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::ICR), 0);
}

#[test]
fn a_stopped_counter_raises_no_alarm() {
    let mut cia = Cia::new();
    set_alarm(&mut cia, 0x00_0001);
    cia.write(reg::TODHI, 0x00);
    pulses(&mut cia, 5);
    assert_eq!(cia.read(reg::ICR), 0);
    cia.write(reg::TODLO, 0x00);
    cia.pulse_tod();
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
}

#[test]
fn the_alarm_bit_of_control_register_b_does_not_disturb_timer_b() {
    let mut cia = Cia::new();
    cia_common::set_timer_b(&mut cia, 5);
    cia.write(reg::CRB, cr::CRB_ALARM | cr::START);
    cia_common::ticks(&mut cia, 6);
    assert_eq!(cia.read(reg::ICR), icr::TB);
    assert_eq!(cia.read(reg::CRB), cr::CRB_ALARM | cr::START);
}
