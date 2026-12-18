//! The register interface, the differences of the Enhanced Chip Set, and
//! robustness against any sequence of register writes.
//!
//! Sources: AHRM appendix A (registers), appendix B (their order) and
//! appendix C (Enhanced Chip Set).

#[path = "blitter_common/mod.rs"]
mod common;

use common::{AreaBlit, Ram, Rng, write_pointer};
use ramona_core::blitter::{
    Blitter, BlitterCycle, Channel, ChipSet, ECS_POINTER_MASK, OCS_POINTER_MASK, register,
};

#[test]
fn register_offsets() {
    // The offsets appendix A prints with the descriptions.
    assert_eq!(register::BLTCON0, 0x040);
    assert_eq!(register::BLTCON1, 0x042);
    assert_eq!(register::BLTAFWM, 0x044);
    assert_eq!(register::BLTALWM, 0x046);
    assert_eq!(register::BLTAPTH, 0x050);
    assert_eq!(register::BLTAPTL, 0x052);
    assert_eq!(register::BLTSIZE, 0x058);
    assert_eq!(register::BLTCON0L, 0x05A);
    assert_eq!(register::BLTSIZV, 0x05C);
    assert_eq!(register::BLTSIZH, 0x05E);
    assert_eq!(register::BLTAMOD, 0x064);
    assert_eq!(register::BLTADAT, 0x074);
    // The others by their place in the list of appendix B, which runs
    // BLTCPTH, BLTCPTL, BLTBPTH, BLTBPTL, BLTAPTH, BLTAPTL, BLTDPTH,
    // BLTDPTL, BLTSIZE, ..., BLTCMOD, BLTBMOD, BLTAMOD, BLTDMOD, ...,
    // BLTCDAT, BLTBDAT, BLTADAT.
    assert_eq!(
        [
            register::BLTCPTH,
            register::BLTCPTL,
            register::BLTBPTH,
            register::BLTBPTL
        ],
        [0x048, 0x04A, 0x04C, 0x04E]
    );
    assert_eq!([register::BLTDPTH, register::BLTDPTL], [0x054, 0x056]);
    assert_eq!(
        [register::BLTCMOD, register::BLTBMOD, register::BLTDMOD],
        [0x060, 0x062, 0x066]
    );
    assert_eq!([register::BLTCDAT, register::BLTBDAT], [0x070, 0x072]);
}

#[test]
fn registers_keep_what_is_written() {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    assert!(blitter.write_register(register::BLTCON0, 0x1234));
    assert!(blitter.write_register(register::BLTCON1, 0x5678));
    assert!(blitter.write_register(register::BLTAFWM, 0x9ABC));
    assert!(blitter.write_register(register::BLTALWM, 0xDEF0));
    assert!(blitter.write_register(register::BLTAMOD, 0x0A0A));
    assert!(blitter.write_register(register::BLTBMOD, 0x0B0B));
    assert!(blitter.write_register(register::BLTCMOD, 0x0C0C));
    assert!(blitter.write_register(register::BLTDMOD, 0x0D0D));
    assert!(blitter.write_register(register::BLTADAT, 0xAAAA));
    assert!(blitter.write_register(register::BLTBDAT, 0xBBBB));
    assert!(blitter.write_register(register::BLTCDAT, 0xCCCC));
    assert_eq!(blitter.control0(), 0x1234);
    assert_eq!(blitter.control1(), 0x5678);
    assert_eq!(blitter.first_word_mask(), 0x9ABC);
    assert_eq!(blitter.last_word_mask(), 0xDEF0);
    assert_eq!(blitter.modulo(Channel::A), 0x0A0A);
    assert_eq!(blitter.modulo(Channel::B), 0x0B0B);
    assert_eq!(blitter.modulo(Channel::C), 0x0C0C);
    assert_eq!(blitter.modulo(Channel::D), 0x0D0D);
    assert_eq!(blitter.data(Channel::A), 0xAAAA);
    assert_eq!(blitter.data(Channel::B), 0xBBBB);
    assert_eq!(blitter.data(Channel::C), 0xCCCC);
    assert!(!blitter.is_running(), "only BLTSIZE starts a blit");
}

#[test]
fn offsets_that_are_not_blitter_registers_are_refused() {
    for chip_set in [ChipSet::Ocs, ChipSet::Ecs] {
        let mut blitter = Blitter::new(chip_set);
        let untouched = blitter.clone();
        // BLTDDAT ($000, "a dummy address"), the neighbours of the block,
        // the gap between the modulo and the data registers, odd offsets.
        for offset in [
            0x000, 0x002, 0x03E, 0x068, 0x06A, 0x06C, 0x06E, 0x076, 0x07E, 0x041, 0x059, 0x100,
        ] {
            assert!(!blitter.write_register(offset, 0xFFFF), "{offset:#05x}");
        }
        assert_eq!(blitter, untouched);
    }
}

