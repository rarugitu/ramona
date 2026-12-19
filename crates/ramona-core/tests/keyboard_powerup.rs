//! Power-on: the state, the synchronisation and the power-up key stream.
//!
//! Source: HRM G, "Power-Up Sequence" (book pages 360 and 361).

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{Keyboard, RawKey, ResetStyle};

#[test]
fn power_on_state() {
    let keyboard = Keyboard::new();
    assert_eq!(keyboard, Keyboard::default());
    assert_eq!(keyboard, Keyboard::with_config(3_546_895, ResetStyle::A500));
    assert_eq!(keyboard.reset_style(), ResetStyle::A500);
    assert!(!keyboard.reset_asserted());
    assert!(!keyboard.caps_lock_led());
    for key in RawKey::all() {
        assert!(!keyboard.is_key_down(key));
    }
    // The self-test takes no time in this model, so the first of the 1 bits
    // that synchronise the keyboard is already on KDAT.
    assert!(!keyboard.kdat());
    assert!(keyboard.kclk());
    assert_eq!(keyboard.cycles_until_event(), Some(T20));
}

#[test]
fn the_keyboard_clocks_out_ones_slowly_until_the_handshake() {
    // "Whenever the keyboard is powered up (or restarted -- see below), it
    // must not transmit anything until it has achieved synchronization with
    // the computer. The way it does this is by slowly clocking out 1 bits,
    // as described above, until it receives a handshake pulse."
    let mut keyboard = Keyboard::new();
    for _ in 0..4 {
        let levels = record(&mut keyboard, BIT + 1);
        let mut expected = Vec::new();
        expected.extend(std::iter::repeat_n((false, true), T20 as usize));
        expected.extend(std::iter::repeat_n((false, false), T20 as usize));
        expected.extend(std::iter::repeat_n((false, true), T20 as usize));
        expected.push((true, true));
        assert_eq!(levels, expected);
        // 143 milliseconds from the rising edge of the clock pulse.
        keyboard.advance(T143MS - T20 - 1);
        assert!(keyboard.kdat() && keyboard.kclk());
        keyboard.advance(1);
    }
}

#[test]
fn the_usual_sequence_is_synchronise_fd_fe() {
    // "The usual sequence of events will therefore be: power-up;
    // synchronize; transmit initiate power-up key stream ($FD); transmit
    // terminate key stream ($FE)."
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 3, 20 * u64::from(T1S)));
    // The eight ones are a byte for the computer: a key release, $FF.
    assert_eq!(computer.received, [0xFF, 0xFD, 0xFE]);
    assert_eq!(computer.rising_edges.len(), 24);
    // Nothing follows.
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received.len(), 3);
    assert_eq!(keyboard.cycles_until_event(), None);
    assert!(!keyboard.caps_lock_led());
}

#[test]
fn a_keyboard_plugged_into_a_running_computer_needs_at_most_eight_clocks() {
    // "If the keyboard is plugged in after power-up, no more than eight
    // clocks will be needed to achieve sync. In this case, however, the
    // computer may be in any state imaginable but must not be adversely
    // affected by the garbage character it will receive. Again, because it
    // receives a key release, the damage should be minimal."
    for bits in 0..8 {
        let mut keyboard = Keyboard::new();
        let mut computer = Computer::out_of_step_by(bits);
        assert!(computer.run_until_received(&mut keyboard, 3, 20 * u64::from(T1S)));
        assert_eq!(computer.received.len(), 3);
        assert_eq!(computer.received[0] & 0x80, 0x80, "a key release");
        // "Warning: The keyboard must not transmit a lost sync code after
        // re-synchronizing due to a power-up or restart".
        assert_eq!(computer.received[1..], [0xFD, 0xFE]);
        let ones = computer.rising_edges.len() - 16;
        assert_eq!(ones, 8 - usize::from(bits));
        assert!(ones <= 8);
    }
}

