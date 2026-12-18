//! Audio tests, derived from the Amiga Hardware Reference Manual, 3rd
//! edition, chapter 5 "Audio Hardware".
//!
//! The expectations are computed here from the manual's rules and the
//! timing of the test scheduler below, not from the implementation. The
//! last group of tests goes through Figure 5-8, the state diagram of the
//! audio channel, transition by transition; the labels quoted there are
//! those printed in the figure, with `/NAME` for a name under a bar.
//!
//! # The test scheduler
//!
//! [`Rig`] stands in for Agnus. Time is counted in colour clocks (CCK) from
//! 0. At each CCK `c` the rig first does what is due at `c`: it serves DMA
//! slots, delivers DMA words and lets the test act (write registers, look at
//! outputs). Then it clocks Paula once, which leads to CCK `c + 1`. "The
//! output during CCK c" is what the test sees at `c`.
//!
//! "DMA requests and restart requests are transferred to Agnus once each
//! horizontal line, and the data comes back about 14 clock cycles later."
//! The rig uses a line of [`LINE`] CCKs, samples the request of channel x at
//! position [`SLOT`]`[x]` of every line and delivers the word [`DELAY`] CCKs
//! later. The slot positions are arbitrary: the model must not depend on
//! them.
//!
//! # The start of DMA playback in this rig
//!
//! With DMA turned on at CCK 0 for channel 0 (slot position 20):
//!
//! * CCK 20: the first slot. The request carries the restart request. The
//!   word read is the one the manual says "must be thrown away".
//! * CCK 34: that word arrives. The channel requests its interrupt (the
//!   location and length registers have been read) and the next word.
//! * CCK 247: the second slot reads the first word of the waveform.
//! * CCK 261: it arrives and its upper byte is output.
//!
//! From then on, with period P, byte number i of the stream is output during
//! CCKs `261 + i * P` to `261 + (i + 1) * P - 1`.
//!
//! A word is requested when the word before it starts its output and is
//! needed 2 * P CCKs later. The rig needs at most 226 CCKs until the slot
//! and 14 for the delivery, so no word is ever late if 2 * P > 240.

use ramona_core::paula::{
    Audio, AudioDmaRequest, AudioPointers, AudioState, Interrupts, IrqSource, Paula, reg,
};

/// CCKs per raster line in the rig. (A real line has 227.5.)
const LINE: u64 = 227;
/// Position in the line at which the rig samples each channel's request.
const SLOT: [u64; 4] = [20, 22, 24, 26];
/// CCKs from the slot to the arrival of the data at Paula.
const DELAY: u64 = 14;
/// CCK at which the discarded first word arrives when DMA is turned on at a
/// CCK that is a multiple of [`LINE`], relative to that CCK, for channel 0.
const DISCARD: u64 = SLOT[0] + DELAY;
/// CCK at which the first word of the waveform arrives and its output
/// starts, relative in the same way.
const START: u64 = LINE + SLOT[0] + DELAY;

const ADKCON_SET: u16 = 0x8000;

struct Rig {
    paula: Paula,
    pointers: AudioPointers,
    /// Chip memory, as words. Address `a` is `memory[a / 2]`.
    memory: Vec<u16>,
    /// The current CCK.
    cck: u64,
    /// For each channel: a word read from memory and on its way to Paula,
    /// with the CCK at which it arrives.
    in_flight: [Option<(u64, u16)>; 4],
}

impl Rig {
    fn new() -> Self {
        Self {
            paula: Paula::new(),
            pointers: AudioPointers::new(),
            // Recognisable rubbish where no waveform is.
            memory: vec![0x7E7E; 0x2_0000],
            cck: 0,
            in_flight: [None; 4],
        }
    }

    /// Writes a custom register, to whichever chip has it.
    fn write(&mut self, offset: u16, value: u16) {
        let agnus = self.pointers.write_register(offset, value);
        let paula = self.paula.write_register(offset, value);
        assert!(
            agnus ^ paula,
            "register {offset:#05X} has exactly one owner"
        );
    }

    fn poke(&mut self, address: u32, words: &[u16]) {
        let start = (address / 2) as usize;
        self.memory[start..start + words.len()].copy_from_slice(words);
    }

    /// Sets up a channel's location, length, period and volume.
    fn program(&mut self, channel: u16, address: u32, length: u16, period: u16, volume: u16) {
        let base = channel * reg::AUD_STRIDE;
        self.write(reg::AUD0LCH + base, (address >> 16) as u16);
        self.write(reg::AUD0LCL + base, address as u16);
        self.write(reg::AUD0LEN + base, length);
        self.write(reg::AUD0PER + base, period);
        self.write(reg::AUD0VOL + base, volume);
    }

    /// Does the DMA work that is due at the current CCK.
    fn dma(&mut self) {
        for (channel, slot) in SLOT.iter().enumerate() {
            if self.cck % LINE == *slot
                && let Some(request) = self.paula.audio_dma_request(channel)
            {
                assert!(self.in_flight[channel].is_none());
                let address = self.pointers.serve(channel, request);
                let word = self.memory[(address / 2) as usize];
                self.in_flight[channel] = Some((self.cck + DELAY, word));
            }
            if let Some((due, word)) = self.in_flight[channel]
                && due == self.cck
            {
                self.in_flight[channel] = None;
                self.paula.audio_dma_data(channel, word);
            }
        }
    }

    /// Runs for `ccks` CCKs. At each CCK, after the DMA work and before
    /// Paula is clocked, calls `at` so that the test can observe and act.
    fn run(&mut self, ccks: u64, mut at: impl FnMut(&mut Rig)) {
        for _ in 0..ccks {
            self.dma();
            at(self);
            self.paula.tick();
            self.cck += 1;
        }
    }

    fn pending(&self, source: IrqSource) -> bool {
        self.paula.read_register(reg::INTREQR).unwrap() & source.mask() != 0
    }

    fn acknowledge(&mut self, source: IrqSource) {
        self.write(reg::INTREQ, source.mask());
    }
}

/// The two sample bytes of each word, upper byte first.
fn bytes_of(words: &[u16]) -> Vec<i8> {
    words
        .iter()
        .flat_map(|word| [(word >> 8) as u8 as i8, *word as u8 as i8])
        .collect()
}

/// What channel 0 outputs at CCK `cck` when it plays `stream` (bytes, in
/// order, once) with period `period` from [`START`] on, and 0 before.
fn expected_sample(stream: &[i8], period: u64, cck: u64) -> i8 {
    if cck < START {
        0
    } else {
        stream[((cck - START) / period) as usize]
    }
}

#[test]
fn register_offsets_match_appendix_b() {
    assert_eq!(reg::AUD0LCH, 0x0A0);
    assert_eq!(reg::AUD0LCL, 0x0A2);
    assert_eq!(reg::AUD0LEN, 0x0A4);
    assert_eq!(reg::AUD0PER, 0x0A6);
    assert_eq!(reg::AUD0VOL, 0x0A8);
    assert_eq!(reg::AUD0DAT, 0x0AA);
    assert_eq!(reg::AUD0LCH + 3 * reg::AUD_STRIDE, 0x0D0);
    assert_eq!(reg::ADKCON, 0x09E);
    assert_eq!(reg::ADKCONR, 0x010);
}

/// A three-word waveform at the PAL minimum period: every byte lasts
/// exactly P CCKs, upper byte of each word first, and the waveform repeats
/// without a gap. The interrupt comes when the registers have been read at
/// the start, and then "just as the last word of the waveform starts its
/// output".
#[test]
fn dma_waveform_bytes_and_interrupts_tick_by_tick() {
    const P: u64 = 123;
    let words = [0x0102, 0x0304, 0x05FA];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 3, P as u16, 64);

    let one_pass = bytes_of(&words);
    assert_eq!(one_pass, [1, 2, 3, 4, 5, -6]);
    let stream: Vec<i8> = one_pass.iter().copied().cycle().take(6 * 5).collect();

    let mut interrupts = Vec::new();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 6 * 4 * P + 50, |rig| {
        let expected = expected_sample(&stream, P, rig.cck);
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK {}", rig.cck);
        assert_eq!(rig.paula.audio_volume(0), 64);
        // Channel 0 is on the right side.
        assert_eq!(rig.paula.audio_output(), (0, i16::from(expected) * 64));
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });

    // The last word of each pass is word 2, bytes 4 and 5 of the pass.
    assert_eq!(
        interrupts,
        [
            DISCARD,
            START + 4 * P,
            START + 10 * P,
            START + 16 * P,
            START + 22 * P,
        ]
    );
    assert_eq!(rig.paula.audio_state(1), AudioState::Idle);
}

