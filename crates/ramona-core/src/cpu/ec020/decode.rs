//! From an operation word to an instruction, for the MC68EC020.
//!
//! Every instruction of the MC68000 is one of the MC68EC020 with the same
//! operation word, so the decoder of the MC68000 is asked first. What it
//! calls illegal can still be an instruction that came later; those are
//! decoded here, from the instruction format diagrams of PRM section 4 (and
//! 6 for the privileged ones).

use super::super::decode::{ImmOp, Instr, Mode, Size, decode, ea_if};

/// The bit field instructions, in the order of bits 10-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Test,
    ExtractUnsigned,
    Change,
    ExtractSigned,
    Clear,
    FindFirstOne,
    Set,
    Insert,
}

/// One decoded MC68EC020 instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    /// An instruction the MC68000 has too. TST and CMPI can have more
    /// addressing modes here.
    Common(Instr),
    /// BFTST to BFINS.
    BitField { field: Field, ea: Mode },
    /// BKPT.
    Breakpoint { number: u8 },
    /// CALLM.
    CallModule { descriptor: Mode },
    /// CAS.
    CompareAndSwap { size: Size, ea: Mode },
    /// CAS2: `size` is word or long.
    CompareAndSwap2 { size: Size },
    /// CHK with a long operand.
    CheckLong { src: Mode, reg: u8 },
    /// CHK2 and CMP2: the extension word tells them apart.
    Bounds { size: Size, ea: Mode },
    /// DIVU, DIVS, DIVUL and DIVSL with a long divisor.
    DivideLong { src: Mode },
    /// EXTB.
    ExtendByteToLong { reg: u8 },
    /// LINK with a long displacement.
    LinkLong { reg: u8 },
    /// MOVE from CCR.
    MoveFromCcr { dst: Mode },
    /// MOVEC.
    MoveControl { to_control: bool },
    /// MOVES.
    MoveSpace { size: Size, ea: Mode },
    /// MULU and MULS with long operands.
    MultiplyLong { src: Mode },
    /// PACK and UNPK: data registers, or with `memory` address registers with
    /// predecrement.
    Pack {
        unpack: bool,
        src: u8,
        dst: u8,
        memory: bool,
    },
    /// RTD.
    ReturnAndDeallocate,
    /// RTM: register 0-7 is D0-D7, 8-15 A0-A7.
    ReturnFromModule { register: u8 },
    /// TRAPcc, with this number of operand words behind it.
    TrapOn { condition: u8, words: u8 },
}

impl Op {
    /// The privileged instructions (UM20 6.1.6). MOVE from SR, free on the
    /// MC68000, is one of them.
    pub const fn is_privileged(self) -> bool {
        match self {
            Self::Common(instr) => {
                instr.is_privileged() || matches!(instr, Instr::MoveFromSr { .. })
            }
            Self::MoveControl { .. } | Self::MoveSpace { .. } => true,
            _ => false,
        }
    }
}

/// Decodes one operation word.
pub(super) fn decode_ec020(op: u16) -> Op {
    match decode(op) {
        Instr::Illegal => later(op).unwrap_or(Op::Common(Instr::Illegal)),
        instr => Op::Common(instr),
    }
}

