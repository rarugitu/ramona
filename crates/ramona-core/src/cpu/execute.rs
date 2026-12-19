//! What each instruction does.
//!
//! The semantics and condition codes follow the instruction pages of the PRM
//! (section 4, and section 6 for the privileged instructions). The number of
//! bus cycles of each instruction follows the timing tables (see `timing`);
//! their order is the reasoned choice set out in the module documentation of
//! `cpu`.
//!
//! Where the PRM calls a condition code "undefined", it is left unchanged
//! here. That is a choice of this implementation, not documented behaviour.

use super::decode::{
    AddressOp, BinaryOp, BitNumber, BitOp, Exchange, ImmOp, Instr, Logic, Mode, ShiftCount,
    ShiftKind, Size, UnaryOp,
};
use super::ea::{Operand, sign_extend};
use super::exception::vector;
use super::timing::{self, branch, misc};
use super::{Cpu, State, Step, sr};
use crate::bus::Bus;

/// The result of an addition or subtraction, with what the condition codes
/// need.
#[derive(Clone, Copy)]
pub(super) struct Sum {
    pub(super) value: u32,
    /// A carry out of, or a borrow into, the most significant bit.
    pub(super) carry: bool,
    /// The result does not fit the operand size as a signed number.
    pub(super) overflow: bool,
}

/// `a + b + carry` in `size`.
pub(super) fn add(size: Size, a: u32, b: u32, carry: bool) -> Sum {
    let mask = size.mask();
    let (a, b) = (a & mask, b & mask);
    let wide = u64::from(a) + u64::from(b) + u64::from(carry);
    let value = wide as u32 & mask;
    let signed = signed_value(size, a) + signed_value(size, b) + i64::from(carry);
    Sum {
        value,
        carry: wide > u64::from(mask),
        overflow: signed != signed_value(size, value),
    }
}

/// `a - b - borrow` in `size`.
pub(super) fn sub(size: Size, a: u32, b: u32, borrow: bool) -> Sum {
    let mask = size.mask();
    let (a, b) = (a & mask, b & mask);
    let take = u64::from(b) + u64::from(borrow);
    let value = (u64::from(a).wrapping_sub(take)) as u32 & mask;
    let signed = signed_value(size, a) - signed_value(size, b) - i64::from(borrow);
    Sum {
        value,
        carry: take > u64::from(a),
        overflow: signed != signed_value(size, value),
    }
}

/// An operand of `size` as a signed number.
pub(super) fn signed_value(size: Size, value: u32) -> i64 {
    i64::from(sign_extend(size, value) as i32)
}

/// Adds two packed decimal bytes and a carry: the result byte and the
/// decimal carry (PRM "ABCD": "The addition is performed using binary-coded
/// decimal arithmetic").
///
/// The result is defined for valid decimal digits only. For other digits
/// this routine gives whatever the same correction steps produce; the
/// manuals say nothing about them.
pub(super) fn bcd_add(a: u8, b: u8, carry: bool) -> (u8, bool) {
    let mut sum = u32::from(a) + u32::from(b) + u32::from(carry);
    // A low digit above nine carries into the high digit.
    if u32::from(a & 0x0F) + u32::from(b & 0x0F) + u32::from(carry) > 9 {
        sum += 0x06;
    }
    // A high digit above nine is the decimal carry.
    let carry_out = sum > 0x99;
    if carry_out {
        sum += 0x60;
    }
    (sum as u8, carry_out)
}

/// Subtracts a packed decimal byte and a borrow from another: the result
/// byte and the decimal borrow (PRM "SBCD"). The remark on [`bcd_add`]
/// about invalid digits applies.
pub(super) fn bcd_sub(a: u8, b: u8, borrow: bool) -> (u8, bool) {
    let mut difference = i32::from(a) - i32::from(b) - i32::from(borrow);
    // For valid digits the decimal result is negative exactly when the
    // binary one is.
    let borrow_out = difference < 0;
    // A low digit below zero borrows from the high digit.
    if i32::from(a & 0x0F) - i32::from(b & 0x0F) - i32::from(borrow) < 0 {
        difference -= 0x06;
    }
    if borrow_out {
        difference -= 0x60;
    }
    (difference as u8, borrow_out)
}

/// The result of a shift or rotate.
pub(super) struct Shifted {
    pub(super) value: u32,
    pub(super) carry: bool,
    pub(super) overflow: bool,
    /// The new X bit, or `None` where X is not affected.
    pub(super) extend: Option<bool>,
}

/// Shifts or rotates `value` by `count` bits (0 to 63).
///
/// PRM "ASL, ASR", "LSL, LSR", "ROL, ROR", "ROXL, ROXR".
pub(super) fn shift(
    kind: ShiftKind,
    left: bool,
    size: Size,
    value: u32,
    count: u32,
    x: bool,
) -> Shifted {
    let bits = size.bits();
    let top = bits - 1;
    let mask = u64::from(size.mask());
    let v = u64::from(value) & mask;
    if count == 0 {
        // "X — ... unaffected for a shift count of zero", "C — ... cleared
        // for a shift count of zero"; for ROXL and ROXR, "when the rotate
        // count is zero, [C is] set to the value of the extend bit". V is
        // cleared (PRM Table 3-18, "ASL (r = 0)").
        let carry = kind == ShiftKind::RotateExtend && x;
        return Shifted {
            value: v as u32,
            carry,
            overflow: false,
            extend: None,
        };
    }
    match kind {
        ShiftKind::Arithmetic | ShiftKind::Logical if left => {
            // "Bits shifted out of the high-order bit go to both the carry
            // and the extend bits; zeros are shifted into the low-order bit."
            let result = if count < bits { (v << count) & mask } else { 0 };
            // The last bit shifted out is bit (bits - count) of the operand,
            // and a zero once more than `bits` positions are shifted.
            let carry = count <= bits && (v >> (bits - count)) & 1 != 0;
            // ASL: "V — Set if the most significant bit is changed at any
            // time during the shift operation". The bits that pass through
            // the top position are the top (count + 1) bits of the operand,
            // then zeros: the top bit changes unless they are all alike.
            let overflow = kind == ShiftKind::Arithmetic
                && if count < bits {
                    let passing = v >> (top - count);
                    passing != 0 && passing != (1 << (count + 1)) - 1
                } else {
                    v != 0
                };
            Shifted {
                value: result as u32,
                carry,
                overflow,
                extend: Some(carry),
            }
        }
        ShiftKind::Arithmetic => {
            // "the sign bit (MSB) is shifted into the high-order bit."
            let sign = (v >> top) & 1 != 0;
            let fill = if sign { mask } else { 0 };
            let result = if count < bits {
                ((v >> count) | (fill << (bits - count))) & mask
            } else {
                fill
            };
            let carry = if count <= bits {
                (v >> (count - 1)) & 1 != 0
            } else {
                sign
            };
            Shifted {
                value: result as u32,
                carry,
                overflow: false,
                extend: Some(carry),
            }
        }
        ShiftKind::Logical => {
            let result = if count < bits { v >> count } else { 0 };
            let carry = count <= bits && (v >> (count - 1)) & 1 != 0;
            Shifted {
                value: result as u32,
                carry,
                overflow: false,
                extend: Some(carry),
            }
        }
        ShiftKind::Rotate => {
            // "X — Not affected", "C — Set according to the last bit rotated
            // out of the operand": after a left rotate that bit is bit 0 of
            // the result, after a right rotate the top bit.
            let n = count % bits;
            let result = if n == 0 {
                v
            } else if left {
                ((v << n) | (v >> (bits - n))) & mask
            } else {
                ((v >> n) | (v << (bits - n))) & mask
            };
            let carry = if left {
                result & 1 != 0
            } else {
                (result >> top) & 1 != 0
            };
            Shifted {
                value: result as u32,
                carry,
                overflow: false,
                extend: None,
            }
        }
        ShiftKind::RotateExtend => {
            // "The extend bit is included in the rotation": a rotate of
            // (bits + 1) bits, X above the operand.
            let width = bits + 1;
            let wide_mask = (1u64 << width) - 1;
            let wide = v | (u64::from(x) << bits);
            let n = count % width;
            let result = if n == 0 {
                wide
            } else if left {
                ((wide << n) | (wide >> (width - n))) & wide_mask
            } else {
                ((wide >> n) | (wide << (width - n))) & wide_mask
            };
            let carry = (result >> bits) & 1 != 0;
            Shifted {
                value: (result & mask) as u32,
                carry,
                overflow: false,
                extend: Some(carry),
            }
        }
    }
}

