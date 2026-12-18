//! The joystick-mouse counters JOY0DAT and JOY1DAT, and JOYTEST.
//!
//! Sources: Amiga Hardware Reference Manual (AHRM), appendix A, JOY0DAT/
//! JOY1DAT and JOYTEST; chapter 8, Tables 8-2 and 8-3.

use ramona_core::denise::registers::*;
use ramona_core::denise::{ControllerPins, Denise};

fn read(denise: &mut Denise, port: usize) -> u16 {
    let offset = if port == 0 { JOY0DAT } else { JOY1DAT };
    denise.read_register(offset).unwrap()
}

/// The four switches as the manual says to read them (AHRM Table 8-3 and
/// the table in appendix A): right is bit 1, left is bit 9, back is bit 1
/// xor bit 0, forward is bit 9 xor bit 8.
fn decode(value: u16) -> ControllerPins {
    let bit = |n: u16| value & (1 << n) != 0;
    ControllerPins {
        forward: bit(9) != bit(8),
        back: bit(1) != bit(0),
        left: bit(9),
        right: bit(1),
    }
}

fn pins(code: u8) -> ControllerPins {
    ControllerPins {
        forward: code & 1 != 0,
        back: code & 2 != 0,
        left: code & 4 != 0,
        right: code & 8 != 0,
    }
}

#[test]
fn every_joystick_state_reads_back_by_the_manuals_rule() {
    for port in 0..2 {
        // From every state to every state, so that no history matters.
        for from in 0..16u8 {
            for to in 0..16u8 {
                let mut denise = Denise::default();
                denise.set_controller_pins(port, pins(from));
                assert_eq!(decode(read(&mut denise, port)), pins(from));
                denise.set_controller_pins(port, pins(to));
                assert_eq!(decode(read(&mut denise, port)), pins(to), "{from} to {to}");
                assert_eq!(denise.controller_pins(port), pins(to));
                // The other port is untouched.
                assert_eq!(read(&mut denise, 1 - port), 0);
            }
        }
    }
}

#[test]
fn the_single_directions_read_as_the_manual_tabulates() {
    let mut denise = Denise::default();
    let mut set = |forward, back, left, right| {
        denise.set_controller_pins(
            1,
            ControllerPins {
                forward,
                back,
                left,
                right,
            },
        );
        read(&mut denise, 1) & 0x0303
    };
    assert_eq!(set(false, false, false, false), 0x0000);
    // Right: X1 set, and X0 set so that X1 xor X0 (back) is 0.
    assert_eq!(set(false, false, false, true), 0x0003);
    // Back: X1 xor X0.
    assert_eq!(set(false, true, false, false), 0x0001);
    // Left: Y1 set, Y0 set.
    assert_eq!(set(false, false, true, false), 0x0300);
    // Forward: Y1 xor Y0.
    assert_eq!(set(true, false, false, false), 0x0100);
    // Forward and right.
    assert_eq!(set(true, false, false, true), 0x0103);
    // Back and left.
    assert_eq!(set(false, true, true, false), 0x0301);
}

#[test]
fn reading_the_counters_does_not_change_them() {
    let mut denise = Denise::default();
    denise.move_mouse(0, 17, -5);
    let first = read(&mut denise, 0);
    assert_eq!(read(&mut denise, 0), first);
}

#[test]
fn a_mouse_counts_up_to_the_right_and_down() {
    // "The counters increment when the mouse is moved to the right or
    // 'down'. The counters decrement when the mouse is moved to the left or
    // 'up'" (AHRM chapter 8). Vertical count in bits 15-8, horizontal in
    // bits 7-0.
    let mut denise = Denise::default();
    denise.move_mouse(0, 5, 0);
    assert_eq!(read(&mut denise, 0), 0x0005);
    denise.move_mouse(0, 0, 3);
    assert_eq!(read(&mut denise, 0), 0x0305);
    denise.move_mouse(0, -6, -4);
    assert_eq!(read(&mut denise, 0), 0xFFFF);
    assert_eq!(read(&mut denise, 1), 0x0000);
    denise.move_mouse(1, 100, 100);
    denise.move_mouse(1, 100, 100);
    assert_eq!(read(&mut denise, 1), 0xC8C8);
    // The counters "wrap around": Table 8-2, from 200 down by 100 twice.
    denise.move_mouse(1, 100, 100);
    assert_eq!(read(&mut denise, 1), 0x2C2C);
    denise.move_mouse(1, -45, -45);
    denise.move_mouse(1, -55, -55);
    assert_eq!(read(&mut denise, 1), 0xC8C8);
}

