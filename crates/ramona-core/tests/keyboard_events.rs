//! Time: `advance`, `cycles_until_event`, and randomised runs.
//!
//! These tests do not check behaviour against the manual. They check that
//! the model keeps its own promises: that time can be cut into pieces in any
//! way, that `cycles_until_event` never lets a change slip through, and that
//! no sequence of inputs makes it panic or stall.

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{KEY_TABLE, Keyboard, RawKey, ResetStyle};

/// Everything the machine can read from the keyboard.
fn outputs(keyboard: &Keyboard) -> (bool, bool, bool, bool) {
    (
        keyboard.kdat(),
        keyboard.kclk(),
        keyboard.reset_asserted(),
        keyboard.caps_lock_led(),
    )
}

fn random_key(random: &mut Random) -> RawKey {
    // One time in four, one of the keys that matter for reset and Caps Lock.
    if random.below(4) == 0 {
        let special = [
            RawKey::Control,
            RawKey::AmigaLeft,
            RawKey::AmigaRight,
            RawKey::CapsLock,
        ];
        special[random.below(4) as usize]
    } else {
        KEY_TABLE[random.below(KEY_TABLE.len() as u64) as usize].key
    }
}

/// One random input to the keyboard.
fn random_input(random: &mut Random, keyboard: &mut Keyboard) {
    match random.below(10) {
        0..=3 => keyboard.key_down(random_key(random)),
        4..=7 => keyboard.key_up(random_key(random)),
        8 => keyboard.set_kdat_from_computer(false),
        _ => keyboard.set_kdat_from_computer(true),
    }
}

/// Lets `ticks` colour clocks pass for two copies of the same keyboard: for
/// `fast` from event to event, for `slow` one colour clock at a time. Checks
/// that no output changes before the announced event and that the two end up
/// in the same state.
fn advance_both(fast: &mut Keyboard, slow: &mut Keyboard, ticks: u32) {
    let mut left = ticks;
    while left > 0 {
        let announced = fast.cycles_until_event();
        assert_ne!(announced, Some(0));
        let step = announced.map_or(left, |event| event.min(left));
        let before = outputs(slow);
        for tick in 1..=step {
            slow.advance(1);
            if announced.is_none_or(|event| tick < event) {
                assert_eq!(outputs(slow), before, "a change before the event");
                assert_eq!(
                    slow.cycles_until_event(),
                    announced.map(|event| event - tick)
                );
            }
        }
        fast.advance(step);
        assert_eq!(fast, slow);
        left -= step;
    }
}

#[test]
fn advancing_by_cycles_until_event_never_skips_a_change() {
    let mut random = Random::new(0xA11CE);
    for round in 0..40 {
        let style = if round % 2 == 0 {
            ResetStyle::A500
        } else {
            ResetStyle::Warning
        };
        let mut fast = Keyboard::with_config(3_546_895, style);
        let mut slow = fast.clone();
        // Get through the power-up sequence in most rounds.
        if round % 4 != 0 {
            for _ in 0..3 {
                advance_both(&mut fast, &mut slow, BYTE + 50);
                for keyboard in [&mut fast, &mut slow] {
                    handshake(keyboard);
                }
            }
        }
        for _ in 0..60 {
            let mut inputs = random.clone_state();
            random_input(&mut random, &mut fast);
            random_input(&mut inputs, &mut slow);
            assert_eq!(fast, slow);
            let ticks = match random.below(8) {
                0 => 0,
                1..=4 => random.below(600) as u32,
                5..=6 => random.below(4000) as u32,
                _ => random.below(30_000) as u32,
            };
            advance_both(&mut fast, &mut slow, ticks);
        }
    }
}

