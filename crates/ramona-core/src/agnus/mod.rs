//! Agnus: display timing and DMA.
//!
//! This module holds the part of the Agnus chip that counts the beam, hands
//! out the slots of the chip bus and runs the DMA channels of the display:
//! the beam counters, DMACON, the Copper, and the bitplane and sprite
//! sequencers. The blitter, which is also part of Agnus, is a module of its
//! own; the pixel side (Denise) and the audio and disk side (Paula) are met
//! only through the two traits below.
//!
//! # Sources
//!
//! - **HRM**: Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd
//!   edition: chapter 2 (Coprocessor Hardware), chapter 3 (Playfield
//!   Hardware), chapter 4 (Sprite Hardware), chapter 6 ("Blitter Operations
//!   and System DMA" with Figure 6-9), chapter 7 (System Control Hardware),
//!   Appendix A and B (register summaries) and Appendix C (Enhanced Chip
//!   Set). The chapter and section are named next to each behaviour.
//!
//! The text was read from an OCR copy. The figures of chapter 6 that draw the
//! slots of a line (6-9 on book page 195, 6-11 and 6-12 on book page 197)
//! are lost in it and were read from page scans; `dma.rs` and `bitplanes.rs`
//! say what was read off them.
//!
//! Where the manual does not settle a behaviour, the simplest reading was
//! taken and the place is marked `UNDOCUMENTED:`. These choices are kept in
//! constants, tables or single functions, because they will be revised when
//! test programs have been run on real machines.
//!
//! # Time and the slot model
//!
//! The chip set is advanced one colour clock at a time. One colour clock is
//! one slot of the chip bus, and one call of [`Agnus::step`] is one slot: the
//! slot at the beam position that [`Agnus::beam`] showed before the call.
//!
//! What a slot is used for is decided in this order (HRM chapter 6: "Disk
//! DMA, audio DMA, display DMA, and sprite DMA all have the highest priority
//! level ... The Copper has the next priority ... The lowest priorities are
//! assigned to the blitter and the 68000"):
//!
//! 1. The fixed allocation of the line, a pure function of the horizontal
//!    position and a handful of settings ([`slot_kind`], [`LineSettings`]):
//!    memory refresh, disk, audio, sprites and bitplanes. A channel has its
//!    slot only if its DMA is on and, for sprites and bitplanes, if it has
//!    something to fetch on this line ("If a device does not request one of
//!    its allocated time slots, the slot is open for other uses").
//! 2. A slot left over goes to the Copper if it is one of the Copper's
//!    (every second one), Copper DMA is on and the Copper is not waiting.
//! 3. Otherwise the slot is [`Slot::Free`]: the machine may give it to the
//!    blitter or to the processor.
//!
//! `step` carries out what belongs to Agnus:
//!
//! - **Bitplane and sprite slots**: the word is read from chip memory and
//!   goes out as a register write on the chip bus, to BPLxDAT, SPRxPOS,
//!   SPRxCTL, SPRxDATA or SPRxDATB, as in the hardware.
//! - **Copper slots**: instruction words are read from chip memory; a MOVE
//!   goes out as a register write to its destination. If the destination is
//!   a register of Agnus it takes effect here as well, before the write is
//!   handed to the bus.
//! - **Refresh slots**: nothing is read, but the strobes that Agnus puts on
//!   the bus in these slots (STRHOR, STRVBL, STRLONG) go out as register
//!   writes with the value 0.
//! - **Disk and audio slots**: nothing. Whether a transfer happens depends on
//!   Paula; the machine does it.
//!
//! The [`RegisterBus`] must not pass these writes back to
//! [`Agnus::write_register`]: Agnus has applied them already.
//!
//! The slot table of the current line is rebuilt only when one of the
//! settings it depends on changes. A change takes effect from the next slot
//! on.
//!
//! UNDOCUMENTED: the manual says nothing about how long a register write
//! takes to act. Here every write acts at once.
//!
//! # Events
//!
//! [`Agnus::events`] tells what happened in the slot of the last `step`: the
//! first slot of a line, and the first slot of a field, which is the moment
//! of the vertical blank interrupt (HRM chapter 7: VERTB "causes an interrupt
//! at line 0 (start of vertical blank)"). The Copper's interrupt needs
//! nothing: it is a MOVE to INTREQ and goes to the bus like any other.
//!
//! # What Denise needs from here
//!
//! Denise sees the register writes itself, including the strobes. What it
//! cannot know is in [`Agnus::vertical_window_open`] (the line lies between
//! the vertical start and stop of the display window),
//! [`Agnus::bitplane_dma_line`] and [`Agnus::fetch_window`] (bitplane data is
//! fetched on this line, and where), [`Agnus::in_vertical_blank`],
//! [`Agnus::long_line`] and [`Agnus::long_frame`].
//!
//! # Reset
//!
//! [`Agnus::new`] and [`Agnus::reset`] give this state: beam at line 0,
//! position 0; short frame (LOF = 0); in NTSC the first line is a long one;
//! every register 0, so all DMA is off and the Copper danger bit is clear
//! (HRM chapter 2: "the CDANG bit is cleared after a reset"); the Copper at
//! the start of an instruction with its program counter at 0; no sprite
//! fetching data. The first `step` reports the start of a line and of a
//! field. On the ECS chip the PAL bit of BEAMCON0 starts as the constructor
//! says.
//!
//! UNDOCUMENTED: the manual gives the reset value of CDANG, LPEN, LACE and
//! ERSY only. The rest of the reset state above is this module's choice. In
//! particular LOF = 0 makes a non-interlaced display 312 lines (PAL) or 262
//! lines (NTSC), the numbers the manual uses for it; a program can set LOF
//! through VPOSW.
//!
//! # Not modelled
//!
//! - The light pen (BPLCON0 LPEN): VPOSR and VHPOSR always show the beam.
//! - External synchronisation (BPLCON0 ERSY).
//! - STREQU is never generated: the manual does not say which lines carry
//!   equalisation pulses.
//! - ECS: the programmable sync signals (HSSTRT, HSSTOP, VSSTRT, VSSTOP and
//!   HCENTER, and the bits of BEAMCON0 for them). They are for a monitor and
//!   are kept without an effect: see [`SyncRegisters`]. The programmable
//!   blanking is there: [`Agnus::in_vertical_blank`],
//!   [`Agnus::in_programmed_horizontal_blank`].
//! - ECS: the bits LPENDIS (no light pen) and DUAL ("Special ultra
//!   resolution mode enable") of BEAMCON0.

