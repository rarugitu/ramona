//! The record of accesses that deserve a second look
//! (`machine::access`): what goes into it and what does not.

mod common;
mod machine_common;

use ramona_core::agnus::ChipSet;
use ramona_core::machine::access::{AccessKind, ChipEvent, ChipWriter, RegisterUse, register_use};

use common::asm::{clr, move_, nop, tst};
use common::{Ea, Sz};
use machine_common::{Asm, CIAA, CUSTOM, ROM, SLOW, a500_with, reg, run_to};

#[test]
fn the_register_table_follows_the_summary_of_the_manual() {
    use RegisterUse::{Read, Strobe, Unused, Write};
    // HRM Appendix B, with the read/write column of each entry.
    let ocs = |offset| register_use(offset, ChipSet::Ocs);
    for offset in (0x000..=0x01E).step_by(2) {
        assert_eq!(ocs(offset), Read, "{offset:#05X}");
    }
    for (offset, expected) in [
        (reg::DSKPTH, Write),
        (reg::DSKLEN, Write),
        (reg::POTGO, Write),
        (0x036, Write),  // JOYTEST
        (0x038, Strobe), // STREQU
        (0x03E, Strobe), // STRLONG
        (reg::BLTCON0, Write),
        (reg::BLTSIZE, Write),
        (0x05A, Unused), // BLTCON0L is of the Enhanced Chip Set
        (0x066, Write),  // BLTDMOD
        (0x068, Unused),
        (0x074, Write), // BLTADAT
        (0x076, Unused),
        (0x07C, Unused), // DENISEID
        (reg::DSKSYNC, Write),
        (reg::COPJMP1, Strobe),
        (0x08A, Strobe), // COPJMP2
        (reg::DMACON, Write),
        (reg::INTENA, Write),
        (reg::INTREQ, Write),
        (reg::ADKCON, Write),
        (0x0A0, Write), // AUD0LCH
        (0x0AA, Write), // AUD0DAT
        (0x0AC, Unused),
        (0x0AE, Unused),
        (0x0DA, Write), // AUD3DAT
        (0x0DC, Unused),
        (0x0E0, Write), // BPL1PTH
        (0x0F6, Write), // BPL6PTL
        (0x0F8, Unused),
        (reg::BPLCON0, Write),
        (0x106, Unused), // BPLCON3
        (reg::BPL1MOD, Write),
        (0x10C, Unused),
        (0x11A, Write), // BPL6DAT
        (0x11C, Unused),
        (0x120, Write), // SPR0PTH
        (0x17E, Write), // SPR7DATB
        (reg::COLOR00, Write),
        (0x1BE, Write),  // COLOR31
        (0x1C0, Unused), // HTOTAL
        (0x1DC, Unused), // BEAMCON0
        (0x1E6, Unused),
        (0x1FE, Unused), // the address of the Copper's no-operation
    ] {
        assert_eq!(ocs(offset), expected, "{offset:#05X}");
        assert_eq!(ocs(offset | 1), expected, "the low byte of {offset:#05X}");
    }
    let ecs = |offset| register_use(offset, ChipSet::Ecs);
    for offset in [
        0x05A, 0x05C, 0x05E, 0x078, 0x106, 0x1C0, 0x1CE, 0x1DC, 0x1E4,
    ] {
        assert_eq!(ecs(offset), Write, "{offset:#05X}");
    }
    assert_eq!(ecs(0x07C), Read);
    assert_eq!(ecs(0x1D0), Unused);
    assert_eq!(ecs(0x1E6), Unused);
    // The registers of the AGA chips, which the others do not have.
    let aga = |offset| register_use(offset, ChipSet::Aga);
    for offset in (0..0x200).step_by(2) {
        let new = matches!(
            offset,
            0x0F8..=0x0FE | 0x10C | 0x10E | 0x11C | 0x11E | 0x1FC
        );
        if new {
            assert_eq!((ecs(offset), aga(offset)), (Unused, Write), "{offset:#05X}");
        } else {
            assert_eq!(aga(offset), ecs(offset), "{offset:#05X}");
        }
    }
    // Everything that is not an enhanced register is the same in both.
    for offset in (0..0x200).step_by(2) {
        if ocs(offset) != Unused {
            assert_eq!(ocs(offset), ecs(offset), "{offset:#05X}");
        }
    }
}

