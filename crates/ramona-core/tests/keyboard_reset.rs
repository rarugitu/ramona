//! Ctrl-Amiga-Amiga: the reset warning and the hard reset.
//!
//! Source: HRM G, "Reset Warning" and "Hard Reset" (book page 361). The
//! manual excludes the Amiga 500 from both sections; what the model does for
//! it is described at `ResetStyle::A500`, and the tests of that style check
//! the model's choices together with the timing of "Hard Reset".

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{Keyboard, RawKey, ResetStyle};

const RESET_KEYS: [RawKey; 3] = [RawKey::Control, RawKey::AmigaLeft, RawKey::AmigaRight];

/// A keyboard in step with its computer, with Ctrl and the left Amiga key
/// held down and their codes delivered.
fn two_keys_down(reset_style: ResetStyle) -> (Keyboard, Computer) {
    let (mut keyboard, mut computer) = synced(reset_style);
    keyboard.key_down(RawKey::Control);
    keyboard.key_down(RawKey::AmigaLeft);
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x63, 0x66]);
    computer.received.clear();
    computer.rising_edges.clear();
    (keyboard, computer)
}

// ----- The Amiga 500 -----

#[test]
fn a500_ctrl_amiga_amiga_asserts_reset_at_once() {
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::A500);
    assert!(!keyboard.reset_asserted());
    keyboard.key_down(RawKey::AmigaRight);
    assert!(keyboard.reset_asserted());
    // Both lines are released, and nothing is sent: no reset warning, and
    // not the code of the third key either.
    assert!(keyboard.kdat() && keyboard.kclk());
    computer.run_fast(&mut keyboard, T1S);
    assert!(computer.received.is_empty());
    assert!(computer.rising_edges.is_empty());
    assert!(keyboard.reset_asserted());
}

#[test]
fn a500_reset_lasts_500_milliseconds_at_the_least() {
    // "When one or more of the keys is released and 500 milliseconds have
    // passed [...]. 500 milliseconds is the minimum time".
    let (mut keyboard, _) = two_keys_down(ResetStyle::A500);
    keyboard.key_down(RawKey::AmigaRight);
    keyboard.advance(1000);
    for key in RESET_KEYS {
        keyboard.key_up(key);
    }
    assert!(keyboard.reset_asserted());
    assert_eq!(keyboard.cycles_until_event(), Some(T500MS - 1000));
    keyboard.advance(T500MS - 1001);
    assert!(keyboard.reset_asserted());
    keyboard.advance(1);
    assert!(!keyboard.reset_asserted());
    // The keyboard has started again: it is as new.
    assert_eq!(keyboard, Keyboard::new());
}

#[test]
fn a500_reset_lasts_as_long_as_the_three_keys_are_held() {
    // "The maximum KCLK time depends on how long the user holds the three
    // reset keys down."
    for released in RESET_KEYS {
        let (mut keyboard, _) = two_keys_down(ResetStyle::A500);
        keyboard.key_down(RawKey::AmigaRight);
        keyboard.advance(T500MS);
        assert!(keyboard.reset_asserted());
        assert_eq!(keyboard.cycles_until_event(), None);
        keyboard.advance(30 * T1S);
        assert!(keyboard.reset_asserted());
        // Other keys do not matter.
        keyboard.key_down(RawKey::A);
        keyboard.key_up(RawKey::A);
        assert!(keyboard.reset_asserted());
        // "When one or more of the keys is released".
        keyboard.key_up(released);
        assert!(!keyboard.reset_asserted(), "{released:?} released");
    }
}

#[test]
fn a500_keys_pressed_again_during_the_500_milliseconds_prolong_the_reset() {
    let (mut keyboard, _) = two_keys_down(ResetStyle::A500);
    keyboard.key_down(RawKey::AmigaRight);
    keyboard.advance(T500MS / 4);
    keyboard.key_up(RawKey::Control);
    keyboard.advance(T500MS / 4);
    keyboard.key_down(RawKey::Control);
    keyboard.advance(T500MS);
    assert!(keyboard.reset_asserted());
    keyboard.key_up(RawKey::AmigaLeft);
    assert!(!keyboard.reset_asserted());
}