/// The states the manual names, in the order it gives for DMA-driven
/// operation: 000, 001, 101, then the main loop 010 and 011.
#[test]
fn dma_start_goes_through_the_documented_states() {
    const P: u64 = 200;
    let mut rig = Rig::new();
    rig.poke(0x100, &[0x1122, 0x3344]);
    rig.program(0, 0x100, 2, P as u16, 64);
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 3 * P, |rig| {
        let expected = match rig.cck {
            0 => AudioState::Idle,
            c if c < DISCARD => AudioState::DmaStart,
            c if c < START => AudioState::DmaWait,
            c if ((c - START) / P).is_multiple_of(2) => AudioState::High,
            _ => AudioState::Low,
        };
        assert_eq!(rig.paula.audio_state(0), expected, "CCK {}", rig.cck);
    });
}

/// The pointer side: the location register is copied to the pointer in the
/// first slot, the pointer then advances one word per slot, and it is back
/// at the location for the word after the last one.
#[test]
fn pointer_reloads_from_the_location_register() {
    const P: u64 = 150;
    let mut rig = Rig::new();
    rig.poke(0x2_0100, &[0x0102, 0x0304, 0x0506]);
    rig.program(0, 0x2_0100, 3, P as u16, 64);
    assert_eq!(rig.pointers.location(0), 0x2_0100);
    assert_eq!(rig.pointers.pointer(0), 0);

    rig.paula.set_audio_dma(0b0001);
    let mut fetched = Vec::new();
    let mut last = rig.pointers.pointer(0);
    rig.run(START + 12 * P, |rig| {
        let pointer = rig.pointers.pointer(0);
        if pointer != last {
            fetched.push(pointer);
            last = pointer;
        }
    });
    // After each slot: the address of the next word to fetch.
    assert_eq!(
        &fetched[..8],
        [
            0x2_0100, 0x2_0102, 0x2_0104, 0x2_0100, 0x2_0102, 0x2_0104, 0x2_0100, 0x2_0102
        ]
    );
    // The location register itself never moves: it is "not a pointer
    // register".
    assert_eq!(rig.pointers.location(0), 0x2_0100);
}

/// "Once the interrupt has occurred, you can rewrite the registers with the
/// location and length for the next waveform segment. This combination of
/// back-up registers and interrupt timing lets you keep one step ahead of
/// the audio DMA channel."
///
/// The handler rewrites AUDxLC and AUDxLEN in the interrupt. The waveform
/// that is playing, or about to play, is not disturbed; the new values are
/// used at the next restart.
#[test]
fn location_and_length_written_in_the_interrupt_apply_at_the_next_restart() {
    const P: u64 = 123;
    let a = [0x1011, 0x1213, 0x1415];
    let b = [0x2021, 0x2223];
    let c = [0x3031, 0x3233];
    let mut rig = Rig::new();
    rig.poke(0x100, &a);
    rig.poke(0x200, &b);
    rig.poke(0x300, &c);
    rig.program(0, 0x100, 3, P as u16, 64);

    // A, then B, then C, then A for good.
    let mut stream = Vec::new();
    for words in [&a[..], &b, &c, &a, &a, &a] {
        stream.extend(bytes_of(words));
    }

    let mut interrupts = Vec::new();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 26 * P, |rig| {
        assert_eq!(
            rig.paula.audio_sample(0),
            expected_sample(&stream, P, rig.cck),
            "CCK {}",
            rig.cck
        );
        if rig.pending(IrqSource::Aud0) {
            // The handler must not race with a DMA slot in this test.
            assert_ne!(rig.cck % LINE, SLOT[0]);
            rig.acknowledge(IrqSource::Aud0);
            match interrupts.len() {
                // A has been set up; prepare B.
                0 => {
                    rig.write(reg::AUD0LCL, 0x200);
                    rig.write(reg::AUD0LEN, 2);
                }
                // The last word of A is starting; B is set up; prepare C.
                1 => {
                    rig.write(reg::AUD0LCL, 0x300);
                    rig.write(reg::AUD0LEN, 2);
                }
                // The last word of B is starting; prepare A again.
                2 => {
                    rig.write(reg::AUD0LCL, 0x100);
                    rig.write(reg::AUD0LEN, 3);
                }
                _ => {}
            }
            interrupts.push(rig.cck);
        }
    });

    // Byte numbers at which the last word of each segment starts:
    // A 0-5 (last word at 4), B 6-9 (8), C 10-13 (12), A 14-19 (18),
    // A 20-25 (24).
    assert_eq!(
        interrupts,
        [
            DISCARD,
            START + 4 * P,
            START + 8 * P,
            START + 12 * P,
            START + 18 * P,
            START + 24 * P,
        ]
    );
}

/// "If you do not rewrite the registers, the current waveform will be
/// repeated." A one-word waveform repeats its two bytes, and the interrupt
/// comes with every word, since every word is the last.
#[test]
fn one_word_waveform_repeats() {
    const P: u64 = 130;
    let mut rig = Rig::new();
    rig.poke(0x100, &[0x40C0, 0x7F7F]);
    rig.program(0, 0x100, 1, P as u16, 64);
    let stream: Vec<i8> = [64i8, -64].iter().copied().cycle().take(40).collect();

    let mut interrupts = Vec::new();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 16 * P, |rig| {
        assert_eq!(
            rig.paula.audio_sample(0),
            expected_sample(&stream, P, rig.cck),
            "CCK {}",
            rig.cck
        );
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    // The start, then every word boundary. (The first word's own interrupt
    // is the one of the start.)
    let mut expected = vec![DISCARD];
    expected.extend((1..8).map(|word| START + 2 * P * word));
    assert_eq!(interrupts, expected);
}

/// One-shot play as a program does it with the hardware: when the interrupt
/// says the last word is starting, turn the channel's DMA off. The waveform
/// is played once and the channel ends up idle, holding its last value.
///
/// What happens between the DMA being turned off and the channel going idle
/// follows the state machine prose: the channel stays in the main loop "as
/// long as the interrupt is cleared by the processor in time" and otherwise
/// "enters the idle state"; interrupts come "on every word transition".
#[test]
fn one_shot_by_turning_dma_off_in_the_interrupt() {
    const P: u64 = 150;
    let words = [0x0102, 0x0304, 0x0506];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 3, P as u16, 64);

    let mut interrupts = Vec::new();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 20 * P, |rig| {
        // Bytes 0-5 once; then the channel is idle and holds the last byte.
        let expected = match rig.cck {
            c if c < START => 0,
            c if c < START + 6 * P => bytes_of(&words)[((c - START) / P) as usize],
            _ => 6,
        };
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK {}", rig.cck);
        if rig.cck >= START + 6 * P {
            assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        }
        if rig.pending(IrqSource::Aud0) && interrupts.len() < 2 {
            interrupts.push(rig.cck);
            if interrupts.len() == 1 {
                // The interrupt of the start.
                rig.acknowledge(IrqSource::Aud0);
            } else {
                // The last word is starting: stop the DMA. The request is
                // left pending, so the channel goes idle at the end of this
                // word.
                rig.paula.set_audio_dma(0);
            }
        }
    });
    assert_eq!(interrupts, [DISCARD, START + 4 * P]);
}

