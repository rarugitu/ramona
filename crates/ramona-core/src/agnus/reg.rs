//! Offsets of the custom-chip registers that Agnus reads, writes or
//! generates, relative to the base of the custom chips (`$DFF000`).
//!
//! Source: HRM Appendix B, "Register Summary Address Order". The address
//! column of that table is damaged in places in the OCR copy; every address
//! here was checked against the per-register entries of Appendix A and the
//! ECS register map of Appendix C.

/// DMA control and blitter status, read.
pub const DMACONR: u16 = 0x002;
/// Vertical position high bits and frame flop, read.
pub const VPOSR: u16 = 0x004;
/// Vertical and horizontal beam position, read.
pub const VHPOSR: u16 = 0x006;
/// Disk pointer, high bits.
pub const DSKPTH: u16 = 0x020;
/// Disk pointer, low 15 bits.
pub const DSKPTL: u16 = 0x022;
/// Refresh pointer.
pub const REFPTR: u16 = 0x028;
/// Vertical position high bits and frame flop, write.
pub const VPOSW: u16 = 0x02A;
/// Vertical and horizontal beam position, write.
pub const VHPOSW: u16 = 0x02C;
/// Copper control register (CDANG).
pub const COPCON: u16 = 0x02E;
/// Strobe: horizontal sync with vertical blank and equalisation.
pub const STREQU: u16 = 0x038;
/// Strobe: horizontal sync with vertical blank.
pub const STRVBL: u16 = 0x03A;
/// Strobe: horizontal sync.
pub const STRHOR: u16 = 0x03C;
/// Strobe: identification of a long horizontal line.
pub const STRLONG: u16 = 0x03E;
/// Copper first location register, high bits.
pub const COP1LCH: u16 = 0x080;
/// Copper first location register, low 15 bits.
pub const COP1LCL: u16 = 0x082;
/// Copper second location register, high bits.
pub const COP2LCH: u16 = 0x084;
/// Copper second location register, low 15 bits.
pub const COP2LCL: u16 = 0x086;
/// Strobe: Copper restart at the first location.
pub const COPJMP1: u16 = 0x088;
/// Strobe: Copper restart at the second location.
pub const COPJMP2: u16 = 0x08A;
/// Copper instruction fetch identify.
pub const COPINS: u16 = 0x08C;
/// Display window start.
pub const DIWSTRT: u16 = 0x08E;
/// Display window stop.
pub const DIWSTOP: u16 = 0x090;
/// Display data fetch start.
pub const DDFSTRT: u16 = 0x092;
/// Display data fetch stop.
pub const DDFSTOP: u16 = 0x094;
/// DMA control, write.
pub const DMACON: u16 = 0x096;
/// Audio channel 0 location, high bits. Channel `n` is at `+ $10 * n`.
pub const AUD0LCH: u16 = 0x0A0;
/// Audio channel 0 location, low 15 bits. Channel `n` is at `+ $10 * n`.
pub const AUD0LCL: u16 = 0x0A2;
/// Bitplane 1 pointer, high bits. Plane `n` is at `+ 4 * (n - 1)`.
pub const BPL1PTH: u16 = 0x0E0;
/// Bitplane 6 pointer, low 15 bits: the last of the bitplane pointers.
pub const BPL6PTL: u16 = 0x0F6;
/// AGA: bitplane 8 pointer, low 15 bits. Plane 7 is at `$0F8` (NDK 3.2,
/// `hardware/custom.h`).
pub const BPL8PTL: u16 = 0x0FE;
/// Bitplane control register 0.
pub const BPLCON0: u16 = 0x100;
/// Bitplane modulo of the odd planes.
pub const BPL1MOD: u16 = 0x108;
/// Bitplane modulo of the even planes.
pub const BPL2MOD: u16 = 0x10A;
/// Bitplane 1 data. Plane `n` is at `+ 2 * (n - 1)`.
pub const BPL1DAT: u16 = 0x110;
/// Sprite 0 pointer, high bits. Sprite `n` is at `+ 4 * n`.
pub const SPR0PTH: u16 = 0x120;
/// Sprite 7 pointer, low 15 bits: the last of the sprite pointers.
pub const SPR7PTL: u16 = 0x13E;
/// Sprite 0 position. Sprite `n` is at `+ 8 * n`.
pub const SPR0POS: u16 = 0x140;
/// Sprite 0 control. Sprite `n` is at `+ 8 * n`.
pub const SPR0CTL: u16 = 0x142;
/// Sprite 0 image data register A. Sprite `n` is at `+ 8 * n`.
pub const SPR0DATA: u16 = 0x144;
/// Sprite 0 image data register B. Sprite `n` is at `+ 8 * n`.
pub const SPR0DATB: u16 = 0x146;
/// Sprite 7 image data register B: the last of the sprite registers.
pub const SPR7DATB: u16 = 0x17E;
/// ECS: highest horizontal count.
pub const HTOTAL: u16 = 0x1C0;
/// ECS: horizontal position for horizontal sync stop.
pub const HSSTOP: u16 = 0x1C2;
/// ECS: horizontal position for horizontal blanking start.
pub const HBSTRT: u16 = 0x1C4;
/// ECS: horizontal position for horizontal blanking stop.
pub const HBSTOP: u16 = 0x1C6;
/// ECS: highest numbered vertical line.
pub const VTOTAL: u16 = 0x1C8;
/// ECS: vertical line for vertical sync stop.
pub const VSSTOP: u16 = 0x1CA;
/// ECS: vertical line for vertical blanking start.
pub const VBSTRT: u16 = 0x1CC;
/// ECS: vertical line for VBLANK stop, the last of the first group of
/// programmable sync and blank registers (`$1C0` to `$1CE`).
pub const VBSTOP: u16 = 0x1CE;
/// ECS: beam counter control register.
pub const BEAMCON0: u16 = 0x1DC;
/// ECS: horizontal sync start.
pub const HSSTRT: u16 = 0x1DE;
/// ECS: vertical sync start.
pub const VSSTRT: u16 = 0x1E0;
/// ECS: horizontal position for vertical sync on interlace.
pub const HCENTER: u16 = 0x1E2;
/// AGA: the width of the fetches (NDK 3.2, `hardware/custom.h`).
pub const FMODE: u16 = 0x1FC;
/// ECS: display window, upper bits for start and stop.
pub const DIWHIGH: u16 = 0x1E4;