#[test]
fn a500_after_the_reset_the_keyboard_sends_the_power_up_key_stream_again() {
    // "After releasing KCLK, the keyboard jumps to its start-up code
    // (internal RESET). This will initialize the keyboard in the same way as
    // cold power-on. NOTE: The keyboard must resend the powerup key stream!"
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::A500);
    keyboard.key_down(RawKey::CapsLock);
    computer.run(&mut keyboard, 5000);
    assert!(keyboard.caps_lock_led());
    keyboard.key_up(RawKey::CapsLock);
    keyboard.key_down(RawKey::AmigaRight);
    keyboard.advance(T500MS + 1000);
    keyboard.key_up(RawKey::AmigaRight);
    assert!(!keyboard.reset_asserted());
    assert!(!keyboard.caps_lock_led());

    // The computer has been reset too. Ctrl and the left Amiga key are still
    // down and are reported; they do not reset the computer again.
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 5, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x63, 0x66, 0xFE]);
    assert!(!keyboard.reset_asserted());
    // Pressing the third key again does.
    keyboard.key_down(RawKey::AmigaRight);
    assert!(keyboard.reset_asserted());
}

#[test]
fn a500_reset_needs_all_three_keys_in_any_order() {
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        let (mut keyboard, mut computer) = synced(ResetStyle::A500);
        keyboard.key_down(RESET_KEYS[order[0]]);
        keyboard.key_down(RawKey::AltLeft);
        keyboard.key_down(RawKey::ShiftLeft);
        keyboard.key_down(RESET_KEYS[order[1]]);
        computer.run_fast(&mut keyboard, T1S);
        assert!(!keyboard.reset_asserted());
        // Two of the three, released and pressed again: still no reset.
        keyboard.key_up(RESET_KEYS[order[1]]);
        keyboard.key_down(RESET_KEYS[order[1]]);
        computer.run_fast(&mut keyboard, T1S);
        assert!(!keyboard.reset_asserted());
        keyboard.key_down(RESET_KEYS[order[2]]);
        assert!(keyboard.reset_asserted());
        assert!(!computer.received.contains(&0x78));
    }
}

#[test]
fn a500_reset_works_while_the_computer_does_not_answer() {
    // During the power-up synchronisation.
    let mut keyboard = Keyboard::new();
    keyboard.advance(3 * T1S);
    for key in RESET_KEYS {
        keyboard.key_down(key);
    }
    assert!(keyboard.reset_asserted());

    // In the middle of a byte, and with KDAT held low by the computer.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::A500);
    keyboard.key_down(RawKey::A);
    computer.run(&mut keyboard, 4 * BIT + T20 + 5);
    assert!(!keyboard.kclk(), "in the middle of a clock pulse");
    computer.pull_low(&mut keyboard);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(keyboard.reset_asserted());
    assert!(keyboard.kdat() && keyboard.kclk());

    // While waiting for a handshake that never comes, and in resync mode.
    for wait in [T143MS / 2, 5 * T143MS] {
        let (mut keyboard, mut computer) = two_keys_down(ResetStyle::A500);
        computer.handshakes = false;
        keyboard.key_down(RawKey::A);
        computer.run_fast(&mut keyboard, wait);
        keyboard.key_down(RawKey::AmigaRight);
        assert!(keyboard.reset_asserted());
    }
}

#[test]
fn a500_reset_does_not_touch_kclk() {
    // A choice of the model: see `ResetStyle::A500`.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::A500);
    keyboard.key_down(RawKey::AmigaRight);
    for _ in 0..10 {
        assert!(keyboard.kclk() && keyboard.kdat());
        computer.run_fast(&mut keyboard, T500MS / 5);
    }
    assert!(computer.rising_edges.is_empty());
}

