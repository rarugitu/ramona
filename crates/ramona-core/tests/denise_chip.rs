//! The chip as a whole: which registers it owns, what can be read, the
//! reset state, the enhanced chip's seams, the colour helper, and a
//! fuzz-style run of random calls.

#[path = "denise_common/mod.rs"]
mod common;

use common::*;
use ramona_core::denise::registers::*;
use ramona_core::denise::support::{PAL_LINE_CCKS, PAL_LINE_PIXELS, render_line};
use ramona_core::denise::{
    Config, ControllerPins, Denise, Pixel, Revision, VerticalState, owns_register, rgb12_to_rgb888,
};

/// The registers with a "D" in the chip column of the register summary
/// (AHRM appendices A and B, and appendix C for the enhanced ones), written
/// out independently of the implementation's table.
fn denise_registers() -> Vec<u16> {
    let mut list = vec![
        0x00A, // JOY0DAT
        0x00C, // JOY1DAT
        0x00E, // CLXDAT
        0x036, // JOYTEST
        0x038, // STREQU
        0x03A, // STRVBL
        0x03C, // STRHOR
        0x03E, // STRLONG
        0x07C, // DENISEID
        0x08E, // DIWSTRT
        0x090, // DIWSTOP
        0x098, // CLXCON
        0x100, // BPLCON0
        0x102, // BPLCON1
        0x104, // BPLCON2
        0x106, // BPLCON3
        0x1E4, // DIWHIGH
    ];
    list.extend((0x110..=0x11A).step_by(2)); // BPL1DAT-BPL6DAT
    list.extend((0x140..=0x17E).step_by(2)); // SPR0POS-SPR7DATB
    list.extend((0x180..=0x1BE).step_by(2)); // COLOR00-COLOR31
    list
}

#[test]
fn denise_owns_exactly_the_registers_of_the_summary() {
    let owned = denise_registers();
    assert_eq!(owned.len(), 17 + 6 + 32 + 32);
    for offset in 0..=0x0FFFu16 {
        assert_eq!(
            owns_register(offset),
            owned.contains(&offset),
            "offset ${offset:03X}"
        );
    }
    assert!(!owns_register(0xFFFF));
    assert!(!owns_register(0x8100));
}

#[test]
fn the_register_names_have_the_offsets_of_the_summary() {
    assert_eq!(
        [JOY0DAT, JOY1DAT, CLXDAT, JOYTEST, DENISEID, CLXCON],
        [0x00A, 0x00C, 0x00E, 0x036, 0x07C, 0x098]
    );
    assert_eq!(
        [STREQU, STRVBL, STRHOR, STRLONG],
        [0x038, 0x03A, 0x03C, 0x03E]
    );
    assert_eq!([DIWSTRT, DIWSTOP, DIWHIGH], [0x08E, 0x090, 0x1E4]);
    assert_eq!(
        [BPLCON0, BPLCON1, BPLCON2, BPLCON3],
        [0x100, 0x102, 0x104, 0x106]
    );
    assert_eq!([BPL1DAT, BPL6DAT], [0x110, 0x11A]);
    assert_eq!(
        [SPR0POS, SPR0CTL, SPR0DATA, SPR0DATB, SPR7DATB],
        [0x140, 0x142, 0x144, 0x146, 0x17E]
    );
    assert_eq!([COLOR00, COLOR31], [0x180, 0x1BE]);
    assert_eq!(sprdata(7), 0x17C);
    assert_eq!(bpldat(6), BPL6DAT);
    assert_eq!(color(31), COLOR31);
}

#[test]
fn writes_to_registers_of_other_chips_change_nothing() {
    let mut rng = Rng::new(7);
    let owned = denise_registers();
    let mut denise = Denise::default();
    // Some state first, so that "nothing" is not the reset state.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x3200));
    writes.push((0x40, BPL1DAT, 0x1234));
    render_line(&mut denise, VerticalState::DISPLAY, &writes);
    let before = denise.clone();
    for offset in 0..0x400u16 {
        if !owned.contains(&offset) {
            denise.write_register(offset, rng.next_u16());
        }
    }
    for offset in [0x8100u16, 0xFFFE, 0xFFFF, 0x1180] {
        denise.write_register(offset, rng.next_u16());
    }
    assert_eq!(denise, before);
}

