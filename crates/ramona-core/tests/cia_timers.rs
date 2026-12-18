//! The two interval timers of the 8520.
//!
//! Source: "Amiga Hardware Reference Manual", 3rd edition, Appendix F,
//! "Interval Timers (Timer A, Timer B)", "Input Modes" and "Control
//! Registers".
//!
//! Counting model, as documented in the module (the manual does not fix the
//! cycle): a write takes effect with the next cycle, and the count pulse
//! that finds the counter at 0 is the underflow. A timer loaded with N and
//! then started underflows on cycle N + 1, and every N + 1 cycles after
//! that in continuous mode.

mod cia_common;

use cia_common::{Rng, pulse_cnt, set_timer_a, set_timer_b, ticks, timer_a, timer_b};
use ramona_core::cia::{Cia, cr, icr, reg};

const PB6: u8 = 0x40;
const PB7: u8 = 0x80;

/// Which timer a test that applies to both is about.
#[derive(Clone, Copy, Debug)]
enum Which {
    A,
    B,
}

const BOTH: [Which; 2] = [Which::A, Which::B];

impl Which {
    fn control(self) -> u8 {
        match self {
            Which::A => reg::CRA,
            Which::B => reg::CRB,
        }
    }

    fn low(self) -> u8 {
        match self {
            Which::A => reg::TALO,
            Which::B => reg::TBLO,
        }
    }

    fn high(self) -> u8 {
        match self {
            Which::A => reg::TAHI,
            Which::B => reg::TBHI,
        }
    }

    fn interrupt(self) -> u8 {
        match self {
            Which::A => icr::TA,
            Which::B => icr::TB,
        }
    }

    fn pin(self) -> u8 {
        match self {
            Which::A => PB6,
            Which::B => PB7,
        }
    }

    fn set(self, cia: &mut Cia, value: u16) {
        cia.write(self.low(), value.to_le_bytes()[0]);
        cia.write(self.high(), value.to_le_bytes()[1]);
    }

    fn counter(self, cia: &Cia) -> u16 {
        u16::from_le_bytes([cia.peek(self.low()), cia.peek(self.high())])
    }
}

/// Ticks until the interrupt data register shows `source`, and returns the
/// number of ticks. Reads the register after every tick, which clears it.
fn ticks_until(cia: &mut Cia, source: u8, limit: u32) -> u32 {
    for n in 1..=limit {
        cia.tick();
        if cia.read(reg::ICR) & source != 0 {
            return n;
        }
    }
    panic!("no interrupt bit {source:#04x} within {limit} ticks");
}

// ----------------------------------------------------------------------
// Latch and counter
// ----------------------------------------------------------------------

#[test]
fn writing_the_low_byte_alone_does_not_change_the_counter() {
    // "Data written to the timer is latched into the timer latch, while
    // data read from the timer is the present contents of the timer
    // counter."
    for which in BOTH {
        let mut cia = Cia::new();
        cia.write(which.low(), 0x34);
        assert_eq!(which.counter(&cia), 0x0000, "{which:?}");
    }
}

#[test]
fn writing_the_high_byte_while_stopped_loads_the_counter() {
    // "The timer latch is loaded into the timer ... following a write to
    // the high byte of the prescalar while the timer is stopped."
    for which in BOTH {
        let mut cia = Cia::new();
        cia.write(which.low(), 0x34);
        cia.write(which.high(), 0x12);
        assert_eq!(which.counter(&cia), 0x1234, "{which:?}");
        assert_eq!(cia.read(which.low()), 0x34);
        assert_eq!(cia.read(which.high()), 0x12);
        // The timer is still stopped (continuous mode).
        assert_eq!(cia.read(which.control()) & cr::START, 0);
        ticks(&mut cia, 50);
        assert_eq!(which.counter(&cia), 0x1234);
    }
}

#[test]
fn the_high_byte_write_uses_the_low_byte_already_in_the_latch() {
    for which in BOTH {
        let mut cia = Cia::new();
        // After a reset the latch is $FFFF.
        cia.write(which.high(), 0x12);
        assert_eq!(which.counter(&cia), 0x12FF, "{which:?}");
    }
}

