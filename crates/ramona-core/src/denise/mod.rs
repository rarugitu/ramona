//! Denise, the chip of the original chip set (OCS) that makes the pixels.
//!
//! Denise turns the bitplane and sprite data that Agnus fetches into colours:
//! it holds the bitplane shift registers, the sprite shift registers and
//! horizontal comparators, the colour table, the priority and collision
//! logic, and (for no reason of video) the joystick-mouse counters. It has
//! no beam counters, no DMA and no Copper: those are Agnus. Everything Denise
//! knows arrives as a register write.
//!
//! # Sources
//!
//! Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd edition (AHRM):
//! chapter 3 (playfield hardware), chapter 4 (sprite hardware), chapter 7
//! (system control hardware: priority and collision), chapter 8 (controller
//! ports), appendices A and B (register summaries) and appendix C (enhanced
//! chip set). Section, table and figure names are noted next to the
//! behaviour they describe. The text copy of the manual has OCR damage;
//! where a table had to be checked against prose or against the page scans
//! of the book, a comment says so. Figure 6-9 ("DMA Time Slot Allocation",
//! in the blitter chapter), which exists only as a picture, gives the
//! latency of the bitplane data.
//!
//! Where the manual does not determine a behaviour, the simplest behaviour
//! consistent with its text was chosen and marked `UNDOCUMENTED:`. The
//! choices of timing are collected in [`timing`]; the others are next to the
//! code they concern. None of them is a measurement.
//!
//! # How the machine drives Denise
//!
//! The machine advances the chip set one colour clock (CCK) at a time. A PAL
//! line has 227 colour clocks, numbered by the horizontal counter `h` from
//! $00 to $E2. In each colour clock the machine
//!
//! 1. delivers the register writes that happen on the chip bus in that
//!    colour clock, with [`Denise::write_register`] (and reads with
//!    [`Denise::read_register`]), then
//! 2. calls [`Denise::tick`] with `h` and gets the four pixels of that colour
//!    clock.
//!
//! Writes by the processor, by the Copper and by the DMA channels of Agnus
//! all arrive the same way. Bitplane data comes in through BPLxDAT and sprite
//! data through SPRxPOS, SPRxCTL, SPRxDATA and SPRxDATB, as in the hardware.
//!
//! # Pixel positions
//!
//! One colour clock is two low-resolution pixels or four high-resolution
//! pixels. The horizontal positions in DIWSTRT, DIWSTOP and SPRxPOS/SPRxCTL
//! count low-resolution pixels, that is half colour clocks, whatever the
//! resolution of the playfield. The manual names the bits accordingly: the
//! horizontal counter that VHPOSR reads is "H8-H1", the horizontal start in
//! SPRxPOS is "SH8-SH1" with "SH0" in SPRxCTL, and the display window
//! registers hold "H7-H0" (AHRM appendix A).
//!
//! `tick(h, ..)` returns the four high-resolution-sized pixels that leave
//! the chip during colour clock `h`. **The pixel that leaves the chip at the
//! start of colour clock `h` has the horizontal position `2 * h - 9`**
//! ([`timing::POSITION_LAG`], from AHRM Figure 6-9 and chapter 3):
//!
//! | index | low-resolution position | high-resolution position |
//! |-------|-------------------------|--------------------------|
//! | 0 | `2 * h - 9` | `4 * h - 18` |
//! | 1 | `2 * h - 9` | `4 * h - 17` |
//! | 2 | `2 * h - 8` | `4 * h - 16` |
//! | 3 | `2 * h - 8` | `4 * h - 15` |
//!
//! In low resolution, indices 0 and 1 are the same pixel and so are 2 and 3.
//! A PAL line has the positions 0 to 453, and they run on into the next line:
//! the first nine half colour clocks of a line (`h` = $00 to the first half of
//! $04) have the positions 445 to 453 ([`timing::position`]). After a line of
//! another length, such as the long line of an NTSC machine, they are others:
//! the machine says how long each line was ([`Denise::line_ended`]). Position $81,
//! the left edge of the normal display window, is index 0 of `tick($45, ..)`.
//!
//! With that:
//!
//! - **Display window.** The window is open at the positions `P` with
//!   `HSTART <= P < HSTOP`, where `HSTART` is DIWSTRT bits 7-0 and `HSTOP` is
//!   `$100` plus DIWSTOP bits 7-0. The normal window, $81 to $1C1, is 320
//!   positions wide: it opens with `tick($45, ..)`, and its last four
//!   positions, 445 to 448, are the pixels of `tick($00, ..)` and
//!   `tick($01, ..)` of the next line. Outside the window, and in colour
//!   clocks that the machine reports as outside the vertical window, the
//!   pixel is the background colour COLOR00.
//! - **Sprites.** An armed sprite whose horizontal start is `S` shows its
//!   leftmost bit at position `S + SPRITE_START_DELAY` (the delay is 0) and
//!   the following 15 bits at the following 15 positions.
//! - **Bitplanes.** The word that a write to BPL1DAT in colour clock `h`
//!   loads leaves the chip, leftmost bit first, from
//!   `BITPLANE_OUTPUT_DELAY + scroll` low-resolution pixels after the start
//!   of that colour clock (the delay is 12, which is six colour clocks, and
//!   `scroll` is the playfield's delay from BPLCON1). Its leftmost bit is
//!   index 0 of `tick(h + 6, ..)` when the scroll delay is zero, at position
//!   `2 * h + 3 + scroll`. A bit is one low-resolution pixel wide, or one
//!   high-resolution pixel in high resolution, where the leftmost bit has
//!   the high-resolution position `4 * h + 6 + 2 * scroll`.
//! - **Register writes.** A write delivered in colour clock `h` is in effect
//!   for all four pixels of `tick(h, ..)`, that is from position
//!   `2 * h - 9`.
//!
//! The latencies in this list are the constants of [`timing`], where each is
//! explained. The first two items of that module come from the manual; the
//! others are choices.
//!
//! The vertical state that the machine passes to `tick` applies to the four
//! pixels of that call. Because the positions lag behind the horizontal
//! counter, the picture line of Denise starts 4.5 colour clocks after the
//! line of the machine: when the machine changes the vertical state at
//! `h = 0`, the change falls between positions 444 and 445.
//!
//! Horizontal blanking is not Denise's business here: the machine knows the
//! blanking positions and discards or blacks those pixels. Vertical blanking
//! is passed in and only sets the blanking flag of the pixels.
//!
//! # State
//!
//! [`Denise`] is plain data: no allocation, no time of its own, no
//! randomness. The same sequence of calls always gives the same pixels. See
//! [`Denise::new`] for the reset state.
//!
//! # Enhanced chip set
//!
//! What only the enhanced Denise does is marked `// ECS:`. It is, from AHRM
//! appendix C:
//!
//! - DENISEID, and the horizontal bits of DIWHIGH;
//! - SuperHires with its colour registers, see [`superhires`];
//! - the 70 ns sprite positions of SuperHires (SHSH1 in SPRxCTL);
//! - border blank (BRDRBLNK in BPLCON3, if ENBPLCN3 of BPLCON0 enables that
//!   register) and KILLEHB in BPLCON2.
//!
//! The genlock bits (ZDBPSEL, ZDBPEN and ZDCTEN in BPLCON2, BRDNTRAN in
//! BPLCON3) say where an external picture shows through. There is no
//! genlock here: they are stored and change nothing. So are BPLHWRM and
//! SPRHWRM of BPLCON0, which the appendix names and does not explain. It
//! does not describe sprites in the border.

