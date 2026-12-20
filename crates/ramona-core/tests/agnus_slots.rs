//! The allocation of the time slots of a line.
//!
//! The expected tables are written out from the Hardware Reference Manual,
//! chapter 6, "Blitter Operations and System DMA": Figure 6-9, "DMA Time
//! Slot Allocation" (book page 195), Figure 6-11, "Time Slots Used by a Six
//! Bitplane Display", and Figure 6-12, "Time Slots Used by a High Resolution
//! Display" (both book page 197), read from page scans, and the text around
//! them. Also chapter 3 ("Telling the System How to Fetch and Display Data",
//! "Maximum Display Window Size", "Specifying Data Fetch in Horizontal
//! Scrolling") and Appendix A (BPLxDAT, DDFSTRT).

#[path = "agnus_common/mod.rs"]
mod common;

use common::{Machine, Random};
use ramona_core::agnus::dma::{
    AUDIO_SLOTS, DISK_SLOTS, DMAF_AUD0EN, DMAF_AUD1EN, DMAF_AUD2EN, DMAF_AUD3EN, DMAF_BPLEN,
    DMAF_COPEN, DMAF_DMAEN, DMAF_DSKEN, DMAF_SPREN, REFRESH_SLOTS, sprite_slots,
};
use ramona_core::agnus::{
    ChipSet, FetchMode, FetchWindow, LineSettings, Resolution, Slot, VideoStandard, copper_can_use,
    reg, slot_kind,
};

const ALL_AUDIO: u16 = DMAF_AUD0EN | DMAF_AUD1EN | DMAF_AUD2EN | DMAF_AUD3EN;
const ALL_DMA: u16 = DMAF_DMAEN | DMAF_BPLEN | DMAF_SPREN | DMAF_DSKEN | ALL_AUDIO;

/// One character per slot: `r` refresh, `d` disk, `a` audio, `s` sprite, a
/// digit for the bitplane, `c` Copper, `.` free.
fn letter(slot: Slot) -> char {
    match slot {
        Slot::Free => '.',
        Slot::Refresh => 'r',
        Slot::Disk => 'd',
        Slot::Audio(_) => 'a',
        Slot::Sprite(_) => 's',
        Slot::Bitplane(plane) => char::from(b'0' + plane),
        Slot::Copper => 'c',
    }
}

/// The slots of a line as a string.
fn line_string(settings: &LineSettings) -> String {
    (0..settings.line_length)
        .map(|h| letter(slot_kind(h, settings)))
        .collect()
}

/// Settings of a PAL line inside the display window with every DMA channel
/// on and all eight sprites fetching.
fn display_line(resolution: Resolution, planes: u8, ddfstrt: u16, ddfstop: u16) -> LineSettings {
    LineSettings {
        line_length: 227,
        dmacon: ALL_DMA,
        resolution,
        planes,
        fetch: FetchMode::Agnus,
        ddfstrt,
        ddfstop,
        bitplane_window: true,
        sprite_lines: 0xFF,
    }
}

fn count(settings: &LineSettings, wanted: impl Fn(Slot) -> bool) -> usize {
    (0..settings.line_length)
        .filter(|&h| wanted(slot_kind(h, settings)))
        .count()
}

/// Positions `$00` to `$37` of a line with all fixed channels busy: three of
/// the four refresh slots, three disk slots, four audio slots and sixteen
/// sprite slots, on the odd positions.
const FIXED: &str = ".r.r.r.d.d.d.a.a.a.a.s.s.s.s.s.s.s.s.s.s.s.s.s.s.s.s....";

/// Builds a whole line: the fixed part, `units` times a fetch unit of eight
/// slots from `$38` on, free slots up to `$E1`, and the refresh slot at
/// `$E2`.
fn standard_line(unit: &str, units: usize) -> String {
    assert_eq!(FIXED.len(), 0x38);
    assert_eq!(unit.len(), 8);
    let mut line = String::from(FIXED);
    line.push_str(&unit.repeat(units));
    while line.len() < 0xE2 {
        line.push('.');
    }
    line.push('r');
    assert_eq!(line.len(), 227);
    line
}

#[test]
fn fixed_slots_of_a_line_without_bitplanes() {
    // Chapter 6: "4 cycles for memory refresh, 3 cycles for disk DMA, 4
    // cycles for audio DMA (2 bytes per channel), 16 cycles for sprite DMA
    // (2 words per channel)".
    let settings = display_line(Resolution::Lores, 0, 0x38, 0xD0);
    assert_eq!(line_string(&settings), standard_line("........", 0));
    assert_eq!(count(&settings, |s| s == Slot::Refresh), 4);
    assert_eq!(count(&settings, |s| s == Slot::Disk), 3);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Audio(_))), 4);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 16);
    assert_eq!(count(&settings, Slot::is_free), 227 - 27);
    for sprite in 0..8 {
        assert_eq!(count(&settings, |s| s == Slot::Sprite(sprite)), 2);
    }
    // "The 68000 uses only the even-numbered memory access cycles": every
    // even position is free, up to the refresh slot that ends the line.
    for h in (0..0xE2).step_by(2) {
        assert_eq!(slot_kind(h, &settings), Slot::Free, "position {h:#x}");
    }
}

