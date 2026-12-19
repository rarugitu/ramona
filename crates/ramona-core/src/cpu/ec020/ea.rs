//! Effective addresses of the MC68EC020 (PRM section 2).
//!
//! The modes with an index register have two kinds of extension word. The
//! brief one is that of the MC68000 with a scale. The full one (bit 8 set)
//! adds base displacements of up to 32 bits, lets the base register and the
//! index be left out, and can take the address, or a part of it, from memory.

use super::super::decode::{Mode, Size};
use super::super::ea::{Operand, sign_extend};
use super::timing::{self, Displacement, Form};
use super::{Cpu, Step};
use crate::bus::{Bus, FunctionCode};

/// Which table of UM20 8.2 gives the time of an effective address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Table {
    /// Fetch effective address.
    Fetch,
    /// Fetch immediate effective address: after one extension word of the
    /// instruction.
    FetchAfterWord,
    /// The same after two extension words.
    FetchAfterLong,
    /// Calculate effective address.
    Calculate,
    /// Calculate immediate effective address.
    CalculateAfterWord,
    /// Jump effective address.
    Jump,
    /// The time is in the entry of the instruction itself.
    None,
}

impl Cpu {
    /// Forms an effective address: uses its extension words, applies the
    /// postincrement or predecrement, and adds its internal time.
    pub(super) fn place<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        size: Size,
        table: Table,
    ) -> Step<Operand> {
        let (operand, form) = self.place_and_form(bus, mode, size)?;
        self.internal(match table {
            Table::Fetch => timing::fetch(form, size == Size::Long),
            Table::FetchAfterWord => timing::fetch_immediate(form, false),
            Table::FetchAfterLong => timing::fetch_immediate(form, true),
            Table::Calculate => timing::calculate(form),
            Table::CalculateAfterWord => timing::calculate_immediate(form),
            Table::Jump => timing::jump(form),
            Table::None => 0,
        });
        Ok(operand)
    }

    /// As [`place`](Self::place), without the time, which depends on the
    /// form returned.
    pub(super) fn place_and_form<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        size: Size,
    ) -> Step<(Operand, Form)> {
        let data = self.data_space();
        Ok(match mode {
            Mode::DataReg(reg) => (Operand::Data(reg), Form::Register),
            Mode::AddrReg(reg) => (Operand::Addr(reg), Form::Register),
            Mode::Indirect(reg) => (Operand::Memory(self.a[reg as usize], data), Form::Indirect),
            Mode::PostInc(reg) => {
                let address = self.a[reg as usize];
                self.a[reg as usize] = address.wrapping_add(Self::stride(reg, size));
                (Operand::Memory(address, data), Form::PostInc)
            }
            Mode::PreDec(reg) => {
                let address = self.a[reg as usize].wrapping_sub(Self::stride(reg, size));
                self.a[reg as usize] = address;
                (Operand::Memory(address, data), Form::PreDec)
            }
            Mode::Disp(reg) => {
                let displacement = self.word(bus)? as i16 as u32;
                let address = self.a[reg as usize].wrapping_add(displacement);
                (Operand::Memory(address, data), Form::Disp)
            }
            Mode::Index(reg) => {
                let base = self.a[reg as usize];
                let (address, form) = self.indexed(bus, base, data)?;
                (Operand::Memory(address, data), form)
            }
            Mode::AbsShort => {
                let address = self.word(bus)? as i16 as u32;
                (Operand::Memory(address, data), Form::AbsShort)
            }
            Mode::AbsLong => {
                let address = self.long(bus)?;
                (Operand::Memory(address, data), Form::AbsLong)
            }
            // PRM 2.2.11 to 2.2.15: the program counter stands for "the
            // address of the extension word", and the reference is one to
            // program space.
            Mode::PcDisp => {
                let base = self.pc;
                let displacement = self.word(bus)? as i16 as u32;
                let program = self.program_space();
                (
                    Operand::Memory(base.wrapping_add(displacement), program),
                    Form::Disp,
                )
            }
            Mode::PcIndex => {
                let base = self.pc;
                let program = self.program_space();
                let (address, form) = self.indexed(bus, base, program)?;
                (Operand::Memory(address, program), form)
            }
            Mode::Immediate => (
                Operand::Immediate(self.immediate_data(bus, size)?),
                Form::Immediate,
            ),
        })
    }

    /// The modes with an index register: `base` is the address register or
    /// the program counter, `space` where an indirect address is read from.
    ///
    /// Brief extension word (PRM Figure 2-3 (b)): bit 15 D/A, bits 14-12 the
    /// register, bit 11 W/L, bits 10-9 the scale, bit 8 clear, bits 7-0 the
    /// displacement. Full extension word (PRM Figure 2-2, Tables 2-1 and
    /// 2-2): the same down to bit 9, bit 8 set, bit 7 base suppress, bit 6
    /// index suppress, bits 5-4 the size of the base displacement, bits 2-0
    /// the kind of indirection.
    fn indexed<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        base: u32,
        space: FunctionCode,
    ) -> Step<(u32, Form)> {
        let extension = self.word(bus)?;
        let register = self.register(u32::from(extension >> 12));
        let index = if extension & 0x0800 == 0 {
            sign_extend(Size::Word, register)
        } else {
            register
        };
        let index = index << ((extension >> 9) & 3);
        if extension & 0x0100 == 0 {
            let displacement = extension as u8 as i8 as u32;
            let address = base.wrapping_add(displacement).wrapping_add(index);
            return Ok((address, Form::Brief));
        }

        let base_suppressed = extension & 0x80 != 0;
        let index_suppressed = extension & 0x40 != 0;
        let base = if base_suppressed { 0 } else { base };
        let index = if index_suppressed { 0 } else { index };
        // UNDOCUMENTED: what the processor does with the reserved encodings.
        // Base displacement size 00 is taken as 01, the null displacement.
        // Of the kinds of indirection, 100 with an index is taken as 000, no
        // indirection, and 100 to 111 without an index as 000 to 011.
        let (base_displacement, base_size) = self.displacement(bus, extension >> 4)?;
        let base = base.wrapping_add(base_displacement);
        let kind = extension & 7;
        if kind & 3 == 0 {
            let form = match base_size {
                Displacement::Word if !base_suppressed && !index_suppressed => Form::Disp16Index,
                _ => Form::Full(base_size),
            };
            return Ok((base.wrapping_add(index), form));
        }
        let (outer_displacement, outer_size) = self.displacement(bus, kind)?;
        let postindexed = kind & 4 != 0 && !index_suppressed;
        // "The intermediate memory address" holds a long word.
        let address = if postindexed {
            self.read(bus, base, 4, space)?.wrapping_add(index)
        } else {
            self.read(bus, base.wrapping_add(index), 4, space)?
        };
        Ok((
            address.wrapping_add(outer_displacement),
            Form::MemoryIndirect(base_size, outer_size),
        ))
    }

    /// A base or outer displacement: 01 none, 10 a word, 11 a long word.
    fn displacement<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: u16,
    ) -> Step<(u32, Displacement)> {
        Ok(match size & 3 {
            2 => (self.word(bus)? as i16 as u32, Displacement::Word),
            3 => (self.long(bus)?, Displacement::Long),
            _ => (0, Displacement::Null),
        })
    }

    /// Immediate data (PRM Table 2-3).
    pub(super) fn immediate_data<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size) -> Step<u32> {
        Ok(match size {
            Size::Byte => u32::from(self.word(bus)? & 0xFF),
            Size::Word => u32::from(self.word(bus)?),
            Size::Long => self.long(bus)?,
        })
    }

    /// The address of a control addressing mode.
    pub(super) fn address_at<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        table: Table,
    ) -> Step<(u32, FunctionCode)> {
        match self.place(bus, mode, Size::Long, table)? {
            Operand::Memory(address, fc) => Ok((address, fc)),
            // The decoder passes modes with an address only.
            Operand::Data(_) | Operand::Addr(_) | Operand::Immediate(_) => {
                Ok((0, self.data_space()))
            }
        }
    }

    /// Reads an operand.
    pub(super) fn get<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        operand: Operand,
        size: Size,
    ) -> Step<u32> {
        Ok(match operand {
            Operand::Data(reg) => self.d[reg as usize] & size.mask(),
            Operand::Addr(reg) => self.a[reg as usize] & size.mask(),
            Operand::Immediate(value) => value,
            Operand::Memory(address, fc) => self.read(bus, address, size.bytes(), fc)?,
        })
    }

    /// Writes an operand.
    pub(super) fn put<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        operand: Operand,
        size: Size,
        value: u32,
    ) -> Step {
        match operand {
            Operand::Data(reg) => self.set_data(reg, size, value),
            // Always whole; see `Cpu::store`.
            Operand::Addr(reg) => self.a[reg as usize] = value,
            // The decoder never makes immediate data a destination.
            Operand::Immediate(_) => {}
            Operand::Memory(address, fc) => self.write(bus, address, size.bytes(), fc, value)?,
        }
        Ok(())
    }

    /// Forms the address of a source operand and reads it.
    pub(super) fn source<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        size: Size,
        table: Table,
    ) -> Step<u32> {
        let operand = self.place(bus, mode, size, table)?;
        self.get(bus, operand, size)
    }
}
