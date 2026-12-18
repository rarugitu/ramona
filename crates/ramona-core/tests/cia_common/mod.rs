//! Helpers shared by the tests of the 8520.

#![allow(dead_code)]

use ramona_core::cia::{Cia, reg};

/// A small deterministic pseudo-random number generator (a 64-bit
/// xorshift), so that the property tests need no dependency and give the
/// same cases on every run.
pub struct Rng(u64);

impl Rng {
    /// A generator for the given seed. Any seed is accepted.
    pub fn new(seed: u64) -> Self {
        // The state must not be 0, and seeds that differ in a few bits
        // should not give similar sequences: mix the seed first.
        let mut rng = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..8 {
            rng.next_u64();
        }
        rng
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `0..bound`. `bound` must not be 0.
    pub fn below(&mut self, bound: u32) -> u32 {
        ((self.next_u64() >> 16) % u64::from(bound)) as u32
    }

    pub fn byte(&mut self) -> u8 {
        (self.next_u64() >> 24) as u8
    }

    pub fn flag(&mut self) -> bool {
        self.next_u64() & (1 << 20) != 0
    }
}

/// Runs `n` single cycles.
pub fn ticks(cia: &mut Cia, n: u32) {
    for _ in 0..n {
        cia.tick();
    }
}

/// Writes the latch of timer A: low byte, then high byte, as the manual's
/// example does.
pub fn set_timer_a(cia: &mut Cia, value: u16) {
    cia.write(reg::TALO, value.to_le_bytes()[0]);
    cia.write(reg::TAHI, value.to_le_bytes()[1]);
}

/// Writes the latch of timer B: low byte, then high byte.
pub fn set_timer_b(cia: &mut Cia, value: u16) {
    cia.write(reg::TBLO, value.to_le_bytes()[0]);
    cia.write(reg::TBHI, value.to_le_bytes()[1]);
}

/// The counter of timer A as the two registers show it.
pub fn timer_a(cia: &Cia) -> u16 {
    u16::from_le_bytes([cia.peek(reg::TALO), cia.peek(reg::TAHI)])
}

/// The counter of timer B as the two registers show it.
pub fn timer_b(cia: &Cia) -> u16 {
    u16::from_le_bytes([cia.peek(reg::TBLO), cia.peek(reg::TBHI)])
}

/// The event counter as the three registers show it, without latching.
pub fn tod(cia: &Cia) -> u32 {
    u32::from_le_bytes([
        cia.peek(reg::TODLO),
        cia.peek(reg::TODMID),
        cia.peek(reg::TODHI),
        0,
    ])
}

/// Writes the three event counter registers in the order the manual
/// requires: high, middle, low. With the ALARM bit of control register B
/// set this writes the alarm.
pub fn write_tod(cia: &mut Cia, value: u32) {
    let bytes = value.to_le_bytes();
    cia.write(reg::TODHI, bytes[2]);
    cia.write(reg::TODMID, bytes[1]);
    cia.write(reg::TODLO, bytes[0]);
}

/// One positive pulse on CNT from outside: low, then high.
pub fn pulse_cnt(cia: &mut Cia) {
    cia.set_cnt(false);
    cia.set_cnt(true);
}

/// Clocks one byte into the serial port from outside, most significant bit
/// first: for each bit, the level on SP, then a low-high pulse on CNT.
pub fn shift_in_byte(cia: &mut Cia, byte: u8) {
    for bit in (0..8).rev() {
        cia.set_sp(byte & (1 << bit) != 0);
        pulse_cnt(cia);
    }
}
