//! The serial port of the 8520: the shift register, SP and CNT.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F,
//! "Serial Shift Register (SDR)" with "Input Mode", "Output Mode" and
//! "Bidirectional Feature".
//!
//! Timing model for output mode, as documented in the module (the manual
//! gives the sequence but not the cycles): every underflow of timer A is
//! half a period of the shift clock. With a byte waiting, underflows 1, 3,
//! ... 15 pull CNT low and put the next bit on SP; underflows 2, 4, ... 16
//! let CNT go high; the interrupt comes with underflow 16.

mod cia_common;

use cia_common::{Rng, pulse_cnt, set_timer_a, set_timer_b, shift_in_byte, ticks, timer_b};
use ramona_core::cia::{Cia, cr, icr, reg};

// ----------------------------------------------------------------------
// Input mode
// ----------------------------------------------------------------------

#[test]
fn input_mode_shifts_sp_in_on_the_rising_edge_of_cnt_most_significant_bit_first() {
    // "In input mode, data on the SP pin is shifted into the shift register
    // on the rising edge of the signal applied to the CNT pin. After eight
    // CNT pulses, the data in the shift register is dumped into the serial
    // data register and an interrupt is generated." "SDR data is shifted
    // out MSB first. Serial input data should appear in this same format."
    let mut cia = Cia::new();
    let bits = [true, false, true, true, false, false, true, false];
    for (index, bit) in bits.into_iter().enumerate() {
        assert_eq!(cia.peek(reg::ICR), 0, "before bit {index}");
        assert_eq!(cia.peek(reg::SDR), 0, "before bit {index}");
        cia.set_sp(bit);
        cia.set_cnt(false);
        assert_eq!(cia.peek(reg::ICR), 0, "the falling edge shifts nothing");
        cia.set_cnt(true);
    }
    assert_eq!(cia.read(reg::SDR), 0b1011_0010);
    assert_eq!(cia.read(reg::ICR), icr::SP);
}

#[test]
fn every_byte_value_is_received_as_sent() {
    let mut cia = Cia::new();
    for byte in 0..=255 {
        shift_in_byte(&mut cia, byte);
        assert_eq!(cia.read(reg::ICR), icr::SP);
        assert_eq!(cia.read(reg::SDR), byte);
    }
}

#[test]
fn the_serial_data_register_keeps_a_byte_until_the_next_one_is_complete() {
    let mut cia = Cia::new();
    shift_in_byte(&mut cia, 0x5A);
    cia.read(reg::ICR);
    // Seven bits of the next byte.
    for _ in 0..7 {
        cia.set_sp(true);
        pulse_cnt(&mut cia);
        assert_eq!(cia.read(reg::SDR), 0x5A);
        assert_eq!(cia.read(reg::ICR), 0);
    }
    cia.set_sp(false);
    pulse_cnt(&mut cia);
    assert_eq!(cia.read(reg::SDR), 0xFE);
    assert_eq!(cia.read(reg::ICR), icr::SP);
}

#[test]
fn sp_is_sampled_at_the_rising_edge_only() {
    let mut cia = Cia::new();
    for bit in 0..8 {
        // The data line is wrong except at the moment of the rising edge.
        let wanted = bit % 3 == 0;
        cia.set_sp(!wanted);
        cia.set_cnt(false);
        cia.set_sp(wanted);
        cia.set_cnt(true);
        cia.set_sp(!wanted);
    }
    assert_eq!(cia.read(reg::SDR), 0b1001_0010);
}

#[test]
fn the_clock_of_the_chip_plays_no_part_in_receiving() {
    let mut cia = Cia::new();
    for bit in (0..8).rev() {
        cia.set_sp(0x3C & (1 << bit) != 0);
        cia.set_cnt(false);
        cia.advance(1000);
        cia.set_cnt(true);
        cia.advance(1000);
    }
    assert_eq!(cia.read(reg::SDR), 0x3C);
    assert_eq!(cia.read(reg::ICR), icr::SP);
}

#[test]
fn a_received_byte_requests_an_interrupt_when_enabled() {
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::SP);
    for bit in 0..8 {
        assert!(!cia.irq(), "bit {bit}");
        cia.set_sp(true);
        pulse_cnt(&mut cia);
    }
    assert!(cia.irq());
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::SP);
}

#[test]
fn in_input_mode_the_chip_leaves_sp_and_cnt_alone() {
    let mut cia = Cia::new();
    shift_in_byte(&mut cia, 0x00);
    assert!(cia.sp_output());
    assert!(cia.cnt_output());
    // Timer A running does not make it send.
    set_timer_a(&mut cia, 1);
    cia.write(reg::CRA, cr::START);
    cia.write(reg::SDR, 0x00);
    for _ in 0..100 {
        cia.tick();
        assert!(cia.sp_output());
        assert!(cia.cnt_output());
    }
    assert_eq!(cia.read(reg::ICR), icr::SP | icr::TA);
}

