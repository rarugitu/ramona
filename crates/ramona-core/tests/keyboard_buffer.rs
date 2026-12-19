//! Caps Lock, repeated key events and the type-ahead buffer.
//!
//! Source: HRM G, "Caps Lock Key" (book page 359) and "Special Codes" (book
//! page 364); HRM 8, "How the keyboard data is received" (book page 251):
//! "the keyboard microprocessor holds keys in a 10 keycode type-ahead
//! buffer."

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{
    CODE_BUFFER_OVERFLOW, CODE_INITIATE_POWER_UP_STREAM, CODE_LOST_SYNC, CODE_RESET_WARNING,
    CODE_SELF_TEST_FAILED, CODE_TERMINATE_POWER_UP_STREAM, KEY_UP_FLAG, RawKey, ResetStyle,
    TYPE_AHEAD_CAPACITY,
};

/// Ten keys that are not special in any way, and their codes.
const TEN_KEYS: [RawKey; 10] = [
    RawKey::Q,
    RawKey::W,
    RawKey::E,
    RawKey::R,
    RawKey::T,
    RawKey::Y,
    RawKey::U,
    RawKey::I,
    RawKey::O,
    RawKey::P,
];
const TEN_CODES: [u8; 10] = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19];

#[test]
fn the_special_codes_are_those_of_the_manual() {
    // HRM G, "Special Codes".
    assert_eq!(CODE_RESET_WARNING, 0x78);
    assert_eq!(CODE_LOST_SYNC, 0xF9);
    assert_eq!(CODE_BUFFER_OVERFLOW, 0xFA);
    assert_eq!(CODE_SELF_TEST_FAILED, 0xFC);
    assert_eq!(CODE_INITIATE_POWER_UP_STREAM, 0xFD);
    assert_eq!(CODE_TERMINATE_POWER_UP_STREAM, 0xFE);
    assert_eq!(KEY_UP_FLAG, 0x80);
    assert_eq!(TYPE_AHEAD_CAPACITY, 10);
}

#[test]
fn caps_lock_reports_the_led_and_only_when_pushed_down() {
    // "This key is different from all the others in that it generates a
    // keycode only when it is pushed down, never when it is released.
    // However, the up/down bit is still used. When pushing the Caps Lock key
    // turns on the Caps Lock LED, the up/down bit will be 0; when pushing
    // Caps Lock shuts off the LED, the up/down bit will be 1."
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    assert!(!keyboard.caps_lock_led());

    keyboard.key_down(RawKey::CapsLock);
    assert!(keyboard.caps_lock_led());
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x62]);

    keyboard.key_up(RawKey::CapsLock);
    assert!(keyboard.caps_lock_led());
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x62]);
    assert_eq!(keyboard.cycles_until_event(), None);

    keyboard.key_down(RawKey::CapsLock);
    assert!(!keyboard.caps_lock_led());
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x62, 0xE2]);

    keyboard.key_up(RawKey::CapsLock);
    assert!(!keyboard.caps_lock_led());
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x62, 0xE2]);

    keyboard.key_down(RawKey::CapsLock);
    keyboard.key_up(RawKey::CapsLock);
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x62, 0xE2, 0x62]);
    assert!(keyboard.caps_lock_led());
}

#[test]
fn a_key_that_is_already_down_or_up_sends_nothing() {
    // The host repeats `keydown` events while a key is held.
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    keyboard.key_up(RawKey::A);
    for _ in 0..20 {
        keyboard.key_down(RawKey::A);
        keyboard.key_down(RawKey::CapsLock);
        computer.run(&mut keyboard, 3000);
    }
    assert!(keyboard.is_key_down(RawKey::A));
    keyboard.key_up(RawKey::A);
    keyboard.key_up(RawKey::A);
    assert!(!keyboard.is_key_down(RawKey::A));
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received, [0x20, 0x62, 0xA0]);
    assert!(keyboard.caps_lock_led());
}

#[test]
fn ten_codes_are_held_while_the_computer_does_not_take_them() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    // The computer holds KDAT low: the keyboard cannot send.
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    computer.run_fast(&mut keyboard, T1S);
    assert!(computer.rising_edges.is_empty());
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 10, u64::from(T1S)));
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received, TEN_CODES);
}