#![warn(missing_docs)]

pub mod beam;
pub mod bitplanes;
pub mod copper;
pub mod dma;
pub mod reg;
pub mod sprites;
mod state;

pub use beam::{
    Beam, CCK_PER_LONG_LINE, CCK_PER_SHORT_LINE, ChipSet, VideoStandard, cck_per_frame,
    cck_per_line, lines_per_frame, vertical_blank_stop,
};
pub use bitplanes::{FetchMode, FetchWindow, Resolution};
pub use copper::{Copper, CopperState, copper_can_use};
pub use dma::{LineSettings, Slot, slot_kind};
pub use sprites::{SpriteChannel, sprite_first_line};

use dma::{
    CELL_BITPLANE, CELL_FREE, CELL_KIND, CELL_REFRESH, CELL_SPRITE, DMACON_WRITABLE, DMAF_AUD0EN,
    DMAF_AUD1EN, DMAF_AUD2EN, DMAF_AUD3EN, DMAF_BBUSY, DMAF_BLTPRI, DMAF_BPLEN, DMAF_BZERO,
    DMAF_COPEN, DMAF_DMAEN, DMAF_DSKEN, DMAF_SETCLR, DMAF_SPREN, cell_slot,
};

pub use crate::chip_memory::ChipMemory;

/// The register side of the chip bus: where the words that Agnus fetches,
/// the Copper's MOVEs and the strobes go.
pub trait RegisterBus {
    /// A write to the custom-chip register at `offset` (`$000` to `$1FE`,
    /// even).
    fn write_register(&mut self, offset: u16, value: u16);

    /// AGA: the two or four words of a wide fetch, on their way to a data
    /// register of a bitplane or a sprite. A bus without wide registers
    /// takes the first word.
    fn write_wide(&mut self, offset: u16, words: &[u16]) {
        if let Some(&word) = words.first() {
            self.write_register(offset, word);
        }
    }
}

/// What happened in the slot of the last [`Agnus::step`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    /// The slot was the first of a line (horizontal position 0).
    pub line_start: bool,
    /// The slot was the first of a field (line 0, position 0): the vertical
    /// blank interrupt is requested.
    pub frame_start: bool,
}

/// BPLCON0 bit 15: high resolution.
const BPLCON0_HIRES: u16 = 0x8000;
/// BPLCON0 bit 6, ECS: SuperHires (HRM Appendix C, "SuperHires Mode").
const BPLCON0_SHRES: u16 = 0x0040;
/// BPLCON0 bit 2: interlace.
const BPLCON0_LACE: u16 = 0x0004;

// BEAMCON0 (HRM Appendix C, "New BEAMCON0 Register", book page 305). The OCR
// copy lost the bit numbers of the table; they were read from a page scan.

/// BEAMCON0 bit 14: "Disable hardwired vertical/horizontal blank".
const BEAMCON0_HARDDIS: u16 = 0x4000;
/// AGA: BPLCON0 bit 4, BPU3: eight bitplanes.
const BPLCON0_BPU3: u16 = 0x0010;
/// BEAMCON0 bit 12: "Use VBSTRT/STOP disable hard window stop".
const BEAMCON0_VARVBEN: u16 = 0x1000;
/// BEAMCON0 bit 11: disable the long line/short line toggle.
const BEAMCON0_LOLDIS: u16 = 0x0800;
/// BEAMCON0 bit 7: variable beam counter comparator enable.
const BEAMCON0_VARBEAMEN: u16 = 0x0080;
/// BEAMCON0 bit 5: programmable PAL mode enable.
const BEAMCON0_PAL: u16 = 0x0020;

/// ECS: the registers of the programmable sync signals, as written. They
/// shape the signals for a monitor, and there is none here: the host gets
/// whole fields from the beam counters, which HTOTAL and VTOTAL program.
/// Nothing reads them; they are kept so that what a program wrote is not
/// lost (HRM Appendix C, "Multi-Sync and Bi-Sync Monitors").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncRegisters {
    /// HSSTRT: "Horizontal line position for HSYNC start".
    pub hsstrt: u16,
    /// HSSTOP: "Horizontal line position for HSYNC stop".
    pub hsstop: u16,
    /// VSSTRT: "Vertical line position for VSYNC start".
    pub vsstrt: u16,
    /// VSSTOP: "Vertical line position for VSYNC stop".
    pub vsstop: u16,
    /// HCENTER: "Horizontal position for Vsync on interlace".
    pub hcenter: u16,
}

/// The bits of VBSTRT and VBSTOP that are compared with the line counter,
/// and of HBSTRT and HBSTOP that are compared with the horizontal counter.
///
/// UNDOCUMENTED: the manual gives no bit layout for these four registers.
/// Here they have the bits of the counters: V10 to V0 and H8 to H1.
const VERTICAL_BITS: u16 = 0x07FF;
const HORIZONTAL_BITS: u16 = 0x00FF;