mod bitplanes;
mod collision;
mod joy;
mod lisa;
mod priority;
pub mod registers;
mod sprites;
pub mod superhires;
pub mod support;
pub mod timing;

use bitplanes::{Bitplanes, PlayfieldMode, playfield_mode};
use collision::Collisions;
use lisa::Lisa;
use priority::{DualLayer, Priorities, dual_playfield_layer, front_sprite, sprite_in_front_of};
use sprites::Sprites;

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

pub use joy::ControllerPins;
pub use registers::owns_register;

/// The revision of the chip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Revision {
    /// The original Denise, 8362.
    #[default]
    Original,
    /// The enhanced Denise, 8373 (AHRM appendix C). See "Enhanced chip
    /// set" in the [module text](self).
    Enhanced,
    /// The AGA chip Lisa. See the text of the module `lisa`.
    Aga,
}

impl Revision {
    /// Whether the chip has what the enhanced Denise added.
    #[must_use]
    pub const fn is_enhanced(self) -> bool {
        matches!(self, Revision::Enhanced | Revision::Aga)
    }
}

/// What kind of Denise this is. It does not change while the chip runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The revision of the chip.
    pub revision: Revision,
    /// Whether the chip has the extra-half-brite mode.
    ///
    /// AHRM chapter 3, "Color selection in extra half brite (EHB) mode": with
    /// six bitplanes, HOMOD clear and DBLPF clear, "the color register output
    /// selected by the first five bitplanes is shifted to half-intensity by
    /// the sixth bitplane". The manual describes the mode without saying
    /// which chips have it; it is an option here so that a chip without it
    /// can be modelled.
    pub extra_half_brite: bool,
}

impl Default for Config {
    /// The original chip with extra-half-brite.
    fn default() -> Self {
        Self {
            revision: Revision::Original,
            extra_half_brite: true,
        }
    }
}

/// What Denise cannot know by itself about the line it is on. The machine
/// takes it from Agnus, which has the vertical counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VerticalState {
    /// The line is inside the vertical display window (from VSTART of
    /// DIWSTRT up to, not including, VSTOP of DIWSTOP).
    pub in_display_window: bool,
    /// The line is in vertical blanking.
    pub blanking: bool,
}

impl VerticalState {
    /// A line inside the vertical display window.
    pub const DISPLAY: Self = Self {
        in_display_window: true,
        blanking: false,
    };
    /// A visible line above or below the display window: border.
    pub const BORDER: Self = Self {
        in_display_window: false,
        blanking: false,
    };
    /// A line in vertical blanking.
    pub const BLANKING: Self = Self {
        in_display_window: false,
        blanking: true,
    };
}

/// One pixel of output, the size of a high-resolution pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pixel {
    /// The colour: red in bits 11-8, green in bits 7-4, blue in bits 3-0
    /// (AHRM chapter 3, Table 3-3). Bits 15-12 are 0.
    pub rgb: u16,
    /// AGA: the lower four bits of the three components, laid out like
    /// `rgb`, which has the upper four. The other chips have no such bits:
    /// here they are then the same as `rgb`, so that a component goes from
    /// `$00` to `$FF` (see [`rgb12_to_rgb888`]).
    pub fine: u16,
    /// The pixel is in vertical blanking and must be shown black. `rgb` is
    /// then still what the chip would have selected.
    pub blank: bool,
}

/// Expands a 12-bit colour to 8 bits per component: `[red, green, blue]`.
///
/// Each 4-bit component `c` becomes `c * 17`, so that 0 stays 0 and 15
/// becomes 255. This is a convention for the host's picture, not a property
/// of the chip, whose outputs are analogue.
#[must_use]
pub const fn rgb12_to_rgb888(rgb: u16) -> [u8; 3] {
    [
        ((rgb >> 8) & 0xF) as u8 * 17,
        ((rgb >> 4) & 0xF) as u8 * 17,
        (rgb & 0xF) as u8 * 17,
    ]
}

// ECS: bits of the enhanced chip (AHRM appendix C, "Genlock Extensions",
// book page 307; the bit numbers were checked on the page scan).

/// BPLCON0 bit 0, ENBPLCN3: "Enable new BPLCON3 register".
const BPLCON0_ENBPLCN3: u16 = 0x0001;
/// BPLCON2 bit 9, KILLEHB: "Kill halfbrite".
const BPLCON2_KILLEHB: u16 = 0x0200;
/// BPLCON3 bit 5, BRDRBLNK: "Border blank".
const BPLCON3_BRDRBLNK: u16 = 0x0020;

