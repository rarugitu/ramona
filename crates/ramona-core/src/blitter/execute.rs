//! Carrying out a blit, one bus cycle at a time.

use super::sequence::{Sequence, Slot};
use super::{Blitter, BlitterCycle, Channel, ChipMemory, ChipSet, NextCycle, Phase};
use super::{bltcon0, bltcon1, logic};

/// The slots of one pixel in line mode.
///
/// "When in line mode, each pixel takes eight ticks" (AHRM chapter 6,
/// "Blitter Speed"), which is four bus cycles. The word that holds the pixel
/// has to be read through C and written through D ("We must fetch the
/// destination background before we write it"), and the write for one pixel
/// has to come before the read for the next, because two pixels of a line
/// can lie in the same word.
///
/// UNDOCUMENTED: the manual does not give the order of the four cycles. The
/// order chosen is: no bus access, fetch C, no bus access, write D.
const LINE_FETCH_SLOT: u8 = 1;
/// The slot of a pixel in which the word is written and the line advances.
const LINE_WRITE_SLOT: u8 = 3;

impl Blitter {
    /// Says what the next call of [`Blitter::step`] will do, without doing
    /// it. The answer holds until the next register write.
    #[must_use]
    pub fn next_cycle(&self) -> NextCycle {
        match self.phase {
            Phase::Idle => NextCycle::Idle,
            Phase::Tail => match self.sequence().tail.get(usize::from(self.slot)) {
                Some(Slot::D) if self.d_pending && !self.output_off() => NextCycle::Write,
                _ => NextCycle::Internal,
            },
            Phase::Words if self.line_mode() => match self.slot.min(LINE_WRITE_SLOT) {
                LINE_FETCH_SLOT if self.uses(bltcon0::USEC) => NextCycle::Read(Channel::C),
                LINE_WRITE_SLOT if self.uses(bltcon0::USED) && !self.output_off() => {
                    NextCycle::Write
                }
                _ => NextCycle::Internal,
            },
            Phase::Words => {
                let sequence = self.sequence();
                match sequence.period[self.period_index(sequence)] {
                    Slot::A => NextCycle::Read(Channel::A),
                    Slot::B => NextCycle::Read(Channel::B),
                    Slot::C => NextCycle::Read(Channel::C),
                    Slot::D => {
                        let own_word = sequence.immediate && !self.word_combined;
                        if (self.d_pending || own_word) && !self.output_off() {
                            NextCycle::Write
                        } else {
                            NextCycle::Internal
                        }
                    }
                    Slot::Idle => NextCycle::Internal,
                }
            }
        }
    }

    /// Carries out exactly one cycle of the blit in progress: one word read
    /// for source A, B or C, one word written through D, or one cycle
    /// without bus access. Returns what was done; when no blit is in
    /// progress nothing is done and the answer is [`BlitterCycle::Idle`].
    ///
    /// The machine calls this for every bus cycle it grants the blitter.
    /// A cycle without bus access counts as a cycle of the blit.
    ///
    /// UNDOCUMENTED: whether the blitter needs a free bus cycle for a cycle
    /// in which it does not use the bus. This type does not decide it:
    /// [`Blitter::next_cycle`] tells the scheduler which kind comes next.
    ///
    /// # Area mode
    ///
    /// The order of cycles follows Table 6-2 of the manual (see the private
    /// module `sequence`). A word goes through masks, shifters, function
    /// generator, fill logic and zero detector when the last cycle of its
    /// period is done, and waits in BLTDDAT until it is written.
    ///
    /// # Line mode
    ///
    /// Every pixel takes four cycles: the word that holds the pixel is
    /// fetched through C, combined with the pixel's bit (BLTADAT shifted
    /// right by the A shift) and the texture bit, and written through D;
    /// then the error accumulator in BLTAPT, the pointers of C and D, the A
    /// shift and the texture position move on to the next pixel.
    ///
    /// UNDOCUMENTED: the manual says that "the A bit is automatically moved
    /// across the word by the hardware" and has the processor set the SIGN
    /// bit, but not where the moving values are kept. They are kept where
    /// the processor put them: the A shift of BLTCON0, the B shift and the
    /// SIGN bit of BLTCON1 change as the line is drawn and keep their last
    /// values afterwards. The RotateBits example of chapter 6, which draws
    /// lines of 16 pixels one after the other and writes only BLTBDAT and
    /// BLTSIZE in between, works with this as it would with copies that are
    /// reloaded.
    pub fn step(&mut self, memory: &mut impl ChipMemory) -> BlitterCycle {
        match self.phase {
            Phase::Idle => BlitterCycle::Idle,
            Phase::Tail => {
                self.had_cycle = true;
                self.step_tail(memory)
            }
            Phase::Words => {
                self.had_cycle = true;
                if self.line_mode() {
                    self.step_line(memory)
                } else {
                    self.step_area(memory)
                }
            }
        }
    }

