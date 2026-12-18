//! DMACON, the register interface and the pointer registers.
//!
//! Sources: Hardware Reference Manual chapter 7, "DMA Control" (Table 7-6)
//! and "Setting and Clearing Bits"; Appendix B (which chip has which
//! register); Appendix A and C (pointer widths).

#[path = "agnus_common/mod.rs"]
mod common;

use common::Machine;
use ramona_core::agnus::dma::{
    DMAF_AUD0EN, DMAF_AUD3EN, DMAF_BBUSY, DMAF_BLTEN, DMAF_BLTPRI, DMAF_BPLEN, DMAF_BZERO,
    DMAF_COPEN, DMAF_DMAEN, DMAF_DSKEN, DMAF_SETCLR, DMAF_SPREN,
};
use ramona_core::agnus::{Agnus, ChipSet, VideoStandard, reg};

#[test]
fn dmacon_bit_values() {
    // Table 7-6.
    assert_eq!(DMAF_SETCLR, 1 << 15);
    assert_eq!(DMAF_BBUSY, 1 << 14);
    assert_eq!(DMAF_BZERO, 1 << 13);
    assert_eq!(DMAF_BLTPRI, 1 << 10);
    assert_eq!(DMAF_DMAEN, 1 << 9);
    assert_eq!(DMAF_BPLEN, 1 << 8);
    assert_eq!(DMAF_COPEN, 1 << 7);
    assert_eq!(DMAF_BLTEN, 1 << 6);
    assert_eq!(DMAF_SPREN, 1 << 5);
    assert_eq!(DMAF_DSKEN, 1 << 4);
    assert_eq!(DMAF_AUD3EN, 1 << 3);
    assert_eq!(DMAF_AUD0EN, 1 << 0);
}

#[test]
fn dmacon_set_and_clear() {
    // "When you wish to set a bit (make it a 1), you must place a 1 in the
    // position you want to set and a 1 into position 15. When you wish to
    // clear a bit (make it a 0), you must place a 1 in the position you wish
    // to clear and a 0 into position 15. ... Positions 14-0 that have 0 value
    // will not be affected".
    let mut agnus = Agnus::default();
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0));
    agnus.write_register(reg::DMACON, DMAF_SETCLR | DMAF_COPEN | DMAF_BPLEN);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x0180));
    agnus.write_register(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x0380));
    agnus.write_register(reg::DMACON, DMAF_COPEN);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x0300));
    // Clearing with no bit selected, and setting with none, change nothing.
    agnus.write_register(reg::DMACON, 0x0000);
    agnus.write_register(reg::DMACON, DMAF_SETCLR);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x0300));
    // All eleven control bits.
    agnus.write_register(reg::DMACON, 0xFFFF);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x07FF));
    assert_eq!(agnus.dmacon(), 0x07FF);
    agnus.write_register(reg::DMACON, 0x7FFF);
    assert_eq!(agnus.read_register(reg::DMACONR), Some(0x0000));
}

#[test]
fn dmaconr_shows_the_blitter_status() {
    // Bits 14 and 13 are "read-only": a write does not set them, the blitter
    // does.
    let mut agnus = Agnus::default();
    agnus.write_register(
        reg::DMACON,
        DMAF_SETCLR | DMAF_BBUSY | DMAF_BZERO | DMAF_BLTEN,
    );
    assert_eq!(agnus.dmaconr(), DMAF_BLTEN);
    agnus.set_blitter_status(true, false);
    assert_eq!(agnus.dmaconr(), DMAF_BLTEN | DMAF_BBUSY);
    agnus.set_blitter_status(false, true);
    assert_eq!(agnus.dmaconr(), DMAF_BLTEN | DMAF_BZERO);
    agnus.set_blitter_status(true, true);
    assert_eq!(
        agnus.read_register(reg::DMACONR),
        Some(DMAF_BLTEN | DMAF_BBUSY | DMAF_BZERO)
    );
    // Clearing them by a write does not work either.
    agnus.write_register(reg::DMACON, DMAF_BBUSY | DMAF_BZERO);
    assert_eq!(agnus.dmaconr(), DMAF_BLTEN | DMAF_BBUSY | DMAF_BZERO);
}

#[test]
fn master_enable_gates_every_channel() {
    // Bit 9: "This is a master DMA enable bit. It enables the DMA for all of
    // the channels at bits 8-0."
    let mut agnus = Agnus::default();
    agnus.write_register(
        reg::DMACON,
        DMAF_SETCLR | DMAF_BPLEN | DMAF_BLTEN | DMAF_AUD0EN,
    );
    assert!(!agnus.dma_enabled(DMAF_BPLEN));
    assert!(!agnus.dma_enabled(DMAF_BLTEN));
    assert!(!agnus.dma_enabled(DMAF_AUD0EN));
    agnus.write_register(reg::DMACON, DMAF_SETCLR | DMAF_DMAEN);
    assert!(agnus.dma_enabled(DMAF_BPLEN));
    assert!(agnus.dma_enabled(DMAF_BLTEN));
    assert!(agnus.dma_enabled(DMAF_AUD0EN));
    assert!(!agnus.dma_enabled(DMAF_SPREN));
    assert!(!agnus.dma_enabled(DMAF_DSKEN));
    // The blitter-nasty bit is not a DMA channel.
    assert!(!agnus.blitter_nasty());
    agnus.write_register(reg::DMACON, DMAF_SETCLR | DMAF_BLTPRI);
    assert!(agnus.blitter_nasty());
}