/// The DMACON bits that the slot table of a line depends on.
const LINE_DMA_BITS: u16 = DMAF_DMAEN
    | DMAF_BPLEN
    | DMAF_SPREN
    | DMAF_DSKEN
    | DMAF_AUD3EN
    | DMAF_AUD2EN
    | DMAF_AUD1EN
    | DMAF_AUD0EN;

/// The display-timing and DMA side of Agnus. See the module text.
#[derive(Clone, Debug, PartialEq)]
pub struct Agnus {
    standard: VideoStandard,
    chip_set: ChipSet,
    beam: Beam,
    /// DMACON, bits 10 to 0.
    dmacon: u16,
    blitter_busy: bool,
    blitter_zero: bool,
    bplcon0: u16,
    /// Vertical start of the display window.
    diw_vstart: u16,
    /// Vertical stop of the display window, with its implied high bit.
    diw_vstop: u16,
    ddfstrt: u16,
    ddfstop: u16,
    /// BPL1PT to BPL6PT, and on the AGA chip BPL7PT and BPL8PT.
    bplpt: [u32; 8],
    /// AGA: FMODE. 0 on the other chips.
    fmode: u16,
    /// BPL1MOD and BPL2MOD.
    bplmod: [u16; 2],
    sprites: [SpriteChannel; 8],
    /// Bit `n`: sprite `n` fetches control words on this line.
    sprite_control_lines: u8,
    /// Bit `n`: sprite `n` fetches data words on this line.
    sprite_data_lines: u8,
    copper: Copper,
    /// DSKPT.
    dskpt: u32,
    /// AUD0LC to AUD3LC.
    audlc: [u32; 4],
    /// ECS: BEAMCON0.
    beamcon0: u16,
    /// ECS: HTOTAL.
    htotal: u16,
    /// ECS: VTOTAL.
    vtotal: u16,
    /// ECS: HBSTRT and HBSTOP.
    hblank: [u16; 2],
    /// ECS: VBSTRT and VBSTOP.
    vblank: [u16; 2],
    /// ECS: the programmable sync signals.
    sync: SyncRegisters,
    /// The settings the slot table was built from.
    line: LineSettings,
    /// The slot table of the current line, indexed by horizontal position.
    slots: [u8; 256],
    /// Events of the slot that the next `step` performs.
    pending: Events,
    /// Events of the slot that the last `step` performed.
    events: Events,
}

impl Default for Agnus {
    /// A PAL chip of the original chip set.
    fn default() -> Self {
        Self::new(VideoStandard::Pal, ChipSet::Ocs)
    }
}

impl Agnus {
    /// A chip in its reset state (see the module text).
    pub fn new(standard: VideoStandard, chip_set: ChipSet) -> Self {
        let mut agnus = Self {
            standard,
            chip_set,
            beam: Beam {
                v: 0,
                h: 0,
                long_frame: false,
                // UNDOCUMENTED: which line is the first long one. The manual
                // lists the NTSC fields beginning with a "short field ending
                // on short line" (chapter 2, "Vertical Beam Position"); a
                // field of 262 lines that ends on a short line began with a
                // long one.
                long_line: matches!(standard, VideoStandard::Ntsc),
            },
            dmacon: 0,
            blitter_busy: false,
            blitter_zero: false,
            bplcon0: 0,
            diw_vstart: 0,
            // DIWSTOP = 0: the high bit of the vertical stop is the
            // complement of bit 7.
            diw_vstop: 0x100,
            ddfstrt: 0,
            ddfstop: 0,
            bplpt: [0; 8],
            fmode: 0,
            bplmod: [0; 2],
            sprites: [SpriteChannel::default(); 8],
            sprite_control_lines: 0,
            sprite_data_lines: 0,
            copper: Copper::default(),
            dskpt: 0,
            audlc: [0; 4],
            beamcon0: match (chip_set, standard) {
                (ChipSet::Ecs | ChipSet::Aga, VideoStandard::Pal) => BEAMCON0_PAL,
                _ => 0,
            },
            htotal: 0,
            vtotal: 0,
            hblank: [0; 2],
            vblank: [0; 2],
            sync: SyncRegisters::default(),
            line: LineSettings::new(CCK_PER_SHORT_LINE),
            slots: [CELL_FREE; 256],
            pending: Events {
                line_start: true,
                frame_start: true,
            },
            events: Events::default(),
        };
        agnus.sprites_begin_line();
        agnus.line = agnus.current_line_settings();
        agnus.line.fill(&mut agnus.slots);
        agnus
    }

    /// Puts the chip back into its reset state.
    pub fn reset(&mut self) {
        *self = Self::new(self.standard, self.chip_set);
    }

    // ----- The step -----

    /// Performs one colour clock, one slot of the chip bus, and returns what
    /// the slot was used for. See the module text for the protocol.
    pub fn step(&mut self, memory: &mut impl ChipMemory, bus: &mut impl RegisterBus) -> Slot {
        self.events = self.pending;
        self.pending = Events::default();
        let copper_on = self.dma_enabled(DMAF_COPEN);
        if copper_on {
            self.copper_watch_beam();
        }
        let h = self.beam.h;
        let cell = self.slots[usize::from(h & 0xFF)];
        let slot = if cell == CELL_FREE {
            if copper_on && copper_can_use(h) && self.copper_step(memory, bus) {
                Slot::Copper
            } else {
                Slot::Free
            }
        } else if cell & CELL_BITPLANE != 0 {
            self.bitplane_fetch(cell, memory, bus)
        } else {
            match cell & CELL_KIND {
                CELL_REFRESH => {
                    self.refresh_slot(cell, bus);
                    Slot::Refresh
                }
                CELL_SPRITE => self.sprite_fetch(cell, memory, bus),
                _ => cell_slot(cell),
            }
        };
        self.advance_beam();
        slot
    }

