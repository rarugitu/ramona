//! The internal time of each instruction, from the tables of UM20 8.2.
//!
//! The figures are the **cache case** of the tables. An entry such as
//! "12(2/0/1)" is the total number of clock periods and in parentheses the
//! numbers of read, prefetch and write cycles in it. What is wanted here is
//! the total less three clock periods for each read and write cycle, because
//! those cycles take their time when they are made; [`time`] does that
//! subtraction, so that every figure below can be compared with its table.
//!
//! The page given with each table is that of the manual.

use super::super::decode::{BitOp, ImmOp, ShiftKind};

/// The internal time of a table entry `total(reads/0/writes)`.
const fn time(total: u32, reads: u32, writes: u32) -> u32 {
    total - super::CYCLE * (reads + writes)
}

/// The size of a displacement in the full extension word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Displacement {
    Null,
    Word,
    Long,
}

/// The form of an effective address, as far as its time depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// Dn or An.
    Register,
    Immediate,
    Indirect,
    PostInc,
    PreDec,
    Disp,
    AbsShort,
    AbsLong,
    /// (d8,An,Xn) and (d8,PC,Xn): the brief extension word.
    Brief,
    /// (d16,An,Xn) and (d16,PC,Xn): the full extension word with a word
    /// displacement, a base and an index.
    Disp16Index,
    /// Any other full extension word without memory indirection: (B),
    /// (d16,B) and (d32,B) in the tables.
    Full(Displacement),
    /// Memory indirect, with its base displacement and its outer
    /// displacement: ([B],I), ([B],I,d16) and so on.
    MemoryIndirect(Displacement, Displacement),
}

use Displacement::{Long, Null, Word};
use Form::*;

/// Fetch effective address (8-13): the read of the operand is in it.
pub(super) const fn fetch(form: Form, long: bool) -> u32 {
    match form {
        Register => 0,
        Immediate => {
            if long {
                4
            } else {
                2
            }
        }
        Indirect | PostInc | AbsShort | AbsLong => time(4, 1, 0),
        PreDec | Disp => time(5, 1, 0),
        Brief | Disp16Index => time(7, 1, 0),
        Full(Null) => time(7, 1, 0),
        Full(Word) => time(9, 1, 0),
        Full(Long) => time(13, 1, 0),
        MemoryIndirect(Null, Null) => time(12, 2, 0),
        MemoryIndirect(Null, _) => time(14, 2, 0),
        MemoryIndirect(Word, Null) => time(14, 2, 0),
        MemoryIndirect(Word, _) => time(16, 2, 0),
        MemoryIndirect(Long, Null) => time(18, 2, 0),
        MemoryIndirect(Long, _) => time(20, 2, 0),
    }
}

/// Fetch immediate effective address (8-14, 8-15): the fetch of one
/// immediate word, or with `long` of two, and then of the operand.
pub(super) const fn fetch_immediate(form: Form, long: bool) -> u32 {
    let word = match form {
        Register => return if long { 4 } else { 2 },
        // The one row in which #<data>.L takes no longer than #<data>.W.
        Indirect => return time(4, 1, 0),
        Immediate => 4,
        PostInc => time(6, 1, 0),
        PreDec | Disp | AbsShort => time(5, 1, 0),
        AbsLong => time(6, 1, 0),
        Brief | Disp16Index => time(9, 1, 0),
        Full(Null) => time(9, 1, 0),
        Full(Word) => time(11, 1, 0),
        Full(Long) => time(15, 1, 0),
        MemoryIndirect(Null, Null) => time(14, 2, 0),
        MemoryIndirect(Null, _) => time(16, 2, 0),
        MemoryIndirect(Word, Null) => time(16, 2, 0),
        // The row for ([d16,B],I,d32) is missing; it is taken to be the same
        // as with d16, as in the other two groups of rows.
        MemoryIndirect(Word, _) => time(18, 2, 0),
        MemoryIndirect(Long, Null) => time(20, 2, 0),
        MemoryIndirect(Long, _) => time(22, 2, 0),
    };
    if long { word + 2 } else { word }
}

