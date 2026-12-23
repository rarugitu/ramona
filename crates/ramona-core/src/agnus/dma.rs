//! DMA control and the allocation of the time slots of a line.
//!
//! Sources: HRM chapter 6, "Blitter Operations and System DMA" with Figure
//! 6-9, "DMA Time Slot Allocation"; chapter 7, "DMA Control"; chapter 3,
//! "Specifying Data Fetch in Horizontal Scrolling"; Appendix A, DMACON and
//! the strobe addresses.
//!
//! # Where the fixed slots are
//!
//! Chapter 6 gives the number of slots of each fixed channel: "4 cycles for
//! memory refresh, 3 cycles for disk DMA, 4 cycles for audio DMA (2 bytes per
//! channel), 16 cycles for sprite DMA (2 words per channel)". Their positions
//! are drawn in Figure 6-9 (book page 195). The OCR copy of the text has
//! lost the drawing, so it was read from a page scan, measuring the boxes
//! against the scale of colour clocks printed above them (`$0`, `$8`, `$10`
//! and so on):
//!
//! - Memory refresh: four slots, at one position before `$0` and at `$01`,
//!   `$03` and `$05`. The footnote to `$0` says: "This cycle 0 appears to
//!   exclude one of the memory refresh cycles. This is not the case. Actual
//!   system hardware demands certain specific values for data fetch start
//!   and display start. Therefore this timing chart has been 'adjusted' to
//!   match those requirements." So in the numbering that the registers use,
//!   which is the one of the chart, the first refresh slot of a line is the
//!   last position of the line before.
//! - Disk DMA: `$07`, `$09`, `$0B`.
//! - Audio DMA: `$0D`, `$0F`, `$11`, `$13`, labelled 0 to 3.
//! - Sprite DMA: two slots for each sprite, labelled 0 to 7, from `$15` to
//!   `$33`: sprite `n` at `$15 + 4n` and `$17 + 4n`.
//! - The slots in between are the "Slots available for Blitter, Copper and
//!   68000".
//!
//! (The tick marked `$28` in the scan stands one colour clock to the right
//! of where the even spacing of the other ticks and of the sprite boxes puts
//! it. The even spacing is used.)
//!
//! This agrees with the text. The fixed channels are on odd positions and
//! the 68000 has "the even-numbered memory access cycles" (chapter 6).
//! (Chapter 2 and Appendix A, COPINS, call the Copper's cycles "odd" and
//! those of the fixed channels "even". The two places count from different
//! ends; this module follows chapter 6 and its figure, whose numbering is
//! the one of the data-fetch registers.) A data fetch start of `$30` "will
//! disable sprite 7" (chapter 3): sprite 7 is at `$31` and `$33`. The
//! earliest data fetch start, `$18`, "allows the user to wipe out most of
//! the sprites" but "leaves the audio and disk DMA untouched" (note in the
//! figure): sprite 0, at `$15` and `$17`, is the only one left.

use super::bitplanes::{
    DDF_HARD_START, DDF_HARD_STOP, DDF_MASK, FetchMode, FetchWindow, Resolution,
};

/// DMACON bit 15: set/clear control. A write sets the bits written as 1 when
/// this bit is 1 and clears them when it is 0.
pub const DMAF_SETCLR: u16 = 0x8000;
/// DMACONR bit 14: blitter busy (read-only).
pub const DMAF_BBUSY: u16 = 0x4000;
/// DMACONR bit 13: blitter zero (read-only).
pub const DMAF_BZERO: u16 = 0x2000;
/// DMACON bit 10: blitter priority over the processor, "blitter nasty".
pub const DMAF_BLTPRI: u16 = 0x0400;
/// DMACON bit 9: master enable for all the channels in bits 8 to 0.
pub const DMAF_DMAEN: u16 = 0x0200;
/// DMACON bit 8: bitplane DMA enable.
pub const DMAF_BPLEN: u16 = 0x0100;
/// DMACON bit 7: Copper DMA enable.
pub const DMAF_COPEN: u16 = 0x0080;
/// DMACON bit 6: blitter DMA enable.
pub const DMAF_BLTEN: u16 = 0x0040;
/// DMACON bit 5: sprite DMA enable.
pub const DMAF_SPREN: u16 = 0x0020;
/// DMACON bit 4: disk DMA enable.
pub const DMAF_DSKEN: u16 = 0x0010;
/// DMACON bit 3: audio channel 3 DMA enable.
pub const DMAF_AUD3EN: u16 = 0x0008;
/// DMACON bit 2: audio channel 2 DMA enable.
pub const DMAF_AUD2EN: u16 = 0x0004;
/// DMACON bit 1: audio channel 1 DMA enable.
pub const DMAF_AUD1EN: u16 = 0x0002;
/// DMACON bit 0: audio channel 0 DMA enable.
pub const DMAF_AUD0EN: u16 = 0x0001;

