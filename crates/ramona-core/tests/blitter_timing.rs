//! The order and number of bus cycles, against AHRM chapter 6: Table 6-2,
//! "Typical Blitter Cycle Sequence", and the section "Blitter Speed".

#[path = "blitter_common/mod.rs"]
mod common;

use common::{AreaBlit, Fill, Ram, trace};
use ramona_core::blitter::{
    Blitter, BlitterCycle, Channel, ChipSet, NextCycle, OCS_POINTER_MASK, area_blit_cycles,
    area_cycles_per_word, register,
};

const A_BASE: u32 = 0x1000;
const B_BASE: u32 = 0x2000;
const C_BASE: u32 = 0x3000;
const D_BASE: u32 = 0x4000;

fn blit_of(use_code: u8, words: u16) -> AreaBlit {
    AreaBlit {
        use_a: use_code & 8 != 0,
        use_b: use_code & 4 != 0,
        use_c: use_code & 2 != 0,
        use_d: use_code & 1 != 0,
        a_pointer: A_BASE,
        b_pointer: B_BASE,
        c_pointer: C_BASE,
        d_pointer: D_BASE,
        width_field: words,
        ..AreaBlit::default()
    }
}

/// Writes a cycle the way Table 6-2 does: the channel and the number of the
/// word (taken from the address), or a dash.
fn name(cycle: BlitterCycle) -> String {
    match cycle {
        BlitterCycle::Idle => "idle".to_string(),
        BlitterCycle::Internal => "-".to_string(),
        BlitterCycle::Read {
            channel, address, ..
        } => {
            let (letter, base) = match channel {
                Channel::A => ('A', A_BASE),
                Channel::B => ('B', B_BASE),
                Channel::C => ('C', C_BASE),
                Channel::D => unreachable!("D is never read"),
            };
            format!("{letter}{}", (address - base) / 2)
        }
        BlitterCycle::Write { address, .. } => format!("D{}", (address - D_BASE) / 2),
    }
}

fn sequence_of(blit: &AreaBlit) -> String {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    blit.start(&mut blitter);
    let names: Vec<String> = trace(&mut blitter, &mut ram)
        .into_iter()
        .map(name)
        .collect();
    names.join(" ")
}

/// Table 6-2, row by row, for the USE codes 0 to 15: a blit of three words,
/// without fill.
const TABLE_6_2: [&str; 16] = [
    // 0. The manual prints four dashes here; see the test below.
    "- - - - -",
    "D0 - D1 - D2",
    "C0 - C1 - C2",
    "C0 - - C1 D0 - C2 D1 - D2",
    "B0 - - B1 - - B2",
    "B0 - - B1 D0 - B2 D1 - D2",
    "B0 C0 - B1 C1 - B2 C2",
    "B0 C0 - - B1 C1 D0 - B2 C2 D1 - D2",
    "A0 - A1 - A2",
    "A0 - A1 D0 A2 D1 - D2",
    "A0 C0 A1 C1 A2 C2",
    "A0 C0 - A1 C1 D0 A2 C2 D1 - D2",
    "A0 B0 - A1 B1 - A2 B2",
    "A0 B0 - A1 B1 D0 A2 B2 D1 - D2",
    "A0 B0 C0 A1 B1 C1 A2 B2 C2",
    "A0 B0 C0 - A1 B1 C1 D0 A2 B2 C2 D1 D2",
];

#[test]
fn cycle_sequences_of_table_6_2() {
    for use_code in 1..16u8 {
        assert_eq!(
            sequence_of(&blit_of(use_code, 3)),
            TABLE_6_2[usize::from(use_code)],
            "USE code {use_code:X}"
        );
    }
}

#[test]
fn chosen_behaviour_a_blit_without_channels_takes_two_cycles_per_word() {
    // Table 6-2 prints "- - - -" for USE code 0 and three words. No regular
    // period gives four cycles for three words. The blitter under test
    // (marked UNDOCUMENTED there) takes the minimum period of "Blitter
    // Speed", two bus cycles, and ends the blit with the first cycle of the
    // last word, as it ends every other blit with the last cycle that the
    // table shows: five cycles.
    assert_eq!(sequence_of(&blit_of(0, 3)), TABLE_6_2[0]);
    assert_eq!(sequence_of(&blit_of(0, 1)), "-");
}