/// Calculate effective address (8-16).
pub(super) const fn calculate(form: Form) -> u32 {
    match form {
        Register | Immediate => 0,
        Indirect | PostInc | PreDec | Disp | AbsShort => 2,
        AbsLong | Brief => 4,
        Disp16Index | Full(Null) => 6,
        Full(Word) => 8,
        Full(Long) => 12,
        MemoryIndirect(Null, Null) => time(11, 1, 0),
        MemoryIndirect(Null, _) => time(13, 1, 0),
        MemoryIndirect(Word, Null) => time(13, 1, 0),
        MemoryIndirect(Word, _) => time(15, 1, 0),
        MemoryIndirect(Long, Null) => time(17, 1, 0),
        MemoryIndirect(Long, _) => time(19, 1, 0),
    }
}

/// Calculate immediate effective address (8-17, 8-18), with one immediate
/// word. (No instruction that uses this table has an immediate long word.)
pub(super) const fn calculate_immediate(form: Form) -> u32 {
    match form {
        Register | Immediate | Indirect => 2,
        // There is no row for -(An), which MOVEM and MOVES do have: it is
        // taken to be as (An)+.
        PostInc | PreDec | Disp | AbsShort | AbsLong => 4,
        Brief => 6,
        Disp16Index | Full(Null) => 8,
        Full(Word) => 10,
        Full(Long) => 14,
        MemoryIndirect(Null, Null) => time(13, 1, 0),
        MemoryIndirect(Null, _) => time(15, 1, 0),
        MemoryIndirect(Word, Null) => time(15, 1, 0),
        MemoryIndirect(Word, _) => time(17, 1, 0),
        MemoryIndirect(Long, Null) => time(19, 1, 0),
        MemoryIndirect(Long, _) => time(21, 1, 0),
    }
}

/// Jump effective address (8-19).
pub(super) const fn jump(form: Form) -> u32 {
    match form {
        Register | Immediate | PostInc | PreDec => 0,
        Indirect | AbsShort | AbsLong => 2,
        Disp => 4,
        Brief | Disp16Index | Full(Null) => 6,
        Full(Word) => 8,
        Full(Long) => 12,
        MemoryIndirect(..) => calculate(form),
    }
}

/// What MOVE adds to the fetch of its source (8-20 to 8-25). The table has
/// one row for each source and one column for each destination; it is the sum
/// of the source's fetch and of a part that depends on the destination and,
/// by a little, on whether the source is in memory.
pub(super) const fn move_to(form: Form, from_memory: bool) -> u32 {
    match form {
        // Rn,Rn: 2(0/0/0).
        Register | Immediate => 2,
        // MOVE (An),(An) is 7(1/0/1), MOVE Rn,(An) 4(0/0/1); an absolute long
        // destination takes two more.
        Indirect | PostInc | AbsShort if from_memory => time(3, 0, 1),
        PreDec | Disp if from_memory => time(3, 0, 1),
        Indirect | PostInc | AbsShort => time(4, 0, 1),
        PreDec | Disp => time(5, 0, 1),
        AbsLong if from_memory => time(5, 0, 1),
        AbsLong => time(6, 0, 1),
        Brief => time(5, 0, 1),
        Full(Null) => time(6, 0, 1),
        Disp16Index => time(7, 0, 1),
        Full(Word) => time(8, 0, 1),
        Full(Long) => time(12, 0, 1),
        MemoryIndirect(Null, Null) => time(10, 1, 1),
        MemoryIndirect(Null, Word) => time(12, 1, 1),
        MemoryIndirect(Null, Long) => time(13, 1, 1),
        MemoryIndirect(Word, Null) => time(12, 1, 1),
        MemoryIndirect(Word, Word) => time(14, 1, 1),
        MemoryIndirect(Word, Long) => time(15, 1, 1),
        MemoryIndirect(Long, Null) => time(16, 1, 1),
        MemoryIndirect(Long, Word) => time(18, 1, 1),
        MemoryIndirect(Long, Long) => time(19, 1, 1),
    }
}

/// Special-purpose MOVE (8-29).
pub(super) mod special {
    use super::time;

    pub const EXG: u32 = 2;
    pub const FROM_CONTROL: u32 = 6;
    pub const TO_CONTROL: u32 = 12;
    /// "MOVE PSW,Rn": from SR and from CCR.
    pub const FROM_STATUS_TO_REGISTER: u32 = 4;
    pub const FROM_STATUS_TO_MEMORY: u32 = time(5, 0, 1);
    pub const TO_CCR: u32 = 4;
    pub const TO_SR: u32 = 8;
    pub const MOVEM_TO_MEMORY: u32 = 4;
    /// 8 + 4n (n/0/0): one clock period beside each read.
    pub const MOVEM_TO_REGISTERS: u32 = 8;
    pub const MOVEP_TO_MEMORY: u32 = time(11, 0, 2);
    pub const MOVEP_TO_REGISTER: u32 = time(12, 2, 0);
    pub const MOVES_TO_REGISTER: u32 = time(7, 1, 0);
    pub const MOVES_TO_MEMORY: u32 = time(5, 0, 1);
    pub const USP: u32 = 2;
    pub const SWAP: u32 = 4;
}