#[test]
fn the_long_waits_are_announced_exactly() {
    // The handshake time-out, tick by tick.
    let mut fast = synced_keyboard();
    let mut slow = fast.clone();
    fast.key_down(RawKey::A);
    slow.key_down(RawKey::A);
    advance_both(&mut fast, &mut slow, BYTE + 3 * T143MS);

    // The 500 milliseconds of a hard reset.
    let mut fast = synced_keyboard();
    for key in [RawKey::Control, RawKey::AmigaLeft, RawKey::AmigaRight] {
        fast.key_down(key);
    }
    fast.key_up(RawKey::Control);
    let mut slow = fast.clone();
    assert!(fast.reset_asserted());
    advance_both(&mut fast, &mut slow, T500MS + 1000);
    assert!(!fast.reset_asserted());

    // The 250 milliseconds after the second reset warning code.
    let (mut fast, _) = synced(ResetStyle::Warning);
    for key in [RawKey::Control, RawKey::AmigaLeft, RawKey::AmigaRight] {
        fast.key_down(key);
    }
    let mut slow = fast.clone();
    // The code of Ctrl, which was on the wire, and the first warning code
    // get their handshakes. The second warning code gets no answer.
    for _ in 0..2 {
        advance_both(&mut fast, &mut slow, BYTE + 50);
        handshake(&mut fast);
        handshake(&mut slow);
    }
    advance_both(&mut fast, &mut slow, BYTE + 50);
    assert!(!fast.reset_asserted());
    advance_both(&mut fast, &mut slow, T250MS);
    assert!(fast.reset_asserted());
}

#[test]
fn time_can_be_cut_into_pieces_in_any_way() {
    let mut random = Random::new(0xC0FFEE);
    for round in 0..300 {
        let style = if round % 2 == 0 {
            ResetStyle::A500
        } else {
            ResetStyle::Warning
        };
        let mut whole = Keyboard::with_config(3_546_895, style);
        let mut pieces = whole.clone();
        for _ in 0..40 {
            let mut inputs = random.clone_state();
            random_input(&mut random, &mut whole);
            random_input(&mut inputs, &mut pieces);
            let total = match random.below(4) {
                0 => random.below(500) as u32,
                1 => random.below(5000) as u32,
                2 => random.below(2 * u64::from(T143MS)) as u32,
                _ => random.below(12 * u64::from(T1S)) as u32,
            };
            whole.advance(total);
            // A few small pieces, then pieces of any size.
            let mut left = total;
            let mut small_pieces = 50;
            while left > 0 {
                let piece = if small_pieces > 0 {
                    small_pieces -= 1;
                    1 + random.below(300) as u32
                } else {
                    1 + random.below(u64::from(left)) as u32
                };
                let piece = piece.min(left);
                pieces.advance(piece);
                left -= piece;
            }
            pieces.advance(0);
            assert_eq!(whole, pieces);
        }
    }
}

#[test]
fn random_inputs_never_panic_and_never_stall() {
    let mut random = Random::new(0xF00D);
    let frequencies = [3_546_895, 3_579_545, 1_000_000, 28_375_160];
    for round in 0..240_usize {
        let style = if round % 2 == 0 {
            ResetStyle::A500
        } else {
            ResetStyle::Warning
        };
        let mut keyboard = Keyboard::with_config(frequencies[round % frequencies.len()], style);
        let mut held = std::collections::BTreeSet::new();
        for _ in 0..500 {
            match random.below(16) {
                0..=4 => {
                    let key = random_key(&mut random);
                    keyboard.key_down(key);
                    held.insert(key);
                }
                5..=9 => {
                    let key = random_key(&mut random);
                    keyboard.key_up(key);
                    held.remove(&key);
                }
                10 => keyboard.set_kdat_from_computer(false),
                11..=12 => keyboard.set_kdat_from_computer(true),
                13 => handshake(&mut keyboard),
                14 if random.below(20) == 0 => keyboard.power_on(),
                _ => {}
            }
            let ticks = match random.below(200) {
                0..=19 => 0,
                20..=139 => random.below(1000) as u32,
                140..=196 => random.below(u64::from(T1S)) as u32,
                197..=198 => random.below(u64::from(u32::MAX)) as u32,
                _ => u32::MAX,
            };
            keyboard.advance(ticks);

            assert_ne!(keyboard.cycles_until_event(), Some(0));
            if keyboard.reset_asserted() {
                // During a hard reset the keyboard sends nothing.
                assert!(keyboard.kdat());
                assert_eq!(keyboard.kclk(), style == ResetStyle::A500);
            }
            if !keyboard.kclk() && !keyboard.reset_asserted() {
                // A clock pulse ends by itself, and soon.
                assert!(keyboard.cycles_until_event().is_some());
            }
            for info in &KEY_TABLE {
                assert_eq!(keyboard.is_key_down(info.key), held.contains(&info.key));
            }
            let copy = keyboard.clone();
            assert_eq!(copy, keyboard);
            assert!(!format!("{keyboard:?}").is_empty());
        }
    }
}

