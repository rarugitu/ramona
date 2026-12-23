//! Every choice of timing and behaviour that the manual leaves open, in one
//! place.
//!
//! Each item below is marked `UNDOCUMENTED:` and says what the Amiga Hardware
//! Reference Manual, 3rd edition (AHRM) does state and what was chosen. The
//! choices are the simplest ones consistent with the text. They are not
//! measurements: they are to be settled with test programs, and changing a
//! value here is all it takes to revise one.
//!
//! Two things that used to be choices are not any more: the latency of the
//! bitplane data and the relation between the horizontal counter and the
//! pixel positions. A figure of the manual settles both, see
//! [`BITPLANE_OUTPUT_DELAY`] and [`POSITION_LAG`]. They are kept here because
//! everything else is counted from them.
//!
//! Times and positions are counted as the module documentation of [`super`]
//! defines them: in low-resolution pixels, which are half colour clocks.

use super::support::PAL_LINE_CCKS;

/// Low-resolution pixels (half colour clocks) between the start of the
/// colour clock in which BPL1DAT is written and the moment at which the
/// leftmost bit of that word leaves the chip, with a scroll delay of zero.
///
/// Source: AHRM Figure 6-9, "DMA Time Slot Allocation", read from the page
/// scan (the text copy of the figure is unusable). The figure shows the
/// bitplane slots of a low-resolution fetch unit of eight colour clocks as
/// "-, 4, 6, 2, -, 3, 5, 1" and those of a high-resolution unit of four as
/// "4, 2, 3, 1": plane 1 is fetched in the last colour clock of a unit, for a
/// data-fetch start of $38 in colour clock $3F, and the figure marks $40 as
/// "Data fetch completed for cycle $38". Its note reads: "Five clocks must
/// occur before the data fetched for a particular position can appear
/// on-screen. For example, if data fetch start is $38, data will not be
/// available for display until clock number $45. It is available at $45
/// because display processing does not begin until all of the bit-planes for
/// a particular pixel have been fetched."
///
/// So the word whose plane 1 is written in colour clock $3F leaves the chip
/// from the start of colour clock $45: six colour clocks, twelve
/// low-resolution pixels, later. The figure draws the high-resolution slots
/// from $3C, the normal high-resolution data-fetch start, with plane 1 in
/// $3F as well, and chapter 3 gives the same display window for both ("The
/// normal low resolution DDFSTRT is ($0038). The normal high resolution
/// DDFSTRT is ($003C)."): the delay is the same in both resolutions.
///
/// Reading taken: "clock number $45" is the start of that colour clock, and
/// the clock numbers of the figure are the horizontal counter that the
/// machine passes to `tick` (the figure says of itself that it "has been
/// 'adjusted' to match" the values that data-fetch start requires). The
/// half colour clock is not open: see [`POSITION_LAG`].
///
/// UNDOCUMENTED: the delay in SuperHires, which the figure does not show.
/// Here it is the same again. A SuperHires word is plane data for two colour
/// clocks and Agnus fetches it in a unit of two, with plane 1 last.
///
/// The value must not exceed 13: the shift registers keep 128 bits of
/// history and the furthest tap is at bit `15 + 4 * (delay + 15)` in
/// SuperHires.
pub const BITPLANE_OUTPUT_DELAY: u16 = 12;

const _: () = assert!(15 + 4 * (BITPLANE_OUTPUT_DELAY + 15) < 128);

/// Low-resolution pixels by which the horizontal positions of the display
/// window and of the sprites lag behind the horizontal counter of the
/// machine: the pixel that leaves the chip at the start of colour clock `h`
/// has the position `2 * h - 9`.
///
/// Source: AHRM Figure 6-9 together with chapter 3, "Telling the system how
/// to fetch and display data". The figure puts the first pixel of the data
/// fetched from $38 at colour clock $45 (see [`BITPLANE_OUTPUT_DELAY`]).
/// Chapter 3 puts the same pixel at the display window position $81: "there
/// is a difference between the value of window start and data-fetch start of
/// 4.5 color clocks", with the worked relations `$81 / 2 - 8.5 = $38` for low
/// resolution and `$81 / 2 - 4.5 = $3C` for high resolution, where the 8.5
/// is the 4.5 plus the four colour clocks by which the low-resolution fetch
/// starts earlier. Position $81 at the start of colour clock $45 is
/// `2 * $45 - $81 = 9`.
///
/// The two statements also fix the half colour clock: the lag has to be odd
/// for an odd position to fall on the start of a colour clock, and 4.5
/// colour clocks are nine low-resolution pixels.
///
/// Chapter 2, "Horizontal beam position", agrees with the size of it: "The
/// standard screen (320 pixels wide) has an unused horizontal portion of $04
/// to $47 (during which only the background color is displayed)". With this
/// lag the normal window, positions $81 to $1C0, leaves the chip from colour
/// clock $45 to the first half of colour clock $02 of the next line.
pub const POSITION_LAG: u16 = 9;