#[test]
fn only_the_press_that_completes_the_combination_resets() {
    // A choice of the model: see `Keyboard::key_down`.
    for style in [ResetStyle::A500, ResetStyle::Warning] {
        let mut keyboard = Keyboard::with_config(3_546_895, style);
        for key in [RawKey::Control, RawKey::AmigaLeft] {
            keyboard.key_down(key);
        }
        // The power is switched off and on while all three keys are held:
        // the third key goes down, as far as the keyboard can tell, while it
        // has no power.
        keyboard.key_down(RawKey::AmigaRight);
        keyboard.power_on();
        assert!(!keyboard.reset_asserted());
        let mut computer = Computer::new();
        assert!(computer.run_until_received(&mut keyboard, 6, 20 * u64::from(T1S)));
        assert_eq!(computer.received, [0xFF, 0xFD, 0x63, 0x66, 0x67, 0xFE]);
        // Other keys come and go: no reset.
        keyboard.key_down(RawKey::A);
        keyboard.key_up(RawKey::A);
        keyboard.key_down(RawKey::CapsLock);
        assert!(computer.run_until_received(&mut keyboard, 9, u64::from(T1S)));
        computer.run_fast(&mut keyboard, T1S);
        assert_eq!(computer.received[6..], [0x20, 0xA0, 0x62]);
        assert!(!keyboard.reset_asserted());
        // One of the three is released and pressed again: reset.
        keyboard.key_up(RawKey::Control);
        keyboard.key_down(RawKey::Control);
        computer.run_fast(&mut keyboard, 12 * T1S);
        assert!(keyboard.reset_asserted());
    }
}

// ----- Keyboards with the reset warning -----

#[test]
fn warning_the_whole_sequence() {
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    assert_eq!(keyboard.reset_style(), ResetStyle::Warning);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(!keyboard.reset_asserted());

    // "The keyboard sends two actual reset warning keycodes. The Amiga must
    // handshake to the first code like any normal keystroke".
    assert!(computer.run_until_received(&mut keyboard, 1, u64::from(T1S)));
    assert_eq!(computer.received, [0x78]);
    computer.handshakes = false;
    computer.run(&mut keyboard, BYTE + 10);
    assert_eq!(computer.received, [0x78, 0x78]);
    assert_eq!(computer.rising_edges.len(), 16);

    // "On the second reset warning code the Amiga must drive KDAT low within
    // 250 milliseconds". It takes 200.
    computer.run_fast(&mut keyboard, T1S / 5);
    assert!(!keyboard.reset_asserted());
    computer.pull_low(&mut keyboard);

    // "If all the tests are passed, the Amiga has 10 full seconds to do
    // emergency processing." It takes three.
    computer.run_fast(&mut keyboard, 3 * T1S);
    assert!(!keyboard.reset_asserted());
    assert!(keyboard.kdat() && keyboard.kclk());
    assert_eq!(computer.rising_edges.len(), 16);

    // "When the Amiga pulls KDAT high again, the keyboard finally asserts
    // hard reset." "The keyboard Hard Resets the Amiga by pulling KCLK low
    // and starting a 500 millisecond timer."
    computer.release(&mut keyboard);
    assert!(keyboard.reset_asserted());
    assert!(!keyboard.kclk());
    assert!(keyboard.kdat());

    // The keys are still held when the 500 milliseconds are over.
    keyboard.advance(T500MS - 1);
    assert!(keyboard.reset_asserted() && !keyboard.kclk());
    keyboard.advance(1);
    assert!(keyboard.reset_asserted() && !keyboard.kclk());
    keyboard.advance(T1S);
    assert!(keyboard.reset_asserted() && !keyboard.kclk());
    assert_eq!(keyboard.cycles_until_event(), None);

    // "When one or more of the keys is released and 500 milliseconds have
    // passed, the keyboard will release KCLK."
    keyboard.key_up(RawKey::Control);
    assert!(!keyboard.reset_asserted());
    assert!(keyboard.kclk());

    // "NOTE: The keyboard must resend the powerup key stream!"
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 5, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x66, 0x67, 0xFE]);
}

