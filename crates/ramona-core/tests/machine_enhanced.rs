//! The Amiga 500 Plus: what programs get from the Enhanced Chip Set (HRM
//! Appendix C) and from a megabyte of Chip memory, seen in the frame buffer
//! and in the registers.

mod common;
mod machine_common;

use ramona_core::agnus::reg::{
    BEAMCON0, DIWHIGH, HBSTOP, HBSTRT, HCENTER, HSSTOP, HSSTRT, HTOTAL, VBSTOP, VBSTRT, VSSTOP,
    VSSTRT, VTOTAL,
};
use ramona_core::agnus::{Agnus, ChipSet, SyncRegisters, VideoStandard};
use ramona_core::machine::{FRAME_HEIGHT, FRAME_WIDTH, Machine, MachineConfig};

use common::asm::{lea, move_};
use common::{Ea, Sz};
use machine_common::{Asm, CUSTOM, a500_with, pixel, poke_words, reg, rgb, rom_of, run_to};

const BPLCON3: u16 = 0x106;
const SHRES: u16 = 0x0040;
const VARBEAMEN: u16 = 0x0080;
const PAL: u16 = 0x0020;
const HARDDIS: u16 = 0x4000;
const VARVBEN: u16 = 0x1000;

const COPPER: u32 = 0x400;

/// The column of a low-resolution position.
const fn column(position: usize) -> usize {
    2 * (position - 0x69)
}

/// The row of a raster line.
const fn row(line: usize) -> usize {
    line - 29
}

/// An A500 Plus that has run `program` up to its final loop.
fn plus(program: impl FnOnce(&mut Asm)) -> Machine {
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(0x7_F000), 7));
    program(&mut asm);
    let end = asm.here();
    asm.halt();
    let rom = rom_of(&asm);
    let mut machine = Machine::new(MachineConfig::a500_plus(), rom).expect("a valid machine");
    run_to(&mut machine, end, 100_000);
    machine
}

/// Register writes for a normal display window with one bit-plane.
fn window(asm: &mut Asm, bplcon0: u16, ddf: (u16, u16)) {
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(reg::DDFSTRT, ddf.0);
    asm.custom(reg::DDFSTOP, ddf.1);
    asm.custom(reg::BPLCON0, bplcon0);
    asm.custom(reg::BPLCON1, 0);
    asm.custom(reg::BPLCON2, 0);
    asm.custom(reg::BPL1MOD, 0);
    asm.custom(reg::BPL2MOD, 0);
}

/// Puts a Copper list at `at` that loads the first bit-plane pointers and
/// then waits for ever.
fn copper_list(machine: &mut Machine, at: u32, planes: &[u32]) {
    let mut words = Vec::new();
    for (n, plane) in planes.iter().enumerate() {
        let register = reg::BPL1PTH + 4 * n as u16;
        words.extend([register, (plane >> 16) as u16, register + 2, *plane as u16]);
    }
    words.extend([0xFFFF, 0xFFFE]);
    poke_words(machine, at, &words);
}

#[test]
fn the_identification_tells_the_enhanced_chips() {
    // "A value of 20 or 30 indicates that the enhanced HighRes Agnus is
    // present"; DENISEID "will return $FC in the lower 8 bits".
    for (video, id) in [(VideoStandard::Pal, 0x20), (VideoStandard::Ntsc, 0x30)] {
        let mut asm = Asm::new();
        asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x004), Ea::D(0)));
        asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x07C), Ea::D(1)));
        let end = asm.here();
        asm.halt();
        let config = MachineConfig {
            video,
            ..MachineConfig::a500_plus()
        };
        let mut machine = Machine::new(config, rom_of(&asm)).unwrap();
        run_to(&mut machine, end, 100);
        assert_eq!(machine.cpu().d(0) >> 8 & 0x7F, id);
        assert_eq!(machine.cpu().d(1) & 0xFF, 0xFC);
    }
}

