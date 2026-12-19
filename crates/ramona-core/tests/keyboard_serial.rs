//! The bits on the wire: order, polarity and timing of every phase.
//!
//! Source: HRM G, "Keyboard Communications" and "Keycodes" (book pages 357
//! and 358), including the two diagrams of the "B" key.

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{
    Keyboard, NTSC_COLOUR_CLOCK_HZ, PAL_COLOUR_CLOCK_HZ, RawKey, ResetStyle, Timing,
    ticks_from_microseconds,
};

/// Reads the bits off a recording the way the manual's diagrams show them:
/// the level of KDAT at each rising edge of KCLK, a low level being a 1.
fn bits_at_rising_edges(levels: &[(bool, bool)]) -> String {
    let mut bits = String::new();
    for pair in levels.windows(2) {
        let (before, after) = (pair[0], pair[1]);
        if !before.1 && after.1 {
            bits.push(if after.0 { '0' } else { '1' });
        }
    }
    bits
}

#[test]
fn both_lines_are_high_while_nothing_is_sent() {
    // "Before the transmission starts, both KCLK and KDAT are high."
    let mut keyboard = synced_keyboard();
    for _ in 0..3 {
        assert!(keyboard.kdat());
        assert!(keyboard.kclk());
        assert_eq!(keyboard.cycles_until_event(), None);
        keyboard.advance(T1S);
    }
}

#[test]
fn b_key_down_is_sent_as_in_the_manuals_diagram() {
    // "The keycode for B is $35 = 00110101; due to the rotation of the byte,
    // the bits transmitted are 01101010."
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::B);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(bits_at_rising_edges(&levels), "01101010");
}

#[test]
fn b_key_up_is_sent_as_in_the_manuals_diagram() {
    // "In the next example, the B key is released. The keycode is still $35,
    // except that bit 7 is set to indicate key-up, resulting in a code of
    // $B5 = 10110101. After rotating, the transmission will be 01101011."
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::B);
    keyboard.advance(BYTE);
    handshake(&mut keyboard);
    keyboard.key_up(RawKey::B);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(bits_at_rising_edges(&levels), "01101011");
}

#[test]
fn every_phase_of_every_bit_has_the_manuals_length() {
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::B);
    // The first bit is on KDAT at once; one more sample shows the release.
    let levels = record(&mut keyboard, BYTE + 1);
    let expected = expected_levels(0x35);
    assert_eq!(levels.len(), expected.len() + 1);
    for (tick, (got, want)) in levels.iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "colour clock {tick}");
    }
    // "After the end of the last KCLK pulse, the keyboard pulls KDAT high
    // again."
    assert_eq!(levels[BYTE as usize], (true, true));
}

#[test]
fn the_bit_rate_is_about_60_microseconds_per_bit() {
    // "Therefore, the bit rate during transmission is about 60 microseconds
    // per bit, or 17 Kbits/sec."
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::Space);
    let levels = record(&mut keyboard, BYTE + 1);
    let falling: Vec<usize> = (1..levels.len())
        .filter(|&tick| levels[tick - 1].1 && !levels[tick].1)
        .collect();
    let rising: Vec<usize> = (1..levels.len())
        .filter(|&tick| !levels[tick - 1].1 && levels[tick].1)
        .collect();
    assert_eq!(falling.len(), 8);
    assert_eq!(rising.len(), 8);
    // Colour clocks to nanoseconds: one colour clock is 1e9 / 3,546,895 ns.
    let nanoseconds = |ticks: usize| ticks as u64 * 1_000_000_000 / 3_546_895;
    for pulse in 0..8 {
        let low = nanoseconds(rising[pulse] - falling[pulse]);
        assert!((19_500..=20_500).contains(&low), "clock low for {low} ns");
    }
    for pulse in 1..8 {
        let cell = nanoseconds(falling[pulse] - falling[pulse - 1]);
        assert!((59_000..=61_000).contains(&cell), "bit cell of {cell} ns");
    }
    // The first bit is set up about 20 microseconds before the first pulse.
    let setup = nanoseconds(falling[0]);
    assert!((19_500..=20_500).contains(&setup), "set-up of {setup} ns");
}

#[test]
fn kdat_only_changes_while_kclk_is_high_and_not_near_an_edge() {
    // "The keyboard processor sets the KDAT line about 20 microseconds before
    // it pulls KCLK low. [...] The processor waits another 20 microseconds
    // before changing KDAT."
    let mut keyboard = synced_keyboard();
    // $55 and $2A alternate from bit to bit, so KDAT changes between nearly
    // all of the bits: seven and six times.
    for key in [RawKey::F6, RawKey::Quote] {
        keyboard.key_down(key);
        let levels = record(&mut keyboard, BYTE + 1);
        let clock_edges: Vec<usize> = (1..levels.len())
            .filter(|&tick| levels[tick - 1].1 != levels[tick].1)
            .collect();
        let data_edges: Vec<usize> = (1..levels.len())
            .filter(|&tick| levels[tick - 1].0 != levels[tick].0)
            .collect();
        assert!(data_edges.len() >= 6);
        for &data in &data_edges {
            assert!(levels[data].1, "KDAT changed while KCLK was low");
            for &clock in &clock_edges {
                assert!(data.abs_diff(clock) >= T20 as usize);
            }
        }
        handshake(&mut keyboard);
    }
}