#[test]
fn warning_kclk_is_low_for_exactly_500_milliseconds_if_the_keys_are_up() {
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    keyboard.key_down(RawKey::AmigaRight);
    for key in RESET_KEYS {
        keyboard.key_up(key);
    }
    // The computer answers both codes with ordinary handshakes; the end of
    // the second is KDAT going high again.
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x78, 0x78]);
    assert!(keyboard.reset_asserted() && !keyboard.kclk());
    assert_eq!(keyboard.cycles_until_event(), Some(T500MS));
    keyboard.advance(T500MS - 1);
    assert!(keyboard.reset_asserted() && !keyboard.kclk());
    keyboard.advance(1);
    assert!(!keyboard.reset_asserted() && keyboard.kclk());
    // The releases during the warning were not sent; the stream is empty.
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 3, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0xFE]);
}

#[test]
fn warning_without_handshake_for_the_first_code_resets_directly() {
    // "The Amiga must handshake to the first code like any normal keystroke,
    // else the keyboard goes directly to Hard Reset."
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    computer.handshakes = false;
    keyboard.key_down(RawKey::AmigaRight);
    computer.run(&mut keyboard, LAST_EDGE);
    assert_eq!(computer.received, [0x78]);
    // "Like any normal keystroke": within 143 milliseconds of the last
    // clock.
    computer.run_fast(&mut keyboard, T143MS - 1);
    assert!(!keyboard.reset_asserted());
    assert!(keyboard.kclk());
    computer.run(&mut keyboard, 1);
    assert!(keyboard.reset_asserted());
    assert!(!keyboard.kclk());
    assert_eq!(computer.rising_edges.len(), 8, "no second code");
}

#[test]
fn warning_without_answer_to_the_second_code_resets_after_250_milliseconds() {
    // "On the second reset warning code the Amiga must drive KDAT low within
    // 250 milliseconds, else the keyboard goes directly to Hard Reset."
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(computer.run_until_received(&mut keyboard, 1, u64::from(T1S)));
    computer.handshakes = false;
    computer.run(&mut keyboard, BYTE + 10);
    assert_eq!(computer.received, [0x78, 0x78]);
    let last_edge = computer.rising_edges[15];
    let deadline = last_edge + u64::from(T250MS);
    let left = (deadline - computer.now) as u32;
    computer.run_fast(&mut keyboard, left - 1);
    assert!(!keyboard.reset_asserted());
    computer.run(&mut keyboard, 1);
    assert!(keyboard.reset_asserted());
    assert!(!keyboard.kclk());
}

#[test]
fn warning_resets_after_ten_seconds_if_the_computer_keeps_kdat_low() {
    // "If the Amiga fails to pull KDAT high within 10 seconds, Hard Reset is
    // asserted anyway."
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(computer.run_until_received(&mut keyboard, 1, u64::from(T1S)));
    computer.handshakes = false;
    computer.run(&mut keyboard, BYTE + 1000);
    computer.pull_low(&mut keyboard);
    computer.run_fast(&mut keyboard, T10S - 1);
    assert!(!keyboard.reset_asserted());
    computer.run(&mut keyboard, 1);
    assert!(keyboard.reset_asserted());
    assert!(!keyboard.kclk());
    // KDAT is still low. Nothing more happens until a key is released.
    computer.run_fast(&mut keyboard, T10S);
    assert!(keyboard.reset_asserted());
    keyboard.key_up(RawKey::AmigaLeft);
    assert!(!keyboard.reset_asserted());
}

#[test]
fn warning_a_byte_on_the_wire_is_finished_first() {
    // "The keyboard responds to this input by syncing up any pending
    // transmit operations. The keyboard then sends a reset warning".
    let (mut keyboard, mut computer) = synced(ResetStyle::Warning);
    keyboard.key_down(RawKey::A);
    computer.run(&mut keyboard, 2 * BIT + 30);
    for key in RESET_KEYS {
        keyboard.key_down(key);
    }
    assert!(computer.run_until_received(&mut keyboard, 3, u64::from(T1S)));
    // The codes of Ctrl and of the first Amiga key were waiting in the
    // buffer and are not sent (a choice of the model).
    assert_eq!(computer.received, [0x20, 0x78, 0x78]);
    assert!(keyboard.reset_asserted());
}