/// Arithmetic and logical instructions (8-30).
pub(super) mod arithmetic {
    use super::time;

    pub const TO_REGISTER: u32 = 2;
    pub const TO_MEMORY: u32 = time(4, 0, 1);
    pub const CMPA: u32 = 4;
    /// For multiplication and division the table gives the longest time;
    /// that it can be shorter for some operands it says, but not for which.
    pub const MULTIPLY_WORD: u32 = 27;
    pub const DIVU_WORD: u32 = 44;
    pub const DIVS_WORD: u32 = 56;
    pub const MULTIPLY_LONG: u32 = 43;
    pub const DIVU_LONG: u32 = 78;
    pub const DIVS_LONG: u32 = 90;
    pub const CMP2: u32 = time(18, 1, 0);
}

/// Immediate arithmetic and logical instructions (8-31).
pub(super) const fn immediate(op: ImmOp, register: bool) -> u32 {
    if register || matches!(op, ImmOp::Cmpi) {
        2
    } else {
        time(4, 0, 1)
    }
}

pub(super) const MOVEQ: u32 = 2;

/// ADDQ, SUBQ (8-31).
pub(super) const fn quick(register: bool) -> u32 {
    if register { 2 } else { time(4, 0, 1) }
}

/// Binary-coded decimal and extended instructions (8-32). The memory forms
/// include their operand addresses.
pub(super) mod extended {
    use super::time;

    pub const DECIMAL_REGISTER: u32 = 4;
    pub const DECIMAL_MEMORY: u32 = time(16, 2, 1);
    pub const REGISTER: u32 = 2;
    pub const MEMORY: u32 = time(12, 2, 1);
    pub const CMPM: u32 = time(9, 2, 0);
    pub const PACK_REGISTER: u32 = 6;
    pub const UNPK_REGISTER: u32 = 8;
    pub const PACK_MEMORY: u32 = time(13, 1, 1);
}

/// Single operand instructions (8-33).
pub(super) mod single {
    use super::time;

    /// CLR, NEG, NEGX, NOT.
    pub const REGISTER: u32 = 2;
    pub const MEMORY: u32 = time(4, 0, 1);
    pub const EXT: u32 = 4;
    pub const NBCD: u32 = 6;
    /// UNDOCUMENTED: the table has no row for NBCD in memory. Taken to be
    /// as in a register, with the write in it.
    pub const NBCD_MEMORY: u32 = time(6, 0, 1);
    pub const SCC: u32 = 4;
    pub const SCC_MEMORY: u32 = time(6, 0, 1);
    pub const TAS: u32 = 4;
    pub const TAS_MEMORY: u32 = time(12, 1, 1);
    pub const TST: u32 = 2;
}

/// Shifts and rotates of a register (8-34): the count does not matter.
pub(super) const fn shift_register(kind: ShiftKind, left: bool, dynamic: bool) -> u32 {
    match kind {
        ShiftKind::Logical => {
            if dynamic {
                6
            } else {
                4
            }
        }
        ShiftKind::Arithmetic => {
            if left {
                8
            } else {
                6
            }
        }
        ShiftKind::Rotate => 8,
        ShiftKind::RotateExtend => 12,
    }
}

/// Shifts and rotates of memory (8-34).
pub(super) const fn shift_memory(kind: ShiftKind, left: bool) -> u32 {
    match kind {
        ShiftKind::Arithmetic if left => time(6, 0, 1),
        ShiftKind::Rotate => time(7, 0, 1),
        _ => time(5, 0, 1),
    }
}

/// Bit manipulation instructions (8-35).
pub(super) const fn bit(op: BitOp, register: bool) -> u32 {
    if register || matches!(op, BitOp::Btst) {
        4
    } else {
        time(4, 0, 1)
    }
}

/// Bit field instructions (8-36): in a register, in up to four bytes of
/// memory, in five bytes.
pub(super) mod field {
    use super::super::decode::Field;
    use super::time;