#[test]
fn nothing_is_recorded_unless_it_is_asked_for() {
    let mut asm = Asm::new();
    asm.put(tst(Sz::W, Ea::AbsL(0x20_0000)));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 10);
    assert!(machine.access_log().is_none());
    // And a machine that records runs exactly like one that does not.
    let mut recording = a500_with(&asm);
    recording.record_accesses(true);
    run_to(&mut recording, end, 10);
    assert_eq!(recording.clock(), machine.clock());
    assert_eq!(recording.access_log().unwrap().records().len(), 1);
    recording.record_accesses(false);
    assert!(recording == machine);
}

#[test]
fn accesses_are_recorded_with_address_kind_count_and_program_counter() {
    let mut asm = Asm::new();
    asm.boot();
    // What a program does all the time, and is not recorded.
    asm.custom(reg::COLOR00, 0x0123);
    asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x01E), Ea::D(0)));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::COPJMP1)),
        Ea::D(0),
    ));
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(0)));
    asm.write_w(0x1234, SLOW + 0x100);
    asm.put(nop());
    // No device: two reads and a write in one block, a read in another.
    let unmapped = asm.here();
    asm.put(tst(Sz::W, Ea::AbsL(0x20_0010)));
    asm.put(tst(Sz::B, Ea::AbsL(0x20_FFFF)));
    asm.write_w(0, 0x20_0004);
    asm.put(tst(Sz::W, Ea::AbsL(0xE8_0000)));
    // The ROM written to.
    let rom_write = asm.here();
    asm.write_w(0, ROM + 0x10);
    // A write-only register read (INTENA instead of INTENAR), twice, the
    // second time through a repetition of the register block.
    let wrong_way = asm.here();
    asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x09A), Ea::D(0)));
    asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x29A), Ea::D(0)));
    // A read-only register written, an unused address read and written.
    let read_only = asm.here();
    asm.write_w(0, CUSTOM + 0x006);
    let unused = asm.here();
    asm.put(tst(Sz::W, Ea::AbsL(CUSTOM + 0x1C0)));
    asm.write_w(0, CUSTOM + 0x1DC);
    // CLR reads before it writes (HRM chapter 1 warns of it): the read is
    // one of a write-only register.
    let clear = asm.here();
    asm.put(clr(Sz::W, Ea::AbsL(CUSTOM + u32::from(reg::COLOR00))));
    asm.custom(reg::COLOR00, 0x0000);
    asm.custom(reg::COLOR00, 0x0FFF);
    let end = asm.here();
    asm.halt();

    let mut machine = a500_with(&asm);
    machine.record_accesses(true);
    run_to(&mut machine, end, 2000);
    let log = machine.access_log().unwrap();
    let records = log.records();
    let summary: Vec<_> = records
        .iter()
        .map(|r| (r.kind, r.first_address, r.count, r.first_pc))
        .collect();
    assert_eq!(
        summary,
        [
            (AccessKind::UnmappedRead, 0x20_0010, 2, unmapped),
            (AccessKind::UnmappedWrite, 0x20_0004, 1, unmapped + 12),
            (AccessKind::UnmappedRead, 0xE8_0000, 1, unmapped + 20),
            (AccessKind::RomWrite, ROM + 0x10, 1, rom_write),
            (
                AccessKind::WriteOnlyRegisterRead,
                CUSTOM + 0x09A,
                2,
                wrong_way
            ),
            (
                AccessKind::ReadOnlyRegisterWrite,
                CUSTOM + 0x006,
                1,
                read_only
            ),
            (AccessKind::UnusedRegisterRead, CUSTOM + 0x1C0, 1, unused),
            (
                AccessKind::UnusedRegisterWrite,
                CUSTOM + 0x1DC,
                1,
                unused + 6
            ),
            (AccessKind::WriteOnlyRegisterRead, CUSTOM + 0x180, 1, clear),
        ]
    );
    assert_eq!(
        (records[0].lowest, records[0].highest),
        (0x20_0010, 0x20_FFFF)
    );
    assert_eq!(log.count(AccessKind::UnmappedRead), 3);
    assert_eq!(log.count(AccessKind::WriteOnlyRegisterRead), 3);
    assert!(
        records
            .windows(2)
            .all(|w| w[0].first_clock <= w[1].first_clock)
    );
    // The background colours the processor wrote, each change once.
    let colours: Vec<u16> = log.background_writes().iter().map(|w| w.colour).collect();
    assert_eq!(colours, [0x123, 0x000, 0xFFF]);
    assert_eq!(log.background_writes()[2].pc, clear + 6 + 8);
    assert_eq!(log.background_writes_dropped(), 0);
    assert!(!log.is_empty());
    // Switching the record on again empties it.
    machine.record_accesses(true);
    assert!(machine.access_log().unwrap().is_empty());
}

