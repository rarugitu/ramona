//! From an operation word to an instruction.
//!
//! The decoder follows the operation code map of the Programmer's Reference
//! Manual (PRM Table 8-2): bits 15-12 choose one of sixteen groups, and inside
//! a group the fields are tested as the instruction format diagrams of PRM
//! sections 4, 6 and 8 give them. Every operation word that is not the first
//! word of an MC68000 instruction decodes to [`Instr::Illegal`], or to
//! [`Instr::LineA`] and [`Instr::LineF`] for the two unimplemented groups
//! (UM 6.3.6).
//!
//! Which addressing modes an instruction accepts comes from the "Effective
//! Address field" paragraph of its page. Encodings that only later members of
//! the family define (MC68010, MC68020 and up) are illegal here.

/// The size of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    /// The standard size field: 00 byte, 01 word, 10 long (PRM 8.1.8).
    pub(super) const fn from_field(bits: u16) -> Option<Self> {
        match bits & 3 {
            0 => Some(Self::Byte),
            1 => Some(Self::Word),
            2 => Some(Self::Long),
            _ => None,
        }
    }

    /// Number of bytes.
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Self::Byte => 1,
            Self::Word => 2,
            Self::Long => 4,
        }
    }

    /// Number of bits.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.bytes() * 8
    }

    /// A mask of the bits of an operand of this size.
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Self::Byte => 0xFF,
            Self::Word => 0xFFFF,
            Self::Long => 0xFFFF_FFFF,
        }
    }

    /// The most significant bit of an operand of this size.
    #[must_use]
    pub const fn msb(self) -> u32 {
        match self {
            Self::Byte => 0x80,
            Self::Word => 0x8000,
            Self::Long => 0x8000_0000,
        }
    }
}

/// An effective addressing mode (PRM 2.2), with its register where it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `Dn` (PRM 2.2.1).
    DataReg(u8),
    /// `An` (PRM 2.2.2).
    AddrReg(u8),
    /// `(An)` (PRM 2.2.3).
    Indirect(u8),
    /// `(An)+` (PRM 2.2.4).
    PostInc(u8),
    /// `-(An)` (PRM 2.2.5).
    PreDec(u8),
    /// `(d16,An)` (PRM 2.2.6).
    Disp(u8),
    /// `(d8,An,Xn)` (PRM 2.2.7).
    Index(u8),
    /// `(xxx).W` (PRM 2.2.16).
    AbsShort,
    /// `(xxx).L` (PRM 2.2.17).
    AbsLong,
    /// `(d16,PC)` (PRM 2.2.11).
    PcDisp,
    /// `(d8,PC,Xn)` (PRM 2.2.12).
    PcIndex,
    /// `#<data>` (PRM 2.2.18).
    Immediate,
}

impl Mode {
    /// The mode and register fields of an effective address (PRM Table 2-4,
    /// "Effective Addressing Modes and Categories").
    pub(super) const fn from_fields(mode: u16, reg: u16) -> Option<Self> {
        let r = (reg & 7) as u8;
        match mode & 7 {
            0 => Some(Self::DataReg(r)),
            1 => Some(Self::AddrReg(r)),
            2 => Some(Self::Indirect(r)),
            3 => Some(Self::PostInc(r)),
            4 => Some(Self::PreDec(r)),
            5 => Some(Self::Disp(r)),
            6 => Some(Self::Index(r)),
            _ => match r {
                0 => Some(Self::AbsShort),
                1 => Some(Self::AbsLong),
                2 => Some(Self::PcDisp),
                3 => Some(Self::PcIndex),
                4 => Some(Self::Immediate),
                _ => None,
            },
        }
    }

    /// True for `Dn` and `An`.
    #[must_use]
    pub const fn is_register(self) -> bool {
        matches!(self, Self::DataReg(_) | Self::AddrReg(_))
    }

    // The four categories of PRM 2.3 (Table 2-4).

    /// Data: every mode but `An`.
    pub(super) const fn is_data(self) -> bool {
        !matches!(self, Self::AddrReg(_))
    }

    /// Memory: every mode but `Dn` and `An`.
    pub(super) const fn is_memory(self) -> bool {
        !self.is_register()
    }

