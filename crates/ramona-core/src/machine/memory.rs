//! The memory map of the A500 and its successors: which address reaches what.
//!
//! Sources: HRM Appendix D, "A1000, A500 and A2000 Memory Map" (read from a
//! scan of book page 314, because the OCR text of the table is scrambled);
//! chapter 1, "Amiga Memory System"; chapter 7, "Reset and Early Startup
//! Operation"; Appendix F, "Hardware Connection Details".
//!
//! | Addresses | What | Source |
//! |-----------|------|--------|
//! | `$000000`-`$07FFFF` | Chip memory, or the ROM while the overlay is on | Appendix D; chapter 7 |
//! | `$080000`-`$1FFFFF` | more Chip memory if fitted (to 1 MB), else nothing | Appendix D |
//! | `$200000`-`$9FFFFF` | nothing (expansion boards are not modelled) | Appendix D |
//! | `$A00000`-`$BFFFFF` | the two 8520s | Appendix F |
//! | `$C00000`-`$D7FFFF` | slow memory as far as fitted, else nothing | Appendix D |
//! | `$D80000`-`$DBFFFF` | nothing | Appendix D |
//! | `$DC0000`-`$DCFFFF` | the battery-backed clock of the A500 Plus, else nothing | Appendix D |
//! | `$DD0000`-`$DFEFFF` | nothing | Appendix D |
//! | `$DFF000`-`$DFFFFF` | custom chip registers, repeated every `$200` | Appendix D; register address bus |
//! | `$E00000`-`$F7FFFF` | nothing | Appendix D |
//! | `$F80000`-`$FFFFFF` | ROM: 512 KB, or a 256 KB image twice | Appendix D |
//!
//! Notes on the rows:
//!
//! - **Chip memory** appears once, at its size. The DMA channels wrap their
//!   pointers to the memory that is fitted (HRM chapter 6, "DMA Channels":
//!   "On machines with 512 KB of Chip memory, the most significant 13 bits
//!   are ignored"); that is done in [`ChipRam`]. The manual states no
//!   repetition of Chip memory for the processor, so there is none: see
//!   [`UNMAPPED_READ`].
//! - **The 8520s.** "The system hardware selects the CIAs when the upper
//!   three address bits are 101. Furthermore, CIAA is selected when A12 is
//!   low, A13 high; CIAB is selected when A12 is high, A13 low. CIAA
//!   communicates on data bits 7-0, CIAB communicates on data bits 15-8.
//!   Address bits A11, A10, A9, and A8 are used to specify which of the 16
//!   internal registers you want to access ... All other bits are don't
//!   cares" (Appendix F). So the chips repeat through the whole of
//!   `$A00000`-`$BFFFFF`, and the data strobes take no part in the
//!   selection.
//!
//!   The gate array of the Amiga 1200 selects them instead, and it sees the
//!   address lines A23 to A12 (A1200 schematics, sheet 2). There they are
//!   only where every program looks for them, CIA-B at `$BFD000` to
//!   `$BFDFFF` and CIA-A at `$BFE000` to `$BFEFFF`: the memory map in J.
//!   Schimanski, "Amiga Hardware ... auf einen Schlag", 1996, page 110, has
//!   expansion space and reserved addresses in the rest. UNDOCUMENTED: that
//!   the gate array follows that map, which is one for all Amigas.
//! - **Custom chip registers.** Appendix D gives the block
//!   `$DFF000`-`$DFFFFF` to them. A register is selected by the eight lines
//!   RGA8-RGA1 of the register address bus (HRM Appendix J, pin lists of the
//!   chips), which is `$000`-`$1FE`: the 512 bytes repeat eight times in the
//!   block.
//! - **The clock.** The memory map of the A500 Plus (Service Manual A500
//!   Plus, page 2-1) gives it `$DC0000`-`$DEFFFF`; Appendix D begins another
//!   row at `$DD0000`. Here it has what both give it. Its address lines are
//!   the processor's A5 to A2, so its 16 registers repeat every 64 bytes.
//! - **ROM.** Appendix D has the 256 KB ROM of the A500 at `$FC0000` and the
//!   512 KB ROM of later machines at `$F80000`. A 256 KB image is also put
//!   at `$F80000` here. That is the owner's specification for this machine,
//!   not a statement of the manual.
//! - **Overlay.** "When the Amiga is turned on or externally reset ... an
//!   additional copy of the system ROM responds starting at memory location
//!   $00000000. The system RAM that would normally be located at this
//!   address is not available ... The OVL bit in one of the 8520 Chips
//!   disables the overlay" (chapter 7). See [`OVERLAY_SIZE`].

use std::sync::Arc;

use crate::chip_memory::ChipMemory;
use crate::state::StateError;
use crate::state::codec::{Reader, Writer};