    /// What the next [`step`](Self::step) will use its slot for, as long as
    /// no register is written before it.
    pub fn peek_slot(&self) -> Slot {
        let h = self.beam.h;
        let cell = self.slots[usize::from(h & 0xFF)];
        if cell != CELL_FREE {
            return cell_slot(cell);
        }
        if self.dma_enabled(DMAF_COPEN) && copper_can_use(h) && self.copper_wants_slot() {
            Slot::Copper
        } else {
            Slot::Free
        }
    }

    /// What happened in the slot of the last [`step`](Self::step).
    pub fn events(&self) -> Events {
        self.events
    }

    /// The strobes of the refresh slots.
    ///
    /// Source: HRM Appendix A, STREQU/STRVBL/STRHOR/STRLONG: "One of the
    /// first three strobe addresses above is placed on the destination
    /// address bus during the first refresh time slot. The fourth strobe
    /// shown above is used during the second refresh time slot of every other
    /// line to identify lines with long counts (228)."
    ///
    /// UNDOCUMENTED: "the first refresh time slot" is taken to be the one
    /// that Figure 6-9 draws before position 0, at the end of the line
    /// before (see `dma::REFRESH_SLOTS`), so its strobe announces the line
    /// that follows, and STRLONG comes at position `$01` of a long line. STRVBL is used for the lines of the vertical blanking
    /// area of HRM Table 3-13, STRHOR for all others; STREQU is never used.
    fn refresh_slot(&mut self, cell: u8, bus: &mut impl RegisterBus) {
        match cell & 0x03 {
            0 => {
                let next = if self.beam.v + 1 >= self.frame_lines() {
                    0
                } else {
                    self.beam.v + 1
                };
                let strobe = if self.vertical_blank_at(next) {
                    reg::STRVBL
                } else {
                    reg::STRHOR
                };
                bus.write_register(strobe, 0);
            }
            1 if self.beam.long_line => bus.write_register(reg::STRLONG, 0),
            _ => {}
        }
    }

    /// Moves the beam on by one colour clock and, when a new line begins,
    /// prepares it.
    ///
    /// UNDOCUMENTED: what happens when VPOSW or VHPOSW put a counter beyond
    /// its normal end. Here a counter that is at or beyond the end wraps at
    /// the next count.
    fn advance_beam(&mut self) {
        self.beam.h += 1;
        if self.beam.h < self.line.line_length {
            return;
        }
        self.beam.h = 0;
        // HRM chapter 2, "Horizontal Beam Position": "Every other line is a
        // long line". The alternation runs on across the fields, which gives
        // the four-field pattern of "Vertical Beam Position".
        self.beam.long_line = self.line_length_alternates() && !self.beam.long_line;
        self.beam.v += 1;
        if self.beam.v >= self.frame_lines() {
            self.beam.v = 0;
            // Appendix A, VPOSR: "LOF=Long frame (auto toggle control bit in
            // BPLCON0)".
            if self.bplcon0 & BPLCON0_LACE != 0 {
                self.beam.long_frame = !self.beam.long_frame;
            }
            self.pending.frame_start = true;
            // HRM chapter 2, "Location Registers": "At the start of each
            // vertical blanking interval, COP1LC is automatically used to
            // start the program counter ... no matter what the Copper is
            // doing". (The same note goes on to say "when the end of vertical
            // blanking occurs"; chapter 2, "Stopping the Copper", chapter 7
            // and Appendix A, COPINS, all say the start.)
            self.copper.jump(0);
            self.sprites_begin_frame();
        }
        self.pending.line_start = true;
        self.sprites_begin_line();
        self.update_line();
    }

    // ----- Line settings -----

    /// The settings that the slot allocation of the current line depends on,
    /// from the registers as they are now.
    fn current_line_settings(&self) -> LineSettings {
        LineSettings {
            line_length: self.line_length(),
            dmacon: if self.dmacon & DMAF_DMAEN != 0 {
                self.dmacon & LINE_DMA_BITS
            } else {
                0
            },
            resolution: self.resolution(),
            planes: self.plane_count(),
            fetch: if self.is_aga() {
                FetchMode::from_fmode(self.fmode)
            } else {
                FetchMode::Agnus
            },
            ddfstrt: self.ddfstrt,
            ddfstop: self.ddfstop,
            bitplane_window: self.vertical_window_open(),
            sprite_lines: self.sprite_control_lines | self.sprite_data_lines,
        }
    }

    /// Rebuilds the slot table if a setting it depends on has changed.
    fn update_line(&mut self) {
        let mut settings = self.current_line_settings();
        (settings.ddfstrt, settings.ddfstop) =
            self.line
                .fetch_limits_after(self.beam.h, settings.ddfstrt, settings.ddfstop);
        if settings != self.line {
            self.line = settings;
            settings.fill(&mut self.slots);
        }
    }

    // ----- Registers -----