#[test]
fn the_sequence_is_the_same_in_descending_mode_and_over_several_rows() {
    // Rows follow each other without a gap: the time of a blit is "n * H *
    // W" ("Blitter Speed").
    for use_code in 0..16u8 {
        let one_row = sequence_of(&blit_of(use_code, 6));
        let rows = AreaBlit {
            width_field: 2,
            height_field: 3,
            ..blit_of(use_code, 6)
        };
        assert_eq!(sequence_of(&rows), one_row, "USE code {use_code:X}");

        let plain: Vec<bool> = cycles_of(&blit_of(use_code, 6));
        let descending = AreaBlit {
            descending: true,
            a_pointer: A_BASE + 10,
            b_pointer: B_BASE + 10,
            c_pointer: C_BASE + 10,
            d_pointer: D_BASE + 10,
            ..blit_of(use_code, 6)
        };
        assert_eq!(cycles_of(&descending), plain, "USE code {use_code:X}");
    }
}

/// For every cycle of a blit, whether it used the bus.
fn cycles_of(blit: &AreaBlit) -> Vec<bool> {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    blit.start(&mut blitter);
    trace(&mut blitter, &mut ram)
        .into_iter()
        .map(BlitterCycle::used_bus)
        .collect()
}

#[test]
fn cycles_per_word_follow_the_rules_of_blitter_speed() {
    // "The minimum blitter cycle is four ticks; the maximum is eight ticks.
    // Use of the A register is always free. Use of the B register always
    // adds two ticks to the blitter cycle. Use of either C or D is free, but
    // use of both adds another two ticks." A bus cycle is two ticks of the
    // 7.16 MHz clock (a "color clock" of about 280 ns).
    for use_code in 0..16u8 {
        let b = use_code & 4 != 0;
        let c_and_d = use_code & 3 == 3;
        let ticks = 4 + 2 * u32::from(b) + 2 * u32::from(c_and_d);
        assert_eq!(
            area_cycles_per_word(use_code),
            ticks / 2,
            "USE code {use_code:X}"
        );
        // Every further word makes the blit longer by exactly that much.
        let mut previous = cycles_of(&blit_of(use_code, 1)).len() as u32;
        assert_eq!(previous, area_blit_cycles(use_code, 1));
        for words in 2..=12u16 {
            let cycles = cycles_of(&blit_of(use_code, words)).len() as u32;
            assert_eq!(
                cycles - previous,
                ticks / 2,
                "USE code {use_code:X}, {words} words"
            );
            assert_eq!(cycles, area_blit_cycles(use_code, u32::from(words)));
            previous = cycles;
        }
    }
}

#[test]
fn the_examples_of_blitter_speed() {
    // "Thus, a copy cycle, using A and D, takes four clock ticks per cycle;
    // a copy cycle using B and D takes six ticks per cycle, and a
    // generalized bit copy using B, C, and D takes eight ticks per cycle."
    assert_eq!(area_cycles_per_word(0b1001), 2);
    assert_eq!(area_cycles_per_word(0b0101), 3);
    assert_eq!(area_cycles_per_word(0b0111), 4);

    // "To copy one bitplane of a 320 by 200 screen to another bitplane, we
    // might choose to use the A and D channels. This would require four
    // ticks per blitter cycle, for a total of 4 * 200 * 20" ticks, which is
    // 8000 bus cycles. Table 6-2 shows two cycles more, in which the last
    // word is written; the formula of the manual leaves them out.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x0000,
        d_pointer: 0x4000,
        width_field: 20,
        height_field: 200,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    assert_eq!(blitter.run_to_completion(&mut ram), 2 * 200 * 20 + 2);
}

#[test]
fn the_first_result_is_written_after_the_second_set_of_sources_is_fetched() {
    // "What all this means is that the first two sets of sources are fetched
    // before the first destination is written." True of every row of Table
    // 6-2 that has a source and D.
    for use_code in (3..16u8).step_by(2) {
        let sequence = sequence_of(&blit_of(use_code, 3));
        let position = |name: &str| {
            sequence
                .split(' ')
                .position(|cycle| cycle == name)
                .unwrap_or_else(|| panic!("no {name} in {sequence}"))
        };
        for (letter, bit) in [("A", 8), ("B", 4), ("C", 2)] {
            if use_code & bit != 0 {
                assert!(position(&format!("{letter}1")) < position("D0"));
                assert!(position("D0") < position(&format!("{letter}2")));
            }
        }
    }
}