#[test]
fn only_three_registers_read() {
    let mut agnus = Agnus::default();
    for offset in (0..0x200).step_by(2) {
        let value = agnus.read_register(offset);
        let readable = matches!(offset, reg::DMACONR | reg::VPOSR | reg::VHPOSR);
        assert_eq!(value.is_some(), readable, "register {offset:#05x}");
    }
}

#[test]
fn register_ownership() {
    // Appendix B, chip column. Agnus (A): the pointers and locations, the
    // Copper registers, the display window and data fetch registers, the
    // modulos, the beam registers. Shared with Agnus (A D, A D P): DMACON,
    // BPLCON0, SPRxPOS, SPRxCTL.
    let agnus = Agnus::default();
    let owned = [
        0x002, 0x004, 0x006, 0x020, 0x022, 0x028, 0x02A, 0x02C, 0x02E, 0x080, 0x082, 0x084, 0x086,
        0x088, 0x08A, 0x08C, 0x08E, 0x090, 0x092, 0x094, 0x096, 0x0A0, 0x0A2, 0x0B0, 0x0B2, 0x0C0,
        0x0C2, 0x0D0, 0x0D2, 0x0E0, 0x0E2, 0x0F4, 0x0F6, 0x100, 0x108, 0x10A, 0x120, 0x122, 0x13C,
        0x13E, 0x140, 0x142, 0x178, 0x17A,
    ];
    for offset in owned {
        assert!(agnus.owns_register(offset), "register {offset:#05x}");
    }
    // Denise and Paula registers, and those of the blitter, which is a
    // module of its own.
    let foreign = [
        0x000, 0x008, 0x00A, 0x00E, 0x010, 0x018, 0x01C, 0x01E, 0x024, 0x026, 0x030, 0x034, 0x038,
        0x03A, 0x03C, 0x03E, 0x040, 0x042, 0x044, 0x048, 0x050, 0x058, 0x060, 0x064, 0x070, 0x074,
        0x07E, 0x098, 0x09A, 0x09C, 0x09E, 0x0A4, 0x0A6, 0x0A8, 0x0AA, 0x0D4, 0x0DA, 0x102, 0x104,
        0x110, 0x112, 0x11A, 0x144, 0x146, 0x17C, 0x17E, 0x180, 0x1BE, 0x1FE,
    ];
    for offset in foreign {
        assert!(!agnus.owns_register(offset), "register {offset:#05x}");
    }
    // The ECS registers exist on an ECS chip only (Appendix C register map).
    let ecs = Agnus::new(VideoStandard::Pal, ChipSet::Ecs);
    for offset in [
        0x1C0, 0x1C2, 0x1C4, 0x1C6, 0x1C8, 0x1CA, 0x1CC, 0x1CE, 0x1DC, 0x1DE, 0x1E0, 0x1E2, 0x1E4,
    ] {
        assert!(!agnus.owns_register(offset), "register {offset:#05x}");
        assert!(ecs.owns_register(offset), "register {offset:#05x}");
    }
}

#[test]
fn pointers_hold_three_high_bits_and_fifteen_low_bits() {
    // Appendix A, BPLxPTH/BPLxPTL: "high 3 bits", "low 15 bits"; "The lowest
    // bit of all pointers must be written as zero."
    let mut machine = Machine::pal();
    machine.write(reg::BPL1PTH, 0xFFFF);
    machine.write(reg::BPL1PTH + 2, 0xFFFF);
    assert_eq!(machine.agnus.bitplane_pointer(1), 0x0007_FFFE);
    machine.write_pointer(reg::BPL1PTH + 4 * 5, 0x0002_1000);
    assert_eq!(machine.agnus.bitplane_pointer(6), 0x0002_1000);
    assert_eq!(machine.agnus.bitplane_pointer(2), 0);
    machine.write_pointer(reg::SPR0PTH + 4 * 7, 0x0012_5001);
    assert_eq!(machine.agnus.sprite(7).pointer, 0x0002_5000);
    machine.write_pointer(reg::COP1LCH, 0x00FF_1234);
    machine.write_pointer(reg::COP2LCH, 0x0001_0000);
    assert_eq!(machine.agnus.copper().location, [0x0007_1234, 0x0001_0000]);
    machine.write_pointer(reg::DSKPTH, 0x0004_0002);
    assert_eq!(machine.agnus.disk_pointer(), 0x0004_0002);
    machine.agnus.set_disk_pointer(0x0008_0000);
    assert_eq!(machine.agnus.disk_pointer(), 0);
    for channel in 0..4u16 {
        machine.write_pointer(
            reg::AUD0LCH + 0x10 * channel,
            0x0003_0000 + u32::from(channel) * 0x100,
        );
    }
    for channel in 0..4usize {
        assert_eq!(
            machine.agnus.audio_location(channel),
            0x0003_0000 + channel as u32 * 0x100
        );
    }
    // A long-word write is the high word followed by the low word; each half
    // leaves the other alone.
    machine.write(reg::BPL1PTH, 0x0001);
    assert_eq!(machine.agnus.bitplane_pointer(1), 0x0001_FFFE);
    machine.write(reg::BPL1PTH + 2, 0x0010);
    assert_eq!(machine.agnus.bitplane_pointer(1), 0x0001_0010);
}

