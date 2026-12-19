//! The sound: Paula's output turned into samples at the host's rate.
//!
//! Paula's four channels change at the colour clock rate, 3,546,895 times a
//! second on a PAL machine. A host wants samples at 44,100 or 48,000 Hz.
//! One output sample is the mean of Paula's output over the colour clocks
//! that fall into it (a box filter, see [`crate::paula::Audio::take_sum`]).
//!
//! The number of colour clocks per sample is not a whole number (73.89 at
//! 48,000 Hz). A fraction accumulator decides where each sample ends: every
//! colour clock adds the sample rate to it, and when it reaches the colour
//! clock rate, that rate is taken off and a sample is finished. Samples are
//! therefore 73 or 74 colour clocks long in a fixed pattern, and after one
//! emulated second exactly `rate` samples have been made, with no drift
//! however long the machine runs. All of it is integer arithmetic.
//!
//! # Format
//!
//! Signed 16-bit samples, interleaved left, right. Paula's sum of two
//! channels at full volume is -16,384 to 16,256; it is doubled to use the
//! range of a sample. "Channels 1 and 2 are connected to the left-side
//! stereo output jack. Channels 0 and 3 are connected to the right-side
//! output jack" (HRM chapter 5).
//!
//! No filter is applied: neither the fixed low-pass filter of the output
//! stage nor the one that the power light bit switches (see
//! [`Machine::audio_filter`](super::Machine::audio_filter)). That is for the
//! host.

use crate::paula::Paula;

/// The sample buffer and the fraction accumulator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOut {
    /// Samples per second.
    rate: u32,
    /// Colour clocks per second.
    cck_hz: u32,
    /// The fraction accumulator, in units of 1 / `cck_hz` of a sample.
    phase: u32,
    /// Interleaved samples the host has not taken yet.
    buffer: Vec<i16>,
    /// The most values `buffer` holds: one second of sound.
    capacity: usize,
    /// Stereo samples dropped because the buffer was full.
    dropped: u64,
}

impl AudioOut {
    /// An empty buffer for `rate` samples per second on a machine with
    /// `cck_hz` colour clocks per second.
    pub fn new(rate: u32, cck_hz: u32) -> Self {
        let capacity = rate as usize * 2;
        Self {
            rate,
            cck_hz,
            phase: 0,
            buffer: Vec::with_capacity(capacity),
            capacity,
            dropped: 0,
        }
    }

    /// The sample rate.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// One colour clock has passed (after Paula's tick for it).
    #[inline]
    pub fn cck(&mut self, paula: &mut Paula) {
        self.phase += self.rate;
        if self.phase >= self.cck_hz {
            self.phase -= self.cck_hz;
            self.sample(paula);
        }
    }

    /// Finishes a sample.
    fn sample(&mut self, paula: &mut Paula) {
        let sum = paula.take_audio_sum();
        if self.buffer.len() + 2 > self.capacity {
            // The host is not taking the samples. Nothing is allocated here.
            self.dropped += 1;
            return;
        }
        let ticks = (sum.ticks as i64).max(1);
        let scale = |side: i64| (side * 2 / ticks).clamp(-32_768, 32_767) as i16;
        self.buffer.push(scale(sum.left));
        self.buffer.push(scale(sum.right));
    }

    /// The samples made since the host last took them.
    pub fn samples(&self) -> &[i16] {
        &self.buffer
    }

    /// Forgets the samples in the buffer.
    pub fn clear(&mut self) {
        self.buffer.clear();
    }

    /// Stereo samples lost so far because the buffer was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}
