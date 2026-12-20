//! The eight sprite DMA channels.
//!
//! Sources: HRM chapter 4, "Forming a Sprite" (data structure, SPRxPOS,
//! SPRxCTL, "End-of-data Words"), "Displaying a Sprite", "Reusing Sprite DMA
//! Channels" and "Sprite Hardware Details"; Appendix A, SPRxPT, SPRxPOS,
//! SPRxCTL.
//!
//! # The channel as the manual describes it
//!
//! Each channel has two DMA slots in every line. The pointer SPRxPT is
//! written by the program during vertical blanking. Then:
//!
//! 1. The channel reads two words through the pointer and writes them to
//!    SPRxPOS and SPRxCTL. They hold the first line of the sprite (VSTART)
//!    and the line after its last one (VSTOP).
//! 2. It waits until the vertical beam position equals VSTART.
//! 3. From that line on it reads two words per line and writes them to
//!    SPRxDATA and SPRxDATB, in this order.
//! 4. On the line whose number equals VSTOP the two words go to SPRxPOS and
//!    SPRxCTL instead, and the channel is back at step 2. Because the
//!    comparison is for equality, a VSTART that the beam has already passed
//!    is never met: the channel rests until the next field.
//!
//! "If the count of VSTOP - VSTART equals zero, no sprite output occurs. The
//! next data word pair will be fetched, but it will not be stored into the
//! sprite data registers. It will instead become the next pair of data words
//! for SPRxPOS and SPRxCTL" ("Sprite Hardware Details"): the comparison with
//! VSTOP comes before the one with VSTART.

use super::beam::VideoStandard;
use super::bitplanes::FetchMode;
use super::{Agnus, ChipMemory, RegisterBus, Slot, dma, reg};

/// The line on which every sprite channel reads its first pair of control
/// words: 25 for PAL, 20 for NTSC.
///
/// UNDOCUMENTED: the manual says that the sprite pointers must be written
/// "during the vertical blanking interval" of every field (chapter 4,
/// "Resetting the Address Pointers") and that the channel then reads its
/// control words, but not on which line it does so. The line must come after
/// the program had its chance to write the pointers. Here it is the line on
/// which the minimum vertical blanking ends: "The range starts at line 0 and
/// ends at line 20 for NTSC or line 25 for PAL" (chapter 7, "Vertical
/// Blanking Interrupt"). On the lines before it there is no sprite DMA.
pub const fn sprite_first_line(standard: VideoStandard) -> u16 {
    match standard {
        VideoStandard::Pal => 25,
        VideoStandard::Ntsc => 20,
    }
}

/// One sprite DMA channel: the pointer and the vertical comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpriteChannel {
    /// SPRxPT: address of the next word to fetch.
    pub pointer: u32,
    /// First line of the sprite: SPRxPOS bits 15 to 8 and SPRxCTL bit 2, on
    /// Alice also bit 6.
    pub vstart: u16,
    /// The line after the last line of the sprite: SPRxCTL bits 15 to 8 and
    /// bit 1, on Alice also bit 5.
    pub vstop: u16,
    /// The beam is between VSTART and VSTOP: data words are fetched.
    pub active: bool,
}

impl SpriteChannel {
    /// Takes the vertical start from a word written to SPRxPOS.
    pub(super) fn write_pos(&mut self, value: u16) {
        self.vstart = (self.vstart & 0x300) | (value >> 8);
    }

    /// Takes the vertical stop and the high bit of the vertical start from a
    /// word written to SPRxCTL. The write also ends the fetching of data:
    /// "Writing into the SPRxCTL register disabled the sprite. Now the sprite
    /// DMA channel will wait until the vertical beam counter value is the
    /// same as the data in the VSTART (Y value) part of SPRxPOS" (HRM chapter
    /// 4, "Sprite Hardware Details").
    ///
    /// `alice`: each of the two lines has a tenth bit, E9 and L9 in J.
    /// Schimanski, "Amiga Hardware ... auf einen Schlag", 1996, page 571.
    pub(super) fn write_ctl(&mut self, value: u16, alice: bool) {
        self.vstop = (value >> 8) | ((value & 0x0002) << 7);
        self.vstart = (self.vstart & 0x0FF) | ((value & 0x0004) << 6);
        if alice {
            self.vstart |= (value & 0x0040) << 3;
            self.vstop |= (value & 0x0020) << 4;
        }
        self.active = false;
    }
}

