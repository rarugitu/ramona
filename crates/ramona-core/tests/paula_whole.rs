//! Tests of Paula as a whole: reset state, register dispatch, robustness
//! under random use, and `advance` against repeated `tick`.

use ramona_core::paula::{
    AudioPointers, AudioState, IrqSource, Paula, PotInput, PotPin, SERDATR_RXD, SERDATR_TBE,
    SERDATR_TSRE, reg,
};

/// A small deterministic pseudo-random generator (xorshift), so that the
/// tests need no dependency and always run the same sequence.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: u64) -> u64 {
        (self.next() >> 11) % bound
    }

    fn word(&mut self) -> u16 {
        (self.next() >> 20) as u16
    }

    fn flag(&mut self) -> bool {
        self.next() >> 30 & 1 != 0
    }
}

/// Every register offset this module handles for writing.
fn writable() -> Vec<u16> {
    let mut offsets = vec![
        reg::INTENA,
        reg::INTREQ,
        reg::ADKCON,
        reg::SERDAT,
        reg::SERPER,
        reg::POTGO,
    ];
    for channel in 0..4 {
        for register in [reg::AUD0LEN, reg::AUD0PER, reg::AUD0VOL, reg::AUD0DAT] {
            offsets.push(register + channel * reg::AUD_STRIDE);
        }
    }
    offsets
}

/// Every register offset this module handles for reading.
const READABLE: [u16; 7] = [
    reg::ADKCONR,
    reg::POT0DAT,
    reg::POT1DAT,
    reg::POTGOR,
    reg::SERDATR,
    reg::INTENAR,
    reg::INTREQR,
];

#[test]
fn power_on_state() {
    let paula = Paula::new();
    assert_eq!(paula, Paula::default());
    assert_eq!(paula.read_register(reg::INTENAR), Some(0));
    assert_eq!(paula.read_register(reg::INTREQR), Some(0));
    assert_eq!(paula.read_register(reg::ADKCONR), Some(0));
    assert_eq!(paula.read_register(reg::POT0DAT), Some(0));
    assert_eq!(paula.read_register(reg::POT1DAT), Some(0));
    assert_eq!(paula.read_register(reg::POTGOR), Some(0));
    assert_eq!(
        paula.read_register(reg::SERDATR),
        Some(SERDATR_TBE | SERDATR_TSRE | SERDATR_RXD)
    );
    assert_eq!(paula.ipl(), 0);
    assert!(paula.serial_txd());
    assert_eq!(paula.audio_output(), (0, 0));
    for channel in 0..4 {
        assert_eq!(paula.audio_state(channel), AudioState::Idle);
        assert_eq!(paula.audio_sample(channel), 0);
        assert_eq!(paula.audio_volume(channel), 0);
    }
    let pointers = AudioPointers::new();
    assert_eq!(pointers, AudioPointers::default());
    for channel in 0..4 {
        assert_eq!(pointers.location(channel), 0);
        assert_eq!(pointers.pointer(channel), 0);
    }
}

#[test]
fn nothing_happens_by_itself_after_power_on() {
    let mut paula = Paula::new();
    let mut ticked = paula.clone();
    for _ in 0..5000 {
        ticked.tick();
    }
    for _ in 0..700 {
        ticked.pot_line();
    }
    paula.advance(5000);
    assert_eq!(paula.ticks_until_event(), u32::MAX);
    // Only the integrated output has counted the ticks.
    assert_eq!(ticked.take_audio_sum().ticks, 5000);
    assert_eq!(paula.take_audio_sum().ticks, 5000);
    assert_eq!(ticked, Paula::new());
    assert_eq!(paula, Paula::new());
    assert_eq!(paula.audio_dma_request(0), None);
}

#[test]
fn reset_returns_to_the_power_on_state() {
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    let mut paula = Paula::new();
    let offsets = writable();
    for _ in 0..2000 {
        let offset = offsets[random.below(offsets.len() as u64) as usize];
        paula.write_register(offset, random.word());
        paula.set_audio_dma(random.below(16) as u8);
        paula.advance(random.below(300) as u32);
        paula.pot_line();
    }
    assert_ne!(paula, Paula::new());
    paula.reset();
    paula.take_audio_sum();
    assert_eq!(paula, Paula::new());

    // Inputs from outside survive a reset.
    paula.set_serial_rxd(false);
    paula.set_ports_line(true);
    paula.set_pot_input(PotPin::LeftX, PotInput::Position(7));
    paula.reset();
    assert_eq!(paula.read_register(reg::SERDATR).unwrap() & SERDATR_RXD, 0);
    assert_eq!(
        paula.read_register(reg::INTREQR),
        Some(IrqSource::Ports.mask())
    );
    assert_ne!(paula, Paula::new());
}

