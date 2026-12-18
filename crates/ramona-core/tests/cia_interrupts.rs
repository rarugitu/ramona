//! The interrupt control register, the IRQ output and the FLAG input of the
//! 8520.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F,
//! "Interrupt Control Register (ICR)" and "Handshaking".

mod cia_common;

use cia_common::{set_timer_a, set_timer_b, shift_in_byte, ticks, write_tod};
use ramona_core::cia::{Cia, cr, icr, reg};

/// Makes the given source fire once.
fn fire(cia: &mut Cia, source: u8) {
    match source {
        icr::TA => {
            // One-shot with latch 0: the next cycle underflows.
            set_timer_a(cia, 0);
            cia.write(reg::CRA, cr::START | cr::RUNMODE | cr::LOAD);
            cia.tick();
        }
        icr::TB => {
            set_timer_b(cia, 0);
            cia.write(reg::CRB, cr::START | cr::RUNMODE | cr::LOAD);
            cia.tick();
        }
        icr::ALRM => {
            // Counter one below the alarm, then one edge on the TOD pin.
            cia.write(reg::CRB, cr::CRB_ALARM);
            write_tod(cia, 0x000100);
            cia.write(reg::CRB, 0);
            write_tod(cia, 0x0000FF);
            cia.pulse_tod();
        }
        icr::SP => shift_in_byte(cia, 0x42),
        icr::FLG => cia.pulse_flag(),
        _ => panic!("not an interrupt source: {source:#04x}"),
    }
}

const SOURCES: [u8; 5] = [icr::TA, icr::TB, icr::ALRM, icr::SP, icr::FLG];

#[test]
fn the_five_sources_have_the_bits_of_the_manual() {
    // "READ INTERRUPT CONTROL REGISTER": IR 0 0 FLG SP ALRM TB TA.
    assert_eq!(SOURCES, [0x01, 0x02, 0x04, 0x08, 0x10]);
    assert_eq!(icr::IR, 0x80);
    assert_eq!(icr::SET_CLEAR, 0x80);
}

#[test]
fn every_source_sets_its_bit_even_when_it_is_masked() {
    // "Any interrupt will set the corresponding bit in the DATA register."
    for source in SOURCES {
        let mut cia = Cia::new();
        fire(&mut cia, source);
        assert!(!cia.irq(), "{source:#04x}");
        assert_eq!(cia.read(reg::ICR), source, "{source:#04x}");
    }
}

#[test]
fn an_enabled_source_sets_the_ir_bit_and_requests_an_interrupt() {
    // "Any interrupt that is enabled by a 1-bit in that position in the
    // MASK will set the IR bit (MSB) of the DATA register and bring the IRQ
    // pin low."
    for source in SOURCES {
        let mut cia = Cia::new();
        cia.write(reg::ICR, icr::SET_CLEAR | source);
        assert!(!cia.irq());
        fire(&mut cia, source);
        assert!(cia.irq(), "{source:#04x}");
        assert_eq!(cia.read(reg::ICR), icr::IR | source, "{source:#04x}");
    }
}

#[test]
fn a_source_does_not_request_an_interrupt_through_the_mask_bit_of_another() {
    for source in SOURCES {
        let mut cia = Cia::new();
        cia.write(reg::ICR, icr::SET_CLEAR | (icr::SOURCES & !source));
        fire(&mut cia, source);
        assert!(!cia.irq(), "{source:#04x}");
        assert_eq!(cia.read(reg::ICR), source, "{source:#04x}");
    }
}

#[test]
fn reading_the_data_register_clears_it_and_releases_the_request() {
    // "When you read the DATA register, its contents are cleared (set to
    // 0), and the IRQ line returns to a high state."
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.pulse_flag();
    fire(&mut cia, icr::TA);
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::FLG | icr::TA);
    assert!(!cia.irq());
    assert_eq!(cia.read(reg::ICR), 0);
    assert!(!cia.irq());
}

#[test]
fn the_request_is_a_level_that_stays_until_the_read() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.pulse_flag();
    for _ in 0..100 {
        cia.tick();
        assert!(cia.irq());
    }
    // Other register accesses do not release it either.
    for register in 0..=0x0F {
        if register != reg::ICR {
            cia.read(register);
        }
    }
    cia.write(reg::PRA, 0);
    assert!(cia.irq());
    cia.read(reg::ICR);
    assert!(!cia.irq());
}

#[test]
fn peeking_does_not_clear_the_data_register() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.pulse_flag();
    assert_eq!(cia.peek(reg::ICR), icr::IR | icr::FLG);
    assert_eq!(cia.peek(reg::ICR), icr::IR | icr::FLG);
    assert!(cia.irq());
}

#[test]
fn sources_accumulate_until_the_register_is_read() {
    let mut cia = Cia::new();
    let mut expected = 0;
    for source in SOURCES {
        fire(&mut cia, source);
        expected |= source;
        assert_eq!(cia.peek(reg::ICR), expected);
    }
    assert_eq!(cia.read(reg::ICR), icr::SOURCES);
    assert_eq!(cia.read(reg::ICR), 0);
}

#[test]
fn bits_6_and_5_always_read_zero() {
    // "READ INTERRUPT CONTROL REGISTER": D6 and D5 are 0.
    let mut cia = Cia::new();
    cia.write(reg::ICR, 0xFF);
    for source in SOURCES {
        fire(&mut cia, source);
    }
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::SOURCES);
}

#[test]
fn a_new_event_after_the_read_requests_an_interrupt_again() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    for _ in 0..5 {
        cia.pulse_flag();
        assert!(cia.irq());
        assert_eq!(cia.read(reg::ICR), icr::IR | icr::FLG);
        assert!(!cia.irq());
    }
}