impl Cpu {
    // ----- condition codes ----------------------------------------------

    pub(super) const fn flag(&self, flag: u16) -> bool {
        self.sr & flag != 0
    }

    pub(super) const fn set_flag(&mut self, flag: u16, on: bool) {
        if on {
            self.sr |= flag;
        } else {
            self.sr &= !flag;
        }
    }

    /// N and Z from a result.
    pub(super) const fn set_nz(&mut self, size: Size, value: u32) {
        self.set_flag(sr::N, value & size.msb() != 0);
        self.set_flag(sr::Z, value & size.mask() == 0);
    }

    /// The codes of MOVE, AND, OR, EOR, NOT, TST and the like (PRM Table
    /// 3-18): N and Z from the result, V and C cleared, X not affected.
    pub(super) const fn set_logic_flags(&mut self, size: Size, value: u32) {
        self.set_nz(size, value);
        self.set_flag(sr::V | sr::C, false);
    }

    /// The codes of ADD, SUB and NEG: all five, X the same as C.
    pub(super) const fn set_arithmetic_flags(&mut self, size: Size, sum: Sum) {
        self.set_compare_flags(size, sum);
        self.set_flag(sr::X, sum.carry);
    }

    /// The codes of CMP: as for SUB, X not affected.
    pub(super) const fn set_compare_flags(&mut self, size: Size, sum: Sum) {
        self.set_nz(size, sum.value);
        self.set_flag(sr::V, sum.overflow);
        self.set_flag(sr::C, sum.carry);
    }

    /// The codes of ADDX, SUBX and NEGX: as for ADD and SUB, but "Z —
    /// Cleared if the result is nonzero; unchanged otherwise".
    pub(super) const fn set_extended_flags(&mut self, size: Size, sum: Sum) {
        self.set_flag(sr::N, sum.value & size.msb() != 0);
        if sum.value != 0 {
            self.set_flag(sr::Z, false);
        }
        self.set_flag(sr::V, sum.overflow);
        self.set_flag(sr::C | sr::X, sum.carry);
    }

    /// The codes of ABCD, SBCD and NBCD: C and X from the decimal carry,
    /// "Z — Cleared if the result is nonzero; unchanged otherwise", N and V
    /// undefined (left unchanged).
    pub(super) const fn set_decimal_flags(&mut self, result: u8, carry: bool) {
        if result != 0 {
            self.set_flag(sr::Z, false);
        }
        self.set_flag(sr::C | sr::X, carry);
    }

    /// A conditional test (PRM Table 3-19). The overbars of the table are
    /// lost in the OCR text; each test is restored from the name of its
    /// condition and from being the complement of its neighbour (the
    /// encodings come in pairs that differ in bit 0).
    #[must_use]
    pub(crate) const fn condition(&self, code: u8) -> bool {
        let (n, z, v, c) = (
            self.flag(sr::N),
            self.flag(sr::Z),
            self.flag(sr::V),
            self.flag(sr::C),
        );
        let test = match (code >> 1) & 7 {
            0 => true,         // T / F
            1 => !c && !z,     // HI / LS
            2 => !c,           // CC / CS
            3 => !z,           // NE / EQ
            4 => !v,           // VC / VS
            5 => !n,           // PL / MI
            6 => n == v,       // GE / LT
            _ => !z && n == v, // GT / LE
        };
        test != (code & 1 != 0)
    }

    // ----- registers ----------------------------------------------------

    /// Register 0-7 is D0-D7, 8-15 is A0-A7 (the order of MOVEM).
    pub(super) const fn register(&self, index: u32) -> u32 {
        if index < 8 {
            self.d[index as usize]
        } else {
            self.a[(index & 7) as usize]
        }
    }

    pub(super) const fn set_register(&mut self, index: u32, value: u32) {
        if index < 8 {
            self.d[index as usize] = value;
        } else {
            self.a[(index & 7) as usize] = value;
        }
    }

    // ----- execution ----------------------------------------------------