#[test]
fn writing_the_high_byte_while_running_loads_only_the_latch() {
    // "If the timer is running, a write to the high byte will load the
    // timer latch but not the counter."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 100);
        cia.write(which.control(), cr::START);
        ticks(&mut cia, 10);
        assert_eq!(which.counter(&cia), 90, "{which:?}");
        which.set(&mut cia, 0x0205);
        assert_eq!(which.counter(&cia), 90);
        // 90 more cycles bring the counter to 0; the next one underflows
        // and reloads from the new latch value.
        ticks(&mut cia, 90);
        assert_eq!(which.counter(&cia), 0);
        assert_eq!(cia.read(reg::ICR), 0);
        cia.tick();
        assert_eq!(which.counter(&cia), 0x0205);
        assert_eq!(cia.read(reg::ICR), which.interrupt());
    }
}

#[test]
fn the_counter_counts_down_by_one_each_cycle() {
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 0x0102);
        cia.write(which.control(), cr::START);
        for expected in (0..0x0102u16).rev() {
            cia.tick();
            assert_eq!(which.counter(&cia), expected, "{which:?}");
            // The two bytes are read separately.
            assert_eq!(cia.read(which.low()), expected.to_le_bytes()[0]);
            assert_eq!(cia.read(which.high()), expected.to_le_bytes()[1]);
        }
    }
}

// ----------------------------------------------------------------------
// Underflow, continuous mode
// ----------------------------------------------------------------------

#[test]
fn the_first_underflow_comes_one_cycle_after_the_counter_reaches_zero() {
    for which in BOTH {
        for n in [0u16, 1, 2, 3, 7, 255, 256, 1000, 0xFFFF] {
            let mut cia = Cia::new();
            which.set(&mut cia, n);
            cia.write(which.control(), cr::START);
            ticks(&mut cia, u32::from(n));
            assert_eq!(which.counter(&cia), 0, "{which:?} {n}");
            assert_eq!(cia.peek(reg::ICR), 0, "{which:?} {n}");
            cia.tick();
            assert_eq!(cia.read(reg::ICR), which.interrupt(), "{which:?} {n}");
            // "reload the latched value"
            assert_eq!(which.counter(&cia), n, "{which:?} {n}");
        }
    }
}

#[test]
fn continuous_mode_repeats_with_a_period_of_latch_plus_one() {
    // "In continuous mode, the timer will count down from the latched value
    // to zero, generate an interrupt, reload the latched value, and repeat
    // the procedure continuously."
    for which in BOTH {
        for n in [0u16, 1, 2, 9, 300] {
            let mut cia = Cia::new();
            which.set(&mut cia, n);
            cia.write(which.control(), cr::START);
            for round in 0..6 {
                assert_eq!(
                    ticks_until(&mut cia, which.interrupt(), 100_000),
                    u32::from(n) + 1,
                    "{which:?} {n} round {round}"
                );
            }
            // The start bit stays set.
            assert_eq!(cia.read(which.control()) & cr::START, cr::START);
        }
    }
}

#[test]
fn a_latch_of_zero_underflows_on_every_cycle() {
    // Model. See `Timer::count` in the module.
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 0);
    cia.write(reg::CRA, cr::START);
    for _ in 0..20 {
        cia.tick();
        assert_eq!(cia.read(reg::ICR), icr::TA);
        assert_eq!(timer_a(&cia), 0);
    }
}

#[test]
fn underflow_counts_match_a_closed_form_for_random_latch_values() {
    // After t cycles a continuous timer with latch value n has underflowed
    // t / (n + 1) times and shows n - t % (n + 1).
    let mut rng = Rng::new(7);
    for case in 0..300 {
        let which = BOTH[(case % 2) as usize];
        let n = match rng.below(3) {
            0 => rng.below(8),
            1 => rng.below(300),
            _ => rng.below(0x1_0000),
        };
        let t = rng.below(4000);
        let mut cia = Cia::new();
        which.set(&mut cia, n as u16);
        cia.write(which.control(), cr::START);
        let mut underflows = 0;
        for _ in 0..t {
            cia.tick();
            if cia.read(reg::ICR) & which.interrupt() != 0 {
                underflows += 1;
            }
        }
        assert_eq!(underflows, t / (n + 1), "{which:?} n={n} t={t}");
        assert_eq!(
            u32::from(which.counter(&cia)),
            n - t % (n + 1),
            "{which:?} n={n} t={t}"
        );
    }
}