#[test]
fn quadrature_pulses_on_the_pins_count_one_per_step() {
    // The horizontal counter of port 0: `back` is the pulse pin (H), `right`
    // the quadrature pin (HQ). One full cycle is four steps.
    let mut denise = Denise::default();
    let cycle = [(true, false), (true, true), (false, true), (false, false)];
    let mut expected = 0u8;
    for _ in 0..70 {
        for (back, right) in cycle {
            denise.set_controller_pins(
                0,
                ControllerPins {
                    back,
                    right,
                    ..Default::default()
                },
            );
            expected = expected.wrapping_add(1);
            assert_eq!(read(&mut denise, 0), u16::from(expected));
        }
    }
    // And back again, the cycle reversed: through zero and below.
    for _ in 0..75 {
        for (back, right) in [(false, true), (true, true), (true, false), (false, false)] {
            denise.set_controller_pins(
                0,
                ControllerPins {
                    back,
                    right,
                    ..Default::default()
                },
            );
            expected = expected.wrapping_sub(1);
            assert_eq!(read(&mut denise, 0), u16::from(expected));
        }
    }
    assert_eq!(expected, 0u8.wrapping_sub(20));

    // The vertical counter the same way: `forward` is V, `left` is VQ.
    let mut denise = Denise::default();
    for step in 1..=10u16 {
        let (forward, left) = cycle[usize::from(step - 1) % 4];
        denise.set_controller_pins(
            1,
            ControllerPins {
                forward,
                left,
                ..Default::default()
            },
        );
        assert_eq!(read(&mut denise, 1), step << 8);
    }
}

#[test]
fn moving_the_mouse_is_the_same_as_stepping_the_pins() {
    let mut by_pins = Denise::default();
    let mut by_mouse = Denise::default();
    let cycle = [(true, false), (true, true), (false, true), (false, false)];
    for (step, (back, right)) in cycle.iter().cycle().take(11).enumerate() {
        by_pins.set_controller_pins(
            0,
            ControllerPins {
                back: *back,
                right: *right,
                ..Default::default()
            },
        );
        by_mouse.move_mouse(0, 1, 0);
        assert_eq!(by_pins, by_mouse, "step {step}");
    }
}

#[test]
fn both_pins_changing_at_once_moves_only_the_low_bits() {
    // No valid quadrature step and no direction. The choice made: the two
    // low bits follow the pins, the upper six stay.
    let mut denise = Denise::default();
    denise.write_register(JOYTEST, 0x5454);
    denise.set_controller_pins(
        0,
        ControllerPins {
            forward: true,
            back: true,
            left: true,
            right: true,
        },
    );
    // Both pins of a counter set: bit 1 set, bit 0 = 1 xor 1 = 0.
    assert_eq!(read(&mut denise, 0), 0x5656);
    denise.set_controller_pins(0, ControllerPins::default());
    assert_eq!(read(&mut denise, 0), 0x5454);
}

#[test]
fn joytest_writes_the_upper_six_bits_of_all_four_counters() {
    let mut denise = Denise::default();
    denise.set_controller_pins(0, pins(0b1000)); // right: X low bits 11
    denise.set_controller_pins(1, pins(0b0001)); // forward: Y low bits 01
    denise.write_register(JOYTEST, 0xABCD);
    // $AB = 1010_1011: upper six bits 1010_10; $CD = 1100_1101: 1100_11.
    assert_eq!(read(&mut denise, 0), 0xA8CF);
    assert_eq!(read(&mut denise, 1), 0xA9CC);
    denise.write_register(JOYTEST, 0x0000);
    assert_eq!(read(&mut denise, 0), 0x0003);
    assert_eq!(read(&mut denise, 1), 0x0100);
    // Counting goes on from the written value.
    denise.write_register(JOYTEST, 0x00FC);
    denise.set_controller_pins(1, ControllerPins::default());
    assert_eq!(read(&mut denise, 1), 0x00FC);
    denise.move_mouse(1, 4, 0);
    assert_eq!(read(&mut denise, 1), 0x0000);
}

#[test]
fn the_joy_registers_cannot_be_written() {
    let mut denise = Denise::default();
    denise.move_mouse(0, 9, 9);
    denise.write_register(JOY0DAT, 0x1234);
    denise.write_register(JOY1DAT, 0x1234);
    assert_eq!(read(&mut denise, 0), 0x0909);
    assert_eq!(read(&mut denise, 1), 0x0000);
}

#[test]
fn reset_clears_the_counts_and_keeps_the_pins() {
    let mut denise = Denise::default();
    denise.move_mouse(0, 100, 50);
    denise.set_controller_pins(1, pins(0b1010)); // back and right
    denise.write_register(JOYTEST, 0xFFFF);
    denise.reset();
    // The pins are outside the chip and still held.
    assert_eq!(denise.controller_pins(1), pins(0b1010));
    assert_eq!(decode(read(&mut denise, 1)), pins(0b1010));
    assert_eq!(read(&mut denise, 1) & 0xFCFC, 0);
    assert_eq!(read(&mut denise, 0) & 0xFCFC, 0);
}