/// What an address with nothing behind it reads.
///
/// That such an access ends like any other, without a bus error, is what
/// the manual says of the expansion bus: "If a Zorro II slave does nothing,
/// this /DTACK will be driven by the bus controller with no wait states,
/// making the bus essentially a 4-cycle synchronous bus" (HRM Appendix K,
/// "Data Transfer Acknowledge"). The A500 has that bus on its side
/// connector, and here the same holds for every address without a device:
/// the reserved areas of Appendix D, Chip and slow memory that is not
/// fitted, and the half of the data bus that no 8520 drives. A write is
/// lost.
///
/// UNDOCUMENTED: what such a read gives. The manual does not say what is on
/// a data bus that nobody drives. Here it is this value. It matters at
/// `$E80000`, where software looks for an expansion board that waits to be
/// configured (Appendix K, "Register Bit Assignments"): register 00 is read
/// as it is, and its bits 7 and 6 are `11` for a Zorro II board, `10` for a
/// Zorro III board, and `00` or `01` "Reserved"; the other read registers
/// are "physically complemented", and the reserved ones among them "must be
/// 0", which a bus that reads 0 does not give after the inversion. So by
/// the tables of the manual this value is no board, while all ones would be
/// the type code of a Zorro II board. How the system software itself decides
/// that the space is empty is not in the manual.
pub const UNMAPPED_READ: u16 = 0x0000;

/// How much of the bottom of the address space the overlay covers.
///
/// UNDOCUMENTED: the manual says that a copy of the ROM "responds starting
/// at memory location $00000000" and that the RAM there "is not available",
/// and tells software to assume nothing about how much RAM still responds.
/// Here the copy covers the size of the ROM area, 512 KB (a 256 KB image
/// twice, as at `$F80000`); writes to these addresses are lost while the
/// overlay is on; Chip memory above them is not affected. The overlay only
/// redirects the processor: the DMA channels see Chip memory throughout.
pub const OVERLAY_SIZE: u32 = 0x08_0000;

/// First address of the 8520s.
pub const CIA_BASE: u32 = 0xA0_0000;
/// Last address of the 8520s.
pub const CIA_END: u32 = 0xBF_FFFF;
/// First address of slow memory.
pub const SLOW_BASE: u32 = 0xC0_0000;
/// First address of the custom chip registers.
pub const CUSTOM_BASE: u32 = 0xDF_F000;
/// Last address of the custom chip registers.
pub const CUSTOM_END: u32 = 0xDF_FFFF;
/// First address of the ROM area.
pub const ROM_BASE: u32 = 0xF8_0000;

/// What a processor address reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// Chip memory; the offset into it.
    Chip(usize),
    /// Slow memory; the offset into it.
    Slow(usize),
    /// The ROM, at the top of the address space or through the overlay; the
    /// offset into the image.
    Rom(usize),
    /// The 8520s.
    Cia,
    /// The custom chip registers.
    Custom,
    /// The battery-backed clock.
    Clock,
    /// Nothing.
    Unmapped,
}

impl Area {
    /// Whether an access to the area is a cycle of the chip bus, for which
    /// the processor has to wait for a free slot.
    ///
    /// - Chip memory: "only blocks the 680x0's access to the internal,
    ///   shared memory. The custom chips cannot steal cycles when the 680x0
    ///   is using ROM or external memory" (HRM chapter 1).
    /// - Slow memory: "bus contention with the custom chips can still occur
    ///   even though only the CPU can access the memory. Since slow memory
    ///   is arbitrated by the same gate that controls Chip memory, the
    ///   custom chips can block processor access to slow memory" (chapter
    ///   1).
    /// - Custom chip registers: the manual treats a register access like a
    ///   Chip memory access, as a cycle the blitter can take: "read a chip
    ///   memory or hardware register address with the processor before
    ///   testing the bit" (chapter 6, "Blitter Done Flag"). The registers
    ///   are reached over the same data bus as the DMA data.
    /// - ROM, the 8520s, the clock and unmapped addresses are not.
    pub const fn on_chip_bus(self) -> bool {
        matches!(self, Area::Chip(_) | Area::Slow(_) | Area::Custom)
    }
}

/// Chip memory, with the last word that was on the data bus of the chips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipRam {
    data: Vec<u8>,
    /// Size minus one: the size is a power of two.
    mask: usize,
    /// The value left on the data bus of the chips by the last cycle that
    /// put one there. See `Board::custom_read`.
    pub latch: u16,
}

impl ChipRam {
    /// `size` bytes of memory, all zero. `size` is a power of two.
    ///
    /// UNDOCUMENTED: the contents of memory after power-on. Zero is chosen
    /// so that the machine is deterministic.
    pub fn new(size: usize) -> Self {
        debug_assert!(size.is_power_of_two());
        Self {
            data: vec![0; size],
            mask: size - 1,
            latch: 0,
        }
    }