/// A register write that waits for its pixel, see
/// [`timing::register_write_delay`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PendingWrite {
    offset: u16,
    value: u16,
    /// High-resolution pixels still to pass before the write is applied.
    countdown: u8,
}

/// How many delayed register writes can wait at the same time. If more
/// arrive, the oldest one is applied early.
const PENDING_WRITES: usize = 8;

/// The Denise chip.
#[derive(Clone, Debug, PartialEq)]
pub struct Denise {
    config: Config,

    /// BPLCON0 as written.
    bplcon0: u16,
    /// BPLCON1 as written.
    bplcon1: u16,
    /// BPLCON2 as written.
    bplcon2: u16,
    /// BPLCON3 as written. ECS: only the enhanced chip looks at it.
    bplcon3: u16,
    /// ECS: the border is black and not COLOR00, see
    /// [`update_mode`](Self::update_mode).
    border_blank: bool,
    /// The colour mode that BPLCON0 selects.
    mode: PlayfieldMode,
    /// The priorities that BPLCON2 selects.
    priorities: Priorities,

    /// Horizontal start of the display window, a low-resolution position.
    diw_hstart: u16,
    /// Horizontal stop of the display window, a low-resolution position.
    diw_hstop: u16,

    /// COLOR00-COLOR31, 12 bits each.
    colours: [u16; 32],
    /// The colour that hold-and-modify holds.
    ham_hold: u16,

    bitplanes: Bitplanes,
    sprites: Sprites,
    collisions: Collisions,
    counters: joy::Counters,

    /// The length in colour clocks of the raster line before the one in
    /// progress, or 227 if it was shorter.
    line_before: u16,

    /// AGA: the display side of the chip. If it is there, everything above
    /// but the counters rests.
    lisa: Option<Box<Lisa>>,

    /// Delayed register writes, oldest first.
    pending: [PendingWrite; PENDING_WRITES],
    /// How many entries of `pending` are in use.
    pending_len: u8,
}

impl Default for Denise {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Denise {
    /// A chip in its reset state.
    ///
    /// Reset state: every register is zero, every shift register is empty,
    /// no sprite is armed, CLXDAT is zero, the joystick-mouse counters are
    /// zero and the controller pins are released. In terms of the display:
    /// low resolution, no bitplanes, all colours black, and a display window
    /// from position 0 to position $100, which is what DIWSTRT = 0 and
    /// DIWSTOP = 0 mean.
    ///
    /// UNDOCUMENTED: the manual gives no reset values for Denise, apart from
    /// noting that LPEN, LACE and ERSY of BPLCON0 are "reset on power up"
    /// (AHRM appendix A, BPLCON0). All zero is the choice here. Programs
    /// cannot tell on a real machine either, because the ROM writes the
    /// registers before anything is shown.
    #[must_use]
    pub fn new(config: Config) -> Self {
        let mut denise = Self {
            config,
            bplcon0: 0,
            bplcon1: 0,
            bplcon2: 0,
            bplcon3: 0,
            border_blank: false,
            mode: PlayfieldMode::Single,
            priorities: Priorities::default(),
            diw_hstart: 0,
            diw_hstop: 0x0100,
            colours: [0; 32],
            ham_hold: 0,
            bitplanes: Bitplanes::default(),
            sprites: Sprites::default(),
            collisions: Collisions::default(),
            counters: joy::Counters::default(),
            line_before: support::PAL_LINE_CCKS,
            lisa: (config.revision == Revision::Aga).then(|| Box::new(Lisa::new())),
            pending: [PendingWrite::default(); PENDING_WRITES],
            pending_len: 0,
        };
        denise.update_mode();
        denise
    }

    /// Puts the chip back into the reset state of [`Denise::new`].
    ///
    /// The configuration is kept, and so is the length of the raster line
    /// before. So are the controller pins, which are outside the chip: the two
    /// low bits of each joystick-mouse counter keep showing them.
    pub fn reset(&mut self) {
        let mut counters = self.counters.clone();
        counters.reset();
        let line_before = self.line_before;
        *self = Self::new(self.config);
        self.counters = counters;
        self.line_before = line_before;
    }

    /// The configuration the chip was made with.
    #[must_use]
    pub fn config(&self) -> Config {
        self.config
    }

    /// Delivers a write to the custom chip register at `offset` ($000-$1FE,
    /// even). Offsets that Denise does not own are ignored, see
    /// [`owns_register`].
    ///
    /// The write is in effect from the pixel that
    /// [`timing::register_write_delay`] names, which is the first pixel of
    /// the next [`Denise::tick`].
    pub fn write_register(&mut self, offset: u16, value: u16) {
        if let Some(lisa) = &mut self.lisa {
            if offset == registers::JOYTEST {
                self.counters.write_test(value);
            } else {
                lisa.write_register(offset, value);
            }
            return;
        }
        if !owns_register(offset) {
            return;
        }
        self.write_register_delayed(offset, value, timing::register_write_delay(offset));
    }

    /// Delivers the words that a DMA channel fetched in one slot to a data
    /// register: one, or two or four on the AGA chip. The other chips take
    /// the first.
    pub fn write_wide(&mut self, offset: u16, words: &[u16]) {
        if let Some(lisa) = &mut self.lisa {
            lisa.write_wide(offset, words);
        } else if let Some(&word) = words.first() {
            self.write_register(offset, word);
        }
    }

    /// The machine says that a raster line of `length` colour clocks has
    /// ended, before the first [`tick`](Self::tick) of the next one: the
    /// positions of the first pixels of the next line follow from it, see
    /// [`timing::position_after`]. Without it, lines are 227 colour clocks
    /// long.
    #[inline]
    pub fn line_ended(&mut self, length: u16) {
        self.line_before = length.max(support::PAL_LINE_CCKS);
    }

    /// The reset line of the board: what it does to the registers that only
    /// the AGA chip has.
    pub fn reset_line(&mut self) {
        if let Some(lisa) = &mut self.lisa {
            lisa.reset_line();
        }
    }

