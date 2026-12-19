//! What the keyboard tests share: the manual's times in colour clocks, worked
//! out by hand, and a small model of the computer's end of the two wires.
//!
//! Nothing here uses the keyboard's own constants or conversions, so that a
//! wrong number in the implementation cannot hide behind itself.

#![allow(dead_code)]

use ramona_core::keyboard::{Keyboard, ResetStyle};

/// "About 20 microseconds" in PAL colour clocks: 20 x 3.546895 = 70.94.
pub const T20: u32 = 71;
/// One bit: data set-up, clock low, clock high.
pub const BIT: u32 = 3 * T20;
/// One byte of eight bits.
pub const BYTE: u32 = 8 * BIT;
/// From the start of a byte to the rising edge of its last clock pulse.
pub const LAST_EDGE: u32 = 7 * BIT + 2 * T20;
/// 143 milliseconds: 143,000 x 3.546895 = 507,205.99.
pub const T143MS: u32 = 507_206;
/// 250 milliseconds: 250,000 x 3.546895 = 886,723.75.
pub const T250MS: u32 = 886_724;
/// 500 milliseconds: 500,000 x 3.546895 = 1,773,447.5, halves round up.
pub const T500MS: u32 = 1_773_448;
/// 10 seconds: 10,000,000 x 3.546895 = 35,468,950.
pub const T10S: u32 = 35_468_950;
/// One second, rounded: 3,546,895 colour clocks.
pub const T1S: u32 = 3_546_895;
/// A little more than the 85 microseconds the manual demands of the
/// computer's handshake: 85 x 3.546895 = 301.49.
pub const T85: u32 = 302;

/// The computer's end of KCLK and KDAT, as the manual describes it.
///
/// HRM 8, "How the keyboard data is received": "The clock is an active low
/// pulse. The rising edge of this pulse clocks in the data. After a data byte
/// has been received from the keyboard, an interrupt from the 8520 is issued
/// to the processor. [...] This handshake is issued by the processor pulsing
/// the SP line low then high."
///
/// The model shifts in the level of the KDAT wire on every rising edge of
/// KCLK. After every eighth bit it has a byte: it undoes what the keyboard
/// did to it (HRM G: the line is active low and the byte is rotated by one
/// bit) and, a while later, pulls KDAT low for a while.
pub struct Computer {
    /// The bytes received so far, decoded.
    pub received: Vec<u8>,
    /// The time of every rising edge of KCLK seen, in colour clocks since
    /// the model was created.
    pub rising_edges: Vec<u64>,
    /// Whether a received byte is answered with a handshake.
    pub handshakes: bool,
    /// Colour clocks from the rising edge of the eighth bit to the start of
    /// the handshake.
    pub handshake_delay: u32,
    /// Colour clocks for which the handshake holds KDAT low.
    pub handshake_length: u32,
    /// Colour clocks since the model was created.
    pub now: u64,
    /// The number of coming clock pulses that the computer will miss, as if
    /// a glitch had swallowed them.
    pub misses: u8,
    shift: u8,
    count: u8,
    clock_was_high: bool,
    pulls_low: bool,
    until_low: Option<u32>,
    until_high: Option<u32>,
}

impl Computer {
    /// A computer that is in step with a keyboard that has sent nothing yet.
    pub fn new() -> Computer {
        Computer::out_of_step_by(0)
    }

    /// A computer that believes it has already received `bits` bits of a
    /// byte, as after noise on KCLK or when a keyboard is plugged into a
    /// running machine.
    pub fn out_of_step_by(bits: u8) -> Computer {
        Computer {
            received: Vec::new(),
            rising_edges: Vec::new(),
            handshakes: true,
            handshake_delay: 100,
            handshake_length: T85,
            now: 0,
            misses: 0,
            shift: 0,
            count: bits,
            clock_was_high: true,
            pulls_low: false,
            until_low: None,
            until_high: None,
        }
    }

    /// Whether the computer is in the middle of a handshake or about to
    /// start one.
    pub fn busy(&self) -> bool {
        self.until_low.is_some() || self.until_high.is_some()
    }

    /// The level on the KDAT wire: low if either side pulls it low.
    pub fn kdat_wire(&self, keyboard: &Keyboard) -> bool {
        keyboard.kdat() && !self.pulls_low
    }

    /// Pulls KDAT low, outside of the automatic handshake.
    pub fn pull_low(&mut self, keyboard: &mut Keyboard) {
        self.pulls_low = true;
        keyboard.set_kdat_from_computer(false);
    }

    /// Lets go of KDAT, outside of the automatic handshake.
    pub fn release(&mut self, keyboard: &mut Keyboard) {
        self.pulls_low = false;
        keyboard.set_kdat_from_computer(true);
    }

    /// Lets `ticks` colour clocks pass, one at a time, looking at the wires
    /// after each.
    pub fn run(&mut self, keyboard: &mut Keyboard, ticks: u32) {
        for _ in 0..ticks {
            self.pass(keyboard, 1);
        }
    }

    /// Lets `ticks` colour clocks pass, skipping from event to event with
    /// the help of `cycles_until_event`. `keyboard_events.rs` checks that
    /// skipping this way misses nothing.
    pub fn run_fast(&mut self, keyboard: &mut Keyboard, ticks: u32) {
        let mut left = ticks;
        while left > 0 {
            let step = self.next_step(keyboard, left);
            self.pass(keyboard, step);
            left -= step;
        }
    }