#[test]
fn the_strobes_and_the_read_only_registers_ignore_writes() {
    let mut denise = Denise::default();
    render_line(&mut denise, VerticalState::DISPLAY, &normal_setup());
    let before = denise.clone();
    for offset in [
        STREQU, STRVBL, STRHOR, STRLONG, CLXDAT, JOY0DAT, JOY1DAT, DENISEID,
    ] {
        denise.write_register(offset, 0xFFFF);
    }
    assert_eq!(denise, before);
}

#[test]
fn only_four_registers_can_be_read() {
    for revision in [Revision::Original, Revision::Enhanced] {
        let mut denise = Denise::new(Config {
            revision,
            extra_half_brite: true,
        });
        for offset in 0..0x400u16 {
            let readable = matches!(offset, JOY0DAT | JOY1DAT | CLXDAT)
                || (offset == DENISEID && revision == Revision::Enhanced);
            assert_eq!(
                denise.read_register(offset).is_some(),
                readable,
                "offset ${offset:03X}"
            );
        }
    }
}

#[test]
fn deniseid_exists_only_on_the_enhanced_chip() {
    // AHRM appendix C: "The original Denise (8362) does not have this
    // register ... The enhanced HighRes Denise (8373) will return $FC in the
    // lower 8 bits."
    let mut original = Denise::default();
    assert_eq!(original.config().revision, Revision::Original);
    assert_eq!(original.read_register(DENISEID), None);

    let mut enhanced = Denise::new(Config {
        revision: Revision::Enhanced,
        extra_half_brite: true,
    });
    assert_eq!(
        enhanced.read_register(DENISEID).map(|v| v & 0xFF),
        Some(0xFC)
    );
}

/// The first and last position at which the playfield shows when DIWSTRT
/// has the horizontal value $20, DIWSTOP $90, and DIWHIGH is written with
/// `diwhigh` after them; with `rewrite`, DIWSTRT and DIWSTOP are written
/// once more after DIWHIGH.
fn window_with_diwhigh(
    revision: Revision,
    diwhigh: u16,
    rewrite: bool,
) -> (Option<usize>, Option<usize>) {
    let mut writes = vec![
        (0, color(0), 0x0111),
        (0, color(1), 0x0FFF),
        (0, BPLCON0, 0x1200),
        (0, DIWSTRT, 0x2C20),
        (0, DIWSTOP, 0x2C90),
        (0, DIWHIGH, diwhigh),
    ];
    if rewrite {
        writes.push((0, DIWSTRT, 0x2C20));
        writes.push((0, DIWSTOP, 0x2C90));
    }
    writes.extend((0..28).map(|unit| (7 + 8 * unit, BPL1DAT, 0xFFFF)));
    let mut denise = Denise::new(Config {
        revision,
        extra_half_brite: true,
    });
    // Two lines, so that the planes are filled from position 0 on.
    render_line(&mut denise, VerticalState::DISPLAY, &writes);
    let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    let inside: Vec<usize> = (0..454)
        .filter(|x| line[index_of_position(*x)].rgb == 0x0FFF)
        .collect();
    (inside.first().copied(), inside.last().copied())
}

#[test]
fn diwhigh_sets_bit_8_of_the_window_on_the_enhanced_chip_only() {
    // AHRM appendix C: DIWHIGH bit 5 is H8 of the start, bit 13 is H8 of the
    // stop; "if this register is written last in a sequence of setting the
    // display window, it sets direct start and stop positions".
    let enhanced = Revision::Enhanced;
    // Start $120, stop $090: nothing is inside.
    assert_eq!(window_with_diwhigh(enhanced, 0x0020, false), (None, None));
    // Start $120, stop $190.
    assert_eq!(
        window_with_diwhigh(enhanced, 0x2020, false),
        (Some(0x120), Some(0x18F))
    );
    // Start $020, stop $090.
    assert_eq!(
        window_with_diwhigh(enhanced, 0x0000, false),
        (Some(0x020), Some(0x08F))
    );
    // Start $020, stop $190: what the original chip implies.
    assert_eq!(
        window_with_diwhigh(enhanced, 0x2000, false),
        (Some(0x020), Some(0x18F))
    );
    // The other bits of DIWHIGH are vertical and not for Denise.
    assert_eq!(
        window_with_diwhigh(enhanced, 0xDFDF, false),
        (Some(0x020), Some(0x08F))
    );
    // A later write to DIWSTRT and DIWSTOP brings the old scheme back.
    assert_eq!(
        window_with_diwhigh(enhanced, 0x0020, true),
        (Some(0x020), Some(0x18F))
    );

    // The original chip has no DIWHIGH: always $020 to $190.
    for value in [0x0000, 0x0020, 0x2020, 0x2000] {
        assert_eq!(
            window_with_diwhigh(Revision::Original, value, false),
            (Some(0x020), Some(0x18F))
        );
    }
}