    /// Executes one instruction. `self.ir` is its operation word and
    /// `self.irc` the word after it.
    pub(crate) fn execute<B: Bus + ?Sized>(&mut self, bus: &mut B, instr: Instr) -> Step {
        // The operation word is in use; the program counter moves on to the
        // word after it.
        self.pc = self.pc.wrapping_add(2);
        match instr {
            // Never reached: `step` takes these exceptions without executing.
            Instr::Illegal | Instr::LineA | Instr::LineF => Ok(()),

            Instr::LogicToCcr(logic) => self.logic_to_ccr(bus, logic),
            Instr::LogicToSr(logic) => self.logic_to_sr(bus, logic),
            Instr::Immediate { op, size, dst } => self.immediate_op(bus, op, size, dst),
            Instr::Bit { op, number, dst } => self.bit(bus, op, number, dst),
            Instr::Movep {
                size,
                to_memory,
                data,
                address,
            } => self.movep(bus, size, to_memory, data, address),
            Instr::Move { size, src, dst } => self.move_(bus, size, src, dst),
            Instr::Movea { size, src, dst } => self.movea(bus, size, src, dst),
            Instr::MoveFromSr { dst } => self.move_from_sr(bus, dst),
            Instr::MoveToCcr { src } => self.move_to_ccr(bus, src),
            Instr::MoveToSr { src } => self.move_to_sr(bus, src),
            Instr::Unary { op, size, dst } => self.unary(bus, op, size, dst),
            Instr::Tst { size, dst } => self.tst(bus, size, dst),
            Instr::Nbcd { dst } => self.nbcd(bus, dst),
            Instr::Tas { dst } => self.tas(bus, dst),
            Instr::Swap { reg } => self.swap(bus, reg),
            Instr::Ext { size, reg } => self.ext(bus, size, reg),
            Instr::Pea { src } => self.pea(bus, src),
            Instr::Lea { src, dst } => self.lea(bus, src, dst),
            Instr::Movem {
                size,
                to_memory,
                ea,
            } => self.movem(bus, size, to_memory, ea),
            Instr::Chk { src, reg } => self.chk(bus, src, reg),
            Instr::Trap { vector } => {
                // PRM "TRAP": "The instruction adds the immediate operand
                // (vector) of the instruction to 32 to obtain the vector
                // number."
                self.group_2(bus, vector::TRAP_BASE + vector, timing::exception::TRAP)
            }
            Instr::Link { reg } => self.link(bus, reg),
            Instr::Unlk { reg } => self.unlk(bus, reg),
            Instr::MoveUsp { reg, to_usp } => {
                // Privileged, so the user stack pointer is the inactive one.
                if to_usp {
                    self.inactive_sp = self.a[reg as usize];
                } else {
                    self.a[reg as usize] = self.inactive_sp;
                }
                self.idle(bus, misc::MOVE_USP);
                self.finish(bus)
            }
            Instr::Reset => {
                // PRM "RESET": "The processor state, other than the program
                // counter, is unaffected, and execution continues with the
                // next instruction."
                bus.reset_devices();
                self.idle(bus, misc::RESET);
                self.finish(bus)
            }
            Instr::Nop => {
                self.idle(bus, misc::NOP);
                self.finish(bus)
            }
            Instr::Stop => {
                // PRM "STOP": "Moves the immediate operand into the status
                // register (both user and supervisor portions), advances the
                // program counter to point to the next instruction, and
                // stops the fetching and executing of instructions." The
                // table has no read at all for it: STOP 4(0/0).
                let status = self.extension_without_fetch();
                self.set_sr(status);
                self.state = State::Stopped;
                self.idle(bus, misc::STOP);
                Ok(())
            }
            Instr::Rte => {
                // PRM "RTE": "(SP) -> SR; SP + 2 -> SP; (SP) -> PC; SP + 4
                // -> SP". The MC68000 frame has no format word.
                let status = self.pop_16(bus)?;
                let target = self.pop_32(bus)?;
                self.set_sr(status);
                self.idle(bus, misc::RTE);
                self.jump(bus, target)
            }
            Instr::Rts => {
                let target = self.pop_32(bus)?;
                self.idle(bus, misc::RTS);
                self.jump(bus, target)
            }
            Instr::Trapv => {
                if self.flag(sr::V) {
                    // UM Table 8-14 has five reads for this exception,
                    // 34(5/3), one more than the vector and the handler's
                    // first two words need. The manuals do not say what
                    // the fifth is. TRAPV fetches one word when it does not
                    // trap (4(1/0)), so that fetch, made before the trap is
                    // taken, is the reasoned choice here.
                    let fc = self.program_space();
                    self.undocumented_read(bus, self.pc.wrapping_add(2), fc);
                    self.group_2(bus, vector::TRAPV, timing::exception::TRAPV)
                } else {
                    self.idle(bus, misc::TRAPV);
                    self.finish(bus)
                }
            }
            Instr::Rtr => {
                // PRM "RTR": "The supervisor portion of the status register
                // is unaffected."
                let codes = self.pop_16(bus)?;
                let target = self.pop_32(bus)?;
                self.set_ccr(codes as u8);
                self.idle(bus, misc::RTR);
                self.jump(bus, target)
            }
            Instr::Jsr { dst } => {
                let target = self.jump_target(bus, dst, false)?;
                self.idle(bus, timing::jsr(dst));
                // PRM "JSR": "Pushes the long-word address of the
                // instruction immediately following the JSR instruction".
                self.push_32(bus, self.pc)?;
                self.jump(bus, target)
            }
            Instr::Jmp { dst } => {
                let target = self.jump_target(bus, dst, true)?;
                self.idle(bus, timing::jmp(dst));
                self.jump(bus, target)
            }
            Instr::Quick {
                subtract,
                data,
                size,
                dst,
            } => self.quick(bus, subtract, data, size, dst),
            Instr::Scc { condition, dst } => self.scc(bus, condition, dst),
            Instr::Dbcc { condition, reg } => self.dbcc(bus, condition, reg),
            Instr::Bra { displacement } => self.branch(bus, displacement, true, false),
            Instr::Bsr { displacement } => self.branch(bus, displacement, true, true),
            Instr::Bcc {
                condition,
                displacement,
            } => {
                let taken = self.condition(condition);
                self.branch(bus, displacement, taken, false)
            }
            Instr::Moveq { data, reg } => {
                // PRM "MOVEQ": "The data in an 8-bit field within the
                // operation word is sign-extended to a long operand".
                let value = data as u32;
                self.d[reg as usize] = value;
                self.set_logic_flags(Size::Long, value);
                self.idle(bus, misc::MOVEQ);
                self.finish(bus)
            }
            Instr::Binary {
                op,
                size,
                reg,
                ea,
                to_ea,
            } => self.binary(bus, op, size, reg, ea, to_ea),
            Instr::Address { op, size, src, reg } => self.address(bus, op, size, src, reg),
            Instr::Extended {
                subtract,
                size,
                src,
                dst,
                memory,
            } => self.extended(bus, subtract, size, src, dst, memory),
            Instr::Bcd {
                subtract,
                src,
                dst,
                memory,
            } => self.bcd(bus, subtract, src, dst, memory),
            Instr::Cmpm { size, src, dst } => self.cmpm(bus, size, src, dst),
            Instr::Mul { signed, src, reg } => self.mul(bus, signed, src, reg),
            Instr::Div { signed, src, reg } => self.div(bus, signed, src, reg),
            Instr::Exg { kind, rx, ry } => {
                let (x, y) = (rx as usize, ry as usize);
                match kind {
                    Exchange::DataData => self.d.swap(x, y),
                    Exchange::AddrAddr => self.a.swap(x, y),
                    // "If the exchange is between data and address
                    // registers, [Rx] always specifies the data register."
                    Exchange::DataAddr => std::mem::swap(&mut self.d[x], &mut self.a[y]),
                }
                self.idle(bus, misc::EXG);
                self.finish(bus)
            }
            Instr::ShiftReg {
                kind,
                left,
                size,
                count,
                reg,
            } => {
                // "the value in the data register specified in instruction
                // modulo 64".
                let count = match count {
                    ShiftCount::Immediate(n) => u32::from(n),
                    ShiftCount::Register(r) => self.d[r as usize] % 64,
                };
                let shifted = shift(
                    kind,
                    left,
                    size,
                    self.d[reg as usize],
                    count,
                    self.flag(sr::X),
                );
                self.set_data(reg, size, shifted.value);
                self.set_shift_flags(size, &shifted);
                self.idle(bus, timing::shift_register(size, count));
                self.finish(bus)
            }
            Instr::ShiftMem { kind, left, dst } => {
                // "An operand in memory can be shifted one bit only, and the
                // operand size is restricted to a word."
                let operand = self.operand(bus, dst, Size::Word)?;
                let value = self.load(bus, operand, Size::Word)?;
                let shifted = shift(kind, left, Size::Word, value, 1, self.flag(sr::X));
                self.store(bus, operand, Size::Word, shifted.value)?;
                self.set_shift_flags(Size::Word, &shifted);
                self.idle(bus, timing::shift_memory());
                self.finish(bus)
            }
        }
    }