    /// Runs until `count` bytes have been received in total, the last
    /// handshake is over and the keyboard is at rest or `limit` colour
    /// clocks have passed. Returns whether the bytes arrived.
    pub fn run_until_received(
        &mut self,
        keyboard: &mut Keyboard,
        count: usize,
        limit: u64,
    ) -> bool {
        let end = self.now + limit;
        while self.now < end {
            if self.received.len() >= count && !self.busy() {
                return true;
            }
            let left = (end - self.now).min(u64::from(u32::MAX)) as u32;
            let step = self.next_step(keyboard, left);
            self.pass(keyboard, step);
        }
        self.received.len() >= count
    }

    fn next_step(&self, keyboard: &Keyboard, limit: u32) -> u32 {
        let mut step = limit;
        let events = [
            keyboard.cycles_until_event(),
            self.until_low,
            self.until_high,
        ];
        for ticks in events.into_iter().flatten() {
            step = step.min(ticks);
        }
        step.max(1)
    }

    /// Lets `step` colour clocks pass in one go and then looks at the wires.
    /// `step` must not reach past the next event of either side.
    fn pass(&mut self, keyboard: &mut Keyboard, step: u32) {
        keyboard.advance(step);
        self.now += u64::from(step);

        // The rising edge of KCLK clocks in the level of the KDAT wire.
        let clock = keyboard.kclk();
        let mut byte_complete = false;
        if clock && !self.clock_was_high {
            self.rising_edges.push(self.now);
        }
        if clock && !self.clock_was_high && self.misses > 0 {
            self.misses -= 1;
        } else if clock && !self.clock_was_high {
            // Active low: a low level is a 1.
            let bit = u8::from(!self.kdat_wire(keyboard));
            self.shift = self.shift << 1 | bit;
            self.count += 1;
            if self.count == 8 {
                self.count = 0;
                // The first bit received is bit 6, the last is bit 7.
                self.received.push(self.shift.rotate_right(1));
                byte_complete = true;
            }
        }
        self.clock_was_high = clock;

        // The handshake that is already under way.
        if let Some(ticks) = self.until_low {
            if ticks <= step {
                self.until_low = None;
                self.until_high = Some(self.handshake_length);
                self.pull_low(keyboard);
            } else {
                self.until_low = Some(ticks - step);
            }
        } else if let Some(ticks) = self.until_high {
            if ticks <= step {
                self.until_high = None;
                self.release(keyboard);
            } else {
                self.until_high = Some(ticks - step);
            }
        }

        if byte_complete && self.handshakes {
            self.until_low = Some(self.handshake_delay);
        }
    }
}

/// A keyboard that has finished its power-up sequence with a computer that
/// is in step with it, and the computer, with its list of received bytes
/// emptied.
pub fn synced(reset_style: ResetStyle) -> (Keyboard, Computer) {
    let mut keyboard = Keyboard::with_config(3_546_895, reset_style);
    let mut computer = Computer::new();
    assert!(computer.run_until_received(&mut keyboard, 3, 20 * u64::from(T1S)));
    assert_eq!(computer.received, [0xFF, 0xFD, 0xFE]);
    assert_eq!(keyboard.cycles_until_event(), None);
    computer.received.clear();
    computer.rising_edges.clear();
    (keyboard, computer)
}

/// A keyboard of an Amiga 500 after its power-up sequence, without a
/// computer model: for tests that drive KDAT by hand.
pub fn synced_keyboard() -> Keyboard {
    synced(ResetStyle::A500).0
}

/// A handshake by hand: the computer pulls KDAT low for 85 microseconds.
pub fn handshake(keyboard: &mut Keyboard) {
    keyboard.set_kdat_from_computer(false);
    keyboard.advance(T85);
    keyboard.set_kdat_from_computer(true);
}

/// The levels (KDAT, KCLK) that the manual prescribes for the byte `code`,
/// one entry per colour clock, from the moment the first bit is put on KDAT.
///
/// HRM G, "Keyboard Communications": the bits go out in the order
/// 6-5-4-3-2-1-0-7; a 1 is a low level; each bit is on KDAT for about 20
/// microseconds before KCLK goes low, KCLK is low for about 20 microseconds,
/// and the bit stays for about 20 microseconds after KCLK has gone high.
pub fn expected_levels(code: u8) -> Vec<(bool, bool)> {
    let mut levels = Vec::new();
    for bit in [6, 5, 4, 3, 2, 1, 0, 7] {
        let kdat = code >> bit & 1 == 0;
        levels.extend(std::iter::repeat_n((kdat, true), T20 as usize));
        levels.extend(std::iter::repeat_n((kdat, false), T20 as usize));
        levels.extend(std::iter::repeat_n((kdat, true), T20 as usize));
    }
    levels
}

/// The levels (KDAT, KCLK) the keyboard drives now and after each of the
/// next `ticks - 1` colour clocks.
pub fn record(keyboard: &mut Keyboard, ticks: u32) -> Vec<(bool, bool)> {
    let mut levels = Vec::new();
    for tick in 0..ticks {
        if tick > 0 {
            keyboard.advance(1);
        }
        levels.push((keyboard.kdat(), keyboard.kclk()));
    }
    levels
}

/// A small deterministic random number generator (xorshift), so that the
/// randomised tests are the same on every run.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A second generator that will produce the same numbers as this one.
    pub fn clone_state(&self) -> Random {
        Random(self.0)
    }

    /// A number below `bound`.
    pub fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}