    /// Control: the memory modes without `(An)+`, `-(An)` and `#<data>`.
    pub(super) const fn is_control(self) -> bool {
        matches!(
            self,
            Self::Indirect(_)
                | Self::Disp(_)
                | Self::Index(_)
                | Self::AbsShort
                | Self::AbsLong
                | Self::PcDisp
                | Self::PcIndex
        )
    }

    /// Alterable: every mode but the program counter relative ones and
    /// `#<data>`.
    pub(super) const fn is_alterable(self) -> bool {
        !matches!(self, Self::PcDisp | Self::PcIndex | Self::Immediate)
    }

    pub(super) const fn is_data_alterable(self) -> bool {
        self.is_data() && self.is_alterable()
    }

    pub(super) const fn is_memory_alterable(self) -> bool {
        self.is_memory() && self.is_alterable()
    }

    pub(super) const fn is_control_alterable(self) -> bool {
        self.is_control() && self.is_alterable()
    }
}

/// The logical operation of ORI, ANDI and EORI to CCR and to SR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logic {
    Or,
    And,
    Eor,
}

/// The operation of an instruction with an immediate source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImmOp {
    Ori,
    Andi,
    Subi,
    Addi,
    Eori,
    Cmpi,
}

/// The four bit instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitOp {
    Btst,
    Bchg,
    Bclr,
    Bset,
}

/// Where a bit instruction takes its bit number from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitNumber {
    /// Static: in the word after the operation word.
    Immediate,
    /// Dynamic: in this data register.
    Register(u8),
}

/// The single-operand instructions that share one format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negx,
    Clr,
    Neg,
    Not,
}

/// The two-operand instructions between a data register and an effective
/// address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    Sub,
    Cmp,
    Eor,
    And,
    Add,
}

/// ADDA, SUBA and CMPA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressOp {
    Adda,
    Suba,
    Cmpa,
}

/// The three forms of EXG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    DataData,
    AddrAddr,
    DataAddr,
}

/// The four kinds of shift and rotate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftKind {
    /// ASL, ASR.
    Arithmetic,
    /// LSL, LSR.
    Logical,
    /// ROXL, ROXR.
    RotateExtend,
    /// ROL, ROR.
    Rotate,
}

impl ShiftKind {
    const fn from_field(bits: u16) -> Self {
        match bits & 3 {
            0 => Self::Arithmetic,
            1 => Self::Logical,
            2 => Self::RotateExtend,
            _ => Self::Rotate,
        }
    }
}

/// The count of a register shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftCount {
    /// 1 to 8, from the instruction.
    Immediate(u8),
    /// The value of this data register, modulo 64.
    Register(u8),
}

