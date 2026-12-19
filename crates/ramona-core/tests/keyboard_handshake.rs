//! The handshake, the wait for it, and what the keyboard does when it does
//! not come.
//!
//! Source: HRM G, "Keyboard Communications" and "Out-of-Sync Condition" (book
//! pages 357 and 359); HRM 8, "How the keyboard data is received" (book page
//! 251).

mod keyboard_common;

use keyboard_common::*;
use ramona_core::keyboard::{RawKey, ResetStyle};

#[test]
fn the_computer_receives_presses_and_releases_in_order() {
    // HRM 8: "A downstroke of the key transmits the value shown here. An
    // upstroke of the key transmits this value plus $80."
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    let events = [
        (true, RawKey::ShiftLeft, 0x60),
        (true, RawKey::A, 0x20),
        (false, RawKey::A, 0xA0),
        (false, RawKey::ShiftLeft, 0xE0),
        (true, RawKey::F10, 0x59),
        (true, RawKey::Numpad0, 0x0F),
        (false, RawKey::F10, 0xD9),
        (false, RawKey::Numpad0, 0x8F),
        (true, RawKey::Backquote, 0x00),
        (false, RawKey::Backquote, 0x80),
        (true, RawKey::AmigaRight, 0x67),
        (false, RawKey::AmigaRight, 0xE7),
    ];
    let mut expected = Vec::new();
    for (down, key, code) in events {
        if down {
            keyboard.key_down(key);
        } else {
            keyboard.key_up(key);
        }
        expected.push(code);
        computer.run(&mut keyboard, 5000);
    }
    assert_eq!(computer.received, expected);
    // One clock pulse per bit and none besides.
    assert_eq!(computer.rising_edges.len(), 8 * expected.len());
}

#[test]
fn events_that_come_faster_than_they_can_be_sent_keep_their_order() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    keyboard.key_down(RawKey::H);
    keyboard.key_down(RawKey::E);
    keyboard.key_up(RawKey::H);
    keyboard.key_down(RawKey::L);
    keyboard.key_up(RawKey::E);
    keyboard.key_up(RawKey::L);
    assert!(computer.run_until_received(&mut keyboard, 6, u64::from(T1S)));
    assert_eq!(computer.received, [0x25, 0x12, 0xA5, 0x28, 0x92, 0xA8]);
}

#[test]
fn the_next_code_is_not_sent_before_the_handshake() {
    // HRM 8: "The keyboard waits for a handshake signal from the system
    // before transmitting any more keystrokes."
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.handshakes = false;
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    // 100 milliseconds: well within the 143 the keyboard waits.
    computer.run(&mut keyboard, T1S / 10);
    assert_eq!(computer.received, [0x20]);
    assert_eq!(computer.rising_edges.len(), 8);
    assert!(keyboard.kdat() && keyboard.kclk());

    // The handshake comes; the second code follows.
    computer.handshakes = true;
    computer.pull_low(&mut keyboard);
    computer.run(&mut keyboard, T85);
    computer.release(&mut keyboard);
    computer.run(&mut keyboard, BYTE + 1000);
    assert_eq!(computer.received, [0x20, 0x35]);
    assert_eq!(computer.rising_edges.len(), 16);
}

#[test]
fn a_handshake_of_one_microsecond_is_noticed() {
    // "The keyboard must be able to detect pulses greater than or equal to
    // 1 microsecond." One microsecond is 3.5 colour clocks.
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.handshake_length = 4;
    let start = computer.now;
    keyboard.key_down(RawKey::A);
    keyboard.key_up(RawKey::A);
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x20, 0xA0]);
    // No time was lost on a time-out.
    assert!(computer.now - start < 2 * u64::from(BYTE) + 1000);
}

#[test]
fn a_handshake_shorter_than_a_colour_clock_is_noticed() {
    // "The handshake detection on the keyboard end will typically use a
    // hardware latch."
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    keyboard.advance(BYTE + 10);
    keyboard.set_kdat_from_computer(false);
    keyboard.set_kdat_from_computer(true);
    // The second code starts at once: its first bit, a 0, then the clock.
    assert_eq!(record(&mut keyboard, BYTE)[..], expected_levels(0x35)[..],);
}

#[test]
fn the_next_code_waits_until_the_computer_lets_go_of_kdat() {
    // "Before the transmission starts, both KCLK and KDAT are high."
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.handshakes = false;
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    computer.run(&mut keyboard, BYTE + 100);
    computer.pull_low(&mut keyboard);
    // The computer holds KDAT low for a whole second.
    computer.run_fast(&mut keyboard, T1S);
    assert_eq!(computer.rising_edges.len(), 8);
    assert!(keyboard.kdat() && keyboard.kclk());
    assert_eq!(keyboard.cycles_until_event(), None);
    // It lets go: the keyboard starts the next code, and there was no
    // time-out in between, so no "lost sync" code either.
    computer.handshakes = true;
    computer.release(&mut keyboard);
    computer.run(&mut keyboard, BYTE + 1000);
    assert_eq!(computer.received, [0x20, 0x35]);
}