#[test]
fn the_two_timers_run_independently() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 6);
    set_timer_b(&mut cia, 9);
    cia.write(reg::CRA, cr::START);
    cia.write(reg::CRB, cr::START);
    let mut seen = Vec::new();
    for tick in 1..=70 {
        cia.tick();
        let data = cia.read(reg::ICR);
        if data != 0 {
            seen.push((tick, data));
        }
    }
    let both = icr::TA | icr::TB;
    assert_eq!(
        seen,
        [
            (7, icr::TA),
            (10, icr::TB),
            (14, icr::TA),
            (20, icr::TB),
            (21, icr::TA),
            (28, icr::TA),
            (30, icr::TB),
            (35, icr::TA),
            (40, icr::TB),
            (42, icr::TA),
            (49, icr::TA),
            (50, icr::TB),
            (56, icr::TA),
            (60, icr::TB),
            (63, icr::TA),
            (70, both),
        ]
    );
}

// ----------------------------------------------------------------------
// Start and stop
// ----------------------------------------------------------------------

#[test]
fn a_stopped_timer_does_not_count() {
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 5);
        ticks(&mut cia, 100);
        assert_eq!(which.counter(&cia), 5, "{which:?}");
        assert_eq!(cia.read(reg::ICR), 0);
    }
}

#[test]
fn stopping_holds_the_counter_and_starting_again_continues_from_there() {
    // "A control bit allows the timer to be started or stopped by the
    // microprocessor at any time."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 50);
        cia.write(which.control(), cr::START);
        ticks(&mut cia, 20);
        cia.write(which.control(), 0);
        assert_eq!(cia.read(which.control()), 0);
        ticks(&mut cia, 500);
        assert_eq!(which.counter(&cia), 30, "{which:?}");
        assert_eq!(cia.read(reg::ICR), 0);
        cia.write(which.control(), cr::START);
        assert_eq!(cia.read(which.control()), cr::START);
        // 30 cycles to zero, one more for the underflow.
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 1000), 31);
    }
}

// ----------------------------------------------------------------------
// One-shot mode
// ----------------------------------------------------------------------

#[test]
fn one_shot_mode_underflows_once_reloads_and_stops() {
    // "In one-shot mode, the timer will count down from the latched value
    // to zero, generate an interrupt, reload the latched value, then stop."
    // Control register, bit 0: "This bit is automatically reset (= 0) when
    // underflow occurs during one-shot mode."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 12);
        cia.write(which.control(), cr::START | cr::RUNMODE);
        assert_eq!(cia.read(which.control()), cr::START | cr::RUNMODE);
        ticks(&mut cia, 12);
        assert_eq!(cia.read(which.control()), cr::START | cr::RUNMODE);
        assert_eq!(cia.read(reg::ICR), 0);
        cia.tick();
        assert_eq!(cia.read(reg::ICR), which.interrupt(), "{which:?}");
        assert_eq!(cia.read(which.control()), cr::RUNMODE);
        assert_eq!(which.counter(&cia), 12);
        ticks(&mut cia, 1000);
        assert_eq!(cia.read(reg::ICR), 0);
        assert_eq!(which.counter(&cia), 12);
    }
}

#[test]
fn one_shot_mode_can_be_started_again_with_the_start_bit() {
    // The manual's example restarts with "bset.b #0,ciacra(a4)".
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 12);
        cia.write(which.control(), cr::START | cr::RUNMODE);
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 100), 13);
        for _ in 0..3 {
            let control = cia.read(which.control());
            cia.write(which.control(), control | cr::START);
            assert_eq!(ticks_until(&mut cia, which.interrupt(), 100), 13);
        }
    }
}

#[test]
fn in_one_shot_mode_a_write_to_the_high_byte_loads_and_starts_the_timer() {
    // "In one-shot mode, a write to timer-high (register 5 for timer A,
    // register 7 for Timer B) will transfer the timer latch to the counter
    // and initiate counting regardless of the start bit."
    for which in BOTH {
        let mut cia = Cia::new();
        cia.write(which.control(), cr::RUNMODE);
        cia.write(which.low(), 0x20);
        ticks(&mut cia, 10);
        assert_eq!(which.counter(&cia), 0, "the low byte starts nothing");
        cia.write(which.high(), 0x01);
        assert_eq!(which.counter(&cia), 0x0120);
        // Model: the start bit shows that the timer runs.
        assert_eq!(cia.read(which.control()), cr::START | cr::RUNMODE);
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 1000), 0x0121);
        assert_eq!(cia.read(which.control()), cr::RUNMODE);
        // Every further write to the high byte is another shot.
        cia.write(which.high(), 0x00);
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 1000), 0x0021);
    }
}