/// One decoded MC68000 instruction. Extension words are not part of it: they
/// are taken from the instruction stream when the instruction runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instr {
    /// Not an MC68000 instruction: illegal instruction exception, vector 4.
    Illegal,
    /// Bits 15-12 = 1010: line 1010 emulator exception, vector 10.
    LineA,
    /// Bits 15-12 = 1111: line 1111 emulator exception, vector 11.
    LineF,

    /// ORI, ANDI, EORI to CCR.
    LogicToCcr(Logic),
    /// ORI, ANDI, EORI to SR (privileged).
    LogicToSr(Logic),
    /// ORI, ANDI, SUBI, ADDI, EORI, CMPI.
    Immediate { op: ImmOp, size: Size, dst: Mode },
    /// BTST, BCHG, BCLR, BSET.
    Bit {
        op: BitOp,
        number: BitNumber,
        dst: Mode,
    },
    /// MOVEP.
    Movep {
        size: Size,
        to_memory: bool,
        data: u8,
        address: u8,
    },
    /// MOVE.
    Move { size: Size, src: Mode, dst: Mode },
    /// MOVEA.
    Movea { size: Size, src: Mode, dst: u8 },

    /// MOVE from SR (not privileged on the MC68000).
    MoveFromSr { dst: Mode },
    /// MOVE to CCR.
    MoveToCcr { src: Mode },
    /// MOVE to SR (privileged).
    MoveToSr { src: Mode },
    /// NEGX, CLR, NEG, NOT.
    Unary { op: UnaryOp, size: Size, dst: Mode },
    /// TST.
    Tst { size: Size, dst: Mode },
    /// NBCD.
    Nbcd { dst: Mode },
    /// TAS.
    Tas { dst: Mode },
    /// SWAP.
    Swap { reg: u8 },
    /// EXT: `size` is the size of the result.
    Ext { size: Size, reg: u8 },
    /// PEA.
    Pea { src: Mode },
    /// LEA.
    Lea { src: Mode, dst: u8 },
    /// MOVEM.
    Movem {
        size: Size,
        to_memory: bool,
        ea: Mode,
    },
    /// CHK.
    Chk { src: Mode, reg: u8 },
    /// TRAP #vector.
    Trap { vector: u8 },
    /// LINK.
    Link { reg: u8 },
    /// UNLK.
    Unlk { reg: u8 },
    /// MOVE An,USP and MOVE USP,An (privileged).
    MoveUsp { reg: u8, to_usp: bool },
    /// RESET (privileged).
    Reset,
    /// NOP.
    Nop,
    /// STOP (privileged).
    Stop,
    /// RTE (privileged).
    Rte,
    /// RTS.
    Rts,
    /// TRAPV.
    Trapv,
    /// RTR.
    Rtr,
    /// JSR.
    Jsr { dst: Mode },
    /// JMP.
    Jmp { dst: Mode },

    /// ADDQ and SUBQ: `data` is 1 to 8.
    Quick {
        subtract: bool,
        data: u8,
        size: Size,
        dst: Mode,
    },
    /// Scc.
    Scc { condition: u8, dst: Mode },
    /// DBcc.
    Dbcc { condition: u8, reg: u8 },

    /// BRA: `displacement` is the 8-bit field; zero means a 16-bit
    /// displacement follows.
    Bra { displacement: u8 },
    /// BSR.
    Bsr { displacement: u8 },
    /// Bcc.
    Bcc { condition: u8, displacement: u8 },

    /// MOVEQ.
    Moveq { data: i8, reg: u8 },

    /// OR, SUB, CMP, EOR, AND, ADD between a data register and an effective
    /// address. With `to_ea` the effective address is the destination.
    Binary {
        op: BinaryOp,
        size: Size,
        reg: u8,
        ea: Mode,
        to_ea: bool,
    },
    /// ADDA, SUBA, CMPA.
    Address {
        op: AddressOp,
        size: Size,
        src: Mode,
        reg: u8,
    },
    /// ADDX and SUBX: `src` and `dst` are data registers, or with `memory`
    /// address registers used with predecrement.
    Extended {
        subtract: bool,
        size: Size,
        src: u8,
        dst: u8,
        memory: bool,
    },
    /// ABCD and SBCD, with the registers as for [`Instr::Extended`].
    Bcd {
        subtract: bool,
        src: u8,
        dst: u8,
        memory: bool,
    },
    /// CMPM (Ay)+,(Ax)+: `src` is Ay, `dst` is Ax.
    Cmpm { size: Size, src: u8, dst: u8 },
    /// MULU and MULS.
    Mul { signed: bool, src: Mode, reg: u8 },
    /// DIVU and DIVS.
    Div { signed: bool, src: Mode, reg: u8 },
    /// EXG.
    Exg { kind: Exchange, rx: u8, ry: u8 },

    /// A shift or rotate of a data register.
    ShiftReg {
        kind: ShiftKind,
        left: bool,
        size: Size,
        count: ShiftCount,
        reg: u8,
    },
    /// A shift or rotate of a word in memory by one bit.
    ShiftMem {
        kind: ShiftKind,
        left: bool,
        dst: Mode,
    },
}

impl Instr {
    /// The privileged instructions of the MC68000 (UM 6.3.7, without the
    /// entries marked "68010 only").
    #[must_use]
    pub const fn is_privileged(self) -> bool {
        matches!(
            self,
            Self::LogicToSr(_)
                | Self::MoveToSr { .. }
                | Self::MoveUsp { .. }
                | Self::Reset
                | Self::Rte
                | Self::Stop
        )
    }
}