    /// Applies a write after `delay` more high-resolution pixels.
    fn write_register_delayed(&mut self, offset: u16, value: u16, delay: u8) {
        if delay == 0 {
            self.apply_write(offset, value);
            return;
        }
        if usize::from(self.pending_len) == PENDING_WRITES {
            let oldest = self.pending[0];
            self.pending.copy_within(1.., 0);
            self.pending_len -= 1;
            self.apply_write(oldest.offset, oldest.value);
        }
        self.pending[usize::from(self.pending_len)] = PendingWrite {
            offset,
            value,
            countdown: delay,
        };
        self.pending_len += 1;
    }

    /// Lets one high-resolution pixel pass for the delayed writes and applies
    /// those that are due, oldest first. Returns true if any was applied.
    fn run_pending_writes(&mut self) -> bool {
        let mut applied = false;
        let mut kept = 0;
        for i in 0..usize::from(self.pending_len) {
            let mut write = self.pending[i];
            if write.countdown == 0 {
                self.apply_write(write.offset, write.value);
                applied = true;
            } else {
                write.countdown -= 1;
                self.pending[kept] = write;
                kept += 1;
            }
        }
        self.pending_len = kept as u8;
        applied
    }

    /// The effect of a register write.
    fn apply_write(&mut self, offset: u16, value: u16) {
        use registers::*;
        match offset {
            JOYTEST => self.counters.write_test(value),
            // The strobes tell the real chip where a line starts and what
            // kind of line it is (AHRM appendix A, STREQU to STRVBL). Here
            // the machine passes the horizontal counter and the vertical
            // state to `tick`, so the strobes carry nothing new.
            STREQU | STRVBL | STRHOR | STRLONG => {}
            DIWSTRT => {
                // "DIWSTRT is ... horizontally restricted to the left 3/4 of
                // the display (H8=0)" (AHRM appendix A, DIWSTRT).
                self.diw_hstart = value & 0x00FF;
            }
            DIWSTOP => {
                // "DIWSTOP is ... horizontally restricted to the right 1/4
                // of the display (H8=1)" (AHRM appendix A, DIWSTOP); "the
                // HSTOP value you write is the actual value minus 256"
                // (chapter 3, "Setting the display window stopping
                // position").
                self.diw_hstop = 0x0100 | (value & 0x00FF);
            }
            DIWHIGH => {
                // ECS: bit 5 is H8 of the start and bit 13 is H8 of the stop.
                // "If it is not written, the old scheme for DIWSTRT and
                // DIWSTOP ... holds. If this register is written last in a
                // sequence of setting the display window, it sets direct
                // start and stop positions" (AHRM appendix C, "Display
                // window specification"). So each write to DIWSTRT or
                // DIWSTOP puts the implied H8 back, as above, and a write
                // here replaces both. The original chip has no such
                // register.
                if self.config.revision == Revision::Enhanced {
                    self.diw_hstart = (self.diw_hstart & 0x00FF) | ((value & 0x0020) << 3);
                    self.diw_hstop = (self.diw_hstop & 0x00FF) | ((value & 0x2000) >> 5);
                }
            }
            CLXCON => self.collisions.write_control(value),
            BPLCON0 => {
                self.bplcon0 = value;
                self.update_mode();
            }
            BPLCON1 => {
                self.bplcon1 = value;
                self.update_mode();
            }
            BPLCON2 => {
                self.bplcon2 = value;
                self.priorities = Priorities::from_bplcon2(value);
                self.update_mode();
            }
            BPLCON3 => {
                self.bplcon3 = value;
                self.update_mode();
            }
            BPL1DAT..=BPL6DAT => {
                self.bitplanes
                    .write_data(usize::from((offset - BPL1DAT) >> 1), value);
            }
            SPR0POS..=SPR7DATB => {
                let sprite = usize::from((offset - SPR0POS) >> 3);
                match offset & 6 {
                    0 => self.sprites.write_pos(sprite, value),
                    2 => self.sprites.write_ctl(sprite, value),
                    4 => self.sprites.write_data(sprite, value),
                    _ => self.sprites.write_datb(sprite, value),
                }
            }
            COLOR00..=COLOR31 => {
                // "Bits 15-12: unused" (AHRM chapter 3, Table 3-3).
                self.colours[usize::from((offset - COLOR00) >> 1)] = value & 0x0FFF;
            }
            // The read-only registers, and everything Denise does not own.
            _ => {}
        }
    }

    /// Takes over BPLCON0 to BPLCON3, as far as they choose a mode.
    ///
    /// Of BPLCON0, Denise uses HIRES, BPU, HOMOD and DBLPF. COLOR (bit 9)
    /// switches the colour burst of the composite output and "does not
    /// affect the RGB video signal" (AHRM chapter 3, "Enabling the color
    /// display"). GAUD and ERSY concern a genlock, LPEN the light pen latch
    /// and LACE the vertical counter of Agnus: no effect here.
    ///
    /// ECS (AHRM appendix C, "SuperHires Mode" and "Genlock Extensions"):
    ///
    /// - SHRES, bit 6 of BPLCON0: SuperHires.
    /// - KILLEHB, bit 9 of BPLCON2: "Kill halfbrite". Six planes are then a
    ///   single playfield without the mode, as on a chip that has no
    ///   extra-half-brite.
    /// - BRDRBLNK, bit 5 of BPLCON3: "Border blank", if ENBPLCN3, bit 0 of
    ///   BPLCON0, says "Enable new BPLCON3 register".
    ///
    /// UNDOCUMENTED: the colour of a blanked border. The appendix describes
    /// it for a genlock ("creates a transparent 'frame' surrounding the
    /// active area"). Here, where nothing is behind the picture, it is
    /// black. KILLEHB is in BPLCON2 and is taken without ENBPLCN3.
    fn update_mode(&mut self) {
        let enhanced = self.config.revision == Revision::Enhanced;
        let half_brite =
            self.config.extra_half_brite && !(enhanced && self.bplcon2 & BPLCON2_KILLEHB != 0);
        self.mode = playfield_mode(self.bplcon0, half_brite);
        let superhires = self.bitplanes.superhires();
        self.bitplanes
            .configure(self.bplcon0, self.bplcon1, enhanced);
        if superhires != self.bitplanes.superhires() {
            self.sprites.forget_previous();
        }
        self.border_blank = enhanced
            && self.bplcon0 & BPLCON0_ENBPLCN3 != 0
            && self.bplcon3 & BPLCON3_BRDRBLNK != 0;
    }