#[test]
fn fixed_slot_positions() {
    assert_eq!(REFRESH_SLOTS, [0x01, 0x03, 0x05]);
    assert_eq!(DISK_SLOTS, [0x07, 0x09, 0x0B]);
    assert_eq!(AUDIO_SLOTS, [0x0D, 0x0F, 0x11, 0x13]);
    let settings = display_line(Resolution::Lores, 0, 0x38, 0xD0);
    for h in REFRESH_SLOTS {
        assert_eq!(slot_kind(h, &settings), Slot::Refresh);
    }
    assert_eq!(slot_kind(0xE2, &settings), Slot::Refresh);
    for h in DISK_SLOTS {
        assert_eq!(slot_kind(h, &settings), Slot::Disk);
    }
    // Figure 6-9 labels the four audio boxes 0, 1, 2, 3.
    for (channel, h) in AUDIO_SLOTS.into_iter().enumerate() {
        assert_eq!(slot_kind(h, &settings), Slot::Audio(channel as u8));
    }
    // Sprites in rising order ("larger displays may block out one or more of
    // the highest-numbered sprites"), two slots each, from $15 to $33.
    for sprite in 0..8u8 {
        let slots = sprite_slots(sprite);
        assert_eq!(
            slots,
            [0x15 + 4 * u16::from(sprite), 0x17 + 4 * u16::from(sprite)]
        );
        for h in slots {
            assert_eq!(slot_kind(h, &settings), Slot::Sprite(sprite));
        }
    }
    assert_eq!(sprite_slots(7), [0x31, 0x33]);
}

#[test]
fn positions_drawn_in_figure_6_9() {
    // Typed in from the scan of Figure 6-9, position by position.
    let at = |settings: &LineSettings, positions: &[(u16, Slot)]| {
        for &(h, slot) in positions {
            assert_eq!(slot_kind(h, settings), slot, "position {h:#x}");
        }
    };
    // "320 mode Bit-Plane DMA, by plane": the cycle that starts at $38.
    let lores = display_line(Resolution::Lores, 6, 0x38, 0xD0);
    at(
        &lores,
        &[
            (0x38, Slot::Free),
            (0x39, Slot::Bitplane(4)),
            (0x3A, Slot::Bitplane(6)),
            (0x3B, Slot::Bitplane(2)),
            (0x3C, Slot::Free),
            (0x3D, Slot::Bitplane(3)),
            (0x3E, Slot::Bitplane(5)),
            (0x3F, Slot::Bitplane(1)),
            // "Normal Res. CYCLES 5-19 same as cycle 4"; the twentieth
            // begins at $D0.
            (0xD0, Slot::Free),
            (0xD1, Slot::Bitplane(4)),
            (0xD7, Slot::Bitplane(1)),
            (0xD8, Slot::Free),
        ],
    );
    // "640 mode Bit-Plane DMA, by plane": high-resolution cycle 1 starts at
    // $3C, cycle 38 at $D0.
    let hires = display_line(Resolution::Hires, 4, 0x3C, 0xD4);
    at(
        &hires,
        &[
            (0x3B, Slot::Free),
            (0x3C, Slot::Bitplane(4)),
            (0x3D, Slot::Bitplane(2)),
            (0x3E, Slot::Bitplane(3)),
            (0x3F, Slot::Bitplane(1)),
            (0x40, Slot::Bitplane(4)),
            (0xD0, Slot::Bitplane(4)),
            (0xD3, Slot::Bitplane(1)),
            // Forty words: cycle 40 ends before $DC.
            (0xDB, Slot::Bitplane(1)),
            (0xDC, Slot::Free),
        ],
    );
    // The top strip draws an early low-resolution fetch over the slots of
    // sprites 5 to 7: three slots of every four from $29 on.
    let wide = display_line(Resolution::Lores, 6, 0x28, 0xD0);
    at(
        &wide,
        &[
            (0x27, Slot::Sprite(4)),
            (0x28, Slot::Free),
            (0x29, Slot::Bitplane(4)),
            (0x2A, Slot::Bitplane(6)),
            (0x2B, Slot::Bitplane(2)),
            (0x2C, Slot::Free),
            (0x2D, Slot::Bitplane(3)),
            (0x2E, Slot::Bitplane(5)),
            (0x2F, Slot::Bitplane(1)),
            (0x31, Slot::Bitplane(4)),
            (0x33, Slot::Bitplane(2)),
        ],
    );
    // The fixed part of the line, as drawn: refresh one position before $0
    // and at $1, $3, $5; disk; audio 0 to 3; sprites 0 to 7.
    let mut expected = vec![Slot::Free; 227];
    expected[0xE2] = Slot::Refresh;
    for h in [0x01, 0x03, 0x05] {
        expected[h] = Slot::Refresh;
    }
    for h in [0x07, 0x09, 0x0B] {
        expected[h] = Slot::Disk;
    }
    for (channel, h) in [0x0D, 0x0F, 0x11, 0x13].into_iter().enumerate() {
        expected[h] = Slot::Audio(channel as u8);
    }
    for (index, h) in (0x15..=0x33).step_by(2).enumerate() {
        expected[h] = Slot::Sprite(index as u8 / 2);
    }
    let fixed = display_line(Resolution::Lores, 0, 0x38, 0xD0);
    let got: Vec<Slot> = (0..227).map(|h| slot_kind(h, &fixed)).collect();
    assert_eq!(got, expected);
}