#[test]
fn chosen_behaviour_fill_does_not_change_the_sequence() {
    // Table 6-2 is for blits without fill, and the manual says nothing
    // about the cycles of a blit with fill (marked UNDOCUMENTED in the
    // blitter): the same sequence is used.
    for use_code in 0..16u8 {
        let plain = AreaBlit {
            descending: true,
            ..blit_of(use_code, 5)
        };
        let filled = AreaBlit {
            fill: Fill::Exclusive,
            ..plain.clone()
        };
        assert_eq!(cycles_of(&filled), cycles_of(&plain));
    }
}

#[test]
fn next_cycle_announces_every_cycle() {
    for use_code in 0..16u8 {
        let mut blitter = Blitter::new(ChipSet::Ocs);
        let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
        assert_eq!(blitter.next_cycle(), NextCycle::Idle);
        blit_of(use_code, 4).start(&mut blitter);
        while blitter.is_running() {
            let announced = blitter.next_cycle();
            let done = blitter.step(&mut ram);
            let expected = match done {
                BlitterCycle::Idle => NextCycle::Idle,
                BlitterCycle::Internal => NextCycle::Internal,
                BlitterCycle::Read { channel, .. } => NextCycle::Read(channel),
                BlitterCycle::Write { .. } => NextCycle::Write,
            };
            assert_eq!(announced, expected, "USE code {use_code:X}");
        }
        assert_eq!(blitter.next_cycle(), NextCycle::Idle);
        assert!(!blitter.next_cycle_needs_bus());
        assert_eq!(blitter.step(&mut ram), BlitterCycle::Idle);
    }
}

#[test]
fn a_withheld_cycle_changes_nothing() {
    // The scheduler may keep the blitter waiting for any number of bus
    // cycles; the blit then simply continues later. Looking at the next
    // cycle does not change anything either.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    ram.load(A_BASE, &[1, 2, 3]);
    blit_of(0b1001, 3).start(&mut blitter);
    blitter.step(&mut ram);
    blitter.step(&mut ram);
    let snapshot = blitter.clone();
    for _ in 0..100 {
        let _ = blitter.next_cycle();
        let _ = blitter.next_cycle_needs_bus();
        let _ = blitter.busy();
    }
    assert_eq!(blitter, snapshot);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(D_BASE, 3), [1, 2, 3]);
}

#[test]
fn busy_and_interrupt_follow_the_last_cycle() {
    // "Blitter Done Flag": "This flag is set when a blit is in progress."
    // "Interrupt Flag": "set whenever a blit finishes". The cycle is not
    // given (marked UNDOCUMENTED in the blitter): both change at the end of
    // the last cycle of the blit.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    assert!(!blitter.busy());
    blit_of(0b1001, 3).start(&mut blitter);
    // A0 - A1 D0 A2 D1 - D2
    for cycle in 0..8 {
        assert!(blitter.busy(), "cycle {cycle}");
        assert!(blitter.is_running());
        assert!(!blitter.interrupt_pending());
        assert_eq!(blitter.dmaconr_bits() & 0x4000, 0x4000);
        blitter.step(&mut ram);
    }
    assert!(!blitter.busy());
    assert!(!blitter.is_running());
    assert!(blitter.interrupt_pending());
    assert!(blitter.take_interrupt());
    assert!(!blitter.interrupt_pending());
    assert!(!blitter.take_interrupt());
}

#[test]
fn the_first_agnus_sets_busy_with_the_first_cycle() {
    // "If a blit has just been started but has been locked out of memory
    // access because of, for instance, display fetches, this bit may not yet
    // be set." "Starting with the Fat Agnus the blitter busy bit has been
    // 'fixed' to be set as soon as you write to BLTSIZE".
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4000, OCS_POINTER_MASK);
    blitter.set_busy_delayed(true);
    blit_of(0b1001, 2).start(&mut blitter);
    assert!(blitter.is_running());
    assert!(!blitter.busy());
    assert_eq!(blitter.dmaconr_bits() & 0x4000, 0);
    blitter.step(&mut ram);
    assert!(blitter.busy());
    blitter.run_to_completion(&mut ram);
    assert!(!blitter.busy());
    // The next blit starts with the flag off again.
    blitter.write_register(register::BLTSIZE, 0x0041);
    assert!(!blitter.busy());
}