#[test]
fn in_one_shot_mode_a_write_to_the_high_byte_reloads_a_running_timer() {
    // "... regardless of the start bit."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 40);
        cia.write(which.control(), cr::START | cr::RUNMODE);
        ticks(&mut cia, 30);
        assert_eq!(which.counter(&cia), 10);
        cia.write(which.high(), 0x00);
        assert_eq!(which.counter(&cia), 40, "{which:?}");
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 1000), 41);
    }
}

#[test]
fn in_continuous_mode_a_write_to_the_high_byte_does_not_start_the_timer() {
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 3);
        assert_eq!(cia.read(which.control()), 0, "{which:?}");
        ticks(&mut cia, 20);
        assert_eq!(cia.read(reg::ICR), 0);
    }
}

// ----------------------------------------------------------------------
// Force load
// ----------------------------------------------------------------------

#[test]
fn force_load_copies_the_latch_into_a_stopped_counter() {
    // "A strobe bit allows the timer latch to be loaded into the timer
    // counter at any time, whether the timer is running or not."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 500);
        cia.write(which.control(), cr::START);
        ticks(&mut cia, 100);
        cia.write(which.control(), 0);
        assert_eq!(which.counter(&cia), 400);
        cia.write(which.control(), cr::LOAD);
        assert_eq!(which.counter(&cia), 500, "{which:?}");
        // The strobe did not start the timer.
        ticks(&mut cia, 10);
        assert_eq!(which.counter(&cia), 500);
    }
}

#[test]
fn force_load_copies_the_latch_into_a_running_counter() {
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 500);
        cia.write(which.control(), cr::START);
        ticks(&mut cia, 100);
        // A new latch value, which a running timer does not take over by
        // itself.
        which.set(&mut cia, 20);
        assert_eq!(which.counter(&cia), 400);
        cia.write(which.control(), cr::START | cr::LOAD);
        assert_eq!(which.counter(&cia), 20, "{which:?}");
        assert_eq!(ticks_until(&mut cia, which.interrupt(), 100), 21);
    }
}

#[test]
fn the_load_bit_is_a_strobe_and_reads_back_zero() {
    // "this is a strobe input, there is no data storage; bit 4 will always
    // read back a zero and writing a 0 has no effect."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 77);
        cia.write(which.control(), cr::LOAD | cr::START);
        assert_eq!(cia.read(which.control()), cr::START, "{which:?}");
        ticks(&mut cia, 7);
        // Writing 0 to the bit does not load.
        cia.write(which.control(), cr::START);
        assert_eq!(which.counter(&cia), 70);
        // And the strobe is not remembered: the counter keeps running down.
        ticks(&mut cia, 7);
        assert_eq!(which.counter(&cia), 63);
    }
}

// ----------------------------------------------------------------------
// Control registers
// ----------------------------------------------------------------------

#[test]
fn control_register_a_stores_bits_6_5_and_3_to_0() {
    // "All unused register bits are unaffected by a write and forced to 0
    // on a read." Bit 7 of control register A is unused, bit 4 is the
    // strobe.
    let mut cia = Cia::new();
    for value in 0..=255u8 {
        let mut cia = cia.clone();
        cia.write(reg::CRA, value);
        assert_eq!(cia.read(reg::CRA), value & 0x6F, "{value:#04x}");
    }
    cia.write(reg::CRA, 0xFF);
    assert_eq!(cia.read(reg::CRA), 0x6F);
    cia.write(reg::CRA, 0x00);
    assert_eq!(cia.read(reg::CRA), 0x00);
}

#[test]
fn control_register_b_stores_all_bits_but_the_strobe() {
    let cia = Cia::new();
    for value in 0..=255u8 {
        let mut cia = cia.clone();
        cia.write(reg::CRB, value);
        assert_eq!(cia.read(reg::CRB), value & 0xEF, "{value:#04x}");
    }
}

#[test]
fn the_control_registers_are_independent() {
    let mut cia = Cia::new();
    cia.write(reg::CRA, cr::RUNMODE | cr::CRA_INMODE);
    assert_eq!(cia.read(reg::CRB), 0);
    cia.write(reg::CRB, cr::PBON | cr::CRB_ALARM);
    assert_eq!(cia.read(reg::CRA), cr::RUNMODE | cr::CRA_INMODE);
    assert_eq!(cia.read(reg::CRB), cr::PBON | cr::CRB_ALARM);
}