#[test]
fn the_reset_state_is_a_black_line_with_nothing_on_it() {
    let mut denise = Denise::default();
    assert_eq!(denise, Denise::new(Config::default()));
    assert_eq!(
        denise.config(),
        Config {
            revision: Revision::Original,
            extra_half_brite: true
        }
    );
    assert_eq!(denise.armed_sprites(), 0);
    assert_eq!(denise.peek_clxdat(), 0);
    assert_eq!(denise.controller_pins(0), ControllerPins::default());
    assert_eq!(denise.controller_pins(1), ControllerPins::default());
    assert_eq!(denise.read_register(JOY0DAT), Some(0));
    assert_eq!(denise.read_register(JOY1DAT), Some(0));

    let line = render_line(&mut denise, VerticalState::DISPLAY, &[]);
    assert_eq!(line.len(), PAL_LINE_PIXELS);
    assert!(line.iter().all(|pixel| *pixel
        == Pixel {
            rgb: 0,
            fine: 0,
            blank: false
        }));
    // With every register zero the display window is open from position 0
    // to $100 and CLXCON enables no plane: the two plane sets collide.
    assert_eq!(denise.read_register(CLXDAT), Some(0x0001));

    // The window of the reset state is 0 to $100.
    let mut denise = Denise::default();
    let line = render_line(&mut denise, VerticalState::DISPLAY, &[(0, COLOR00, 0x0123)]);
    assert!(line.iter().all(|pixel| pixel.rgb == 0x0123));
    let mut denise = Denise::default();
    let mut writes = vec![(0, color(17), 0x0FFF)];
    for hstart in [0x40u16, 0x120] {
        writes.push((0, sprpos(0), hstart >> 1));
        writes.push((0, sprdata(0), 0x8000));
        let line = render_line(&mut denise, VerticalState::DISPLAY, &writes);
        let shown = line[index_of_position(usize::from(hstart))].rgb == 0x0FFF;
        assert_eq!(shown, hstart < 0x100, "sprite at {hstart:#X}");
    }
}

#[test]
fn reset_brings_back_the_reset_state() {
    let mut rng = Rng::new(99);
    let owned = denise_registers();
    for revision in [Revision::Original, Revision::Enhanced] {
        let config = Config {
            revision,
            extra_half_brite: false,
        };
        let mut denise = Denise::new(config);
        for _ in 0..3 {
            for h in 0..PAL_LINE_CCKS {
                denise.write_register(rng.pick(&owned), rng.next_u16());
                denise.tick(h, VerticalState::DISPLAY);
            }
        }
        assert_ne!(denise, Denise::new(config));
        denise.reset();
        assert_eq!(denise, Denise::new(config));
        assert_eq!(denise.config(), config);
    }
}

#[test]
fn a_clone_continues_exactly_like_the_original() {
    let mut rng = Rng::new(5);
    let owned = denise_registers();
    let mut denise = Denise::default();
    for h in 0..PAL_LINE_CCKS {
        denise.write_register(rng.pick(&owned), rng.next_u16());
        denise.tick(h, VerticalState::DISPLAY);
    }
    let mut copy = denise.clone();
    assert_eq!(copy, denise);
    for h in 0..PAL_LINE_CCKS {
        let offset = rng.pick(&owned);
        let value = rng.next_u16();
        denise.write_register(offset, value);
        copy.write_register(offset, value);
        assert_eq!(
            denise.tick(h, VerticalState::DISPLAY),
            copy.tick(h, VerticalState::DISPLAY)
        );
    }
    assert_eq!(copy, denise);
}