/// "You can stop the channel by writing a 0 into the AUDxEN bit at any
/// time. However, you cannot resume the output at the same point in the
/// waveform by just writing a 1 in the bit again. Enabling an audio channel
/// almost always starts the data output again from the top of the list".
#[test]
fn enabling_again_after_a_stop_starts_from_the_top() {
    const P: u64 = 150;
    let words = [0x0102, 0x0304, 0x0506, 0x0708];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 4, P as u16, 64);
    rig.paula.set_audio_dma(0b0001);

    // Play into the second word, then stop.
    rig.run(START + 2 * P + 10, |rig| {
        if rig.pending(IrqSource::Aud0) {
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(rig.paula.audio_sample(0), 3);
    rig.paula.set_audio_dma(0);
    // Leave it alone, interrupts unacknowledged, until it has gone idle.
    let rest_of_line = LINE - rig.cck % LINE;
    rig.run(rest_of_line + 20 * LINE, |_| {});
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    assert_eq!(rig.cck % LINE, 0);
    rig.acknowledge(IrqSource::Aud0);

    // Start again: the same start sequence, from the first word.
    let origin = rig.cck;
    let held = rig.paula.audio_sample(0);
    let stream = bytes_of(&words);
    rig.paula.set_audio_dma(0b0001);
    let mut first_interrupt = None;
    rig.run(START + 8 * P, |rig| {
        let since = rig.cck - origin;
        let expected = if since < START {
            held
        } else {
            stream[((since - START) / P) as usize]
        };
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK +{since}");
        if rig.pending(IrqSource::Aud0) && first_interrupt.is_none() {
            first_interrupt = Some(since);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(first_interrupt, Some(DISCARD));
}

/// "If the channel is disabled for a very short time (less than two
/// sampling periods) it may stay on and thus continue from where it left
/// off."
#[test]
fn a_very_short_disable_continues_where_it_left_off() {
    const P: u64 = 150;
    let words = [0x0102, 0x0304, 0x0506, 0x0708];
    let stream: Vec<i8> = bytes_of(&words).into_iter().cycle().take(64).collect();
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 4, P as u16, 64);
    rig.paula.set_audio_dma(0b0001);

    // Off for 60 CCKs in the middle of the third word. Nothing of the DMA
    // traffic falls into the gap: the word requested at START + 4 * P = 861
    // was fetched at 928 and arrived at 942, and the next request comes at
    // START + 6 * P = 1161.
    let off = START + 4 * P + 100;
    let on = off + 60;
    assert!(off > 942 && on < START + 6 * P);
    rig.run(START + 20 * P, |rig| {
        if rig.cck == off {
            rig.paula.set_audio_dma(0);
        }
        if rig.cck == on {
            rig.paula.set_audio_dma(0b0001);
        }
        assert_eq!(
            rig.paula.audio_sample(0),
            expected_sample(&stream, P, rig.cck),
            "CCK {}",
            rig.cck
        );
        if rig.pending(IrqSource::Aud0) {
            rig.acknowledge(IrqSource::Aud0);
        }
    });
}

/// "If the period value is below 124, by the time the cycle count has
/// reached 0, the audio DMA will not have had enough time to retrieve the
/// next data sample and the previous sample will be reused." And: "the two
/// samples in the buffer register will be repeated."
///
/// With period 40 a word lasts 80 CCKs, but the rig delivers one word per
/// line of 227 CCKs: word m arrives at START + 227 * m. The word that plays
/// from a word boundary on is the newest one that had arrived before it.
#[test]
fn period_below_the_minimum_repeats_words() {
    const P: u64 = 40;
    // Long enough that the waveform does not restart during the test.
    let words: Vec<u16> = (0..64u16).map(|m| (2 * m) << 8 | (2 * m + 1)).collect();
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 64, P as u16, 64);
    rig.paula.set_audio_dma(0b0001);

    let mut played = Vec::new();
    rig.run(START + 20 * LINE, |rig| {
        if rig.cck < START {
            assert_eq!(rig.paula.audio_sample(0), 0);
            return;
        }
        let since = rig.cck - START;
        let boundary = since / (2 * P);
        // Words that arrived strictly before this boundary's CCK, the first
        // one excepted: its arrival is what starts the output.
        let word = if boundary == 0 {
            0
        } else {
            (boundary * 2 * P - 1) / LINE
        };
        let lower = since / P % 2;
        assert_eq!(
            i64::from(rig.paula.audio_sample(0)),
            (2 * word + lower) as i64,
            "CCK {}",
            rig.cck
        );
        if since.is_multiple_of(2 * P) {
            played.push(word);
        }
    });
    // Every word is used, none is skipped, and words are repeated: 80 CCKs
    // per play against 227 per word makes two or three plays of each.
    assert_eq!(&played[..7], [0, 0, 0, 1, 1, 1, 2]);
    for pair in played.windows(2) {
        assert!(pair[1] == pair[0] || pair[1] == pair[0] + 1);
    }
}

/// At the documented minimum (123 on PAL, 124 on NTSC) nothing is repeated;
/// this is the rig's own bound worked out in the file comment, 2 * P > 240.
#[test]
fn period_at_the_documented_minimum_never_repeats_a_word() {
    for period in [123u64, 124] {
        let words: Vec<u16> = (0..40u16).map(|m| (2 * m) << 8 | (2 * m + 1)).collect();
        let stream = bytes_of(&words);
        let mut rig = Rig::new();
        rig.poke(0x100, &words);
        rig.program(0, 0x100, 40, period as u16, 64);
        rig.paula.set_audio_dma(0b0001);
        rig.run(START + 80 * period, |rig| {
            assert_eq!(
                rig.paula.audio_sample(0),
                expected_sample(&stream, period, rig.cck),
                "period {period}, CCK {}",
                rig.cck
            );
        });
    }
}

/// The period latch is read when a byte starts: "The period counter is
/// reloaded at these transitions." A new AUDxPER therefore applies from the
/// next byte on, and the byte in progress keeps its length.
#[test]
fn period_written_during_play_applies_from_the_next_byte() {
    let words = [0x0102, 0x0304, 0x0506, 0x0708];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 4, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    // Byte 0: START..START+200 at period 200. During byte 1 the period is
    // changed to 300: byte 1 still lasts 200, bytes 2 and 3 last 300.
    let change = START + 250;
    let starts = [START, START + 200, START + 400, START + 700, START + 1000];
    rig.run(START + 1000, |rig| {
        if rig.cck == change {
            rig.write(reg::AUD0PER, 300);
        }
        let expected = match rig.cck {
            c if c < starts[0] => 0,
            c if c < starts[1] => 1,
            c if c < starts[2] => 2,
            c if c < starts[3] => 3,
            _ => 4,
        };
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK {}", rig.cck);
    });
}

/// "Using Direct (Non-DMA) Audio Output": the processor writes AUDxDAT
/// itself. "Transfer to the main loop ... occurs immediately after data is
/// written by the processor." The interrupt says "the audio data register is
/// ready to accept another word of data" (chapter 7). "If you do not write a
/// new set of data to the output addresses before two sampling intervals
/// have elapsed, the audio output will cease changing. The last value
/// remains as an output of the digital-to-analog converter."
#[test]
fn interrupt_driven_output_with_a_handler_writing_audxdat() {
    const P: u64 = 100;
    const FIRST: u64 = 5;
    let words = [0x7F80u16, 0x0102, 0x0304];
    let stream = bytes_of(&words);
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, P as u16);
    rig.write(reg::AUD0VOL, 64);

    let mut next = 0;
    let mut gave_up = false;
    let mut interrupts = Vec::new();
    rig.run(FIRST + 10 * P, |rig| {
        if rig.cck == FIRST {
            // The main program writes the first word.
            rig.write(reg::AUD0DAT, words[0]);
            next = 1;
        }
        if rig.pending(IrqSource::Aud0) && !gave_up {
            interrupts.push(rig.cck);
            if next < words.len() {
                // The handler supplies the next word and acknowledges.
                rig.write(reg::AUD0DAT, words[next]);
                next += 1;
                rig.acknowledge(IrqSource::Aud0);
            } else {
                // The data has run out: the handler does nothing any more.
                gave_up = true;
            }
        }
        let expected = match rig.cck {
            c if c < FIRST => 0,
            c if c < FIRST + 6 * P => stream[((c - FIRST) / P) as usize],
            // The output has ceased changing.
            _ => 4,
        };
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK {}", rig.cck);
        let state = match rig.cck {
            c if c < FIRST => AudioState::Idle,
            c if c < FIRST + 6 * P => {
                if ((c - FIRST) / P).is_multiple_of(2) {
                    AudioState::High
                } else {
                    AudioState::Low
                }
            }
            _ => AudioState::Idle,
        };
        assert_eq!(rig.paula.audio_state(0), state, "CCK {}", rig.cck);
    });
    // One interrupt per word, each when the word has been taken from the
    // data register: at the write of the first word and at every word
    // boundary after it.
    assert_eq!(interrupts, [FIRST, FIRST + 2 * P, FIRST + 4 * P]);
    // No DMA request was ever raised.
    rig.paula.set_audio_dma(0b1111);
    assert_eq!(rig.paula.audio_dma_request(0), None);
}

/// A handler that acknowledges the interrupt but writes no new data keeps
/// the channel in the main loop: the word in the data register is output
/// again.
#[test]
fn interrupt_driven_output_repeats_the_word_if_only_acknowledged() {
    const P: u64 = 64;
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER + 2 * reg::AUD_STRIDE, P as u16);
    rig.write(reg::AUD0VOL + 2 * reg::AUD_STRIDE, 1);
    rig.write(reg::AUD0DAT + 2 * reg::AUD_STRIDE, 0x2BD5);
    rig.run(20 * P, |rig| {
        let expected = if (rig.cck / P).is_multiple_of(2) {
            0x2B
        } else {
            -0x2B
        };
        assert_eq!(rig.paula.audio_sample(2), expected, "CCK {}", rig.cck);
        if rig.pending(IrqSource::Aud2) {
            rig.acknowledge(IrqSource::Aud2);
        }
    });
}

/// AUDxVOL: "Bits 6,5,4,3,2,1,0 specify 65 linear volume levels": bit 6
/// "forces volume to max", bits 5-0 set "one of 64 levels", bits 15-7 are
/// not used.
#[test]
fn volume_register_decoding() {
    let mut rig = Rig::new();
    for (written, volume) in [
        (0u16, 0u8),
        (1, 1),
        (32, 32),
        (63, 63),
        (64, 64),
        (65, 64),
        (0x7F, 64),
        (0x80, 0),
        (0xFFBF, 63),
        (0xFFFF, 64),
    ] {
        rig.write(reg::AUD0VOL + reg::AUD_STRIDE, written);
        assert_eq!(
            rig.paula.audio_volume(1),
            volume,
            "AUD1VOL = {written:#06X}"
        );
    }
}

/// "Channels 1 and 2 are connected to the left-side stereo output jack.
/// Channels 0 and 3 are connected to the right-side output jack." Each
/// channel contributes its sample times its volume.
#[test]
fn volume_scaling_and_stereo_sides() {
    let mut rig = Rig::new();
    // Upper bytes: 100, -50, 127, -128. Long periods, so they stay.
    let data = [0x6400u16, 0xCE00, 0x7F00, 0x8000];
    let volumes = [64u16, 10, 33, 64];
    for channel in 0..4u16 {
        let base = channel * reg::AUD_STRIDE;
        rig.write(reg::AUD0PER + base, 60000);
        rig.write(reg::AUD0VOL + base, volumes[channel as usize]);
        rig.write(reg::AUD0DAT + base, data[channel as usize]);
    }
    assert_eq!(rig.paula.audio_sample(0), 100);
    assert_eq!(rig.paula.audio_sample(1), -50);
    assert_eq!(rig.paula.audio_sample(2), 127);
    assert_eq!(rig.paula.audio_sample(3), -128);
    let left = -50 * 10 + 127 * 33;
    let right = 100 * 64 - 128 * 64;
    assert_eq!(rig.paula.audio_output(), (left, right));

    // Each channel alone.
    for channel in 0..4u16 {
        let mut rig = Rig::new();
        let base = channel * reg::AUD_STRIDE;
        rig.write(reg::AUD0PER + base, 60000);
        rig.write(reg::AUD0VOL + base, 48);
        rig.write(reg::AUD0DAT + base, 0x9C00); // -100
        let expected = match channel {
            1 | 2 => (-4800, 0),
            _ => (0, -4800),
        };
        assert_eq!(rig.paula.audio_output(), expected, "channel {channel}");
    }

    // The extremes fit: both channels of a side at -128 and volume 64.
    let mut rig = Rig::new();
    for channel in 0..4u16 {
        let base = channel * reg::AUD_STRIDE;
        rig.write(reg::AUD0PER + base, 60000);
        rig.write(reg::AUD0VOL + base, 64);
        rig.write(reg::AUD0DAT + base, 0x807F);
    }
    assert_eq!(rig.paula.audio_output(), (-16384, -16384));
    rig.run(60000, |_| {});
    assert_eq!(rig.paula.audio_output(), (16256, 16256));
}

/// Volume 0 silences a channel; a volume written during play applies to the
/// sample that is being output.
#[test]
fn volume_change_scales_the_current_sample() {
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, 1000);
    rig.write(reg::AUD0VOL, 64);
    rig.write(reg::AUD0DAT, 0x5000); // 80
    assert_eq!(rig.paula.audio_output(), (0, 80 * 64));
    rig.run(10, |_| {});
    rig.write(reg::AUD0VOL, 16);
    assert_eq!(rig.paula.audio_output(), (0, 80 * 16));
    rig.write(reg::AUD0VOL, 0);
    assert_eq!(rig.paula.audio_output(), (0, 0));
}

