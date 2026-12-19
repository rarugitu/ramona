//! The joystick-mouse counters JOY0DAT and JOY1DAT, which physically live in
//! Denise.
//!
//! Sources: AHRM appendix A, entries JOY0DAT/JOY1DAT and JOYTEST; chapter 8,
//! "Reading mouse/trackball controllers" and "Reading digital joystick
//! controllers" (Table 8-3); appendix E, "Game controller interface to
//! mouse/trackball quadrature inputs".
//!
//! Each controller port has two 8-bit counters, a vertical one in the upper
//! byte of JOYxDAT and a horizontal one in the lower byte. Each counter is
//! clocked by two connector pins in quadrature:
//!
//! | pin | joystick | mouse | counter |
//! |-----|----------|-------|---------|
//! | 1 | forward | V (vertical pulses) | vertical |
//! | 3 | left | VQ (vertical quadrature pulses) | vertical |
//! | 2 | back | H (horizontal pulses) | horizontal |
//! | 4 | right | HQ (horizontal quadrature pulses) | horizontal |
//!
//! How the two pins drive a counter is derived from two statements of
//! appendix A. First, "Bits 1 and 0 of each counter may be read to determine
//! the state of these two clock pins". Second, the joystick table: left is
//! Y1, right is X1, forward is `Y1 xor Y0`, back is `X1 xor X0`. So bit 1 of
//! a counter is the state of its quadrature pin (3 or 4), and bit 0 is that
//! state exclusive-or the state of its pulse pin (1 or 2). Read as a 2-bit
//! number, the four pin states of a quadrature cycle are then 0, 1, 2, 3 in
//! order: the two low bits are the binary form of the quadrature state, and
//! the upper six bits count how often that cycle wrapped. JOYTEST fits this:
//! it writes bits 7-2 of every counter and has no bits for 1 and 0.
//!
//! Pin states are taken as true logic, "1 = switch closed" (Table 8-3): the
//! connector pins are active low, so `true` here means the pin is pulled to
//! ground.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer};

/// The four direction pins of one controller port, in true logic: `true`
/// means the joystick switch is closed (the pin is pulled low).
///
/// For a mouse the same pins carry the quadrature pulses: `forward` is V,
/// `left` is VQ, `back` is H and `right` is HQ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControllerPins {
    /// Connector pin 1: joystick forward, mouse vertical pulses (V).
    pub forward: bool,
    /// Connector pin 2: joystick back, mouse horizontal pulses (H).
    pub back: bool,
    /// Connector pin 3: joystick left, mouse vertical quadrature pulses (VQ).
    pub left: bool,
    /// Connector pin 4: joystick right, mouse horizontal quadrature pulses
    /// (HQ).
    pub right: bool,
}

/// The two low bits of a counter for a pair of pins: bit 1 is the quadrature
/// pin, bit 0 is the quadrature pin exclusive-or the pulse pin.
const fn quadrature_bits(pulse: bool, quadrature: bool) -> u8 {
    ((quadrature as u8) << 1) | (quadrature as u8 ^ pulse as u8)
}

/// The pin states that produce the two low bits `bits` of a counter, as
/// (pulse pin, quadrature pin). The inverse of [`quadrature_bits`].
const fn quadrature_pins(bits: u8) -> (bool, bool) {
    let quadrature = bits & 2 != 0;
    let pulse = quadrature != (bits & 1 != 0);
    (pulse, quadrature)
}

/// The counter value after its pins moved to the state whose 2-bit form is
/// `low`.
///
/// One step forward through the quadrature cycle counts up and one step back
/// counts down, with the carry or borrow going into the upper six bits.
///
/// UNDOCUMENTED: what the counter does when both of its pins change between
/// two samples, which is no valid quadrature step and has no direction. The
/// two low bits follow the pins, as the manual says they always do, and the
/// upper six bits are left as they are.
const fn clock_counter(counter: u8, low: u8) -> u8 {
    let old = counter & 3;
    let upper = counter >> 2;
    let upper = match (old, low) {
        (3, 0) => upper.wrapping_add(1),
        (0, 3) => upper.wrapping_sub(1),
        _ => upper,
    };
    ((upper & 0x3F) << 2) | low
}