/// The bits of DMACON that can be written: 10 to 0. Bits 12 and 11 are
/// unassigned, 14 and 13 are read-only status (HRM chapter 7, Table 7-6).
pub const DMACON_WRITABLE: u16 = 0x07FF;

/// Horizontal positions of the three memory refresh slots that follow
/// position 0 (HRM Figure 6-9, book page 195). The fourth one, which the
/// figure draws one position before `$0`, is the last colour clock of the
/// line before: `$E2`.
///
/// UNDOCUMENTED: the figure shows a line of 227 colour clocks. In a long
/// line (228, NTSC) the refresh slot before position 0 is taken to be the
/// last colour clock here too, `$E3`, so that it stays next to position 0.
pub const REFRESH_SLOTS: [u16; 3] = [0x01, 0x03, 0x05];

/// Horizontal positions of the three disk DMA slots (HRM Figure 6-9, book
/// page 195).
pub const DISK_SLOTS: [u16; 3] = [0x07, 0x09, 0x0B];

/// Horizontal positions of the audio DMA slots of channels 0 to 3 (HRM
/// Figure 6-9, book page 195, where the four boxes are labelled 0, 1, 2, 3).
pub const AUDIO_SLOTS: [u16; 4] = [0x0D, 0x0F, 0x11, 0x13];

/// Horizontal position of the first slot of sprite 0. Sprite `n` has the two
/// slots `$15 + 4n` and `$17 + 4n` (HRM Figure 6-9, book page 195, where the
/// pairs of boxes are labelled 0 to 7; chapter 6: wide displays "block out
/// one or more of the highest-numbered sprites").
pub const SPRITE_FIRST_SLOT: u16 = 0x15;

/// The two horizontal positions at which sprite `sprite` (0 to 7) has its DMA
/// slots.
pub const fn sprite_slots(sprite: u8) -> [u16; 2] {
    let first = SPRITE_FIRST_SLOT + 4 * sprite as u16;
    [first, first + 2]
}

/// What one colour clock, one slot of the chip bus, is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Nothing in the chip set uses the slot. The machine may give it to the
    /// blitter or to the processor.
    Free,
    /// Memory refresh. Always present, whatever DMACON says.
    Refresh,
    /// A disk DMA slot with disk DMA enabled. Agnus does not do the
    /// transfer: whether there is one depends on Paula's state.
    Disk,
    /// The slot of an audio channel (0 to 3) with its DMA enabled. Agnus
    /// does not do the transfer.
    Audio(u8),
    /// A word of a sprite channel (0 to 7) was fetched.
    Sprite(u8),
    /// A word of a bitplane (1 to 6, as in BPLxDAT) was fetched; on the AGA
    /// chip one or more words of a bitplane up to 8.
    Bitplane(u8),
    /// The Copper used the slot.
    Copper,
}

impl Slot {
    /// Whether the slot is left for the blitter and the processor.
    pub const fn is_free(self) -> bool {
        matches!(self, Slot::Free)
    }
}

/// A data-fetch start that the beam does not meet in any line: it is beyond the
/// hardware stop.
const NO_FETCH_START: u16 = DDF_MASK;