/// The fields most formats share.
struct Fields {
    /// Bits 11-9: a register number, or part of the operation.
    reg9: u8,
    /// Bits 8-6: the opmode.
    opmode: u16,
    /// Bits 5-3: the mode of the effective address.
    mode: u16,
    /// Bits 2-0: the register of the effective address.
    reg0: u8,
    /// Bits 5-0 as an effective address, where they form a defined one.
    ea: Option<Mode>,
}

impl Fields {
    const fn of(op: u16) -> Self {
        Self {
            reg9: ((op >> 9) & 7) as u8,
            opmode: (op >> 6) & 7,
            mode: (op >> 3) & 7,
            reg0: (op & 7) as u8,
            ea: Mode::from_fields(op >> 3, op),
        }
    }
}

/// The effective address if it is defined and in the allowed category.
pub(super) fn ea_if(ea: Option<Mode>, allowed: impl Fn(Mode) -> bool) -> Option<Mode> {
    ea.filter(|&mode| allowed(mode))
}

/// Decodes one operation word.
#[must_use]
pub fn decode(op: u16) -> Instr {
    let instr = match op >> 12 {
        0x0 => line_0(op),
        0x1 => line_move(op, Size::Byte),
        0x2 => line_move(op, Size::Long),
        0x3 => line_move(op, Size::Word),
        0x4 => line_4(op),
        0x5 => line_5(op),
        0x6 => Some(line_6(op)),
        0x7 => line_7(op),
        0x8 => line_8_c(op, BinaryOp::Or),
        0x9 => line_9_d(op, BinaryOp::Sub),
        0xA => Some(Instr::LineA),
        0xB => line_b(op),
        0xC => line_8_c(op, BinaryOp::And),
        0xD => line_9_d(op, BinaryOp::Add),
        0xE => line_e(op),
        _ => Some(Instr::LineF),
    };
    instr.unwrap_or(Instr::Illegal)
}

/// 0000: bit manipulation, MOVEP, immediate.
fn line_0(op: u16) -> Option<Instr> {
    let f = Fields::of(op);
    if op & 0x0100 != 0 {
        // Bit 8 set: MOVEP where the mode field is 001, otherwise a bit
        // instruction with the bit number in a data register.
        if f.mode == 1 {
            // PRM "MOVEP", opmode: 100 word to register, 101 long to register,
            // 110 word to memory, 111 long to memory.
            let size = if f.opmode & 1 == 0 {
                Size::Word
            } else {
                Size::Long
            };
            return Some(Instr::Movep {
                size,
                to_memory: f.opmode & 2 != 0,
                data: f.reg9,
                address: f.reg0,
            });
        }
        return bit_instr(op, BitNumber::Register(f.reg9), f.ea);
    }
    let op_field = (op >> 9) & 7;
    if op_field == 4 {
        // 0000 100 0: bit number static.
        return bit_instr(op, BitNumber::Immediate, f.ea);
    }
    let imm_op = match op_field {
        0 => ImmOp::Ori,
        1 => ImmOp::Andi,
        2 => ImmOp::Subi,
        3 => ImmOp::Addi,
        5 => ImmOp::Eori,
        6 => ImmOp::Cmpi,
        // 0000 111 0 is MOVES, an MC68010 instruction.
        _ => return None,
    };
    // ORI, ANDI and EORI with the effective address field 111100 are the
    // forms "to CCR" (size 00) and "to SR" (size 01).
    if f.ea == Some(Mode::Immediate) {
        let logic = match imm_op {
            ImmOp::Ori => Logic::Or,
            ImmOp::Andi => Logic::And,
            ImmOp::Eori => Logic::Eor,
            _ => return None,
        };
        return match f.opmode & 3 {
            0 => Some(Instr::LogicToCcr(logic)),
            1 => Some(Instr::LogicToSr(logic)),
            _ => None,
        };
    }
    let size = Size::from_field(f.opmode)?;
    // "Only data alterable addressing modes" for all six. For CMPI the PRM
    // table also lists the program counter relative modes, with the note that
    // they "do not apply to MC68000".
    let dst = ea_if(f.ea, Mode::is_data_alterable)?;
    Some(Instr::Immediate {
        op: imm_op,
        size,
        dst,
    })
}