// ----------------------------------------------------------------------
// Input modes
// ----------------------------------------------------------------------

#[test]
fn timer_a_counts_positive_cnt_transitions_when_inmode_is_set() {
    // Control register A, INMODE: "1 = Timer A counts positive CNT
    // transitions, 0 = Timer A counts 02 pulses."
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 3);
    cia.write(reg::CRA, cr::START | cr::CRA_INMODE);
    // The clock does not count.
    ticks(&mut cia, 100);
    assert_eq!(timer_a(&cia), 3);
    // CNT is high after power-on. A falling edge does not count.
    cia.set_cnt(false);
    assert_eq!(timer_a(&cia), 3);
    // A rising edge does.
    cia.set_cnt(true);
    assert_eq!(timer_a(&cia), 2);
    // The level alone does not, and neither does repeating it.
    cia.set_cnt(true);
    ticks(&mut cia, 100);
    assert_eq!(timer_a(&cia), 2);
    pulse_cnt(&mut cia);
    pulse_cnt(&mut cia);
    assert_eq!(timer_a(&cia), 0);
    assert_eq!(cia.read(reg::ICR), 0);
    // The fourth pulse finds the counter at zero: underflow.
    pulse_cnt(&mut cia);
    assert_eq!(cia.read(reg::ICR), icr::TA);
    assert_eq!(timer_a(&cia), 3);
}

#[test]
fn timer_a_ignores_cnt_when_it_counts_the_clock_or_is_stopped() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 1000);
    cia.write(reg::CRA, cr::START);
    for _ in 0..10 {
        pulse_cnt(&mut cia);
    }
    assert_eq!(timer_a(&cia), 1000);
    cia.write(reg::CRA, cr::CRA_INMODE);
    for _ in 0..10 {
        pulse_cnt(&mut cia);
    }
    assert_eq!(timer_a(&cia), 1000);
}

#[test]
fn timer_b_mode_00_counts_the_clock() {
    // "CRB6 CRB5 = 0 0: Timer B counts 02 pulses"
    let mut cia = Cia::new();
    set_timer_b(&mut cia, 10);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_CLOCK);
    for _ in 0..5 {
        pulse_cnt(&mut cia);
    }
    assert_eq!(timer_b(&cia), 10);
    ticks(&mut cia, 4);
    assert_eq!(timer_b(&cia), 6);
}

#[test]
fn timer_b_mode_01_counts_positive_cnt_transitions() {
    // "0 1: Timer B counts positive CNT transitions"
    let mut cia = Cia::new();
    set_timer_b(&mut cia, 2);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_CNT);
    ticks(&mut cia, 50);
    assert_eq!(timer_b(&cia), 2);
    cia.set_cnt(false);
    assert_eq!(timer_b(&cia), 2);
    cia.set_cnt(true);
    assert_eq!(timer_b(&cia), 1);
    pulse_cnt(&mut cia);
    assert_eq!(timer_b(&cia), 0);
    assert_eq!(cia.read(reg::ICR), 0);
    pulse_cnt(&mut cia);
    assert_eq!(cia.read(reg::ICR), icr::TB);
    assert_eq!(timer_b(&cia), 2);
}

#[test]
fn timer_b_mode_10_counts_timer_a_underflows() {
    // "1 0: Timer B counts Timer A underflow pulses"
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 4);
    set_timer_b(&mut cia, 3);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA);
    cia.write(reg::CRA, cr::START);
    // Neither the clock nor CNT counts timer B directly.
    ticks(&mut cia, 4);
    pulse_cnt(&mut cia);
    assert_eq!(timer_b(&cia), 3);
    // Timer A underflows every 5 cycles. Model: timer B counts in the same
    // cycle.
    for expected in [2, 1, 0] {
        cia.tick();
        assert_eq!(cia.read(reg::ICR), icr::TA);
        assert_eq!(timer_b(&cia), expected);
        ticks(&mut cia, 4);
        assert_eq!(cia.read(reg::ICR), 0);
    }
    // The fourth underflow of timer A is the underflow of timer B.
    cia.tick();
    assert_eq!(cia.read(reg::ICR), icr::TA | icr::TB);
    assert_eq!(timer_b(&cia), 3);
}