/// The instructions that the MC68000 does not have.
fn later(op: u16) -> Option<Op> {
    let reg = (op & 7) as u8;
    let reg9 = ((op >> 9) & 7) as u8;
    let ea = Mode::from_fields(op >> 3, op);
    let size = Size::from_field(op >> 6);
    match op >> 12 {
        0x0 => line_0(op, ea, size),
        0x4 => match op & 0x0FC0 {
            // 0100 0010 11: MOVE from CCR.
            0x02C0 => Some(Op::MoveFromCcr {
                dst: ea_if(ea, Mode::is_data_alterable)?,
            }),
            // 0100 1000 00 001: LINK long.
            0x0800 if op & 0x38 == 0x08 => Some(Op::LinkLong { reg }),
            // 0100 1000 01 001: BKPT.
            0x0840 if op & 0x38 == 0x08 => Some(Op::Breakpoint { number: reg }),
            // 0100 1001 11 000: EXTB.
            0x09C0 if op & 0x38 == 0 => Some(Op::ExtendByteToLong { reg }),
            // 0100 1010 ss: TST. On the MC68020 and up every mode is allowed,
            // An for word and long only.
            0x0A00 | 0x0A40 | 0x0A80 => {
                let size = size?;
                let dst = ea_if(ea, |mode| {
                    size != Size::Byte || !matches!(mode, Mode::AddrReg(_))
                })?;
                Some(Op::Common(Instr::Tst { size, dst }))
            }
            // 0100 1100 0d: MULU, MULS long; DIVU, DIVS long.
            0x0C00 => Some(Op::MultiplyLong {
                src: ea_if(ea, Mode::is_data)?,
            }),
            0x0C40 => Some(Op::DivideLong {
                src: ea_if(ea, Mode::is_data)?,
            }),
            0x0E40 => match op & 0x3F {
                0x34 => Some(Op::ReturnAndDeallocate),
                // 0100 1110 0111 101d: MOVEC.
                0x3A => Some(Op::MoveControl { to_control: false }),
                0x3B => Some(Op::MoveControl { to_control: true }),
                _ => None,
            },
            // 0100 rrr 100: CHK long.
            bits if bits & 0x01C0 == 0x0100 => Some(Op::CheckLong {
                src: ea_if(ea, Mode::is_data)?,
                reg: reg9,
            }),
            _ => None,
        },
        // 0101 cccc 1111 1ooo: TRAPcc with opmode 010 (word), 011 (long) or
        // 100 (no operand).
        0x5 if op & 0xF8 == 0xF8 => Some(Op::TrapOn {
            condition: ((op >> 8) & 15) as u8,
            words: match reg {
                2 => 1,
                3 => 2,
                4 => 0,
                _ => return None,
            },
        }),
        // 1000 yyy1 010m xxx: PACK; 1000 yyy1 100m xxx: UNPK.
        0x8 => {
            let unpack = match op & 0x01F0 {
                0x0140 => false,
                0x0180 => true,
                _ => return None,
            };
            Some(Op::Pack {
                unpack,
                src: reg,
                dst: reg9,
                memory: op & 8 != 0,
            })
        }
        // 1110 1ooo 11: the bit field instructions.
        0xE if op & 0x08C0 == 0x08C0 => {
            let field = match (op >> 8) & 7 {
                0 => Field::Test,
                1 => Field::ExtractUnsigned,
                2 => Field::Change,
                3 => Field::ExtractSigned,
                4 => Field::Clear,
                5 => Field::FindFirstOne,
                6 => Field::Set,
                _ => Field::Insert,
            };
            // "Only data register direct or control alterable addressing
            // modes"; the four that do not change the field also take the
            // program counter relative ones.
            let changes = matches!(
                field,
                Field::Change | Field::Clear | Field::Set | Field::Insert
            );
            let ea = ea_if(ea, |mode| {
                matches!(mode, Mode::DataReg(_))
                    || if changes {
                        mode.is_control_alterable()
                    } else {
                        mode.is_control()
                    }
            })?;
            Some(Op::BitField { field, ea })
        }
        _ => None,
    }
}

fn line_0(op: u16, ea: Option<Mode>, size: Option<Size>) -> Option<Op> {
    // Every word with bit 8 set is an instruction of the MC68000 or none.
    if op & 0x0100 != 0 {
        return None;
    }
    if op & 0x00C0 == 0x00C0 {
        let bits = (op >> 9) & 3;
        if op & 0x0800 == 0 {
            // 0000 0110 11: RTM with a register, CALLM with an address.
            if bits == 3 {
                return match ea? {
                    Mode::DataReg(reg) => Some(Op::ReturnFromModule { register: reg }),
                    Mode::AddrReg(reg) => Some(Op::ReturnFromModule { register: 8 + reg }),
                    _ => Some(Op::CallModule {
                        descriptor: ea_if(ea, Mode::is_control)?,
                    }),
                };
            }
            // 0000 0ss0 11: CHK2, CMP2; 00 byte, 01 word, 10 long.
            return Some(Op::Bounds {
                size: Size::from_field(bits)?,
                ea: ea_if(ea, Mode::is_control)?,
            });
        }
        // 0000 1ss0 11: CAS; 01 byte, 10 word, 11 long. With the effective
        // address field 111100: CAS2, word and long only.
        let size = match bits {
            1 => Size::Byte,
            2 => Size::Word,
            3 => Size::Long,
            _ => return None,
        };
        if ea == Some(Mode::Immediate) {
            return (size != Size::Byte).then_some(Op::CompareAndSwap2 { size });
        }
        return Some(Op::CompareAndSwap {
            size,
            ea: ea_if(ea, Mode::is_memory_alterable)?,
        });
    }
    match (op >> 9) & 7 {
        // 0000 1100: CMPI with the program counter relative modes.
        6 => Some(Op::Common(Instr::Immediate {
            op: ImmOp::Cmpi,
            size: size?,
            dst: ea_if(ea, |mode| matches!(mode, Mode::PcDisp | Mode::PcIndex))?,
        })),
        // 0000 1110: MOVES.
        7 => Some(Op::MoveSpace {
            size: size?,
            ea: ea_if(ea, Mode::is_memory_alterable)?,
        }),
        _ => None,
    }
}