#[test]
fn a_12_bit_colour_expands_to_8_bits_per_component() {
    assert_eq!(rgb12_to_rgb888(0x0000), [0x00, 0x00, 0x00]);
    assert_eq!(rgb12_to_rgb888(0x0FFF), [0xFF, 0xFF, 0xFF]);
    assert_eq!(rgb12_to_rgb888(0x0F00), [0xFF, 0x00, 0x00]);
    assert_eq!(rgb12_to_rgb888(0x00F0), [0x00, 0xFF, 0x00]);
    assert_eq!(rgb12_to_rgb888(0x000F), [0x00, 0x00, 0xFF]);
    assert_eq!(rgb12_to_rgb888(0x06FE), [0x66, 0xFF, 0xEE]); // "sky blue"
    assert_eq!(rgb12_to_rgb888(0x0DB9), [0xDD, 0xBB, 0x99]); // "tan"
    // The unused upper bits do not get into the result.
    assert_eq!(rgb12_to_rgb888(0xF123), [0x11, 0x22, 0x33]);
    // Every step of a component is the same size.
    for c in 0..15u16 {
        let low = rgb12_to_rgb888(c)[2];
        let high = rgb12_to_rgb888(c + 1)[2];
        assert_eq!(high - low, 17);
    }
}

#[test]
fn the_vertical_state_constants_say_what_their_names_say() {
    let state = |in_display_window, blanking| VerticalState {
        in_display_window,
        blanking,
    };
    assert_eq!(VerticalState::DISPLAY, state(true, false));
    assert_eq!(VerticalState::BORDER, state(false, false));
    assert_eq!(VerticalState::BLANKING, state(false, true));
    assert_eq!(VerticalState::default(), VerticalState::BORDER);
}

#[test]
fn the_blanking_flag_is_the_vertical_blanking_and_nothing_else() {
    // Blanking only sets the flag; the window is a separate input.
    let mut writes = normal_setup();
    writes.push((0, BPLCON0, 0x1200));
    writes.extend((0..28).map(|unit| (7 + 8 * unit, BPL1DAT, 0xFFFF)));
    let mut denise = Denise::default();
    let shown = render_line(&mut denise, VerticalState::DISPLAY, &writes);
    let mut denise = Denise::default();
    let blanked = render_line(
        &mut denise,
        VerticalState {
            in_display_window: true,
            blanking: true,
        },
        &writes,
    );
    for (a, b) in shown.iter().zip(blanked.iter()) {
        assert_eq!(a.rgb, b.rgb);
        assert!(!a.blank);
        assert!(b.blank);
    }
}

/// Random calls of every kind, with arguments of every kind: nothing may
/// panic, the colours stay 12 bits wide, and two chips that get the same
/// calls stay equal.
#[test]
fn random_calls_never_panic_and_are_deterministic() {
    for seed in 0..40u64 {
        let mut rng = Rng::new(1000 + seed);
        let config = Config {
            revision: if seed % 2 == 0 {
                Revision::Original
            } else {
                Revision::Enhanced
            },
            extra_half_brite: seed % 3 != 0,
        };
        let mut a = Denise::new(config);
        let mut b = Denise::new(config);
        let owned = denise_registers();
        let mut h = 0u16;
        for _ in 0..20_000 {
            match rng.below(16) {
                0..6 => {
                    // Mostly registers that matter, sometimes anything.
                    let offset = if rng.chance(85) {
                        rng.pick(&owned)
                    } else {
                        rng.next_u16()
                    };
                    let value = rng.next_u16();
                    a.write_register(offset, value);
                    b.write_register(offset, value);
                }
                6 => {
                    let offset = if rng.chance(50) {
                        rng.pick(&[JOY0DAT, JOY1DAT, CLXDAT, DENISEID])
                    } else {
                        rng.next_u16()
                    };
                    assert_eq!(a.read_register(offset), b.read_register(offset));
                }
                7 => {
                    let port = rng.below(4) as usize;
                    let pins = ControllerPins {
                        forward: rng.chance(50),
                        back: rng.chance(50),
                        left: rng.chance(50),
                        right: rng.chance(50),
                    };
                    a.set_controller_pins(port, pins);
                    b.set_controller_pins(port, pins);
                }
                8 => {
                    let port = rng.below(4) as usize;
                    let (dx, dy) = (rng.next_u32() as i8, rng.next_u32() as i8);
                    a.move_mouse(port, dx, dy);
                    b.move_mouse(port, dx, dy);
                }
                _ => {
                    // Usually the next colour clock of a line, sometimes any
                    // value at all.
                    h = match rng.below(50) {
                        0 => rng.next_u16(),
                        1 => u16::MAX,
                        _ => h.wrapping_add(1) % PAL_LINE_CCKS,
                    };
                    let vertical = VerticalState {
                        in_display_window: rng.chance(80),
                        blanking: rng.chance(10),
                    };
                    let pixels = a.tick(h, vertical);
                    assert_eq!(pixels, b.tick(h, vertical));
                    for pixel in pixels {
                        assert_eq!(pixel.rgb & 0xF000, 0);
                        assert_eq!(pixel.blank, vertical.blanking);
                    }
                }
            }
            if rng.chance(1) && rng.chance(5) {
                a.reset();
                b.reset();
            }
        }
        assert_eq!(a, b, "seed {seed}");
        assert_eq!(a.peek_clxdat() & 0x8000, 0);
    }
}