    pub(super) const fn set_shift_flags(&mut self, size: Size, shifted: &Shifted) {
        self.set_nz(size, shifted.value);
        self.set_flag(sr::V, shifted.overflow);
        self.set_flag(sr::C, shifted.carry);
        if let Some(extend) = shifted.extend {
            self.set_flag(sr::X, extend);
        }
    }

    /// ORI, ANDI, EORI to CCR: the "8-bit byte data" is the low byte of the
    /// word after the operation word.
    fn logic_to_ccr<B: Bus + ?Sized>(&mut self, bus: &mut B, logic: Logic) -> Step {
        let data = self.extension(bus)? as u8;
        let codes = match logic {
            Logic::Or => self.ccr() | data,
            Logic::And => self.ccr() & data,
            Logic::Eor => self.ccr() ^ data,
        };
        self.set_ccr(codes);
        self.idle(bus, misc::LOGIC_TO_STATUS);
        self.finish_with_new_status(bus)
    }

    /// ORI, ANDI, EORI to SR.
    fn logic_to_sr<B: Bus + ?Sized>(&mut self, bus: &mut B, logic: Logic) -> Step {
        let data = self.extension(bus)?;
        let status = match logic {
            Logic::Or => self.sr | data,
            Logic::And => self.sr & data,
            Logic::Eor => self.sr ^ data,
        };
        self.set_sr(status);
        self.idle(bus, misc::LOGIC_TO_STATUS);
        self.finish_with_new_status(bus)
    }