impl Agnus {
    /// Puts the channels into their state at the start of a field: none of
    /// them is fetching data.
    pub(super) fn sprites_begin_frame(&mut self) {
        for sprite in &mut self.sprites {
            sprite.active = false;
        }
    }

    /// Decides for each channel what it does on the line that begins.
    ///
    /// UNDOCUMENTED: when the vertical comparisons are made. Here they are
    /// made once per line, when the line begins, and whether or not sprite
    /// DMA is on. A write to SPRxPOS or SPRxCTL later in the line counts from
    /// the next line.
    pub(super) fn sprites_begin_line(&mut self) {
        let v = self.beam.v;
        let first = sprite_first_line(self.effective_standard());
        let mut control = 0u8;
        let mut data = 0u8;
        if v >= first {
            for (index, sprite) in self.sprites.iter_mut().enumerate() {
                let bit = 1u8 << index;
                if v == first || v == sprite.vstop {
                    sprite.active = false;
                    control |= bit;
                } else {
                    if v == sprite.vstart {
                        sprite.active = true;
                    }
                    if sprite.active {
                        data |= bit;
                    }
                }
            }
        }
        self.sprite_control_lines = control;
        self.sprite_data_lines = data;
    }

    /// Performs a sprite slot: reads the word the pointer of the channel
    /// points to, advances the pointer by one word and hands the word to
    /// SPRxPOS or SPRxCTL (control words) or to SPRxDATA or SPRxDATB (data
    /// words). Control words also load the vertical comparison of the
    /// channel itself, since SPRxPOS and SPRxCTL are registers of both Agnus
    /// and Denise (Appendix B: "A D").
    pub(super) fn sprite_fetch(
        &mut self,
        cell: u8,
        memory: &mut impl ChipMemory,
        bus: &mut impl RegisterBus,
    ) -> Slot {
        let index = usize::from((cell >> 1) & dma::CELL_INDEX);
        let second = cell & 1 != 0;
        let control = self.sprite_control_lines & (1 << index) != 0;
        let mask = self.pointer_mask();
        let alice = self.is_aga();
        let sprite = &mut self.sprites[index];
        // AGA: bits 3 and 2 of FMODE make the pieces of a sprite two or four
        // words wide ("How to Code 7": the control words are then "2
        // longwords" or "2 double long words").
        //
        // The control word is the first word of its piece, for Lisa as for
        // Alice. For SPRxCTL that is in the autodocs of graphics.library
        // (NDK 3.2, AllocSpriteDataA, "BUGS"): the attach bit is "bit 7 of
        // the 3rd word" of a 32-bit sprite and "bit 7 of the 5th word" of a
        // 64-bit one. UNDOCUMENTED: that it is the same for SPRxPOS.
        let count = FetchMode::from_fmode(self.fmode >> 2).words();
        let words = if count == 1 {
            [memory.read_word(sprite.pointer), 0, 0, 0]
        } else {
            Self::read_piece(memory, sprite.pointer, count)
        };
        let word = words[0];
        sprite.pointer = sprite.pointer.wrapping_add(2 * u32::from(count)) & mask;
        let base = reg::SPR0POS + 8 * index as u16;
        let offset = match (control, second) {
            (true, false) => {
                sprite.write_pos(word);
                base
            }
            (true, true) => {
                sprite.write_ctl(word, alice);
                base + 2
            }
            (false, false) => base + 4,
            (false, true) => base + 6,
        };
        if count == 1 {
            bus.write_register(offset, word);
        } else {
            bus.write_wide(offset, &words[..usize::from(count)]);
        }
        Slot::Sprite(index as u8)
    }
}