#[test]
fn the_same_inputs_give_the_same_state() {
    let run = || {
        let mut random = Random::new(42);
        let mut keyboard = Keyboard::new();
        for _ in 0..2000 {
            random_input(&mut random, &mut keyboard);
            keyboard.advance(random.below(3000) as u32);
        }
        keyboard
    };
    assert_eq!(run(), run());
}

/// What the test expects the computer to receive for a key event, by the
/// rules of HRM G, "Keycodes" and "Caps Lock Key".
struct Expectation {
    held: std::collections::BTreeSet<RawKey>,
    caps_lock: bool,
    codes: Vec<u8>,
}

impl Expectation {
    fn event(&mut self, key: RawKey, down: bool) {
        if down == self.held.contains(&key) {
            return; // no change of the key: nothing is sent
        }
        if down {
            self.held.insert(key);
        } else {
            self.held.remove(&key);
        }
        if key == RawKey::CapsLock {
            if down {
                self.caps_lock = !self.caps_lock;
                self.codes.push(if self.caps_lock { 0x62 } else { 0xE2 });
            }
        } else {
            self.codes.push(key.code() | if down { 0 } else { 0x80 });
        }
    }
}

#[test]
fn random_typing_arrives_complete_and_in_order() {
    let mut random = Random::new(0xBEEF);
    for _ in 0..20 {
        let (mut keyboard, mut computer) = synced(ResetStyle::A500);
        let mut expected = Expectation {
            held: Default::default(),
            caps_lock: false,
            codes: Vec::new(),
        };
        for _ in 0..400 {
            // Any key but the right Amiga key, so that there is no reset.
            let key = KEY_TABLE[random.below(KEY_TABLE.len() as u64) as usize].key;
            if key == RawKey::AmigaRight {
                continue;
            }
            let down = random.below(2) == 0;
            if down {
                keyboard.key_down(key);
            } else {
                keyboard.key_up(key);
            }
            expected.event(key, down);
            // Slow enough for the keyboard to keep up: a byte and its
            // handshake take about 2100 colour clocks.
            computer.run_fast(&mut keyboard, 2200 + random.below(20_000) as u32);
        }
        computer.run_fast(&mut keyboard, T1S);
        assert_eq!(computer.received, expected.codes);
        assert_eq!(keyboard.caps_lock_led(), expected.caps_lock);
        assert_eq!(computer.rising_edges.len(), 8 * expected.codes.len());
    }
}

#[test]
fn random_bursts_lose_events_only_with_an_overflow_code() {
    let mut random = Random::new(0xD1CE);
    let mut overflows = 0;
    for _ in 0..40 {
        let (mut keyboard, mut computer) = synced(ResetStyle::A500);
        let mut expected = Expectation {
            held: Default::default(),
            caps_lock: false,
            codes: Vec::new(),
        };
        for _ in 0..300 {
            let key = KEY_TABLE[random.below(KEY_TABLE.len() as u64) as usize].key;
            if key == RawKey::AmigaRight || key == RawKey::CapsLock {
                continue;
            }
            let down = random.below(2) == 0;
            if down {
                keyboard.key_down(key);
            } else {
                keyboard.key_up(key);
            }
            expected.event(key, down);
            // Bursts: mostly no time at all between two events.
            if random.below(12) == 0 {
                computer.run_fast(&mut keyboard, random.below(40_000) as u32);
            }
        }
        computer.run_fast(&mut keyboard, T1S);

        // Without the overflow codes, what arrived is what was typed, in
        // order, with gaps only where an overflow code says so.
        let mut typed = expected.codes.iter();
        let mut gap_allowed = false;
        for &code in &computer.received {
            if code == 0xFA {
                gap_allowed = true;
                overflows += 1;
                continue;
            }
            let skipped = typed.position(|&wanted| wanted == code);
            match skipped {
                Some(0) => {}
                Some(_) => assert!(gap_allowed, "events lost without an overflow code"),
                None => panic!("{code:#04X} was never typed"),
            }
        }
        if !computer.received.contains(&0xFA) {
            assert_eq!(computer.received, expected.codes);
        }
        // The buffer never held more than ten codes: between two overflow
        // codes at most ten key codes arrive... and at least ten arrive
        // before the first.
        if let Some(first) = computer.received.iter().position(|&code| code == 0xFA) {
            assert!(first >= 10);
        }
    }
    assert!(
        overflows > 0,
        "the bursts should overflow the buffer sometimes"
    );
}