/// BTST, BCHG, BCLR and BSET: bits 7-6 choose among them.
fn bit_instr(op: u16, number: BitNumber, ea: Option<Mode>) -> Option<Instr> {
    let bit_op = match (op >> 6) & 3 {
        0 => BitOp::Btst,
        1 => BitOp::Bchg,
        2 => BitOp::Bclr,
        _ => BitOp::Bset,
    };
    let dst = match (bit_op, number) {
        // PRM "BTST": data addressing modes. The table of the dynamic form
        // includes #<data>; the table of the static form does not.
        (BitOp::Btst, BitNumber::Register(_)) => ea_if(ea, Mode::is_data)?,
        (BitOp::Btst, BitNumber::Immediate) => ea_if(ea, |m| m.is_data() && m != Mode::Immediate)?,
        _ => ea_if(ea, Mode::is_data_alterable)?,
    };
    Some(Instr::Bit {
        op: bit_op,
        number,
        dst,
    })
}

/// 0001, 0010, 0011: MOVE and MOVEA. The destination has its register in
/// bits 11-9 and its mode in bits 8-6 (PRM "MOVE").
fn line_move(op: u16, size: Size) -> Option<Instr> {
    let src = Mode::from_fields(op >> 3, op)?;
    let dst = Mode::from_fields(op >> 6, op >> 9)?;
    // An as a source is "word and long only".
    if size == Size::Byte && matches!(src, Mode::AddrReg(_)) {
        return None;
    }
    if let Mode::AddrReg(reg) = dst {
        // MOVEA: size word or long.
        if size == Size::Byte {
            return None;
        }
        return Some(Instr::Movea {
            size,
            src,
            dst: reg,
        });
    }
    let dst = ea_if(Some(dst), Mode::is_data_alterable)?;
    Some(Instr::Move { size, src, dst })
}

/// 0100: miscellaneous.
fn line_4(op: u16) -> Option<Instr> {
    let f = Fields::of(op);
    if op & 0x0100 != 0 {
        // 0100 rrr 1xx: CHK (opmode 110) and LEA (opmode 111). Opmode 100 is
        // the long form of CHK of the MC68020.
        return match f.opmode {
            6 => Some(Instr::Chk {
                src: ea_if(f.ea, Mode::is_data)?,
                reg: f.reg9,
            }),
            7 => Some(Instr::Lea {
                src: ea_if(f.ea, Mode::is_control)?,
                dst: f.reg9,
            }),
            _ => None,
        };
    }
    let size = Size::from_field(f.opmode);
    match (op >> 9) & 7 {
        // 0100 0000: NEGX; with size 11, MOVE from SR.
        0 => match size {
            Some(size) => unary(UnaryOp::Negx, size, f.ea),
            None => Some(Instr::MoveFromSr {
                dst: ea_if(f.ea, Mode::is_data_alterable)?,
            }),
        },
        // 0100 0010: CLR. Size 11 is MOVE from CCR of the MC68010.
        1 => unary(UnaryOp::Clr, size?, f.ea),
        // 0100 0100: NEG; with size 11, MOVE to CCR.
        2 => match size {
            Some(size) => unary(UnaryOp::Neg, size, f.ea),
            None => Some(Instr::MoveToCcr {
                src: ea_if(f.ea, Mode::is_data)?,
            }),
        },
        // 0100 0110: NOT; with size 11, MOVE to SR.
        3 => match size {
            Some(size) => unary(UnaryOp::Not, size, f.ea),
            None => Some(Instr::MoveToSr {
                src: ea_if(f.ea, Mode::is_data)?,
            }),
        },
        // 0100 1000: NBCD, SWAP, PEA, EXT, MOVEM registers to memory.
        4 => match f.opmode {
            0 => Some(Instr::Nbcd {
                dst: ea_if(f.ea, Mode::is_data_alterable)?,
            }),
            1 => match f.mode {
                0 => Some(Instr::Swap { reg: f.reg0 }),
                _ => Some(Instr::Pea {
                    src: ea_if(f.ea, Mode::is_control)?,
                }),
            },
            _ => {
                let size = if f.opmode == 2 {
                    Size::Word
                } else {
                    Size::Long
                };
                if f.mode == 0 {
                    // PRM "EXT": opmode 010 byte to word, 011 word to long.
                    return Some(Instr::Ext { size, reg: f.reg0 });
                }
                // "only control alterable addressing modes or the
                // predecrement addressing mode".
                let ea = ea_if(f.ea, |m| {
                    m.is_control_alterable() || matches!(m, Mode::PreDec(_))
                })?;
                Some(Instr::Movem {
                    size,
                    to_memory: true,
                    ea,
                })
            }
        },
        // 0100 1010: TST; with size 11, TAS. The three patterns that always
        // trap, $4AFA, $4AFB and $4AFC (ILLEGAL), have no data alterable
        // effective address and fall out here (UM 6.3.6).
        5 => {
            let dst = ea_if(f.ea, Mode::is_data_alterable)?;
            match size {
                Some(size) => Some(Instr::Tst { size, dst }),
                None => Some(Instr::Tas { dst }),
            }
        }
        // 0100 1100: MOVEM memory to registers (bit 7 set). With bit 7 clear
        // these are the long multiply and divide of the MC68020.
        6 => {
            if op & 0x0080 == 0 {
                return None;
            }
            let size = if op & 0x0040 == 0 {
                Size::Word
            } else {
                Size::Long
            };
            // "only control addressing modes or the postincrement addressing
            // mode".
            let ea = ea_if(f.ea, |m| m.is_control() || matches!(m, Mode::PostInc(_)))?;
            Some(Instr::Movem {
                size,
                to_memory: false,
                ea,
            })
        }
        // 0100 1110.
        _ => match f.opmode {
            1 => line_4e(op),
            2 => Some(Instr::Jsr {
                dst: ea_if(f.ea, Mode::is_control)?,
            }),
            3 => Some(Instr::Jmp {
                dst: ea_if(f.ea, Mode::is_control)?,
            }),
            _ => None,
        },
    }
}