    pub const fn time_of(field: Field, bytes: u32) -> u32 {
        let (register, four, five) = match field {
            Field::Test => (6, time(11, 1, 0), time(15, 2, 0)),
            Field::Change | Field::Clear | Field::Set => (12, time(16, 1, 1), time(24, 2, 2)),
            Field::ExtractSigned | Field::ExtractUnsigned => (8, time(13, 1, 0), time(18, 2, 0)),
            Field::Insert => (10, time(14, 1, 1), time(20, 2, 2)),
            Field::FindFirstOne => (18, time(24, 1, 0), time(32, 2, 0)),
        };
        match bytes {
            0 => register,
            1..=4 => four,
            _ => five,
        }
    }
}

/// Conditional branch instructions (8-37).
pub(super) mod branch {
    pub const TAKEN: u32 = 6;
    pub const NOT_TAKEN_BYTE: u32 = 4;
    pub const NOT_TAKEN: u32 = 6;
    pub const DBCC_TAKEN: u32 = 6;
    pub const DBCC_EXPIRED: u32 = 10;
    pub const DBCC_TRUE: u32 = 6;
}

/// Control instructions (8-38).
pub(super) mod control {
    use super::time;

    pub const LOGIC_TO_STATUS: u32 = 12;
    pub const BSR: u32 = time(7, 0, 1);
    pub const CALLM: u32 = time(30, 2, 6);
    pub const CALLM_TYPE_1: u32 = time(50, 5, 8);
    pub const CALLM_STACK_COPY: u32 = time(65, 7, 8);
    pub const CAS: u32 = time(15, 1, 1);
    pub const CAS_UNEQUAL: u32 = time(12, 1, 0);
    pub const CAS2: u32 = time(25, 2, 2);
    pub const CAS2_UNEQUAL: u32 = time(22, 2, 0);
    pub const CHK: u32 = 8;
    pub const CHK2: u32 = time(18, 2, 0);
    pub const JMP: u32 = 4;
    pub const JSR: u32 = time(5, 0, 1);
    pub const LEA: u32 = 2;
    pub const LINK_WORD: u32 = time(5, 0, 1);
    pub const LINK_LONG: u32 = time(6, 0, 1);
    pub const NOP: u32 = 2;
    pub const PEA: u32 = time(5, 0, 1);
    pub const RTD: u32 = time(10, 1, 0);
    pub const RTM: u32 = time(19, 4, 0);
    pub const RTM_TYPE_1: u32 = time(32, 6, 1);
    pub const RTR: u32 = time(14, 2, 0);
    pub const RTS: u32 = time(10, 1, 0);
    pub const UNLK: u32 = time(6, 1, 0);
}

/// Exception-related instructions and operations (8-39), and save and
/// restore operations (8-40).
pub(super) mod exception {
    use super::time;

    pub const BKPT: u32 = time(10, 1, 0);
    pub const INTERRUPT: u32 = time(26, 2, 4);
    pub const INTERRUPT_FROM_MASTER: u32 = time(41, 2, 8);
    /// The RESET instruction.
    pub const RESET_INSTRUCTION: u32 = 518;
    pub const STOP: u32 = 8;
    pub const TRACE: u32 = time(25, 1, 5);
    /// TRAP #n, illegal instruction, A-line, F-line, privilege violation.
    pub const FOUR_WORD: u32 = time(20, 1, 4);
    /// TRAPcc and TRAPV. UNDOCUMENTED: the table has no rows for CHK, CHK2
    /// and division by zero, which make the same frame; they are taken to
    /// take the same time.
    pub const SIX_WORD: u32 = time(25, 1, 5);
    /// TRAPcc without a trap, by the number of its operand words; TRAPV is
    /// as TRAPcc without an operand.
    pub const NO_TRAP: [u32; 3] = [4, 6, 8];
    pub const SHORT_BUS_FAULT: u32 = time(43, 1, 10);
    pub const LONG_BUS_FAULT: u32 = time(79, 1, 24);
    /// UNDOCUMENTED: the time of the reset exception. Only its four bus
    /// cycles are counted.
    pub const RESET: u32 = 0;

    pub const RTE: u32 = time(21, 4, 0);
    pub const RTE_THROWAWAY: u32 = time(16, 4, 0);
    pub const RTE_COPROCESSOR: u32 = time(32, 7, 0);
    pub const RTE_SHORT_BUS_FAULT: u32 = time(43, 10, 0);
    pub const RTE_LONG_BUS_FAULT: u32 = time(92, 24, 0);
}
