//! The sound: a waveform played by Paula's DMA comes out of the machine as
//! samples of the right period, amplitude and side.

mod common;
mod machine_common;

use ramona_core::machine::Machine;
use ramona_core::paula::AudioState;

use common::Ea;
use common::asm::{jmp, lea};
use machine_common::{Asm, CIAA, a500_with, poke_words, reg, run_to};

/// Colour clocks per second of a PAL machine.
const CCK_HZ: u64 = 3_546_895;

/// A machine that plays a square wave of 16 samples (8 high, 8 low) on
/// audio channel `channel` at `period` colour clocks per sample and full
/// volume.
fn square_wave(channel: u16, period: u16) -> Machine {
    square_wave_at(channel, period, 64)
}

/// The same at volume `volume` (0 to 64).
fn square_wave_at(channel: u16, period: u16, volume: u16) -> Machine {
    let base = 0x10 * channel;
    let mut asm = Asm::new();
    asm.boot();
    asm.custom_l(reg::AUD0LCH + base, 0x3000);
    asm.custom(reg::AUD0LEN + base, 8);
    asm.custom(reg::AUD0PER + base, period);
    asm.custom(reg::AUD0VOL + base, volume);
    asm.custom(reg::DMACON, 0x8200 | 1 << channel);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    poke_words(
        &mut machine,
        0x3000,
        &[
            0x7F7F, 0x7F7F, 0x7F7F, 0x7F7F, 0x8080, 0x8080, 0x8080, 0x8080,
        ],
    );
    run_to(&mut machine, end, 100_000);
    machine
}

/// Runs `frames` fields and returns the samples of the left and of the
/// right side, taking them out of the machine after every field as a host
/// does.
fn record(machine: &mut Machine, frames: usize) -> (Vec<i16>, Vec<i16>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for _ in 0..frames {
        machine.run_frame();
        let (pairs, _) = machine.audio_samples().as_chunks::<2>();
        for pair in pairs {
            left.push(pair[0]);
            right.push(pair[1]);
        }
        machine.clear_audio();
    }
    assert_eq!(machine.audio_samples_dropped(), 0);
    (left, right)
}

/// The indices at which a signal goes from negative to not negative.
fn rising_edges(signal: &[i16]) -> Vec<usize> {
    (1..signal.len())
        .filter(|&i| signal[i - 1] < 0 && signal[i] >= 0)
        .collect()
}

#[test]
fn a_square_wave_on_channel_0_has_its_period_and_amplitude_on_the_right() {
    let period = 200u16;
    let mut machine = square_wave(0, period);
    assert_eq!(machine.audio_rate(), 48_000);
    record(&mut machine, 2); // let the channel start
    let (left, right) = record(&mut machine, 25);
    // "Channels 0 and 3 are connected to the right-side output jack" (HRM
    // chapter 5).
    assert!(
        left.iter().all(|&sample| sample == 0),
        "the left side is silent"
    );
    // One period of the wave is 16 samples of 200 colour clocks: 1108.4 Hz,
    // 43.3 output samples.
    let wave_ccks = 16.0 * f64::from(period);
    let expected = wave_ccks * 48_000.0 / CCK_HZ as f64;
    let edges = rising_edges(&right);
    assert!(edges.len() > 500, "{}", edges.len());
    for pair in edges.windows(2) {
        let distance = (pair[1] - pair[0]) as f64;
        assert!(
            (distance - expected).abs() <= 1.0,
            "a period of {distance} samples"
        );
    }
    let mean = (edges[edges.len() - 1] - edges[0]) as f64 / (edges.len() - 1) as f64;
    assert!(
        (mean - expected).abs() < 0.01,
        "mean period {mean}, expected {expected}"
    );
    // Amplitude: 127 and -128 at volume 64 are 8128 and -8192 of Paula's
    // range, which is doubled into the 16 bits of a sample.
    assert_eq!(right.iter().copied().max(), Some(16_256));
    assert_eq!(right.iter().copied().min(), Some(-16_384));
    // A sample is one of the two levels unless an edge of the wave falls
    // into it: that is one sample in 21.
    let between = right
        .iter()
        .filter(|&&sample| sample != 16_256 && sample != -16_384)
        .count();
    assert!(between * 15 < right.len(), "{between} of {}", right.len());
    // Half the time high, half the time low.
    let high = right.iter().filter(|&&sample| sample > 0).count() as f64;
    assert!((high / right.len() as f64 - 0.5).abs() < 0.02);
}

#[test]
fn the_channels_are_on_their_sides() {
    for (channel, on_the_left) in [(0, false), (1, true), (2, true), (3, false)] {
        let mut machine = square_wave(channel, 300);
        record(&mut machine, 2);
        let (left, right) = record(&mut machine, 3);
        let (loud, silent) = if on_the_left {
            (left, right)
        } else {
            (right, left)
        };
        assert!(
            silent.iter().all(|&sample| sample == 0),
            "channel {channel}"
        );
        assert_eq!(
            loud.iter().copied().max(),
            Some(16_256),
            "channel {channel}"
        );
        assert_eq!(
            loud.iter().copied().min(),
            Some(-16_384),
            "channel {channel}"
        );
    }
}

#[test]
fn the_period_register_sets_the_pitch() {
    for period in [124u16, 428, 1000] {
        let mut machine = square_wave(0, period);
        record(&mut machine, 2);
        let (_, right) = record(&mut machine, 20);
        let edges = rising_edges(&right);
        let mean = (edges[edges.len() - 1] - edges[0]) as f64 / (edges.len() - 1) as f64;
        let expected = 16.0 * f64::from(period) * 48_000.0 / CCK_HZ as f64;
        assert!(
            (mean - expected).abs() < 0.02 * expected.sqrt(),
            "{period}: {mean} {expected}"
        );
        for pair in edges.windows(2) {
            let distance = (pair[1] - pair[0]) as f64;
            assert!((distance - expected).abs() <= 1.0, "{period}: {distance}");
        }
    }
}

