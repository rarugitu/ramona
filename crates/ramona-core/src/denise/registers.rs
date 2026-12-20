//! Register offsets of the custom chip address space that Denise listens to.
//!
//! Source: Amiga Hardware Reference Manual, 3rd edition (AHRM below),
//! appendix A ("Register summary, alphabetical order") and appendix B
//! ("Register summary, address order"); the chip column there says which
//! chip owns a register ("D" is Denise).
//!
//! OCR notes. In the text copy of the manual the address-order table of
//! appendix B is scrambled for offsets $000-$07E (names, offsets and chip
//! letters are in separate runs), and the chip column of DIWSTRT and DIWSTOP
//! is illegible in appendix A. Every offset and chip letter used here was
//! therefore checked on the page scans of appendix B (book pages 289-291):
//! JOY0DAT $00A R D, JOY1DAT $00C R D, CLXDAT $00E R D, JOYTEST $036 W D,
//! STREQU $038 S D, STRVBL $03A S D, STRHOR $03C S D P, STRLONG $03E S D(E),
//! DENISEID $07C R D(E), CLXCON $098 W D, BPLCON0 $100 W A D(E), BPLCON1
//! $102 W D, BPLCON2 $104 W D(E), BPLCON3 $106 W D(E), BPL1DAT-BPL6DAT
//! $110-$11A W D, SPR0POS $140 W A D, SPR0CTL $142 W A D(E), SPR0DATA $144
//! W D, SPR0DATB $146 W D.
//!
//! Two rows of that table are not followed to the letter:
//!
//! - DIWSTRT and DIWSTOP are printed with "A" alone in appendix B, and with
//!   "W AD" in appendix C ("Display Window Specification"). Appendix C is
//!   followed: the horizontal half of the window acts on the pixels, which
//!   is Denise's part.
//! - DMACON ($096) is printed with "A D P". See [`owns_register`].

/// JOY0DAT: joystick-mouse 0 data, read-only.
pub const JOY0DAT: u16 = 0x00A;
/// JOY1DAT: joystick-mouse 1 data, read-only.
pub const JOY1DAT: u16 = 0x00C;
/// CLXDAT: collision data, read-only, cleared by reading.
pub const CLXDAT: u16 = 0x00E;
/// JOYTEST: write to all four joystick-mouse counters at once.
pub const JOYTEST: u16 = 0x036;
/// STREQU: strobe for horizontal sync with vertical blank and equalisation.
pub const STREQU: u16 = 0x038;
/// STRVBL: strobe for horizontal sync with vertical blank.
pub const STRVBL: u16 = 0x03A;
/// STRHOR: strobe for horizontal sync.
pub const STRHOR: u16 = 0x03C;
/// STRLONG: strobe that identifies a long horizontal line.
pub const STRLONG: u16 = 0x03E;
/// DENISEID: chip revision of Denise, read-only, enhanced chip set only.
pub const DENISEID: u16 = 0x07C;
/// DIWSTRT: display window start. Shared with Agnus; Denise uses the
/// horizontal part.
pub const DIWSTRT: u16 = 0x08E;
/// DIWSTOP: display window stop. Shared with Agnus; Denise uses the
/// horizontal part.
pub const DIWSTOP: u16 = 0x090;
/// CLXCON: collision control.
pub const CLXCON: u16 = 0x098;
/// BPLCON0: bitplane control, miscellaneous bits. Shared with Agnus.
pub const BPLCON0: u16 = 0x100;
/// BPLCON1: bitplane control, horizontal scroll.
pub const BPLCON1: u16 = 0x102;
/// BPLCON2: bitplane control, video priority.
pub const BPLCON2: u16 = 0x104;
/// BPLCON3: bitplane control, enhanced features (enhanced chip set).
pub const BPLCON3: u16 = 0x106;
/// BPL1DAT: bitplane 1 data. BPLxDAT for plane x is at
/// `BPL1DAT + 2 * (x - 1)`, up to BPL6DAT at $11A.
pub const BPL1DAT: u16 = 0x110;
/// BPL6DAT: bitplane 6 data, the last of the six.
pub const BPL6DAT: u16 = 0x11A;
/// AGA: BPL8DAT, the data of bitplane 8. BPL7DAT is at $11C (NDK 3.2,
/// `hardware/custom.h`, as the other registers marked AGA).
pub const BPL8DAT: u16 = 0x11E;
/// AGA: BPLCON4, the mask of the colour numbers and the sprite palettes.
pub const BPLCON4: u16 = 0x10C;
/// AGA: CLXCON2, collision control for bitplanes 7 and 8.
pub const CLXCON2: u16 = 0x10E;
/// AGA: FMODE, the width of the fetches. Shared with Agnus.
pub const FMODE: u16 = 0x1FC;
/// SPR0POS: sprite 0 start position. The four registers of sprite x are at
/// `SPR0POS + 8 * x` (POS), `+ 2` (CTL), `+ 4` (DATA) and `+ 6` (DATB).
pub const SPR0POS: u16 = 0x140;
/// SPR0CTL: sprite 0 stop position and control.
pub const SPR0CTL: u16 = 0x142;
/// SPR0DATA: sprite 0 image data register A.
pub const SPR0DATA: u16 = 0x144;
/// SPR0DATB: sprite 0 image data register B.
pub const SPR0DATB: u16 = 0x146;
/// SPR7DATB: the last sprite register.
pub const SPR7DATB: u16 = 0x17E;
/// COLOR00: colour table entry 0. COLORxx is at `COLOR00 + 2 * xx`, up to
/// COLOR31 at $1BE.
pub const COLOR00: u16 = 0x180;
/// COLOR31: colour table entry 31, the last one.
pub const COLOR31: u16 = 0x1BE;
/// DIWHIGH: display window upper bits (enhanced chip set). Shared with Agnus.
pub const DIWHIGH: u16 = 0x1E4;

/// True if Denise is one of the chips that owns the register at `offset`
/// (AHRM appendices A, B and C, chip column "D").
///
/// The list does not depend on the chip revision: on the original chip the
/// enhanced registers (DENISEID, BPLCON3, DIWHIGH) are owned but have no
/// effect. Odd offsets and offsets above $1FE belong to nobody.
///
/// UNDOCUMENTED: what Denise does with DMACON. The chip column of appendix B
/// names Denise for it ("A D P"), but the description of the register
/// (appendix A, DMACON, and chapter 7, "DMA control") has no bit that is
/// said to act in Denise. Here Denise does not own DMACON and ignores it.
#[must_use]
pub const fn owns_register(offset: u16) -> bool {
    if offset & 1 != 0 {
        return false;
    }
    matches!(
        offset,
        JOY0DAT
            | JOY1DAT
            | CLXDAT
            | JOYTEST
            | STREQU
            | STRVBL
            | STRHOR
            | STRLONG
            | DENISEID
            | DIWSTRT
            | DIWSTOP
            | CLXCON
            | BPLCON0
            | BPLCON1
            | BPLCON2
            | BPLCON3
            | BPL1DAT..=BPL6DAT
            | SPR0POS..=SPR7DATB
            | COLOR00..=COLOR31
            | DIWHIGH
    )
}