/// Attach volume, ADKCON bit 0: channel 0 "ceases to produce sound" and its
/// words, whole, become the volume of channel 1: "Bits 6-0: Volume
/// information, V6 - V0". Requests "occur as they do in normal operation",
/// so one word is used per two periods and the interrupt comes as usual.
#[test]
fn attach_volume_modulates_the_next_channel() {
    const P: u64 = 200;
    let words = [0x0010u16, 0x0020, 0x0040, 0xFF85];
    let volumes = [16u8, 32, 64, 5];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 4, P as u16, 64);
    rig.write(reg::ADKCON, ADKCON_SET | 0x0001);

    // Channel 1 holds a steady sample of 100 at volume 1.
    rig.write(reg::AUD0PER + reg::AUD_STRIDE, 0);
    rig.write(reg::AUD0VOL + reg::AUD_STRIDE, 1);
    rig.write(reg::AUD0DAT + reg::AUD_STRIDE, 0x6464);
    rig.acknowledge(IrqSource::Aud1);

    let mut interrupts = Vec::new();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 18 * P, |rig| {
        // Word k of the modulator starts at START + 2 * P * k.
        let expected = if rig.cck < START {
            1
        } else {
            volumes[((rig.cck - START) / (2 * P) % 4) as usize]
        };
        assert_eq!(rig.paula.audio_volume(1), expected, "CCK {}", rig.cck);
        assert_eq!(rig.paula.audio_sample(1), 100);
        // The modulator itself is silent, whatever its own volume.
        assert_eq!(rig.paula.audio_sample(0), 0);
        assert_eq!(
            rig.paula.audio_output(),
            (100 * i16::from(expected), 0),
            "CCK {}",
            rig.cck
        );
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(
        interrupts,
        [DISCARD, START + 6 * P, START + 14 * P],
        "the last of four words starts at byte 6 of each pass"
    );
}

/// The CCKs at which channel 1 changes between the upper and the lower byte
/// when it plays one word over and over in interrupt-driven mode, started
/// at CCK `first`.
fn toggles_of_channel_1(rig: &mut Rig, first: u64, ccks: u64, word: u16) -> Vec<u64> {
    let upper = (word >> 8) as u8 as i8;
    let mut toggles = Vec::new();
    let mut last = upper;
    rig.run(ccks, |rig| {
        if rig.cck == first {
            rig.write(reg::AUD0DAT + reg::AUD_STRIDE, word);
        }
        if rig.cck < first {
            return;
        }
        // Keep both channels going.
        for source in [IrqSource::Aud0, IrqSource::Aud1] {
            if rig.pending(source) {
                rig.acknowledge(source);
            }
        }
        let sample = rig.paula.audio_sample(1);
        if sample != last {
            toggles.push(rig.cck);
            last = sample;
        }
    });
    toggles
}

/// Attach period, ADKCON bit 4: the words of channel 0 become the period of
/// channel 1: "Bits 15-0: Period information, P15 - P0". "In attach period,
/// a set of requests occurs on the 010-011 transition": a word is put to
/// use when the modulator goes from its 010 to its 011 state, one word per
/// two modulator periods.
///
/// Modulator: period 250, words 300, 150, 200. Its first 010-011 transition
/// is at START + 250 = 511, the following ones every 500 CCKs: channel 1's
/// period latch becomes 300 at 511, 150 at 1011, 200 at 1511, 300 at 2011.
///
/// Channel 1 starts at CCK 3 with period 100 and reads its period latch at
/// the start of every byte:
///
/// ```text
/// byte starts   3  103  203  303  403  503  603  903  1203  1353  1503  1653  1853  2053
/// period used 100  100  100  100  100  100  300  300   150   150   150   200   200   300
/// ```
#[test]
fn attach_period_modulates_the_next_channel() {
    let mut rig = Rig::new();
    rig.poke(0x100, &[300, 150, 200]);
    rig.program(0, 0x100, 3, 250, 64);
    rig.write(reg::ADKCON, ADKCON_SET | 0x0010);
    rig.write(reg::AUD0PER + reg::AUD_STRIDE, 100);
    rig.write(reg::AUD0VOL + reg::AUD_STRIDE, 64);
    rig.paula.set_audio_dma(0b0001);

    let toggles = toggles_of_channel_1(&mut rig, 3, 2300, 0x30D0);
    assert_eq!(
        toggles,
        [
            103, 203, 303, 403, 503, 603, 903, 1203, 1353, 1503, 1653, 1853, 2053
        ]
    );
    // The modulator is silent and channel 1 kept its volume.
    assert_eq!(rig.paula.audio_sample(0), 0);
    assert_eq!(rig.paula.audio_volume(1), 64);
}