#[test]
fn timer_b_mode_10_counts_timer_a_underflows_whatever_the_level_of_cnt() {
    let mut cia = Cia::new();
    cia.set_cnt(false);
    set_timer_a(&mut cia, 1);
    set_timer_b(&mut cia, 100);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA);
    cia.write(reg::CRA, cr::START);
    ticks(&mut cia, 10);
    assert_eq!(timer_b(&cia), 95);
    cia.set_cnt(true);
    ticks(&mut cia, 10);
    assert_eq!(timer_b(&cia), 90);
}

#[test]
fn linked_timers_give_a_period_that_is_the_product_of_the_two() {
    // "The timers can be used independently or linked for extended
    // operations."
    for (a, b) in [(0u16, 0u16), (1, 1), (9, 4), (99, 2), (2, 99)] {
        let mut cia = Cia::new();
        set_timer_a(&mut cia, a);
        set_timer_b(&mut cia, b);
        cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA);
        cia.write(reg::CRA, cr::START);
        let period = (u32::from(a) + 1) * (u32::from(b) + 1);
        for _ in 0..3 {
            assert_eq!(ticks_until(&mut cia, icr::TB, 100_000), period, "{a} {b}");
        }
    }
}

#[test]
fn timer_b_mode_10_does_not_count_while_timer_b_is_stopped() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 1);
    set_timer_b(&mut cia, 3);
    cia.write(reg::CRB, cr::CRB_INMODE_TA);
    cia.write(reg::CRA, cr::START);
    ticks(&mut cia, 100);
    assert_eq!(timer_b(&cia), 3);
    assert_eq!(cia.read(reg::ICR), icr::TA);
}

#[test]
fn timer_b_mode_10_counts_timer_a_underflows_from_cnt_pulses_too() {
    // Timer A counting CNT, timer B counting timer A: a 32-bit counter of
    // external pulses.
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 2);
    set_timer_b(&mut cia, 1);
    cia.write(reg::CRA, cr::START | cr::CRA_INMODE);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA);
    let mut pulses = 0;
    while cia.read(reg::ICR) & icr::TB == 0 {
        pulse_cnt(&mut cia);
        pulses += 1;
        assert!(pulses < 100);
    }
    assert_eq!(pulses, 6);
}

#[test]
fn timer_b_mode_11_counts_timer_a_underflows_only_while_cnt_is_high() {
    // "1 1: Timer B counts Timer A underflow pulses while CNT pin is held
    // high."
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 1);
    set_timer_b(&mut cia, 100);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA_CNT);
    cia.write(reg::CRA, cr::START);
    // CNT high: five underflows of timer A in ten cycles.
    ticks(&mut cia, 10);
    assert_eq!(timer_b(&cia), 95);
    // CNT low: none are counted.
    cia.set_cnt(false);
    ticks(&mut cia, 10);
    assert_eq!(timer_b(&cia), 95);
    // The rising edge itself is not a count in this mode.
    cia.set_cnt(true);
    assert_eq!(timer_b(&cia), 95);
    ticks(&mut cia, 4);
    assert_eq!(timer_b(&cia), 93);
}

#[test]
fn a_pulse_width_can_be_measured_with_mode_11() {
    // "Utilizing the CNT input, the timers can count external pulses or
    // measure frequency, pulse width, and delay times of external signals."
    let mut cia = Cia::new();
    cia.set_cnt(false);
    set_timer_a(&mut cia, 0);
    set_timer_b(&mut cia, 0xFFFF);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA_CNT);
    cia.write(reg::CRA, cr::START);
    ticks(&mut cia, 37);
    cia.set_cnt(true);
    ticks(&mut cia, 123);
    cia.set_cnt(false);
    ticks(&mut cia, 55);
    assert_eq!(0xFFFF - timer_b(&cia), 123);
}

// ----------------------------------------------------------------------
// Timer outputs on port B
// ----------------------------------------------------------------------

#[test]
fn pbon_puts_the_timer_output_on_the_pin_whatever_the_direction_register_says() {
    // "A control bit allows the timer output to appear on a port B output
    // line (PB6 for timer A and PB7 for timer B). This function overrides
    // the DDRB control bit and forces the appropriate PB line to become an
    // output."
    for which in BOTH {
        for ddrb in [0x00, 0xFF] {
            let mut cia = Cia::new();
            cia.write(reg::DDRB, ddrb);
            cia.write(reg::PRB, 0xFF);
            cia.set_port_b_inputs(0xFF);
            cia.write(which.control(), cr::PBON);
            // Pulse mode, no underflow yet: the output is low, although the
            // data register and the outside both say high.
            let out = cia.port_b_output();
            assert_eq!(out.driven, ddrb | which.pin(), "{which:?}");
            assert_eq!(out.levels, !which.pin());
            assert_eq!(cia.read(reg::PRB), !which.pin());
            // Without PBON the pin is an ordinary port pin again.
            cia.write(which.control(), 0);
            assert_eq!(cia.port_b_output().driven, ddrb);
            assert_eq!(cia.read(reg::PRB), 0xFF);
        }
    }
}