    /// Reads the custom chip register at `offset`, if it is one that Denise
    /// answers: CLXDAT, JOY0DAT, JOY1DAT and, on the enhanced chip,
    /// DENISEID. For everything else the result is `None`: Denise does not
    /// drive the bus.
    ///
    /// Reading CLXDAT clears it.
    pub fn read_register(&mut self, offset: u16) -> Option<u16> {
        match offset {
            registers::JOY0DAT => Some(self.counters.read(0)),
            registers::JOY1DAT => Some(self.counters.read(1)),
            registers::CLXDAT => Some(match &mut self.lisa {
                Some(lisa) => lisa.read_collisions(),
                None => self.collisions.read_data(),
            }),
            // ECS: "The original Denise (8362) does not have this register,
            // so whatever value is left over on the bus from the last cycle
            // will be there. The enhanced HighRes Denise (8373) will return
            // $FC in the lower 8 bits" (AHRM appendix C).
            registers::DENISEID => match self.config.revision {
                Revision::Original => None,
                Revision::Enhanced => Some(timing::DENISEID_UPPER_BITS | 0x00FC),
                Revision::Aga => Some(timing::LISAID),
            },
            _ => None,
        }
    }

    /// CLXDAT without the clearing that a read does. For debuggers and
    /// tests.
    #[must_use]
    pub fn peek_clxdat(&self) -> u16 {
        if let Some(lisa) = &self.lisa {
            return lisa.collisions();
        }
        self.collisions.data()
    }

    /// BPLCON0 as it was last written (a write that is still on its way
    /// through the chip counts when it has taken effect). For debuggers
    /// and tests.
    #[must_use]
    pub fn bplcon0(&self) -> u16 {
        if let Some(lisa) = &self.lisa {
            return lisa.bplcon0();
        }
        self.bplcon0
    }

    /// The twelve bits of colour register `index` (0 is COLOR00), or 0 for
    /// an index above 31 (255 on the AGA chip, whose upper four bits of each
    /// component these are). For debuggers and tests.
    #[must_use]
    pub fn colour(&self, index: usize) -> u16 {
        if let Some(lisa) = &self.lisa {
            return lisa::pack(lisa.colour(index) >> 4);
        }
        self.colours.get(index).copied().unwrap_or(0)
    }

    /// Bit n set: sprite n is armed, that is, SPRxDATA was written after the
    /// last write to SPRxCTL. For debuggers and tests.
    #[must_use]
    pub fn armed_sprites(&self) -> u8 {
        if let Some(lisa) = &self.lisa {
            return lisa.armed_sprites();
        }
        self.sprites.armed()
    }

    /// Sets the four direction pins of controller port `port` (0 is the port
    /// read through JOY0DAT, 1 the one read through JOY1DAT; only the lowest
    /// bit of `port` is used).
    ///
    /// The counters are clocked by the change, see [`ControllerPins`] and
    /// the manual's joystick table: after this call, JOYxDAT bit 1 is
    /// `right`, bit 9 is `left`, bit 1 xor bit 0 is `back` and bit 9 xor
    /// bit 8 is `forward`.
    pub fn set_controller_pins(&mut self, port: usize, pins: ControllerPins) {
        self.counters.set_pins(port, pins);
    }

    /// The pins of controller port `port` as they were last set, by
    /// [`Denise::set_controller_pins`] or [`Denise::move_mouse`].
    #[must_use]
    pub fn controller_pins(&self, port: usize) -> ControllerPins {
        self.counters.pins(port)
    }

    /// Moves a mouse on controller port `port` by `dx` counts to the right
    /// and `dy` counts down (negative: left, up).
    ///
    /// "The counters increment when the mouse is moved to the right or
    /// 'down' (toward you)" (AHRM chapter 8, "Reading mouse/trackball
    /// controllers"). The pins go through one quadrature step per count, so
    /// the counters change by exactly `dx` and `dy`, wrapping at 8 bits.
    pub fn move_mouse(&mut self, port: usize, dx: i8, dy: i8) {
        self.counters.move_mouse(port, dx, dy);
    }

    /// True if the low-resolution position `x` is inside the horizontal
    /// display window.
    ///
    /// The window starts at HSTART and stops before HSTOP: the normal values
    /// $81 and $1C1 are 320 apart for a display 320 pixels wide (AHRM
    /// chapter 3, "Defining the size of the display window").
    ///
    /// UNDOCUMENTED: how the chip arrives at this. Here it is a comparison
    /// of the position against both values, with no memory: a window whose
    /// stop position is beyond the last position of the line (above 453 on
    /// a PAL line) stays open up to position 453 and is closed again at
    /// position 0.
    #[inline]
    fn in_horizontal_window(&self, x: u16) -> bool {
        self.diw_hstart <= x && x < self.diw_hstop
    }