#[test]
fn channels_without_dma_leave_their_slots_free() {
    // "If a device does not request one of its allocated time slots, the
    // slot is open for other uses."
    let mut settings = display_line(Resolution::Lores, 0, 0x38, 0xD0);
    // Master enable off: nothing but refresh.
    settings.dmacon = ALL_DMA & !DMAF_DMAEN;
    assert_eq!(count(&settings, |s| s == Slot::Refresh), 4);
    assert_eq!(count(&settings, Slot::is_free), 223);
    // Each channel by its own bit.
    settings.dmacon = ALL_DMA & !DMAF_DSKEN;
    assert_eq!(count(&settings, |s| s == Slot::Disk), 0);
    assert_eq!(count(&settings, Slot::is_free), 227 - 24);
    settings.dmacon = ALL_DMA & !DMAF_SPREN;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 0);
    for (channel, bit) in [DMAF_AUD0EN, DMAF_AUD1EN, DMAF_AUD2EN, DMAF_AUD3EN]
        .into_iter()
        .enumerate()
    {
        settings.dmacon = DMAF_DMAEN | bit;
        assert_eq!(count(&settings, |s| matches!(s, Slot::Audio(_))), 1);
        assert_eq!(count(&settings, |s| s == Slot::Audio(channel as u8)), 1);
    }
    // A sprite channel that has nothing to fetch on this line.
    settings.dmacon = ALL_DMA;
    settings.sprite_lines = 0b0000_0101;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 4);
    assert_eq!(count(&settings, |s| s == Slot::Sprite(0)), 2);
    assert_eq!(count(&settings, |s| s == Slot::Sprite(2)), 2);
}

#[test]
fn lores_whole_line_one_to_six_planes() {
    // Standard low-resolution fetch, DDFSTRT $38 and DDFSTOP $D0: twenty
    // units of eight slots, one word of each plane per unit.
    //
    // Figure 6-11 prints the timing cycle T to T+7 of six planes as: open,
    // 4, 6, 2, open, 3, 5, 1. With fewer planes the slots of the missing
    // ones stay open.
    let units = [
        ".......1", "...2...1", "...2.3.1", ".4.2.3.1", ".4.2.351", ".462.351",
    ];
    for (index, unit) in units.into_iter().enumerate() {
        let planes = index as u8 + 1;
        let settings = display_line(Resolution::Lores, planes, 0x38, 0xD0);
        assert_eq!(
            line_string(&settings),
            standard_line(unit, 20),
            "{planes} planes"
        );
    }
}