    /// Whether this module handles the register at `offset`.
    ///
    /// These are the registers that HRM Appendix B marks with an A, without
    /// the blitter's (`$040` to `$074` and BLTDDAT, which belong to the
    /// blitter module), plus the two read addresses and the ECS registers on
    /// an ECS chip. The registers that Agnus shares with other chips
    /// (DMACON, BPLCON0, SPRxPOS, SPRxCTL, DIWSTRT, DIWSTOP, DIWHIGH) are
    /// included: the machine passes a write to every chip that has the
    /// register.
    pub fn owns_register(&self, offset: u16) -> bool {
        let offset = offset & 0x01FE;
        match offset {
            reg::DMACONR | reg::VPOSR | reg::VHPOSR => true,
            reg::DSKPTH | reg::DSKPTL | reg::REFPTR => true,
            reg::VPOSW | reg::VHPOSW | reg::COPCON => true,
            reg::COP1LCH..=reg::DMACON => true,
            0x0A0..=0x0DE => matches!(offset & 0x000E, 0 | 2),
            reg::BPL1PTH..=reg::BPL6PTL => true,
            reg::FMODE => self.is_aga(),
            0x0F8..=reg::BPL8PTL => self.is_aga(),
            reg::BPLCON0 | reg::BPL1MOD | reg::BPL2MOD => true,
            reg::SPR0PTH..=reg::SPR7PTL => true,
            reg::SPR0POS..=reg::SPR7DATB => matches!(offset & 0x0006, 0 | 2),
            reg::HTOTAL..=reg::VBSTOP | reg::BEAMCON0..=reg::DIWHIGH => self.is_ecs(),
            _ => false,
        }
    }

    /// A write to a custom-chip register, by the processor. (The Copper's
    /// writes are made by `step` itself.) Writes to registers that are not
    /// Agnus's are ignored, so the machine may pass every write.
    pub fn write_register(&mut self, offset: u16, value: u16) {
        let offset = offset & 0x01FE;
        match offset {
            reg::DSKPTH => self.dskpt = self.with_high(self.dskpt, value),
            reg::DSKPTL => self.dskpt = with_low(self.dskpt, value),
            // REFPTR: "writeable for test purposes only" (Appendix A).
            // Refresh addresses are not modelled.
            reg::REFPTR => {}
            reg::VPOSW => {
                // Chapter 7, Table 7-5: bit 15 LOF, bit 0 V8. ECS (Appendix
                // C, VPOSR): bits 2 to 0 are V10 to V8.
                self.beam.long_frame = value & 0x8000 != 0;
                let high = value & if self.is_ecs() { 0x0007 } else { 0x0001 };
                self.beam.v = (self.beam.v & 0x00FF) | (high << 8);
                self.update_line();
            }
            reg::VHPOSW => {
                // Chapter 7, Table 7-5: bits 15 to 8 are V7 to V0, bits 7 to
                // 0 are H8 to H1.
                self.beam.v = (self.beam.v & 0xFF00) | (value >> 8);
                self.beam.h = value & 0x00FF;
                self.update_line();
            }
            reg::COPCON => self.copper.danger = value & 0x0002 != 0,
            reg::COP1LCH => {
                self.copper.location[0] = self.with_high(self.copper.location[0], value)
            }
            reg::COP1LCL => self.copper.location[0] = with_low(self.copper.location[0], value),
            reg::COP2LCH => {
                self.copper.location[1] = self.with_high(self.copper.location[1], value)
            }
            reg::COP2LCL => self.copper.location[1] = with_low(self.copper.location[1], value),
            reg::COPJMP1 => self.copper.jump(0),
            reg::COPJMP2 => self.copper.jump(1),
            // COPINS is "a dummy address that is generated by the Copper
            // whenever it is loading instructions into its own instruction
            // register" (Appendix A). A write from outside does nothing here.
            reg::COPINS => {}
            reg::DIWSTRT => {
                // Appendix A, DIWSTRT: bits 15 to 8 are V7 to V0, and V8 = 0.
                self.diw_vstart = value >> 8;
                self.update_line();
            }
            reg::DIWSTOP => {
                // Appendix A, DIWSTOP: "V8=/=V7"; chapter 3: "forcing the MSB
                // of the stop position to be the complement of the next MSB".
                let v8 = if value & 0x8000 == 0 { 0x100 } else { 0 };
                self.diw_vstop = (value >> 8) | v8;
                self.update_line();
            }
            reg::DDFSTRT => {
                self.ddfstrt = value & bitplanes::DDF_MASK;
                self.update_line();
            }
            reg::DDFSTOP => {
                self.ddfstop = value & bitplanes::DDF_MASK;
                self.update_line();
            }
            reg::DMACON => {
                // Chapter 7, "Setting and Clearing Bits".
                let bits = value & DMACON_WRITABLE;
                if value & DMAF_SETCLR != 0 {
                    self.dmacon |= bits;
                } else {
                    self.dmacon &= !bits;
                }
                self.update_line();
            }
            0x0A0..=0x0DE => {
                let channel = usize::from((offset - reg::AUD0LCH) >> 4);
                match offset & 0x000E {
                    0 => self.audlc[channel] = self.with_high(self.audlc[channel], value),
                    2 => self.audlc[channel] = with_low(self.audlc[channel], value),
                    _ => {}
                }
            }
            0x0F8..=reg::BPL8PTL if !self.is_aga() => {}
            reg::BPL1PTH..=reg::BPL8PTL => {
                let plane = usize::from((offset - reg::BPL1PTH) >> 2);
                self.bplpt[plane] = if offset & 0x0002 == 0 {
                    self.with_high(self.bplpt[plane], value)
                } else {
                    with_low(self.bplpt[plane], value)
                };
            }
            reg::BPLCON0 => {
                self.bplcon0 = value;
                self.update_line();
            }
            reg::BPL1MOD => self.bplmod[0] = value,
            reg::BPL2MOD => self.bplmod[1] = value,
            reg::SPR0PTH..=reg::SPR7PTL => {
                let sprite = usize::from((offset - reg::SPR0PTH) >> 2);
                let pointer = self.sprites[sprite].pointer;
                self.sprites[sprite].pointer = if offset & 0x0002 == 0 {
                    self.with_high(pointer, value)
                } else {
                    with_low(pointer, value)
                };
            }
            reg::SPR0POS..=reg::SPR7DATB => {
                let sprite = usize::from((offset - reg::SPR0POS) >> 3);
                match offset & 0x0006 {
                    0 => self.sprites[sprite].write_pos(value),
                    2 => {
                        let alice = self.is_aga();
                        self.sprites[sprite].write_ctl(value, alice);
                    }
                    _ => {}
                }
            }
            reg::FMODE if self.is_aga() => {
                self.fmode = value;
                self.update_line();
            }
            _ if self.is_ecs() => self.write_ecs_register(offset, value),
            _ => {}
        }
    }