fn unary(op: UnaryOp, size: Size, ea: Option<Mode>) -> Option<Instr> {
    Some(Instr::Unary {
        op,
        size,
        dst: ea_if(ea, Mode::is_data_alterable)?,
    })
}

/// 0100 1110 01: TRAP, LINK, UNLK, MOVE USP and the instructions without
/// operands.
fn line_4e(op: u16) -> Option<Instr> {
    let reg = (op & 7) as u8;
    match (op >> 3) & 7 {
        // 0100 1110 0100 vvvv.
        0 | 1 => Some(Instr::Trap {
            vector: (op & 15) as u8,
        }),
        2 => Some(Instr::Link { reg }),
        3 => Some(Instr::Unlk { reg }),
        // PRM "MOVE USP": dr = 0 is An to USP.
        4 => Some(Instr::MoveUsp { reg, to_usp: true }),
        5 => Some(Instr::MoveUsp { reg, to_usp: false }),
        6 => match reg {
            0 => Some(Instr::Reset),
            1 => Some(Instr::Nop),
            2 => Some(Instr::Stop),
            3 => Some(Instr::Rte),
            // 0100 1110 0111 0100 is RTD of the MC68010.
            5 => Some(Instr::Rts),
            6 => Some(Instr::Trapv),
            7 => Some(Instr::Rtr),
            _ => None,
        },
        // 0100 1110 0111 101x is MOVEC of the MC68010.
        _ => None,
    }
}

/// 0101: ADDQ, SUBQ, Scc, DBcc.
fn line_5(op: u16) -> Option<Instr> {
    let f = Fields::of(op);
    let Some(size) = Size::from_field(f.opmode) else {
        // Size field 11: DBcc where the mode field is 001, otherwise Scc.
        let condition = ((op >> 8) & 15) as u8;
        if f.mode == 1 {
            return Some(Instr::Dbcc {
                condition,
                reg: f.reg0,
            });
        }
        return Some(Instr::Scc {
            condition,
            dst: ea_if(f.ea, Mode::is_data_alterable)?,
        });
    };
    // PRM "ADDQ": "Only alterable addressing modes", An "word and long only".
    let dst = ea_if(f.ea, Mode::is_alterable)?;
    if size == Size::Byte && matches!(dst, Mode::AddrReg(_)) {
        return None;
    }
    // The data field 0 stands for 8.
    let data = if f.reg9 == 0 { 8 } else { f.reg9 };
    Some(Instr::Quick {
        subtract: op & 0x0100 != 0,
        data,
        size,
        dst,
    })
}

