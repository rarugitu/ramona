//! Effective addresses and operand access (PRM section 2).

use super::decode::{Mode, Size};
use super::{Cpu, Step, timing};
use crate::bus::{Bus, FunctionCode};

/// Where an operand is, once its effective address has been formed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Operand {
    /// A data register.
    Data(u8),
    /// An address register.
    Addr(u8),
    /// Memory, at this address and in this address space.
    Memory(u32, FunctionCode),
    /// Immediate data, already taken from the instruction stream.
    Immediate(u32),
}

/// Sign-extends an operand of `size` to 32 bits.
pub(crate) const fn sign_extend(size: Size, value: u32) -> u32 {
    match size {
        Size::Byte => value as u8 as i8 as u32,
        Size::Word => value as u16 as i16 as u32,
        Size::Long => value,
    }
}

impl Cpu {
    /// How far `(An)+` and `-(An)` move the register.
    ///
    /// PRM 2.2.4 and 2.2.5: "If the address register is the stack pointer
    /// and the operand size is byte, the address is incremented by two to
    /// keep the stack pointer aligned to a word boundary", and decremented
    /// by two likewise.
    pub(super) const fn stride(reg: u8, size: Size) -> u32 {
        match size {
            Size::Byte if reg == 7 => 2,
            _ => size.bytes(),
        }
    }

    /// The index of `(d8,An,Xn)` and `(d8,PC,Xn)`: the sign-extended 8-bit
    /// displacement plus the index register.
    ///
    /// Brief extension word (PRM Figure 2-3 (a), Table 2-1): bit 15 D/A
    /// (0 = Dn, 1 = An), bits 14-12 the register, bit 11 W/L (0 =
    /// sign-extended word, 1 = long word), bits 7-0 the displacement. The
    /// MC68000 has no scale: "If the MC68000 were to execute an instruction
    /// that encoded a scaling factor, the scaling factor would be ignored"
    /// (PRM 2.4), and bits 10-8 are not decoded.
    pub(crate) const fn index(&self, extension: u16) -> u32 {
        let reg = ((extension >> 12) & 7) as usize;
        let value = if extension & 0x8000 == 0 {
            self.d[reg]
        } else {
            self.a[reg]
        };
        let value = if extension & 0x0800 == 0 {
            value as u16 as i16 as u32
        } else {
            value
        };
        let displacement = extension as u8 as i8 as u32;
        value.wrapping_add(displacement)
    }