#[test]
fn the_copper_and_the_display_reach_the_upper_half_of_the_megabyte() {
    // Pointers have "high 5 bits, was 3 bits". The same program on the
    // original chips loses the upper bits.
    let (list, plane) = (0xC_0000, 0xD_0000);
    let mut machine = plus(|asm| {
        window(asm, 0x1200, (0x38, 0xD0));
        asm.custom(reg::COLOR00, 0x000);
        asm.custom(reg::COLOR01, 0xFFF);
        asm.custom_l(reg::COP1LCH, list);
        asm.custom(reg::DMACON, 0x8380);
    });
    copper_list(&mut machine, list, &[plane]);
    // Line $2C + 2, pixels 0 to 15.
    poke_words(&mut machine, plane + 2 * 40, &[0xFFFF]);
    for _ in 0..3 {
        machine.run_frame();
    }
    let y = row(0x2C + 2);
    assert_eq!(pixel(&machine, column(0x81), y), 0xFF_FFFF);
    assert_eq!(pixel(&machine, column(0x90), y), 0xFF_FFFF);
    assert_eq!(pixel(&machine, column(0x91), y), 0);
    assert_eq!(pixel(&machine, column(0x81), y - 1), 0);
}

#[test]
fn a_program_shows_a_superhires_picture() {
    // Two planes; the sixteen colour registers as the manual's table says,
    // for the colours black, red, green and white.
    let colours: [u16; 4] = [0x000, 0xC00, 0x0C0, 0xCCC];
    let planes = [0x1_0000, 0x2_0000];
    let mut machine = plus(|asm| {
        window(asm, 0x2200 | SHRES, (0x3C, 0xD4));
        for n in 0..16usize {
            let value = colours[n & 3] | colours[n >> 2] >> 2;
            asm.custom(reg::COLOR00 + 2 * n as u16, value);
        }
        asm.custom_l(reg::COP1LCH, COPPER);
        asm.custom(reg::DMACON, 0x8380);
    });
    copper_list(&mut machine, COPPER, &planes);
    // Every colour clock has eight SuperHires pixels, and a word of each
    // plane is two colour clocks: 80 words in a line from $3C to $DB.
    const ROW: u32 = 2 * 80;
    // On the first line the words 1 and 2: single red pixels on black, then
    // pairs of green and white.
    poke_words(&mut machine, planes[0] + 2, &[0x8888, 0x3333]);
    poke_words(&mut machine, planes[1] + 2, &[0x0000, 0xFFFF]);
    // On the second line a single word further right, to check the length
    // of a line.
    poke_words(&mut machine, planes[0] + ROW + 2 * 40, &[0xFFFF]);
    for _ in 0..3 {
        machine.run_frame();
    }
    let y = row(0x2C);
    // Plane 1 of the first word is read in $3D and so leaves Denise from
    // $43, position $7D; a word is four positions wide.
    let x = column(0x81);
    let half_red = 0x80_0000 | 0x08_0000;
    let mut seen = Vec::new();
    for n in 0..16 {
        seen.push(pixel(&machine, x + n, y));
    }
    let (green, white) = (0x00_FF00, 0xFF_FFFF);
    assert_eq!(
        seen,
        [
            half_red, 0, half_red, 0, half_red, 0, half_red, 0, //
            green, white, green, white, green, white, green, white,
        ]
    );
    assert_eq!(pixel(&machine, x + 16, y), 0);
    let x = column(0x7D + 4 * 40);
    assert_eq!(pixel(&machine, x - 1, y + 1), 0);
    for n in 0..8 {
        assert_eq!(pixel(&machine, x + n, y + 1), 0xFF_0000);
    }
    assert_eq!(pixel(&machine, x + 8, y + 1), 0);
}