#[test]
fn a_handshake_counts_from_the_rising_edge_of_the_last_clock_pulse() {
    // "When the computer has received the eighth bit, it must pulse KDAT low
    // for at least 1 microsecond". (Where exactly the keyboard starts to
    // listen is a choice of the model: see `set_kdat_from_computer`.)
    for delay in [0, 1, T20 - 1, T20, T20 + 1] {
        let mut keyboard = synced_keyboard();
        keyboard.key_down(RawKey::A);
        keyboard.key_up(RawKey::A);
        keyboard.advance(LAST_EDGE + delay);
        keyboard.set_kdat_from_computer(false);
        keyboard.advance(4);
        keyboard.set_kdat_from_computer(true);
        // The rest of the first byte, then the second, key-up, byte.
        let rest = BIT - 2 * T20 - (delay + 4).min(T20);
        if delay + 4 < T20 {
            keyboard.advance(rest);
        }
        let levels = record(&mut keyboard, BYTE);
        assert_eq!(levels, expected_levels(0xA0), "handshake after {delay}");
    }
}

#[test]
fn kdat_held_low_across_the_last_rising_edge_is_a_handshake() {
    // A choice of the model (see `set_kdat_from_computer`): the keyboard
    // looks at the level of KDAT, not at its falling edge.
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    // The computer pulls KDAT low during the last clock pulse...
    keyboard.advance(LAST_EDGE - 10);
    assert!(!keyboard.kclk());
    keyboard.set_kdat_from_computer(false);
    // ...and lets go 85 microseconds later, after the keyboard has released
    // KDAT itself.
    keyboard.advance(T85);
    assert!(keyboard.kdat() && keyboard.kclk());
    assert_eq!(
        keyboard.cycles_until_event(),
        None,
        "waiting for the release"
    );
    keyboard.set_kdat_from_computer(true);
    assert_eq!(record(&mut keyboard, BYTE), expected_levels(0x35));
}

#[test]
fn a_pulse_on_kdat_before_the_last_bit_is_not_a_handshake() {
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    // During the fourth bit.
    keyboard.advance(3 * BIT + 10);
    keyboard.set_kdat_from_computer(false);
    keyboard.advance(T85);
    keyboard.set_kdat_from_computer(true);
    keyboard.advance(T1S / 10);
    // Still waiting: the eighth clock pulse was the last.
    assert!(keyboard.kdat() && keyboard.kclk());
    let until_timeout = LAST_EDGE + T143MS - (3 * BIT + 10 + T85 + T1S / 10);
    assert_eq!(keyboard.cycles_until_event(), Some(until_timeout));
}

#[test]
fn a_pulse_on_kdat_while_nothing_was_sent_is_ignored() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.pull_low(&mut keyboard);
    computer.run(&mut keyboard, T85);
    computer.release(&mut keyboard);
    computer.run(&mut keyboard, 1000);
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    assert!(computer.run_until_received(&mut keyboard, 2, u64::from(T1S)));
    assert_eq!(computer.received, [0x20, 0x35]);
}

#[test]
fn without_a_handshake_the_keyboard_clocks_out_ones_every_143_milliseconds() {
    // "If the handshake pulse does not arrive within 143 ms of the last
    // clock of the transmission, the keyboard will [...] attempt to restore
    // sync by going into resync mode. In this mode, the keyboard clocks out
    // a 1 and waits for a handshake pulse. If none arrives within 143 ms, it
    // clocks out another 1 and waits again."
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.advance(LAST_EDGE);
    // 143 milliseconds after the rising edge of the last clock pulse.
    keyboard.advance(T143MS - 1);
    assert!(keyboard.kdat() && keyboard.kclk());
    for _ in 0..5 {
        keyboard.advance(1);
        // A 1 is a low level; the bit has the timing of every other bit.
        let levels = record(&mut keyboard, BIT + 1);
        let mut expected = Vec::new();
        expected.extend(std::iter::repeat_n((false, true), T20 as usize));
        expected.extend(std::iter::repeat_n((false, false), T20 as usize));
        expected.extend(std::iter::repeat_n((false, true), T20 as usize));
        expected.push((true, true));
        assert_eq!(levels, expected);
        // `record` has let 3 x 71 colour clocks pass; the rising edge of the
        // pulse was 71 colour clocks ago.
        keyboard.advance(T143MS - T20 - 1);
        assert!(keyboard.kdat() && keyboard.kclk());
    }
}