#[test]
fn pointers_are_two_words_and_have_as_many_bits_as_the_chip_set_gives_them() {
    // "The pointer registers should be written with an address in bytes.
    // Because the blitter works only on words, the least significant bit of
    // the address is ignored. [...] On machines with 512 KB of Chip memory,
    // the most significant 13 bits are ignored."
    let channels = [
        (Channel::A, register::BLTAPTH),
        (Channel::B, register::BLTBPTH),
        (Channel::C, register::BLTCPTH),
        (Channel::D, register::BLTDPTH),
    ];
    let mut blitter = Blitter::new(ChipSet::Ocs);
    assert_eq!(blitter.pointer_mask(), OCS_POINTER_MASK);
    assert_eq!(OCS_POINTER_MASK, 0x0007_FFFE);
    for (channel, high) in channels {
        blitter.write_register(high, 0x0005);
        blitter.write_register(high + 2, 0x4320);
        assert_eq!(blitter.pointer(channel), 0x0005_4320);
        // The low word alone leaves the high word.
        blitter.write_register(high + 2, 0x0102);
        assert_eq!(blitter.pointer(channel), 0x0005_0102);
        blitter.write_register(high, 0x0001);
        assert_eq!(blitter.pointer(channel), 0x0001_0102);
        write_pointer(&mut blitter, high, 0xFFFF_FFFF);
        assert_eq!(blitter.pointer(channel), 0x0007_FFFE);
    }

    // Appendix C: "Blitter pointer to x (high 5 bits, was 3 bits)".
    let mut blitter = Blitter::new(ChipSet::Ecs);
    assert_eq!(blitter.pointer_mask(), ECS_POINTER_MASK);
    for (channel, high) in channels {
        write_pointer(&mut blitter, high, 0xFFFF_FFFF);
        assert_eq!(blitter.pointer(channel), 0x001F_FFFE);
    }

    // "On machines with more Chip memory, fewer bits will be ignored."
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, 0x000F_FFFF);
    assert_eq!(blitter.pointer_mask(), 0x000F_FFFE);
    write_pointer(&mut blitter, register::BLTAPTH, 0xFFFF_FFFF);
    assert_eq!(blitter.pointer(Channel::A), 0x000F_FFFE);
}

#[test]
fn pointers_wrap_within_their_bits() {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x4_0000, OCS_POINTER_MASK);
    ram.poke(0x7_FFFE, 0x1111);
    ram.poke(0x0_0000, 0x2222);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x7_FFFE,
        d_pointer: 0x1000,
        width_field: 2,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x1000, 2), [0x1111, 0x2222]);
    assert_eq!(blitter.pointer(Channel::A), 0x0_0002);
}

/// Starts a blit that sets words to ones through D and returns how many
/// words were written.
fn words_written(blitter: &mut Blitter, start: impl FnOnce(&mut Blitter)) -> usize {
    let mut ram = Ram::new(0x1_0000, blitter.pointer_mask());
    blitter.write_register(register::BLTCON0, 0x01FF);
    blitter.write_register(register::BLTCON1, 0);
    blitter.write_register(register::BLTDMOD, 0);
    write_pointer(blitter, register::BLTDPTH, 0);
    start(blitter);
    blitter.run_to_completion(&mut ram);
    ram.writes.len()
}

#[test]
fn bltsize_holds_height_and_width() {
    // Appendix A, BLTSIZE: bits 15-6 are the height, bits 5-0 the width.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut count = |value: u16| {
        words_written(&mut blitter, |blitter| {
            blitter.write_register(register::BLTSIZE, value);
        })
    };
    assert_eq!(count((1 << 6) | 1), 1);
    assert_eq!(count((3 << 6) | 5), 15);
    assert_eq!(count((1023 << 6) | 63), 1023 * 63);
    // Zero stands for 64 words and for 1024 rows.
    assert_eq!(count(2 << 6), 2 * 64); // width field 0
    assert_eq!(count(3), 1024 * 3); // height field 0
    assert_eq!(count(0), 1024 * 64);
}