#[test]
fn register_dispatch() {
    let writable = writable();
    for offset in (0..0x200u16).step_by(2) {
        let mut paula = Paula::new();
        let mut pointers = AudioPointers::new();
        let handled = paula.write_register(offset, 0);
        assert_eq!(handled, writable.contains(&offset), "write {offset:#05X}");
        let read = paula.read_register(offset);
        assert_eq!(
            read.is_some(),
            READABLE.contains(&offset),
            "read {offset:#05X}"
        );
        // The location registers belong to the pointer side only.
        let is_location = (0x0A0..0x0E0).contains(&offset) && offset & 0x00E <= 0x002;
        assert_eq!(pointers.write_register(offset, 0), is_location);
        assert!(!(handled && is_location));
    }
    // Odd offsets are not registers.
    let mut paula = Paula::new();
    assert!(!paula.write_register(reg::INTENA + 1, 0xFFFF));
    assert_eq!(paula.read_register(reg::INTENAR + 1), None);
    assert_eq!(paula, Paula::new());
}

#[test]
fn location_registers() {
    let mut pointers = AudioPointers::new();
    // "writing a long word into AUDxLCH moves the audio data address into
    // both locations": the high word first, then the low word.
    for channel in 0..4u16 {
        let base = channel * reg::AUD_STRIDE;
        assert!(pointers.write_register(reg::AUD0LCH + base, 0x0003));
        assert!(pointers.write_register(reg::AUD0LCL + base, 0x1230 + channel * 2));
    }
    for channel in 0..4 {
        assert_eq!(pointers.location(channel), 0x0003_1230 + channel as u32 * 2);
        // Writing the location does not move the pointer.
        assert_eq!(pointers.pointer(channel), 0);
    }
    // The two halves are written independently.
    pointers.write_register(reg::AUD0LCL, 0x8000);
    assert_eq!(pointers.location(0), 0x0003_8000);
    pointers.write_register(reg::AUD0LCH, 0x0001);
    assert_eq!(pointers.location(0), 0x0001_8000);
    pointers.reset();
    assert_eq!(pointers, AudioPointers::new());
}

/// Checks that hold in every state.
fn check_invariants(paula: &Paula) {
    assert!(paula.ipl() <= 6);
    let (left, right) = paula.audio_output();
    assert!((-16384..=16256).contains(&left));
    assert!((-16384..=16256).contains(&right));
    for channel in 0..4 {
        assert!(paula.audio_volume(channel) <= 64);
    }
    assert!(paula.ticks_until_event() >= 1);
    let intreq = paula.read_register(reg::INTREQR).unwrap();
    let intena = paula.read_register(reg::INTENAR).unwrap();
    assert_eq!(intreq & 0xC000, 0);
    assert_eq!(intena & 0x8000, 0);
    if paula.interrupts().ports_line() {
        assert_ne!(intreq & IrqSource::Ports.mask(), 0);
    }
    if paula.interrupts().exter_line() {
        assert_ne!(intreq & IrqSource::Exter.mask(), 0);
    }
    for offset in READABLE {
        assert!(paula.read_register(offset).is_some());
    }
}

/// One random action on Paula and its pointer side. Used by the fuzz test
/// and by the test of `advance`, which applies the same actions to two
/// instances.
fn random_action(random: &mut Random, paula: &mut Paula, pointers: &mut AudioPointers) {
    let offsets = writable();
    match random.below(16) {
        0..=4 => {
            let offset = offsets[random.below(offsets.len() as u64) as usize];
            // Mostly small values, so that short periods and lengths are
            // common; sometimes anything.
            let value = match random.below(4) {
                0 => random.word(),
                1 => random.below(4) as u16,
                2 => random.below(400) as u16,
                _ => 0x8000 | random.word(),
            };
            assert!(paula.write_register(offset, value));
        }
        5 => paula.set_audio_dma(random.below(16) as u8),
        6 | 7 => {
            // A DMA slot for one channel, served at once.
            let channel = random.below(4) as usize;
            if let Some(request) = paula.audio_dma_request(channel) {
                pointers.serve(channel, request);
                paula.audio_dma_data(channel, random.word());
            }
        }
        8 => {
            // A word nobody asked for.
            paula.audio_dma_data(random.below(4) as usize, random.word());
        }
        9 => {
            let channel = random.below(4) as u16;
            let register = if random.flag() {
                reg::AUD0LCH
            } else {
                reg::AUD0LCL
            };
            assert!(pointers.write_register(register + channel * reg::AUD_STRIDE, random.word()));
        }
        10 => paula.set_serial_rxd(random.flag()),
        11 => {
            if random.flag() {
                paula.set_ports_line(random.flag());
            } else {
                paula.set_exter_line(random.flag());
            }
        }
        12 => {
            let pin = PotPin::ALL[random.below(4) as usize];
            let input = match random.below(3) {
                0 => PotInput::Open,
                1 => PotInput::Level(random.flag()),
                _ => PotInput::Position(random.word() as u8),
            };
            paula.set_pot_input(pin, input);
        }
        13 => paula.pot_line(),
        14 => {
            let source = IrqSource::ALL[random.below(14) as usize];
            paula.request_interrupt(source);
        }
        _ => match random.below(40) {
            0 => paula.reset(),
            1 => paula.serial_receive_word(random.word()),
            2 => {
                paula.serial_take_transmitted();
            }
            3 => {
                let sum = paula.take_audio_sum();
                let (left, right) = sum.average();
                assert!((-16384..=16256).contains(&left));
                assert!((-16384..=16256).contains(&right));
            }
            _ => {}
        },
    }
}