    /// Advances the chip by one colour clock and returns its four pixels.
    ///
    /// `h` is the horizontal counter of the colour clock, $00 to $E2 on a
    /// PAL line; the module documentation says which positions the four
    /// pixels have. The register writes of this colour clock must have been
    /// delivered before the call.
    pub fn tick(&mut self, h: u16, vertical: VerticalState) -> [Pixel; 4] {
        if let Some(lisa) = &mut self.lisa {
            return lisa.tick(self.line_before, h, vertical);
        }
        if self.bitplanes.superhires() {
            return self.tick_superhires(h, vertical);
        }
        let mut out = [Pixel {
            rgb: 0,
            fine: 0,
            blank: vertical.blanking,
        }; 4];
        let mut planes = 0;
        let mut sprites = 0;
        let mut inside = false;
        let mut rgb = 0;

        for (index, pixel) in out.iter_mut().enumerate() {
            let first_half = index & 1 == 0;
            let mut changed = false;
            if self.pending_len != 0 {
                changed = self.run_pending_writes();
            }
            if first_half {
                // A new low-resolution pixel: sprites and display window
                // work at this resolution.
                let x = timing::position_after(self.line_before, h, index as u16 >> 1);
                sprites = self.sprites.step(x);
                inside = vertical.in_display_window && self.in_horizontal_window(x);
            }
            if first_half || self.bitplanes.hires() {
                planes = self.bitplanes.step();
                changed = true;
            }
            if changed {
                rgb = self.pixel(planes, sprites, inside);
            }
            pixel.rgb = rgb;
            pixel.fine = rgb;
        }
        out
    }

    /// ECS: [`tick`](Self::tick) in SuperHires. Each of the four pixels is
    /// made of two SuperHires pixels, see [`superhires`].
    ///
    /// A register write that ends the mode in the middle of a colour clock
    /// (there is none as long as [`timing::register_write_delay`] is zero)
    /// takes effect with the next colour clock.
    fn tick_superhires(&mut self, h: u16, vertical: VerticalState) -> [Pixel; 4] {
        let mut out = [Pixel {
            rgb: 0,
            fine: 0,
            blank: vertical.blanking,
        }; 4];
        let mut sprites = [0; 2];
        let mut inside = false;
        for (index, pixel) in out.iter_mut().enumerate() {
            if self.pending_len != 0 {
                self.run_pending_writes();
            }
            let half = index & 1;
            if half == 0 {
                let x = timing::position_after(self.line_before, h, index as u16 >> 1);
                sprites = self.sprites.half_steps(x);
                inside = vertical.in_display_window && self.in_horizontal_window(x);
            }
            let left = self.bitplanes.step();
            let right = self.bitplanes.step();
            pixel.rgb = self.superhires_pair(left, right, sprites[half], inside);
            pixel.fine = pixel.rgb;
        }
        out
    }

    /// The colour of two SuperHires pixels together, from the plane bits of
    /// each and the sprite pixels they share. See [`superhires`].
    fn superhires_pair(&mut self, left: u8, right: u8, sprites: u16, inside: bool) -> u16 {
        let (left, right) = (left & 3, right & 3);
        if inside || !timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW {
            self.collisions.detect(left, sprites);
            self.collisions.detect(right, sprites);
        }
        if !inside {
            self.ham_hold = self.colours[0];
            return if self.border_blank {
                0
            } else {
                superhires::pair_mean(self.colours[0])
            };
        }
        let sprite = front_sprite(sprites, self.sprites.attached());
        let (left, left_sprite) = self.superhires_layer(left, sprite);
        let (right, right_sprite) = self.superhires_layer(right, sprite);
        let playfield = self.colours[usize::from(left | right << 2)];
        let mut word = playfield;
        if let Some(sprite) = sprite {
            let register = if self.sprites.attached() & (1 << sprite.group) != 0 {
                sprite.colour
            } else {
                16 + 5 * (sprite.colour & 3)
            };
            let colour = self.colours[usize::from(register)];
            if left_sprite {
                word = (word & !superhires::LEFT) | (colour & superhires::LEFT);
            }
            if right_sprite {
                word = (word & !superhires::RIGHT) | (colour & superhires::RIGHT);
            }
        }
        superhires::pair_mean(word)
    }

    /// What one SuperHires pixel shows: its playfield colour, 0 to 3, and
    /// whether the sprite `sprite` is in front of it. The rules are those of
    /// the other resolutions, see [`pixel`](Self::pixel) and
    /// [`dual_playfield_layer`].
    fn superhires_layer(&self, planes: u8, sprite: Option<priority::FrontSprite>) -> (u8, bool) {
        if self.mode == PlayfieldMode::Dual {
            let layer = dual_playfield_layer(
                planes & 1 != 0,
                planes & 2 != 0,
                sprite.map(|sprite| sprite.group),
                self.priorities,
            );
            return match layer {
                DualLayer::Background => (0, false),
                DualLayer::Playfield1 => (1, false),
                DualLayer::Playfield2 => (2, false),
                DualLayer::Sprite => (0, true),
            };
        }
        let covered = sprite.is_some_and(|sprite| {
            planes == 0 || sprite_in_front_of(sprite.group, self.priorities.playfield2)
        });
        (planes, covered)
    }