#[test]
fn the_border_can_be_blanked() {
    let machine = |bplcon3: u16| {
        let mut machine = plus(|asm| {
            window(asm, 0x0201, (0x38, 0xD0));
            asm.custom(BPLCON3, bplcon3);
            asm.custom(reg::COLOR00, 0x0F80);
        });
        for _ in 0..2 {
            machine.run_frame();
        }
        machine
    };
    let background = rgb(0x0F80);
    let plain = machine(0);
    let blanked = machine(0x0020);
    for (x, y, border) in [
        (column(0x80), row(0x80), true),
        (column(0x81), row(0x80), false),
        (column(0x1C0), row(0x80), false),
        (column(0x1C1), row(0x80), true),
        (column(0x100), row(0x2B), true),
        (column(0x100), row(0x2C), false),
        (column(0x100), row(0x12B), false),
        (column(0x100), row(0x12C), true),
    ] {
        assert_eq!(pixel(&plain, x, y), background);
        let expected = if border { 0 } else { background };
        assert_eq!(pixel(&blanked, x, y), expected, "({x}, {y})");
    }
}

#[test]
fn a_program_sets_the_lines_of_vertical_blanking() {
    let machine = |beamcon0: u16, start: u16, stop: u16| {
        let mut machine = plus(|asm| {
            asm.custom(reg::COLOR00, 0x0F80);
            asm.custom(VBSTRT, start);
            asm.custom(VBSTOP, stop);
            asm.custom(BEAMCON0, beamcon0);
        });
        for _ in 0..2 {
            machine.run_frame();
        }
        machine
    };
    let blank = |machine: &Machine, line: usize| pixel(machine, 300, row(line)) == 0;
    // Over the end of the field: line 300 to line 40.
    let wrapped = machine(PAL | VARVBEN, 300, 40);
    for (line, expected) in [(39, true), (40, false), (299, false), (300, true)] {
        assert_eq!(blank(&wrapped, line), expected, "line {line}");
    }
    // Without VARVBEN the two registers do nothing.
    let hard = machine(PAL, 300, 40);
    assert!(!blank(&hard, 39) && !blank(&hard, 300));
    let none = machine(PAL | HARDDIS, 300, 40);
    assert!(!blank(&none, 39) && !blank(&none, 300));
    // An area inside the field.
    let middle = machine(PAL | VARVBEN, 100, 110);
    for (line, expected) in [(99, false), (100, true), (109, true), (110, false)] {
        assert_eq!(blank(&middle, line), expected, "line {line}");
    }
}

#[test]
fn programmed_vertical_blanking_takes_the_place_of_the_hard_wired_one() {
    let blank_lines = |beamcon0: u16, start: u16, stop: u16| {
        let mut agnus = Agnus::new(VideoStandard::Pal, ChipSet::Ecs);
        agnus.write_register(VBSTRT, start);
        agnus.write_register(VBSTOP, stop);
        agnus.write_register(BEAMCON0, beamcon0);
        (0..312u16)
            .filter(|&line| {
                agnus.write_register(0x02A, line >> 8);
                agnus.write_register(0x02C, line << 8);
                agnus.in_vertical_blank()
            })
            .collect::<Vec<_>>()
    };
    let hard: Vec<u16> = (0..29).collect();
    assert_eq!(blank_lines(PAL, 50, 60), hard);
    assert_eq!(
        blank_lines(PAL | VARVBEN, 50, 60),
        (50..60).collect::<Vec<_>>()
    );
    assert_eq!(blank_lines(PAL | VARVBEN, 310, 2), [0, 1, 310, 311]);
    assert!(blank_lines(PAL | VARVBEN, 7, 7).is_empty());
    assert!(blank_lines(PAL | HARDDIS, 50, 60).is_empty());
}

#[test]
fn a_program_sets_the_positions_of_horizontal_blanking() {
    let machine = |beamcon0: u16| {
        let mut machine = plus(|asm| {
            asm.custom(reg::COLOR00, 0x0F80);
            asm.custom(HBSTRT, 0x80);
            asm.custom(HBSTOP, 0x90);
            asm.custom(BEAMCON0, beamcon0);
        });
        for _ in 0..2 {
            machine.run_frame();
        }
        machine
    };
    // Column 0 is colour clock $39, and a colour clock has four columns.
    let at = |h: usize| 4 * (h - 0x39);
    let programmed = machine(PAL | HARDDIS);
    let hard = machine(PAL);
    for (x, expected) in [
        (at(0x80) - 1, false),
        (at(0x80), true),
        (at(0x90) - 1, true),
        (at(0x90), false),
    ] {
        assert_eq!(pixel(&programmed, x, 100) == 0, expected, "column {x}");
        assert_ne!(pixel(&hard, x, 100), 0);
    }
}