#[test]
fn warning_a_byte_on_the_wire_without_handshake_leads_to_reset() {
    // A choice of the model: see `Keyboard::key_down`.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    computer.handshakes = false;
    keyboard.key_down(RawKey::A);
    computer.run(&mut keyboard, LAST_EDGE);
    computer.run_fast(&mut keyboard, T143MS / 2);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(!keyboard.reset_asserted());
    computer.run_fast(&mut keyboard, T143MS - T143MS / 2 - 1);
    assert!(!keyboard.reset_asserted());
    computer.run(&mut keyboard, 1);
    assert!(keyboard.reset_asserted());
    assert_eq!(computer.received, [0x20], "no warning code was sent");
}

#[test]
fn warning_out_of_step_resets_at_once() {
    // A choice of the model: a computer that does not answer cannot be
    // warned.
    let mut keyboard = Keyboard::with_config(3_546_895, ResetStyle::Warning);
    keyboard.advance(2 * T1S);
    for key in RESET_KEYS {
        keyboard.key_down(key);
    }
    assert!(keyboard.reset_asserted());
    assert!(!keyboard.kclk());

    // In resync mode after a missed handshake.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    computer.handshakes = false;
    keyboard.key_down(RawKey::A);
    computer.run_fast(&mut keyboard, 3 * T143MS);
    keyboard.key_down(RawKey::AmigaRight);
    assert!(keyboard.reset_asserted());
}

#[test]
fn warning_waits_143_milliseconds_for_a_computer_that_holds_kdat_low() {
    // A choice of the model: see RESET_WARNING_LINE_FREE_MICROSECONDS.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    computer.pull_low(&mut keyboard);
    keyboard.key_down(RawKey::AmigaRight);
    computer.run_fast(&mut keyboard, T143MS - 1);
    assert!(!keyboard.reset_asserted());
    assert!(computer.rising_edges.is_empty());
    computer.run(&mut keyboard, 1);
    assert!(keyboard.reset_asserted());

    // If the computer lets go in time, the warning is sent.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    computer.pull_low(&mut keyboard);
    keyboard.key_down(RawKey::AmigaRight);
    computer.run_fast(&mut keyboard, T143MS - 1);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x78, 0x78]);
}

#[test]
fn warning_releasing_the_keys_does_not_call_the_reset_off() {
    // A choice of the model: see `Keyboard::key_down`.
    let (mut keyboard, mut computer) = two_keys_down(ResetStyle::Warning);
    keyboard.key_down(RawKey::AmigaRight);
    computer.run(&mut keyboard, BIT);
    for key in RESET_KEYS {
        keyboard.key_up(key);
    }
    keyboard.key_down(RawKey::A);
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x78, 0x78]);
    assert!(keyboard.reset_asserted());
}

#[test]
fn warning_reset_always_comes_within_twelve_seconds() {
    // Whatever the computer does with KDAT, the user gets the reset: at the
    // latest after a byte and its time-out, two waits for a free line, two
    // warning codes with their time-outs, and the ten seconds.
    let mut random = Random::new(0x5EED);
    for round in 0..200 {
        let (mut keyboard, mut computer) = synced(ResetStyle::Warning);
        computer.handshakes = round % 3 != 0;
        keyboard.key_down(RawKey::A);
        computer.run_fast(&mut keyboard, random.below(3000) as u32);
        for key in RESET_KEYS {
            keyboard.key_down(key);
        }
        let mut elapsed: u64 = 0;
        while !keyboard.reset_asserted() {
            let step = 1 + random.below(2 * u64::from(T1S)) as u32;
            computer.run_fast(&mut keyboard, step);
            elapsed += u64::from(step);
            if random.below(2) == 0 {
                computer.pull_low(&mut keyboard);
            } else {
                computer.release(&mut keyboard);
            }
            assert!(elapsed < 14 * u64::from(T1S), "round {round}");
        }
    }
}