#[test]
fn a_write_to_the_serial_data_register_in_input_mode_is_replaced_by_the_next_byte() {
    let mut cia = Cia::new();
    cia.write(reg::SDR, 0x77);
    assert_eq!(cia.read(reg::SDR), 0x77);
    shift_in_byte(&mut cia, 0x18);
    assert_eq!(cia.read(reg::SDR), 0x18);
}

// ----------------------------------------------------------------------
// Output mode
// ----------------------------------------------------------------------

/// What one underflow of timer A did to the two serial pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    cnt: bool,
    sp: bool,
    interrupt: bool,
}

/// A chip in output mode with timer A running continuously with the given
/// latch value, the way the manual says to set it up: "To begin
/// transmission, you must first set up Timer A in continuous mode, and
/// start the timer."
fn sender(latch: u16) -> Cia {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, latch);
    cia.write(reg::CRA, cr::START | cr::CRA_SPMODE);
    cia
}

/// Runs the chip for `count` underflows of timer A (latch value `latch`,
/// in phase with the start of the timer) and returns the state of the
/// serial pins after each. Checks that nothing changes in between.
fn underflows(cia: &mut Cia, latch: u16, count: usize) -> Vec<Step> {
    let mut steps = Vec::new();
    for _ in 0..count {
        let before = (cia.cnt_output(), cia.sp_output());
        for _ in 0..latch {
            cia.tick();
            assert_eq!((cia.cnt_output(), cia.sp_output()), before);
            assert_eq!(cia.peek(reg::ICR), 0);
        }
        cia.tick();
        let data = cia.read(reg::ICR);
        assert_eq!(data & icr::TA, icr::TA, "timer A underflows here");
        steps.push(Step {
            cnt: cia.cnt_output(),
            sp: cia.sp_output(),
            interrupt: data & icr::SP != 0,
        });
    }
    steps
}

/// The byte a receiver sees in sixteen steps: SP sampled at each rising
/// edge of CNT.
fn received(steps: &[Step]) -> u8 {
    assert_eq!(steps.len(), 16);
    let mut byte = 0;
    for pair in steps.chunks(2) {
        assert!(!pair[0].cnt, "first half of a bit: CNT low");
        assert!(pair[1].cnt, "second half of a bit: CNT high");
        // "Data shifted out becomes valid on the next falling edge of CNT
        // and remains valid until the next falling edge."
        assert_eq!(pair[0].sp, pair[1].sp);
        byte = (byte << 1) | u8::from(pair[1].sp);
    }
    byte
}

#[test]
fn output_mode_sends_the_byte_most_significant_bit_first_on_timer_a_underflows() {
    // "Transmission will start following a write to the serial data
    // register. The clock signal derived from Timer A appears as an output
    // on the CNT pin. The data in the serial data register will be loaded
    // into the shift register, then shifted out to the SP pin when a CNT
    // pulse occurs."
    let mut cia = sender(3);
    assert!(cia.cnt_output(), "CNT idles high");
    cia.write(reg::SDR, 0b1011_0010);
    let steps = underflows(&mut cia, 3, 16);
    let levels: Vec<(bool, bool)> = steps.iter().map(|step| (step.cnt, step.sp)).collect();
    let (low, high) = (false, true);
    assert_eq!(
        levels,
        [
            (low, true),
            (high, true),
            (low, false),
            (high, false),
            (low, true),
            (high, true),
            (low, true),
            (high, true),
            (low, false),
            (high, false),
            (low, false),
            (high, false),
            (low, true),
            (high, true),
            (low, false),
            (high, false),
        ]
    );
    assert_eq!(received(&steps), 0b1011_0010);
}

#[test]
fn the_interrupt_comes_after_eight_cnt_pulses() {
    // "After eight CNT pulses, an interrupt is generated to indicate that
    // more data can be sent."
    let mut cia = sender(5);
    cia.write(reg::SDR, 0xFF);
    let steps = underflows(&mut cia, 5, 16);
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(step.interrupt, index == 15, "underflow {}", index + 1);
    }
}