/// Both attach bits: "words in the modulator channel's data set are defined
/// alternately as volume and period information", volume first, and
/// "requests occur on both transitions", so one word is used per modulator
/// period.
///
/// Modulator: period 300, words: volume 32, period 400, volume 16, period
/// 500. Words are put to use at START = 261 (volume 32), 561 (period 400),
/// 861 (volume 16), 1161 (period 500), 1461 (volume 32), 1761 (period 400).
///
/// Channel 1 starts at CCK 3 with period 100:
///
/// ```text
/// byte starts   3  103  203  303  403  503  603  1003  1403  1903
/// period used 100  100  100  100  100  100  400   400   500   400
/// ```
#[test]
fn attach_volume_and_period_alternate() {
    let mut rig = Rig::new();
    rig.poke(0x100, &[0x0020, 400, 0x0010, 500]);
    rig.program(0, 0x100, 4, 300, 64);
    rig.write(reg::ADKCON, ADKCON_SET | 0x0011);
    rig.write(reg::AUD0PER + reg::AUD_STRIDE, 100);
    rig.write(reg::AUD0VOL + reg::AUD_STRIDE, 64);
    rig.paula.set_audio_dma(0b0001);

    let mut volumes = Vec::new();
    let mut last = rig.paula.audio_volume(1);
    let upper = 0x30;
    let mut toggles = Vec::new();
    let mut last_sample = upper;
    rig.run(2000, |rig| {
        if rig.cck == 3 {
            rig.write(reg::AUD0DAT + reg::AUD_STRIDE, 0x30D0);
        }
        for source in [IrqSource::Aud0, IrqSource::Aud1] {
            if rig.pending(source) {
                rig.acknowledge(source);
            }
        }
        let volume = rig.paula.audio_volume(1);
        if volume != last {
            volumes.push((rig.cck, volume));
            last = volume;
        }
        if rig.cck >= 3 {
            let sample = rig.paula.audio_sample(1);
            if sample != last_sample {
                toggles.push(rig.cck);
                last_sample = sample;
            }
        }
        assert_eq!(rig.paula.audio_sample(0), 0);
    });
    assert_eq!(volumes, [(261, 32), (861, 16), (1461, 32)]);
    assert_eq!(toggles, [103, 203, 303, 403, 503, 603, 1003, 1403, 1903]);
}

/// "Because an attached channel always modulates the next higher numbered
/// channel, you cannot attach channel 3. Writing a 1 into channel 3's
/// modulate bits only disables its audio output."
#[test]
fn attaching_channel_3_only_silences_it() {
    for bit in [0x0008u16, 0x0080, 0x0088] {
        let mut rig = Rig::new();
        rig.write(reg::AUD0PER + 3 * reg::AUD_STRIDE, 500);
        rig.write(reg::AUD0VOL + 3 * reg::AUD_STRIDE, 64);
        rig.write(reg::AUD0DAT + 3 * reg::AUD_STRIDE, 0x4040);
        assert_eq!(rig.paula.audio_output(), (0, 64 * 64));
        rig.write(reg::ADKCON, ADKCON_SET | bit);
        assert_eq!(rig.paula.audio_output(), (0, 0), "ADKCON bit {bit:#06X}");
        // The other channels' settings are untouched.
        rig.run(3000, |rig| {
            if rig.pending(IrqSource::Aud3) {
                rig.acknowledge(IrqSource::Aud3);
            }
        });
        for channel in 0..3 {
            assert_eq!(rig.paula.audio_volume(channel), 0);
        }
        rig.write(reg::ADKCON, bit);
        assert_ne!(rig.paula.audio_output(), (0, 0));
    }
}

/// ADKCON uses the set/clear convention and reads back at ADKCONR.
#[test]
fn adkcon_set_and_clear() {
    let mut rig = Rig::new();
    assert_eq!(rig.paula.read_register(reg::ADKCONR), Some(0));
    rig.write(reg::ADKCON, ADKCON_SET | 0x00F3);
    assert_eq!(rig.paula.read_register(reg::ADKCONR), Some(0x00F3));
    rig.write(reg::ADKCON, 0x0031);
    assert_eq!(rig.paula.read_register(reg::ADKCONR), Some(0x00C2));
    rig.write(reg::ADKCON, ADKCON_SET | 0x7F00);
    assert_eq!(rig.paula.read_register(reg::ADKCONR), Some(0x7FC2));
    assert_eq!(rig.paula.adkcon(), 0x7FC2);
}

/// Four channels at once, each with its own waveform, period and slot: the
/// channels are independent.
#[test]
fn four_channels_play_independently() {
    let periods = [123u64, 180, 250, 400];
    let mut rig = Rig::new();
    let mut streams = Vec::new();
    for channel in 0..4u16 {
        let words: Vec<u16> = (0..5u16)
            .map(|m| (channel * 20 + 2 * m) << 8 | (channel * 20 + 2 * m + 1))
            .collect();
        let address = 0x100 + 0x100 * u32::from(channel);
        rig.poke(address, &words);
        rig.program(channel, address, 5, periods[channel as usize] as u16, 64);
        streams.push(
            bytes_of(&words)
                .into_iter()
                .cycle()
                .take(200)
                .collect::<Vec<i8>>(),
        );
    }
    rig.paula.set_audio_dma(0b1111);
    rig.run(6000, |rig| {
        for channel in 0..4 {
            // Each channel's slot is 2 CCKs after the one before.
            let start = START + 2 * channel as u64;
            let expected = if rig.cck < start {
                0
            } else {
                streams[channel][((rig.cck - start) / periods[channel]) as usize]
            };
            assert_eq!(
                rig.paula.audio_sample(channel),
                expected,
                "channel {channel}, CCK {}",
                rig.cck
            );
        }
    });
}

/// The integrating helper: the sum of the output over every CCK of the
/// interval, and its mean.
#[test]
fn output_sum_integrates_over_the_interval() {
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, 100);
    rig.write(reg::AUD0VOL, 64);
    rig.write(reg::AUD0PER + reg::AUD_STRIDE, 100);
    rig.write(reg::AUD0VOL + reg::AUD_STRIDE, 10);

    // Nothing yet: an empty interval, then silence.
    let empty = rig.paula.take_audio_sum();
    assert_eq!((empty.left, empty.right, empty.ticks), (0, 0, 0));
    assert_eq!(empty.average(), (0, 0));
    rig.run(50, |_| {});
    let silence = rig.paula.take_audio_sum();
    assert_eq!((silence.left, silence.right, silence.ticks), (0, 0, 50));

    // Channel 0 (right): 64 for 100 CCKs, then 32 for 100 CCKs, at volume
    // 64. Channel 1 (left): -100 then 50, at volume 10.
    rig.write(reg::AUD0DAT, 0x4020);
    rig.write(reg::AUD0DAT + reg::AUD_STRIDE, 0x9C32);
    rig.run(200, |_| {});
    let sum = rig.paula.take_audio_sum();
    assert_eq!(sum.ticks, 200);
    assert_eq!(sum.right, 100 * 64 * 64 + 100 * 32 * 64);
    assert_eq!(sum.left, 100 * -100 * 10 + 100 * 50 * 10);
    assert_eq!(sum.average(), (-250, 3072));

    // An interval that straddles a change sees both parts in proportion,
    // where a single reading would see only one. The channels went idle
    // (nobody acknowledged) and hold 32 and 50; restart channel 0 after 30
    // CCKs with a word whose upper byte is -128.
    rig.run(30, |_| {});
    rig.acknowledge(IrqSource::Aud0);
    rig.write(reg::AUD0DAT, 0x8080);
    rig.run(70, |_| {});
    let sum = rig.paula.take_audio_sum();
    assert_eq!(sum.ticks, 100);
    assert_eq!(sum.right, 30 * 32 * 64 + 70 * -128 * 64);
    assert_eq!(sum.left, 100 * 50 * 10);
}