    /// Writes to the registers that only the ECS Agnus has.
    fn write_ecs_register(&mut self, offset: u16, value: u16) {
        match offset {
            reg::HTOTAL => {
                // Appendix C: bits 7 to 0 are h8 to h1.
                self.htotal = value & 0x00FF;
                self.update_line();
            }
            reg::VTOTAL => {
                self.vtotal = value & 0x07FF;
            }
            reg::BEAMCON0 => {
                self.beamcon0 = value;
                self.update_line();
            }
            reg::DIWHIGH => {
                // Appendix C, "Display Window Specification": bits 10 to 8
                // are V10 to V8 of the vertical stop and bits 2 to 0 those of
                // the vertical start. (The printed table, book page 306,
                // calls both groups "Vertical stop"; the horizontal bits
                // next to them, bit 13 for stop and bit 5 for start, show
                // which is which.) "If this register is written last in a
                // sequence of setting the display window, it sets direct
                // start and stop positions".
                self.diw_vstart = (self.diw_vstart & 0x00FF) | ((value & 0x0007) << 8);
                self.diw_vstop = (self.diw_vstop & 0x00FF) | (value & 0x0700);
                self.update_line();
            }
            // Programmable blanking and sync: Appendix C, "Multi-Sync and
            // Bi-Sync Monitors".
            reg::HBSTRT => self.hblank[0] = value & HORIZONTAL_BITS,
            reg::HBSTOP => self.hblank[1] = value & HORIZONTAL_BITS,
            reg::VBSTRT => self.vblank[0] = value & VERTICAL_BITS,
            reg::VBSTOP => self.vblank[1] = value & VERTICAL_BITS,
            reg::HSSTRT => self.sync.hsstrt = value,
            reg::HSSTOP => self.sync.hsstop = value,
            reg::VSSTRT => self.sync.vsstrt = value,
            reg::VSSTOP => self.sync.vsstop = value,
            reg::HCENTER => self.sync.hcenter = value,
            _ => {}
        }
    }

    /// A read of a custom-chip register by the processor. Returns the value
    /// for DMACONR, VPOSR and VHPOSR and `None` for every other address.
    ///
    /// A read of COPJMP1 or COPJMP2 strobes it, like a write: the manual's
    /// own start-up code does `MOVE.W COPJMP1(a1),d0` (chapter 2, "Starting
    /// the Copper After Reset"), and Appendix A speaks of strobe registers
    /// that respond "to either a read or a write (for example copjmp2)".
    /// `None` is returned for them, because they put nothing on the data bus.
    pub fn read_register(&mut self, offset: u16) -> Option<u16> {
        match offset & 0x01FE {
            reg::DMACONR => Some(self.dmaconr()),
            reg::VPOSR => Some(self.vposr()),
            reg::VHPOSR => Some(self.vhposr()),
            reg::COPJMP1 => {
                self.copper.jump(0);
                None
            }
            reg::COPJMP2 => {
                self.copper.jump(1);
                None
            }
            _ => None,
        }
    }

    /// DMACONR: DMACON with the blitter's two status bits (HRM chapter 7,
    /// Table 7-6).
    pub fn dmaconr(&self) -> u16 {
        self.dmacon
            | if self.blitter_busy { DMAF_BBUSY } else { 0 }
            | if self.blitter_zero { DMAF_BZERO } else { 0 }
    }

    /// VPOSR: bit 15 is LOF and bit 0 is V8 (HRM chapter 7, Table 7-5). Bits
    /// 14 to 8 identify the chip (Appendix C, "Determining Chip Revisions").
    /// On the ECS chip bit 7 is LOL, set in a long line, and bits 2 and 1 are
    /// V10 and V9 (Appendix C, VPOSR).
    pub fn vposr(&self) -> u16 {
        let mut value = beam::identification(self.standard, self.chip_set) << 8;
        if self.beam.long_frame {
            value |= 0x8000;
        }
        if self.is_ecs() {
            if self.beam.long_line {
                value |= 0x0080;
            }
            value |= (self.beam.v >> 8) & 0x0007;
        } else {
            value |= (self.beam.v >> 8) & 0x0001;
        }
        value
    }

    /// VHPOSR: bits 15 to 8 are V7 to V0, bits 7 to 0 are H8 to H1, the
    /// horizontal position in colour clocks (HRM chapter 7, Table 7-5).
    pub fn vhposr(&self) -> u16 {
        ((self.beam.v & 0x00FF) << 8) | (self.beam.h & 0x00FF)
    }

    /// Tells Agnus the blitter's two status bits, which DMACONR shows and of
    /// which the first holds up a Copper WAIT or SKIP that has its BFD bit
    /// clear.
    pub fn set_blitter_status(&mut self, busy: bool, zero: bool) {
        self.blitter_busy = busy;
        self.blitter_zero = zero;
    }

    // ----- State for the machine -----

    /// The beam position: line and horizontal position in colour clocks. It
    /// is the position of the slot that the next [`step`](Self::step)
    /// performs.
    pub fn beam(&self) -> (u16, u16) {
        (self.beam.v, self.beam.h)
    }

    /// The LOF bit: the present field is a long one.
    pub fn long_frame(&self) -> bool {
        self.beam.long_frame
    }

