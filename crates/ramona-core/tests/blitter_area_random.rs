//! Random area blits against the reference model of `common`, which works
//! every destination bit out from the definitions of the manual.

#[path = "blitter_common/mod.rs"]
mod common;

use common::{AreaBlit, Fill, Ram, Rng, pointers, random_area_blit, reference_area};
use ramona_core::blitter::{Blitter, ChipSet, NextCycle, area_blit_cycles, register};

/// 256 KB of memory, and one quarter of it for each channel, so that no
/// blit of the sizes generated here can reach from one channel's area into
/// another's.
const WORDS: usize = 0x2_0000;
const MASK: u32 = 0x3_FFFE;
const CENTRES: [u32; 4] = [0x0_8000, 0x1_8000, 0x2_8000, 0x3_8000];

fn check_against_definition(blit: &AreaBlit, blitter: &mut Blitter, ram: &mut Ram, case: u32) {
    let expected = reference_area(blit, ram, false);
    ram.writes.clear();
    ram.reads = 0;

    blit.start(blitter);
    assert!(blitter.busy(), "case {case}: busy after BLTSIZE");
    assert!(!blitter.take_interrupt(), "case {case}: early interrupt");
    let cycles = blitter.run_to_completion(ram);

    assert_eq!(ram.writes, expected.writes, "case {case}: {blit:?}");
    assert_eq!(
        blitter.zero(),
        expected.zero,
        "case {case}: zero flag, {blit:?}"
    );
    assert_eq!(
        pointers(blitter),
        expected.pointers,
        "case {case}: pointers, {blit:?}"
    );
    assert!(!blitter.busy(), "case {case}: still busy");
    assert!(blitter.take_interrupt(), "case {case}: no interrupt");
    assert!(!blitter.take_interrupt(), "case {case}: interrupt twice");

    let words = (blit.width() * blit.height()) as u32;
    assert_eq!(
        cycles,
        area_blit_cycles(blit.use_code(), words),
        "case {case}: cycles"
    );
    let sources = u32::from(blit.use_a) + u32::from(blit.use_b) + u32::from(blit.use_c);
    assert_eq!(ram.reads, sources * words, "case {case}: fetches");
}

#[test]
fn random_blits_match_the_definition() {
    let mut rng = Rng::new(0x00B1_177E);
    let mut ram = Ram::new(WORDS, MASK);
    ram.randomize(&mut rng);
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, MASK);
    let mut seen_zero = 0;
    for case in 0..6000 {
        let mut blit = random_area_blit(&mut rng, CENTRES, true);
        if case % 8 == 0 {
            // Random data seldom gives a result of all zeros; the function
            // "D = 0" does, unless a fill turns bits on.
            blit.minterm = 0x00;
        }
        check_against_definition(&blit, &mut blitter, &mut ram, case);
        seen_zero += u32::from(blitter.zero());
    }
    // The flag must have come out both ways often enough to mean something.
    assert!(seen_zero > 300 && seen_zero < 5700, "{seen_zero}");
}

#[test]
fn every_logic_function_matches_the_definition() {
    // All 256 functions, each with all three sources fetched, shifted and
    // masked.
    let mut rng = Rng::new(0x1F);
    let mut ram = Ram::new(WORDS, MASK);
    ram.randomize(&mut rng);
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, MASK);
    for minterm in 0..=255u8 {
        for descending in [false, true] {
            let mut blit = random_area_blit(&mut rng, CENTRES, false);
            blit.use_a = true;
            blit.use_b = true;
            blit.use_c = true;
            blit.use_d = true;
            blit.minterm = minterm;
            blit.descending = descending;
            blit.fill = Fill::None;
            check_against_definition(&blit, &mut blitter, &mut ram, u32::from(minterm));
        }
    }
}

#[test]
fn sizes_of_one_and_of_zero_match_the_definition() {
    let mut rng = Rng::new(0x5123);
    let mut ram = Ram::new(WORDS, MASK);
    ram.randomize(&mut rng);
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, MASK);
    // (width field, height field): one word, one row, one column, and the
    // fields that stand for 64 words and 1024 rows.
    let sizes = [(1, 1), (1, 7), (7, 1), (0, 1), (0, 2), (1, 0), (2, 0)];
    let mut case = 0;
    for (width_field, height_field) in sizes {
        for use_code in 0..16u8 {
            for descending in [false, true] {
                let mut blit = random_area_blit(&mut rng, CENTRES, false);
                blit.use_a = use_code & 8 != 0;
                blit.use_b = use_code & 4 != 0;
                blit.use_c = use_code & 2 != 0;
                blit.use_d = use_code & 1 != 0;
                blit.width_field = width_field;
                blit.height_field = height_field;
                blit.descending = descending || blit.fill != Fill::None;
                check_against_definition(&blit, &mut blitter, &mut ram, case);
                case += 1;
            }
        }
    }
}

