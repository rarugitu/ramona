//! Support for tests and tools: rendering a whole line.
//!
//! This is the only bulk rendering there is. It calls [`Denise::tick`] once
//! per colour clock, so its result is the result of `tick` by construction;
//! there is no separate fast path.

use super::{Denise, Pixel, VerticalState};

/// Colour clocks in a PAL line: the horizontal counter runs from $00 to $E2
/// (AHRM chapter 2, "Horizontal beam position": "In PAL, they are all 227
/// long").
pub const PAL_LINE_CCKS: u16 = 227;

/// High-resolution-sized pixels in a PAL line: four per colour clock.
pub const PAL_LINE_PIXELS: usize = PAL_LINE_CCKS as usize * 4;

/// A register write at a horizontal counter value: `(h, offset, value)`.
pub type TimedWrite = (u16, u16, u16);

/// Renders one PAL line.
///
/// For each colour clock `h` from 0 to 226, in order: every write of `writes`
/// with that `h` is delivered with [`Denise::write_register`], in the order
/// of the slice, and then [`Denise::tick`] is called. Writes with an `h` of
/// 227 or more are not delivered. The result has the pixels of colour clock
/// `h` at the indices `4 * h` to `4 * h + 3`. Which positions those are is in
/// the module documentation of [`super`]: positions 0 to 444 are at the
/// indices from 18 on, and the first 18 indices are positions 445 to 453.
///
/// The chip is not reset first: the line continues from the state it is in.
pub fn render_line(
    denise: &mut Denise,
    vertical: VerticalState,
    writes: &[TimedWrite],
) -> [Pixel; PAL_LINE_PIXELS] {
    let mut line = [Pixel::default(); PAL_LINE_PIXELS];
    for h in 0..PAL_LINE_CCKS {
        for &(_, offset, value) in writes.iter().filter(|write| write.0 == h) {
            denise.write_register(offset, value);
        }
        let pixels = denise.tick(h, vertical);
        let start = usize::from(h) * 4;
        line[start..start + 4].copy_from_slice(&pixels);
    }
    line
}