/// 0110: BRA, BSR, Bcc. The condition field 0000 is BRA and 0001 is BSR.
fn line_6(op: u16) -> Instr {
    let displacement = (op & 0xFF) as u8;
    match ((op >> 8) & 15) as u8 {
        0 => Instr::Bra { displacement },
        1 => Instr::Bsr { displacement },
        condition => Instr::Bcc {
            condition,
            displacement,
        },
    }
}

/// 0111: MOVEQ. Bit 8 is zero in the format.
fn line_7(op: u16) -> Option<Instr> {
    if op & 0x0100 != 0 {
        return None;
    }
    Some(Instr::Moveq {
        data: (op & 0xFF) as u8 as i8,
        reg: ((op >> 9) & 7) as u8,
    })
}

/// 1000 (OR, DIVU, DIVS, SBCD) and 1100 (AND, MULU, MULS, ABCD, EXG) share
/// their layout.
fn line_8_c(op: u16, logic: BinaryOp) -> Option<Instr> {
    let f = Fields::of(op);
    let is_c = logic == BinaryOp::And;
    match f.opmode {
        // Opmode 011 and 111: DIVU and DIVS, or MULU and MULS. The prose of
        // the PRM pages for DIVS and MULS says "data alterable", but their
        // tables list every data mode as for DIVU and MULU: the tables are
        // followed.
        3 | 7 => {
            let src = ea_if(f.ea, Mode::is_data)?;
            let signed = f.opmode == 7;
            Some(if is_c {
                Instr::Mul {
                    signed,
                    src,
                    reg: f.reg9,
                }
            } else {
                Instr::Div {
                    signed,
                    src,
                    reg: f.reg9,
                }
            })
        }
        // Opmode 000-010: <ea> to Dn, data addressing modes.
        0..=2 => Some(Instr::Binary {
            op: logic,
            size: Size::from_field(f.opmode)?,
            reg: f.reg9,
            ea: ea_if(f.ea, Mode::is_data)?,
            to_ea: false,
        }),
        // Opmode 100-110: Dn to <ea>, memory alterable modes. The register
        // modes are other instructions.
        _ => {
            if f.mode <= 1 {
                return match (f.opmode, f.mode, is_c) {
                    // 1x00 rrr 10000 m rrr: SBCD and ABCD.
                    (4, _, _) => Some(Instr::Bcd {
                        subtract: !is_c,
                        src: f.reg0,
                        dst: f.reg9,
                        memory: f.mode == 1,
                    }),
                    // PRM "EXG", opmode field of bits 7-3: 01000 data
                    // registers, 01001 address registers, 10001 data register
                    // and address register.
                    (5, 0, true) => Some(Instr::Exg {
                        kind: Exchange::DataData,
                        rx: f.reg9,
                        ry: f.reg0,
                    }),
                    (5, 1, true) => Some(Instr::Exg {
                        kind: Exchange::AddrAddr,
                        rx: f.reg9,
                        ry: f.reg0,
                    }),
                    (6, 1, true) => Some(Instr::Exg {
                        kind: Exchange::DataAddr,
                        rx: f.reg9,
                        ry: f.reg0,
                    }),
                    // The rest are PACK and UNPK of the MC68020, or nothing.
                    _ => None,
                };
            }
            Some(Instr::Binary {
                op: logic,
                size: Size::from_field(f.opmode)?,
                reg: f.reg9,
                ea: ea_if(f.ea, Mode::is_memory_alterable)?,
                to_ea: true,
            })
        }
    }
}