    /// ORI, ANDI, SUBI, ADDI, EORI, CMPI. The immediate data comes right
    /// after the operation word, before the extension words of the
    /// destination.
    fn immediate_op<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: ImmOp,
        size: Size,
        dst: Mode,
    ) -> Step {
        let source = self.immediate(bus, size)?;
        let operand = self.operand(bus, dst, size)?;
        let value = self.load(bus, operand, size)?;
        let result = match op {
            ImmOp::Ori => Some(value | source),
            ImmOp::Andi => Some(value & source),
            ImmOp::Eori => Some(value ^ source),
            ImmOp::Addi => {
                let sum = add(size, value, source, false);
                self.set_arithmetic_flags(size, sum);
                self.store(bus, operand, size, sum.value)?;
                None
            }
            ImmOp::Subi => {
                let sum = sub(size, value, source, false);
                self.set_arithmetic_flags(size, sum);
                self.store(bus, operand, size, sum.value)?;
                None
            }
            ImmOp::Cmpi => {
                let sum = sub(size, value, source, false);
                self.set_compare_flags(size, sum);
                None
            }
        };
        if let Some(result) = result {
            self.store(bus, operand, size, result)?;
            self.set_logic_flags(size, result);
        }
        self.idle(bus, timing::immediate(op, size, dst));
        self.finish(bus)
    }

    /// BTST, BCHG, BCLR, BSET.
    ///
    /// "When a data register is the destination, any of the 32 bits can be
    /// specified by a modulo 32-bit number. When a memory location is the
    /// destination, the operation is a byte operation, and the bit number is
    /// modulo 8." "Z — Set if the bit tested is zero; cleared otherwise."
    fn bit<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: BitOp,
        number: BitNumber,
        dst: Mode,
    ) -> Step {
        let is_static = number == BitNumber::Immediate;
        let number = match number {
            BitNumber::Immediate => u32::from(self.extension(bus)?),
            BitNumber::Register(reg) => self.d[reg as usize],
        };
        let size = if matches!(dst, Mode::DataReg(_)) {
            Size::Long
        } else {
            Size::Byte
        };
        let operand = self.operand(bus, dst, size)?;
        let value = self.load(bus, operand, size)?;
        let bit = 1u32 << (number % size.bits());
        self.set_flag(sr::Z, value & bit == 0);
        let result = match op {
            BitOp::Btst => None,
            BitOp::Bchg => Some(value ^ bit),
            BitOp::Bclr => Some(value & !bit),
            BitOp::Bset => Some(value | bit),
        };
        if let Some(result) = result {
            self.store(bus, operand, size, result)?;
        }
        self.idle(bus, timing::bit(op, is_static, dst));
        self.finish(bus)
    }

    /// MOVEP: "Moves data between a data register and alternate bytes within
    /// the address space starting at the location specified and incrementing
    /// by two. The high-order byte of the data register is transferred
    /// first, and the low-order byte is transferred last."
    fn movep<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        to_memory: bool,
        data: u8,
        address: u8,
    ) -> Step {
        let displacement = self.extension(bus)? as i16 as u32;
        let mut at = self.a[address as usize].wrapping_add(displacement);
        let fc = self.data_space();
        let count = size.bytes();
        if to_memory {
            let value = self.d[data as usize];
            for index in (0..count).rev() {
                self.write_8(bus, at, fc, (value >> (8 * index)) as u8)?;
                at = at.wrapping_add(2);
            }
        } else {
            let mut value = 0;
            for _ in 0..count {
                value = value << 8 | u32::from(self.read_8(bus, at, fc)?);
                at = at.wrapping_add(2);
            }
            self.set_data(data, size, value);
        }
        self.idle(bus, misc::MOVEP);
        self.finish(bus)
    }

    /// MOVE: N and Z from the data, V and C cleared.
    fn move_<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, src: Mode, dst: Mode) -> Step {
        let source = self.operand(bus, src, size)?;
        let value = self.load(bus, source, size)?;
        self.idle(bus, timing::move_destination(dst));
        let destination = self.locate(bus, dst, size)?;
        self.store(bus, destination, size, value)?;
        self.set_logic_flags(size, value);
        self.finish(bus)
    }

    /// MOVEA: "Word-size source operands are sign-extended to 32-bit
    /// quantities"; the condition codes are not affected.
    fn movea<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, src: Mode, dst: u8) -> Step {
        let source = self.operand(bus, src, size)?;
        let value = self.load(bus, source, size)?;
        self.a[dst as usize] = sign_extend(size, value);
        self.finish(bus)
    }

    /// MOVE from SR. To memory the tables count a read of the destination
    /// before the write (8(1/1) plus the effective address calculation,
    /// which includes the operand read).
    fn move_from_sr<B: Bus + ?Sized>(&mut self, bus: &mut B, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, Size::Word)?;
        if dst.is_register() {
            self.idle(bus, misc::MOVE_FROM_SR_REGISTER);
        } else {
            self.load(bus, operand, Size::Word)?;
            self.idle(bus, misc::MOVE_FROM_SR_MEMORY);
        }
        self.store(bus, operand, Size::Word, u32::from(self.sr))?;
        self.finish(bus)
    }

    /// MOVE to CCR: "Moves the low-order byte of the source operand to the
    /// condition code register. The upper byte of the source operand is
    /// ignored".
    fn move_to_ccr<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode) -> Step {
        let source = self.operand(bus, src, Size::Word)?;
        let value = self.load(bus, source, Size::Word)?;
        self.set_ccr(value as u8);
        self.idle(bus, misc::MOVE_TO_STATUS);
        self.finish_with_new_status(bus)
    }

    /// MOVE to SR.
    fn move_to_sr<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode) -> Step {
        let source = self.operand(bus, src, Size::Word)?;
        let value = self.load(bus, source, Size::Word)?;
        self.set_sr(value as u16);
        self.idle(bus, misc::MOVE_TO_STATUS);
        self.finish_with_new_status(bus)
    }

    /// NEGX, CLR, NEG, NOT.
    fn unary<B: Bus + ?Sized>(&mut self, bus: &mut B, op: UnaryOp, size: Size, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, size)?;
        // CLR reads its operand as well: see `timing::unary`.
        let value = self.load(bus, operand, size)?;
        let result = match op {
            UnaryOp::Clr => {
                // "N — Always cleared. Z — Always set. V — Always cleared.
                // C — Always cleared."
                self.set_logic_flags(size, 0);
                0
            }
            UnaryOp::Not => {
                let result = !value & size.mask();
                self.set_logic_flags(size, result);
                result
            }
            UnaryOp::Neg => {
                // "Subtracts the destination operand from zero".
                let sum = sub(size, 0, value, false);
                self.set_arithmetic_flags(size, sum);
                sum.value
            }
            UnaryOp::Negx => {
                // "Subtracts the destination operand and the extend bit
                // from zero."
                let sum = sub(size, 0, value, self.flag(sr::X));
                self.set_extended_flags(size, sum);
                sum.value
            }
        };
        self.store(bus, operand, size, result)?;
        self.idle(bus, timing::unary(op, size, dst));
        self.finish(bus)
    }

    fn tst<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, size)?;
        let value = self.load(bus, operand, size)?;
        self.set_logic_flags(size, value);
        self.idle(bus, timing::tst());
        self.finish(bus)
    }

    /// NBCD: "Subtracts the destination operand and the extend bit from
    /// zero. The operation is performed using binary-coded decimal
    /// arithmetic."
    fn nbcd<B: Bus + ?Sized>(&mut self, bus: &mut B, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, Size::Byte)?;
        let value = self.load(bus, operand, Size::Byte)? as u8;
        let (result, borrow) = bcd_sub(0, value, self.flag(sr::X));
        self.store(bus, operand, Size::Byte, u32::from(result))?;
        self.set_decimal_flags(result, borrow);
        self.idle(bus, timing::nbcd(dst));
        self.finish(bus)
    }

    /// TAS: "tests the current value of the operand and sets the N and Z
    /// condition bits appropriately. TAS also sets the high-order bit of the
    /// operand." On the bus the read and the write are one indivisible
    /// read-modify-write cycle (UM 5.1.3); here they are a read call and a
    /// write call with nothing between them.
    fn tas<B: Bus + ?Sized>(&mut self, bus: &mut B, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, Size::Byte)?;
        let value = self.load(bus, operand, Size::Byte)?;
        self.set_logic_flags(Size::Byte, value);
        self.idle(bus, timing::tas(dst));
        self.store(bus, operand, Size::Byte, value | 0x80)?;
        self.finish(bus)
    }

    /// SWAP: "Exchange the 16-bit words (halves) of a data register"; N and
    /// Z from the 32-bit result.
    fn swap<B: Bus + ?Sized>(&mut self, bus: &mut B, reg: u8) -> Step {
        let result = self.d[reg as usize].rotate_left(16);
        self.d[reg as usize] = result;
        self.set_logic_flags(Size::Long, result);
        self.idle(bus, misc::SWAP);
        self.finish(bus)
    }

    /// EXT: byte to word (`size` word) or word to long (`size` long).
    fn ext<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, reg: u8) -> Step {
        let value = self.d[reg as usize];
        let result = match size {
            Size::Long => sign_extend(Size::Word, value),
            _ => sign_extend(Size::Byte, value),
        };
        self.set_data(reg, size, result);
        self.set_logic_flags(size, result);
        self.idle(bus, misc::EXT);
        self.finish(bus)
    }

    /// PEA: "Computes the effective address and pushes it onto the stack."
    fn pea<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode) -> Step {
        let (address, _) = self.address_of(bus, src)?;
        self.idle(bus, timing::pea(src));
        self.push_32(bus, address)?;
        self.finish(bus)
    }

    /// LEA: "Loads the effective address into the specified address
    /// register. All 32 bits of the address register are affected".
    fn lea<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode, dst: u8) -> Step {
        let (address, _) = self.address_of(bus, src)?;
        self.idle(bus, timing::lea(src));
        self.a[dst as usize] = address;
        self.finish(bus)
    }

    /// MOVEM (PRM "MOVEM"). The register list mask is the word after the
    /// operation word.
    fn movem<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        to_memory: bool,
        ea: Mode,
    ) -> Step {
        let mask = self.extension(bus)?;
        self.idle(bus, timing::movem(ea));
        let length = size.bytes();
        let selected = |bit: u32| mask & (1 << bit) != 0;

        if let (true, Mode::PreDec(reg)) = (to_memory, ea) {
            // "The registers are stored starting at the specified address
            // minus the operand length (2 or 4), and the address is
            // decremented by the operand length following each transfer.
            // The order of storing is from A7 to A0, then from D7 to D0."
            // The mask is reversed for this mode: bit 0 is A7, bit 15 is D0.
            //
            // "The MC68000 and MC68010 write the initial register value
            // (not decremented)" where the address register is itself in
            // the list: the register is updated only after the last
            // transfer.
            let fc = self.data_space();
            let mut address = self.a[reg as usize];
            for bit in (0..16).filter(|&bit| selected(bit)) {
                let value = self.register(15 - bit);
                address = address.wrapping_sub(length);
                self.store(bus, Operand::Memory(address, fc), size, value)?;
            }
            self.a[reg as usize] = address;
        } else if to_memory {
            // "the registers are transferred starting at the specified
            // address, and the address is incremented by the operand length
            // (2 or 4) following each transfer. The order of the registers
            // is from D0 to D7, then from A0 to A7."
            let (mut address, fc) = self.address_of(bus, ea)?;
            for bit in (0..16).filter(|&bit| selected(bit)) {
                let value = self.register(bit);
                self.store(bus, Operand::Memory(address, fc), size, value)?;
                address = address.wrapping_add(length);
            }
        } else {
            let (mut address, fc) = match ea {
                Mode::PostInc(reg) => (self.a[reg as usize], self.data_space()),
                _ => self.address_of(bus, ea)?,
            };
            for bit in (0..16).filter(|&bit| selected(bit)) {
                // "In the case of a word transfer to either address or data
                // registers, each word is sign-extended to 32 bits".
                let value = self.load(bus, Operand::Memory(address, fc), size)?;
                self.set_register(bit, sign_extend(size, value));
                address = address.wrapping_add(length);
            }
            // The tables count one read more than the transfers need (word:
            // (3+n/0) for (An), of which one is the mask's replacement and
            // one the next instruction's fetch). The manuals do not say what
            // is read; a word at the address after the last transfer is the
            // reasoned choice here.
            self.undocumented_read(bus, address, fc);
            if let Mode::PostInc(reg) = ea {
                // "the incremented address register contains the address of
                // the last operand loaded plus the operand length. If the
                // addressing register is also loaded from memory, the memory
                // value is ignored and the register is written with the
                // postincremented effective address."
                self.a[reg as usize] = address;
            }
        }
        self.finish(bus)
    }

    /// CHK: "If the register value is less than zero or greater than the
    /// upper bound, a CHK instruction exception (vector number 6) occurs."
    /// "N — Set if Dn < 0; cleared if Dn > effective address operand;
    /// undefined otherwise." Z, V and C are undefined (left unchanged).
    fn chk<B: Bus + ?Sized>(&mut self, bus: &mut B, src: Mode, reg: u8) -> Step {
        let source = self.operand(bus, src, Size::Word)?;
        let bound = self.load(bus, source, Size::Word)? as u16 as i16;
        let value = self.d[reg as usize] as u16 as i16;
        if value < 0 || value > bound {
            self.set_flag(sr::N, value < 0);
            return self.group_2(bus, vector::CHK, timing::exception::CHK);
        }
        self.idle(bus, misc::CHK);
        self.finish(bus)
    }

    /// LINK: "SP - 4 -> SP; An -> (SP); SP -> An; SP + dn -> SP", in that
    /// order, so that LINK A7 stacks the decremented stack pointer.
    fn link<B: Bus + ?Sized>(&mut self, bus: &mut B, reg: u8) -> Step {
        let displacement = self.extension(bus)? as i16 as u32;
        let fc = self.data_space();
        self.a[7] = self.a[7].wrapping_sub(4);
        self.write_32(bus, self.a[7], fc, self.a[reg as usize])?;
        self.a[reg as usize] = self.a[7];
        self.a[7] = self.a[7].wrapping_add(displacement);
        self.idle(bus, misc::LINK);
        self.finish(bus)
    }

    /// UNLK: "An -> SP; (SP) -> An; SP + 4 -> SP", in that order.
    fn unlk<B: Bus + ?Sized>(&mut self, bus: &mut B, reg: u8) -> Step {
        let fc = self.data_space();
        self.a[7] = self.a[reg as usize];
        let value = self.read_32(bus, self.a[7], fc)?;
        self.a[reg as usize] = value;
        self.a[7] = self.a[7].wrapping_add(4);
        self.idle(bus, misc::UNLK);
        self.finish(bus)
    }

    /// The target address of JMP and JSR.
    ///
    /// The last extension word is used without a replacement fetch: the
    /// tables have no read for it (JMP (d16,An) is 10(2/0), the two reads
    /// being the fetches at the target). JMP with an index is the exception,
    /// at 14(3/0) against 22(2/2) for JSR: there the word after the
    /// extension word is fetched as for any other extension word
    /// (`fetch_after_index`), which is the only way the two rows can both be
    /// as printed.
    fn jump_target<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: Mode,
        fetch_after_index: bool,
    ) -> Step<u32> {
        Ok(match mode {
            Mode::Indirect(reg) => self.a[reg as usize],
            Mode::Disp(reg) => {
                let displacement = self.extension_without_fetch() as i16 as u32;
                self.a[reg as usize].wrapping_add(displacement)
            }
            Mode::Index(reg) => {
                let extension = self.index_extension(bus, fetch_after_index)?;
                self.a[reg as usize].wrapping_add(self.index(extension))
            }
            Mode::AbsShort => self.extension_without_fetch() as i16 as u32,
            Mode::AbsLong => {
                let high = self.extension(bus)?;
                let low = self.extension_without_fetch();
                u32::from(high) << 16 | u32::from(low)
            }
            Mode::PcDisp => {
                let base = self.pc;
                let displacement = self.extension_without_fetch() as i16 as u32;
                base.wrapping_add(displacement)
            }
            Mode::PcIndex => {
                let base = self.pc;
                let extension = self.index_extension(bus, fetch_after_index)?;
                base.wrapping_add(self.index(extension))
            }
            // The decoder passes control modes only.
            Mode::DataReg(_)
            | Mode::AddrReg(_)
            | Mode::PostInc(_)
            | Mode::PreDec(_)
            | Mode::Immediate => 0,
        })
    }

    fn index_extension<B: Bus + ?Sized>(&mut self, bus: &mut B, fetch: bool) -> Step<u16> {
        if fetch {
            self.extension(bus)
        } else {
            Ok(self.extension_without_fetch())
        }
    }

    /// ADDQ and SUBQ. "When adding to address registers, the condition
    /// codes are not altered, and the entire destination address register is
    /// used regardless of the operation size."
    fn quick<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        subtract: bool,
        data: u8,
        size: Size,
        dst: Mode,
    ) -> Step {
        let data = u32::from(data);
        let operand = self.operand(bus, dst, size)?;
        if let Operand::Addr(reg) = operand {
            let value = self.a[reg as usize];
            self.a[reg as usize] = if subtract {
                value.wrapping_sub(data)
            } else {
                value.wrapping_add(data)
            };
        } else {
            let value = self.load(bus, operand, size)?;
            let sum = if subtract {
                sub(size, value, data, false)
            } else {
                add(size, value, data, false)
            };
            self.store(bus, operand, size, sum.value)?;
            self.set_arithmetic_flags(size, sum);
        }
        self.idle(bus, timing::quick(size, dst));
        self.finish(bus)
    }

    /// Scc: "if the condition is true, sets the byte specified by the
    /// effective address to TRUE (all ones). Otherwise, sets that byte to
    /// FALSE (all zeros)." To memory the tables count a read of the
    /// destination before the write, as for CLR.
    fn scc<B: Bus + ?Sized>(&mut self, bus: &mut B, condition: u8, dst: Mode) -> Step {
        let operand = self.operand(bus, dst, Size::Byte)?;
        let truth = self.condition(condition);
        if !dst.is_register() {
            self.load(bus, operand, Size::Byte)?;
        }
        self.store(bus, operand, Size::Byte, if truth { 0xFF } else { 0x00 })?;
        self.idle(bus, timing::scc(dst, truth));
        self.finish(bus)
    }

    /// DBcc (PRM "DBcc"): "If Condition False Then (Dn - 1 -> Dn; If Dn != -1
    /// Then PC + dn -> PC)". Only "the low-order 16 bits of the counter data
    /// register" count. "The value in the program counter is the address of
    /// the instruction word of the DBcc instruction plus two."
    fn dbcc<B: Bus + ?Sized>(&mut self, bus: &mut B, condition: u8, reg: u8) -> Step {
        if self.condition(condition) {
            // The displacement word is passed over.
            self.idle(bus, branch::DBCC_CONDITION_TRUE);
            self.extension(bus)?;
            return self.finish(bus);
        }
        let target = self.pc.wrapping_add(self.irc as i16 as u32);
        let counter = (self.d[reg as usize] as u16).wrapping_sub(1);
        self.set_data(reg, Size::Word, u32::from(counter));
        if counter != 0xFFFF {
            self.idle(bus, branch::DBCC_TAKEN);
            return self.jump(bus, target);
        }
        // The table has three reads here, 14(3/0), where passing over the
        // displacement and fetching the next instruction need two. The
        // manuals do not say what the third is; a fetch at the branch
        // target, begun before the counter is known to have run out, is the
        // reasoned choice here.
        self.idle(bus, branch::DBCC_EXPIRED);
        let fc = self.program_space();
        self.undocumented_read(bus, target, fc);
        self.extension(bus)?;
        self.finish(bus)
    }

    /// BRA, BSR, Bcc (PRM "Bcc"): "The program counter contains the address
    /// of the instruction word for the Bcc instruction plus two. ... If the
    /// 8-bit displacement field in the instruction word is zero, a 16-bit
    /// displacement (the word immediately following the instruction) is
    /// used."
    ///
    /// The 32-bit displacement that the field $FF selects belongs to the
    /// MC68020 and up; on the MC68000 $FF is the 8-bit displacement -1, an
    /// odd target.
    fn branch<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        displacement: u8,
        taken: bool,
        subroutine: bool,
    ) -> Step {
        let base = self.pc;
        let word = displacement == 0;
        let offset = if word {
            self.irc as i16 as u32
        } else {
            displacement as i8 as u32
        };
        let target = base.wrapping_add(offset);
        if !taken {
            self.idle(
                bus,
                if word {
                    branch::NOT_TAKEN_WORD
                } else {
                    branch::NOT_TAKEN_BYTE
                },
            );
            if word {
                self.extension(bus)?;
            }
            return self.finish(bus);
        }
        if word {
            // The displacement word is used and not replaced: the reads of
            // a taken branch are the two fetches at the target.
            self.extension_without_fetch();
        }
        if subroutine {
            // PRM "BSR": "Pushes the long-word address of the instruction
            // immediately following the BSR instruction onto the system
            // stack."
            self.idle(bus, branch::BSR);
            self.push_32(bus, self.pc)?;
        } else {
            self.idle(bus, branch::TAKEN);
        }
        self.jump(bus, target)
    }

    /// OR, SUB, CMP, EOR, AND, ADD between a data register and an effective
    /// address.
    fn binary<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: BinaryOp,
        size: Size,
        reg: u8,
        ea: Mode,
        to_ea: bool,
    ) -> Step {
        let operand = self.operand(bus, ea, size)?;
        let value = self.load(bus, operand, size)?;
        let register = self.d[reg as usize] & size.mask();
        if to_ea {
            let result = self.binary_result(op, size, register, value);
            self.store(bus, operand, size, result)?;
            self.idle(bus, timing::binary_to_ea(size, ea));
        } else {
            let result = self.binary_result(op, size, value, register);
            if op != BinaryOp::Cmp {
                self.set_data(reg, size, result);
            }
            self.idle(bus, timing::binary_to_register(op, size, ea));
        }
        self.finish(bus)
    }

    /// `destination op source`, with the condition codes.
    pub(super) fn binary_result(
        &mut self,
        op: BinaryOp,
        size: Size,
        source: u32,
        destination: u32,
    ) -> u32 {
        match op {
            BinaryOp::Or | BinaryOp::And | BinaryOp::Eor => {
                let result = match op {
                    BinaryOp::Or => destination | source,
                    BinaryOp::And => destination & source,
                    _ => destination ^ source,
                };
                self.set_logic_flags(size, result);
                result
            }
            BinaryOp::Add => {
                let sum = add(size, destination, source, false);
                self.set_arithmetic_flags(size, sum);
                sum.value
            }
            BinaryOp::Sub => {
                let sum = sub(size, destination, source, false);
                self.set_arithmetic_flags(size, sum);
                sum.value
            }
            BinaryOp::Cmp => {
                // "Subtracts the source operand from the destination data
                // register and sets the condition codes according to the
                // result; the data register is not changed."
                let sum = sub(size, destination, source, false);
                self.set_compare_flags(size, sum);
                destination
            }
        }
    }

    /// ADDA, SUBA, CMPA. "Word length source operands are sign-extended to
    /// 32 bits", and the whole address register takes part. ADDA and SUBA
    /// do not affect the condition codes.
    fn address<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        op: AddressOp,
        size: Size,
        src: Mode,
        reg: u8,
    ) -> Step {
        let source = self.operand(bus, src, size)?;
        let value = sign_extend(size, self.load(bus, source, size)?);
        let register = self.a[reg as usize];
        match op {
            AddressOp::Adda => self.a[reg as usize] = register.wrapping_add(value),
            AddressOp::Suba => self.a[reg as usize] = register.wrapping_sub(value),
            AddressOp::Cmpa => {
                let sum = sub(Size::Long, register, value, false);
                self.set_compare_flags(Size::Long, sum);
            }
        }
        self.idle(bus, timing::address(op, size, src));
        self.finish(bus)
    }

    /// The two operands of ADDX, SUBX, ABCD, SBCD: data registers, or
    /// memory "addressed with the predecrement addressing mode using the
    /// address registers specified in the instruction". The source is read
    /// first (reasoned choice). Returns the source value, the destination
    /// and its value.
    fn extended_operands<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        src: u8,
        dst: u8,
        memory: bool,
    ) -> Step<(u32, Operand, u32)> {
        let (src, dst) = if memory {
            (Mode::PreDec(src), Mode::PreDec(dst))
        } else {
            (Mode::DataReg(src), Mode::DataReg(dst))
        };
        let source = self.locate(bus, src, size)?;
        let source_value = self.load(bus, source, size)?;
        let destination = self.locate(bus, dst, size)?;
        let destination_value = self.load(bus, destination, size)?;
        Ok((source_value, destination, destination_value))
    }

    /// ADDX: "Source + Destination + X -> Destination". SUBX: "Destination
    /// - Source - X -> Destination".
    fn extended<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        subtract: bool,
        size: Size,
        src: u8,
        dst: u8,
        memory: bool,
    ) -> Step {
        let (source, operand, destination) = self.extended_operands(bus, size, src, dst, memory)?;
        let x = self.flag(sr::X);
        let sum = if subtract {
            sub(size, destination, source, x)
        } else {
            add(size, destination, source, x)
        };
        self.idle(bus, timing::extended(size, memory));
        self.store(bus, operand, size, sum.value)?;
        self.set_extended_flags(size, sum);
        self.finish(bus)
    }

    /// ABCD and SBCD: the same in packed decimal, on bytes.
    fn bcd<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        subtract: bool,
        src: u8,
        dst: u8,
        memory: bool,
    ) -> Step {
        let (source, operand, destination) =
            self.extended_operands(bus, Size::Byte, src, dst, memory)?;
        let x = self.flag(sr::X);
        let (result, carry) = if subtract {
            bcd_sub(destination as u8, source as u8, x)
        } else {
            bcd_add(destination as u8, source as u8, x)
        };
        self.idle(bus, timing::bcd(memory));
        self.store(bus, operand, Size::Byte, u32::from(result))?;
        self.set_decimal_flags(result, carry);
        self.finish(bus)
    }

    /// CMPM (Ay)+,(Ax)+: "Subtracts the source operand from the destination
    /// operand and sets the condition codes according to the results; the
    /// destination location is not changed."
    fn cmpm<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size, src: u8, dst: u8) -> Step {
        let source = self.locate(bus, Mode::PostInc(src), size)?;
        let source_value = self.load(bus, source, size)?;
        let destination = self.locate(bus, Mode::PostInc(dst), size)?;
        let destination_value = self.load(bus, destination, size)?;
        let sum = sub(size, destination_value, source_value, false);
        self.set_compare_flags(size, sum);
        self.idle(bus, timing::cmpm(size));
        self.finish(bus)
    }

    /// MULU and MULS, word form: "the multiplier and multiplicand are both
    /// word operands, and the result is a long-word operand. A register
    /// operand is the low-order word; the upper word of the register is
    /// ignored." N and Z from the 32-bit result; V cannot be set by the
    /// word form ("Overflow (V = 1) can occur only when multiplying 32-bit
    /// operands"); C always cleared.
    fn mul<B: Bus + ?Sized>(&mut self, bus: &mut B, signed: bool, src: Mode, reg: u8) -> Step {
        let source = self.operand(bus, src, Size::Word)?;
        let multiplier = self.load(bus, source, Size::Word)? as u16;
        let multiplicand = self.d[reg as usize] as u16;
        let product = if signed {
            (i32::from(multiplier as i16) * i32::from(multiplicand as i16)) as u32
        } else {
            u32::from(multiplier) * u32::from(multiplicand)
        };
        self.d[reg as usize] = product;
        self.set_logic_flags(Size::Long, product);
        self.idle(bus, timing::multiply(signed, multiplier));
        self.finish(bus)
    }

    /// DIVU and DIVS, word form: "divides a long word by a word. The result
    /// is a quotient in the lower word (least significant 16 bits) and a
    /// remainder in the upper word (most significant 16 bits)." For DIVS,
    /// "The sign of the remainder is the same as the sign of the dividend."
    ///
    /// "Division by zero causes a trap." "If the instruction detects an
    /// overflow, it sets the overflow condition code, and the operands are
    /// unaffected." C is always cleared; the codes the page calls undefined
    /// (N and Z on overflow; N, Z and V on division by zero) are left
    /// unchanged.
    fn div<B: Bus + ?Sized>(&mut self, bus: &mut B, signed: bool, src: Mode, reg: u8) -> Step {
        let source = self.operand(bus, src, Size::Word)?;
        let divisor = self.load(bus, source, Size::Word)? as u16;
        let dividend = self.d[reg as usize];
        self.set_flag(sr::C, false);
        if divisor == 0 {
            return self.group_2(bus, vector::ZERO_DIVIDE, timing::exception::ZERO_DIVIDE);
        }
        // In 64 bits no quotient can overflow the arithmetic itself, not
        // even $80000000 / -1.
        let (quotient, remainder, overflow) = if signed {
            let dividend = i64::from(dividend as i32);
            let divisor = i64::from(divisor as i16);
            let quotient = dividend / divisor;
            let fits = (-0x8000..=0x7FFF).contains(&quotient);
            (quotient as u32, (dividend % divisor) as u32, !fits)
        } else {
            let quotient = dividend / u32::from(divisor);
            (quotient, dividend % u32::from(divisor), quotient > 0xFFFF)
        };
        if overflow {
            self.set_flag(sr::V, true);
        } else {
            self.d[reg as usize] = (remainder & 0xFFFF) << 16 | (quotient & 0xFFFF);
            // "N — Set if the quotient is negative", "Z — Set if the
            // quotient is zero": the 16-bit quotient.
            self.set_nz(Size::Word, quotient);
            self.set_flag(sr::V, false);
        }
        self.idle(bus, timing::divide(signed));
        self.finish(bus)
    }
}