/// The same line rendered through `render_line` and by hand with `tick`
/// gives the same pixels: the bulk function is `tick` and nothing else.
#[test]
fn render_line_is_tick_colour_clock_by_colour_clock() {
    let mut rng = Rng::new(31);
    let owned = denise_registers();
    for _ in 0..50 {
        let mut writes: Vec<(u16, u16, u16)> = (0..300)
            .map(|_| {
                (
                    rng.below(240) as u16, // some beyond the line: not delivered
                    rng.pick(&owned),
                    rng.next_u16(),
                )
            })
            .collect();
        writes.push((0, DIWSTRT, 0x0000));
        writes.push((0, DIWSTOP, 0x00FF));
        let mut bulk = Denise::default();
        let mut manual = Denise::default();
        for _ in 0..2 {
            let line = render_line(&mut bulk, VerticalState::DISPLAY, &writes);
            for h in 0..PAL_LINE_CCKS {
                for &(at, offset, value) in &writes {
                    if at == h {
                        manual.write_register(offset, value);
                    }
                }
                let pixels = manual.tick(h, VerticalState::DISPLAY);
                assert_eq!(line[usize::from(h) * 4..][..4], pixels);
            }
            assert_eq!(bulk, manual);
        }
    }
}

/// The first pixels of a line are the right end of the picture line before,
/// and their positions follow from its length. All chips do the same.
#[test]
fn the_right_edge_follows_from_the_length_of_the_line() {
    let superhires = 0x0041;
    for (revision, bplcon0) in [
        (Revision::Original, 0),
        (Revision::Enhanced, superhires),
        (Revision::Aga, 0),
    ] {
        // The positions around the end of a line of `length` colour clocks at
        // which the window up to `hstop` is open.
        let open = |length: u16, hstop: u16| {
            let mut denise = Denise::new(Config {
                revision,
                extra_half_brite: true,
            });
            denise.write_register(BPLCON0, bplcon0);
            denise.write_register(DIWSTRT, 0x2C81);
            denise.write_register(DIWSTOP, 0x2C00 | (hstop & 0x00FF));
            // A sprite that is transparent but for its first pixel, at the
            // last position of the window.
            let hstart = hstop - 1;
            denise.write_register(sprpos(0), 0x2C00 | hstart >> 1);
            denise.write_register(sprctl(0), hstart & 1);
            denise.write_register(sprdatb(0), 0);
            denise.write_register(sprdata(0), 0x8000);
            // Its colour register, and the one for SuperHires.
            denise.write_register(color(17), 0x0FFF);
            denise.write_register(color(21), 0x0FFF);
            let mut shown = Vec::new();
            for line in 0..3 {
                for h in 0..length {
                    let pixels = denise.tick(h, VerticalState::DISPLAY);
                    for half in 0..2 {
                        if pixels[2 * half].rgb != 0 && (line > 0 || h > 100) {
                            shown.push(2 * (line * length + h) + half as u16);
                        }
                    }
                }
                denise.line_ended(length);
            }
            shown
        };
        for length in [227, 228] {
            for hstop in [0x1C1, 0x1C2, 0x1C6] {
                let at = open(length, hstop);
                let first = hstop - 1 + 9;
                assert_eq!(
                    at,
                    [first, first + 2 * length],
                    "{revision:?}, {length} colour clocks, up to {hstop:#X}"
                );
            }
        }
    }
}
