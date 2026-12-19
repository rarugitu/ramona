//! What each instruction of the MC68EC020 does.
//!
//! The semantics and condition codes follow the instruction pages of the PRM
//! (section 4, and section 6 for the privileged instructions). For the
//! instructions the MC68000 has too, the remarks in `cpu::execute` are not
//! repeated; only what is different is said here. Condition codes that the
//! PRM calls "undefined" are left unchanged, as there.

use super::super::decode::{
    AddressOp, BinaryOp, BitNumber, BitOp, Exchange, ImmOp, Instr, Logic, Mode, ShiftCount, Size,
    UnaryOp,
};
use super::super::ea::{Operand, sign_extend};
use super::super::exception::vector;
use super::super::execute::{add, bcd_add, bcd_sub, shift, sub};
use super::super::{Cpu, State, sr};
use super::decode::{Field, Op};
use super::ea::Table;
use super::timing::{
    self, arithmetic, branch, control, exception, extended, field, single, special,
};
use super::{Step, mask};
use crate::bus::{Bus, BusError, FunctionCode};

/// A bit field in memory: the bytes that hold it, and where it is in them.
#[derive(Clone, Copy)]
struct MemoryField {
    address: u32,
    fc: FunctionCode,
    /// 1 to 5.
    bytes: u32,
    /// How many bits of the last byte are behind the field.
    behind: u32,
}

impl Cpu {
    /// Executes one instruction. The privilege has been checked.
    pub(super) fn execute_ec020<B: Bus + ?Sized>(&mut self, bus: &mut B, op: Op) -> Step {
        // On to the word after the operation word.
        self.pc = self.pc.wrapping_add(2);
        match op {
            Op::Common(instr) => return self.execute_common(bus, instr),
            Op::BitField { field, ea } => self.bit_field(bus, field, ea)?,
            // Taken care of before the execution.
            Op::Breakpoint { .. } => {}
            Op::CallModule { descriptor } => return self.call_module(bus, descriptor),
            Op::ReturnFromModule { register } => return self.return_from_module(bus, register),
            Op::CompareAndSwap { size, ea } => self.compare_and_swap(bus, size, ea)?,
            Op::CompareAndSwap2 { size } => self.compare_and_swap_2(bus, size)?,
            Op::CheckLong { src, reg } => return self.check(bus, Size::Long, src, reg),
            Op::Bounds { size, ea } => return self.bounds(bus, size, ea),
            Op::DivideLong { src } => return self.divide_long(bus, src),
            Op::MultiplyLong { src } => self.multiply_long(bus, src)?,
            Op::ExtendByteToLong { reg } => {
                let value = sign_extend(Size::Byte, self.d[reg as usize]);
                self.d[reg as usize] = value;
                self.set_logic_flags(Size::Long, value);
                self.internal(single::EXT);
            }
            Op::LinkLong { reg } => {
                let displacement = self.long(bus)?;
                self.link_frame(bus, reg, displacement, control::LINK_LONG)?;
            }
            Op::MoveFromCcr { dst } => {
                // "the upper byte is all zeros"; a word operation.
                let codes = u32::from(self.ccr());
                self.store_status(bus, dst, codes)?;
            }
            Op::MoveControl { to_control } => return self.move_control(bus, to_control),
            Op::MoveSpace { size, ea } => self.move_space(bus, size, ea)?,
            Op::Pack {
                unpack,
                src,
                dst,
                memory,
            } => self.pack(bus, unpack, src, dst, memory)?,
            Op::ReturnAndDeallocate => {
                // PRM "RTD": "(SP) -> PC; SP + 4 + d -> SP".
                let displacement = self.word(bus)? as i16 as u32;
                let target = self.pop(bus, 4)?;
                self.a[7] = self.a[7].wrapping_add(displacement);
                self.internal(control::RTD);
                return self.jump_ec020(bus, target);
            }
            Op::TrapOn { condition, words } => {
                // The operand "is not used by the processor": the handler
                // finds it through the instruction address in the frame.
                for _ in 0..words {
                    self.word(bus)?;
                }
                if self.condition(condition) {
                    return self.trap(bus, vector::TRAPV);
                }
                self.internal(exception::NO_TRAP[words as usize]);
            }
        }
        self.finish_ec020(bus);
        Ok(())
    }