#[test]
fn the_volume_register_scales_the_output() {
    for volume in [0i16, 1, 16, 63, 64] {
        let mut machine = square_wave_at(0, 200, volume as u16);
        record(&mut machine, 2);
        let (_, right) = record(&mut machine, 3);
        assert_eq!(right.iter().copied().max(), Some(127 * volume * 2));
        assert_eq!(right.iter().copied().min(), Some(-128 * volume * 2));
    }
}

#[test]
fn the_sample_count_follows_the_clock_without_drift() {
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    let mut total = 0u64;
    for _ in 0..150 {
        machine.run_frame();
        assert_eq!(machine.audio_samples().len() % 2, 0);
        // A field is 70,824 colour clocks: 958 or 959 samples.
        let samples = machine.audio_samples().len() / 2;
        assert!((957..=960).contains(&samples), "{samples}");
        total += samples as u64;
        machine.clear_audio();
        // Exactly the whole samples that fit into the time so far.
        assert_eq!(total, machine.colour_clocks() * 48_000 / CCK_HZ);
    }
    assert_eq!(machine.audio_samples_dropped(), 0);
    // Silence is zero.
    machine.run_frame();
    assert!(machine.audio_samples().iter().all(|&sample| sample == 0));
}

#[test]
fn the_buffer_holds_one_second_and_drops_the_rest() {
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    for _ in 0..60 {
        machine.run_frame();
    }
    assert_eq!(machine.audio_samples().len(), 2 * 48_000);
    let made = machine.colour_clocks() * 48_000 / CCK_HZ;
    assert_eq!(machine.audio_samples_dropped(), made - 48_000);
    machine.clear_audio();
    assert!(machine.audio_samples().is_empty());
    machine.run_frame();
    assert!(machine.audio_samples().len() >= 2 * 957);
}

#[test]
fn another_sample_rate_gives_that_many_samples() {
    let mut asm = Asm::new();
    asm.halt();
    let mut config = ramona_core::machine::MachineConfig::a500();
    config.audio_rate = 44_100;
    let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
    assert_eq!(machine.audio_rate(), 44_100);
    let mut total = 0u64;
    for _ in 0..50 {
        machine.run_frame();
        total += machine.audio_samples().len() as u64 / 2;
        machine.clear_audio();
    }
    assert_eq!(total, machine.colour_clocks() * 44_100 / CCK_HZ);
}

#[test]
fn the_filter_bit_follows_the_power_light() {
    let mut asm = Asm::new();
    let dim = asm.here();
    asm.write_b(0x03, CIAA + 0x200);
    asm.write_b(0x01, CIAA); // LED line low: bright
    let bright = asm.here();
    asm.write_b(0x03, CIAA); // high: dim
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, dim, 10);
    assert!(!machine.power_led() && !machine.audio_filter());
    run_to(&mut machine, bright, 10);
    assert!(machine.power_led() && machine.audio_filter());
    run_to(&mut machine, end, 10);
    assert!(!machine.power_led() && !machine.audio_filter());
}

/// A note that starts after another one begins with its own first word,
/// wherever in the raster line the DMA of the old note was switched off.
#[test]
fn a_new_note_begins_with_its_own_waveform() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom_l(reg::AUD0LCH, 0x3000);
    asm.custom(reg::AUD0LEN, 32);
    asm.custom(reg::AUD0PER, 150);
    asm.custom(reg::AUD0VOL, 64);
    asm.custom(reg::DMACON, 0x8201);
    // Two loops that the host ends by changing the address register.
    asm.put(lea(Ea::PcDisp(2), 0));
    let playing = asm.here();
    asm.put(jmp(Ea::Ind(0)));
    let off = asm.here();
    asm.custom(reg::DMACON, 0x0001);
    asm.put(lea(Ea::PcDisp(2), 0));
    let silent = asm.here();
    asm.put(jmp(Ea::Ind(0)));
    let on = asm.here();
    asm.custom_l(reg::AUD0LCH, 0x4000);
    asm.custom(reg::DMACON, 0x8201);
    asm.halt();
    let mut machine = a500_with(&asm);
    // The old waveform has the samples 1 to 64, the new one only -1.
    let old: Vec<u16> = (0..32).map(|n| (2 * n + 1) << 8 | (2 * n + 2)).collect();
    poke_words(&mut machine, 0x3000, &old);
    poke_words(&mut machine, 0x4000, &[0xFFFF; 32]);
    run_to(&mut machine, playing, 100_000);
    machine.run_frame();
    for trial in 0..600 {
        machine.step_instruction();
        let mut machine = machine.clone();
        let beam = machine.beam();
        machine.cpu_mut().set_a(0, off);
        run_to(&mut machine, silent, 10);
        // The channel goes idle at the end of a word: the interrupt request
        // of the old waveform is still there.
        machine.run_clocks(2 * 2000);
        assert_eq!(machine.paula().audio_state(0), AudioState::Idle);
        let last = machine.paula().audio_sample(0);
        machine.cpu_mut().set_a(0, on);
        for _ in 0..200 {
            machine.step_instruction();
            let sample = machine.paula().audio_sample(0);
            assert!(
                sample == last || sample == -1,
                "trial {trial}, off at {beam:?}: {sample} after {last}"
            );
        }
        assert_eq!(machine.paula().audio_sample(0), -1);
    }
}
