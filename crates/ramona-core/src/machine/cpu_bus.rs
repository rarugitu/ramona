//! The processor's side of the board: every bus cycle, and what it costs.
//!
//! The timing model is described in the documentation of the
//! [parent module](super), "Time".

use crate::bus::{Bus, BusError, FunctionCode, InterruptAck, Port};

use super::access::AccessKind;
use super::board::{Board, ChipAccess};
use super::memory::{Area, UNMAPPED_READ};

/// Clock periods of a bus cycle that nothing holds up (UM 5.1.1, "Read
/// Cycle": states S0 to S7, two to a clock period).
pub const BUS_CYCLE_CLOCKS: u64 = 4;

/// Clock periods of a bus cycle of the MC68EC020 that nothing holds up: "the
/// fastest bus cycle is three clocks" for a port that answers with DSACK
/// (UM20 5.3.1, states S0 to S5).
///
/// The ROM of the A1200 takes no wait states when it is 32 bits wide, as it
/// is here (A1200 schematics, sheet 2: the wait state of XJ9 is an option).
pub const BUS_CYCLE_CLOCKS_EC020: u64 = 3;

/// [`CHIP_BUS_LEAD_CLOCKS`] for the MC68EC020: the address and the strobe are
/// out after the first clock period of a cycle (UM20 5.3.1, states S0 and
/// S1).
///
/// UNDOCUMENTED: how the gate arrays of the A1200 arbitrate. Here as on the
/// other models: the transfer is in the first colour clock from then on that
/// is granted (see [`cpu_can_use`](super::cpu_can_use)), and the cycle ends
/// when that colour clock ends. So Chip memory gives the processor at most
/// one long word every two colour clocks.
pub const CHIP_BUS_LEAD_CLOCKS_EC020: u64 = 1;

/// How many clock periods of a bus cycle pass before the processor's
/// request for the chip bus can be served.
///
/// HRM Figure 6-10 divides the "average 68000 cycle" in two: an "internal
/// operation portion", in which the chip bus is "available to other
/// devices", and a "memory access portion". A bus cycle of four clock
/// periods is two colour clocks long, so each portion is one colour clock.
/// The first is the time in which the processor puts out the address and
/// the strobes (states S0 to S3); the transfer is in the second.
///
/// UNDOCUMENTED: the manual gives no timing diagram of the bus arbitration.
/// Here the request is seen by the first colour clock that begins this many
/// clock periods or more after the start of the bus cycle; the transfer is
/// made in the first colour clock from then on that is granted, and the bus
/// cycle ends when that colour clock ends. A cycle that starts on a colour
/// clock boundary and is granted at once takes four clock periods.
pub const CHIP_BUS_LEAD_CLOCKS: u64 = 2;

/// The longest the processor waits for the chip bus, in colour clocks: one
/// PAL field. After that the cycle is carried out whatever the slot is used
/// for.
///
/// This is a safeguard of the emulator and not a property of the machine.
/// The manual lets the processor wait for as long as the Copper and a
/// "nasty" blitter use every even cycle, which a Copper list that jumps to
/// itself without a WAIT does for ever. A real machine hangs; a `run_frame`
/// that never returned would hang the host with it. A cycle that is let
/// through like this is not in the record of chip bus uses.
pub const CHIP_BUS_WAIT_LIMIT_CCKS: u32 = 313 * 227;

/// Clock periods in a cycle of the E clock: "A single period of clock E
/// consists of 10 MC68000 clock periods (six clocks low, four clocks high)"
/// (UM 3.7).
pub const E_CYCLE_CLOCKS: u64 = 10;