#[test]
fn a_program_that_walks_through_empty_space_fills_a_bounded_record() {
    // A read every 4 KB through the whole address space above the ROM
    // overlay: thousands of accesses, 256 lines at most per kind.
    let mut asm = Asm::new();
    asm.put(common::asm::lea(Ea::AbsL(0x20_0000), 0));
    let top = asm.here();
    asm.put(tst(Sz::W, Ea::Ind(0)));
    asm.put(common::asm::adda(Sz::L, Ea::Imm(0x1000), 0));
    asm.put(common::asm::cmpa(Sz::L, Ea::Imm(0xA0_0000), 0));
    asm.branch(machine_common::cc::NE, top);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    machine.record_accesses(true);
    run_to(&mut machine, end, 100_000);
    let log = machine.access_log().unwrap();
    assert_eq!(log.count(AccessKind::UnmappedRead), 0x800);
    let records = log.records();
    assert_eq!(records.len(), 0x80);
    assert!(records.iter().all(|r| r.count == 16 && r.first_pc == top));
}

#[test]
fn the_watch_keeps_the_register_accesses_of_a_stretch_of_program() {
    let mut asm = Asm::new();
    asm.put(nop());
    let from = asm.here();
    asm.custom(reg::COLOR00, 0x0ABC);
    asm.put(move_(Sz::W, Ea::AbsL(CUSTOM + 0x01C), Ea::D(0))); // INTENAR
    asm.write_b(0x03, CIAA + 0x200);
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(1)));
    // Memory is not a register.
    asm.write_w(0x1234, SLOW + 0x100);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, from, 10);
    // The watch switches the record on by itself.
    machine.watch_io(true);
    run_to(&mut machine, end, 10);
    let log = machine.access_log().unwrap();
    let seen: Vec<_> = log
        .io_accesses()
        .iter()
        .map(|a| (a.address, a.write, a.byte, a.value, a.pc))
        .collect();
    assert_eq!(
        seen,
        [
            (CUSTOM + 0x180, true, false, 0x0ABC, from),
            (CUSTOM + 0x01C, false, false, 0x0000, from + 8),
            (CIAA + 0x200, true, true, 0x0003, from + 14),
            // The port register is 0 after a reset: the two output bits
            // read low.
            (CIAA, false, true, 0x00FC, from + 22),
        ]
    );
    let clocks: Vec<u64> = log.io_accesses().iter().map(|a| a.clock).collect();
    assert!(clocks.windows(2).all(|w| w[0] < w[1]));
    // Off again: the list is gone, the record stays.
    machine.watch_io(false);
    assert!(machine.access_log().unwrap().io_accesses().is_empty());
    // A long stretch fills the list and no more.
    let mut asm = Asm::new();
    let top = asm.here();
    asm.put(tst(Sz::B, Ea::AbsL(CIAA)));
    asm.branch(machine_common::cc::T, top);
    let mut machine = a500_with(&asm);
    machine.watch_io(true);
    machine.run_frame();
    machine.run_frame();
    let kept = machine.access_log().unwrap().io_accesses().len();
    assert_eq!(kept, ramona_core::machine::access::IO_ACCESSES_KEPT);
}

#[test]
fn the_watch_of_blits_keeps_the_registers_of_every_blit() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::DMACON, 0x8240); // DMAEN, BLTEN
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0x0FF0);
    // A line of five pixels, then at once, without waiting for it, a clear
    // of three words by two rows.
    asm.custom(reg::BLTCON0, 0x4BCA);
    asm.custom(reg::BLTCON1, 0x0053);
    asm.custom_l(reg::BLTAPTH, 0xFFFC);
    asm.custom_l(reg::BLTCPTH, 0x1_0000);
    asm.custom_l(reg::BLTDPTH, 0x1_0000);
    asm.custom(reg::BLTAMOD, 0xFFF4);
    asm.custom(reg::BLTBMOD, 0x0004);
    asm.custom(reg::BLTCMOD, 40);
    asm.custom(reg::BLTDMOD, 42);
    let line = asm.here();
    asm.custom(reg::BLTSIZE, 5 << 6 | 2);
    asm.custom(reg::BLTCON1, 0);
    let clear = asm.here();
    asm.custom(reg::BLTSIZE, 2 << 6 | 3);
    let end = asm.here();
    asm.halt();

    let mut machine = a500_with(&asm);
    machine.record_accesses(true);
    run_to(&mut machine, end, 100_000);
    assert!(machine.access_log().unwrap().blits().is_empty());

    let mut machine = a500_with(&asm);
    machine.watch_blits(true);
    run_to(&mut machine, end, 100_000);
    let blits = machine.access_log().unwrap().blits();
    assert_eq!(blits.len(), 2);
    assert_eq!(blits[0].control, [0x4BCA, 0x0053]);
    assert_eq!(blits[0].masks, [0xFFFF, 0x0FF0]);
    assert_eq!(blits[0].pointers, [0xFFFC, 0, 0x1_0000, 0x1_0000]);
    assert_eq!(blits[0].modulos, [0xFFF4, 0x0004, 40, 42]);
    assert_eq!((blits[0].width, blits[0].height), (2, 5));
    assert_eq!((blits[0].pc, blits[0].while_running), (line, false));
    assert_eq!((blits[1].width, blits[1].height), (3, 2));
    assert_eq!((blits[1].pc, blits[1].while_running), (clear, true));
    assert!(blits[0].clock < blits[1].clock);
}