    /// The colour of one pixel, from its plane bits (bit p is plane p+1) and
    /// its eight 2-bit sprite pixels. Registers collisions and keeps the
    /// hold-and-modify colour up to date.
    #[inline]
    fn pixel(&mut self, planes: u8, sprites: u16, inside: bool) -> u16 {
        if inside || !timing::COLLISIONS_ONLY_IN_DISPLAY_WINDOW {
            self.collisions.detect(planes, sprites);
        }
        if !inside {
            // "The background color ... is also displayed outside the
            // defined display window, in the border area" (AHRM chapter 3,
            // "The color table"), and "you cannot display objects outside of
            // the defined display window" ("Defining the size of the display
            // window").
            //
            // Hold-and-modify starts every line from here: the pixel to the
            // left of the first pixel of the window is border. "It is
            // possible to get by with defining only one color register,
            // which is COLOR0, the color of the background. You treat the
            // entire screen as a modification of that original color"
            // (chapter 3, "Hold-and-modify mode").
            self.ham_hold = self.colours[0];
            // ECS: the border can be blanked, see `update_mode`.
            return if self.border_blank {
                0
            } else {
                self.colours[0]
            };
        }

        let sprite = front_sprite(sprites, self.sprites.attached());
        if self.mode == PlayfieldMode::Dual {
            return self.dual_playfield_pixel(planes, sprite);
        }

        let playfield = match self.mode {
            PlayfieldMode::HoldAndModify => {
                self.ham_hold = hold_and_modify(self.ham_hold, planes, &self.colours);
                self.ham_hold
            }
            PlayfieldMode::ExtraHalfBrite => {
                let colour = self.colours[usize::from(planes & 0x1F)];
                if planes & 0x20 != 0 {
                    half_brite(colour)
                } else {
                    colour
                }
            }
            // Planes 5 to 1 give the number of the colour register, plane 5
            // the most significant bit (AHRM chapter 3, Figure 3-4 and
            // Table 3-17).
            //
            // UNDOCUMENTED: a sixth plane in a single playfield that is
            // neither hold-and-modify nor extra-half-brite (a chip without
            // that mode, or HOMOD set in high resolution). There are only 32
            // colour registers; plane 6 is left out of the colour here.
            _ => self.colours[usize::from(planes & 0x1F)],
        };

        // A single playfield takes its place among the sprites from the
        // playfield 2 code: "PF2P2 - PF2P0, bits 5-3, are the priority bits
        // for normal (non-dual) playfields" (AHRM chapter 7, "Setting the
        // priority control register").
        //
        // A pixel whose plane bits are all 0 is background: sprites show
        // there whatever the priority. (Colour register 0 "always defines
        // the background color", chapter 3, Table 3-17.)
        //
        // UNDOCUMENTED: what counts as background in hold-and-modify and
        // extra-half-brite, where the plane bits are more than a register
        // number. Here it is the same rule: all plane bits 0.
        let rgb = match sprite {
            Some(sprite)
                if planes == 0 || sprite_in_front_of(sprite.group, self.priorities.playfield2) =>
            {
                self.colours[usize::from(sprite.colour)]
            }
            _ => playfield,
        };
        if timing::HAM_HOLD_FOLLOWS_SPRITES && self.mode == PlayfieldMode::HoldAndModify {
            self.ham_hold = rgb;
        }
        rgb
    }

    /// A pixel of a dual-playfield display.
    ///
    /// Playfield 1 is planes 1, 3 and 5 and uses colour registers 1-7;
    /// playfield 2 is planes 2, 4 and 6 and uses registers 9-15; plane 5,
    /// respectively 6, gives the most significant bit. A playfield whose
    /// bits are all 0 is transparent there (AHRM chapter 3, "Bitplane
    /// assignment in dual-playfield mode", Tables 3-10 to 3-12). Where
    /// nothing is present, the background colour COLOR00 shows.
    #[inline]
    fn dual_playfield_pixel(&self, planes: u8, sprite: Option<priority::FrontSprite>) -> u16 {
        let playfield1 = (planes & 1) | ((planes >> 1) & 2) | ((planes >> 2) & 4);
        let playfield2 = ((planes >> 1) & 1) | ((planes >> 2) & 2) | ((planes >> 3) & 4);
        let layer = dual_playfield_layer(
            playfield1 != 0,
            playfield2 != 0,
            sprite.map(|sprite| sprite.group),
            self.priorities,
        );
        let register = match (layer, sprite) {
            (DualLayer::Playfield1, _) => playfield1,
            (DualLayer::Playfield2, _) => 8 + playfield2,
            (DualLayer::Sprite, Some(sprite)) => sprite.colour,
            _ => 0,
        };
        self.colours[usize::from(register)]
    }
}

/// One step of hold-and-modify: the colour of a pixel from the colour held
/// from the pixel to its left and the six plane bits of the pixel.
///
/// AHRM chapter 3, "Hold-and-modify mode": planes 6 and 5 say what to do
/// with the value of planes 4-1.
///
/// | planes 6, 5 | result |
/// |-------------|--------|
/// | 00 | the colour register that planes 4-1 select (0-15) |
/// | 01 | the held colour with its blue bits replaced |
/// | 10 | the held colour with its red bits replaced |
/// | 11 | the held colour with its green bits replaced |
///
/// "If only five bitplanes are used, the data from the sixth plane is
/// automatically supplied with the value as 0": the plane bits arrive here
/// with the planes above BPU already 0.
#[inline]
fn hold_and_modify(held: u16, planes: u8, colours: &[u16; 32]) -> u16 {
    let value = u16::from(planes & 0x0F);
    match planes >> 4 {
        0b00 => colours[usize::from(value)],
        0b01 => (held & 0x0FF0) | value,
        0b10 => (held & 0x00FF) | (value << 8),
        _ => (held & 0x0F0F) | (value << 4),
    }
}

/// A colour at half intensity: each component shifted right by one bit.
///
/// AHRM chapter 3, "Color selection in extra half brite (EHB) mode": the
/// colour "is shifted to half-intensity by the sixth bitplane".
#[inline]
const fn half_brite(rgb: u16) -> u16 {
    (rgb >> 1) & 0x0777
}

// ----- A saved state -----

impl Denise {
    /// Writes what only the AGA chip has into a section of its own.
    pub(crate) fn save_lisa(&self, w: &mut Writer) {
        if let Some(lisa) = &self.lisa {
            lisa.save_state(w);
        }
    }

    /// Reads what [`save_lisa`](Self::save_lisa) wrote.
    pub(crate) fn load_lisa(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        match &mut self.lisa {
            Some(lisa) => lisa.load_state(r),
            None => Ok(()),
        }
    }