/// The shortest bus cycle to an 8520, in clock periods.
///
/// The 8520s are M6800 peripherals: the board answers their addresses with
/// VPA, and the processor then ties the cycle to the E clock (HRM Appendix
/// F: "The 'E' clock"; MC68000 data sheet, "Interface with M6800
/// Peripherals"). The data sheet gives the two extremes: VPA is recognised
/// at the falling edge of S4, and the cycle is shortest, ten clock periods,
/// when that is three clock periods before E rises, and longest, nineteen,
/// when it is one clock period too late for that. The cycle ends half a
/// clock period after E falls.
///
/// So a cycle that starts at clock `t` ends at the first falling edge of E
/// that is at `t + 10` or later, which is 10 to 19 clock periods. (The half
/// clock period is left out: time has whole clock periods here.) The 8520
/// is read or written at that edge, before it counts the E cycle.
pub const E_CYCLE_MIN_CLOCKS: u64 = 10;

impl Board {
    /// Does the colour clocks that have ended by the processor's time.
    #[inline]
    fn catch_up(&mut self) {
        while self.cck_clocks * (self.ccks + 1) <= self.clock {
            self.cck(None);
        }
    }

    /// The processor is the MC68EC020 of the A1200.
    #[inline]
    pub(super) fn is_ec020(&self) -> bool {
        self.cck_clocks == 4
    }

    /// A bus cycle that nothing holds up.
    #[inline]
    fn plain_cycle(&mut self) {
        self.clock += if self.is_ec020() {
            BUS_CYCLE_CLOCKS_EC020
        } else {
            BUS_CYCLE_CLOCKS
        };
        self.catch_up();
    }

    /// A bus cycle on the chip bus: waits for a slot, makes the transfer in
    /// it and returns what a read gives.
    fn chip_cycle(&mut self, area: Area, address: u32, write: bool, byte: bool, data: u16) -> u16 {
        let mut access = ChipAccess {
            area,
            lanes: 0,
            long: 0,
            address,
            write,
            byte,
            data,
            missed: 0,
        };
        self.chip_bus(&mut access);
        access.data
    }

    /// Waits for a slot of the chip bus and makes the transfer in it.
    #[inline]
    fn chip_bus(&mut self, access: &mut ChipAccess) {
        let lead = if self.is_ec020() {
            CHIP_BUS_LEAD_CLOCKS_EC020
        } else {
            CHIP_BUS_LEAD_CLOCKS
        };
        let first = (self.clock + lead).div_ceil(self.cck_clocks);
        while self.ccks < first {
            self.cck(None);
        }
        while !self.cck(Some(&mut *access)) {
            if access.missed >= CHIP_BUS_WAIT_LIMIT_CCKS {
                self.chip_bus_transfer(access);
                break;
            }
        }
        self.clock = self.cck_clocks * self.ccks;
    }

    /// A cycle of the MC68EC020 to Chip memory, which is 32 bits wide: "four
    /// byte strobes" select the bytes that a write changes (A1200
    /// schematics, sheet 3). Returns the 32 data lines.
    fn long_chip_cycle(
        &mut self,
        offset: usize,
        address: u32,
        lanes: u32,
        data: Option<u32>,
    ) -> u32 {
        let mut access = ChipAccess {
            area: Area::Chip(offset),
            lanes,
            long: data.unwrap_or(0),
            address,
            write: data.is_some(),
            byte: false,
            data: 0,
            missed: 0,
        };
        self.chip_bus(&mut access);
        access.long
    }

    /// Waits for the E clock as a cycle to an M6800 peripheral does. On
    /// return the processor's time is the end of the cycle, and the 8520s
    /// have not counted the E cycle that ends there yet.
    fn e_synchronised_cycle(&mut self) {
        // UNDOCUMENTED: how the A1200 does it, whose processor knows nothing
        // of the E clock: its gate array makes E and ends the cycle
        // (schematics, sheet 2). Here the cycle takes as long as with an
        // MC68000, in colour clocks: half as many as that has clock periods.
        let per_cck = self.cck_clocks;
        let earliest = self.clock + E_CYCLE_MIN_CLOCKS / 2 * per_cck;
        let period = E_CYCLE_CLOCKS / 2 * per_cck;
        // The 8520s are clocked at the start of colour clock `next_e_cck`,
        // which is a falling edge of E, and every five colour clocks from
        // there.
        let edge = per_cck * self.next_e_cck;
        let end = if edge >= earliest {
            edge - (edge - earliest) / period * period
        } else {
            edge + (earliest - edge).div_ceil(period) * period
        };
        self.clock = end;
        self.catch_up();
    }