#[test]
fn the_bit_rate_is_half_the_underflow_rate_of_timer_a() {
    // "Data is shifted out on the SP pin at 1/2 the underflow rate of Timer
    // A."
    for latch in [0u16, 1, 2, 10, 357] {
        let mut cia = sender(latch);
        cia.write(reg::ICR, icr::SET_CLEAR | icr::SP);
        cia.write(reg::SDR, 0x81);
        // Eight bits at two underflows each, an underflow every latch + 1
        // cycles.
        let cycles = 16 * (u32::from(latch) + 1);
        ticks(&mut cia, cycles - 1);
        assert!(!cia.irq(), "latch {latch}");
        cia.tick();
        assert!(cia.irq(), "latch {latch}");
        assert_eq!(cia.read(reg::ICR), icr::IR | icr::SP | icr::TA);
    }
}

#[test]
fn every_byte_value_is_sent_correctly() {
    let mut cia = sender(0);
    for byte in 0..=255 {
        cia.write(reg::SDR, byte);
        let steps = underflows(&mut cia, 0, 16);
        assert_eq!(received(&steps), byte);
        assert!(steps[15].interrupt);
    }
}

#[test]
fn after_the_byte_cnt_stays_high_and_sp_keeps_the_last_bit() {
    // "If no further data is to be transmitted after the eighth CNT pulse,
    // CNT will return high and SP will remain at the level of the last data
    // bit transmitted."
    for (byte, last) in [(0xFEu8, false), (0x01u8, true)] {
        let mut cia = sender(2);
        cia.write(reg::SDR, byte);
        underflows(&mut cia, 2, 16);
        for step in underflows(&mut cia, 2, 40) {
            assert_eq!(
                step,
                Step {
                    cnt: true,
                    sp: last,
                    interrupt: false
                }
            );
        }
    }
}

#[test]
fn a_byte_written_during_transmission_follows_without_a_gap() {
    // "If the serial data register was reloaded with new information prior
    // to this interrupt, the new data will automatically be loaded into the
    // shift register and transmission will continue."
    let mut cia = sender(1);
    cia.write(reg::SDR, 0xC5);
    let first_half = underflows(&mut cia, 1, 7);
    cia.write(reg::SDR, 0x3A);
    let second_half = underflows(&mut cia, 1, 9);
    let first: Vec<Step> = first_half.into_iter().chain(second_half).collect();
    assert_eq!(received(&first), 0xC5);
    assert!(first[15].interrupt);
    let second = underflows(&mut cia, 1, 16);
    assert_eq!(received(&second), 0x3A);
    assert!(second[15].interrupt);
    // Nothing more was written: the line is idle now.
    for step in underflows(&mut cia, 1, 20) {
        assert!(step.cnt && !step.interrupt);
    }
}

#[test]
fn staying_one_byte_ahead_gives_continuous_transmission() {
    // The data sheet of the 6526 adds: "If the microprocessor stays one
    // byte ahead of the shift register, transmission will be continuous."
    let message = [0x00u8, 0xFF, 0xA5, 0x5A, 0x01, 0x80];
    let mut cia = sender(4);
    cia.write(reg::SDR, message[0]);
    for (index, byte) in message.into_iter().enumerate() {
        // Queue the next byte as soon as this one has started.
        let start = underflows(&mut cia, 4, 1);
        if let Some(next) = message.get(index + 1) {
            cia.write(reg::SDR, *next);
        }
        let rest = underflows(&mut cia, 4, 15);
        let steps: Vec<Step> = start.into_iter().chain(rest).collect();
        assert_eq!(received(&steps), byte, "byte {index}");
        assert!(steps[15].interrupt, "byte {index}");
    }
}

#[test]
fn nothing_is_sent_without_a_write_to_the_serial_data_register() {
    let mut cia = sender(1);
    for step in underflows(&mut cia, 1, 50) {
        assert!(step.cnt);
        assert!(!step.interrupt);
    }
}

#[test]
fn a_byte_written_while_timer_a_is_stopped_waits_for_the_timer() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 2);
    cia.write(reg::CRA, cr::CRA_SPMODE);
    cia.write(reg::SDR, 0x96);
    ticks(&mut cia, 500);
    assert!(cia.cnt_output());
    assert_eq!(cia.read(reg::ICR), 0);
    cia.write(reg::CRA, cr::CRA_SPMODE | cr::START);
    let steps = underflows(&mut cia, 2, 16);
    assert_eq!(received(&steps), 0x96);
}

#[test]
fn the_serial_data_register_reads_back_the_byte_written_in_output_mode() {
    let mut cia = sender(3);
    cia.write(reg::SDR, 0x4D);
    assert_eq!(cia.read(reg::SDR), 0x4D);
    underflows(&mut cia, 3, 16);
    assert_eq!(cia.read(reg::SDR), 0x4D);
}