#[test]
fn ecs_pointers_hold_five_high_bits() {
    // Appendix C, "Other ECS Modifications": "high 5 bits, was 3 bits".
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Ecs);
    assert_eq!(machine.agnus.pointer_mask(), 0x001F_FFFE);
    machine.write_pointer(reg::COP1LCH, 0xFFFF_FFFF);
    assert_eq!(machine.agnus.copper().location[0], 0x001F_FFFE);
    machine.write_pointer(reg::BPL1PTH, 0x0012_3456);
    assert_eq!(machine.agnus.bitplane_pointer(1), 0x0012_3456);
    machine.write_pointer(reg::DSKPTH, 0x001F_0000);
    assert_eq!(machine.agnus.disk_pointer(), 0x001F_0000);
    assert_eq!(Agnus::default().pointer_mask(), 0x0007_FFFE);
}

#[test]
fn writes_to_other_chips_registers_change_nothing() {
    let mut agnus = Agnus::default();
    let before = agnus.clone();
    for offset in [
        0x000u16, 0x040, 0x058, 0x09A, 0x09C, 0x0A4, 0x0AA, 0x102, 0x110, 0x144, 0x180, 0x1DC,
        0x1E4,
    ] {
        agnus.write_register(offset, 0xFFFF);
    }
    assert_eq!(agnus, before);
}

#[test]
fn vertical_display_window() {
    // Chapter 3, Table 3-9 and "Setting the Display Window Stopping
    // Position": VSTART is bits 15-8 of DIWSTRT; VSTOP is bits 15-8 of
    // DIWSTOP with "the MSB of the stop position ... the complement of the
    // next MSB". PAL: DIWSTRT $2C81, DIWSTOP $2CC1 (VSTOP = $12C). NTSC:
    // DIWSTOP $F4C1 (VSTOP = $F4).
    let open_lines = |standard, diwstrt, diwstop| {
        let mut machine = Machine::new(standard, ChipSet::Ocs);
        machine.write(reg::DIWSTRT, diwstrt);
        machine.write(reg::DIWSTOP, diwstop);
        let mut open = Vec::new();
        loop {
            if machine.agnus.vertical_window_open() {
                open.push(machine.agnus.beam().0);
            }
            machine.run_line();
            if machine.agnus.beam().0 == 0 {
                return open;
            }
        }
    };
    let pal = open_lines(VideoStandard::Pal, 0x2C81, 0x2CC1);
    assert_eq!(pal, (0x2C..0x12C).collect::<Vec<u16>>());
    assert_eq!(pal.len(), 256);
    let ntsc = open_lines(VideoStandard::Ntsc, 0x2C81, 0xF4C1);
    assert_eq!(ntsc, (0x2C..0xF4).collect::<Vec<u16>>());
    assert_eq!(ntsc.len(), 200);
    // Table 3-9, possible values: VSTOP from $80 to $7F (= $17F).
    let low = open_lines(VideoStandard::Pal, 0x0000, 0x8000);
    assert_eq!(low, (0..0x80).collect::<Vec<u16>>());
    let high = open_lines(VideoStandard::Pal, 0xFF00, 0x7F00);
    assert_eq!(high, (0xFF..312).collect::<Vec<u16>>());
}

#[test]
fn ecs_diwhigh_gives_the_window_its_high_bits() {
    // Appendix C, "Display Window Specification": DIWHIGH "written last in a
    // sequence of setting the display window ... sets direct start and stop
    // positions anywhere on the screen"; if it is not written, "the old
    // scheme ... holds".
    let mut machine = Machine::new(VideoStandard::Pal, ChipSet::Ecs);
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0x2CC1);
    machine.run_to(0x12B, 0);
    assert!(machine.agnus.vertical_window_open());
    machine.run_to(0x12C, 0);
    assert!(!machine.agnus.vertical_window_open());
    // Start at $105, stop at $110.
    machine.run_to(0, 0);
    machine.write(reg::DIWSTRT, 0x0581);
    machine.write(reg::DIWSTOP, 0x10C1);
    machine.write(reg::DIWHIGH, 0x0101);
    machine.run_to(0x104, 0);
    assert!(!machine.agnus.vertical_window_open());
    machine.run_to(0x105, 0);
    assert!(machine.agnus.vertical_window_open());
    machine.run_to(0x10F, 0);
    assert!(machine.agnus.vertical_window_open());
    machine.run_to(0x110, 0);
    assert!(!machine.agnus.vertical_window_open());
}