#[test]
fn the_watch_of_chip_memory_says_who_wrote() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::DMACON, 0x8240); // DMAEN, BLTEN
    asm.write_w(1, 0x1_0FFE); // just outside
    let first = asm.here();
    asm.write_l(1, 0x1_1000);
    asm.write_w(1, 0x1_1004);
    let length = asm.here();
    asm.custom(reg::DSKLEN, 0x4000);
    asm.custom(reg::BLTCON0, 0x01FF);
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom_l(reg::BLTDPTH, 0x1_10F8);
    asm.custom(reg::BLTSIZE, 1 << 6 | 8); // eight words, four of them inside
    let location = asm.here();
    asm.custom(reg::COP1LCH + 2, 0x2000);
    let end = asm.here();
    asm.halt();

    let mut machine = a500_with(&asm);
    machine.watch_chip_memory(Some((0x1_1000, 0x1_10FF)));
    run_to(&mut machine, end, 100_000);
    machine.run_frame();
    let events = machine.access_log().unwrap().chip_events();
    assert_eq!(events.len(), 4, "{events:?}");
    let writes: Vec<_> = events
        .iter()
        .filter_map(|event| match *event {
            ChipEvent::Write {
                writer,
                first,
                last,
                count,
                pc,
                ..
            } => Some((writer, first, last, count, pc)),
            _ => None,
        })
        .collect();
    assert_eq!(
        writes[0],
        (ChipWriter::Processor, 0x1_1000, 0x1_1004, 3, first)
    );
    let (writer, from, to, count, _) = writes[1];
    assert_eq!(
        (writer, from, to, count),
        (ChipWriter::Blitter, 0x1_10F8, 0x1_10FE, 4)
    );
    assert!(events.iter().any(|event| matches!(
        *event,
        ChipEvent::DiskLength { value: 0x4000, pc, .. } if pc == length
    )));
    assert!(events.iter().any(|event| matches!(
        *event,
        ChipEvent::CopperLocation { location: [0x2000, 0], by_copper: false, pc, .. }
            if pc == location
    )));
}

#[test]
fn the_watch_of_chosen_registers_joins_the_reads_of_a_loop() {
    let mut asm = Asm::new();
    asm.custom(reg::COLOR00, 0x0123); // not watched
    let top = asm.here();
    asm.put(tst(Sz::W, Ea::AbsL(CUSTOM + 0x006))); // VHPOSR
    asm.put(tst(Sz::B, Ea::AbsL(CIAA)));
    asm.branch(machine_common::cc::T, top);
    let mut machine = a500_with(&asm);
    machine.watch_registers(&[(CUSTOM + 0x004, CUSTOM + 0x007), (CIAA, CIAA)]);
    machine.run_frame();
    let runs = machine.access_log().unwrap().register_runs();
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!((runs[0].address, runs[1].address), (CUSTOM + 0x006, CIAA));
    let beam = &runs[0];
    assert_eq!((beam.pc, beam.write), (top, false));
    assert!(beam.count > 1000 && beam.count.abs_diff(runs[1].count) <= 1);
    // A whole field went by: every value of V7 to V0 was there.
    assert!(beam.lowest < 0x0100 && beam.highest >= 0xFF00);
    assert!(beam.clocks.0 < beam.clocks.1);
    machine.watch_registers(&[]);
    assert!(machine.access_log().unwrap().register_runs().is_empty());
}