#[test]
fn in_output_mode_pulses_on_cnt_from_outside_shift_nothing_in() {
    let mut cia = sender(1000);
    cia.write(reg::CRA, cr::CRA_SPMODE);
    cia.set_sp(true);
    for _ in 0..20 {
        pulse_cnt(&mut cia);
    }
    assert_eq!(cia.read(reg::ICR), 0);
    assert_eq!(cia.read(reg::SDR), 0);
}

#[test]
fn the_end_of_a_byte_is_announced_by_cycles_until_event() {
    let mut cia = sender(99);
    cia.write(reg::SDR, 0x0F);
    let mut cycles = 0;
    while cia.peek(reg::ICR) & icr::SP == 0 {
        let step = cia.cycles_until_event().expect("timer A is running");
        cia.advance(step);
        cycles += step;
        assert!(cycles <= 1600);
    }
    assert_eq!(cycles, 1600);
}

// ----------------------------------------------------------------------
// Switching between the modes
// ----------------------------------------------------------------------

#[test]
fn switching_to_output_mode_and_back_pulses_sp_low() {
    // This is how the keyboard is acknowledged. HRM, chapter 8, "The
    // Keyboard": "This handshake is issued by the processor pulsing the SP
    // line low then high." Model: nothing has been sent since the reset, so
    // the output level is low.
    let mut cia = Cia::new();
    assert!(cia.sp_output());
    cia.write(reg::CRA, cr::CRA_SPMODE);
    assert!(!cia.sp_output());
    assert!(cia.cnt_output(), "the clock line is not touched");
    cia.write(reg::CRA, 0);
    assert!(cia.sp_output());
}

#[test]
fn the_level_of_the_last_bit_sent_returns_with_output_mode() {
    // Model. See `write_cra` in the module.
    let mut cia = sender(0);
    cia.write(reg::SDR, 0x01);
    ticks(&mut cia, 16);
    assert!(cia.sp_output());
    cia.write(reg::CRA, cr::START);
    assert!(cia.sp_output(), "input mode: released");
    cia.write(reg::CRA, cr::START | cr::CRA_SPMODE);
    assert!(cia.sp_output(), "the last bit sent was 1");
    cia.write(reg::SDR, 0x00);
    ticks(&mut cia, 16);
    cia.write(reg::CRA, cr::START);
    assert!(cia.sp_output(), "input mode: released");
    cia.write(reg::CRA, cr::START | cr::CRA_SPMODE);
    assert!(!cia.sp_output(), "the last bit sent was 0");
}

#[test]
fn a_change_of_mode_abandons_a_byte_that_is_partly_received() {
    // Model. See `write_cra` in the module.
    let mut cia = Cia::new();
    cia.set_sp(true);
    for _ in 0..5 {
        pulse_cnt(&mut cia);
    }
    cia.write(reg::CRA, cr::CRA_SPMODE);
    cia.write(reg::CRA, 0);
    shift_in_byte(&mut cia, 0x21);
    assert_eq!(cia.read(reg::ICR), icr::SP);
    assert_eq!(cia.read(reg::SDR), 0x21);
    // And exactly eight more for the next byte.
    shift_in_byte(&mut cia, 0x43);
    assert_eq!(cia.read(reg::ICR), icr::SP);
    assert_eq!(cia.read(reg::SDR), 0x43);
}

#[test]
fn a_change_of_mode_abandons_a_byte_that_is_partly_sent() {
    // Model. See `write_cra` in the module.
    let mut cia = sender(0);
    cia.write(reg::SDR, 0xAA);
    // Five underflows: CNT is low, in the middle of the third bit.
    ticks(&mut cia, 5);
    assert!(!cia.cnt_output());
    cia.write(reg::SDR, 0x55);
    cia.write(reg::CRA, cr::START);
    assert!(cia.cnt_output(), "CNT is released");
    cia.read(reg::ICR);
    cia.write(reg::CRA, cr::START | cr::CRA_SPMODE);
    // Neither the rest of the byte nor the waiting byte is sent.
    for _ in 0..100 {
        cia.tick();
        assert!(cia.cnt_output());
    }
    assert_eq!(cia.read(reg::ICR), icr::TA);
    // A new byte starts cleanly.
    cia.write(reg::SDR, 0xE7);
    let steps = underflows(&mut cia, 0, 16);
    assert_eq!(received(&steps), 0xE7);
}

#[test]
fn releasing_cnt_by_a_change_of_mode_shifts_no_bit_in() {
    // Model. See `write_cra` in the module.
    let mut cia = sender(0);
    cia.write(reg::SDR, 0xAA);
    ticks(&mut cia, 1);
    assert!(!cia.cnt_output());
    cia.write(reg::CRA, 0);
    cia.read(reg::ICR);
    shift_in_byte(&mut cia, 0x9C);
    assert_eq!(cia.read(reg::ICR), icr::SP);
    assert_eq!(cia.read(reg::SDR), 0x9C);
}