/// 1001 (SUB, SUBA, SUBX) and 1101 (ADD, ADDA, ADDX) share their layout.
fn line_9_d(op: u16, arith: BinaryOp) -> Option<Instr> {
    let f = Fields::of(op);
    let subtract = arith == BinaryOp::Sub;
    match f.opmode {
        // Opmode 011 word, 111 long: SUBA and ADDA, all addressing modes.
        3 | 7 => Some(Instr::Address {
            op: if subtract {
                AddressOp::Suba
            } else {
                AddressOp::Adda
            },
            size: if f.opmode == 3 {
                Size::Word
            } else {
                Size::Long
            },
            src: f.ea?,
            reg: f.reg9,
        }),
        // Opmode 000-010: <ea> to Dn, all addressing modes (An "word and
        // long only").
        0..=2 => {
            let size = Size::from_field(f.opmode)?;
            Some(Instr::Binary {
                op: arith,
                size,
                reg: f.reg9,
                ea: source_any(f.ea, size)?,
                to_ea: false,
            })
        }
        // Opmode 100-110: SUBX and ADDX where the mode field is 000 or 001,
        // otherwise Dn to <ea>, memory alterable modes.
        _ => {
            let size = Size::from_field(f.opmode)?;
            if f.mode <= 1 {
                return Some(Instr::Extended {
                    subtract,
                    size,
                    src: f.reg0,
                    dst: f.reg9,
                    memory: f.mode == 1,
                });
            }
            Some(Instr::Binary {
                op: arith,
                size,
                reg: f.reg9,
                ea: ea_if(f.ea, Mode::is_memory_alterable)?,
                to_ea: true,
            })
        }
    }
}

/// "All addressing modes", with An for word and long only.
fn source_any(ea: Option<Mode>, size: Size) -> Option<Mode> {
    ea_if(ea, |m| {
        !(size == Size::Byte && matches!(m, Mode::AddrReg(_)))
    })
}

/// 1011: CMP, CMPA, CMPM, EOR.
fn line_b(op: u16) -> Option<Instr> {
    let f = Fields::of(op);
    match f.opmode {
        3 | 7 => Some(Instr::Address {
            op: AddressOp::Cmpa,
            size: if f.opmode == 3 {
                Size::Word
            } else {
                Size::Long
            },
            src: f.ea?,
            reg: f.reg9,
        }),
        0..=2 => {
            let size = Size::from_field(f.opmode)?;
            Some(Instr::Binary {
                op: BinaryOp::Cmp,
                size,
                reg: f.reg9,
                ea: source_any(f.ea, size)?,
                to_ea: false,
            })
        }
        _ => {
            let size = Size::from_field(f.opmode)?;
            if f.mode == 1 {
                // 1011 xxx 1 ss 001 yyy: CMPM (Ay)+,(Ax)+.
                return Some(Instr::Cmpm {
                    size,
                    src: f.reg0,
                    dst: f.reg9,
                });
            }
            // PRM "EOR": data alterable modes.
            Some(Instr::Binary {
                op: BinaryOp::Eor,
                size,
                reg: f.reg9,
                ea: ea_if(f.ea, Mode::is_data_alterable)?,
                to_ea: true,
            })
        }
    }
}

/// 1110: shifts and rotates.
fn line_e(op: u16) -> Option<Instr> {
    let f = Fields::of(op);
    let left = op & 0x0100 != 0;
    let Some(size) = Size::from_field(f.opmode) else {
        // Size field 11: a memory shift, 1110 0kk d 11 <ea>. With bit 11 set
        // these are the bit field instructions of the MC68020.
        if op & 0x0800 != 0 {
            return None;
        }
        return Some(Instr::ShiftMem {
            kind: ShiftKind::from_field(op >> 9),
            left,
            dst: ea_if(f.ea, Mode::is_memory_alterable)?,
        });
    };
    // A register shift: 1110 ccc d ss i kk rrr.
    let count = if op & 0x0020 == 0 {
        // "a value of zero represents a count of eight".
        ShiftCount::Immediate(if f.reg9 == 0 { 8 } else { f.reg9 })
    } else {
        ShiftCount::Register(f.reg9)
    };
    Some(Instr::ShiftReg {
        kind: ShiftKind::from_field(op >> 3),
        left,
        size,
        count,
        reg: f.reg0,
    })
}