#[test]
fn the_largest_blit_is_64_words_by_1024_rows() {
    // BLTSIZE = 0: "Blit width is in words with a zero representing 64
    // words. Blit height is in lines with a zero representing 1024 lines."
    let mut rng = Rng::new(7);
    let mut ram = Ram::new(WORDS, MASK);
    ram.randomize(&mut rng);
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, MASK);
    let blit = AreaBlit {
        use_a: true,
        use_d: true,
        minterm: 0x0F, // D = not A
        a_pointer: 0x0_0000,
        d_pointer: 0x2_0000,
        width_field: 0,
        height_field: 0,
        ..AreaBlit::default()
    };
    assert_eq!(blit.bltsize(), 0);
    let before = ram.dump(0, 65536);
    check_against_definition(&blit, &mut blitter, &mut ram, 0);
    assert_eq!(ram.writes.len(), 64 * 1024);
    let after = ram.dump(0x2_0000, 65536);
    assert!(before.iter().zip(&after).all(|(&a, &d)| d == !a));
    assert_eq!(pointers(&blitter)[0], 0x2_0000);
    assert_eq!(pointers(&blitter)[3], 0x0_0000); // wrapped within the mask
}

#[test]
fn random_overlapping_blits_match_the_definition_in_pipeline_order() {
    // All four channels work in the same 2 KB, so sources and destination
    // overlap in every way, and pointers wrap around the pointer mask. The
    // reference model reads and writes in the order of Table 6-2.
    const SMALL_WORDS: usize = 0x400;
    const SMALL_MASK: u32 = 0x7FE;
    let mut rng = Rng::new(0x00FE_71A9);
    let mut blitter = Blitter::with_pointer_mask(ChipSet::Ocs, SMALL_MASK);
    for case in 0..6000 {
        let mut ram = Ram::new(SMALL_WORDS, SMALL_MASK);
        ram.randomize(&mut rng);
        let base = rng.below(0x800);
        let mut blit = random_area_blit(&mut rng, [base; 4], false);
        match rng.below(4) {
            // The usual arrangement: C and D are the same bitplane.
            0 => {
                blit.c_pointer = blit.d_pointer;
                blit.c_modulo = blit.d_modulo;
            }
            // The destination one word after or before a source.
            1 => blit.d_pointer = (blit.a_pointer + 2) & SMALL_MASK,
            2 => blit.d_pointer = blit.b_pointer.wrapping_sub(2) & SMALL_MASK,
            _ => {}
        }
        let mut reference_ram = ram.clone();
        let expected = reference_area(&blit, &mut reference_ram, true);

        blit.start(&mut blitter);
        blitter.run_to_completion(&mut ram);
        assert_eq!(ram.writes, expected.writes, "case {case}: {blit:?}");
        assert_eq!(ram.words, reference_ram.words, "case {case}: {blit:?}");
        assert_eq!(blitter.zero(), expected.zero, "case {case}: {blit:?}");
        assert_eq!(pointers(&blitter), expected.pointers, "case {case}");
    }
}

#[test]
fn step_and_run_to_completion_agree() {
    const SMALL_WORDS: usize = 0x400;
    const SMALL_MASK: u32 = 0x7FE;
    let mut rng = Rng::new(0x57E9);
    for case in 0..3000 {
        let mut ram = Ram::new(SMALL_WORDS, SMALL_MASK);
        ram.randomize(&mut rng);
        let base = rng.below(0x800);
        let blit = random_area_blit(&mut rng, [base; 4], false);
        let chip_set = if rng.flag() {
            ChipSet::Ocs
        } else {
            ChipSet::Ecs
        };
        let mut blitter = Blitter::with_pointer_mask(chip_set, SMALL_MASK);
        blit.write_setup(&mut blitter);
        if rng.below(8) == 0 {
            // Now and then a line, with whatever the area setup left in the
            // registers.
            let line_bits = blit.bltcon1() | 1;
            blitter.write_register(register::BLTCON1, line_bits);
        }
        blitter.write_register(register::BLTSIZE, blit.bltsize());

        let mut stepped = blitter.clone();
        let mut stepped_ram = ram.clone();

        let cycles = blitter.run_to_completion(&mut ram);

        let mut count = 0;
        while stepped.is_running() {
            let announced = stepped.next_cycle();
            assert_eq!(announced.needs_bus(), stepped.next_cycle_needs_bus());
            let accesses = stepped_ram.reads + stepped_ram.writes.len() as u32;
            let done = stepped.step(&mut stepped_ram);
            let used = stepped_ram.reads + stepped_ram.writes.len() as u32 - accesses;
            assert_eq!(announced.needs_bus(), done.used_bus(), "case {case}");
            assert_eq!(used, u32::from(done.used_bus()), "case {case}");
            assert_ne!(announced, NextCycle::Idle);
            count += 1;
        }
        assert_eq!(stepped.next_cycle(), NextCycle::Idle);
        assert_eq!(count, cycles, "case {case}");
        assert_eq!(stepped, blitter, "case {case}: {blit:?}");
        assert_eq!(stepped_ram, ram, "case {case}: {blit:?}");
    }
}