#[test]
fn releasing_cnt_by_a_change_of_mode_completes_no_byte() {
    // Model. Seven bits and the first half of the eighth have been sent
    // when the port is switched to input mode. CNT goes high because the
    // chip lets go of it, and that must not count as the eighth bit of
    // anything.
    let mut cia = sender(0);
    cia.write(reg::SDR, 0xFF);
    ticks(&mut cia, 15);
    assert!(!cia.cnt_output());
    assert_eq!(cia.read(reg::ICR), icr::TA);
    cia.write(reg::CRA, 0);
    assert!(cia.cnt_output());
    assert_eq!(cia.read(reg::ICR), 0);
    assert_eq!(cia.read(reg::SDR), 0xFF, "still the byte that was written");
}

// ----------------------------------------------------------------------
// The open-drain bus
// ----------------------------------------------------------------------

/// Carries the serial pins of `master` over to `slave`, data before clock.
fn connect(master: &Cia, slave: &mut Cia) {
    slave.set_sp(master.sp_output());
    slave.set_cnt(master.cnt_output());
}

#[test]
fn one_chip_can_send_to_another_over_sp_and_cnt() {
    // "The bidirectional capability of the shift register and CNT clock
    // allows many 8520s to be connected to a common serial communications
    // bus on which one 8520 acts as a master, sourcing data and shift
    // clock, while all other 8520 chips act as slaves."
    let mut rng = Rng::new(99);
    let mut master = sender(2);
    let mut slave = Cia::new();
    slave.write(reg::ICR, icr::SET_CLEAR | icr::SP);
    connect(&master, &mut slave);
    for _ in 0..50 {
        let byte = rng.byte();
        master.write(reg::SDR, byte);
        let mut cycles = 0;
        while master.read(reg::ICR) & icr::SP == 0 {
            master.tick();
            slave.tick();
            connect(&master, &mut slave);
            cycles += 1;
            assert!(cycles <= 48);
        }
        assert_eq!(cycles, 48);
        // Both chips signal the byte at the same moment: full and empty.
        assert!(slave.irq());
        assert_eq!(slave.read(reg::ICR), icr::IR | icr::SP);
        assert_eq!(slave.read(reg::SDR), byte);
    }
}

#[test]
fn a_timer_counting_cnt_sees_the_shift_clock_the_chip_sends() {
    // Model: the timers look at the CNT pin, whoever drives it. See
    // `cnt_pin_changed` in the module.
    let mut cia = sender(0);
    set_timer_b(&mut cia, 100);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_CNT);
    cia.write(reg::SDR, 0x00);
    ticks(&mut cia, 16);
    assert_eq!(timer_b(&cia), 92);
    ticks(&mut cia, 16);
    assert_eq!(timer_b(&cia), 92);
}

#[test]
fn cnt_is_the_wired_and_of_the_chip_and_the_outside() {
    // "Both CNT and SP outputs are open drain to allow such a common bus."
    // While something outside holds CNT low, the shift clock of the chip
    // makes no edge on the pin.
    let mut cia = sender(0);
    set_timer_b(&mut cia, 100);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_CNT);
    cia.set_cnt(false);
    cia.write(reg::SDR, 0x00);
    ticks(&mut cia, 16);
    assert_eq!(timer_b(&cia), 100);
    // Released while the chip does not pull the line low: one edge.
    cia.set_cnt(true);
    assert_eq!(timer_b(&cia), 99);
    // While the chip holds the line low, the outside cannot make an edge.
    cia.write(reg::SDR, 0x00);
    cia.tick();
    assert!(!cia.cnt_output());
    pulse_cnt(&mut cia);
    assert_eq!(timer_b(&cia), 99);
}

#[test]
fn a_one_shot_underflow_of_timer_a_clocks_the_port_too() {
    // Model. See `shift_out_clock` in the module.
    let mut cia = Cia::new();
    cia.write(reg::CRA, cr::CRA_SPMODE | cr::RUNMODE);
    cia.write(reg::SDR, 0x80);
    set_timer_a(&mut cia, 0);
    cia.tick();
    assert!(!cia.cnt_output());
    assert!(cia.sp_output());
    ticks(&mut cia, 10);
    assert!(!cia.cnt_output(), "the timer has stopped");
    set_timer_a(&mut cia, 0);
    cia.tick();
    assert!(cia.cnt_output());
}