#[test]
fn pulse_mode_gives_a_positive_pulse_of_one_cycle_on_every_underflow() {
    // "On every timer underflow, the output can either toggle or generate a
    // single positive pulse of one cycle duration."
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 3);
        cia.write(which.control(), cr::START | cr::PBON);
        let levels: Vec<bool> = (0..12)
            .map(|_| {
                cia.tick();
                cia.read(reg::PRB) & which.pin() != 0
            })
            .collect();
        // Underflows on cycles 4, 8 and 12.
        assert_eq!(
            levels,
            [
                false, false, false, true, false, false, false, true, false, false, false, true
            ],
            "{which:?}"
        );
        // The other timer's pin is untouched.
        assert_eq!(cia.read(reg::PRB) | which.pin(), 0xFF);
    }
}

#[test]
fn toggle_mode_is_set_high_by_the_start_and_flips_on_every_underflow() {
    // "The toggle output is set high whenever the timer is started".
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 2);
        cia.write(which.control(), cr::PBON | cr::OUTMODE);
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0, "low after reset");
        cia.write(which.control(), cr::START | cr::PBON | cr::OUTMODE);
        assert_eq!(cia.read(reg::PRB) & which.pin(), which.pin());
        let levels: Vec<bool> = (0..12)
            .map(|_| {
                cia.tick();
                cia.read(reg::PRB) & which.pin() != 0
            })
            .collect();
        // Underflows on cycles 3, 6, 9 and 12.
        assert_eq!(
            levels,
            [
                true, true, false, false, false, true, true, true, false, false, false, true
            ],
            "{which:?}"
        );
    }
}

#[test]
fn starting_a_timer_again_sets_the_toggle_output_high_again() {
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 2);
        let on = cr::START | cr::PBON | cr::OUTMODE;
        cia.write(which.control(), on);
        ticks(&mut cia, 3);
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0, "{which:?}");
        // Stopping changes nothing.
        cia.write(which.control(), on & !cr::START);
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0);
        cia.write(which.control(), on);
        assert_eq!(cia.read(reg::PRB) & which.pin(), which.pin());
    }
}

#[test]
fn writing_the_start_bit_of_a_running_timer_leaves_the_toggle_output_alone() {
    // Model: "started" is the start bit going from 0 to 1.
    for which in BOTH {
        let mut cia = Cia::new();
        which.set(&mut cia, 2);
        let on = cr::START | cr::PBON | cr::OUTMODE;
        cia.write(which.control(), on);
        ticks(&mut cia, 3);
        cia.write(which.control(), on);
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0, "{which:?}");
    }
}

#[test]
fn a_one_shot_started_by_the_high_byte_sets_the_toggle_output_high() {
    for which in BOTH {
        let mut cia = Cia::new();
        cia.write(which.control(), cr::RUNMODE | cr::PBON | cr::OUTMODE);
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0);
        which.set(&mut cia, 5);
        assert_eq!(cia.read(reg::PRB) & which.pin(), which.pin(), "{which:?}");
        // A variable width pulse: high for the six cycles of the shot.
        ticks(&mut cia, 5);
        assert_eq!(cia.read(reg::PRB) & which.pin(), which.pin());
        cia.tick();
        assert_eq!(cia.read(reg::PRB) & which.pin(), 0);
    }
}

#[test]
fn the_toggle_output_keeps_flipping_while_pulse_mode_is_selected() {
    // Model: the toggle output follows every underflow, selected or not.
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 0);
    cia.write(reg::CRA, cr::START | cr::PBON);
    // Started high; three underflows later it is low.
    ticks(&mut cia, 3);
    cia.write(reg::CRA, cr::START | cr::PBON | cr::OUTMODE);
    assert_eq!(cia.read(reg::PRB) & PB6, 0);
    cia.tick();
    assert_eq!(cia.read(reg::PRB) & PB6, PB6);
}