#[test]
fn the_keyboard_keeps_clocking_out_ones_for_minutes() {
    // "If the keyboard is plugged in before power-up, the keyboard may
    // continue this process for several minutes as the computer struggles to
    // boot up and get running. The keyboard must continue clocking out 1s
    // for however long is necessary, until it receives its handshake."
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    computer.handshakes = false;
    for _ in 0..180 {
        computer.run_fast(&mut keyboard, T1S);
    }
    // Three minutes at one bit per 143 milliseconds (and the two phases of
    // each bit that lie before the rising edge of its clock pulse).
    let ones = computer.rising_edges.len() as u64;
    assert_eq!(
        ones,
        1 + (180 * u64::from(T1S) - 142) / u64::from(T143MS + 142)
    );
    assert!(computer.received.iter().all(|&byte| byte == 0xFF));
    assert!(keyboard.kdat() && keyboard.kclk(), "between two ones");

    // The handshake comes at last: $FD and $FE follow, and no $F9.
    handshake(&mut keyboard);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(levels[..BYTE as usize], expected_levels(0xFD));
    handshake(&mut keyboard);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(levels[..BYTE as usize], expected_levels(0xFE));
    handshake(&mut keyboard);
    assert_eq!(keyboard.cycles_until_event(), None);
    assert!(keyboard.kdat() && keyboard.kclk());
}

#[test]
fn keys_held_at_power_on_are_reported_between_fd_and_fe() {
    // "First, it sends an initiate power-up key stream code (value $FD =
    // 11111101), followed by the key codes of all depressed keys (with
    // keyup/down set to down for each key). After all keys are sent (usually
    // there won't be any at all), a terminate key stream code (value $FE =
    // 11111110) is sent."
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    keyboard.key_down(RawKey::ShiftLeft);
    keyboard.key_down(RawKey::Space);
    keyboard.key_down(RawKey::A);
    assert!(computer.run_until_received(&mut keyboard, 6, 20 * u64::from(T1S)));
    // (The order of the keys is a choice of the model: ascending codes.)
    assert_eq!(computer.received, [0xFF, 0xFD, 0x20, 0x40, 0x60, 0xFE]);
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received.len(), 6);
    // The keys are released later: ordinary key-up codes.
    keyboard.key_up(RawKey::A);
    keyboard.key_up(RawKey::ShiftLeft);
    assert!(computer.run_until_received(&mut keyboard, 8, u64::from(T1S)));
    assert_eq!(computer.received[6..], [0xA0, 0xE0]);
}

#[test]
fn more_keys_than_the_type_ahead_buffer_holds_can_be_held_at_power_on() {
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    let mut expected = vec![0xFF, 0xFD];
    // All keys but one: all of them would include Ctrl-Amiga-Amiga.
    for key in RawKey::all().filter(|&key| key != RawKey::AmigaRight) {
        keyboard.key_down(key);
        expected.push(key.code());
    }
    expected.push(0xFE);
    assert_eq!(expected.len(), 98);
    assert!(computer.run_until_received(&mut keyboard, 98, 20 * u64::from(T1S)));
    assert_eq!(computer.received, expected);
    assert!(!keyboard.caps_lock_led(), "the LED is shut off at the end");
}

#[test]
fn a_key_pressed_and_released_before_sync_is_not_reported() {
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    computer.run_fast(&mut keyboard, T143MS);
    keyboard.key_down(RawKey::X);
    computer.run_fast(&mut keyboard, T143MS);
    keyboard.key_up(RawKey::X);
    keyboard.key_down(RawKey::Y);
    assert!(computer.run_until_received(&mut keyboard, 4, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x15, 0xFE]);
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received.len(), 4);
}

#[test]
fn key_events_during_the_stream_follow_the_terminate_code() {
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    keyboard.key_down(RawKey::Z);
    // Until the computer has the eight ones and the handshake is over.
    assert!(computer.run_until_received(&mut keyboard, 1, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF]);
    // $FD is on its way. Z goes up, Q goes down.
    computer.run(&mut keyboard, BIT);
    keyboard.key_up(RawKey::Z);
    keyboard.key_down(RawKey::Q);
    assert!(computer.run_until_received(&mut keyboard, 6, u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x31, 0xFE, 0xB1, 0x10]);
}

