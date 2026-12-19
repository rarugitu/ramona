//! The blitter in a saved state. See [`crate::state`].

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

use super::{Blitter, Phase};

impl Blitter {
    /// Writes the blitter into a saved state: its registers, and how far
    /// the blit in progress has come.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            // The kind of chip, the width of its pointers and the timing
            // of its busy bit follow from the configuration.
            chip_set: _,
            pointer_mask: _,
            busy_delayed: _,
            bltcon0,
            bltcon1,
            bltafwm,
            bltalwm,
            bltapt,
            bltbpt,
            bltcpt,
            bltdpt,
            bltamod,
            bltbmod,
            bltcmod,
            bltdmod,
            bltadat,
            bltbdat,
            bltcdat,
            bltddat,
            bltsizv,
            a_old,
            b_old,
            b_hold,
            fill_carry,
            phase,
            slot,
            width,
            row_words_left,
            rows_left,
            word_combined,
            d_pending,
            d_pending_ends_row,
            line_dot_done,
            had_cycle,
            zero,
            interrupt,
        } = self;
        w.u16s(&[*bltcon0, *bltcon1, *bltafwm, *bltalwm]);
        w.u32s(&[*bltapt, *bltbpt, *bltcpt, *bltdpt]);
        w.u16s(&[*bltamod, *bltbmod, *bltcmod, *bltdmod]);
        w.u16s(&[*bltadat, *bltbdat, *bltcdat, *bltddat]);
        w.u16(*bltsizv);
        w.u16s(&[*a_old, *b_old, *b_hold]);
        w.bool(*fill_carry);
        w.u8(match phase {
            Phase::Idle => 0,
            Phase::Words => 1,
            Phase::Tail => 2,
        });
        w.u8(*slot);
        w.u16s(&[*width, *row_words_left, *rows_left]);
        w.bools(&[
            *word_combined,
            *d_pending,
            *d_pending_ends_row,
            *line_dot_done,
            *had_cycle,
            *zero,
            *interrupt,
        ]);
    }

    /// Reads the blitter from a saved state into a blitter of the right
    /// kind.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            chip_set: _,
            pointer_mask,
            busy_delayed: _,
            bltcon0,
            bltcon1,
            bltafwm,
            bltalwm,
            bltapt,
            bltbpt,
            bltcpt,
            bltdpt,
            bltamod,
            bltbmod,
            bltcmod,
            bltdmod,
            bltadat,
            bltbdat,
            bltcdat,
            bltddat,
            bltsizv,
            a_old,
            b_old,
            b_hold,
            fill_carry,
            phase,
            slot,
            width,
            row_words_left,
            rows_left,
            word_combined,
            d_pending,
            d_pending_ends_row,
            line_dot_done,
            had_cycle,
            zero,
            interrupt,
        } = self;
        *bltcon0 = r.u16()?;
        *bltcon1 = r.u16()?;
        *bltafwm = r.u16()?;
        *bltalwm = r.u16()?;
        for pointer in [&mut *bltapt, bltbpt, bltcpt, bltdpt] {
            *pointer = r.u32()?;
            ensure(
                *pointer & !*pointer_mask == 0,
                "a blitter pointer has bits the chip does not have",
            )?;
        }
        *bltamod = r.u16()?;
        *bltbmod = r.u16()?;
        *bltcmod = r.u16()?;
        *bltdmod = r.u16()?;
        *bltadat = r.u16()?;
        *bltbdat = r.u16()?;
        *bltcdat = r.u16()?;
        *bltddat = r.u16()?;
        *bltsizv = r.u16()?;
        *a_old = r.u16()?;
        *b_old = r.u16()?;
        *b_hold = r.u16()?;
        *fill_carry = r.bool()?;
        *phase = match r.u8()? {
            0 => Phase::Idle,
            1 => Phase::Words,
            2 => Phase::Tail,
            _ => return Err(StateError::Damaged("the blitter is in no known phase")),
        };
        // The blitter takes any count here: it looks its slots up and stays
        // on the last one of a sequence.
        *slot = r.u8()?;
        *width = r.u16()?;
        *row_words_left = r.u16()?;
        *rows_left = r.u16()?;
        *word_combined = r.bool()?;
        *d_pending = r.bool()?;
        *d_pending_ends_row = r.bool()?;
        *line_dot_done = r.bool()?;
        *had_cycle = r.bool()?;
        *zero = r.bool()?;
        *interrupt = r.bool()?;
        Ok(())
    }
}