#[test]
fn writing_with_bit_7_set_sets_the_mask_bits_written_as_1_and_keeps_the_others() {
    // "If bit 7 is a 1, then any bit 6-0 in your own mask byte which is set
    // to a 1 sets the corresponding bit in the MASK register. Any bit that
    // you have set to a 0 causes the MASK register bit to remain in its
    // current state."
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TA);
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    // Both are enabled now.
    cia.pulse_flag();
    assert!(cia.irq());
    cia.read(reg::ICR);
    fire(&mut cia, icr::TA);
    assert!(cia.irq());
    cia.read(reg::ICR);
    // And no other.
    fire(&mut cia, icr::TB);
    fire(&mut cia, icr::SP);
    fire(&mut cia, icr::ALRM);
    assert!(!cia.irq());
}

#[test]
fn writing_with_bit_7_clear_clears_the_mask_bits_written_as_1_and_keeps_the_others() {
    // "If bit 7 is a 0, then any bit 6-0 in your own mask byte which is set
    // to a 1 clears the corresponding bit in the MASK register. Again, any
    // 0 bit in your own mask byte causes no change".
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TA | icr::TB | icr::FLG);
    cia.write(reg::ICR, icr::TB);
    fire(&mut cia, icr::TB);
    assert!(!cia.irq(), "timer B was disabled");
    assert_eq!(cia.read(reg::ICR), icr::TB);
    cia.pulse_flag();
    assert!(cia.irq(), "FLAG is still enabled");
    cia.read(reg::ICR);
    fire(&mut cia, icr::TA);
    assert!(cia.irq(), "timer A is still enabled");
}

#[test]
fn writing_zero_bits_changes_nothing_in_the_mask() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.write(reg::ICR, icr::SET_CLEAR);
    cia.write(reg::ICR, 0x00);
    cia.pulse_flag();
    assert!(cia.irq());
}

#[test]
fn the_sequence_of_the_manuals_example_enables_timer_a_alone() {
    // "Suppose you want to set the Timer A interrupt bit (enable the Timer
    // A interrupt), but want to be sure that all other interrupts are
    // cleared": move.b #%01111110,ciaicr(a0), then
    // move.b #%10000001,ciaicr(a0).
    let mut cia = Cia::new();
    cia.write(reg::ICR, 0xFF);
    cia.write(reg::ICR, 0b0111_1110);
    cia.write(reg::ICR, 0b1000_0001);
    for source in [icr::TB, icr::ALRM, icr::SP, icr::FLG] {
        fire(&mut cia, source);
        assert!(!cia.irq(), "{source:#04x}");
    }
    fire(&mut cia, icr::TA);
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::SOURCES);
}

#[test]
fn the_mask_is_write_only() {
    // "The interrupt control register consists of a write-only MASK
    // register and a read-only DATA register."
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::SOURCES);
    assert_eq!(cia.read(reg::ICR), 0);
}

#[test]
fn reading_does_not_change_the_mask() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.read(reg::ICR);
    cia.pulse_flag();
    assert!(cia.irq());
}

#[test]
fn polled_and_enabled_sources_can_be_mixed() {
    // "it is easily possible to intermix polled and direct interrupt
    // service methods": the disabled source shows up in the same read,
    // without having requested the interrupt itself.
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TA);
    cia.pulse_flag();
    assert!(!cia.irq());
    fire(&mut cia, icr::TA);
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::TA | icr::FLG);
}

#[test]
fn enabling_a_source_that_is_already_pending_requests_the_interrupt() {
    // Model. See `write_icr_mask` in the module.
    let mut cia = Cia::new();
    cia.pulse_flag();
    assert!(!cia.irq());
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TA);
    assert!(!cia.irq(), "a different source was enabled");
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::FLG);
}

#[test]
fn disabling_a_source_does_not_withdraw_a_request_already_made() {
    // Model: only the read clears IR.
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    cia.pulse_flag();
    cia.write(reg::ICR, icr::SOURCES);
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::FLG);
    assert!(!cia.irq());
}

#[test]
fn flag_sets_its_bit_on_every_negative_edge() {
    // "Any negative transition on FLAG will set the FLAG interrupt bit."
    let mut cia = Cia::new();
    cia.pulse_flag();
    cia.pulse_flag();
    assert_eq!(cia.read(reg::ICR), icr::FLG);
    assert_eq!(cia.read(reg::ICR), 0);
    cia.pulse_flag();
    assert_eq!(cia.read(reg::ICR), icr::FLG);
}

#[test]
fn a_timer_interrupt_is_requested_in_the_cycle_of_the_underflow() {
    // Model: no delay between the underflow and the IRQ pin.
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TA);
    set_timer_a(&mut cia, 20);
    cia.write(reg::CRA, cr::START);
    ticks(&mut cia, 20);
    assert!(!cia.irq());
    cia.tick();
    assert!(cia.irq());
}

#[test]
fn a_continuous_timer_requests_again_after_each_read() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TB);
    set_timer_b(&mut cia, 9);
    cia.write(reg::CRB, cr::START);
    for _ in 0..4 {
        ticks(&mut cia, 9);
        assert!(!cia.irq());
        cia.tick();
        assert!(cia.irq());
        assert_eq!(cia.read(reg::ICR), icr::IR | icr::TB);
    }
}

#[test]
fn an_unread_underflow_is_not_lost_and_not_doubled() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 4);
    cia.write(reg::CRA, cr::START);
    ticks(&mut cia, 23);
    assert_eq!(cia.read(reg::ICR), icr::TA);
    assert_eq!(cia.read(reg::ICR), 0);
}