#[test]
fn lores_fetch_properties_from_the_manual() {
    for planes in 1..=6u8 {
        let settings = display_line(Resolution::Lores, planes, 0x38, 0xD0);
        // Chapter 6: "either 20 or 40 words will be fetched during the
        // horizontal line display time".
        for plane in 1..=6u8 {
            let words = count(&settings, |s| s == Slot::Bitplane(plane));
            assert_eq!(words, if plane <= planes { 20 } else { 0 });
        }
        let total = count(&settings, |s| matches!(s, Slot::Bitplane(_)));
        assert_eq!(total, 20 * usize::from(planes));
        // The fetch lies between $38 and the end of the unit that begins at
        // DDFSTOP.
        for h in 0..227 {
            if matches!(slot_kind(h, &settings), Slot::Bitplane(_)) {
                assert!((0x38..0xD8).contains(&h));
            }
        }
        // Appendix A, BPLxDAT: the word is output "whenever bitplane #1 is
        // written, indicating the completion of all bitplanes for that
        // word": plane 1 is the last slot of each unit.
        for unit in 0..20 {
            assert_eq!(slot_kind(0x38 + 8 * unit + 7, &settings), Slot::Bitplane(1));
        }
        // Chapter 6: "If the display contains four or fewer low resolution
        // bitplanes, the 68000 can be granted alternate memory cycles.
        // However, if there are more than four bitplanes, bitplane DMA will
        // begin to steal cycles from the 68000 during the display."
        let even_free = (0x38..0xD8u16)
            .step_by(2)
            .filter(|&h| slot_kind(h, &settings).is_free())
            .count();
        let expected = match planes {
            1..=4 => 80,
            5 => 60,
            // "bitplane DMA steals 50 percent of the open slots that the
            // processor might have used if there were only four bitplanes
            // displayed."
            _ => 40,
        };
        assert_eq!(even_free, expected, "{planes} planes");
        // All sixteen sprite slots are there: the normal fetch start leaves
        // the sprites alone.
        assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 16);
    }
}

#[test]
fn hires_whole_line_one_to_four_planes() {
    // Standard high-resolution fetch, DDFSTRT $3C and DDFSTOP $D4: twenty
    // units of eight slots from $3C on, two words of each plane per unit.
    //
    // Figure 6-12 prints the timing cycle T to T+7 as 4, 2, 3, 1, 4, 2, 3,
    // 1.
    let units = ["...1...1", ".2.1.2.1", ".231.231", "42314231"];
    for (index, unit) in units.into_iter().enumerate() {
        let planes = index as u8 + 1;
        let settings = display_line(Resolution::Hires, planes, 0x3C, 0xD4);
        let mut expected = String::from(FIXED);
        expected.push_str("....");
        expected.push_str(&unit.repeat(20));
        expected.push_str("......r");
        assert_eq!(expected.len(), 227);
        assert_eq!(line_string(&settings), expected, "{planes} planes");
    }
}

#[test]
fn hires_fetch_properties_from_the_manual() {
    for planes in 1..=4u8 {
        let settings = display_line(Resolution::Hires, planes, 0x3C, 0xD4);
        for plane in 1..=6u8 {
            let words = count(&settings, |s| s == Slot::Bitplane(plane));
            assert_eq!(words, if plane <= planes { 40 } else { 0 });
        }
        // Plane 1 ends each word of four slots.
        for word in 0..40 {
            assert_eq!(slot_kind(0x3C + 4 * word + 3, &settings), Slot::Bitplane(1));
        }
    }
    // Chapter 6: "If you specify four high resolution bitplanes (640 pixels
    // wide), bitplane DMA needs all of the available memory time slots
    // during the display time just to fetch the 40 data words for each line
    // of the four bitplanes (40 * 4 = 160 time slots). This effectively locks
    // out the 68000 (as well as the blitter or Copper)".
    let settings = display_line(Resolution::Hires, 4, 0x3C, 0xD4);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 160);
    for h in 0x3C..0xDC {
        assert!(
            matches!(slot_kind(h, &settings), Slot::Bitplane(_)),
            "position {h:#x}"
        );
    }
    // Chapter 6: "80 cycles for bitplane DMA (even- or odd-numbered slots
    // according to the display size used)": two high-resolution planes are
    // 80 slots, on alternate positions, and the 68000 keeps its own.
    let settings = display_line(Resolution::Hires, 2, 0x3C, 0xD4);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 80);
    for h in (0x3C..0xDCu16).step_by(2) {
        assert!(slot_kind(h, &settings).is_free());
        assert!(matches!(slot_kind(h + 1, &settings), Slot::Bitplane(_)));
    }
}