    /// The cycle sequence for the USE bits as they are now.
    const fn sequence(&self) -> &'static Sequence {
        Sequence::for_use_code((self.bltcon0 >> 8) as u8)
    }

    /// The position in the period of the current word. The USE bits can be
    /// rewritten in the middle of a word, which can leave the stored
    /// position beyond the end of a shorter period; it then counts as the
    /// last slot.
    fn period_index(&self, sequence: &Sequence) -> usize {
        usize::from(self.slot).min(sequence.period.len() - 1)
    }

    /// True when the given USE bit of BLTCON0 is set.
    const fn uses(&self, bit: u16) -> bool {
        self.bltcon0 & bit != 0
    }

    /// True when the DOFF bit of the Enhanced Chip Set holds back the output
    /// on channel D (AHRM appendix C). The original chips have no such bit.
    const fn output_off(&self) -> bool {
        matches!(self.chip_set, ChipSet::Ecs) && self.bltcon1 & bltcon1::DOFF != 0
    }

    /// True in descending mode (area mode only; the bit is SING in line
    /// mode).
    const fn descending(&self) -> bool {
        self.bltcon1 & bltcon1::DESC != 0
    }

    /// The modulo as an offset in bytes: "The value is sign-extended to the
    /// full width of the address pointer registers" and "the least
    /// significant bit is ignored" (AHRM chapter 6, "DMA Channels").
    const fn modulo_offset(modulo: u16) -> i32 {
        (modulo & !1) as i16 as i32
    }

    /// Moves a pointer by `offset` bytes, within the bits that exist.
    const fn moved(&self, pointer: u32, offset: i32) -> u32 {
        pointer.wrapping_add_signed(offset) & self.pointer_mask
    }

    /// Moves a pointer on after a word was fetched or written in area mode:
    /// by two bytes, and by the modulo as well when the word ended a row.
    /// Both are subtracted in descending mode (AHRM chapter 6, "DMA
    /// Channels" and "Descending Mode").
    const fn advanced(&self, pointer: u32, modulo: u16, ends_row: bool) -> u32 {
        let mut offset = 2;
        if ends_row {
            offset += Self::modulo_offset(modulo);
        }
        if self.descending() {
            offset = -offset;
        }
        self.moved(pointer, offset)
    }

    /// One cycle of an area blit while words are still being fetched.
    ///
    /// "As each word is fetched (or written) for an enabled channel, the
    /// address pointer register is incremented by two" and "after each row
    /// of the blit is completed, the signed 16-bit modulo value for that DMA
    /// channel is added to the address pointer" (AHRM chapter 6, "DMA
    /// Channels").
    ///
    /// UNDOCUMENTED: whether the modulo is also added to the pointer of a
    /// channel that is off. Here the pointer of such a channel does not move
    /// at all.
    fn step_area(&mut self, memory: &mut impl ChipMemory) -> BlitterCycle {
        let sequence = self.sequence();
        let index = self.period_index(sequence);
        let ends_row = self.row_words_left <= 1;
        let cycle = match sequence.period[index] {
            Slot::A => {
                let address = self.bltapt;
                let value = memory.read_word(address);
                self.bltadat = value;
                self.bltapt = self.advanced(address, self.bltamod, ends_row);
                BlitterCycle::Read {
                    channel: Channel::A,
                    address,
                    value,
                }
            }
            Slot::B => {
                let address = self.bltbpt;
                let value = memory.read_word(address);
                self.load_b(value);
                self.bltbpt = self.advanced(address, self.bltbmod, ends_row);
                BlitterCycle::Read {
                    channel: Channel::B,
                    address,
                    value,
                }
            }
            Slot::C => {
                let address = self.bltcpt;
                let value = memory.read_word(address);
                self.bltcdat = value;
                self.bltcpt = self.advanced(address, self.bltcmod, ends_row);
                BlitterCycle::Read {
                    channel: Channel::C,
                    address,
                    value,
                }
            }
            Slot::D => {
                if sequence.immediate && !self.word_combined {
                    // USE code 1: Table 6-2 shows the word written in the
                    // first cycle of its own period.
                    self.combine_word();
                }
                self.write_pending(memory)
            }
            Slot::Idle => BlitterCycle::Internal,
        };

        let last_word = self.rows_left <= 1 && self.row_words_left <= 1;
        let period_len = if last_word {
            sequence.last_period_len()
        } else {
            sequence.period.len()
        };
        if index + 1 < period_len {
            self.slot = index as u8 + 1;
            return cycle;
        }

        // The period of this word is over.
        if !self.word_combined {
            self.combine_word();
        }
        self.word_combined = false;
        self.slot = 0;
        if last_word {
            self.row_words_left = 0;
            self.rows_left = 0;
            if sequence.tail.is_empty() {
                self.finish();
            } else {
                self.phase = Phase::Tail;
            }
        } else if self.row_words_left <= 1 {
            self.row_words_left = self.width;
            self.rows_left -= 1;
        } else {
            self.row_words_left -= 1;
        }
        cycle
    }

    /// One cycle after the last word of an area blit: the last result is
    /// written, for some USE codes after a cycle without bus access.
    fn step_tail(&mut self, memory: &mut impl ChipMemory) -> BlitterCycle {
        let tail = self.sequence().tail;
        let cycle = match tail.get(usize::from(self.slot)) {
            Some(Slot::D) => self.write_pending(memory),
            _ => BlitterCycle::Internal,
        };
        self.slot = self.slot.saturating_add(1);
        if usize::from(self.slot) >= tail.len() {
            self.finish();
        }
        cycle
    }

    /// Sends the current word through the data path: masks, shifter,
    /// function generator, fill and zero detector. The result waits in
    /// BLTDDAT.
    fn combine_word(&mut self) {
        let first_in_row = self.row_words_left >= self.width;
        let last_in_row = self.row_words_left <= 1;
        let descending = self.descending();

        // "These masks are 'anded' with the source data, before any shifts
        // are applied. [...] The first word of each row is anded with
        // BLTAFWM, and the last word is 'anded' with BLTALWM. If the width
        // of the row is a single word, both masks are applied
        // simultaneously." In descending mode the first word mask still
        // masks "the first word fetched" (AHRM chapter 6, "Shifts and Masks"
        // and "Descending Mode"). The masks act on the A data register
        // whether or not the channel fetches: "Disabling a channel simply
        // turns off the memory fetches for that channel; all other
        // operations are still performed".
        let mut a = self.bltadat;
        if first_in_row {
            a &= self.bltafwm;
        }
        if last_in_row {
            a &= self.bltalwm;
        }
        let a_shift = self.bltcon0 >> bltcon0::ASH_SHIFT;
        let a_shifted = logic::barrel_shift(self.a_old, a, a_shift, descending);
        self.a_old = a;

        let function = (self.bltcon0 & bltcon0::LF_MASK) as u8;
        let mut result = logic::minterms(function, a_shifted, self.b_hold, self.bltcdat);

        // "Area fills take place after all shifts, masks and logical
        // combination of sources" (AHRM chapter 6, "Area Fill Mode"). The
        // fill state starts each row as the FCI bit.
        // UNDOCUMENTED: what happens when both fill enable bits are set.
        // Exclusive fill is given the say.
        // UNDOCUMENTED: fill in ascending mode. The manual only says that
        // "area fill only works correctly in descending mode". The same
        // logic runs here in both modes: each word is filled from its
        // rightmost bit and the state is carried to the word fetched next,
        // which in ascending mode is the word to the right, not to the left.
        let exclusive = self.bltcon1 & bltcon1::EFE != 0;
        if exclusive || self.bltcon1 & bltcon1::IFE != 0 {
            if first_in_row {
                self.fill_carry = self.bltcon1 & bltcon1::FCI != 0;
            }
            result = logic::fill(result, &mut self.fill_carry, exclusive);
        }

        // "If there are any 1-bits generated, this logic indicates that the
        // area of the blit contained at least one 1-bit" (AHRM chapter 6,
        // "Blitter Block Diagram"); it comes after the fill ("Blitter Key
        // Points").
        if result != 0 {
            self.zero = false;
        }
        self.bltddat = result;
        self.d_pending = true;
        self.d_pending_ends_row = last_in_row;
        self.word_combined = true;
    }

    /// The D slot: writes the waiting result, if there is one.
    fn write_pending(&mut self, memory: &mut impl ChipMemory) -> BlitterCycle {
        if !self.d_pending {
            return BlitterCycle::Internal;
        }
        self.d_pending = false;
        let address = self.bltdpt;
        self.bltdpt = self.advanced(address, self.bltdmod, self.d_pending_ends_row);
        if self.output_off() {
            // UNDOCUMENTED: with DOFF set the Enhanced Chip Set "disables
            // the output of the Blitter hardware on channel D", which
            // "allows inputs to channels A, B and C and certain address
            // modification if necessary" (AHRM appendix C). The cycle is
            // kept, the pointer of D moves as usual, and nothing is written.
            return BlitterCycle::Internal;
        }
        let value = self.bltddat;
        memory.write_word(address, value);
        BlitterCycle::Write { address, value }
    }

    /// One cycle of a line.
    ///
    /// UNDOCUMENTED: the manual says that in line mode the width in BLTSIZE
    /// "must be set to two", not what the width does. It is not looked at
    /// here: the line has as many pixels as the height field says, 1024 for
    /// zero.
    fn step_line(&mut self, memory: &mut impl ChipMemory) -> BlitterCycle {
        let slot = self.slot.min(LINE_WRITE_SLOT);
        if slot < LINE_WRITE_SLOT {
            self.slot = slot + 1;
            if slot == LINE_FETCH_SLOT && self.uses(bltcon0::USEC) {
                let address = self.bltcpt;
                let value = memory.read_word(address);
                self.bltcdat = value;
                return BlitterCycle::Read {
                    channel: Channel::C,
                    address,
                    value,
                };
            }
            // UNDOCUMENTED: the manual has SRCA set and SRCB clear for a
            // line. Neither bit causes a fetch here in line mode: BLTAPT is
            // the error accumulator and not an address, and the texture is
            // the word the processor loaded into BLTBDAT. With USEC clear,
            // the word in BLTCDAT is used as it is.
            return BlitterCycle::Internal;
        }

        // The pixel's bit: "The A data register should be preloaded with
        // $8000. Both word masks should be set to $FFFF. The A shift value
        // should be set to the x coordinate of the first point (x1) modulo
        // 15" (AHRM chapter 6, "Line Mode"; the SimpleLine example takes the
        // low four bits of x1, that is, modulo 16).
        // UNDOCUMENTED: the part the two masks play in line mode. Each pixel
        // is treated as a row one word wide, where "both masks are applied".
        // UNDOCUMENTED: how the dots that SING ("single bit per horizontal
        // line") leaves out are left out. After the first dot on a
        // horizontal line the A input is zero until the line moves up or
        // down; the cycles stay the same.
        let single = self.bltcon1 & bltcon1::SING != 0;
        let a = if single && self.line_dot_done {
            0
        } else {
            (self.bltadat & self.bltafwm & self.bltalwm) >> (self.bltcon0 >> bltcon0::ASH_SHIFT)
        };
        self.line_dot_done = true;

        // The texture: "The B shift value should be set to the bit number at
        // which to start the line texture (zero means the last significant
        // bit)", and BLTBDAT holds "the line texture pattern, if any, or
        // $FFFF for a solid line".
        // UNDOCUMENTED: the manual does not say in so many words how the
        // pattern moves from pixel to pixel. The bit number goes down by one
        // per pixel and wraps from 0 to 15; this is the order in which the
        // RotateBits example of chapter 6, which starts at bit 15, turns one
        // raster word into sixteen pixels. The texture bit takes the place
        // of all sixteen bits of source B.
        let texture_bit = self.bltcon1 >> bltcon1::BSH_SHIFT;
        let b = if self.bltbdat & (1 << texture_bit) != 0 {
            0xFFFF
        } else {
            0
        };

        let function = (self.bltcon0 & bltcon0::LF_MASK) as u8;
        let value = logic::minterms(function, a, b, self.bltcdat);
        if value != 0 {
            self.zero = false;
        }
        self.bltddat = value;

        let address = self.bltdpt;
        let cycle = if self.uses(bltcon0::USED) && !self.output_off() {
            memory.write_word(address, value);
            BlitterCycle::Write { address, value }
        } else {
            BlitterCycle::Internal
        };

        self.advance_line();
        self.slot = 0;
        self.rows_left = self.rows_left.saturating_sub(1);
        if self.rows_left == 0 {
            self.finish();
        }
        cycle
    }

    /// Moves a line on by one pixel.
    ///
    /// AHRM chapter 6, "Line Mode": BLTAPT starts as 4dy - 2dx with SIGN set
    /// when that is negative, BLTAMOD is 4(dy - dx) and BLTBMOD is 4dy,
    /// where dx is the longer and dy the shorter extent of the line. The
    /// manual gives these values and not the rule that uses them; the rule
    /// follows from them. They are the terms of the integer line algorithm
    /// with an error term, here at twice its usual scale: while the error is
    /// negative the line keeps to its row or column and 4dy, which is not
    /// negative, is added; otherwise it also takes the step in the other
    /// direction and 4(dy - dx), which is not positive, is added. No other
    /// use of the two increments keeps the accumulator within bounds, and a
    /// start value of zero counts as "not negative" because the processor
    /// sets SIGN only "if this value is negative". (Appendix A gives the
    /// start value as "2Y-X": the same number counted in words, the lowest
    /// bit of a pointer being ignored.)
    /// Appendix A names the directions: with SUD set the line "always" moves
    /// horizontally and "sometimes up or down", with SUD clear it always
    /// moves vertically; AUL says "always up or left", SUL "sometimes up or
    /// left". That reading gives the eight octants of Table 6-3 in the order
    /// of Figure 6-8, counter-clockwise from the one right of and just above
    /// the starting point.
    ///
    /// UNDOCUMENTED: appendix A calls BLTAPTL the accumulator; the sign is
    /// taken from bit 15 of the pointer after the addition.
    /// UNDOCUMENTED: the manual has BLTCMOD and BLTDMOD both set to the
    /// width of the bitplane and both pointers to the first pixel. It does
    /// not say what happens when the two modulos differ. Here BLTCMOD moves
    /// both pointers and BLTDMOD is not looked at: a line is read and
    /// written at the same place, so one modulo is enough. Both pointers
    /// move whether or not their USE bits are set.
    const fn advance_line(&mut self) {
        let negative = self.bltcon1 & bltcon1::SIGN != 0;
        let term = if negative { self.bltbmod } else { self.bltamod };
        self.bltapt = self.moved(self.bltapt, Self::modulo_offset(term));

        let sometimes_back = self.bltcon1 & bltcon1::SUL != 0;
        let always_back = self.bltcon1 & bltcon1::AUL != 0;
        if self.bltcon1 & bltcon1::SUD != 0 {
            if !negative {
                self.line_step_vertical(sometimes_back);
            }
            self.line_step_horizontal(always_back);
        } else {
            if !negative {
                self.line_step_horizontal(sometimes_back);
            }
            self.line_step_vertical(always_back);
        }

        if self.bltapt & 0x8000 != 0 {
            self.bltcon1 |= bltcon1::SIGN;
        } else {
            self.bltcon1 &= !bltcon1::SIGN;
        }

        // The texture moves on to the next lower bit.
        let texture_bit = (self.bltcon1 >> bltcon1::BSH_SHIFT).wrapping_sub(1) & 0x0F;
        self.bltcon1 = (self.bltcon1 & !bltcon1::BSH_MASK) | (texture_bit << bltcon1::BSH_SHIFT);
    }

    /// Moves the pixel one place left or right: the A shift counts, and when
    /// it leaves the word the pointers move to the neighbouring word.
    const fn line_step_horizontal(&mut self, left: bool) {
        let shift = self.bltcon0 >> bltcon0::ASH_SHIFT;
        let (shift, word_offset) = match (left, shift) {
            (false, 15) => (0, 2),
            (false, shift) => (shift + 1, 0),
            (true, 0) => (15, -2),
            (true, shift) => (shift - 1, 0),
        };
        self.bltcon0 = (self.bltcon0 & !bltcon0::ASH_MASK) | (shift << bltcon0::ASH_SHIFT);
        self.bltcpt = self.moved(self.bltcpt, word_offset);
        self.bltdpt = self.moved(self.bltdpt, word_offset);
    }

    /// Moves the pixel one row up or down: both pointers move by the modulo
    /// of channel C, which the processor set to the width of the bitplane in
    /// bytes (see [`Blitter::advance_line`] on the modulo of channel D).
    const fn line_step_vertical(&mut self, up: bool) {
        let mut offset = Self::modulo_offset(self.bltcmod);
        if up {
            offset = -offset;
        }
        self.bltcpt = self.moved(self.bltcpt, offset);
        self.bltdpt = self.moved(self.bltdpt, offset);
        self.line_dot_done = false;
    }

    /// Ends the blit: BBUSY goes off and the interrupt event is raised.
    const fn finish(&mut self) {
        self.phase = Phase::Idle;
        self.slot = 0;
        self.interrupt = true;
    }
}