/// Averaging over one whole cycle of a square wave gives its mean, however
/// the interval lies relative to the wave; reading the output once per
/// interval would give one of the two extremes.
#[test]
fn output_average_of_a_square_wave_is_its_mean() {
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, 37);
    rig.write(reg::AUD0VOL, 64);
    rig.write(reg::AUD0DAT, 0x64C4); // 100, -60
    rig.run(11, |rig| {
        if rig.pending(IrqSource::Aud0) {
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    rig.paula.take_audio_sum();
    for _ in 0..20 {
        rig.run(74, |rig| {
            if rig.pending(IrqSource::Aud0) {
                rig.acknowledge(IrqSource::Aud0);
            }
        });
        let sum = rig.paula.take_audio_sum();
        assert_eq!(sum.ticks, 74);
        assert_eq!(sum.average(), (0, (100 - 60) * 64 / 2));
    }
}

// ---------------------------------------------------------------------------
// Figure 5-8, transition by transition.
//
// "Brackets [ ] indicate action on condition. Parentheses ( ) indicate cause
// of state transition."
// ---------------------------------------------------------------------------

/// Sets an interrupt request bit the way software can: a write to INTREQ
/// with SET/CLR and the bit.
fn force_request(rig: &mut Rig, source: IrqSource) {
    rig.write(reg::INTREQ, 0x8000 | source.mask());
}

/// Takes channel 0 of a programmed rig from idle to state 101: DMA on, one
/// tick, the first request taken, the word to discard delivered, the
/// interrupt of the start acknowledged.
fn start_dma_up_to_101(rig: &mut Rig) {
    rig.paula.set_audio_dma(0b0001);
    rig.paula.tick();
    assert_eq!(
        rig.paula.audio_dma_request(0),
        Some(AudioDmaRequest { reload: true })
    );
    rig.paula.audio_dma_data(0, 0x7F7F);
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaWait);
    rig.acknowledge(IrqSource::Aud0);
}

/// 000 to 001: cause "(AUDxON)", actions "[lencntrld, AUDxDR, dmasen]". The
/// machine is clocked, so the transition takes one tick. The note in the
/// figure: "Except for this case, dmasen is true only when LENFIN=1. Also,
/// AUDxDSR=AUDxDR · dmasen": the restart request goes out although the
/// length is not 1. No AUDxIR is listed. State 001 then waits (its loop has
/// no action).
#[test]
fn figure_000_to_001_when_dma_is_turned_on() {
    let mut rig = Rig::new();
    rig.program(0, 0x100, 5, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    assert_eq!(rig.paula.audio_dma_request(0), None);

    rig.paula.tick();
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaStart);
    assert_eq!(
        rig.paula.audio_dma_request(0),
        Some(AudioDmaRequest { reload: true })
    );
    assert!(!rig.pending(IrqSource::Aud0));

    for _ in 0..1000 {
        rig.paula.tick();
        assert_eq!(rig.paula.audio_state(0), AudioState::DmaStart);
        assert_eq!(rig.paula.audio_dma_request(0), None);
        assert!(!rig.pending(IrqSource::Aud0));
        assert_eq!(rig.paula.audio_sample(0), 0);
    }
}

/// 000 to 010: cause "(AUDxDAT · /AUDxON · /AUDxIP)", actions "[volcntrld,
/// percntrld, pbufld1, AUDxIR]". The transition happens at the write, the
/// upper byte is output (`penhi` in state 010), the interrupt is requested,
/// and the byte lasts the period that is in the latch at the write: state
/// 000 keeps reloading the period counter ("[percntrld]" on its loop), so a
/// period written while idle is not held up by an older one.
#[test]
fn figure_000_to_010_on_a_data_write_with_dma_off_and_no_interrupt_pending() {
    const P: u64 = 77;
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, 500);
    rig.write(reg::AUD0VOL, 64);
    rig.run(40, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    });
    rig.write(reg::AUD0PER, P as u16);
    rig.run(3, |_| {});

    rig.write(reg::AUD0DAT, 0x1234);
    assert_eq!(rig.paula.audio_state(0), AudioState::High);
    assert_eq!(rig.paula.audio_sample(0), 0x12);
    assert!(rig.pending(IrqSource::Aud0));
    rig.acknowledge(IrqSource::Aud0);

    rig.run(P, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::High);
        assert_eq!(rig.paula.audio_sample(0), 0x12);
        assert!(!rig.pending(IrqSource::Aud0));
    });
    assert_eq!(rig.paula.audio_state(0), AudioState::Low);
    assert_eq!(rig.paula.audio_sample(0), 0x34);
}

/// 000 to 010 needs "/AUDxIP": while the channel's interrupt request is
/// pending, a write to AUDxDAT does not start the channel. The cause also
/// needs AUDxDAT itself, the load signal: clearing the request later does
/// not start the channel either. The next write does.
#[test]
fn figure_000_to_010_is_blocked_while_the_interrupt_is_pending() {
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, 50);
    rig.write(reg::AUD0VOL, 64);
    force_request(&mut rig, IrqSource::Aud0);

    rig.write(reg::AUD0DAT, 0x1234);
    rig.run(500, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        assert_eq!(rig.paula.audio_sample(0), 0);
    });

    rig.acknowledge(IrqSource::Aud0);
    rig.run(500, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        assert_eq!(rig.paula.audio_sample(0), 0);
        assert!(!rig.pending(IrqSource::Aud0));
    });

    rig.write(reg::AUD0DAT, 0x5678);
    assert_eq!(rig.paula.audio_state(0), AudioState::High);
    assert_eq!(rig.paula.audio_sample(0), 0x56);
    assert!(rig.pending(IrqSource::Aud0));
}

/// 000 to 010 needs "/AUDxON": with DMA on, a write to AUDxDAT in the idle
/// state starts nothing and requests no interrupt; the channel takes the
/// DMA path to 001.
#[test]
fn figure_000_to_010_is_blocked_while_dma_is_on() {
    let mut rig = Rig::new();
    rig.program(0, 0x100, 2, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    rig.write(reg::AUD0DAT, 0x1234);
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    assert!(!rig.pending(IrqSource::Aud0));
    rig.paula.tick();
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaStart);
    assert!(!rig.pending(IrqSource::Aud0));
    assert_eq!(rig.paula.audio_sample(0), 0);
}

/// 000 to 010 lists AUDxIR without a condition, unlike the main loop, where
/// it depends on `napnav` or AUDxAP: the first word requests the interrupt
/// whatever the attach bits of the channel are.
#[test]
fn figure_000_to_010_requests_the_interrupt_whatever_the_attach_bits() {
    for attach in [0x0000u16, 0x0001, 0x0010, 0x0011] {
        let mut rig = Rig::new();
        rig.write(reg::ADKCON, ADKCON_SET | attach);
        rig.write(reg::AUD0PER, 100);
        rig.write(reg::AUD0DAT, 0x0040);
        assert_eq!(
            rig.paula.audio_state(0),
            AudioState::High,
            "attach {attach:#06X}"
        );
        assert!(rig.pending(IrqSource::Aud0), "attach {attach:#06X}");
    }
}

/// 001 to 000: cause "(/AUDxON)". And the other way out of 001 needs
/// "AUDxON · AUDxDAT": a word that arrives after DMA was turned off moves
/// nothing and requests nothing.
#[test]
fn figure_001_to_000_when_dma_is_turned_off() {
    let mut rig = Rig::new();
    rig.program(0, 0x100, 2, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    rig.paula.tick();
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaStart);

    rig.paula.set_audio_dma(0);
    rig.paula.audio_dma_data(0, 0x1111);
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaStart);
    assert!(!rig.pending(IrqSource::Aud0));

    rig.paula.tick();
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    rig.run(600, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        assert_eq!(rig.paula.audio_sample(0), 0);
        assert!(!rig.pending(IrqSource::Aud0));
    });
}

/// 101 to 000: cause "(/AUDxON)". The way to 010 needs "AUDxON · AUDxDAT".
#[test]
fn figure_101_to_000_when_dma_is_turned_off() {
    let mut rig = Rig::new();
    rig.program(0, 0x100, 2, 200, 64);
    start_dma_up_to_101(&mut rig);

    rig.paula.set_audio_dma(0);
    rig.paula.audio_dma_data(0, 0x2222);
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaWait);
    assert!(!rig.pending(IrqSource::Aud0));

    rig.paula.tick();
    assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
    rig.run(600, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        assert_eq!(rig.paula.audio_sample(0), 0);
        assert!(!rig.pending(IrqSource::Aud0));
    });
}