#[test]
fn an_eleventh_code_is_lost_and_reported_as_overflow() {
    // "FA Keyboard output buffer overflow". (Where the code appears among
    // the others is a choice of the model: after the ten that were kept.)
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    keyboard.key_down(RawKey::A);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 11, u64::from(T1S)));
    computer.run_fast(&mut keyboard, T1S);
    let mut expected = TEN_CODES.to_vec();
    expected.push(0xFA);
    assert_eq!(computer.received, expected);
    // The keyboard still knows that the key is down, and reports its
    // release, for which there is room again.
    assert!(keyboard.is_key_down(RawKey::A));
    keyboard.key_up(RawKey::A);
    computer.run(&mut keyboard, 5000);
    assert_eq!(computer.received[11..], [0xA0]);
}

#[test]
fn the_code_being_sent_counts_as_one_of_the_ten() {
    // A choice of the model: see TYPE_AHEAD_CAPACITY.
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.handshakes = false;
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    // The first code is out and waits for its handshake.
    computer.run(&mut keyboard, BYTE + 100);
    assert_eq!(computer.received, [0x10]);
    keyboard.key_down(RawKey::A);
    computer.handshakes = true;
    computer.pull_low(&mut keyboard);
    computer.run(&mut keyboard, T85);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 11, u64::from(T1S)));
    let mut expected = TEN_CODES.to_vec();
    expected.push(0xFA);
    assert_eq!(computer.received, expected);
}

#[test]
fn many_lost_events_are_reported_once() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    for key in [RawKey::A, RawKey::S, RawKey::D, RawKey::F] {
        keyboard.key_down(key);
        keyboard.key_up(key);
    }
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 11, u64::from(T1S)));
    computer.run_fast(&mut keyboard, T1S);
    let mut expected = TEN_CODES.to_vec();
    expected.push(0xFA);
    assert_eq!(computer.received, expected);
}

#[test]
fn events_after_an_overflow_follow_the_overflow_code() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    keyboard.key_down(RawKey::A); // lost
    computer.release(&mut keyboard);
    // Three codes are taken; there is room for three more.
    assert!(computer.run_until_received(&mut keyboard, 3, u64::from(T1S)));
    computer.pull_low(&mut keyboard);
    keyboard.key_down(RawKey::Z);
    keyboard.key_down(RawKey::X);
    keyboard.key_down(RawKey::C);
    keyboard.key_down(RawKey::V); // lost: the overflow code is still waiting
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 14, u64::from(T1S)));
    computer.run_fast(&mut keyboard, T1S);
    let mut expected = TEN_CODES.to_vec();
    expected.extend([0xFA, 0x31, 0x32, 0x33]);
    assert_eq!(computer.received, expected);

    // Once the overflow code is out, a new overflow is reported anew.
    computer.received.clear();
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_up(key);
    }
    keyboard.key_up(RawKey::Z);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 11, u64::from(T1S)));
    let mut expected: Vec<u8> = TEN_CODES.iter().map(|code| code | 0x80).collect();
    expected.push(0xFA);
    assert_eq!(computer.received, expected);
}

#[test]
fn a_caps_lock_press_lost_to_overflow_leaves_the_led_alone() {
    // A choice of the model: see `Keyboard::key_down`.
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    keyboard.key_down(RawKey::CapsLock);
    assert!(!keyboard.caps_lock_led());
    keyboard.key_up(RawKey::CapsLock);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 11, u64::from(T1S)));
    // The next press is the one that lights the LED and says "down".
    keyboard.key_down(RawKey::CapsLock);
    assert!(keyboard.caps_lock_led());
    assert!(computer.run_until_received(&mut keyboard, 12, u64::from(T1S)));
    assert_eq!(computer.received[10..], [0xFA, 0x62]);
}

#[test]
fn an_overflow_code_that_gets_no_handshake_is_sent_again() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    for key in TEN_KEYS {
        keyboard.key_down(key);
    }
    keyboard.key_down(RawKey::A);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 10, u64::from(T1S)));
    // The computer misses two clock pulses of the overflow code.
    computer.misses = 2;
    assert!(computer.run_until_received(&mut keyboard, 13, 3 * u64::from(T1S)));
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.received[11..], [0xF9, 0xFA]);
    assert_eq!(computer.received.len(), 13);
}