#[test]
fn the_original_chip_set_has_no_ecs_registers() {
    let mut blitter = Blitter::new(ChipSet::Ocs);
    blitter.write_register(register::BLTCON0, 0x09F0);
    let before = blitter.clone();
    assert!(!blitter.write_register(register::BLTCON0L, 0x00AA));
    assert!(!blitter.write_register(register::BLTSIZV, 5));
    assert!(!blitter.write_register(register::BLTSIZH, 5));
    assert_eq!(blitter, before);
    assert!(!blitter.is_running());
}

#[test]
fn ecs_big_blits_start_with_bltsizh() {
    // Appendix C, "Big Blits": "BLTSIZV should be written first, followed
    // by BLTSIZH, which starts the blitter."
    let mut blitter = Blitter::new(ChipSet::Ecs);
    assert!(blitter.write_register(register::BLTSIZV, 3));
    assert!(!blitter.is_running());
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZV, 3);
        blitter.write_register(register::BLTSIZH, 100);
        assert!(blitter.is_running());
    });
    assert_eq!(written, 300);

    // Eleven bits of width, fifteen bits of height; the bits above are not
    // part of the fields.
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZV, 0x8002);
        blitter.write_register(register::BLTSIZH, 0xF800 | 1500);
    });
    assert_eq!(written, 3000);

    // "11 bit width = 32768 pixels max", "15 bit height = 32768 lines max":
    // zero stands for 2048 words and for 32768 lines.
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZV, 1);
        blitter.write_register(register::BLTSIZH, 0);
    });
    assert_eq!(written, 2048);
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZV, 0);
        blitter.write_register(register::BLTSIZH, 1);
    });
    assert_eq!(written, 32768);
}

#[test]
fn ecs_keeps_the_old_bltsize() {
    // "The original commands are retained for compatibility."
    let mut blitter = Blitter::new(ChipSet::Ecs);
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZV, 9);
        blitter.write_register(register::BLTSIZE, (2 << 6) | 3);
    });
    assert_eq!(written, 6);
    let written = words_written(&mut blitter, |blitter| {
        blitter.write_register(register::BLTSIZE, 0);
    });
    assert_eq!(written, 64 * 1024);
}

#[test]
fn ecs_bltcon0l_writes_the_low_byte_of_bltcon0() {
    // "The BLTCON0L register writes the low bits of BLTCON0, thereby
    // expediting the set up of some blits [...] since the upper bits are
    // often the same."
    let mut blitter = Blitter::new(ChipSet::Ecs);
    blitter.write_register(register::BLTCON0, 0x59F0);
    assert!(blitter.write_register(register::BLTCON0L, 0xFFCA));
    assert_eq!(blitter.control0(), 0x59CA);
}

#[test]
fn ecs_doff_holds_back_the_output() {
    // Appendix C: "Bit 7 (DOFF) of the BLTCON1 register, when set, disables
    // the output of the Blitter hardware on channel D. This allows inputs to
    // channels A, B and C and certain address modification if necessary,
    // without the Blitter outputting over channel D."
    let setup = |blitter: &mut Blitter, ram: &mut Ram| {
        ram.load(0x100, &[0x00FF, 0xFF00]);
        let blit = AreaBlit {
            use_a: true,
            use_d: true,
            a_pointer: 0x100,
            d_pointer: 0x200,
            width_field: 2,
            ..AreaBlit::default()
        };
        blit.write_setup(blitter);
        blitter.write_register(register::BLTCON1, 0x0080);
        blitter.write_register(register::BLTSIZE, blit.bltsize());
    };

    let mut blitter = Blitter::new(ChipSet::Ecs);
    let mut ram = Ram::new(0x1000, ECS_POINTER_MASK);
    setup(&mut blitter, &mut ram);
    let mut cycles = Vec::new();
    while blitter.is_running() {
        assert!(!matches!(
            blitter.next_cycle(),
            ramona_core::blitter::NextCycle::Write
        ));
        cycles.push(blitter.step(&mut ram));
    }
    assert!(ram.writes.is_empty());
    assert_eq!(ram.reads, 2);
    assert_eq!(ram.dump(0x200, 2), [0, 0]);
    assert!(!blitter.zero(), "the result is still looked at");
    assert_eq!(blitter.pointer(Channel::A), 0x104);
    // Chosen (marked UNDOCUMENTED in the blitter): the cycles are those of
    // the blit with output, and the pointer of D moves as usual.
    assert_eq!(cycles.len(), 6);
    assert_eq!(blitter.pointer(Channel::D), 0x204);

    // The original chip set has no such bit.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    setup(&mut blitter, &mut ram);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 2), [0x00FF, 0xFF00]);
}

