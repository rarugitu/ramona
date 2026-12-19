//! Chip memory, as the DMA channels of the custom chips see it.
//!
//! Agnus (display, Copper, disk and audio pointers) and the blitter read and
//! write Chip memory by word, with addresses taken from their pointer
//! registers. Both modules use the one trait defined here, and each
//! re-exports it under its own path (`agnus::ChipMemory`,
//! `blitter::ChipMemory`), so that a memory written for one serves the other.

/// Chip memory, as a DMA channel sees it.
pub trait ChipMemory {
    /// Reads the word at `address`. The address is even and lies within the
    /// pointer mask of the chip that asks; the implementor wraps it to the
    /// size of the Chip memory that is fitted.
    fn read_word(&mut self, address: u32) -> u16;
    /// Writes the word at `address`; see [`ChipMemory::read_word`]. Of the
    /// DMA channels only the blitter and the disk controller write.
    fn write_word(&mut self, address: u32, value: u16);
}
