//! Beam counters and the geometry of the two television standards.
//!
//! Sources: HRM chapter 2, "Horizontal Beam Position" and "Vertical Beam
//! Position"; chapter 3, Table 3-13; chapter 7, "Beam Position Detection";
//! Appendix C, "Determining Chip Revisions" and "Multi-Sync and Bi-Sync
//! Monitors".

/// The television standard a chip is built or strapped for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoStandard {
    /// 625-line system: 312 or 313 lines per field, every line 227 colour
    /// clocks long.
    #[default]
    Pal,
    /// 525-line system: 262 or 263 lines per field, lines alternately 228 and
    /// 227 colour clocks long.
    Ntsc,
}

/// The generation of the chip set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChipSet {
    /// The original chip set.
    #[default]
    Ocs,
    /// The Enhanced Chip Set (HRM Appendix C).
    Ecs,
    /// The AGA chips of the Amiga 1200, with the Agnus called Alice. It does
    /// everything the Enhanced Chip Set does.
    Aga,
}

impl ChipSet {
    /// Whether the chips have what the Enhanced Chip Set added.
    #[must_use]
    pub const fn is_enhanced(self) -> bool {
        matches!(self, ChipSet::Ecs | ChipSet::Aga)
    }
}

/// Colour clocks in a short line: horizontal positions `$00` to `$E2`
/// (HRM chapter 2, "Horizontal Beam Position").
pub const CCK_PER_SHORT_LINE: u16 = 227;

/// Colour clocks in a long NTSC line: horizontal positions `$00` to `$E3`
/// (HRM chapter 2, "Horizontal Beam Position").
pub const CCK_PER_LONG_LINE: u16 = 228;

/// Lines in a short PAL field (HRM chapter 2, "Vertical Beam Position").
pub const PAL_SHORT_FRAME_LINES: u16 = 312;

/// Lines in a short NTSC field (HRM chapter 2, "Vertical Beam Position").
pub const NTSC_SHORT_FRAME_LINES: u16 = 262;

/// Colour clocks per second of a PAL machine (HRM chapter 2, "Vertical Beam
/// Position": "One horizontal count takes one cycle of the system clock").
pub const PAL_CCK_PER_SECOND: u32 = 3_546_895;

/// Colour clocks per second of an NTSC machine (same place).
pub const NTSC_CCK_PER_SECOND: u32 = 3_579_545;

/// Number of colour clocks in one line.
///
/// PAL lines are all 227 long. In NTSC every other line is a long line of
/// 228 (HRM chapter 2, "Horizontal Beam Position"); `long_line` is ignored
/// for PAL.
pub const fn cck_per_line(standard: VideoStandard, long_line: bool) -> u16 {
    match standard {
        VideoStandard::Pal => CCK_PER_SHORT_LINE,
        VideoStandard::Ntsc => {
            if long_line {
                CCK_PER_LONG_LINE
            } else {
                CCK_PER_SHORT_LINE
            }
        }
    }
}

/// Number of lines in one field: 312 or 313 for PAL, 262 or 263 for NTSC
/// (HRM chapter 2, "Vertical Beam Position").
pub const fn lines_per_frame(standard: VideoStandard, long_frame: bool) -> u16 {
    let short = match standard {
        VideoStandard::Pal => PAL_SHORT_FRAME_LINES,
        VideoStandard::Ntsc => NTSC_SHORT_FRAME_LINES,
    };
    short + long_frame as u16
}

/// Number of colour clocks in one field.
///
/// In NTSC the lines alternate between 228 and 227 colour clocks and the
/// alternation runs on across the fields, so the count depends on whether
/// the first line of the field is a long one. `first_line_long` is ignored
/// for PAL.
pub const fn cck_per_frame(
    standard: VideoStandard,
    long_frame: bool,
    first_line_long: bool,
) -> u32 {
    let lines = lines_per_frame(standard, long_frame) as u32;
    match standard {
        VideoStandard::Pal => lines * CCK_PER_SHORT_LINE as u32,
        VideoStandard::Ntsc => {
            let long_lines = if first_line_long {
                lines.div_ceil(2)
            } else {
                lines / 2
            };
            lines * CCK_PER_SHORT_LINE as u32 + long_lines
        }
    }
}

/// The first line after the vertical blanking area: `$15` (21) for NTSC and
/// `$1D` (29) for PAL. Lines 0 up to this one, exclusive, are blanked.
///
/// Source: HRM chapter 3, "Maximum Display Window Size", the table
/// "Vertical Blank Start / Vertical Blank Stop". (Chapter 7, "Vertical
/// Blanking Interrupt", gives a *minimum* blanking time that ends at line 20
/// or 25; that one is used for the sprites, see `sprites.rs`.)
pub const fn vertical_blank_stop(standard: VideoStandard) -> u16 {
    match standard {
        VideoStandard::Pal => 0x1D,
        VideoStandard::Ntsc => 0x15,
    }
}

/// The identification bits I6 to I0 that an Agnus shows in bits 14 to 8 of
/// VPOSR.
///
/// Source: HRM Appendix C, "Determining Chip Revisions": `$10` for the NTSC
/// Agnus, `$00` for the PAL Agnus, `$20` for the high-resolution (ECS) Agnus
/// in PAL and `$30` in NTSC.
///
/// UNDOCUMENTED: what Alice shows. No manual gives the number, and it has not
/// been confirmed on a real machine.
///
/// What was chosen: `$22` for PAL and `$32` for NTSC.
pub const fn identification(standard: VideoStandard, chip_set: ChipSet) -> u16 {
    match (chip_set, standard) {
        (ChipSet::Ocs, VideoStandard::Pal) => 0x00,
        (ChipSet::Ocs, VideoStandard::Ntsc) => 0x10,
        (ChipSet::Ecs, VideoStandard::Pal) => 0x20,
        (ChipSet::Ecs, VideoStandard::Ntsc) => 0x30,
        (ChipSet::Aga, VideoStandard::Pal) => 0x22,
        (ChipSet::Aga, VideoStandard::Ntsc) => 0x32,
    }
}

/// The beam counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beam {
    /// Vertical position: the line number, starting at 0.
    pub v: u16,
    /// Horizontal position in colour clocks, starting at 0. This is the
    /// value H8 to H1 that VHPOSR shows.
    pub h: u16,
    /// The LOF bit: this field is a long one (313 or 263 lines).
    pub long_frame: bool,
    /// This line is a long one (228 colour clocks). Always false in PAL.
    pub long_line: bool,
}