/// Everything the slot allocation of one line depends on.
///
/// [`slot_kind`] is a pure function of a horizontal position and these
/// settings. [`Agnus`](super::Agnus) keeps the settings of the current line
/// and rebuilds its slot table only when they change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSettings {
    /// Number of colour clocks in the line: 227, or 228 for a long line.
    pub line_length: u16,
    /// DMACON. A channel is on when its bit and DMAEN are both set.
    pub dmacon: u16,
    /// Resolution of the bitplane fetch.
    pub resolution: Resolution,
    /// The bitplane count of BPLCON0, 0 to 7, or 8 on the AGA chip.
    ///
    /// UNDOCUMENTED: the manual defines the codes 0 to 6 only (Appendix A,
    /// BPLCON0: "BPU = Bitplane use code 000-110 (NONE through 6
    /// inclusive)"), and only up to four planes in high resolution. Here a
    /// plane is fetched if its number is not above the count and the
    /// resolution has a slot for it, so code 7 fetches six planes and more
    /// than four planes in high resolution fetch four.
    pub planes: u8,
    /// How the bitplanes are fetched.
    pub fetch: FetchMode,
    /// DDFSTRT, as far as it counts in this line.
    pub ddfstrt: u16,
    /// DDFSTOP, as far as it counts in this line.
    pub ddfstop: u16,
    /// The line lies inside the vertical display window, where bitplanes are
    /// fetched (Appendix A, DDFSTRT: "The vertical bitplane DMA timing is
    /// identical to the display windows").
    pub bitplane_window: bool,
    /// Bit `n` is set if sprite channel `n` wants its two words on this line.
    pub sprite_lines: u8,
}

impl LineSettings {
    /// Settings of a line of the given length with all DMA off, the normal
    /// low-resolution data fetch (`$38` to `$D0`), no bitplanes and no
    /// sprites.
    pub const fn new(line_length: u16) -> Self {
        Self {
            line_length,
            dmacon: 0,
            resolution: Resolution::Lores,
            planes: 0,
            fetch: FetchMode::Agnus,
            ddfstrt: 0x38,
            ddfstop: 0xD0,
            bitplane_window: false,
            sprite_lines: 0,
        }
    }

    /// Whether a DMA channel is on: its bit and the master enable.
    pub const fn dma_on(&self, channel: u16) -> bool {
        self.dmacon & DMAF_DMAEN != 0 && self.dmacon & channel != 0
    }

    /// The part of the line in which bitplane data is fetched, or `None` if
    /// there is no bitplane DMA on this line.
    pub fn fetch_window(&self) -> Option<FetchWindow> {
        if !self.dma_on(DMAF_BPLEN) || !self.bitplane_window || self.planes == 0 {
            return None;
        }
        let mask = self.fetch.position_mask(self.resolution);
        FetchWindow::with_unit(
            self.ddfstrt & mask,
            self.ddfstop & mask,
            self.fetch.unit(self.resolution),
        )
    }

    /// The data-fetch limits that hold for the rest of the line when the
    /// beam is at `h` and the registers hold `ddfstrt` and `ddfstop`.
    ///
    /// The limits are compared with the beam as it passes (see
    /// [`FetchWindow::with_unit`]). So a limit that has been passed has had
    /// its effect, and a register written after that counts from the next
    /// line on. A new limit that lies behind the beam is not met any more in
    /// this line: a start there starts nothing, and a stop there leaves the
    /// end to the hardware stop.
    ///
    /// UNDOCUMENTED: that a limit has no effect on the line it is written in
    /// once the beam has passed it. So no plane moves on when the limits, and
    /// then the number of planes, are written after the fetch of a line has
    /// ended.
    ///
    /// UNDOCUMENTED: whether a fetch can start twice in a line. Here it
    /// cannot.
    pub(super) fn fetch_limits_after(&self, h: u16, ddfstrt: u16, ddfstop: u16) -> (u16, u16) {
        let mask = self.fetch.position_mask(self.resolution);
        let start = |value: u16| (value & mask).max(DDF_HARD_START);
        let started = start(self.ddfstrt) < h && start(self.ddfstrt) <= DDF_HARD_STOP;
        if !started {
            let ahead = start(ddfstrt) >= h;
            return (if ahead { ddfstrt } else { NO_FETCH_START }, ddfstop);
        }
        let ddfstop = if self.ddfstop & mask < h && self.ddfstop & mask >= start(self.ddfstrt) {
            self.ddfstop
        } else if ddfstop & mask >= h {
            ddfstop
        } else {
            DDF_HARD_STOP
        };
        (self.ddfstrt, ddfstop)
    }