    /// One bus cycle of the processor. Returns what a read gives: a byte in
    /// the low half for a byte access.
    fn bus_cycle(&mut self, address: u32, write: bool, byte: bool, data: u16) -> u16 {
        let area = self.mem.decode(address);
        match area {
            Area::Rom(offset) => {
                self.plain_cycle();
                // A write to the ROM is lost.
                if write && self.access_log.is_some() {
                    self.note_access(AccessKind::RomWrite, address);
                }
                if byte {
                    u16::from(self.mem.rom[offset])
                } else {
                    u16::from_be_bytes([self.mem.rom[offset], self.mem.rom[offset + 1]])
                }
            }
            Area::Chip(_) | Area::Slow(_) | Area::Custom => {
                self.chip_cycle(area, address, write, byte, data)
            }
            Area::Cia => {
                self.e_synchronised_cycle();
                let value = self.cia_cycle(address, write, byte, data);
                if self.access_log.is_some() {
                    self.note_cia_access(address, write, byte, if write { data } else { value });
                }
                value
            }
            Area::Clock => {
                // UNDOCUMENTED: how long the cycle is. The chip answers a
                // read within 120 ns (its data sheet), so nothing holds the
                // cycle up.
                self.plain_cycle();
                let register = (address >> 2) as u8 & 0xF;
                let clock = self.battery_clock.as_mut();
                let nibble = match clock {
                    // As for the 8520s, the data strobes take no part, and a
                    // byte is on both halves of the bus.
                    Some(clock) if write => {
                        clock.write(register, data as u8, self.ccks);
                        return data;
                    }
                    Some(clock) => u16::from(clock.read(register, self.ccks)),
                    None => 0,
                };
                // Nobody drives the other twelve lines.
                let word = UNMAPPED_READ & 0xFFF0 | nibble;
                match (byte, address & 1) {
                    (false, _) => word,
                    (true, 0) => word >> 8,
                    (true, _) => word & 0x00FF,
                }
            }
            Area::Unmapped => {
                self.plain_cycle();
                if self.access_log.is_some() {
                    let kind = if write {
                        AccessKind::UnmappedWrite
                    } else {
                        AccessKind::UnmappedRead
                    };
                    self.note_access(kind, address);
                }
                if byte {
                    UNMAPPED_READ & 0x00FF
                } else {
                    UNMAPPED_READ
                }
            }
        }
    }
}

impl Bus for Board {
    #[inline]
    fn read_byte(&mut self, address: u32, _fc: FunctionCode) -> Result<u8, BusError> {
        Ok(self.bus_cycle(address, false, true, 0) as u8)
    }

    #[inline]
    fn read_word(&mut self, address: u32, _fc: FunctionCode) -> Result<u16, BusError> {
        Ok(self.bus_cycle(address, false, false, 0))
    }

    #[inline]
    fn write_byte(&mut self, address: u32, _fc: FunctionCode, value: u8) -> Result<(), BusError> {
        self.bus_cycle(address, true, true, u16::from(value));
        Ok(())
    }

    #[inline]
    fn write_word(&mut self, address: u32, _fc: FunctionCode, value: u16) -> Result<(), BusError> {
        self.bus_cycle(address, true, false, value);
        Ok(())
    }

    #[inline]
    fn idle(&mut self, clocks: u32) {
        self.clock += u64::from(clocks);
        self.catch_up();
    }

    /// Paula encodes the interrupt requests onto IPL2-IPL0 (HRM chapter 7,
    /// "Interrupts").
    #[inline]
    fn interrupt_level(&mut self) -> u8 {
        self.paula.ipl()
    }