/// The horizontal position of the low-resolution pixel that leaves the chip
/// in the first (`half` = 0) or second (`half` = 1) half of colour clock `h`.
///
/// UNDOCUMENTED: what the positions of the first nine half colour clocks of
/// a line are. The manual has no description of the horizontal counter
/// inside Denise or of how it is kept in step with the one in Agnus.
///
/// What it states: the lag of [`POSITION_LAG`], and that the normal display
/// reaches into the first colour clocks of the next line (chapter 2, quoted
/// there).
///
/// What was chosen: the positions run on into the next line. The first nine
/// half colour clocks of a line have the positions that come after the last
/// one of the line before, and position 0 is in the second half of colour
/// clock $04. After a line of 227 colour clocks they are 445 to 453, and a
/// sprite or a display window edge at a position of 454 or more is never
/// reached. After a long line of an NTSC machine (228 colour clocks) they are
/// 447 to 455. After a line that a program has made shorter with HTOTAL of the
/// Enhanced Chip Set they are the same as after one of 227.
///
/// `line_before` is the length of the line before in colour clocks, at least
/// 227. The horizontal counter has eight bits; more of `h` is not looked at.
#[inline]
#[must_use]
pub const fn position_after(line_before: u16, h: u16, half: u16) -> u16 {
    let time = 2 * (h & 0x00FF) + (half & 1);
    if time >= POSITION_LAG {
        time - POSITION_LAG
    } else {
        2 * line_before + time - POSITION_LAG
    }
}

/// [`position_after`] where all lines have the length of a PAL line. `h` is
/// taken modulo that length.
#[must_use]
pub const fn position(h: u16, half: u16) -> u16 {
    position_after(PAL_LINE_CCKS, h % PAL_LINE_CCKS, half)
}

/// Low-resolution pixels between the horizontal start of an armed sprite and
/// the position of its leftmost pixel.
///
/// UNDOCUMENTED: the manual states the result without a latency, and gives
/// examples that contradict each other.
///
/// What it states (AHRM chapter 4, "Sprite hardware details"): "the sprite
/// data will be sent to the display, with the leftmost pixel of the sprite
/// data placed at the position defined in the horizontal part of SPRxPOS".
/// The chapter's examples do not fix the alignment to a pixel (checked on
/// the page scans, the text copy is right): "Horizontal position" speaks of
/// a window "from pixel 64 to pixel 383" and of adding 64 to the X value,
/// the data word `$6D60` is commented "HSTART = 128" and holds 96 in the
/// upper eight bits of HSTART, which is position 192, and the display window
/// of these examples starts at $81, which is 129. The offset of the examples
/// is 64 where the registers need 128 or 129.
///
/// What was chosen: zero. Sprite positions and display window positions are
/// the same numbers.
pub const SPRITE_START_DELAY: u16 = 0;

/// High-resolution pixels (quarter colour clocks) between the start of the
/// colour clock in which a register write is delivered and the pixel from
/// which the new value is in effect.
///
/// UNDOCUMENTED: the manual gives no pixel timing for register writes.
///
/// What was chosen: zero for every register. A write delivered in colour
/// clock `h` is in effect for all four pixels that `tick(h, ..)` returns,
/// that is from position `2 * h - 9` (see [`POSITION_LAG`]): a colour change
/// shows from there, a display window or scroll change applies from there, a
/// sprite position is compared from there.
///
/// A value other than zero is honoured: the write is queued and applied
/// before the pixel it names. The bitplane data registers are the exception:
/// their latency is [`BITPLANE_OUTPUT_DELAY`] and this function must return
/// zero for them.
#[must_use]
pub const fn register_write_delay(offset: u16) -> u8 {
    let _ = offset;
    0
}

/// Whether a sprite pixel shown in front of a hold-and-modify playfield
/// becomes the colour that the next pixel holds and modifies.
///
/// UNDOCUMENTED: the manual does not say what is held when a sprite covers
/// the playfield.
///
/// What it states (AHRM chapter 3, "Hold-and-modify mode"): "the value in the
/// color output circuitry is held, and one of the three components of the
/// color (red, green, or blue) is modified by bits coming from certain
/// preselected bitplanes", and "the color of the pixel immediately to the
/// left of this pixel is duplicated and then modified".
///
/// What was chosen: `false`. The held colour is the playfield's own: it is
/// held and modified at every pixel inside the display window from the
/// bitplane data alone, whether or not a sprite is shown in front. With
/// `true`, the colour held is the colour that was output, sprite pixels
/// included.
pub const HAM_HOLD_FOLLOWS_SPRITES: bool = false;

/// Whether collisions are registered only at pixels inside the display
/// window.
///
/// UNDOCUMENTED: the manual does not say whether the collision logic looks at
/// the border.
///
/// What it states: "Collisions are detected when two or more objects attempt
/// to overlap in the same pixel position" (AHRM chapter 7, "How collisions
/// are determined") and "You cannot display objects outside of the defined
/// display window" (chapter 3, "Defining the size of the display window").
///
/// What was chosen: `true`. Outside the display window, horizontally or
/// vertically, nothing is registered. With `false`, every pixel counts.
pub const COLLISIONS_ONLY_IN_DISPLAY_WINDOW: bool = true;

/// The value read from the upper eight bits of DENISEID on the enhanced chip.
///
/// UNDOCUMENTED: AHRM appendix C says only that the enhanced chip "will
/// return $FC in the lower 8 bits. The upper 8 bits are reserved."
///
/// What was chosen: zero.
pub const DENISEID_UPPER_BITS: u16 = 0x0000;

/// DENISEID of the AGA chip.
///
/// UNDOCUMENTED: no manual gives the value, and it has not been confirmed on a
/// real machine.
///
/// What was chosen: `$F8` in the lower eight bits.
pub const LISAID: u16 = DENISEID_UPPER_BITS | 0x00F8;