#[test]
fn with_a_latch_of_zero_the_pulse_output_stays_high() {
    // Model: an underflow on every cycle, each with its one-cycle pulse.
    let mut cia = Cia::new();
    set_timer_b(&mut cia, 0);
    cia.write(reg::CRB, cr::START | cr::PBON);
    assert_eq!(cia.read(reg::PRB) & PB7, 0);
    for _ in 0..5 {
        cia.tick();
        assert_eq!(cia.read(reg::PRB) & PB7, PB7);
    }
    cia.write(reg::CRB, cr::PBON);
    cia.tick();
    assert_eq!(cia.read(reg::PRB) & PB7, 0);
}

#[test]
fn a_pulse_from_a_cnt_underflow_ends_with_the_next_cycle() {
    // Model. See `Cia::tick`.
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 0);
    cia.write(reg::CRA, cr::START | cr::PBON | cr::CRA_INMODE);
    pulse_cnt(&mut cia);
    assert_eq!(cia.read(reg::PRB) & PB6, PB6);
    cia.tick();
    assert_eq!(cia.read(reg::PRB) & PB6, 0);
}

#[test]
fn both_timer_outputs_can_be_on_at_once() {
    let mut cia = Cia::new();
    cia.write(reg::DDRB, 0x0F);
    cia.write(reg::PRB, 0x05);
    cia.set_port_b_inputs(0x3F);
    set_timer_a(&mut cia, 1);
    set_timer_b(&mut cia, 3);
    cia.write(reg::CRA, cr::START | cr::PBON | cr::OUTMODE);
    cia.write(reg::CRB, cr::START | cr::PBON);
    assert_eq!(cia.port_b_output().driven, 0xCF);
    // PB5 and PB4 are inputs, PB3-PB0 outputs showing 0101.
    assert_eq!(cia.read(reg::PRB), 0x40 | 0x30 | 0x05);
    ticks(&mut cia, 2);
    assert_eq!(cia.read(reg::PRB), 0x30 | 0x05);
    ticks(&mut cia, 2);
    assert_eq!(cia.read(reg::PRB), 0x80 | 0x40 | 0x30 | 0x05);
    cia.tick();
    assert_eq!(cia.read(reg::PRB), 0x40 | 0x30 | 0x05);
}

// ----------------------------------------------------------------------
// Looking ahead
// ----------------------------------------------------------------------

#[test]
fn cycles_until_event_names_the_cycle_of_the_next_underflow() {
    let mut cia = Cia::new();
    assert_eq!(cia.cycles_until_event(), None);
    set_timer_a(&mut cia, 10);
    assert_eq!(cia.cycles_until_event(), None, "stopped");
    cia.write(reg::CRA, cr::START);
    assert_eq!(cia.cycles_until_event(), Some(11));
    ticks(&mut cia, 3);
    assert_eq!(cia.cycles_until_event(), Some(8));
    set_timer_b(&mut cia, 4);
    cia.write(reg::CRB, cr::START);
    assert_eq!(cia.cycles_until_event(), Some(5));
    ticks(&mut cia, 4);
    assert_eq!(cia.cycles_until_event(), Some(1));
    cia.tick();
    assert_eq!(cia.peek(reg::ICR), icr::TB);
    // Timer A shows 2, timer B is back at 4. Each underflow starts a pulse
    // on the timer output, and the end of that pulse is the next event.
    assert_eq!(timer_a(&cia), 2);
    assert_eq!(cia.cycles_until_event(), Some(1));
    cia.tick();
    // Timer A shows 1: one cycle to reach 0, the second is the underflow.
    assert_eq!(cia.cycles_until_event(), Some(2));
    ticks(&mut cia, 2);
    assert_eq!(cia.peek(reg::ICR), icr::TA | icr::TB);
}

#[test]
fn cycles_until_event_ignores_timers_that_do_not_count_the_clock() {
    let mut cia = Cia::new();
    set_timer_a(&mut cia, 10);
    set_timer_b(&mut cia, 10);
    cia.write(reg::CRA, cr::START | cr::CRA_INMODE);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_CNT);
    assert_eq!(cia.cycles_until_event(), None);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA);
    assert_eq!(cia.cycles_until_event(), None);
    cia.write(reg::CRB, cr::START | cr::CRB_INMODE_TA_CNT);
    assert_eq!(cia.cycles_until_event(), None);
    // With timer A on the clock, its underflow is the event, also for the
    // linked timer B.
    cia.write(reg::CRA, cr::START);
    assert_eq!(cia.cycles_until_event(), Some(11));
}