#[test]
fn the_sync_registers_keep_what_is_written_and_change_nothing() {
    let run = |sync: bool| {
        let mut machine = plus(|asm| {
            asm.custom(reg::COLOR00, 0x0F80);
            for (n, register) in [HSSTRT, HSSTOP, VSSTRT, VSSTOP, HCENTER]
                .into_iter()
                .enumerate()
            {
                asm.custom(register, if sync { 0x0101 + n as u16 } else { 0 });
            }
            // VARVSYEN, VARHSYEN, VARCSYEN, CSCBEN, BLANKEN, the
            // polarities, LPENDIS and DUAL.
            asm.custom(BEAMCON0, PAL | if sync { 0x275F } else { 0 });
        });
        for _ in 0..2 {
            machine.run_frame();
        }
        machine
    };
    let (with, without) = (run(true), run(false));
    assert_eq!(
        *with.agnus().sync_registers(),
        SyncRegisters {
            hsstrt: 0x0101,
            hsstop: 0x0102,
            vsstrt: 0x0103,
            vsstop: 0x0104,
            hcenter: 0x0105,
        }
    );
    assert_eq!(*without.agnus().sync_registers(), SyncRegisters::default());
    assert_eq!(with.clock(), without.clock());
    assert!(with.frame_buffer() == without.frame_buffer());
}

#[test]
fn a_31_khz_mode_delivers_fields_that_the_buffer_holds_in_part() {
    // "VGA (525 lines, 114.0 colorclocks per scan line)", with the hard
    // stops disabled as the manual says such modes do. The buffer shows
    // what falls into its lines and colour clocks; the rest of it is black.
    let mut machine = plus(|asm| {
        asm.custom(reg::COLOR00, 0x0F80);
        asm.custom(HTOTAL, 113);
        asm.custom(VTOTAL, 524);
        asm.custom(VBSTRT, 520);
        asm.custom(VBSTOP, 30);
        asm.custom(HBSTRT, 8);
        asm.custom(HBSTOP, 20);
        asm.custom(BEAMCON0, HARDDIS | VARVBEN | VARBEAMEN);
    });
    machine.run_frame();
    for _ in 0..4 {
        let (start, fields) = (machine.clock(), machine.frames());
        assert!(machine.run_frame());
        assert_eq!(machine.frames(), fields + 1);
        assert!((machine.clock() - start).abs_diff(525 * 114 * 2) < 40);
    }
    // Colour clocks $39 to 113, and on to count 7 of the next line.
    let shown = 4 * (114 - 0x39 + 8);
    let background = rgb(0x0F80);
    for y in [1, 100, FRAME_HEIGHT - 1] {
        for x in 0..FRAME_WIDTH {
            let expected = if x < shown { background } else { 0 };
            assert_eq!(pixel(&machine, x, y), expected, "({x}, {y})");
        }
    }
    // Line 29 is blanked.
    assert!((0..FRAME_WIDTH).all(|x| pixel(&machine, x, 0) == 0));
}

/// Lines that end before the count at which a picture line usually starts
/// (`$0E`) make fields all the same.
#[test]
fn fields_end_however_short_the_lines_are() {
    for htotal in [0, 1, 7, 12, 13, 14, 15] {
        let mut machine = plus(|asm| {
            asm.custom(HTOTAL, htotal);
            asm.custom(VTOTAL, 311);
            asm.custom(BEAMCON0, HARDDIS | VARBEAMEN);
        });
        assert!(machine.run_frame(), "HTOTAL {htotal}");
        for _ in 0..5 {
            let (start, fields) = (machine.clock(), machine.frames());
            assert!(machine.run_frame(), "HTOTAL {htotal}");
            assert_eq!(machine.frames(), fields + 1);
            let field = 312 * (u64::from(htotal) + 1) * 2;
            let ran = machine.clock() - start;
            assert!(ran.abs_diff(field) < 40, "HTOTAL {htotal}: {ran}");
        }
    }
}