    /// The LACE bit of BPLCON0: the display is interlaced, and LOF toggles
    /// at the start of every field.
    pub fn interlace(&self) -> bool {
        self.bplcon0 & BPLCON0_LACE != 0
    }

    /// The present line is a long one (228 colour clocks; NTSC only).
    pub fn long_line(&self) -> bool {
        self.beam.long_line
    }

    /// The television standard given to the constructor.
    pub fn standard(&self) -> VideoStandard {
        self.standard
    }

    /// The chip-set generation given to the constructor.
    pub fn chip_set(&self) -> ChipSet {
        self.chip_set
    }

    /// Number of colour clocks in the present line.
    pub fn line_length(&self) -> u16 {
        if self.variable_beam() {
            // Appendix C, HTOTAL: "Highest number count in horizontal line".
            self.htotal + 1
        } else {
            cck_per_line(self.effective_standard(), self.beam.long_line)
        }
    }

    /// Number of lines in the present field.
    pub fn frame_lines(&self) -> u16 {
        if self.variable_beam() {
            // Appendix C, VTOTAL: "Highest numbered vertical line"; with
            // interlace the long field has one line more.
            self.vtotal + 1 + u16::from(self.beam.long_frame)
        } else {
            lines_per_frame(self.effective_standard(), self.beam.long_frame)
        }
    }

    /// DMACON, bits 10 to 0, as written. Use [`dma_enabled`](Self::dma_enabled)
    /// to take the master enable into account.
    pub fn dmacon(&self) -> u16 {
        self.dmacon
    }

    /// Whether a DMA channel is on: all the given `dma::DMAF_*` bits and the
    /// master enable DMAEN are set.
    #[inline]
    pub fn dma_enabled(&self, channel: u16) -> bool {
        let needed = channel | DMAF_DMAEN;
        self.dmacon & needed == needed
    }

    /// The "blitter nasty" bit, BLTPRI: the blitter keeps every free slot
    /// from the processor (HRM chapter 6).
    pub fn blitter_nasty(&self) -> bool {
        self.dmacon & DMAF_BLTPRI != 0
    }

    /// Whether the present line lies inside the vertical extent of the
    /// display window: from the vertical start of DIWSTRT up to, but not
    /// including, the vertical stop of DIWSTOP.
    ///
    /// UNDOCUMENTED: how the hardware keeps track of this. Here it is a
    /// plain comparison of the line number against both values, made anew
    /// whenever one of them changes.
    pub fn vertical_window_open(&self) -> bool {
        self.beam.v >= self.diw_vstart && self.beam.v < self.diw_vstop
    }

    /// Whether bitplane data is fetched on the present line: bitplane DMA is
    /// on, the line is inside the vertical display window and BPLCON0 asks
    /// for at least one plane.
    pub fn bitplane_dma_line(&self) -> bool {
        self.line.fetch_window().is_some()
    }

    /// The part of the present line in which bitplane data is fetched, if
    /// any.
    pub fn fetch_window(&self) -> Option<FetchWindow> {
        self.line.fetch_window()
    }

    /// Whether the present line lies in the vertical blanking area: the
    /// hard-wired one (HRM chapter 3, Table 3-13), or on the ECS chip the
    /// one that a program has set.
    ///
    /// ECS, Appendix C: VBSTRT and VBSTOP are the "vertical line position
    /// for VBLANK" start and stop; BEAMCON0 has the bits VARVBEN, "Use
    /// VBSTRT/STOP disable hard window stop", and HARDDIS, "Disable
    /// hardwired vertical/horizontal blank".
    ///
    /// UNDOCUMENTED: how the two bits work together. Here VARVBEN puts the
    /// programmed area in the place of the hard-wired one, and HARDDIS
    /// without VARVBEN leaves no vertical blanking at all. The area runs
    /// from VBSTRT up to, not including, VBSTOP, over the end of the field
    /// if VBSTRT is the greater, and is empty if they are equal. The sprites
    /// and the vertical blank interrupt do not follow it: they keep the
    /// lines they have without it.
    pub fn in_vertical_blank(&self) -> bool {
        self.vertical_blank_at(self.beam.v)
    }

    fn vertical_blank_at(&self, line: u16) -> bool {
        if self.is_ecs() && self.beamcon0 & (BEAMCON0_VARVBEN | BEAMCON0_HARDDIS) != 0 {
            return self.beamcon0 & BEAMCON0_VARVBEN != 0 && in_range(line, self.vblank);
        }
        line < vertical_blank_stop(self.effective_standard())
    }

    /// ECS: whether a program can have set a horizontal blanking of its own.
    /// If this is false, so is
    /// [`in_programmed_horizontal_blank`](Self::in_programmed_horizontal_blank)
    /// everywhere.
    #[inline]
    pub fn programmed_horizontal_blank(&self) -> bool {
        self.beamcon0 & BEAMCON0_HARDDIS != 0 && self.is_ecs()
    }

    /// ECS: whether the horizontal position `h` is in the horizontal
    /// blanking that a program has set with HBSTRT and HBSTOP, "Horizontal
    /// line position for HBLANK" start and stop (Appendix C). The hard-wired
    /// blanking is not in this answer: it is outside what the machine's
    /// frame buffer shows.
    ///
    /// UNDOCUMENTED: what puts the two registers into effect. BEAMCON0 has
    /// no bit of its own for them. Here it is HARDDIS, which takes the
    /// hard-wired blanking away. The area runs like the vertical one.
    pub fn in_programmed_horizontal_blank(&self, h: u16) -> bool {
        self.programmed_horizontal_blank() && in_range(h, self.hblank)
    }

