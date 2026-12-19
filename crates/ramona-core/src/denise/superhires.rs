//! ECS: SuperHires, the mode with pixels of 35 ns.
//!
//! Source: AHRM appendix C, "SuperHires Mode" and "SuperHires Mode and the
//! Denise Color Registers" (book pages 300 to 302). The two tables of the
//! colour registers are unreadable in the text copy and were read from the
//! page scans.
//!
//! # The colour registers
//!
//! "There are only two bits of red, green and blue color resolution per
//! hires pixel", and "certain multiplexing occurs in the use of the
//! registers": a mode of at most two bitplanes has four colours, and uses
//! sixteen registers for them. The table gives for register `n` two colours
//! of two bits per component, side by side in each four-bit component:
//!
//! - the upper two bits of red, green and blue are those of colour `n & 3`,
//! - the lower two bits are those of colour `n >> 2`.
//!
//! So the number of a register is made of the numbers of two colours, and
//! the register holds both: it is the pair of SuperHires pixels that share
//! one high-resolution pixel. Registers 0 to 15 do this for the bitplanes
//! (colours 0 to 3) and registers 16 to 31 for the sprites (colours 16 to
//! 19).
//!
//! UNDOCUMENTED: which of the two pixels of a pair is the one whose number
//! is in the lower bits of `n`. Here it is the left one. A program that
//! fills the registers as the table says cannot tell the difference.
//!
//! UNDOCUMENTED: the colours of sprites in SuperHires beyond the table. It
//! gives the colours 16 to 19 and fills all sixteen registers with them, so
//! here the four pairs of sprites share them: a sprite pixel with the value
//! `v` is wider than a pair of SuperHires pixels, both of its halves are
//! colour `16 + v`, and it uses register `16 + 5 * v`. The four bits of an
//! attached pair are taken as the number of a register, as in the other
//! resolutions.
//!
//! UNDOCUMENTED: dual playfield. The appendix calls it "compatible with
//! SuperHires mode" and says nothing about its colours. Here a pixel of
//! playfield 1 has colour 1 and a pixel of playfield 2 colour 2, the values
//! their planes have in a single playfield, and where both are present the
//! one in front is shown by the rule of the other resolutions.
//!
//! UNDOCUMENTED: more than two planes. "The maximum plane depth for a
//! SuperHires viewport is 2 bitplanes"; here the planes above the second are
//! not used. Hold-and-modify is "incompatible w/ SuperHires mode" and has no
//! effect.
//!
//! UNDOCUMENTED: the border. Here it is the pair of two pixels of colour 0,
//! register 0, like the background inside the window.
//!
//! # What comes out
//!
//! A pixel of [`Denise::tick`](super::Denise::tick), and so of the machine's
//! frame buffer, is the size of a high-resolution pixel, and a SuperHires
//! picture has two pixels there. The output is **the mean of the two**, per
//! component. That is what the eye makes of them at the size of a picture on
//! a television, no pixel column is dropped, and a vertical line of one
//! SuperHires pixel stays visible at half its contrast wherever it is. What
//! is lost is which half of the pixel was the lighter one. Twelve bits of
//! colour are enough for the seven different sums of two values of two bits,
//! rounded to the nearest (a half is rounded up).

/// The colour of one high-resolution pixel from the pair of SuperHires
/// colours in `word`, laid out like a colour register: for each component
/// the left pixel in the upper two bits and the right one in the lower two.
///
/// A component `v` of two bits is the same brightness as `5 * v` of four
/// bits: 0 stays 0 and 3 becomes 15.
#[must_use]
pub const fn pair_mean(word: u16) -> u16 {
    (mean(word >> 8) << 8) | (mean(word >> 4) << 4) | mean(word)
}

/// The mean of the two values of two bits in bits 3 and 2 and bits 1 and 0.
const fn mean(component: u16) -> u16 {
    let sum = (component >> 2 & 3) + (component & 3);
    (5 * sum).div_ceil(2)
}

/// The bits of a colour register that belong to the left pixel of a pair.
pub(super) const LEFT: u16 = 0x0CCC;
/// The bits that belong to the right pixel.
pub(super) const RIGHT: u16 = 0x0333;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_of_equal_colours_is_that_colour() {
        // Two bits `v` twice are `5 * v`: the register value itself.
        for red in 0..4u16 {
            for green in 0..4u16 {
                for blue in 0..4u16 {
                    let word = (red * 5) << 8 | (green * 5) << 4 | (blue * 5);
                    assert_eq!(pair_mean(word), word);
                }
            }
        }
    }

    #[test]
    fn the_mean_is_the_same_whichever_pixel_is_left() {
        for word in 0..0x1000u16 {
            let swapped = (word & LEFT) >> 2 | (word & RIGHT) << 2;
            assert_eq!(pair_mean(word), pair_mean(swapped));
        }
        // Black and white make the middle: 7.5, rounded up.
        assert_eq!(pair_mean(LEFT), 0x0888);
        assert_eq!(pair_mean(RIGHT), 0x0888);
    }
}