/// Random register writes, inputs and ticks: nothing panics and the
/// invariants hold throughout.
#[test]
fn fuzz_random_use_does_not_panic() {
    for seed in 1..=8u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut paula = Paula::new();
        let mut pointers = AudioPointers::new();
        for _ in 0..25_000 {
            random_action(&mut random, &mut paula, &mut pointers);
            check_invariants(&paula);
            for _ in 0..random.below(40) {
                paula.tick();
            }
            check_invariants(&paula);
        }
    }
}

/// `advance(n)` gives exactly the state that `n` calls of `tick` give, from
/// any state and for any `n`.
#[test]
fn advance_equals_repeated_tick() {
    for seed in 1..=6u64 {
        let mut random = Random(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let mut fast = Paula::new();
        let mut slow = Paula::new();
        let mut fast_pointers = AudioPointers::new();
        let mut slow_pointers = AudioPointers::new();
        for step in 0..4000 {
            // The same actions on both.
            let before = Random(random.0);
            for _ in 0..random.below(4) {
                random_action(&mut random, &mut fast, &mut fast_pointers);
            }
            let mut replay = before;
            for _ in 0..replay.below(4) {
                random_action(&mut replay, &mut slow, &mut slow_pointers);
            }
            assert_eq!(replay.0, random.0);

            // Mostly short stretches, sometimes long ones that cross many
            // events, rarely one longer than a full count of 65536.
            let ticks = match random.below(20) {
                0 => random.below(70_000) as u32,
                1..=4 => random.below(3000) as u32,
                _ => random.below(60) as u32,
            };
            fast.advance(ticks);
            for _ in 0..ticks {
                slow.tick();
            }
            assert_eq!(fast, slow, "seed {seed}, step {step}, {ticks} ticks");
            assert_eq!(fast_pointers, slow_pointers);
        }
    }
}

/// `ticks_until_event` never promises more quiet ticks than there are: over
/// the ticks before the announced one, nothing that can be observed from
/// outside changes.
#[test]
fn ticks_until_event_is_a_safe_bound() {
    let mut random = Random(0x0BAD_5EED_0BAD_5EED);
    let mut paula = Paula::new();
    let mut pointers = AudioPointers::new();
    for _ in 0..6000 {
        for _ in 0..random.below(3) {
            random_action(&mut random, &mut paula, &mut pointers);
        }
        let quiet = paula.ticks_until_event().min(2000) - 1;
        let observe = |paula: &Paula| {
            (
                paula.read_register(reg::INTREQR),
                paula.read_register(reg::SERDATR),
                paula.audio_output(),
                paula.serial_txd(),
                paula.ipl(),
                [0, 1, 2, 3].map(|channel| paula.audio_state(channel)),
            )
        };
        let before = observe(&paula);
        for _ in 0..quiet {
            paula.tick();
            assert_eq!(observe(&paula), before);
        }
        // No DMA request appears during the quiet ticks either.
        let mut probe = paula.clone();
        let mut reference = paula.clone();
        for _ in 0..quiet {
            reference.tick();
        }
        probe.advance(quiet);
        assert_eq!(probe, reference);
        paula.tick();
    }
}

/// The integrated output is the same whether time passes tick by tick or in
/// long steps.
#[test]
fn output_sum_is_the_same_for_tick_and_advance() {
    let mut fast = Paula::new();
    for (channel, period) in [(0u16, 124u16), (1, 201), (2, 333), (3, 65535)] {
        let base = channel * reg::AUD_STRIDE;
        fast.write_register(reg::AUD0PER + base, period);
        fast.write_register(reg::AUD0VOL + base, 20 + channel * 10);
        fast.write_register(reg::AUD0DAT + base, 0x7F81 ^ (channel * 0x1111));
    }
    fast.write_register(reg::INTREQ, 0x7FFF);
    let mut slow = fast.clone();
    for interval in [1u32, 80, 443, 1000, 5000] {
        for _ in 0..5 {
            fast.advance(interval);
            for _ in 0..interval {
                slow.tick();
            }
            let sum = fast.take_audio_sum();
            assert_eq!(sum, slow.take_audio_sum());
            assert_eq!(sum.ticks, u64::from(interval));
            // Keep the channels running.
            fast.write_register(reg::INTREQ, 0x0780);
            slow.write_register(reg::INTREQ, 0x0780);
        }
    }
}