    /// The instructions the MC68000 has too.
    fn execute_common<B: Bus + ?Sized>(&mut self, bus: &mut B, instr: Instr) -> Step {
        match instr {
            // Taken care of before the execution.
            Instr::Illegal | Instr::LineA | Instr::LineF => {}

            Instr::LogicToCcr(logic) => {
                let data = self.word(bus)? & sr::CCR;
                let codes = logical(logic, u16::from(self.ccr()), data);
                self.set_ccr(codes as u8);
                self.internal(control::LOGIC_TO_STATUS);
                // UM20 8.2.16 has two prefetches for this as for the SR
                // forms: the pipe is filled again.
                self.refill(bus);
                return Ok(());
            }
            Instr::LogicToSr(logic) => {
                let data = self.word(bus)?;
                let status = logical(logic, self.sr, data);
                self.set_sr(status);
                self.internal(control::LOGIC_TO_STATUS);
                self.refill(bus);
                return Ok(());
            }
            Instr::Immediate { op, size, dst } => self.immediate_ec020(bus, op, size, dst)?,
            Instr::Bit { op, number, dst } => self.bit_ec020(bus, op, number, dst)?,
            Instr::Movep {
                size,
                to_memory,
                data,
                address,
            } => self.move_peripheral(bus, size, to_memory, data, address)?,
            Instr::Move { size, src, dst } => {
                let value = self.source(bus, src, size, Table::Fetch)?;
                let (destination, form) = self.place_and_form(bus, dst, size)?;
                let from_memory = !src.is_register() && src != Mode::Immediate;
                self.internal(timing::move_to(form, from_memory));
                self.put(bus, destination, size, value)?;
                self.set_logic_flags(size, value);
            }
            Instr::Movea { size, src, dst } => {
                let value = self.source(bus, src, size, Table::Fetch)?;
                self.a[dst as usize] = sign_extend(size, value);
                self.internal(timing::move_to(timing::Form::Register, false));
            }
            Instr::MoveFromSr { dst } => {
                let status = u32::from(self.sr);
                self.store_status(bus, dst, status)?;
            }
            Instr::MoveToCcr { src } => {
                let value = self.source(bus, src, Size::Word, Table::Fetch)?;
                self.set_ccr(value as u8);
                self.internal(special::TO_CCR);
            }
            Instr::MoveToSr { src } => {
                let value = self.source(bus, src, Size::Word, Table::Fetch)?;
                self.set_sr(value as u16);
                self.internal(special::TO_SR);
                self.refill(bus);
                return Ok(());
            }
            Instr::Unary { op, size, dst } => self.unary_ec020(bus, op, size, dst)?,
            Instr::Tst { size, dst } => {
                let value = self.source(bus, dst, size, Table::Fetch)?;
                self.set_logic_flags(size, value);
                self.internal(single::TST);
            }
            Instr::Nbcd { dst } => {
                let operand = self.place(bus, dst, Size::Byte, Table::Fetch)?;
                let value = self.get(bus, operand, Size::Byte)? as u8;
                let (result, borrow) = bcd_sub(0, value, self.flag(sr::X));
                self.put(bus, operand, Size::Byte, u32::from(result))?;
                self.set_decimal_flags(result, borrow);
                self.internal(if dst.is_register() {
                    single::NBCD
                } else {
                    single::NBCD_MEMORY
                });
            }
            Instr::Tas { dst } => {
                let operand = self.place(bus, dst, Size::Byte, Table::Calculate)?;
                self.lock();
                let value = self.get(bus, operand, Size::Byte)?;
                self.put(bus, operand, Size::Byte, value | 0x80)?;
                self.set_logic_flags(Size::Byte, value);
                self.internal(if dst.is_register() {
                    single::TAS
                } else {
                    single::TAS_MEMORY
                });
            }
            Instr::Swap { reg } => {
                let value = self.d[reg as usize].rotate_left(16);
                self.d[reg as usize] = value;
                self.set_logic_flags(Size::Long, value);
                self.internal(special::SWAP);
            }
            Instr::Ext { size, reg } => {
                let from = if size == Size::Long {
                    Size::Word
                } else {
                    Size::Byte
                };
                let value = sign_extend(from, self.d[reg as usize]);
                self.set_data(reg, size, value);
                self.set_logic_flags(size, value);
                self.internal(single::EXT);
            }
            Instr::Pea { src } => {
                let (address, _) = self.address_at(bus, src, Table::Calculate)?;
                self.push(bus, 4, address)?;
                self.internal(control::PEA);
            }
            Instr::Lea { src, dst } => {
                let (address, _) = self.address_at(bus, src, Table::Calculate)?;
                self.a[dst as usize] = address;
                self.internal(control::LEA);
            }
            Instr::Movem {
                size,
                to_memory,
                ea,
            } => self.move_multiple(bus, size, to_memory, ea)?,
            Instr::Chk { src, reg } => return self.check(bus, Size::Word, src, reg),
            Instr::Trap { vector } => {
                self.ec.work.flow = true;
                return self.four_word_exception(bus, vector::TRAP_BASE + vector);
            }
            Instr::Link { reg } => {
                let displacement = self.word(bus)? as i16 as u32;
                self.link_frame(bus, reg, displacement, control::LINK_WORD)?;
            }
            Instr::Unlk { reg } => {
                self.a[7] = self.a[reg as usize];
                let value = self.read(bus, self.a[7], 4, self.data_space())?;
                self.a[reg as usize] = value;
                self.a[7] = self.a[7].wrapping_add(4);
                self.internal(control::UNLK);
            }
            Instr::MoveUsp { reg, to_usp } => {
                if to_usp {
                    self.inactive_sp = self.a[reg as usize];
                } else {
                    self.a[reg as usize] = self.inactive_sp;
                }
                self.internal(special::USP);
            }
            Instr::Reset => {
                bus.reset_devices();
                self.internal(exception::RESET_INSTRUCTION);
            }
            Instr::Nop => self.internal(control::NOP),
            Instr::Stop => {
                let traced = self.sr & (sr::T | sr::T0) == sr::T;
                let status = self.word(bus)?;
                self.set_sr(status);
                self.internal(exception::STOP);
                if !traced {
                    // Nothing is fetched until an exception empties the pipe.
                    self.state = State::Stopped;
                    self.ec.work.untraced = true;
                    return Ok(());
                }
                // UM20 6.1.7: "A STOP instruction that begins execution with
                // T1, T0 = 10 forces a trace exception after it loads the SR
                // ... and the processor never enters the stopped condition."
                self.refill(bus);
                return Ok(());
            }
            Instr::Rte => return self.return_from_exception(bus),
            Instr::Rts => {
                let target = self.pop(bus, 4)?;
                self.internal(control::RTS);
                return self.jump_ec020(bus, target);
            }
            Instr::Trapv => {
                if self.flag(sr::V) {
                    return self.trap(bus, vector::TRAPV);
                }
                self.internal(exception::NO_TRAP[0]);
            }
            Instr::Rtr => {
                let codes = self.pop(bus, 2)?;
                let target = self.pop(bus, 4)?;
                self.set_ccr(codes as u8);
                self.internal(control::RTR);
                return self.jump_ec020(bus, target);
            }
            Instr::Jsr { dst } => {
                let (target, _) = self.address_at(bus, dst, Table::Jump)?;
                self.push(bus, 4, self.pc)?;
                self.internal(control::JSR);
                return self.jump_ec020(bus, target);
            }
            Instr::Jmp { dst } => {
                let (target, _) = self.address_at(bus, dst, Table::Jump)?;
                self.internal(control::JMP);
                return self.jump_ec020(bus, target);
            }
            Instr::Quick {
                subtract,
                data,
                size,
                dst,
            } => {
                let data = u32::from(data);
                self.internal(timing::quick(dst.is_register()));
                if let Mode::AddrReg(reg) = dst {
                    let register = &mut self.a[reg as usize];
                    *register = if subtract {
                        register.wrapping_sub(data)
                    } else {
                        register.wrapping_add(data)
                    };
                } else {
                    let operand = self.place(bus, dst, size, Table::Fetch)?;
                    let value = self.get(bus, operand, size)?;
                    let sum = if subtract {
                        sub(size, value, data, false)
                    } else {
                        add(size, value, data, false)
                    };
                    self.put(bus, operand, size, sum.value)?;
                    self.set_arithmetic_flags(size, sum);
                }
            }
            Instr::Scc { condition, dst } => {
                // Not read before it is written, unlike on the MC68000.
                let operand = self.place(bus, dst, Size::Byte, Table::Calculate)?;
                let value = if self.condition(condition) { 0xFF } else { 0 };
                self.put(bus, operand, Size::Byte, value)?;
                self.internal(if dst.is_register() {
                    single::SCC
                } else {
                    single::SCC_MEMORY
                });
            }
            Instr::Dbcc { condition, reg } => {
                let base = self.pc;
                let displacement = self.word(bus)? as i16 as u32;
                if self.condition(condition) {
                    self.internal(branch::DBCC_TRUE);
                } else {
                    let counter = (self.d[reg as usize] as u16).wrapping_sub(1);
                    self.set_data(reg, Size::Word, u32::from(counter));
                    if counter != 0xFFFF {
                        self.internal(branch::DBCC_TAKEN);
                        return self.jump_ec020(bus, base.wrapping_add(displacement));
                    }
                    self.internal(branch::DBCC_EXPIRED);
                }
            }
            Instr::Bra { displacement } => {
                let target = self.branch_target(bus, displacement)?;
                self.internal(branch::TAKEN);
                return self.jump_ec020(bus, target);
            }
            Instr::Bsr { displacement } => {
                let target = self.branch_target(bus, displacement)?;
                self.push(bus, 4, self.pc)?;
                self.internal(control::BSR);
                return self.jump_ec020(bus, target);
            }
            Instr::Bcc {
                condition,
                displacement,
            } => {
                let target = self.branch_target(bus, displacement)?;
                if self.condition(condition) {
                    self.internal(branch::TAKEN);
                    return self.jump_ec020(bus, target);
                }
                self.internal(match displacement {
                    0x00 | 0xFF => branch::NOT_TAKEN,
                    _ => branch::NOT_TAKEN_BYTE,
                });
            }
            Instr::Moveq { data, reg } => {
                let value = data as u32;
                self.d[reg as usize] = value;
                self.set_logic_flags(Size::Long, value);
                self.internal(timing::MOVEQ);
            }
            Instr::Binary {
                op,
                size,
                reg,
                ea,
                to_ea,
            } => {
                let operand = self.place(bus, ea, size, Table::Fetch)?;
                let value = self.get(bus, operand, size)?;
                let register = self.d[reg as usize] & size.mask();
                if to_ea {
                    let result = self.binary_result(op, size, register, value);
                    self.put(bus, operand, size, result)?;
                } else {
                    let result = self.binary_result(op, size, value, register);
                    if op != BinaryOp::Cmp {
                        self.set_data(reg, size, result);
                    }
                }
                self.internal(if to_ea && !ea.is_register() {
                    arithmetic::TO_MEMORY
                } else {
                    arithmetic::TO_REGISTER
                });
            }
            Instr::Address { op, size, src, reg } => {
                let value = sign_extend(size, self.source(bus, src, size, Table::Fetch)?);
                let register = self.a[reg as usize];
                match op {
                    AddressOp::Adda => self.a[reg as usize] = register.wrapping_add(value),
                    AddressOp::Suba => self.a[reg as usize] = register.wrapping_sub(value),
                    AddressOp::Cmpa => {
                        let sum = sub(Size::Long, register, value, false);
                        self.set_compare_flags(Size::Long, sum);
                    }
                }
                self.internal(if op == AddressOp::Cmpa {
                    arithmetic::CMPA
                } else {
                    arithmetic::TO_REGISTER
                });
            }
            Instr::Extended {
                subtract,
                size,
                src,
                dst,
                memory,
            } => {
                let (source, operand, value) =
                    self.operand_pair(bus, size, src, dst, memory, Mode::PreDec)?;
                let x = self.flag(sr::X);
                let sum = if subtract {
                    sub(size, value, source, x)
                } else {
                    add(size, value, source, x)
                };
                self.put(bus, operand, size, sum.value)?;
                self.set_extended_flags(size, sum);
                self.internal(if memory {
                    extended::MEMORY
                } else {
                    extended::REGISTER
                });
            }
            Instr::Bcd {
                subtract,
                src,
                dst,
                memory,
            } => {
                let (source, operand, value) =
                    self.operand_pair(bus, Size::Byte, src, dst, memory, Mode::PreDec)?;
                let x = self.flag(sr::X);
                let (result, carry) = if subtract {
                    bcd_sub(value as u8, source as u8, x)
                } else {
                    bcd_add(value as u8, source as u8, x)
                };
                self.put(bus, operand, Size::Byte, u32::from(result))?;
                self.set_decimal_flags(result, carry);
                self.internal(if memory {
                    extended::DECIMAL_MEMORY
                } else {
                    extended::DECIMAL_REGISTER
                });
            }
            Instr::Cmpm { size, src, dst } => {
                let (source, _, value) =
                    self.operand_pair(bus, size, src, dst, true, Mode::PostInc)?;
                let sum = sub(size, value, source, false);
                self.set_compare_flags(size, sum);
                self.internal(extended::CMPM);
            }
            Instr::Mul { signed, src, reg } => {
                let multiplier = self.source(bus, src, Size::Word, Table::Fetch)?;
                let multiplicand = self.d[reg as usize];
                let product = if signed {
                    sign_extend(Size::Word, multiplier)
                        .wrapping_mul(sign_extend(Size::Word, multiplicand))
                } else {
                    (multiplier & 0xFFFF) * (multiplicand & 0xFFFF)
                };
                self.d[reg as usize] = product;
                self.set_logic_flags(Size::Long, product);
                self.internal(arithmetic::MULTIPLY_WORD);
            }
            Instr::Div { signed, src, reg } => {
                let divisor = self.source(bus, src, Size::Word, Table::Fetch)?;
                let dividend = self.d[reg as usize];
                self.set_flag(sr::C, false);
                if divisor == 0 {
                    return self.trap(bus, vector::ZERO_DIVIDE);
                }
                let (quotient, remainder, fits) = if signed {
                    let dividend = i64::from(dividend as i32);
                    let divisor = i64::from(divisor as u16 as i16);
                    let quotient = dividend / divisor;
                    (
                        quotient as u32,
                        (dividend % divisor) as u32,
                        i16::try_from(quotient).is_ok(),
                    )
                } else {
                    let quotient = dividend / divisor;
                    (quotient, dividend % divisor, quotient <= 0xFFFF)
                };
                self.set_flag(sr::V, !fits);
                if fits {
                    self.d[reg as usize] = remainder << 16 | (quotient & 0xFFFF);
                    self.set_nz(Size::Word, quotient);
                }
                self.internal(if signed {
                    arithmetic::DIVS_WORD
                } else {
                    arithmetic::DIVU_WORD
                });
            }
            Instr::Exg { kind, rx, ry } => {
                let (x, y) = (rx as usize, ry as usize);
                match kind {
                    Exchange::DataData => self.d.swap(x, y),
                    Exchange::AddrAddr => self.a.swap(x, y),
                    Exchange::DataAddr => std::mem::swap(&mut self.d[x], &mut self.a[y]),
                }
                self.internal(special::EXG);
            }
            Instr::ShiftReg {
                kind,
                left,
                size,
                count,
                reg,
            } => {
                let (count, dynamic) = match count {
                    ShiftCount::Immediate(n) => (u32::from(n), false),
                    ShiftCount::Register(r) => (self.d[r as usize] % 64, true),
                };
                let value = self.d[reg as usize];
                let shifted = shift(kind, left, size, value, count, self.flag(sr::X));
                self.set_data(reg, size, shifted.value);
                self.set_shift_flags(size, &shifted);
                self.internal(timing::shift_register(kind, left, dynamic));
            }
            Instr::ShiftMem { kind, left, dst } => {
                let operand = self.place(bus, dst, Size::Word, Table::Fetch)?;
                let value = self.get(bus, operand, Size::Word)?;
                let shifted = shift(kind, left, Size::Word, value, 1, self.flag(sr::X));
                self.put(bus, operand, Size::Word, shifted.value)?;
                self.set_shift_flags(Size::Word, &shifted);
                self.internal(timing::shift_memory(kind, left));
            }
        }
        self.finish_ec020(bus);
        Ok(())
    }