#[test]
fn free_slots_per_line() {
    // A PAL line of 227 slots with disk, audio and bitplane DMA on, no
    // sprite fetching: 4 refresh, 3 disk and 4 audio slots are gone, and one
    // slot per word and plane.
    let free = |resolution, planes, ddfstrt, ddfstop| {
        let mut settings = display_line(resolution, planes, ddfstrt, ddfstop);
        settings.sprite_lines = 0;
        count(&settings, Slot::is_free)
    };
    assert_eq!(free(Resolution::Lores, 0, 0x38, 0xD0), 216);
    assert_eq!(free(Resolution::Lores, 1, 0x38, 0xD0), 196);
    assert_eq!(free(Resolution::Lores, 2, 0x38, 0xD0), 176);
    assert_eq!(free(Resolution::Lores, 3, 0x38, 0xD0), 156);
    assert_eq!(free(Resolution::Lores, 4, 0x38, 0xD0), 136);
    assert_eq!(free(Resolution::Lores, 5, 0x38, 0xD0), 116);
    assert_eq!(free(Resolution::Lores, 6, 0x38, 0xD0), 96);
    assert_eq!(free(Resolution::Hires, 1, 0x3C, 0xD4), 176);
    assert_eq!(free(Resolution::Hires, 2, 0x3C, 0xD4), 136);
    assert_eq!(free(Resolution::Hires, 3, 0x3C, 0xD4), 96);
    assert_eq!(free(Resolution::Hires, 4, 0x3C, 0xD4), 56);
    // With all eight sprites fetching, sixteen fewer.
    let settings = display_line(Resolution::Lores, 4, 0x38, 0xD0);
    assert_eq!(count(&settings, Slot::is_free), 120);

    // The slots the Copper and the 68000 can have (the even positions) on a
    // line of the standard displays: all 113 of them up to four
    // low-resolution or two high-resolution planes ($E2 is a refresh slot).
    let even_free = |resolution, planes, ddfstrt, ddfstop| {
        let settings = display_line(resolution, planes, ddfstrt, ddfstop);
        (0..227u16)
            .filter(|&h| copper_can_use(h) && slot_kind(h, &settings).is_free())
            .count()
    };
    assert_eq!(even_free(Resolution::Lores, 4, 0x38, 0xD0), 113);
    assert_eq!(even_free(Resolution::Lores, 5, 0x38, 0xD0), 93);
    assert_eq!(even_free(Resolution::Lores, 6, 0x38, 0xD0), 73);
    assert_eq!(even_free(Resolution::Hires, 2, 0x3C, 0xD4), 113);
    assert_eq!(even_free(Resolution::Hires, 3, 0x3C, 0xD4), 73);
    assert_eq!(even_free(Resolution::Hires, 4, 0x3C, 0xD4), 33);
}

#[test]
fn early_fetch_start_takes_sprite_slots() {
    let sprites_left = |ddfstrt| {
        let settings = display_line(Resolution::Lores, 1, ddfstrt, 0xD0);
        (0..8u8)
            .filter(|&sprite| count(&settings, |s| s == Slot::Sprite(sprite)) == 2)
            .collect::<Vec<u8>>()
    };
    // Chapter 3: "The normal data-fetch start for non-scrolled displays is
    // ($38). If horizontal scrolling is desired, then the data fetch must
    // start one word sooner (DDFSTRT = $0030). Incidentally, this will
    // disable sprite 7."
    assert_eq!(sprites_left(0x38), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(sprites_left(0x30), [0, 1, 2, 3, 4, 5, 6]);
    // Appendix A, DDFSTRT table: "Extra wide (max)" is H8-H4 = 00101, $28.
    assert_eq!(sprites_left(0x28), [0, 1, 2, 3, 4]);
    // Figure 6-9, note: "Data fetch cannot begin any sooner than cycle
    // $18. This allows the user to wipe out most of the sprites if desired
    // (by defining an extra-wide display) but leaves the audio and disk DMA
    // untouched."
    assert_eq!(sprites_left(0x18), [0]);
    let settings = display_line(Resolution::Lores, 6, 0x18, 0xD8);
    assert_eq!(count(&settings, |s| s == Slot::Disk), 3);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Audio(_))), 4);
    assert_eq!(count(&settings, |s| s == Slot::Refresh), 4);
    // A sprite is lost as a whole, never by half.
    for ddfstrt in (0x18..=0x38u16).step_by(4) {
        let settings = display_line(Resolution::Hires, 4, ddfstrt, 0xD4);
        for sprite in 0..8u8 {
            let slots = count(&settings, |s| s == Slot::Sprite(sprite));
            assert!(slots == 0 || slots == 2);
        }
    }
    // Without bitplane DMA on the line the sprites keep their slots.
    let mut settings = display_line(Resolution::Lores, 4, 0x18, 0xD0);
    settings.bitplane_window = false;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 16);
    let mut settings = display_line(Resolution::Lores, 4, 0x18, 0xD0);
    settings.dmacon &= !DMAF_BPLEN;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Sprite(_))), 16);
}