    /// The Amiga answers every interrupt acknowledge cycle with VPA, and
    /// the processor makes up the vector itself (HRM chapter 7: the
    /// interrupts use the autovectors, levels 1 to 6). With VPA the cycle
    /// is tied to the E clock like a cycle to an 8520: when VPA is asserted
    /// in an interrupt acknowledge cycle, "the MC68000 will assert VMA and
    /// complete a normal M6800 read cycle" (MC68000 data sheet, 6.2
    /// "Interrupt Interface Operation").
    ///
    /// The MC68EC020 has AVEC for this, which ends the cycle without the E
    /// clock (UM20 5.4.1.2, "Autovector Interrupt Acknowledge Cycle").
    fn acknowledge_interrupt(&mut self, _level: u8) -> InterruptAck {
        if self.is_ec020() {
            self.plain_cycle();
        } else {
            self.e_synchronised_cycle();
        }
        InterruptAck::Autovector
    }

    fn reset_devices(&mut self) {
        self.reset_chips();
    }

    /// The MC68EC020 of the A1200. Chip memory and the ROM are 32 bits wide
    /// (schematics, sheets 3 and 10). The 8520s are on D31-D16 (sheet 7),
    /// as are Alice and Paula (sheets 2 and 5).
    ///
    /// UNDOCUMENTED: Lisa has all 32 data lines (sheet 4), and no source
    /// says whether the processor can write two registers in one cycle.
    /// Here all custom registers are a port of 16 bits. An address with
    /// nothing behind it is one too, and nothing there ends with a bus
    /// error, though the gate array has the line for it (sheet 2).
    fn read_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
    ) -> Result<(Port, u32), BusError> {
        if fc == FunctionCode::CpuSpace {
            // No coprocessor is fitted.
            return Err(BusError);
        }
        if self.is_ec020() {
            match self.mem.decode(address) {
                Area::Chip(offset) => {
                    let long = self.long_chip_cycle(offset, address, u32::MAX, None);
                    return Ok((Port::Long, long));
                }
                Area::Rom(offset) => {
                    self.plain_cycle();
                    let at = offset & !3;
                    let rom = &self.mem.rom[at..at + 4];
                    let long = u32::from_be_bytes([rom[0], rom[1], rom[2], rom[3]]);
                    return Ok((Port::Long, long));
                }
                _ => {}
            }
        }
        let byte = bytes == 1 || address & 1 != 0;
        let data = u32::from(self.bus_cycle(address, false, byte, 0));
        // A byte at an even address is on D31-D24, at an odd one on D23-D16.
        let shift = if byte && address & 1 == 0 { 24 } else { 16 };
        Ok((Port::Word, data << shift))
    }

    fn write_sized(
        &mut self,
        address: u32,
        bytes: u32,
        fc: FunctionCode,
        data: u32,
    ) -> Result<Port, BusError> {
        if fc == FunctionCode::CpuSpace {
            return Err(BusError);
        }
        if self.is_ec020() {
            match self.mem.decode(address) {
                Area::Chip(offset) => {
                    let lanes = Port::Long.lanes(address, bytes);
                    self.long_chip_cycle(offset, address, lanes, Some(data));
                    return Ok(Port::Long);
                }
                Area::Rom(_) => {
                    // As a byte: the address may be the last one there is.
                    self.bus_cycle(address, true, true, 0);
                    return Ok(Port::Long);
                }
                _ => {}
            }
        }
        let byte = bytes == 1 || address & 1 != 0;
        let word = match (byte, address & 1) {
            (false, _) | (true, 1) => (data >> 16) as u16,
            (true, _) => (data >> 24) as u16,
        };
        let word = if byte { word & 0x00FF } else { word };
        self.bus_cycle(address, true, byte, word);
        Ok(Port::Word)
    }
}