    /// The bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// The bytes, for the host.
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// The word at a DMA address, without touching the bus latch.
    #[inline]
    pub fn peek_word(&self, address: u32) -> u16 {
        let at = address as usize & self.mask & !1;
        u16::from_be_bytes([self.data[at], self.data[at + 1]])
    }

    /// Clears the memory.
    pub fn clear(&mut self) {
        self.data.fill(0);
        self.latch = 0;
    }

    /// Writes the memory and the bus latch into a saved state.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            data,
            // The size follows from the configuration.
            mask: _,
            latch,
        } = self;
        w.u16(*latch);
        w.pack(data);
    }

    /// Reads the memory and the bus latch from a saved state into memory
    /// of the right size.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            data,
            mask: _,
            latch,
        } = self;
        *latch = r.u16()?;
        r.unpack(data)
    }
}

impl ChipMemory for ChipRam {
    #[inline]
    fn read_word(&mut self, address: u32) -> u16 {
        let value = self.peek_word(address);
        self.latch = value;
        value
    }

    #[inline]
    fn write_word(&mut self, address: u32, value: u16) {
        let at = address as usize & self.mask & !1;
        self.data[at..at + 2].copy_from_slice(&value.to_be_bytes());
        self.latch = value;
    }
}

/// The memory of the machine that is not Chip memory, and the decoding of
/// processor addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memory {
    /// Slow memory.
    pub slow: Vec<u8>,
    /// The ROM image. It is never written, so clones of a machine share it.
    pub rom: Arc<[u8]>,
    /// Size of the image minus one: 256 KB or 512 KB.
    rom_mask: usize,
    /// Bytes of Chip memory.
    chip_size: u32,
    /// The overlay is on: the ROM answers at address 0. The board keeps it
    /// equal to the level of the OVL pin of CIA-A.
    pub overlay: bool,
    /// There is a battery-backed clock.
    pub has_clock: bool,
    /// The 8520s are only at `$BFD000` to `$BFEFFF`, as on the Amiga 1200.
    pub cias_once: bool,
}

impl Memory {
    /// `rom.len()` is 256 KB or 512 KB.
    pub fn new(rom: Vec<u8>, chip_size: usize, slow_size: usize) -> Self {
        Self::with_shared_rom(rom.into(), chip_size, slow_size)
    }

    /// [`Memory::new`] with a ROM image that another machine may hold as
    /// well.
    pub(crate) fn with_shared_rom(rom: Arc<[u8]>, chip_size: usize, slow_size: usize) -> Self {
        debug_assert!(rom.len().is_power_of_two());
        Self {
            slow: vec![0; slow_size],
            rom_mask: rom.len() - 1,
            rom,
            chip_size: chip_size as u32,
            overlay: true,
            has_clock: false,
            cias_once: false,
        }
    }

    /// Writes slow memory and the overlay into a saved state. The ROM is
    /// not written: the state names it (see [`crate::state`]).
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            slow,
            rom: _,
            // The sizes follow from the ROM and the configuration.
            rom_mask: _,
            chip_size: _,
            has_clock: _,
            cias_once: _,
            overlay,
        } = self;
        w.bool(*overlay);
        w.pack(slow);
    }

    /// Reads slow memory and the overlay from a saved state into memory of
    /// the right size.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            slow,
            rom: _,
            rom_mask: _,
            chip_size: _,
            has_clock: _,
            cias_once: _,
            overlay,
        } = self;
        *overlay = r.bool()?;
        r.unpack(slow)
    }

    /// What the 24-bit address `address` reaches.
    #[inline]
    pub fn decode(&self, address: u32) -> Area {
        match address >> 16 {
            0x00..=0x1F => {
                if self.overlay && address < OVERLAY_SIZE {
                    Area::Rom(address as usize & self.rom_mask)
                } else if address < self.chip_size {
                    Area::Chip(address as usize)
                } else {
                    Area::Unmapped
                }
            }
            0xA0..=0xBF if !self.cias_once => Area::Cia,
            0xBF if matches!(address >> 12, 0xBFD | 0xBFE) => Area::Cia,
            0xC0..=0xD7 => {
                let offset = (address - SLOW_BASE) as usize;
                if offset < self.slow.len() {
                    Area::Slow(offset)
                } else {
                    Area::Unmapped
                }
            }
            0xDC if self.has_clock => Area::Clock,
            0xDF if address >= CUSTOM_BASE => Area::Custom,
            0xF8..=0xFF => Area::Rom(address as usize & self.rom_mask),
            _ => Area::Unmapped,
        }
    }
}