/// 001 to 101: cause "(AUDxON · AUDxDAT)", actions "[AUDxIR, lencount if
/// /lenfin]". The word is the one that "must be thrown away": nothing is
/// output. State 101 then waits (its loop has no action).
///
/// The request for the first word of the waveform is not in the figure; it
/// is the prose's "a request for the next data word has already gone out".
/// For a waveform of three words it carries no restart request.
#[test]
fn figure_001_to_101_requests_the_interrupt_and_discards_the_word() {
    let mut rig = Rig::new();
    rig.program(0, 0x100, 3, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    rig.paula.tick();
    assert_eq!(
        rig.paula.audio_dma_request(0),
        Some(AudioDmaRequest { reload: true })
    );
    assert!(!rig.pending(IrqSource::Aud0));

    rig.paula.audio_dma_data(0, 0x7F7F);
    assert_eq!(rig.paula.audio_state(0), AudioState::DmaWait);
    assert!(rig.pending(IrqSource::Aud0));
    assert_eq!(rig.paula.audio_sample(0), 0);
    assert_eq!(
        rig.paula.audio_dma_request(0),
        Some(AudioDmaRequest { reload: false })
    );

    for _ in 0..1000 {
        rig.paula.tick();
        assert_eq!(rig.paula.audio_state(0), AudioState::DmaWait);
        assert_eq!(rig.paula.audio_dma_request(0), None);
        assert_eq!(rig.paula.audio_sample(0), 0);
    }
}

/// The length counter from the start of DMA, as the figure has it:
///
/// * 000 to 001: "lencntrld". The counter holds L, the length.
/// * 001 to 101: "lencount if /lenfin". The discarded word is counted.
/// * 101 to 010: no length action. The first word is not counted.
/// * 010 and 011: "lencount if /lenfin & AUDxON & AUDxDAT", "lencntrld if
///   lenfin & AUDxON & AUDxDAT". Every later word is counted.
///
/// "AUDxDSR=AUDxDR · dmasen", and "dmasen is true only when LENFIN=1" apart
/// from the first request. So after the first request (number 0, restart
/// forced), the counter holds L - 1 when word 0 has arrived (or 1 for L =
/// 1), and L - 1 - k after word k for k < L - 1. Request number r, raised
/// when word r - 2 has arrived, finds the counter at 1 exactly if r is a
/// multiple of L. Request r fetches word r - 1 of the stream, so the
/// restart request goes with the fetch of the last word of each pass, and a
/// waveform has exactly L words.
#[test]
fn figure_length_counter_counts_the_discarded_word_but_not_the_first() {
    const P: u64 = 10;
    for length in 1..=5u16 {
        let mut rig = Rig::new();
        rig.program(0, 0x100, length, P as u16, 64);
        rig.paula.set_audio_dma(0b0001);
        rig.paula.tick();

        let mut reloads = Vec::new();
        // Requests 0, 1 and 2 are raised without a word boundary: on 000 to
        // 001, when the discarded word arrives, and on 101 to 010.
        for _ in 0..3 {
            let request = rig.paula.audio_dma_request(0).expect("a request");
            reloads.push(request.reload);
            rig.paula.audio_dma_data(0, 0x0102);
        }
        assert_eq!(rig.paula.audio_state(0), AudioState::High);
        // From then on, one request per word boundary (011 to 010), every
        // 2 * P ticks. The word is delivered at once.
        for _ in 0..3 * length {
            for _ in 0..2 * P - 1 {
                rig.paula.tick();
                assert_eq!(rig.paula.audio_dma_request(0), None);
            }
            rig.paula.tick();
            let request = rig.paula.audio_dma_request(0).expect("a request");
            reloads.push(request.reload);
            rig.paula.audio_dma_data(0, 0x0102);
        }

        let expected: Vec<bool> = (0..reloads.len())
            .map(|r| r == 0 || r.is_multiple_of(usize::from(length)))
            .collect();
        assert_eq!(reloads, expected, "length {length}");
    }
}

/// 101 to 010 has no length action, and "intreq2 if lenfin & AUDxON &
/// AUDxDAT" belongs to the states 010 and 011 only. With a one-word
/// waveform the counter is at 1 all the time, so the difference shows: the
/// arrival of the first word (101 to 010) prepares no interrupt. The first
/// one after the start comes at the word boundary that follows the arrival
/// of the second word.
///
/// Period 50, so word boundaries are at START + 100 * k. In the rig, the
/// request raised at START is served in the next line and its word arrives
/// at START + 227; the following ones arrive 227 CCKs apart (a request is
/// waiting at every slot). The boundaries that follow the arrivals at
/// START + 227, + 454, + 681 are START + 300, + 500, + 700.
#[test]
fn figure_101_to_010_does_not_count_the_first_word() {
    let mut rig = Rig::new();
    rig.poke(0x100, &[0x4000]);
    rig.program(0, 0x100, 1, 50, 64);
    rig.paula.set_audio_dma(0b0001);
    let mut interrupts = Vec::new();
    rig.run(START + 750, |rig| {
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(interrupts, [DISCARD, START + 300, START + 500, START + 700]);
}

/// 101 to 010: cause "(AUDxON · AUDxDAT)", actions "[volcntrld, percntrld,
/// pbufld1, AUDxDR if napnav]". No AUDxIR. `napnav` is "/AUDxAV * /AUDxAP +
/// AUDxAV": false only for a channel attached for period alone, whose
/// request comes on 010 to 011 instead ("AUDxDR if AUDxAP & AUDxON").
#[test]
fn figure_101_to_010_loads_the_buffer_and_requests_a_word_if_napnav() {
    const P: u64 = 30;
    for (attach, napnav) in [
        (0x0000u16, true),
        (0x0001, true),
        (0x0010, false),
        (0x0011, true),
    ] {
        let mut rig = Rig::new();
        rig.write(reg::ADKCON, ADKCON_SET | attach);
        rig.program(0, 0x100, 4, P as u16, 64);
        start_dma_up_to_101(&mut rig);
        assert!(rig.paula.audio_dma_request(0).is_some());

        rig.paula.audio_dma_data(0, 0x1234);
        assert_eq!(rig.paula.audio_state(0), AudioState::High);
        assert!(!rig.pending(IrqSource::Aud0), "attach {attach:#06X}");
        if attach == 0 {
            assert_eq!(rig.paula.audio_sample(0), 0x12);
        }
        assert_eq!(
            rig.paula.audio_dma_request(0).is_some(),
            napnav,
            "attach {attach:#06X}"
        );

        // `percntrld`: the byte lasts P ticks.
        rig.run(P, |rig| {
            assert_eq!(rig.paula.audio_state(0), AudioState::High);
        });
        assert_eq!(rig.paula.audio_state(0), AudioState::Low);
        // 010 to 011: "AUDxDR if AUDxAP & AUDxON". No interrupt: `intreq2`
        // has not occurred. (For the attached cases this relies on reading
        // the second AUDxIR line of this transition with a bar over AUDxON;
        // see `figure_010_to_011_reloads_the_buffer_with_attach_period`.)
        let period_attached = attach & 0x0010 != 0;
        assert_eq!(
            rig.paula.audio_dma_request(0).is_some(),
            period_attached,
            "attach {attach:#06X}"
        );
        assert!(!rig.pending(IrqSource::Aud0), "attach {attach:#06X}");
    }
}

/// 010 to 011 without attach period: only "percntrld" applies. "pbufld2 if
/// AUDxAP" does not, so the lower byte comes from the word whose upper byte
/// was output, even if a new word is already in the holding latch; and no
/// AUDxIR. 011 to 010 then does "pbufld1" and, with DMA off, "AUDxIR if
/// napnav & /AUDxON".
#[test]
fn figure_010_to_011_keeps_the_word_without_attach_period() {
    const P: u64 = 40;
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, P as u16);
    rig.write(reg::AUD0VOL, 64);
    rig.write(reg::AUD0DAT, 0x1122);
    rig.acknowledge(IrqSource::Aud0);
    rig.run(10, |_| {});
    rig.write(reg::AUD0DAT, 0x3344);

    rig.run(P - 10, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::High);
        assert_eq!(rig.paula.audio_sample(0), 0x11);
    });
    rig.run(P, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Low);
        assert_eq!(rig.paula.audio_sample(0), 0x22);
        assert!(!rig.pending(IrqSource::Aud0));
    });
    assert_eq!(rig.paula.audio_state(0), AudioState::High);
    assert_eq!(rig.paula.audio_sample(0), 0x33);
    assert!(rig.pending(IrqSource::Aud0));
}

/// 010 to 011 with attach period: "pbufld2 if AUDxAP" loads the output
/// buffer from the holding latch, so the word written during state 010 is
/// the one that goes to the next channel's period latch.
///
/// The second AUDxIR line of this transition is printed "AUDxIR if AUDxAP &
/// AUDxON", without a bar. It is read here with the bar, like the matching
/// line of 011 to 010 ("AUDxIR if napnav & /AUDxON"): an interrupt-driven
/// period modulator gets its interrupt on this transition. On 011 to 010 it
/// gets none, because `napnav` is false.
#[test]
fn figure_010_to_011_reloads_the_buffer_with_attach_period() {
    const P: u64 = 40;
    let mut rig = Rig::new();
    rig.write(reg::ADKCON, ADKCON_SET | 0x0010);
    rig.write(reg::AUD0PER, P as u16);
    rig.write(reg::AUD0VOL + reg::AUD_STRIDE, 64);
    rig.write(reg::AUD0DAT, 300);
    rig.acknowledge(IrqSource::Aud0);
    rig.run(10, |_| {});
    rig.write(reg::AUD0DAT, 70);
    rig.run(P - 10, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::High);
        assert!(!rig.pending(IrqSource::Aud0));
    });
    assert_eq!(rig.paula.audio_state(0), AudioState::Low);
    assert!(rig.pending(IrqSource::Aud0));
    rig.acknowledge(IrqSource::Aud0);

    // Channel 1 starts now and takes its period from its latch: 70, the
    // word written last, not 300.
    rig.write(reg::AUD0DAT + reg::AUD_STRIDE, 0x1122);
    rig.run(70, |rig| {
        assert_eq!(rig.paula.audio_state(1), AudioState::High);
        if rig.cck == 2 * P {
            // Channel 0: 011 to 010 with `napnav` false: no interrupt.
            assert_eq!(rig.paula.audio_state(0), AudioState::High);
        }
        assert!(!rig.pending(IrqSource::Aud0));
    });
    assert_eq!(rig.paula.audio_state(1), AudioState::Low);
}