#[test]
fn words_fetched_per_line() {
    let words = |resolution, ddfstrt, ddfstop| {
        let settings = display_line(resolution, 1, ddfstrt, ddfstop);
        count(&settings, |s| s == Slot::Bitplane(1))
    };
    // Chapter 3: "DDFSTRT = DDFSTOP - (8 * (word count - 1)) for low
    // resolution, DDFSTRT = DDFSTOP - (4 * (word count - 2)) for high
    // resolution".
    assert_eq!(words(Resolution::Lores, 0x38, 0xD0), 20);
    assert_eq!(words(Resolution::Hires, 0x3C, 0xD4), 40);
    for count in 1..=20u16 {
        assert_eq!(
            words(Resolution::Lores, 0xD0 - 8 * (count - 1), 0xD0),
            usize::from(count)
        );
    }
    for count in (2..=40u16).step_by(2) {
        assert_eq!(
            words(Resolution::Hires, 0xD4 - 4 * (count - 2), 0xD4),
            usize::from(count)
        );
    }
    // Chapter 3, horizontal scrolling: "one extra data word per line",
    // "Data Fetch 21 words", DDFSTRT = $30.
    assert_eq!(words(Resolution::Lores, 0x30, 0xD0), 21);
    assert_eq!(words(Resolution::Hires, 0x34, 0xD4), 42);
    // Appendix A, DDFSTRT and DDFSTOP tables: narrow $40 and $C8, wide $30
    // and $D8.
    assert_eq!(words(Resolution::Lores, 0x40, 0xC8), 18);
    assert_eq!(words(Resolution::Lores, 0x30, 0xD8), 22);
    // Chapter 3, Table 3-14: with the hardware limits, $18 and $D8, "max
    // words fetched 25" in low resolution.
    assert_eq!(words(Resolution::Lores, 0x18, 0xD8), 25);
    // For high resolution the table has 49. The formula above gives 50, and
    // the last unit is fetched completely, as Figure 6-9 draws it (see
    // `FetchWindow::new`).
    assert_eq!(words(Resolution::Hires, 0x18, 0xD8), 50);
    assert_eq!(words(Resolution::Hires, 0x30, 0xD8), 44);
    assert_eq!(words(Resolution::Hires, 0x28, 0xD8), 46);
}

#[test]
fn a_stop_inside_a_unit_fetches_the_next_unit_too() {
    // "Amiga Intern", section 11.7: lines are divided "into sections of
    // eight bus cycles", and the fetch goes on "for eight bus cycles beyond"
    // the stop.
    let words = |resolution, ddfstrt, ddfstop| {
        let settings = display_line(resolution, 1, ddfstrt, ddfstop);
        count(&settings, |s| s == Slot::Bitplane(1))
    };
    assert_eq!(words(Resolution::Hires, 0x3C, 0xCC), 38);
    assert_eq!(words(Resolution::Hires, 0x3C, 0xD0), 40);
    assert_eq!(words(Resolution::Hires, 0x3C, 0xD4), 40);
    assert_eq!(words(Resolution::Lores, 0x38, 0xCC), 20);
    assert_eq!(words(Resolution::Lores, 0x38, 0xD4), 21);
    for start in (0x18..=0xD8u16).step_by(4) {
        for stop in (start..=0xD8).step_by(4) {
            let window = FetchWindow::new(start, stop).unwrap();
            assert_eq!((window.end - start) % 8, 0, "{start:X} {stop:X}");
            // Never past the end of the last unit the hardware stop allows.
            assert!(window.end <= 0xE0, "{start:X} {stop:X}");
            let limit = if (0xD8 - start) % 8 == 0 { 0xE0 } else { 0xDC };
            let beyond = (stop + 8).min(limit);
            assert!(
                (beyond..beyond + 8).contains(&window.end),
                "{start:X} {stop:X}"
            );
        }
    }
}

#[test]
fn fetch_window_limits() {
    // Table 3-14: "DDFSTRT (hw limits) $0018", "DDFSTOP (hw limits) $00D8".
    let window = FetchWindow::new;
    assert_eq!(
        window(0x38, 0xD0),
        Some(FetchWindow {
            start: 0x38,
            end: 0xD8
        })
    );
    assert_eq!(
        window(0x3C, 0xD4),
        Some(FetchWindow {
            start: 0x3C,
            end: 0xDC
        })
    );
    // A start before the limit is held at the limit.
    assert_eq!(window(0x00, 0xD0).unwrap().start, 0x18);
    assert_eq!(window(0x10, 0xD0).unwrap().start, 0x18);
    // A stop beyond the limit, or none in reach, ends at the hardware stop.
    assert_eq!(window(0x38, 0xF0).unwrap().end, 0xE0);
    assert_eq!(window(0x38, 0x20).unwrap().end, 0xE0);
    assert_eq!(window(0x38, 0xD8).unwrap().end, 0xE0);
    assert_eq!(window(0x18, 0xD8).unwrap().end, 0xE0);
    // The registers have a resolution of four colour clocks (Appendix A:
    // bits H8 to H3).
    assert_eq!(window(0x3B, 0xD3), window(0x38, 0xD0));
    // No bitplane slot ever lies in the refresh, disk or audio slots, or at
    // the end of the line.
    let mut random = Random(7);
    for _ in 0..2000 {
        let resolution = [Resolution::Lores, Resolution::Hires, Resolution::SuperHires]
            [random.below(3) as usize];
        let settings = display_line(
            resolution,
            random.below(8) as u8,
            random.below(0x100) as u16,
            random.below(0x100) as u16,
        );
        for h in 0..227u16 {
            if matches!(slot_kind(h, &settings), Slot::Bitplane(_)) {
                assert!((0x18..0xE0).contains(&h));
            }
        }
        assert_eq!(count(&settings, |s| s == Slot::Refresh), 4);
        assert_eq!(count(&settings, |s| s == Slot::Disk), 3);
        assert_eq!(count(&settings, |s| matches!(s, Slot::Audio(_))), 4);
    }
}