/// Fields of a few colour clocks do not each give the host a picture: that
/// would take it more time than it has.
#[test]
fn tiny_fields_do_not_flood_the_host_with_pictures() {
    for (htotal, vtotal) in [(0, 0), (3, 1), (13, 0), (13, 15), (13, 16)] {
        let mut machine = plus(|asm| {
            asm.custom(HTOTAL, htotal);
            asm.custom(VTOTAL, vtotal);
            asm.custom(BEAMCON0, HARDDIS | VARBEAMEN);
        });
        machine.run_frame();
        let (start, fields) = (machine.colour_clocks(), machine.frames());
        machine.run_clocks(40_000);
        let time = machine.colour_clocks() - start;
        let fields = machine.frames() - fields;
        let field = (u64::from(vtotal) + 1) * (u64::from(htotal) + 1);
        let expected = time / field.max(227);
        assert!(
            fields.abs_diff(expected) <= 2,
            "HTOTAL {htotal}, VTOTAL {vtotal}: {fields} and not {expected}"
        );
    }
}

#[test]
fn totals_out_of_any_range_do_no_harm() {
    for (htotal, vtotal) in [(0, 0), (0, 2047), (5, 3), (13, 0), (14, 1), (255, 2047)] {
        let mut machine = plus(|asm| {
            asm.custom(reg::COLOR00, 0x0FFF);
            asm.custom(reg::BPLCON0, 0x6204);
            asm.custom(reg::DMACON, 0x83FF);
            asm.custom(HTOTAL, htotal);
            asm.custom(VTOTAL, vtotal);
            asm.custom(BEAMCON0, HARDDIS | VARBEAMEN);
        });
        for _ in 0..3 {
            let start = machine.clock();
            let fields = machine.frames();
            // Whether a field ends or not, the call comes back within two
            // fields' time and says which.
            assert_eq!(machine.run_frame(), machine.frames() > fields);
            let limit = ramona_core::machine::RUN_FRAME_LIMIT_CLOCKS + 1_000;
            assert!(machine.clock() - start <= limit, "{htotal}, {vtotal}");
        }
        // The state of such a machine can be saved and loaded.
        let state = machine.save_state();
        let loaded = Machine::from_state(&state, machine.rom().to_vec(), &[]).expect("a state");
        assert!(loaded == machine);
    }
}

#[test]
fn diwhigh_opens_a_window_that_the_old_registers_cannot_set() {
    // A window from position $120 to $140 and line $110 to $118: the start
    // is in the right quarter and in the lower third.
    let mut machine = plus(|asm| {
        window(asm, 0x1200, (0x38, 0xD0));
        asm.custom(reg::DIWSTRT, 0x1020);
        asm.custom(reg::DIWSTOP, 0x1840);
        asm.custom(DIWHIGH, 0x2121);
        // Border blank shows where the window is.
        asm.custom(reg::BPLCON0, 0x0201);
        asm.custom(BPLCON3, 0x0020);
        asm.custom(reg::COLOR00, 0x0F80);
    });
    for _ in 0..2 {
        machine.run_frame();
    }
    for y in 0..FRAME_HEIGHT {
        for x in 0..FRAME_WIDTH {
            let inside = (column(0x120)..column(0x140)).contains(&x)
                && (row(0x110)..row(0x118)).contains(&y);
            assert_eq!(pixel(&machine, x, y) != 0, inside, "({x}, {y})");
        }
    }
}

#[test]
fn the_enhanced_registers_do_nothing_on_an_a500() {
    let program = |enhanced: bool| {
        let mut asm = Asm::new();
        window(&mut asm, 0x0201, (0x38, 0xD0));
        asm.custom(reg::COLOR00, 0x0F80);
        for (register, value) in [
            (BPLCON3, 0x0020),
            (HBSTRT, 0x60),
            (HBSTOP, 0x90),
            (VBSTRT, 100),
            (VBSTOP, 200),
            (HTOTAL, 0x40),
            (VTOTAL, 100),
            (BEAMCON0, 0x5080),
        ] {
            // The other program writes to an address without a register.
            asm.custom(if enhanced { register } else { 0x1FE }, value);
        }
        asm.halt();
        let mut machine = a500_with(&asm);
        for _ in 0..3 {
            machine.run_frame();
        }
        machine
    };
    let (with, without) = (program(true), program(false));
    assert_eq!(with.clock(), without.clock());
    assert!(with.frame_buffer() == without.frame_buffer());
    assert_eq!(with.agnus(), without.agnus());
}