/// The counters and pin states of both controller ports.
///
/// Reset state: all four counters zero, all pins released.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Counters {
    /// Pin states, by port.
    pins: [ControllerPins; 2],
    /// Vertical counters, by port: the upper byte of JOYxDAT.
    vertical: [u8; 2],
    /// Horizontal counters, by port: the lower byte of JOYxDAT.
    horizontal: [u8; 2],
}

impl Counters {
    /// Clears the upper six bits of every counter. The two low bits keep
    /// showing the pins, which are outside the chip.
    pub(super) fn reset(&mut self) {
        for port in 0..2 {
            self.vertical[port] &= 3;
            self.horizontal[port] &= 3;
        }
    }

    pub(super) fn pins(&self, port: usize) -> ControllerPins {
        self.pins[port & 1]
    }

    pub(super) fn set_pins(&mut self, port: usize, pins: ControllerPins) {
        let port = port & 1;
        self.pins[port] = pins;
        self.vertical[port] = clock_counter(
            self.vertical[port],
            quadrature_bits(pins.forward, pins.left),
        );
        self.horizontal[port] = clock_counter(
            self.horizontal[port],
            quadrature_bits(pins.back, pins.right),
        );
    }

    /// Moves the pins of `port` through `dx` and `dy` quadrature steps, the
    /// way a mouse does: each step changes one pin and counts by one.
    pub(super) fn move_mouse(&mut self, port: usize, dx: i8, dy: i8) {
        let port = port & 1;
        self.vertical[port] = self.vertical[port].wrapping_add_signed(dy);
        self.horizontal[port] = self.horizontal[port].wrapping_add_signed(dx);
        let (forward, left) = quadrature_pins(self.vertical[port] & 3);
        let (back, right) = quadrature_pins(self.horizontal[port] & 3);
        self.pins[port] = ControllerPins {
            forward,
            back,
            left,
            right,
        };
    }

    /// JOYxDAT: vertical counter in bits 15-8, horizontal in bits 7-0.
    pub(super) fn read(&self, port: usize) -> u16 {
        let port = port & 1;
        (u16::from(self.vertical[port]) << 8) | u16::from(self.horizontal[port])
    }

    /// JOYTEST: bits 15-10 go to the upper six bits of both vertical
    /// counters, bits 7-2 to those of both horizontal counters (AHRM
    /// appendix A, JOYTEST: the two low bits of each counter are "xx").
    pub(super) fn write_test(&mut self, value: u16) {
        let vertical = (value >> 8) as u8 & 0xFC;
        let horizontal = value as u8 & 0xFC;
        for port in 0..2 {
            self.vertical[port] = vertical | (self.vertical[port] & 3);
            self.horizontal[port] = horizontal | (self.horizontal[port] & 3);
        }
    }
}

impl Counters {
    /// Writes the controller pins and the counters into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            pins,
            vertical,
            horizontal,
        } = self;
        for port in pins {
            let ControllerPins {
                forward,
                back,
                left,
                right,
            } = port;
            w.bools(&[*forward, *back, *left, *right]);
        }
        w.u8s(vertical);
        w.u8s(horizontal);
    }

    /// Reads the controller pins and the counters from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            pins,
            vertical,
            horizontal,
        } = self;
        for port in pins {
            *port = ControllerPins {
                forward: r.bool()?,
                back: r.bool()?,
                left: r.bool()?,
                right: r.bool()?,
            };
        }
        r.u8s(vertical)?;
        r.u8s(horizontal)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadrature_bits_and_pins_are_inverse() {
        for bits in 0..4 {
            let (pulse, quadrature) = quadrature_pins(bits);
            assert_eq!(quadrature_bits(pulse, quadrature), bits);
        }
    }

    #[test]
    fn a_quadrature_cycle_changes_one_pin_per_step() {
        for bits in 0..4u8 {
            let a = quadrature_pins(bits);
            let b = quadrature_pins((bits + 1) & 3);
            let changed = u8::from(a.0 != b.0) + u8::from(a.1 != b.1);
            assert_eq!(changed, 1, "step from {bits}");
        }
    }
}
