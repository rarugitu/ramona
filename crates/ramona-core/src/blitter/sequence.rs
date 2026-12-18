//! The order of bus cycles in area mode.
//!
//! Source: AHRM chapter 6, "Pipeline Register", Table 6-2 "Typical Blitter
//! Cycle Sequence", and "Blitter Speed". The table shows a blit of three
//! words, without fill and without competing bus activity, for each of the
//! sixteen combinations of the USE bits:
//!
//! ```text
//! USE  channels  cycle sequence (An, Bn, Cn: fetch of word n; Dn: write; -: no bus access)
//!  F   A B C D   A0 B0 C0 -  A1 B1 C1 D0 A2 B2 C2 D1 D2
//!  E   A B C     A0 B0 C0 A1 B1 C1 A2 B2 C2
//!  D   A B   D   A0 B0 -  A1 B1 D0 A2 B2 D1 -  D2
//!  C   A B       A0 B0 -  A1 B1 -  A2 B2
//!  B   A   C D   A0 C0 -  A1 C1 D0 A2 C2 D1 -  D2
//!  A   A   C     A0 C0 A1 C1 A2 C2
//!  9   A     D   A0 -  A1 D0 A2 D1 -  D2
//!  8   A         A0 -  A1 -  A2
//!  7     B C D   B0 C0 -  -  B1 C1 D0 -  B2 C2 D1 -  D2
//!  6     B C     B0 C0 -  B1 C1 -  B2 C2
//!  5     B   D   B0 -  -  B1 D0 -  B2 D1 -  D2
//!  4     B       B0 -  -  B1 -  -  B2
//!  3       C D   C0 -  -  C1 D0 -  C2 D1 -  D2
//!  2       C     C0 -  C1 -  C2
//!  1         D   D0 -  D1 -  D2
//!  0   none      -  -  -  -
//! ```
//!
//! The OCR text of the table has lost its column alignment and has a few
//! misread characters ("Di", "bp2", "Bil" for D1, D2, B1); the rows above are
//! the result of reading every row token by token. Two cross-checks against
//! the prose of "Blitter Speed" support the reading: the manual gives the
//! length of the cycle for one word as four clock ticks at least, plus two
//! when B is used, plus two when both C and D are used, and one bus cycle
//! ("memory cycle", "color clock", about 280 ns) is two ticks of the 7.16 MHz
//! system clock. Every row above repeats with exactly that period:
//!
//! | USE codes        | bus cycles per word | clock ticks per word |
//! |------------------|---------------------|----------------------|
//! | 0, 1, 2, 8, 9, A | 2                   | 4                    |
//! | 3, 4, 5, 6, B, C, D, E | 3             | 6                    |
//! | 7, F             | 4                   | 8                    |
//!
//! How the table is turned into a rule here:
//!
//! - Every word has a *period* of slots, the same for all words of the blit.
//!   A fetch slot reads the word for its channel. The D slot writes the
//!   result of the *previous* word (the manual: "the first two sets of
//!   sources are fetched before the first destination is written"), so it
//!   does nothing in the period of the first word.
//! - When D is used together with a source, the result of the last word is
//!   still waiting when the last period ends, and the table shows how it is
//!   written: at once for F, 7, 5 and 3, after one cycle without bus access
//!   for D, B and 9. This is the *tail*.
//! - With USE code 1 (D alone) the table shows D0 in the very first cycle:
//!   the word is written in its own period.
//! - The table ends every row with its last bus access. The blit is taken to
//!   end there too: slots without bus access at the end of the last period
//!   are not carried out. See the `UNDOCUMENTED` notes below.
//!
//! The manual warns that the table "is only meant to be an illustration of
//! the typical order of blitter cycles on the bus" and that it holds for
//! blits without fill.
//!
//! UNDOCUMENTED: the cycles of a blit with fill. The same sequence is used
//! with and without fill.

/// One slot of a word's period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// Fetch a word for source A.
    A,
    /// Fetch a word for source B.
    B,
    /// Fetch a word for source C.
    C,
    /// Write a waiting result through D.
    D,
    /// No bus access.
    Idle,
}

/// The cycle sequence for one USE code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sequence {
    /// The slots of one word.
    pub period: &'static [Slot],
    /// The slots that follow the last period, to write the last result.
    pub tail: &'static [Slot],
    /// True when the D slot writes the word of its own period (USE code 1).
    pub immediate: bool,
}

use Slot::{A, B, C, D, Idle};

const fn seq(period: &'static [Slot], tail: &'static [Slot]) -> Sequence {
    Sequence {
        period,
        tail,
        immediate: false,
    }
}

