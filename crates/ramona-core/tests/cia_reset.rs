//! The 8520 after power-on and after a reset.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F,
//! "Interface Signals", on the RES input: "A low on the RES pin resets all
//! internal registers. The port pins are set as inputs and port registers
//! to zero (although a read of the ports will return all highs because of
//! passive pull-ups). The timer control registers are set to zero and the
//! timer latches to all ones. All other registers are reset to zero."

mod cia_common;

use cia_common::{
    set_timer_a, set_timer_b, shift_in_byte, ticks, timer_a, timer_b, tod, write_tod,
};
use ramona_core::cia::{Cia, PortOutput, cr, icr, reg};

/// A chip in which every register has been disturbed.
fn disturbed() -> Cia {
    let mut cia = Cia::new();
    cia.write(reg::DDRA, 0xFF);
    cia.write(reg::DDRB, 0xFF);
    cia.write(reg::PRA, 0x5A);
    cia.write(reg::PRB, 0xA5);
    set_timer_a(&mut cia, 0x0003);
    set_timer_b(&mut cia, 0x0005);
    cia.write(reg::ICR, icr::SET_CLEAR | icr::SOURCES);
    cia.write(reg::CRA, cr::START | cr::PBON | cr::OUTMODE);
    cia.write(reg::CRB, cr::START | cr::PBON | cr::OUTMODE);
    ticks(&mut cia, 9);
    write_tod(&mut cia, 0x123456);
    cia.write(reg::CRB, cr::CRB_ALARM | cr::START);
    write_tod(&mut cia, 0x00FFEE);
    cia.pulse_tod();
    cia.pulse_flag();
    shift_in_byte(&mut cia, 0xC3);
    cia.write(reg::CRA, cr::START | cr::CRA_SPMODE);
    cia.write(reg::SDR, 0x99);
    ticks(&mut cia, 9);
    cia.read(reg::TODHI);
    cia
}

#[test]
fn power_on_register_values() {
    let cia = Cia::new();
    // "a read of the ports will return all highs because of passive
    // pull-ups"
    assert_eq!(cia.peek(reg::PRA), 0xFF);
    assert_eq!(cia.peek(reg::PRB), 0xFF);
    // "The port pins are set as inputs"
    assert_eq!(cia.peek(reg::DDRA), 0x00);
    assert_eq!(cia.peek(reg::DDRB), 0x00);
    // "The timer control registers are set to zero"
    assert_eq!(cia.peek(reg::CRA), 0x00);
    assert_eq!(cia.peek(reg::CRB), 0x00);
    // "All other registers are reset to zero."
    assert_eq!(tod(&cia), 0);
    assert_eq!(cia.peek(reg::SDR), 0x00);
    assert_eq!(cia.peek(reg::ICR), 0x00);
    assert_eq!(cia.peek(reg::UNUSED), 0x00);
    // Model: the counters are among the "other registers".
    assert_eq!(timer_a(&cia), 0);
    assert_eq!(timer_b(&cia), 0);
}

#[test]
fn power_on_outputs() {
    let cia = Cia::new();
    let undriven = PortOutput {
        levels: 0xFF,
        driven: 0x00,
    };
    assert_eq!(cia.port_a_output(), undriven);
    assert_eq!(cia.port_b_output(), undriven);
    assert!(!cia.irq());
    assert!(cia.sp_output());
    assert!(cia.cnt_output());
    assert!(cia.pc_output());
    assert_eq!(cia.cycles_until_event(), None);
}

#[test]
fn default_is_the_power_on_state() {
    assert_eq!(Cia::default(), Cia::new());
}

#[test]
fn port_registers_are_zero_after_reset() {
    // Turning the pins into outputs shows what the data registers hold.
    let mut cia = Cia::new();
    cia.write(reg::DDRA, 0xFF);
    cia.write(reg::DDRB, 0xFF);
    assert_eq!(cia.read(reg::PRA), 0x00);
    assert_eq!(cia.read(reg::PRB), 0x00);
}

#[test]
fn timer_latches_are_all_ones_after_reset() {
    // The latches are write-only. A force load copies them into the
    // counters, where they can be read.
    let mut cia = Cia::new();
    cia.write(reg::CRA, cr::LOAD);
    cia.write(reg::CRB, cr::LOAD);
    assert_eq!(timer_a(&cia), 0xFFFF);
    assert_eq!(timer_b(&cia), 0xFFFF);
}

#[test]
fn timer_latches_are_all_ones_after_a_later_reset() {
    let mut cia = disturbed();
    cia.reset();
    cia.write(reg::CRA, cr::LOAD);
    cia.write(reg::CRB, cr::LOAD);
    assert_eq!(timer_a(&cia), 0xFFFF);
    assert_eq!(timer_b(&cia), 0xFFFF);
}

#[test]
fn reset_restores_the_power_on_state() {
    let mut cia = disturbed();
    assert_ne!(cia, Cia::new());
    cia.reset();
    assert_eq!(cia, Cia::new());
}