#[test]
fn no_bitplane_slots_without_bitplane_dma() {
    let mut settings = display_line(Resolution::Lores, 4, 0x38, 0xD0);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 80);
    settings.bitplane_window = false;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 0);
    settings.bitplane_window = true;
    settings.dmacon = ALL_DMA & !DMAF_BPLEN;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 0);
    settings.dmacon = ALL_DMA & !DMAF_DMAEN;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 0);
    settings.dmacon = ALL_DMA;
    settings.planes = 0;
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 0);
}

#[test]
fn ntsc_long_line_ends_with_the_refresh_slot() {
    let mut settings = display_line(Resolution::Lores, 4, 0x38, 0xD0);
    settings.line_length = 228;
    assert_eq!(slot_kind(0xE3, &settings), Slot::Refresh);
    assert_eq!(slot_kind(0xE2, &settings), Slot::Free);
    assert_eq!(count(&settings, |s| s == Slot::Refresh), 4);
    settings.line_length = 227;
    assert_eq!(slot_kind(0xE2, &settings), Slot::Refresh);
}

#[test]
fn ecs_superhires_two_planes_take_every_slot() {
    // Appendix C, "SuperHires Mode": "The maximum plane depth for a
    // SuperHires viewport is 2 bitplanes which saturates DMA bandwidth as
    // much as FOUR Hires bitplanes."
    let settings = display_line(Resolution::SuperHires, 2, 0x3C, 0xD4);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 160);
    assert_eq!(count(&settings, |s| s == Slot::Bitplane(1)), 80);
    assert_eq!(count(&settings, |s| s == Slot::Bitplane(2)), 80);
    let settings = display_line(Resolution::SuperHires, 1, 0x3C, 0xD4);
    assert_eq!(count(&settings, |s| matches!(s, Slot::Bitplane(_))), 80);
}

#[test]
fn slot_map_agrees_with_slot_kind() {
    // The table that `step` uses and the pure function are two pieces of
    // code; they must say the same for every setting.
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for _ in 0..5000 {
        let settings = LineSettings {
            line_length: if random.below(4) == 0 { 228 } else { 227 },
            dmacon: random.below(0x800) as u16 | if random.below(4) != 0 { DMAF_DMAEN } else { 0 },
            resolution: [Resolution::Lores, Resolution::Hires, Resolution::SuperHires]
                [random.below(3) as usize],
            planes: random.below(9) as u8,
            fetch: [
                FetchMode::Agnus,
                FetchMode::Single,
                FetchMode::Double,
                FetchMode::Quadruple,
            ][random.below(4) as usize],
            ddfstrt: random.below(0x100) as u16,
            ddfstop: random.below(0x100) as u16,
            bitplane_window: random.below(4) != 0,
            sprite_lines: random.below(0x100) as u8,
        };
        let map = settings.slot_map();
        for h in 0..settings.line_length {
            assert_eq!(
                map[usize::from(h)],
                slot_kind(h, &settings),
                "{settings:?} at {h:#x}"
            );
        }
    }
}

/// Sets a machine up for a display and returns the slots of one line inside
/// the display window, as `step` reported them.
fn stepped_line(
    standard: VideoStandard,
    bplcon0: u16,
    ddfstrt: u16,
    ddfstop: u16,
    dma: u16,
) -> (Machine, String) {
    let mut machine = Machine::new(standard, ChipSet::Ocs);
    machine.write(reg::BPLCON0, bplcon0);
    machine.write(reg::DDFSTRT, ddfstrt);
    machine.write(reg::DDFSTOP, ddfstop);
    machine.write(reg::DIWSTRT, 0x2C81);
    machine.write(reg::DIWSTOP, 0xF4C1);
    machine.write(reg::DMACON, 0x8000 | dma);
    machine.run_to(0x80, 0);
    let line = machine.run_line();
    let string = line.iter().map(|r| letter(r.slot)).collect();
    (machine, string)
}