    /// The slot allocation of the whole line, indexed by horizontal position.
    /// Positions from `line_length` on do not occur in the line.
    pub fn slot_map(&self) -> [Slot; 256] {
        let mut cells = [CELL_FREE; 256];
        self.fill(&mut cells);
        let mut map = [Slot::Free; 256];
        for (slot, &cell) in map.iter_mut().zip(cells.iter()) {
            *slot = cell_slot(cell);
        }
        map
    }

    /// Builds the slot table of the line.
    pub(super) fn fill(&self, cells: &mut [u8; 256]) {
        *cells = [CELL_FREE; 256];
        for (index, &h) in REFRESH_SLOTS.iter().enumerate() {
            cells[usize::from(h)] = CELL_REFRESH | (index as u8 + 1);
        }
        if self.dma_on(DMAF_DSKEN) {
            for &h in &DISK_SLOTS {
                cells[usize::from(h)] = CELL_DISK;
            }
        }
        for (channel, &h) in AUDIO_SLOTS.iter().enumerate() {
            if self.dma_on(DMAF_AUD0EN << channel) {
                cells[usize::from(h)] = CELL_AUDIO | channel as u8;
            }
        }
        let window = self.fetch_window();
        if self.dma_on(DMAF_SPREN) {
            let limit = window.map_or(u16::MAX, |w| w.start);
            for sprite in 0..8u8 {
                if self.sprite_lines & (1 << sprite) == 0 {
                    continue;
                }
                for (word, &h) in sprite_slots(sprite).iter().enumerate() {
                    if h < limit {
                        cells[usize::from(h)] = CELL_SPRITE | (sprite << 1) | word as u8;
                    }
                }
            }
        }
        if let Some(window) = window {
            let mut last = None;
            for h in window.start..window.end {
                if let Some(plane) =
                    window.plane_in_mode(h, self.resolution, self.planes, self.fetch)
                {
                    cells[usize::from(h)] = CELL_BITPLANE | (plane - 1);
                    last = Some(h);
                }
            }
            if let Some(h) = last {
                cells[usize::from(h)] |= CELL_LAST;
            }
        }
        // The refresh slot at the end of the line comes last, so that nothing
        // else can take it.
        let end = self.line_length.clamp(1, 256) - 1;
        cells[usize::from(end)] = CELL_REFRESH;
    }
}