#[test]
fn reset_clears_a_pending_interrupt_and_the_mask() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.pulse_flag();
    assert!(cia.irq());
    cia.reset();
    assert!(!cia.irq());
    assert_eq!(cia.read(reg::ICR), 0);
    // The mask is gone too: the same source no longer requests an interrupt.
    cia.pulse_flag();
    assert!(!cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::FLG);
}

#[test]
fn reset_stops_the_timers() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 10);
    set_timer_b(&mut cia, 10);
    cia.write(reg::CRA, cr::START);
    cia.write(reg::CRB, cr::START);
    cia.reset();
    ticks(&mut cia, 100);
    assert_eq!(cia.read(reg::ICR), 0);
    assert_eq!(timer_a(&cia), 0);
    assert_eq!(timer_b(&cia), 0);
}

#[test]
fn reset_sets_the_toggle_outputs_low() {
    // HRM, "Toggle/pulse": "The toggle output is set high whenever the
    // timer is started, and set low by RES."
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 100);
    set_timer_b(&mut cia, 100);
    cia.write(reg::CRA, cr::START | cr::PBON | cr::OUTMODE);
    cia.write(reg::CRB, cr::START | cr::PBON | cr::OUTMODE);
    assert_eq!(cia.read(reg::PRB) & 0xC0, 0xC0);
    cia.reset();
    // Show the toggle outputs again without starting the timers.
    cia.write(reg::CRA, cr::PBON | cr::OUTMODE);
    cia.write(reg::CRB, cr::PBON | cr::OUTMODE);
    assert_eq!(cia.read(reg::PRB) & 0xC0, 0x00);
}

#[test]
fn reset_keeps_the_levels_on_the_input_pins() {
    let mut cia = Cia::new();
    cia.set_port_a_inputs(0x3C);
    cia.set_port_b_inputs(0x81);
    cia.reset();
    assert_eq!(cia.read(reg::PRA), 0x3C);
    assert_eq!(cia.read(reg::PRB), 0x81);
}

#[test]
fn reset_keeps_cnt_low_without_seeing_an_edge() {
    let mut cia = Cia::new();
    cia.set_cnt(false);
    cia.set_sp(true);
    cia.reset();
    // Seven more pulses complete no byte: the reset left no bit behind and
    // did not count one itself.
    for _ in 0..7 {
        cia.set_cnt(true);
        cia.set_cnt(false);
    }
    assert_eq!(cia.read(reg::ICR), 0);
    cia.set_cnt(true);
    assert_eq!(cia.read(reg::ICR), icr::SP);
    assert_eq!(cia.read(reg::SDR), 0xFF);
}

#[test]
fn reset_leaves_the_serial_port_in_input_mode_with_no_bit_received() {
    let mut cia = Cia::new();
    // Three bits of a byte, then a reset.
    cia.set_sp(false);
    for _ in 0..3 {
        cia_common::pulse_cnt(&mut cia);
    }
    cia.reset();
    shift_in_byte(&mut cia, 0x6B);
    assert_eq!(cia.read(reg::SDR), 0x6B);
    assert_eq!(cia.read(reg::ICR), icr::SP);
}

#[test]
fn event_counter_runs_after_reset() {
    // Model: the reset does not leave the counter in the stopped state.
    let mut cia = disturbed();
    cia.write(reg::CRB, 0);
    cia.write(reg::TODHI, 0x01);
    cia.reset();
    cia.pulse_tod();
    cia.pulse_tod();
    assert_eq!(tod(&cia), 2);
}

#[test]
fn event_counter_is_not_latched_after_reset() {
    let mut cia = Cia::new();
    cia.read(reg::TODHI);
    cia.reset();
    cia.pulse_tod();
    assert_eq!(cia.read(reg::TODMID), 0);
    assert_eq!(cia.read(reg::TODLO), 1);
}

#[test]
fn alarm_is_zero_after_reset_and_does_not_fire_by_itself() {
    let mut cia = Cia::new();
    // Counter and alarm are both 0: no interrupt from that alone (model).
    assert_eq!(cia.read(reg::ICR), 0);
    // The alarm value 0 is reached when the counter wraps.
    write_tod(&mut cia, 0xFF_FFFF);
    cia.pulse_tod();
    assert_eq!(tod(&cia), 0);
    assert_eq!(cia.read(reg::ICR), icr::ALRM);
}

#[test]
fn a_timer_started_right_after_reset_underflows_at_once_and_continues_from_all_ones() {
    // Model: counter 0, latch all ones. See `Cia::new`.
    let mut cia = Cia::new();
    cia.write(reg::CRA, cr::START);
    cia.tick();
    assert_eq!(cia.read(reg::ICR), icr::TA);
    assert_eq!(timer_a(&cia), 0xFFFF);
    cia.tick();
    assert_eq!(timer_a(&cia), 0xFFFE);
}