#[test]
fn after_resync_the_keyboard_sends_lost_sync_and_the_code_again() {
    // "Noise or other glitches may cause the keyboard to get out of sync
    // with the computer. This means that the keyboard is finished
    // transmitting a code, but the computer is somewhere in the middle of
    // receiving it. [...] It does this by transmitting a lost sync code
    // (value $F9 = 11111001) to the computer. Then it retransmits the code
    // that had been garbled."
    //
    // The computer misses 1 to 7 of the eight clock pulses.
    for missed in 1..8 {
        let (mut keyboard, mut computer) = synced(ResetStyle::A500);
        computer.misses = missed;
        keyboard.key_down(RawKey::B);
        keyboard.key_up(RawKey::B);
        assert!(computer.run_until_received(&mut keyboard, 4, 3 * u64::from(T1S)));
        // "Once sync is restored, the keyboard will have clocked a garbage
        // character into the computer. [...] Since the keyboard clocks out
        // 1's to restore sync, the garbage character thus transmitted will
        // appear as a key release".
        assert_eq!(computer.received.len(), 4, "{missed} pulses missed");
        assert_eq!(computer.received[0] & 0x80, 0x80);
        assert_eq!(computer.received[1..], [0xF9, 0x35, 0xB5]);
        // It took exactly as many ones as the computer had missed pulses.
        let clocks = computer.rising_edges.len();
        assert_eq!(clocks, 8 + usize::from(missed) + 3 * 8);
        // The ones are 143 milliseconds apart, plus the two phases of the
        // bit that lie before the rising edge of its clock pulse.
        for one in 0..usize::from(missed) {
            let gap = computer.rising_edges[8 + one] - computer.rising_edges[7 + one];
            assert_eq!(gap, u64::from(T143MS + 2 * T20));
        }
    }
}

#[test]
fn a_late_handshake_ends_the_resync_with_lost_sync_and_the_code_again() {
    // The computer has the byte but answers too late: after the first one.
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::Tab);
    keyboard.advance(LAST_EDGE + T143MS + BIT + 5000);
    handshake(&mut keyboard);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(levels[..BYTE as usize], expected_levels(0xF9));
    handshake(&mut keyboard);
    let levels = record(&mut keyboard, BYTE + 1);
    assert_eq!(levels[..BYTE as usize], expected_levels(0x42));
    handshake(&mut keyboard);
    assert_eq!(keyboard.cycles_until_event(), None);
    assert!(keyboard.kdat() && keyboard.kclk());
}

#[test]
fn a_lost_lost_sync_code_is_sent_again() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.handshakes = false;
    keyboard.key_down(RawKey::Return);
    // The byte, the time-out, and seven more ones without any answer.
    computer.run_fast(&mut keyboard, LAST_EDGE + 8 * (T143MS + 2 * T20));
    assert_eq!(computer.received, [0x44, 0xFF]);
    // The eighth one completed a byte of ones. Now the computer answers it.
    computer.pull_low(&mut keyboard);
    computer.run(&mut keyboard, T85);
    computer.release(&mut keyboard);
    // The keyboard sends $F9. The computer does not answer that either.
    computer.run_fast(&mut keyboard, BYTE + 8 * (T143MS + 2 * T20));
    assert_eq!(computer.received, [0x44, 0xFF, 0xF9, 0xFF]);
    // From now on it answers.
    computer.handshakes = true;
    computer.pull_low(&mut keyboard);
    computer.run(&mut keyboard, T85);
    computer.release(&mut keyboard);
    assert!(computer.run_until_received(&mut keyboard, 6, u64::from(T1S)));
    assert_eq!(computer.received, [0x44, 0xFF, 0xF9, 0xFF, 0xF9, 0x44]);
    assert_eq!(keyboard.cycles_until_event(), None);
}

#[test]
fn keys_pressed_during_resync_follow_the_retransmitted_code() {
    let (mut keyboard, mut computer) = synced(ResetStyle::A500);
    computer.misses = 4;
    keyboard.key_down(RawKey::Q);
    computer.run_fast(&mut keyboard, T143MS + T143MS / 2);
    keyboard.key_up(RawKey::Q);
    keyboard.key_down(RawKey::W);
    assert!(computer.run_until_received(&mut keyboard, 5, 3 * u64::from(T1S)));
    assert_eq!(computer.received[1..], [0xF9, 0x10, 0x90, 0x11]);
}

#[test]
fn a_handshake_at_the_last_moment_is_in_time() {
    let mut keyboard = synced_keyboard();
    keyboard.key_down(RawKey::A);
    keyboard.key_down(RawKey::B);
    keyboard.advance(LAST_EDGE + T143MS - 1);
    handshake(&mut keyboard);
    // No ones, no $F9: the next code follows directly.
    let levels = record(&mut keyboard, BYTE);
    assert_eq!(levels, expected_levels(0x35));
}