// ----- The battery-backed clock -----

/// The address of register `n` of the clock: the low data lines, every
/// fourth byte (Service Manual A500 Plus, schematic sheet 8).
const fn clock_register(n: u32) -> u32 {
    0xDC_0001 + 4 * n
}

#[test]
fn a_program_reads_and_sets_the_battery_backed_clock() {
    // The program copies the digits to $1000 whenever it is run through.
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(0x7_F000), 7));
    for n in 0..13 {
        asm.put(move_(
            Sz::B,
            Ea::AbsL(clock_register(n)),
            Ea::AbsL(0x1000 + n),
        ));
    }
    // Midnight on 1 January 2000 in the digits of the date, and the minutes.
    asm.put(move_(
        Sz::B,
        Ea::AbsL(0x2000),
        Ea::AbsL(clock_register(0xB)),
    ));
    let end = asm.here();
    asm.halt();
    let rom = rom_of(&asm);
    let digits = |machine: &Machine| {
        let mut digits = machine.chip_memory()[0x1000..0x100D].to_vec();
        digits.reverse();
        digits
    };

    let mut machine = Machine::new(MachineConfig::a500_plus(), rom.clone()).expect("a machine");
    // 20 December 2026, 01:02:03, a Sunday.
    assert!(machine.set_host_time(1_797_728_523));
    machine.chip_memory_mut()[0x2000] = 9;
    run_to(&mut machine, end, 100_000);
    assert_eq!(digits(&machine), [0, 2, 6, 1, 2, 2, 0, 0, 1, 0, 2, 0, 3]);

    // It has written a 9 into the tens of the year. The clock runs on
    // through a state and through turning the machine off and on.
    let state = machine.save_state();
    let mut back = Machine::from_state(&state, rom.clone(), &[]).expect("its own state");
    assert_eq!(back, machine);
    machine.run_clocks(u64::from(machine.clock_hz()) * 2);
    back.run_clocks(u64::from(back.clock_hz()) * 2);
    assert_eq!(back, machine);
    machine.power_on();
    run_to(&mut machine, end, 100_000);
    assert_eq!(
        digits(&machine),
        [0, 9, 6, 1, 2, 2, 0, 0, 1, 0, 2, 0, 5],
        "two seconds later, in 1996"
    );

    // The Amiga 500 has no clock: the same program reads zeros.
    let mut machine = Machine::new(MachineConfig::a500(), rom).expect("a machine");
    assert!(!machine.set_host_time(1_797_728_523));
    run_to(&mut machine, end, 100_000);
    assert_eq!(digits(&machine), [0; 13]);
}

#[test]
fn a_word_access_reaches_the_clock_on_the_low_data_lines() {
    let machine = plus(|asm| {
        // 5 into the minutes, by a word and by a byte at the even address,
        // which the processor puts on both halves of the bus.
        asm.put(move_(Sz::W, Ea::Imm(0xFFF5), Ea::AbsL(0xDC_0008)));
        asm.put(move_(Sz::W, Ea::AbsL(0xDC_0008), Ea::AbsL(0x1000)));
        asm.put(move_(Sz::B, Ea::Imm(0x07), Ea::AbsL(0xDC_0008)));
        // The registers repeat every 64 bytes.
        asm.put(move_(Sz::W, Ea::AbsL(0xDC_FFC8), Ea::AbsL(0x1002)));
        asm.put(move_(Sz::B, Ea::AbsL(0xDC_0008), Ea::AbsL(0x1004)));
    });
    assert_eq!(machine.chip_memory()[0x1000..0x1005], [0, 5, 0, 7, 0]);
}