    /// Forms an effective address: uses the extension words and applies the
    /// postincrement or predecrement. No idle time is added here.
    ///
    /// The register of `(An)+` and `-(An)` is changed when the address is
    /// formed. The manuals do not say what the register holds if the access
    /// is then aborted by a bus error or address error.
    pub(crate) fn locate<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        size: Size,
    ) -> Step<Operand> {
        let data = self.data_space();
        Ok(match mode {
            Mode::DataReg(reg) => Operand::Data(reg),
            Mode::AddrReg(reg) => Operand::Addr(reg),
            Mode::Indirect(reg) => Operand::Memory(self.a[reg as usize], data),
            Mode::PostInc(reg) => {
                let address = self.a[reg as usize];
                self.a[reg as usize] = address.wrapping_add(Self::stride(reg, size));
                Operand::Memory(address, data)
            }
            Mode::PreDec(reg) => {
                let address = self.a[reg as usize].wrapping_sub(Self::stride(reg, size));
                self.a[reg as usize] = address;
                Operand::Memory(address, data)
            }
            Mode::Disp(reg) => {
                let displacement = self.extension(bus)? as i16 as u32;
                Operand::Memory(self.a[reg as usize].wrapping_add(displacement), data)
            }
            Mode::Index(reg) => {
                let extension = self.extension(bus)?;
                Operand::Memory(
                    self.a[reg as usize].wrapping_add(self.index(extension)),
                    data,
                )
            }
            Mode::AbsShort => Operand::Memory(self.extension(bus)? as i16 as u32, data),
            Mode::AbsLong => {
                let high = self.extension(bus)?;
                let low = self.extension(bus)?;
                Operand::Memory(u32::from(high) << 16 | u32::from(low), data)
            }
            // PRM 2.2.11 and 2.2.12: "The value in the PC is the address of
            // the extension word. This is a program reference allowed only
            // for reads."
            Mode::PcDisp => {
                let base = self.pc;
                let displacement = self.extension(bus)? as i16 as u32;
                Operand::Memory(base.wrapping_add(displacement), self.program_space())
            }
            Mode::PcIndex => {
                let base = self.pc;
                let extension = self.extension(bus)?;
                Operand::Memory(
                    base.wrapping_add(self.index(extension)),
                    self.program_space(),
                )
            }
            Mode::Immediate => Operand::Immediate(self.immediate(bus, size)?),
        })
    }

    /// Immediate data (PRM Table 2-3): a byte is the "low-order byte of the
    /// extension word", a word is the extension word, and of a long word the
    /// "high-order word ... is in the first extension word".
    pub(crate) fn immediate<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size) -> Step<u32> {
        Ok(match size {
            Size::Byte => u32::from(self.extension(bus)? & 0xFF),
            Size::Word => u32::from(self.extension(bus)?),
            Size::Long => {
                let high = self.extension(bus)?;
                let low = self.extension(bus)?;
                u32::from(high) << 16 | u32::from(low)
            }
        })
    }

    /// Forms the effective address of an operand whose time the tables give
    /// as "effective address calculation time" (UM Table 8-1).
    pub(crate) fn operand<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        size: Size,
    ) -> Step<Operand> {
        self.idle(bus, timing::effective_address(mode));
        self.locate(bus, mode, size)
    }

    /// The address of a control addressing mode, for LEA, PEA and MOVEM.
    pub(crate) fn address_of<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
    ) -> Step<(u32, FunctionCode)> {
        match self.locate(bus, mode, Size::Long)? {
            Operand::Memory(address, fc) => Ok((address, fc)),
            // The decoder passes control modes only.
            Operand::Data(_) | Operand::Addr(_) | Operand::Immediate(_) => {
                Ok((0, self.data_space()))
            }
        }
    }

    /// Reads an operand.
    pub(crate) fn load<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        operand: Operand,
        size: Size,
    ) -> Step<u32> {
        Ok(match operand {
            Operand::Data(reg) => self.d[reg as usize] & size.mask(),
            Operand::Addr(reg) => self.a[reg as usize] & size.mask(),
            Operand::Immediate(value) => value,
            Operand::Memory(address, fc) => match size {
                Size::Byte => u32::from(self.read_8(bus, address, fc)?),
                Size::Word => u32::from(self.read_16(bus, address, fc)?),
                Size::Long => self.read_32(bus, address, fc)?,
            },
        })
    }

    /// Writes an operand. A byte or word written to a data register leaves
    /// the rest of the register as it was (PRM 1.7.1).
    pub(crate) fn store<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        operand: Operand,
        size: Size,
        value: u32,
    ) -> Step {
        match operand {
            Operand::Data(reg) => {
                self.set_data(reg, size, value);
                Ok(())
            }
            // An address register is always written whole; the instructions
            // that have one as a destination sign-extend the value first.
            Operand::Addr(reg) => {
                self.a[reg as usize] = value;
                Ok(())
            }
            // The decoder never makes immediate data a destination.
            Operand::Immediate(_) => Ok(()),
            Operand::Memory(address, fc) => match size {
                Size::Byte => self.write_8(bus, address, fc, value as u8),
                Size::Word => self.write_16(bus, address, fc, value as u16),
                Size::Long => self.write_32(bus, address, fc, value),
            },
        }
    }

    /// Writes the low `size` part of a data register.
    pub(crate) const fn set_data(&mut self, reg: u8, size: Size, value: u32) {
        let mask = size.mask();
        let old = self.d[reg as usize];
        self.d[reg as usize] = (old & !mask) | (value & mask);
    }
}