#[test]
fn chosen_behaviour_state_after_power_on() {
    // Not in the manual (marked UNDOCUMENTED in the blitter).
    let mut blitter = Blitter::new(ChipSet::Ocs);
    assert!(!blitter.busy());
    assert!(!blitter.is_running());
    assert!(!blitter.zero());
    assert_eq!(blitter.dmaconr_bits(), 0);
    assert!(!blitter.take_interrupt());
    assert_eq!(blitter.chip_set(), ChipSet::Ocs);
    let mut ram = Ram::new(0x100, OCS_POINTER_MASK);
    assert_eq!(blitter.step(&mut ram), BlitterCycle::Idle);
    assert_eq!(blitter.run_to_completion(&mut ram), 0);
    assert!(!blitter.take_interrupt());
}

#[test]
fn chosen_behaviour_writing_bltsize_during_a_blit_starts_anew() {
    // "When a blit is in progress, none of the blitter registers should be
    // written." What happens if one is, the manual does not say (marked
    // UNDOCUMENTED in the blitter): the old blit is dropped where it stands.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    ram.load(0x100, &[1, 2, 3, 4, 5, 6]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x100,
        d_pointer: 0x200,
        width_field: 4,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    // A0 - A1 D0 A2: three words fetched, one written.
    for _ in 0..5 {
        blitter.step(&mut ram);
    }
    blitter.write_register(register::BLTSIZE, (1 << 6) | 2);
    assert!(blitter.busy());
    assert!(!blitter.interrupt_pending());
    blitter.run_to_completion(&mut ram);
    // The new blit goes on from the pointers as they stood: A at the fourth
    // word, D at the second.
    assert_eq!(ram.dump(0x200, 4), [1, 4, 5, 0]);
    assert!(blitter.take_interrupt());
    assert!(!blitter.take_interrupt());
}

#[test]
fn chosen_behaviour_register_writes_during_a_blit_take_effect_at_once() {
    // See above; the registers are the ones the blit works with.
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1000, OCS_POINTER_MASK);
    ram.load(0x100, &[0x00FF, 0x00FF, 0x00FF]);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        a_pointer: 0x100,
        d_pointer: 0x200,
        width_field: 3,
        ..AreaBlit::default()
    };
    blit.start(&mut blitter);
    // A0 - A1 D0: the first word has been through the function generator,
    // the second is about to go.
    for _ in 0..3 {
        blitter.step(&mut ram);
    }
    blitter.write_register(register::BLTCON0, 0x090F); // D = not A
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(0x200, 3), [0x00FF, 0xFF00, 0xFF00]);
}

#[test]
fn no_sequence_of_register_writes_and_cycles_panics() {
    // Random writes to the whole block of registers (and a little beyond),
    // with random values, mixed with random numbers of cycles. Every blit
    // must still come to an end.
    let mut rng = Rng::new(0xF022);
    for round in 0..40 {
        let chip_set = if round % 2 == 0 {
            ChipSet::Ocs
        } else {
            ChipSet::Ecs
        };
        let mut blitter = Blitter::new(chip_set);
        if round % 3 == 0 {
            blitter.set_busy_delayed(true);
        }
        let mut ram = Ram::new(0x1000, blitter.pointer_mask());
        ram.randomize(&mut rng);
        for _ in 0..5000 {
            let offset = 0x03E + 2 * rng.below(0x1E) as u16;
            let mut value = rng.word();
            if rng.below(4) == 0 {
                // Small values, so that blits also finish between writes.
                value &= 0x01C7;
            }
            if chip_set == ChipSet::Ecs && offset == register::BLTSIZV {
                value &= 0x000F;
                value |= 1;
            }
            if chip_set == ChipSet::Ecs && offset == register::BLTSIZH {
                value = (value & 0x003F) | 1;
            }
            blitter.write_register(offset, value);
            for _ in 0..rng.below(60) {
                let announced = blitter.next_cycle();
                let done = blitter.step(&mut ram);
                assert_eq!(announced.needs_bus(), done.used_bus());
                assert_eq!(
                    blitter.dmaconr_bits() & 0x9FFF,
                    0,
                    "only BBUSY and BZERO are the blitter's"
                );
            }
            if rng.below(64) == 0 {
                blitter.take_interrupt();
            }
        }
        // A blit of the original chip set has at most 64 * 1024 words (or
        // 1024 pixels) of at most four cycles each, and two cycles more.
        let cycles = blitter.run_to_completion(&mut ram);
        assert!(cycles <= 4 * 64 * 1024 + 2, "{cycles}");
        assert!(!blitter.busy());
        ram.writes.clear();
    }
}