#[test]
fn step_follows_the_slot_map() {
    // No sprites are fetching on line $80 (their control words are all 0),
    // so the sprite slots are free.
    let no_sprites = |line: String| line.replace('s', ".");
    let (_, line) = stepped_line(VideoStandard::Pal, 0x4200, 0x38, 0xD0, ALL_DMA);
    assert_eq!(line, no_sprites(standard_line(".4.2.3.1", 20)));
    let (_, line) = stepped_line(VideoStandard::Pal, 0x6200, 0x38, 0xD0, ALL_DMA);
    assert_eq!(line, no_sprites(standard_line(".462.351", 20)));
    let (machine, line) = stepped_line(VideoStandard::Pal, 0xC200, 0x3C, 0xD4, ALL_DMA);
    let settings = *machine.agnus.line_settings();
    assert_eq!(settings.resolution, Resolution::Hires);
    assert_eq!(settings.planes, 4);
    assert_eq!(line, line_string(&settings));
    assert_eq!(line.matches(|c: char| c.is_ascii_digit()).count(), 160);
    // Outside the display window, and with bitplane DMA off, no bitplane
    // slots.
    let mut machine = machine;
    machine.run_to(0xF4, 0);
    let line: String = machine.run_line().iter().map(|r| letter(r.slot)).collect();
    assert_eq!(line, no_sprites(standard_line("........", 0)));
    let (_, line) = stepped_line(
        VideoStandard::Pal,
        0x4200,
        0x38,
        0xD0,
        ALL_DMA & !DMAF_BPLEN,
    );
    assert_eq!(line, no_sprites(standard_line("........", 0)));
    let (_, line) = stepped_line(
        VideoStandard::Pal,
        0x4200,
        0x38,
        0xD0,
        ALL_DMA & !DMAF_DMAEN,
    );
    assert_eq!(line.replace('r', "."), ".".repeat(227));
}

#[test]
fn step_reports_disk_and_audio_slots_and_does_nothing_in_them() {
    let (machine, _) = stepped_line(
        VideoStandard::Pal,
        0x0200,
        0x38,
        0xD0,
        ALL_DMA & !DMAF_SPREN,
    );
    assert_eq!(
        machine.memory.reads, 0,
        "Agnus makes no transfer in these slots"
    );
    for record in &machine.log {
        match record.h {
            0x07 | 0x09 | 0x0B => assert_eq!(record.slot, Slot::Disk),
            0x0D => assert_eq!(record.slot, Slot::Audio(0)),
            0x0F => assert_eq!(record.slot, Slot::Audio(1)),
            0x11 => assert_eq!(record.slot, Slot::Audio(2)),
            0x13 => assert_eq!(record.slot, Slot::Audio(3)),
            0x01 | 0x03 | 0x05 | 0xE2 => assert_eq!(record.slot, Slot::Refresh),
            _ => assert_eq!(record.slot, Slot::Free),
        }
        assert_eq!(record.write, None);
    }
    // With the channel off the slot is free.
    let (machine, _) = stepped_line(
        VideoStandard::Pal,
        0x0200,
        0x38,
        0xD0,
        DMAF_DMAEN | DMAF_AUD2EN,
    );
    for record in &machine.log {
        match record.h {
            0x11 => assert_eq!(record.slot, Slot::Audio(2)),
            0x01 | 0x03 | 0x05 | 0xE2 => assert_eq!(record.slot, Slot::Refresh),
            _ => assert_eq!(record.slot, Slot::Free),
        }
    }
}

#[test]
fn step_follows_the_slot_map_in_ntsc() {
    let (machine, _) = stepped_line(VideoStandard::Ntsc, 0x4200, 0x38, 0xD0, ALL_DMA);
    let mut machine = machine;
    for _ in 0..4 {
        let line = machine.run_line();
        let last = line.last().unwrap();
        assert_eq!(last.slot, Slot::Refresh);
        assert_eq!(line.len(), usize::from(last.h) + 1);
        assert_eq!(line.iter().filter(|r| r.slot == Slot::Refresh).count(), 4);
        assert_eq!(
            line.iter()
                .filter(|r| matches!(r.slot, Slot::Bitplane(_)))
                .count(),
            80
        );
    }
}

#[test]
fn copper_dma_is_not_part_of_the_slot_map() {
    // The allocation says Free where the Copper may come in; `step` reports
    // Copper only when the Copper really used the slot.
    let mut settings = display_line(Resolution::Lores, 4, 0x38, 0xD0);
    settings.dmacon |= DMAF_COPEN;
    assert_eq!(count(&settings, |s| s == Slot::Copper), 0);
    assert!(copper_can_use(0x00));
    assert!(!copper_can_use(0x01));
    assert!(copper_can_use(0xE2));
}