/// Table 6-2, indexed by the USE code (USEA = 8, USEB = 4, USEC = 2,
/// USED = 1, as the bits lie in BLTCON0).
const SEQUENCES: [Sequence; 16] = [
    // 0: no channel. The table prints four dashes for three words, which no
    // regular reading explains.
    // UNDOCUMENTED: taken as the minimum period of two bus cycles ("the
    // minimum blitter cycle is four ticks"); with the rule for the end of a
    // blit that gives five cycles for three words, not four.
    seq(&[Idle, Idle], &[]),
    // 1: D0 - D1 - D2
    Sequence {
        period: &[D, Idle],
        tail: &[],
        immediate: true,
    },
    // 2: C0 - C1 - C2
    seq(&[C, Idle], &[]),
    // 3: C0 - - C1 D0 - C2 D1 - D2
    seq(&[C, D, Idle], &[D]),
    // 4: B0 - - B1 - - B2
    seq(&[B, Idle, Idle], &[]),
    // 5: B0 - - B1 D0 - B2 D1 - D2
    seq(&[B, D, Idle], &[D]),
    // 6: B0 C0 - B1 C1 - B2 C2
    seq(&[B, C, Idle], &[]),
    // 7: B0 C0 - - B1 C1 D0 - B2 C2 D1 - D2
    seq(&[B, C, D, Idle], &[D]),
    // 8: A0 - A1 - A2
    seq(&[A, Idle], &[]),
    // 9: A0 - A1 D0 A2 D1 - D2
    seq(&[A, D], &[Idle, D]),
    // A: A0 C0 A1 C1 A2 C2
    seq(&[A, C], &[]),
    // B: A0 C0 - A1 C1 D0 A2 C2 D1 - D2
    seq(&[A, C, D], &[Idle, D]),
    // C: A0 B0 - A1 B1 - A2 B2
    seq(&[A, B, Idle], &[]),
    // D: A0 B0 - A1 B1 D0 A2 B2 D1 - D2
    seq(&[A, B, D], &[Idle, D]),
    // E: A0 B0 C0 A1 B1 C1 A2 B2 C2
    seq(&[A, B, C], &[]),
    // F: A0 B0 C0 - A1 B1 C1 D0 A2 B2 C2 D1 D2
    seq(&[A, B, C, D], &[D]),
];

impl Sequence {
    /// The sequence for a USE code; only the low four bits are looked at.
    pub(super) const fn for_use_code(use_code: u8) -> &'static Sequence {
        &SEQUENCES[(use_code & 0x0F) as usize]
    }

    /// The number of slots carried out in the period of the last word.
    ///
    /// UNDOCUMENTED: Table 6-2 shows bus accesses only, so it cannot show
    /// when a blit that ends in cycles without bus access is over. The blit
    /// is taken to end with the last bus access of the row: the last period
    /// is cut after its last fetch or write, but is at least one cycle long.
    /// When a tail follows, the last period is complete, as the table shows
    /// for USE code 7 ("B2 C2 D1 - D2").
    pub(super) const fn last_period_len(&self) -> usize {
        if !self.tail.is_empty() {
            return self.period.len();
        }
        let mut len = self.period.len();
        while len > 1 && matches!(self.period[len - 1], Slot::Idle) {
            len -= 1;
        }
        len
    }
}

/// The number of bus cycles in the period of one word in area mode, for the
/// USE code in bits 11-8 of BLTCON0: two, plus one when B is used, plus one
/// when both C and D are used (AHRM chapter 6, "Blitter Speed", where the
/// figures are in clock ticks, two to a bus cycle).
#[must_use]
pub const fn area_cycles_per_word(use_code: u8) -> u32 {
    Sequence::for_use_code(use_code).period.len() as u32
}

/// The number of bus cycles an area blit of `words` words takes from its
/// first cycle to its last, when it gets every cycle it asks for.
///
/// This is the length of the row of Table 6-2 for the USE code, carried over
/// from three words to `words`. It is what [`super::Blitter::run_to_completion`]
/// returns for an area blit whose registers are not written while it runs.
#[must_use]
pub const fn area_blit_cycles(use_code: u8, words: u32) -> u32 {
    if words == 0 {
        return 0;
    }
    let sequence = Sequence::for_use_code(use_code);
    let period = sequence.period.len() as u32;
    if sequence.tail.is_empty() {
        period * (words - 1) + sequence.last_period_len() as u32
    } else {
        period * words + sequence.tail.len() as u32
    }
}

/// The number of bus cycles for one pixel in line mode: "When in line mode,
/// each pixel takes eight ticks" (AHRM chapter 6, "Blitter Speed").
pub const LINE_CYCLES_PER_PIXEL: u32 = 4;