#[test]
fn a_missed_handshake_during_the_stream_is_a_lost_sync() {
    // "...only after re-synchronizing due to a handshake time-out."
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    keyboard.key_down(RawKey::M);
    assert!(computer.run_until_received(&mut keyboard, 2, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD]);
    // The computer misses three clock pulses of the key's code.
    computer.misses = 3;
    assert!(computer.run_until_received(&mut keyboard, 6, 20 * u64::from(T1S)));
    assert_eq!(computer.received[3..], [0xF9, 0x37, 0xFE]);
    assert_eq!(computer.received[2] & 0x80, 0x80);
}

#[test]
fn power_on_starts_again_and_keeps_what_is_outside_the_keyboard() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    keyboard.key_down(RawKey::CapsLock);
    keyboard.key_up(RawKey::CapsLock);
    keyboard.key_down(RawKey::Help);
    keyboard.key_down(RawKey::N);
    assert!(computer.run_until_received(&mut keyboard, 1, u64::from(T1S)));
    assert!(keyboard.caps_lock_led());

    // Power off and on in the middle of the transmission of Help.
    computer.run(&mut keyboard, 3 * BIT + 100);
    keyboard.power_on();
    assert!(!keyboard.caps_lock_led());
    assert!(keyboard.is_key_down(RawKey::Help));
    assert!(keyboard.is_key_down(RawKey::N));
    assert!(!keyboard.reset_asserted());
    assert!(!keyboard.kdat() && keyboard.kclk(), "the first one");

    // The computer was switched off and on as well.
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 5, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x36, 0x5F, 0xFE]);
    // What was in the type-ahead buffer is gone.
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received.len(), 5);
}

#[test]
fn power_on_with_no_key_held_equals_a_new_keyboard() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    keyboard.key_down(RawKey::A);
    keyboard.key_up(RawKey::A);
    computer.run(&mut keyboard, 500);
    keyboard.set_kdat_from_computer(true);
    keyboard.power_on();
    assert_eq!(keyboard, Keyboard::new());
}

#[test]
fn caps_lock_held_at_power_on_is_reported_like_any_key() {
    // "...followed by the key codes of all depressed keys (with keyup/down
    // set to down for each key). [...] Finally, the Caps Lock LED is shut
    // off."
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    keyboard.key_down(RawKey::CapsLock);
    assert!(!keyboard.caps_lock_led());
    assert!(computer.run_until_received(&mut keyboard, 4, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0x62, 0xFE]);
    assert!(!keyboard.caps_lock_led());
    // Released: nothing. Pressed again: the LED goes on, "down".
    keyboard.key_up(RawKey::CapsLock);
    keyboard.key_down(RawKey::CapsLock);
    assert!(computer.run_until_received(&mut keyboard, 5, u64::from(T1S)));
    assert_eq!(computer.received[4..], [0x62]);
    assert!(keyboard.caps_lock_led());
}

#[test]
fn the_caps_lock_led_is_shut_off_at_the_end_of_the_stream() {
    // "Finally, the Caps Lock LED is shut off. This marks the end of the
    // start-up sequence, and normal processing commences." A Caps Lock press
    // while the stream is being sent lights the LED (a choice of the model:
    // key events count from the moment the keyboard is in step).
    let mut keyboard = Keyboard::new();
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 1, 20 * u64::from(T1S)));
    computer.run(&mut keyboard, BIT);
    keyboard.key_down(RawKey::CapsLock);
    assert!(keyboard.caps_lock_led());
    assert!(computer.run_until_received(&mut keyboard, 4, u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0xFE, 0x62]);
    assert!(!keyboard.caps_lock_led());
}