    /// The accesses that follow are one read-modify-write operation: RMC is
    /// asserted from the first to the last (UM20 5.3.3). On the bus interface
    /// they are calls with nothing between them.
    const fn lock(&mut self) {
        self.ec.work.locked = Some(self.pc);
    }

    // ----- common instructions with more than a few lines -----------------------

    /// ORI, ANDI, SUBI, ADDI, EORI, CMPI.
    fn immediate_ec020<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: ImmOp,
        size: Size,
        dst: Mode,
    ) -> Step {
        let source = self.immediate_data(bus, size)?;
        let table = if size == Size::Long {
            Table::FetchAfterLong
        } else {
            Table::FetchAfterWord
        };
        let operand = self.place(bus, dst, size, table)?;
        let value = self.get(bus, operand, size)?;
        let binary = match op {
            ImmOp::Ori => BinaryOp::Or,
            ImmOp::Andi => BinaryOp::And,
            ImmOp::Eori => BinaryOp::Eor,
            ImmOp::Addi => BinaryOp::Add,
            ImmOp::Subi => BinaryOp::Sub,
            ImmOp::Cmpi => BinaryOp::Cmp,
        };
        let result = self.binary_result(binary, size, source, value);
        if op != ImmOp::Cmpi {
            self.put(bus, operand, size, result)?;
        }
        self.internal(timing::immediate(op, dst.is_register()));
        Ok(())
    }

    /// BTST, BCHG, BCLR, BSET.
    fn bit_ec020<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: BitOp,
        number: BitNumber,
        dst: Mode,
    ) -> Step {
        let (number, table) = match number {
            BitNumber::Immediate => (u32::from(self.word(bus)?), Table::FetchAfterWord),
            BitNumber::Register(reg) => (self.d[reg as usize], Table::Fetch),
        };
        // UM20 8.2.13: to a register, the time of the entry is complete.
        let (size, table) = if matches!(dst, Mode::DataReg(_)) {
            (Size::Long, Table::None)
        } else {
            (Size::Byte, table)
        };
        let operand = self.place(bus, dst, size, table)?;
        let value = self.get(bus, operand, size)?;
        let bit = 1u32 << (number % size.bits());
        self.set_flag(sr::Z, value & bit == 0);
        match op {
            BitOp::Btst => {}
            BitOp::Bchg => self.put(bus, operand, size, value ^ bit)?,
            BitOp::Bclr => self.put(bus, operand, size, value & !bit)?,
            BitOp::Bset => self.put(bus, operand, size, value | bit)?,
        }
        self.internal(timing::bit(op, dst.is_register()));
        Ok(())
    }

    /// MOVEP.
    fn move_peripheral<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        to_memory: bool,
        data: u8,
        address: u8,
    ) -> Step {
        let displacement = self.word(bus)? as i16 as u32;
        let start = self.a[address as usize].wrapping_add(displacement);
        let fc = self.data_space();
        let count = size.bytes();
        if to_memory {
            let value = self.d[data as usize];
            for index in 0..count {
                let byte = value >> (8 * (count - 1 - index)) & 0xFF;
                self.write(bus, start.wrapping_add(2 * index), 1, fc, byte)?;
            }
            self.internal(special::MOVEP_TO_MEMORY);
        } else {
            let mut value = 0;
            for index in 0..count {
                value = value << 8 | self.read(bus, start.wrapping_add(2 * index), 1, fc)?;
            }
            self.set_data(data, size, value);
            self.internal(special::MOVEP_TO_REGISTER);
        }
        Ok(())
    }

    /// MOVE from SR and MOVE from CCR. The destination is not read first
    /// (UM20 8.2.7).
    fn store_status<B: Bus + ?Sized>(&mut self, bus: &mut B, dst: Mode, value: u32) -> Step {
        let operand = self.place(bus, dst, Size::Word, Table::Calculate)?;
        self.put(bus, operand, Size::Word, value)?;
        self.internal(if dst.is_register() {
            special::FROM_STATUS_TO_REGISTER
        } else {
            special::FROM_STATUS_TO_MEMORY
        });
        Ok(())
    }

    /// NEGX, CLR, NEG, NOT. CLR does not read its operand (UM20 8.2.11).
    fn unary_ec020<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: UnaryOp,
        size: Size,
        dst: Mode,
    ) -> Step {
        self.internal(if dst.is_register() {
            single::REGISTER
        } else {
            single::MEMORY
        });
        if op == UnaryOp::Clr {
            let operand = self.place(bus, dst, size, Table::Calculate)?;
            self.put(bus, operand, size, 0)?;
            self.set_logic_flags(size, 0);
            return Ok(());
        }
        let operand = self.place(bus, dst, size, Table::Fetch)?;
        let value = self.get(bus, operand, size)?;
        if op == UnaryOp::Not {
            let result = !value & size.mask();
            self.put(bus, operand, size, result)?;
            self.set_logic_flags(size, result);
            return Ok(());
        }
        let extended = op == UnaryOp::Negx;
        let sum = sub(size, 0, value, extended && self.flag(sr::X));
        self.put(bus, operand, size, sum.value)?;
        if extended {
            self.set_extended_flags(size, sum);
        } else {
            self.set_arithmetic_flags(size, sum);
        }
        Ok(())
    }

    /// MOVEM.
    fn move_multiple<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        to_memory: bool,
        ea: Mode,
    ) -> Step {
        let list = self.word(bus)?;
        let length = size.bytes();
        let selected = (0..16).filter(move |&bit| list & (1 << bit) != 0);
        if let (true, Mode::PreDec(reg)) = (to_memory, ea) {
            let fc = self.data_space();
            let mut address = self.a[reg as usize];
            // PRM "MOVEM": "For the MC68020 ... if the addressing register is
            // also moved to memory, the value written is the initial register
            // value decremented by the size of the operation."
            let itself = address.wrapping_sub(length);
            for bit in selected {
                let index = 15 - bit;
                let value = if index == 8 + u32::from(reg) {
                    itself
                } else {
                    self.register(index)
                };
                address = address.wrapping_sub(length);
                // At once, so that a bus error frame on this stack goes below
                // what has been written.
                self.a[reg as usize] = address;
                self.write(bus, address, length, fc, value)?;
            }
            self.internal(timing::calculate_immediate(timing::Form::PreDec));
            self.internal(special::MOVEM_TO_MEMORY);
            return Ok(());
        }
        let (mut address, fc) = if let Mode::PostInc(reg) = ea {
            self.internal(timing::calculate_immediate(timing::Form::PostInc));
            (self.a[reg as usize], self.data_space())
        } else {
            self.address_at(bus, ea, Table::CalculateAfterWord)?
        };
        if to_memory {
            for bit in selected {
                self.write(bus, address, length, fc, self.register(bit))?;
                address = address.wrapping_add(length);
            }
            self.internal(special::MOVEM_TO_MEMORY);
        } else {
            for bit in selected {
                let value = self.read(bus, address, length, fc)?;
                self.set_register(bit, sign_extend(size, value));
                address = address.wrapping_add(length);
            }
            if let Mode::PostInc(reg) = ea {
                self.a[reg as usize] = address;
            }
            self.internal(special::MOVEM_TO_REGISTERS + list.count_ones());
        }
        Ok(())
    }

    /// CHK: word, and on the MC68020 long.
    fn check<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, src: Mode, reg: u8) -> Step {
        let bound = sign_extend(size, self.source(bus, src, size, Table::Fetch)?) as i32;
        let value = sign_extend(size, self.d[reg as usize]) as i32;
        if value < 0 || value > bound {
            self.set_flag(sr::N, value < 0);
            return self.trap(bus, vector::CHK);
        }
        self.internal(control::CHK);
        self.finish_ec020(bus);
        Ok(())
    }

    /// LINK: "SP - 4 -> SP; An -> (SP); SP -> An; SP + d -> SP".
    fn link_frame<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        reg: u8,
        displacement: u32,
        time: u32,
    ) -> Step {
        let sp = self.a[7].wrapping_sub(4);
        self.a[7] = sp;
        let value = self.a[reg as usize];
        self.write(bus, sp, 4, self.data_space(), value)?;
        self.a[reg as usize] = sp;
        self.a[7] = sp.wrapping_add(displacement);
        self.internal(time);
        Ok(())
    }

    /// The target of BRA, BSR and Bcc: a displacement of 8 bits, or with 0 in
    /// its place one of 16, or with $FF one of 32 bits in the words that
    /// follow. Its base is the address of the operation word plus two.
    fn branch_target<B: Bus + ?Sized>(&mut self, bus: &mut B, displacement: u8) -> Step<u32> {
        let base = self.pc;
        let offset = match displacement {
            0x00 => self.word(bus)? as i16 as u32,
            0xFF => self.long(bus)?,
            byte => byte as i8 as u32,
        };
        Ok(base.wrapping_add(offset))
    }

    /// The operands of ADDX, SUBX, ABCD, SBCD and CMPM: two data registers, or
    /// with `memory` two address registers in `mode`. The source is read
    /// first.
    fn operand_pair<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        src: u8,
        dst: u8,
        memory: bool,
        mode: fn(u8) -> Mode,
    ) -> Step<(u32, Operand, u32)> {
        let mode = if memory { mode } else { Mode::DataReg };
        let source = self.source(bus, mode(src), size, Table::None)?;
        let operand = self.place(bus, mode(dst), size, Table::None)?;
        let value = self.get(bus, operand, size)?;
        Ok((source, operand, value))
    }

    // ----- instructions of the MC68010 and MC68020 -------------------------------

    /// The bit field instructions (PRM "BFCHG" to "BFTST").
    ///
    /// Extension word: bits 14-12 a data register, bit 11 Do and bits 10-6 the
    /// offset, bit 5 Dw and bits 4-0 the width. With Do or Dw set the value is
    /// in the data register that the low three bits of the field name. The
    /// width is modulo 32, 0 standing for 32. The offset counts from the most
    /// significant bit; in memory it is the whole signed register, or 0 to 31
    /// from the extension word.
    fn bit_field<B: Bus + ?Sized>(&mut self, bus: &mut B, field: Field, ea: Mode) -> Step {
        let extension = self.word(bus)?;
        let register = ((extension >> 12) & 7) as u8;
        let offset = if extension & 0x0800 == 0 {
            u32::from(extension >> 6) & 31
        } else {
            self.d[usize::from(extension >> 6) & 7]
        };
        let width = if extension & 0x0020 == 0 {
            u32::from(extension)
        } else {
            self.d[usize::from(extension) & 7]
        };
        let width = match width & 31 {
            0 => 32,
            width => width,
        };
        let ones = u32::MAX >> (32 - width);

        // `value` is the field, right justified.
        let (value, place) = if let Mode::DataReg(reg) = ea {
            // "If the field offset plus width exceeds 32, the field wraps
            // around within the register" (PRM Figure 1-18).
            let turned = self.d[reg as usize].rotate_left(offset & 31);
            (turned >> (32 - width), None)
        } else {
            let (base, fc) = self.address_at(bus, ea, Table::CalculateAfterWord)?;
            let first = offset & 7;
            let bytes = (first + width).div_ceil(8);
            let place = MemoryField {
                address: base.wrapping_add((offset as i32 >> 3) as u32),
                fc,
                bytes,
                behind: 8 * bytes - first - width,
            };
            let whole = self.read_field(bus, place)?;
            ((whole >> place.behind) as u32 & ones, Some((place, whole)))
        };

        // "N — Set if the most significant bit of the field is set", "Z — Set
        // if all bits of the field are zero", V and C cleared. For BFINS the
        // field is the one that is inserted.
        let insert = self.d[register as usize] & ones;
        let tested = if field == Field::Insert {
            insert
        } else {
            value
        };
        self.set_logic_flags(Size::Long, tested << (32 - width));

        let result = match field {
            Field::Test => None,
            Field::ExtractUnsigned => {
                self.d[register as usize] = value;
                None
            }
            Field::ExtractSigned => {
                let top = 32 - width;
                self.d[register as usize] = ((value << top) as i32 >> top) as u32;
                None
            }
            Field::FindFirstOne => {
                // "the bit offset in the instruction plus the offset of the
                // first one bit", or plus the width if there is none.
                let position = (value << (32 - width)).leading_zeros().min(width);
                self.d[register as usize] = offset.wrapping_add(position);
                None
            }
            Field::Change => Some(!value & ones),
            Field::Clear => Some(0),
            Field::Set => Some(ones),
            Field::Insert => Some(insert),
        };
        if let Some(result) = result {
            if let Mode::DataReg(reg) = ea {
                let top = 32 - width;
                let turned = self.d[reg as usize].rotate_left(offset & 31);
                let turned = turned & !(ones << top) | result << top;
                self.d[reg as usize] = turned.rotate_right(offset & 31);
            } else if let Some((place, whole)) = place {
                let ones = u64::from(ones) << place.behind;
                let whole = whole & !ones | u64::from(result) << place.behind;
                self.write_field(bus, place, whole)?;
            }
        }
        self.internal(field::time_of(
            field,
            place.map_or(0, |(place, _)| place.bytes),
        ));
        Ok(())
    }

    /// Reads the bytes that hold a bit field, and no others: up to a long
    /// word, and a fifth byte if the field reaches into it.
    fn read_field<B: Bus + ?Sized>(&mut self, bus: &mut B, place: MemoryField) -> Step<u64> {
        let first = place.bytes.min(4);
        let mut whole = u64::from(self.read(bus, place.address, first, place.fc)?);
        if place.bytes > 4 {
            let last = self.read(bus, place.address.wrapping_add(4), 1, place.fc)?;
            whole = whole << 8 | u64::from(last);
        }
        Ok(whole)
    }

    fn write_field<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        place: MemoryField,
        whole: u64,
    ) -> Step {
        let MemoryField {
            address, fc, bytes, ..
        } = place;
        if bytes > 4 {
            self.write(bus, address, 4, fc, (whole >> 8) as u32)?;
            self.write(bus, address.wrapping_add(4), 1, fc, whole as u32 & 0xFF)
        } else {
            self.write(bus, address, bytes, fc, whole as u32 & mask(bytes))
        }
    }

    /// CAS: "compares the effective address operand to the compare operand
    /// (Dc). If the operands are equal, writes the update operand (Du) to the
    /// effective address operand; otherwise, writes the effective address
    /// operand to the compare operand (Dc)."
    fn compare_and_swap<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, ea: Mode) -> Step {
        let extension = self.word(bus)?;
        let compare = (extension & 7) as u8;
        let update = usize::from(extension >> 6) & 7;
        let operand = self.place(bus, ea, size, Table::CalculateAfterWord)?;
        self.lock();
        let value = self.get(bus, operand, size)?;
        let sum = sub(size, value, self.d[compare as usize], false);
        if sum.value == 0 {
            self.put(bus, operand, size, self.d[update] & size.mask())?;
            self.internal(control::CAS);
        } else {
            self.set_data(compare, size, value);
            self.internal(control::CAS_UNEQUAL);
        }
        self.set_compare_flags(size, sum);
        Ok(())
    }

    /// CAS2: the same for two operands at the addresses in two registers; both
    /// must be equal, or both compare operands are loaded. "If Dc1 and Dc2
    /// specify the same data register and the comparison fails, memory operand
    /// 1 is stored in the data register." The codes are those of the first
    /// comparison if it fails, otherwise of the second.
    ///
    /// Both operands are read before either is compared, and the first is
    /// written first (the order in the operation on the page).
    fn compare_and_swap_2<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size) -> Step {
        let words = [self.word(bus)?, self.word(bus)?];
        let fc = self.data_space();
        let address = words.map(|word| self.register(u32::from(word >> 12)));
        let compare = words.map(|word| (word & 7) as u8);
        let update = words.map(|word| usize::from(word >> 6) & 7);
        self.lock();
        let value = [
            self.read(bus, address[0], size.bytes(), fc)?,
            self.read(bus, address[1], size.bytes(), fc)?,
        ];
        let mut sum = sub(size, value[0], self.d[compare[0] as usize], false);
        let mut equal = sum.value == 0;
        if equal {
            sum = sub(size, value[1], self.d[compare[1] as usize], false);
            equal = sum.value == 0;
        }
        if equal {
            for n in 0..2 {
                let data = self.d[update[n]] & size.mask();
                self.write(bus, address[n], size.bytes(), fc, data)?;
            }
            self.internal(control::CAS2);
        } else {
            self.set_data(compare[1], size, value[1]);
            self.set_data(compare[0], size, value[0]);
            self.internal(control::CAS2_UNEQUAL);
        }
        self.set_compare_flags(size, sum);
        Ok(())
    }

    /// CHK2 and CMP2: "Compares the value in Rn to each bound", the lower one
    /// at the effective address and the upper one behind it. "If Rn is a data
    /// register and the operation size is byte or word, only the appropriate
    /// low-order part of Rn is checked. If Rn is an address register and the
    /// operation size is byte or word, the bounds operands are sign-extended to
    /// 32 bits". Z: equal to a bound; C: out of bounds.
    ///
    /// "The two bounds can be signed or unsigned", the lower one being the
    /// smaller in whichever sense. One test does for both: counted upwards
    /// from the lower bound, modulo the size, the value comes after the upper
    /// bound.
    fn bounds<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, ea: Mode) -> Step {
        let extension = self.word(bus)?;
        let register = u32::from(extension >> 12);
        let traps = extension & 0x0800 != 0;
        let (address, fc) = self.address_at(bus, ea, Table::FetchAfterWord)?;
        let length = size.bytes();
        let mut lower = self.read(bus, address, length, fc)?;
        let mut upper = self.read(bus, address.wrapping_add(length), length, fc)?;
        let mut size = size;
        if register >= 8 {
            lower = sign_extend(size, lower);
            upper = sign_extend(size, upper);
            size = Size::Long;
        }
        let ones = size.mask();
        let value = self.register(register) & ones;
        let outside = value.wrapping_sub(lower) & ones > upper.wrapping_sub(lower) & ones;
        self.set_flag(sr::Z, value == lower || value == upper);
        self.set_flag(sr::C, outside);
        if traps && outside {
            return self.trap(bus, vector::CHK);
        }
        self.internal(if traps {
            control::CHK2
        } else {
            arithmetic::CMP2
        });
        self.finish_ec020(bus);
        Ok(())
    }

    /// MULU and MULS, long form: 32 bits times 32 bits, with a result of 32 or
    /// (bit 10 of the extension word) 64 bits. "V — Set if overflow": the
    /// 32-bit result has lost bits.
    ///
    /// UNDOCUMENTED: the 64-bit form with Dh and Dl the same register leaves
    /// "undefined" results (PRM). Here the register gets the high half last.
    fn multiply_long<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode) -> Step {
        let extension = self.word(bus)?;
        let low = usize::from(extension >> 12) & 7;
        let high = usize::from(extension) & 7;
        let signed = extension & 0x0800 != 0;
        let wide = extension & 0x0400 != 0;
        let a = self.source(bus, src, Size::Long, Table::FetchAfterWord)?;
        let b = self.d[low];
        let (product, fits) = if signed {
            let product = i64::from(a as i32) * i64::from(b as i32);
            (product as u64, i32::try_from(product).is_ok())
        } else {
            let product = u64::from(a) * u64::from(b);
            (product, u32::try_from(product).is_ok())
        };
        self.d[low] = product as u32;
        if wide {
            self.d[high] = (product >> 32) as u32;
            self.set_flag(sr::N, product >> 63 != 0);
            self.set_flag(sr::Z, product == 0);
            self.set_flag(sr::V | sr::C, false);
        } else {
            self.set_logic_flags(Size::Long, product as u32);
            self.set_flag(sr::V, !fits);
        }
        self.internal(arithmetic::MULTIPLY_LONG);
        Ok(())
    }

    /// DIVU, DIVS, DIVUL and DIVSL: a dividend of 32 or (bit 10) 64 bits by a
    /// divisor of 32 bits. The quotient goes to Dq and the remainder to Dr; "if
    /// Dr and Dq are the same register, only the quotient is returned". On
    /// overflow V is set and the operands are unaffected.
    fn divide_long<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode) -> Step {
        let extension = self.word(bus)?;
        let quotient_register = usize::from(extension >> 12) & 7;
        let remainder_register = usize::from(extension) & 7;
        let signed = extension & 0x0800 != 0;
        let wide = extension & 0x0400 != 0;
        let divisor = self.source(bus, src, Size::Long, Table::FetchAfterWord)?;
        self.set_flag(sr::C, false);
        if divisor == 0 {
            return self.trap(bus, vector::ZERO_DIVIDE);
        }
        let low = self.d[quotient_register];
        let (quotient, remainder, fits) = if signed {
            let dividend = if wide {
                (u64::from(self.d[remainder_register]) << 32 | u64::from(low)) as i64
            } else {
                i64::from(low as i32)
            };
            let divisor = i64::from(divisor as i32);
            // One quotient does not even fit in 64 bits: $8000000000000000 by
            // -1. The wrapped one does not fit in 32 either.
            let quotient = dividend.wrapping_div(divisor);
            (
                quotient as u32,
                dividend.wrapping_rem(divisor) as u32,
                i32::try_from(quotient).is_ok(),
            )
        } else {
            let high = if wide { self.d[remainder_register] } else { 0 };
            let dividend = u64::from(high) << 32 | u64::from(low);
            let divisor = u64::from(divisor);
            let quotient = dividend / divisor;
            (
                quotient as u32,
                (dividend % divisor) as u32,
                u32::try_from(quotient).is_ok(),
            )
        };
        self.set_flag(sr::V, !fits);
        if fits {
            self.d[remainder_register] = remainder;
            self.d[quotient_register] = quotient;
            self.set_nz(Size::Long, quotient);
        }
        self.internal(if signed {
            arithmetic::DIVS_LONG
        } else {
            arithmetic::DIVU_LONG
        });
        self.finish_ec020(bus);
        Ok(())
    }

    /// MOVEC (PRM section 6). A control register code that the MC68020 does
    /// not have makes an illegal instruction exception (UM20 6.1.5).
    fn move_control<B: Bus + ?Sized>(&mut self, bus: &mut B, to_control: bool) -> Step {
        let extension = self.word(bus)?;
        let register = u32::from(extension >> 12);
        let code = extension & 0x0FFF;
        if to_control {
            let value = self.register(register);
            match code {
                // "Only the three least significant bits are used."
                0x000 => self.ec.sfc = (value & 7) as u8,
                0x001 => self.ec.dfc = (value & 7) as u8,
                0x002 => self.ec.cache.set_control(value, self.ec.caar),
                0x800 => self.set_usp(value),
                0x801 => self.ec.vbr = value,
                0x802 => self.ec.caar = value,
                0x803 => self.set_msp(value),
                0x804 => self.set_isp(value),
                _ => return self.not_executed(bus, vector::ILLEGAL_INSTRUCTION),
            }
            self.internal(special::TO_CONTROL);
        } else {
            let value = match code {
                0x000 => u32::from(self.ec.sfc),
                0x001 => u32::from(self.ec.dfc),
                0x002 => self.cacr(),
                0x800 => self.usp(),
                0x801 => self.ec.vbr,
                0x802 => self.ec.caar,
                0x803 => self.msp(),
                0x804 => self.isp(),
                _ => return self.not_executed(bus, vector::ILLEGAL_INSTRUCTION),
            };
            self.set_register(register, value);
            self.internal(special::FROM_CONTROL);
        }
        self.finish_ec020(bus);
        Ok(())
    }

    /// MOVES: moves between a register and an address in the space that the
    /// SFC (reads) or the DFC (writes) register names. An address register is
    /// loaded with the sign-extended operand; the condition codes are not
    /// affected.
    fn move_space<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, ea: Mode) -> Step {
        let extension = self.word(bus)?;
        let register = u32::from(extension >> 12);
        let address = match self.place(bus, ea, size, Table::CalculateAfterWord)? {
            Operand::Memory(address, _) => address,
            // The decoder passes memory alterable modes only.
            Operand::Data(_) | Operand::Addr(_) | Operand::Immediate(_) => return Ok(()),
        };
        if extension & 0x0800 != 0 {
            // For MOVES.x An,(An)+ and MOVES.x An,-(An) the PRM calls the
            // value stored undefined, and notes that the MC68020 stores the
            // incremented or decremented one: it is read after the address
            // has been formed.
            let space = FunctionCode::from_bits(self.ec.dfc);
            let value = self.register(register) & size.mask();
            self.write(bus, address, size.bytes(), space, value)?;
            self.internal(special::MOVES_TO_MEMORY);
        } else {
            let space = FunctionCode::from_bits(self.ec.sfc);
            let value = self.read(bus, address, size.bytes(), space)?;
            if register < 8 {
                self.set_data(register as u8, size, value);
            } else {
                self.set_register(register, sign_extend(size, value));
            }
            self.internal(special::MOVES_TO_REGISTER);
        }
        Ok(())
    }

    /// PACK: "Adjusts and packs the lower four bits of each of two bytes into a
    /// single byte": the adjustment is added to the word, and its bits 11-8 and
    /// 3-0 are the result. UNPK: the two digits of a byte go into the low
    /// halves of two bytes, then the adjustment is added. The condition codes
    /// are not affected.
    fn pack<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        unpack: bool,
        src: u8,
        dst: u8,
        memory: bool,
    ) -> Step {
        let adjustment = u32::from(self.word(bus)?);
        let mode = if memory { Mode::PreDec } else { Mode::DataReg };
        let (from, to) = if unpack {
            (Size::Byte, Size::Word)
        } else {
            (Size::Word, Size::Byte)
        };
        // The predecrement is by the two bytes or the one byte; a byte at
        // -(A7) moves it by two as always. UM20 8.2.10 has one read and one
        // write for either instruction.
        let value = self.source(bus, mode(src), from, Table::None)?;
        let result = if unpack {
            ((value & 0xF0) << 4 | value & 0x0F).wrapping_add(adjustment) & 0xFFFF
        } else {
            let sum = value.wrapping_add(adjustment);
            sum >> 4 & 0xF0 | sum & 0x0F
        };
        let operand = self.place(bus, mode(dst), to, Table::None)?;
        self.put(bus, operand, to, result)?;
        self.internal(match (memory, unpack) {
            (true, _) => extended::PACK_MEMORY,
            (false, false) => extended::PACK_REGISTER,
            (false, true) => extended::UNPK_REGISTER,
        });
        Ok(())
    }

    // ----- modules (UM20 9.7 and 9.8) ----------------------------------------------

    /// CALLM #count,<ea>: the effective address is that of a module
    /// descriptor.
    ///
    /// ```text
    /// descriptor            module stack frame
    /// +$00 opt, type,       +$00 opt, type, saved access level
    ///      access level     +$02 condition codes
    /// +$04 entry word       +$04 argument count
    /// +$08 data area        +$06 reserved
    /// +$0C stack pointer    +$08 descriptor
    ///                       +$0C saved program counter
    ///                       +$10 saved data area pointer
    ///                       +$14 saved stack pointer
    /// ```
    ///
    /// The first word at the entry address names the register for the data area
    /// pointer, in bits 15-12; execution begins at the next word.
    fn call_module<B: Bus + ?Sized>(&mut self, bus: &mut B, descriptor: Mode) -> Step {
        // The argument count is in the low byte (PRM "CALLM").
        let count = u32::from(self.word(bus)? & 0xFF);
        let (address, fc) = self.address_at(bus, descriptor, Table::FetchAfterWord)?;
        let head = self.read(bus, address, 4, fc)?;
        let option = head >> 29;
        let kind = (head >> 24) & 0x1F;
        if !matches!(option, 0 | 4) || kind > 1 {
            return self.format_error(bus);
        }
        let entry = self.read(bus, address.wrapping_add(4), 4, fc)?;
        let data_area = self.read(bus, address.wrapping_add(8), 4, fc)?;
        let caller_sp = self.a[7];
        let data = self.data_space();
        let mut saved_level = 0;
        let mut time = control::CALLM;
        if kind == 1 {
            time = control::CALLM_TYPE_1;
            // "It also verifies that the calling module has the right to read
            // from the area pointed to by the current value of the stack
            // pointer by reading from that address."
            self.read(bus, caller_sp, 1, data)?;
            let level = (head >> 16) & 0xFF;
            let Ok((level, status)) = self.change_access_level(bus, level, address, fc) else {
                return self.format_error(bus);
            };
            saved_level = level;
            match status {
                1..=3 => {}
                4..=7 => {
                    // A new stack: with option 000 the arguments are copied.
                    let sp = self.read(bus, address.wrapping_add(12), 4, fc)?;
                    self.a[7] = sp;
                    if option == 0 {
                        time = control::CALLM_STACK_COPY + 3 * count.div_ceil(4);
                        self.copy_arguments(bus, caller_sp, count)?;
                    }
                }
                _ => return self.format_error(bus),
            }
        }
        let entry_word = {
            let space = self.program_space();
            self.read(bus, entry, 2, space)?
        };
        let register = entry_word >> 12;
        let saved_data_area = self.register(register);
        // UM20 9.8.1 says that with type $00 and option 000 the stack pointer
        // is not saved. The long word is in the frame all the same (Figure
        // 9-12); it gets the value it would have, so that RTM need not care.
        self.push(bus, 4, caller_sp)?;
        self.push(bus, 4, saved_data_area)?;
        self.push(bus, 4, self.pc)?;
        self.push(bus, 4, address)?;
        self.push(bus, 4, count << 16)?;
        let first = (option << 13 | kind << 8 | saved_level) << 16;
        self.push(bus, 4, first | u32::from(self.ccr()))?;
        // "If the called module does not wish the module data area pointer to
        // be loaded into a register, the module entry word can select register
        // A7, and the loaded value will be overwritten with the correct stack
        // pointer value".
        if register != 15 {
            self.set_register(register, data_area);
        }
        self.internal(time);
        self.jump_ec020(bus, entry.wrapping_add(2))
    }

    /// Copies `count` bytes of arguments from the caller's stack to below the
    /// new stack pointer, in long words as far as they go. (UNDOCUMENTED: the
    /// order.)
    fn copy_arguments<B: Bus + ?Sized>(&mut self, bus: &mut B, from: u32, count: u32) -> Step {
        let data = self.data_space();
        self.a[7] = self.a[7].wrapping_sub(count);
        let mut done = 0;
        while done < count {
            let bytes = (count - done).min(4);
            let value = self.read(bus, from.wrapping_add(done), bytes, data)?;
            self.write(bus, self.a[7].wrapping_add(done), bytes, data, value)?;
            done += bytes;
        }
        Ok(())
    }

    /// Asks the access level hardware in CPU space, type 1, for another level
    /// (UM20 Figure 9-13): reads the current level from CAL ($00), writes the
    /// new one to IAL ($08) and the address of the descriptor to the register
    /// for its function code ($40 + 4 x FC), and reads the status ($04).
    /// Returns the old level and the status. A bus error means that there is
    /// no such hardware; CALLM then takes the format error exception.
    fn change_access_level<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        level: u32,
        descriptor: u32,
        fc: FunctionCode,
    ) -> Result<(u32, u32), BusError> {
        let old = self.cpu_space_read(bus, ACCESS_LEVEL, 1)?;
        let register = ACCESS_LEVEL | 0x40 | u32::from(fc.bits()) << 2;
        self.cpu_space_write(bus, register, 4, descriptor)?;
        self.cpu_space_write(bus, ACCESS_LEVEL | 0x08, 1, level)?;
        let status = self.cpu_space_read(bus, ACCESS_LEVEL | 0x04, 1)?;
        Ok((old, status))
    }

    /// RTM Rn: undoes CALLM. `register` gets the saved data area pointer.
    fn return_from_module<B: Bus + ?Sized>(&mut self, bus: &mut B, register: u8) -> Step {
        let sp = self.a[7];
        let fc = self.data_space();
        let head = self.read(bus, sp, 4, fc)?;
        let option = head >> 29;
        let kind = (head >> 24) & 0x1F;
        if !matches!(option, 0 | 4) || kind > 1 {
            return self.format_error(bus);
        }
        let count = self.read(bus, sp.wrapping_add(4), 2, fc)?;
        let target = self.read(bus, sp.wrapping_add(0x0C), 4, fc)?;
        let data_area = self.read(bus, sp.wrapping_add(0x10), 4, fc)?;
        let mut caller_sp = sp.wrapping_add(0x18);
        if kind == 0 {
            self.internal(control::RTM);
        } else {
            self.internal(control::RTM_TYPE_1);
            caller_sp = self.read(bus, sp.wrapping_add(0x14), 4, fc)?;
            let level = (head >> 16) & 0xFF;
            let status = self
                .cpu_space_write(bus, ACCESS_LEVEL | 0x0C, 1, level)
                .and_then(|()| self.cpu_space_read(bus, ACCESS_LEVEL | 0x04, 1));
            if !matches!(status, Ok(1..=7)) {
                return self.format_error(bus);
            }
        }
        self.set_register(u32::from(register), data_area);
        self.a[7] = caller_sp.wrapping_add(count);
        self.set_ccr(head as u8);
        self.jump_ec020(bus, target)
    }
}

/// CPU space type 1: access level control.
const ACCESS_LEVEL: u32 = 0x1_0000;

const fn logical(logic: Logic, a: u16, b: u16) -> u16 {
    match logic {
        Logic::Or => a | b,
        Logic::And => a & b,
        Logic::Eor => a ^ b,
    }
}