    /// Writes Denise into a saved state. (Version 2 of the section.)
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            // The kind of chip follows from the configuration.
            config: _,
            bplcon0,
            bplcon1,
            bplcon2,
            bplcon3,
            // What `update_mode` makes of BPLCON0 to BPLCON3.
            border_blank: _,
            mode: _,
            // What BPLCON2 says.
            priorities: _,
            diw_hstart,
            diw_hstop,
            colours,
            ham_hold,
            bitplanes,
            sprites,
            collisions,
            counters,
            // The machine knows it, and says it again after loading.
            line_before: _,
            // In a section of its own, see `save_lisa`.
            lisa: _,
            pending,
            pending_len,
        } = self;
        w.u16s(&[*bplcon0, *bplcon1, *bplcon2, *bplcon3]);
        w.u16(*diw_hstart);
        w.u16(*diw_hstop);
        w.u16s(colours);
        w.u16(*ham_hold);
        bitplanes.save_state(w);
        sprites.save_state(w);
        collisions.save_state(w);
        counters.save_state(w);
        // All places of the queue: the ones behind the waiting writes hold
        // what was there before, and two chips are only equal with them.
        for write in pending {
            let PendingWrite {
                offset,
                value,
                countdown,
            } = write;
            w.u16(*offset);
            w.u16(*value);
            w.u8(*countdown);
        }
        w.u8(*pending_len);
        // Since version 2.
        sprites.save_previous(w);
    }

    /// Reads Denise from a saved state into a chip of the right kind.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            config: _,
            bplcon0,
            bplcon1,
            bplcon2,
            bplcon3,
            border_blank: _,
            mode: _,
            priorities,
            diw_hstart,
            diw_hstop,
            colours,
            ham_hold,
            bitplanes,
            sprites,
            collisions,
            counters,
            // The machine knows it, and says it again after loading.
            line_before: _,
            // In a section of its own, see `save_lisa`.
            lisa: _,
            pending,
            pending_len,
        } = self;
        *bplcon0 = r.u16()?;
        *bplcon1 = r.u16()?;
        *bplcon2 = r.u16()?;
        *bplcon3 = r.u16()?;
        *priorities = Priorities::from_bplcon2(*bplcon2);
        *diw_hstart = r.u16()?;
        *diw_hstop = r.u16()?;
        ensure(
            *diw_hstart <= 0x01FF && *diw_hstop <= 0x01FF,
            "the display window is outside the positions there are",
        )?;
        r.u16s(colours)?;
        *ham_hold = r.u16()?;
        ensure(
            colours.iter().all(|colour| *colour <= 0x0FFF) && *ham_hold <= 0x0FFF,
            "a colour has more than twelve bits",
        )?;
        bitplanes.load_state(r)?;
        sprites.load_state(r)?;
        collisions.load_state(r)?;
        counters.load_state(r)?;
        for write in pending.iter_mut() {
            *write = PendingWrite {
                offset: r.u16()?,
                value: r.u16()?,
                countdown: r.u8()?,
            };
        }
        *pending_len = r.u8()?;
        ensure(
            usize::from(*pending_len) <= PENDING_WRITES,
            "more register writes are waiting than can wait",
        )?;
        ensure(
            pending[..usize::from(*pending_len)]
                .iter()
                .all(|write| owns_register(write.offset)),
            "a write waits for a register Denise does not have",
        )?;
        self.update_mode();
        if r.version() >= 2 {
            self.sprites.load_previous(r)?;
        } else {
            // Version 1 had no SuperHires: no sprite pixel is left over.
            self.sprites.forget_previous();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::registers::*;
    use super::*;

    /// A chip whose display window covers the whole line.
    fn open_window() -> Denise {
        let mut denise = Denise::default();
        denise.write_register(DIWSTRT, 0x0000);
        denise.write_register(DIWSTOP, 0x00FF);
        denise
    }

    #[test]
    fn a_delayed_write_takes_effect_at_its_pixel() {
        for delay in 1..=7u8 {
            let mut denise = open_window();
            denise.write_register(COLOR00, 0x0111);
            denise.write_register_delayed(COLOR00, 0x0222, delay);
            let mut seen = [0; 8];
            for h in 0..2 {
                let pixels = denise.tick(h, VerticalState::DISPLAY);
                for (i, pixel) in pixels.iter().enumerate() {
                    seen[usize::from(h) * 4 + i] = pixel.rgb;
                }
            }
            for (i, rgb) in seen.iter().enumerate() {
                let expected = if i < usize::from(delay) {
                    0x0111
                } else {
                    0x0222
                };
                assert_eq!(*rgb, expected, "delay {delay}, pixel {i}");
            }
            assert_eq!(denise.pending_len, 0);
        }
    }

    #[test]
    fn delayed_writes_to_one_register_keep_their_order() {
        let mut denise = open_window();
        denise.write_register_delayed(COLOR00, 0x0111, 2);
        denise.write_register_delayed(COLOR00, 0x0222, 2);
        let pixels = denise.tick(0, VerticalState::DISPLAY);
        assert_eq!(pixels.map(|pixel| pixel.rgb), [0, 0, 0x0222, 0x0222]);
    }

    #[test]
    fn a_full_queue_applies_its_oldest_write_early() {
        let mut denise = open_window();
        for i in 0..PENDING_WRITES as u16 {
            denise.write_register_delayed(COLOR00 + 2 * (i + 1), 0x0100 + i, 200);
        }
        assert_eq!(usize::from(denise.pending_len), PENDING_WRITES);
        assert_eq!(denise.colours[1], 0);
        denise.write_register_delayed(COLOR00, 0x0FFF, 200);
        assert_eq!(usize::from(denise.pending_len), PENDING_WRITES);
        assert_eq!(denise.colours[1], 0x0100);
        assert_eq!(denise.colours[2], 0);
        assert_eq!(denise.colours[0], 0);
    }

    #[test]
    fn the_write_delay_of_the_bitplane_data_registers_is_zero() {
        for offset in (BPL1DAT..=BPL6DAT).step_by(2) {
            assert_eq!(timing::register_write_delay(offset), 0);
        }
    }

    #[test]
    fn hold_and_modify_replaces_one_component() {
        let mut colours = [0; 32];
        colours[5] = 0x0ABC;
        assert_eq!(hold_and_modify(0x0123, 0b00_0101, &colours), 0x0ABC);
        assert_eq!(hold_and_modify(0x0123, 0b01_1111, &colours), 0x012F);
        assert_eq!(hold_and_modify(0x0123, 0b10_1111, &colours), 0x0F23);
        assert_eq!(hold_and_modify(0x0123, 0b11_1111, &colours), 0x01F3);
    }
}