/// 010 to 011 with attach period and DMA on: "AUDxIR if intreq2 occurred &
/// AUDxON & AUDxAP". A period modulator driven by DMA gets its interrupt on
/// the 010 to 011 transition that follows the arrival of the last word of a
/// pass, and on no other.
///
/// Two words, period 200. Channel 0 is attached for period only, so all its
/// requests go out on 010 to 011, at START + 200 + 400 * k. The counter is
/// 1 after the discarded word, so the request at START + 200 fetches the
/// last word, word 1, with the restart request. In the rig it arrives at
/// START + 227 (`intreq2`); the next 010 to 011 is at START + 600. The pass
/// after that: request at START + 600 for word 0, at START + 1000 for word
/// 1, which arrives before START + 1400.
#[test]
fn figure_010_to_011_interrupt_of_a_dma_period_modulator() {
    const P: u64 = 200;
    let mut rig = Rig::new();
    rig.poke(0x100, &[300, 400]);
    rig.program(0, 0x100, 2, P as u16, 64);
    rig.write(reg::ADKCON, ADKCON_SET | 0x0010);
    rig.paula.set_audio_dma(0b0001);
    let mut interrupts = Vec::new();
    rig.run(START + 8 * P, |rig| {
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(interrupts, [DISCARD, START + 3 * P, START + 7 * P]);
}

/// 011 to 000: cause "(perfin · /(AUDxON + /AUDxIP))": at the end of the
/// lower byte, with DMA off and the interrupt request still pending, the
/// channel goes idle. "The last value remains as an output of the
/// digital-to-analog converter."
#[test]
fn figure_011_to_000_when_the_interrupt_is_still_pending() {
    const P: u64 = 25;
    let mut rig = Rig::new();
    rig.write(reg::AUD0PER, P as u16);
    rig.write(reg::AUD0VOL, 64);
    rig.write(reg::AUD0DAT, 0x1122);
    assert!(rig.pending(IrqSource::Aud0));
    rig.run(2 * P, |rig| {
        let high = rig.cck < P;
        assert_eq!(
            rig.paula.audio_state(0),
            if high {
                AudioState::High
            } else {
                AudioState::Low
            }
        );
        assert_eq!(rig.paula.audio_sample(0), if high { 0x11 } else { 0x22 });
    });
    rig.run(200, |rig| {
        assert_eq!(rig.paula.audio_state(0), AudioState::Idle);
        assert_eq!(rig.paula.audio_sample(0), 0x22);
    });
}

/// 011 to 010: cause "(perfin · (AUDxON + /AUDxIP))". With DMA on the main
/// loop goes on whether or not the interrupt request is pending: a program
/// that never acknowledges the audio interrupt still hears the waveform.
#[test]
fn figure_011_to_010_with_dma_on_ignores_the_pending_interrupt() {
    const P: u64 = 150;
    let words = [0x0102, 0x0304];
    let mut rig = Rig::new();
    rig.poke(0x100, &words);
    rig.program(0, 0x100, 2, P as u16, 64);
    let stream: Vec<i8> = bytes_of(&words).into_iter().cycle().take(40).collect();
    rig.paula.set_audio_dma(0b0001);
    rig.run(START + 30 * P, |rig| {
        assert_eq!(
            rig.paula.audio_sample(0),
            expected_sample(&stream, P, rig.cck),
            "CCK {}",
            rig.cck
        );
        assert_eq!(rig.pending(IrqSource::Aud0), rig.cck >= DISCARD);
    });
}

/// 011 to 010 with DMA off: "AUDxIR if napnav & /AUDxON". A channel
/// attached for volume alone has `napnav` true and gets its interrupt
/// here, and none on 010 to 011.
#[test]
fn figure_011_to_010_interrupt_of_a_manual_volume_modulator() {
    const P: u64 = 30;
    let mut rig = Rig::new();
    rig.write(reg::ADKCON, ADKCON_SET | 0x0001);
    rig.write(reg::AUD0PER, P as u16);
    rig.write(reg::AUD0DAT, 0x0020);
    rig.acknowledge(IrqSource::Aud0);
    let mut interrupts = Vec::new();
    rig.run(6 * P + 1, |rig| {
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
    });
    assert_eq!(interrupts, [2 * P, 4 * P, 6 * P]);
    assert_eq!(rig.paula.audio_volume(1), 32);
}

/// States 010 and 011: "lencount if /lenfin & AUDxON & AUDxDAT" and its two
/// companions all need AUDxON. Words written by the processor while DMA is
/// off are not counted and prepare no interrupt.
///
/// Four words, period 200, DMA on at CCK 0. In the rig:
///
/// * the counter is 3 after the discarded word (CCK 34) and 2 after word 1
///   has arrived (CCK 488); the request for word 2 is raised at CCK 661;
/// * CCK 700: DMA is turned off before that request is served. The channel
///   stays in the main loop, because its interrupt is acknowledged;
/// * CCK 710 and 720: the processor writes two words. They are not counted;
/// * CCK 1061: a word boundary with DMA off: an interrupt;
/// * CCK 1100: DMA is turned on again, still in the main loop. The waiting
///   request is served at CCK 1155: word 2. It arrives at CCK 1169 and takes
///   the counter to 1;
/// * CCK 1461: the next request therefore carries the restart request. It
///   is served at CCK 1609: word 3, and the pointer is back at the start;
/// * word 3 arrives at CCK 1623 and prepares the interrupt of the next word
///   boundary, CCK 1861.
///
/// Had the two processor words been counted, the counter would have been
/// reloaded at CCK 720, and neither the restart at 1609 nor the interrupt at
/// 1861 would have happened.
#[test]
fn figure_length_counter_ignores_words_while_dma_is_off() {
    let mut rig = Rig::new();
    rig.poke(0x100, &[0x0102, 0x0304, 0x0506, 0x0708]);
    rig.program(0, 0x100, 4, 200, 64);
    rig.paula.set_audio_dma(0b0001);
    let mut interrupts = Vec::new();
    rig.run(1900, |rig| {
        match rig.cck {
            700 => rig.paula.set_audio_dma(0),
            710 => rig.write(reg::AUD0DAT, 0x1111),
            720 => rig.write(reg::AUD0DAT, 0x2222),
            1100 => rig.paula.set_audio_dma(0b0001),
            1608 => assert_eq!(rig.pointers.pointer(0), 0x106),
            1609 => assert_eq!(rig.pointers.pointer(0), 0x100),
            _ => {}
        }
        if rig.pending(IrqSource::Aud0) {
            interrupts.push(rig.cck);
            rig.acknowledge(IrqSource::Aud0);
        }
        let expected = match rig.cck {
            0..261 => 0,
            261..461 => 0x01,
            461..661 => 0x02,
            661..861 => 0x03,
            861..1061 => 0x04,
            1061..1261 => 0x22,
            1261..1461 => 0x22,
            1461..1661 => 0x05,
            1661..1861 => 0x06,
            _ => 0x07,
        };
        assert_eq!(rig.paula.audio_sample(0), expected, "CCK {}", rig.cck);
    });
    assert_eq!(interrupts, [34, 1061, 1861]);
}

/// State 000: "[percntrld]" on every tick. `Audio::skip` promises the state
/// that the same number of ticks gives, also for an idle channel whose
/// period was written since the last tick.
#[test]
fn figure_000_reloads_the_period_counter_in_skip_as_in_tick() {
    let mut interrupts = Interrupts::new();
    let mut ticked = Audio::new();
    let mut skipped = Audio::new();
    for audio in [&mut ticked, &mut skipped] {
        audio.write_per(0, 300);
        audio.tick(0, &mut interrupts);
        audio.write_per(0, 120);
    }
    for _ in 0..5 {
        ticked.tick(0, &mut interrupts);
    }
    skipped.skip(5, 0);
    assert_eq!(skipped, ticked);
}