    /// ECS: the registers of the programmable sync signals.
    pub fn sync_registers(&self) -> &SyncRegisters {
        &self.sync
    }

    /// The settings from which the slots of the present line are allocated.
    pub fn line_settings(&self) -> &LineSettings {
        &self.line
    }

    /// The pointer of bitplane `plane` (1 to 6, or 8 on the AGA chip).
    pub fn bitplane_pointer(&self, plane: usize) -> u32 {
        self.bplpt[plane - 1]
    }

    /// The state of sprite channel `sprite` (0 to 7).
    pub fn sprite(&self, sprite: usize) -> &SpriteChannel {
        &self.sprites[sprite]
    }

    /// The state of the Copper.
    pub fn copper(&self) -> &Copper {
        &self.copper
    }

    /// DSKPT, the disk pointer. Agnus keeps the register (Appendix B marks
    /// it A); the machine uses it when it does a disk transfer in a
    /// [`Slot::Disk`] slot.
    pub fn disk_pointer(&self) -> u32 {
        self.dskpt
    }

    /// Sets DSKPT after a disk transfer. The address is cut to the width of
    /// the chip's pointers.
    pub fn set_disk_pointer(&mut self, pointer: u32) {
        self.dskpt = pointer & self.pointer_mask();
    }

    /// AUDxLC, the location register of audio channel `channel` (0 to 3).
    /// Agnus keeps the register (Appendix B marks it A).
    pub fn audio_location(&self, channel: usize) -> u32 {
        self.audlc[channel]
    }

    /// The bits of a chip memory address that the chip's pointers hold.
    ///
    /// Original chip set: three high bits and fifteen low bits, bit 0 is not
    /// there (Appendix A, BPLxPT: "high 3 bits", "low 15 bits"). That is 512
    /// KB. ECS: "high 5 bits, was 3 bits" (Appendix C, "Other ECS
    /// Modifications"): 2 MB. The implementor of [`ChipMemory`] wraps the
    /// address to the memory that is really there.
    ///
    /// UNDOCUMENTED: Appendix C lists DSKPTH, BLTxPTH, COPxLCH and AUDxLCH as
    /// widened, and not BPLxPTH and SPRxPTH. Here all pointers of a chip have
    /// the same width.
    pub fn pointer_mask(&self) -> u32 {
        match self.chip_set {
            ChipSet::Ocs => 0x0007_FFFE,
            ChipSet::Ecs | ChipSet::Aga => 0x001F_FFFE,
        }
    }

    // ----- Helpers -----

    fn is_ecs(&self) -> bool {
        self.chip_set.is_enhanced()
    }

    fn is_aga(&self) -> bool {
        matches!(self.chip_set, ChipSet::Aga)
    }

    /// The number of bitplanes that BPLCON0 asks for. AGA: bit 4 is BPU3,
    /// and with it there are eight (Schimanski, page 563).
    ///
    /// UNDOCUMENTED: BPU3 together with BPU2 to BPU0, which "should be zero"
    /// then ("How to Code 7"). Here they do not count.
    fn plane_count(&self) -> u8 {
        if self.is_aga() && self.bplcon0 & BPLCON0_BPU3 != 0 {
            8
        } else {
            (self.bplcon0 >> 12 & 7) as u8
        }
    }

    /// ECS: the beam counters end where HTOTAL and VTOTAL say (Appendix C,
    /// "HTOTAL ... (VARBEAMEN=1)").
    fn variable_beam(&self) -> bool {
        self.is_ecs() && self.beamcon0 & BEAMCON0_VARBEAMEN != 0
    }

    /// The standard the beam counters follow now. An ECS chip can be
    /// switched with the PAL bit of BEAMCON0 (Appendix C: "Programmable
    /// changes between PAL and NTSC modes").
    fn effective_standard(&self) -> VideoStandard {
        match self.chip_set {
            ChipSet::Ocs => self.standard,
            ChipSet::Ecs | ChipSet::Aga => {
                if self.beamcon0 & BEAMCON0_PAL != 0 {
                    VideoStandard::Pal
                } else {
                    VideoStandard::Ntsc
                }
            }
        }
    }

    /// Whether long and short lines alternate: in NTSC, unless the ECS chip
    /// has the toggle disabled (BEAMCON0 LOLDIS) or runs with programmed
    /// totals.
    fn line_length_alternates(&self) -> bool {
        matches!(self.effective_standard(), VideoStandard::Ntsc)
            && !self.variable_beam()
            && !(self.is_ecs() && self.beamcon0 & BEAMCON0_LOLDIS != 0)
    }

    /// The resolution of the bitplane fetch, from BPLCON0.
    fn resolution(&self) -> Resolution {
        if self.is_ecs() && self.bplcon0 & BPLCON0_SHRES != 0 {
            Resolution::SuperHires
        } else if self.bplcon0 & BPLCON0_HIRES != 0 {
            Resolution::Hires
        } else {
            Resolution::Lores
        }
    }

    /// A pointer with its high word replaced.
    fn with_high(&self, pointer: u32, value: u16) -> u32 {
        ((u32::from(value) << 16) | (pointer & 0x0000_FFFF)) & self.pointer_mask()
    }
}

/// Whether a counter at `position` is between a programmed start and stop:
/// from the start up to, not including, the stop, over the end of the
/// count if the start is the greater.
const fn in_range(position: u16, [start, stop]: [u16; 2]) -> bool {
    if start <= stop {
        start <= position && position < stop
    } else {
        position >= start || position < stop
    }
}

/// A pointer with its low word replaced. Bit 0 does not exist.
fn with_low(pointer: u32, value: u16) -> u32 {
    (pointer & 0xFFFF_0000) | u32::from(value & 0xFFFE)
}