#[test]
fn a_last_bit_of_one_is_held_for_20_microseconds_and_then_released() {
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.advance(BYTE);
    handshake(&mut keyboard);
    // A key-up code ends with a 1: KDAT is low during the last bit.
    keyboard.key_up(RawKey::A);
    keyboard.advance(LAST_EDGE);
    assert!(keyboard.kclk(), "the last clock pulse has ended");
    assert!(!keyboard.kdat());
    keyboard.advance(T20 - 1);
    assert!(!keyboard.kdat());
    keyboard.advance(1);
    assert!(keyboard.kdat());
    assert!(keyboard.kclk());
}

#[test]
fn every_key_is_sent_rotated_and_inverted_down_and_up() {
    let mut keyboard = synced_keyboard();
    for key in RawKey::all() {
        if key == RawKey::CapsLock {
            continue; // has rules of its own: see keyboard_keys_and_buffer.rs
        }
        keyboard.key_down(key);
        let down = record(&mut keyboard, BYTE + 1);
        assert_eq!(
            down[..BYTE as usize],
            expected_levels(key.code()),
            "{key:?} down"
        );
        handshake(&mut keyboard);
        keyboard.key_up(key);
        let up = record(&mut keyboard, BYTE + 1);
        assert_eq!(
            up[..BYTE as usize],
            expected_levels(key.code() | 0x80),
            "{key:?} up"
        );
        handshake(&mut keyboard);
    }
    assert_eq!(keyboard.cycles_until_event(), None);
}

#[test]
fn the_computer_model_decodes_what_the_waveform_encodes() {
    // The decoding used by all other tests, checked against the manual's
    // example: the bits 0-1-1-0-1-0-1-0 on the wire are the code $35.
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    keyboard.key_down(RawKey::B);
    computer.run(&mut keyboard, BYTE + 1000);
    keyboard.key_up(RawKey::B);
    computer.run(&mut keyboard, BYTE + 1000);
    assert_eq!(computer.received, [0x35, 0xB5]);
}

#[test]
fn times_are_converted_to_colour_clocks_by_rounding_to_the_nearest() {
    let pal = PAL_COLOUR_CLOCK_HZ;
    assert_eq!(pal, 3_546_895);
    assert_eq!(ticks_from_microseconds(20, pal), T20);
    assert_eq!(ticks_from_microseconds(85, pal), 301);
    assert_eq!(ticks_from_microseconds(143_000, pal), T143MS);
    assert_eq!(ticks_from_microseconds(250_000, pal), T250MS);
    assert_eq!(ticks_from_microseconds(500_000, pal), T500MS);
    assert_eq!(ticks_from_microseconds(10_000_000, pal), T10S);
    assert_eq!(ticks_from_microseconds(1_000_000, pal), pal);
    assert_eq!(ticks_from_microseconds(0, pal), 0);
    // Halves round up, and nothing overflows.
    assert_eq!(ticks_from_microseconds(1, 500_000), 1);
    assert_eq!(ticks_from_microseconds(1, 499_999), 0);
    assert_eq!(ticks_from_microseconds(u32::MAX, u32::MAX), u32::MAX);
}

#[test]
fn the_pal_keyboard_uses_the_manuals_times() {
    let timing = Keyboard::new().timing();
    assert_eq!(timing, Timing::for_colour_clock(3_546_895));
    assert_eq!(timing.data_setup, T20);
    assert_eq!(timing.clock_low, T20);
    assert_eq!(timing.clock_high, T20);
    assert_eq!(timing.handshake_timeout, T143MS);
    assert_eq!(timing.hard_reset, T500MS);
    assert_eq!(timing.reset_warning_answer, T250MS);
    assert_eq!(timing.reset_warning_grace, T10S);
}

#[test]
fn an_ntsc_keyboard_counts_in_ntsc_colour_clocks() {
    // 20 microseconds x 3.579545 MHz = 71.59 colour clocks.
    assert_eq!(NTSC_COLOUR_CLOCK_HZ, 3_579_545);
    let mut keyboard = Keyboard::with_config(NTSC_COLOUR_CLOCK_HZ, ResetStyle::A500);
    assert_eq!(keyboard.timing().data_setup, 72);
    // Power-on: the first synchronising bit is a low KDAT for three phases.
    assert!(!keyboard.kdat() && keyboard.kclk());
    keyboard.advance(71);
    assert!(keyboard.kclk());
    keyboard.advance(1);
    assert!(!keyboard.kclk());
    keyboard.advance(72);
    assert!(keyboard.kclk() && !keyboard.kdat());
    keyboard.advance(72);
    assert!(keyboard.kdat());
}

#[test]
fn no_clock_frequency_stops_the_keyboard() {
    // Even where the times round to nothing, every phase takes one tick.
    for hz in [0, 1, 1000, 49_999, 50_000, u32::MAX] {
        let mut keyboard = Keyboard::with_config(hz, ResetStyle::Warning);
        for key in [RawKey::Control, RawKey::AmigaLeft, RawKey::AmigaRight] {
            keyboard.key_down(key);
            keyboard.advance(1000);
        }
        for _ in 0..1000 {
            assert_ne!(keyboard.cycles_until_event(), Some(0));
            keyboard.advance(7);
        }
    }
}