/// What the slot at horizontal position `h` of a line with the given settings
/// is allocated to.
///
/// The result is one of [`Slot::Refresh`], [`Slot::Disk`], [`Slot::Audio`],
/// [`Slot::Sprite`], [`Slot::Bitplane`] and [`Slot::Free`]. The Copper is not
/// part of the allocation: it takes a free slot when it has something to do
/// and the position is one of its own (see
/// [`copper_can_use`](super::copper::copper_can_use)).
///
/// The rules, in order of priority:
///
/// 1. The last colour clock of the line is a refresh slot.
/// 2. Inside the fetch window of a line with bitplane DMA, the slots of the
///    planes in use are bitplane slots.
/// 3. `$01`, `$03` and `$05` are refresh slots.
/// 4. The disk and audio slots belong to their channel if its DMA is on.
/// 5. The two slots of a sprite belong to it if sprite DMA is on, the
///    channel has something to fetch on this line, and the slot lies before
///    the data fetch start of the line.
///
/// UNDOCUMENTED (rule 5): the manual says that an early data fetch start
/// makes sprites unusable ("Some sprites are unusable if the display starts
/// early ... the bit-plane DMA steals the cycles normally allocated to the
/// sprites", Figure 6-9; a start of `$30` "will disable sprite 7", chapter
/// 3), without regard to the number of bitplanes. With one bitplane and a
/// start of `$30` no bitplane is read at `$31` or `$33`, the slots of sprite
/// 7, and yet the text says that the sprite is disabled. So here a sprite
/// loses its slots from the data fetch start on, whether or not a bitplane
/// is read in that very slot. The figure draws the sprite boxes and the
/// early bitplane cycles on top of each other and does not decide this.
pub fn slot_kind(h: u16, settings: &LineSettings) -> Slot {
    if h + 1 == settings.line_length.clamp(1, 256) {
        return Slot::Refresh;
    }
    let window = settings.fetch_window();
    if let Some(window) = window
        && let Some(plane) =
            window.plane_in_mode(h, settings.resolution, settings.planes, settings.fetch)
    {
        return Slot::Bitplane(plane);
    }
    if REFRESH_SLOTS.contains(&h) {
        return Slot::Refresh;
    }
    if DISK_SLOTS.contains(&h) && settings.dma_on(DMAF_DSKEN) {
        return Slot::Disk;
    }
    if let Some(channel) = AUDIO_SLOTS.iter().position(|&slot| slot == h)
        && settings.dma_on(DMAF_AUD0EN << channel)
    {
        return Slot::Audio(channel as u8);
    }
    if (SPRITE_FIRST_SLOT..SPRITE_FIRST_SLOT + 32).contains(&h)
        && (h - SPRITE_FIRST_SLOT).is_multiple_of(2)
    {
        let sprite = ((h - SPRITE_FIRST_SLOT) / 4) as u8;
        let before_fetch = window.is_none_or(|w| h < w.start);
        if settings.dma_on(DMAF_SPREN) && settings.sprite_lines & (1 << sprite) != 0 && before_fetch
        {
            return Slot::Sprite(sprite);
        }
    }
    Slot::Free
}

// The slot table of the current line holds one of these codes for each
// horizontal position.

/// Table code: nothing allocated.
pub(super) const CELL_FREE: u8 = 0x00;
/// Table code: refresh slot. The low bits number the four slots in the order
/// in which they follow each other: 0 is the one at the end of the line.
pub(super) const CELL_REFRESH: u8 = 0x10;
/// Table code: disk slot.
pub(super) const CELL_DISK: u8 = 0x20;
/// Table code: audio slot; the low bits are the channel.
pub(super) const CELL_AUDIO: u8 = 0x30;
/// Table code: sprite slot; bits 3 to 1 are the sprite, bit 0 is set for the
/// second word.
pub(super) const CELL_SPRITE: u8 = 0x40;
/// Table code: bitplane slot; the low bits are the plane, counted from 0.
pub(super) const CELL_BITPLANE: u8 = 0x80;
/// Flag on a bitplane slot: the last bitplane slot of the line.
pub(super) const CELL_LAST: u8 = 0x08;
/// The bits of a table code that select the kind of slot.
pub(super) const CELL_KIND: u8 = 0xF0;
/// The bits of a bitplane or audio code that hold the plane or channel.
pub(super) const CELL_INDEX: u8 = 0x07;

/// The public meaning of a table code.
pub(super) const fn cell_slot(cell: u8) -> Slot {
    if cell & CELL_BITPLANE != 0 {
        return Slot::Bitplane((cell & CELL_INDEX) + 1);
    }
    match cell & CELL_KIND {
        CELL_REFRESH => Slot::Refresh,
        CELL_DISK => Slot::Disk,
        CELL_AUDIO => Slot::Audio(cell & CELL_INDEX),
        CELL_SPRITE => Slot::Sprite((cell >> 1) & CELL_INDEX),
        _ => Slot::Free,
    }
}
