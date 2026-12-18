//! Idle clock periods of every instruction and exception.
//!
//! The manuals give, for each instruction and addressing mode, the total
//! number of clock periods together with the number of read and write bus
//! cycles, written `n(r/w)`, and they state that a bus cycle takes four clock
//! periods (UM section 8, introduction). What is left over, `n - 4(r + w)`,
//! is time in which "the bus is idle ... during which the processor completes
//! the internal operations required for the instruction". The processor
//! performs the bus cycles itself; this module only supplies the idle part,
//! which the processor reports through [`Bus::idle`](crate::bus::Bus::idle).
//!
//! The figures are written here as they stand in the tables, through
//! [`idle`], so that each can be checked against the manual by eye.
//!
//! # Sources and their state
//!
//! - **UM**: "M68000 8-/16-/32-Bit Microprocessors User's Manual", section 8,
//!   "16-Bit Instruction Execution Times", Tables 8-1 to 8-14.
//! - **DS**: the 1983 MC68000 data sheet, section 7.2, Tables 7-3 to 7-16,
//!   which carry the same data.
//!
//! Both are OCR texts. In the UM text only Table 8-1 (effective address),
//! Table 8-3 (move long), most of Table 8-10 (MOVEM rows) and Table 8-13
//! (MOVEP) are readable; Tables 8-4 to 8-9, 8-11, 8-12 and 8-14 are
//! unreadable apart from stray entries and their footnotes. In the DS text
//! Table 7-3 is unreadable, and Tables 7-4 and 7-5 are partly readable; the
//! other tables are readable. Each function below names the table its
//! figures come from, and says so where a figure could not be read in either
//! text or where a readable figure is not followed.
//!
//! # What the tables do not say
//!
//! The tables give totals. They do not say where inside an instruction the
//! idle periods fall, so the point at which the processor reports them (in
//! `execute.rs`) is a reasoned choice, not documented behaviour.

use super::decode::{AddressOp, BinaryOp, BitOp, ImmOp, Mode, Size, UnaryOp};

/// The idle part of a table entry `clocks(reads/writes)`.
#[must_use]
pub const fn idle(clocks: u32, reads: u32, writes: u32) -> u32 {
    clocks - 4 * (reads + writes)
}

/// Effective address calculation, where the tables say "add effective address
/// calculation time".
///
/// UM Table 8-1 (readable; DS Table 7-3 is not). Byte and word, then long:
///
/// | mode        | byte, word | long     |
/// |-------------|-----------|----------|
/// | Dn, An      | 0(0/0)    | 0(0/0)   |
/// | (An)        | 4(1/0)    | 8(2/0)   |
/// | (An)+       | 4(1/0)    | 8(2/0)   |
/// | -(An)       | 6(1/0)    | 10(2/0)  |
/// | (d16,An)    | 8(2/0)    | 12(3/0)  |
/// | (d8,An,Xn)  | 10(2/0)   | 14(3/0)  |
/// | (xxx).W     | 8(2/0)    | 12(3/0)  |
/// | (xxx).L     | 12(3/0)   | 16(4/0)  |
/// | (d16,PC)    | 8(2/0)    | 12(3/0)  |
/// | (d8,PC,Xn)  | 10(2/0)   | 14(3/0)  |
/// | `#<data>`   | 4(1/0)    | 8(2/0)   |
///
/// Not readable in the UM text and filled in from the move tables, which
/// are sums of these entries: the register rows (blank in the OCR; MOVE
/// Dn,Dn is 4(1/0), the bare instruction fetch), the long column of (An)+
/// (one of the two "8(2/0)" of the (An) and (An)+ rows is missing), and the
/// long column of (xxx).L and (d16,PC) (UM Table 8-3: MOVE.L (xxx).L,Dn is
/// 20(5/0) and MOVE.L (d16,PC),Dn is 16(4/0), each 4(1/0) more than the
/// entry here).
///
/// The idle time is the same for both sizes: two clock periods for the
/// predecrement and for the index.
#[must_use]
pub const fn effective_address(mode: Mode) -> u32 {
    match mode {
        Mode::PreDec(_) => idle(6, 1, 0),
        Mode::Index(_) | Mode::PcIndex => idle(10, 2, 0),
        Mode::DataReg(_)
        | Mode::AddrReg(_)
        | Mode::Indirect(_)
        | Mode::PostInc(_)
        | Mode::Disp(_)
        | Mode::AbsShort
        | Mode::AbsLong
        | Mode::PcDisp
        | Mode::Immediate => 0,
    }
}

/// The destination of MOVE.
///
/// UM Tables 8-2 and 8-3, DS Tables 7-4 and 7-5. Every readable entry of the
/// four tables is the sum of 4(1/0) for the instruction, the effective
/// address calculation of the source, and for the destination (byte and
/// word, then long):
///
/// | destination | byte, word | long     |
/// |-------------|-----------|----------|
/// | Dn, An      | 0(0/0)    | 0(0/0)   |
/// | (An)        | 4(0/1)    | 8(0/2)   |
/// | (An)+       | 4(0/1)    | 8(0/2)   |
/// | -(An)       | 4(0/1)    | 8(0/2)   |
/// | (d16,An)    | 8(1/1)    | 12(1/2)  |
/// | (d8,An,Xn)  | 10(1/1)   | 14(1/2)  |
/// | (xxx).W     | 8(1/1)    | 12(1/2)  |
/// | (xxx).L     | 12(2/1)   | 16(2/2)  |
///
/// (first row of each table: `MOVE Dn,<ea>`). Unlike a source, a predecrement
/// destination costs no idle time.
///
/// The long table is readable in the UM text nearly in full and is tested
/// entry by entry in `tests/cpu_timing.rs`. Of the byte and word table only
/// 47 of 108 entries are readable in either text; those are tested as
/// printed and the others through the long table.
///
/// One entry is not followed: the UM text has "32(5/2" for MOVE.L
/// (d16,PC),(xxx).L, and DS is unreadable there. That instruction has four
/// words and reads a long operand, six read cycles, as the rows (d16,An)
/// and (xxx).W have it with the same total; 32(6/2) is what happens here.
#[must_use]
pub const fn move_destination(mode: Mode) -> u32 {
    match mode {
        Mode::Index(_) => idle(10, 1, 1),
        _ => 0,
    }
}

/// True where the effective address is "register direct or immediate", the
/// condition of the `**` note of Table 8-4.
const fn register_or_immediate(mode: Mode) -> bool {
    matches!(mode, Mode::DataReg(_) | Mode::AddrReg(_) | Mode::Immediate)
}

/// ADD, SUB, AND, OR, CMP, EOR with a data register as the destination, on
/// top of the effective address calculation.
///
/// DS Table 7-6 (UM Table 8-4 is unreadable but for the long row of SUB,
/// "6(1/0)+** 6(1/0)+** 12(1/2)+", which agrees, and the footnotes):
///
/// | instruction | size       | `op <ea>,Dn` |
/// |-------------|-----------|-------------|
/// | ADD, SUB    | byte, word | 4(1/0)+     |
/// |             | long       | 6(1/0)+**   |
/// | AND, OR     | byte, word | 4(1/0)+     |
/// |             | long       | 6(1/0)+**   |
/// | CMP         | byte, word | 4(1/0)+     |
/// |             | long       | 6(1/0)+     |
///
/// "** The base time of six clock periods is increased to eight if the
/// effective address mode is register direct or immediate".
#[must_use]
pub const fn binary_to_register(op: BinaryOp, size: Size, src: Mode) -> u32 {
    match size {
        Size::Byte | Size::Word => idle(4, 1, 0),
        Size::Long => match op {
            BinaryOp::Cmp => idle(6, 1, 0),
            _ if register_or_immediate(src) => idle(8, 1, 0),
            _ => idle(6, 1, 0),
        },
    }
}

/// ADD, SUB, AND, OR, EOR with the effective address as the destination.
///
/// DS Table 7-6: `op Dn,<M>` is 8(1/1)+ for byte and word and 12(1/2)+ for
/// long. EOR to a data register ("*** Only available effective address mode
/// is data register direct") is 4(1/0) for byte and word and 8(1/0) for long.
#[must_use]
pub const fn binary_to_ea(size: Size, dst: Mode) -> u32 {
    match (dst, size) {
        (Mode::DataReg(_), Size::Byte | Size::Word) => idle(4, 1, 0),
        (Mode::DataReg(_), Size::Long) => idle(8, 1, 0),
        (_, Size::Byte | Size::Word) => idle(8, 1, 1),
        (_, Size::Long) => idle(12, 1, 2),
    }
}

/// ADDA, SUBA, CMPA, on top of the effective address calculation.
///
/// DS Table 7-6, column `op <ea>,An`: ADD and SUB 8(1/0)+ for word and
/// 6(1/0)+** for long (eight for register direct or immediate, as above);
/// CMP 6(1/0)+ for both sizes.
#[must_use]
pub const fn address(op: AddressOp, size: Size, src: Mode) -> u32 {
    match (op, size) {
        (AddressOp::Cmpa, _) => idle(6, 1, 0),
        (_, Size::Long) if !register_or_immediate(src) => idle(6, 1, 0),
        _ => idle(8, 1, 0),
    }
}

/// MULU and MULS, on top of the effective address calculation.
///
/// DS Table 7-6 gives the maximum, 70(1/0)+, and the note under it (also
/// readable in UM Table 8-4) gives the exact time: "The multiply algorithm
/// requires 38+2n clocks where n is defined as: MULU: n = the number of ones
/// in the \<ea>. MULS: n = concatenate the \<ea> with a zero as the LSB; n is
/// the resultant number of 10 or 01 patterns in the 17-bit source; i.e.,
/// worst case happens when the source is $5555." (The DS text prints "MULU"
/// before both definitions; the UM text has "MULS" before the second.)
#[must_use]
pub const fn multiply(signed: bool, source: u16) -> u32 {
    let n = if signed {
        // Adjacent bits of the 17-bit value that differ.
        ((source << 1) ^ source).count_ones()
    } else {
        source.count_ones()
    };
    idle(38 + 2 * n, 1, 0)
}

/// DIVU and DIVS, on top of the effective address calculation.
///
/// DS Table 7-6: DIVU 140(1/0)+* and DIVS 158(1/0)+*, "* indicates maximum
/// value". The manuals give no formula, only "The divide algorithm used by
/// the MC68000 provides less than 10% difference between the best and worst
/// case timings". The maximum is used for every division, including one that
/// overflows.
#[must_use]
pub const fn divide(signed: bool) -> u32 {
    if signed {
        idle(158, 1, 0)
    } else {
        idle(140, 1, 0)
    }
}

/// ADDI, SUBI, ANDI, ORI, EORI, CMPI, on top of the effective address
/// calculation for a memory destination.
///
/// DS Table 7-7 (UM Table 8-5 is unreadable):
///
/// | instruction            | size       | op #,Dn  | op #,M     |
/// |------------------------|-----------|----------|------------|
/// | ADDI, SUBI, ANDI, ORI, EORI | byte, word | 8(2/0) | 12(2/1)+ |
/// |                        | long       | 16(3/0)  | 20(3/2)+   |
/// | CMPI                   | byte, word | 8(2/0)   | 8(2/0)+    |
/// |                        | long       | 14(3/0)  | 12(3/0)+   |
///
/// The DS text prints the long memory entry of ANDI as "20(3/1)+" where the
/// four sister instructions have "20(3/2)+". A long word is written in two
/// bus cycles, so the entry is read as 20(3/2); the total is the same.
#[must_use]
pub const fn immediate(op: ImmOp, size: Size, dst: Mode) -> u32 {
    let to_register = dst.is_register();
    match (op, size, to_register) {
        (ImmOp::Cmpi, Size::Long, true) => idle(14, 3, 0),
        (ImmOp::Cmpi, Size::Long, false) => idle(12, 3, 0),
        (ImmOp::Cmpi, _, _) => idle(8, 2, 0),
        (_, Size::Long, true) => idle(16, 3, 0),
        (_, Size::Long, false) => idle(20, 3, 2),
        (_, _, true) => idle(8, 2, 0),
        (_, _, false) => idle(12, 2, 1),
    }
}

/// ADDQ and SUBQ, on top of the effective address calculation for a memory
/// destination.
///
/// DS Table 7-7: byte and word 4(1/0) to Dn, 8(1/0) to An ("word only"),
/// 8(1/1)+ to memory; long 8(1/0) to Dn, 8(1/0) to An, 12(1/2)+ to memory.
#[must_use]
pub const fn quick(size: Size, dst: Mode) -> u32 {
    match (dst, size) {
        (Mode::AddrReg(_), _) => idle(8, 1, 0),
        (Mode::DataReg(_), Size::Long) => idle(8, 1, 0),
        (Mode::DataReg(_), _) => idle(4, 1, 0),
        (_, Size::Long) => idle(12, 1, 2),
        (_, _) => idle(8, 1, 1),
    }
}

/// CLR, NEG, NEGX, NOT, on top of the effective address calculation.
///
/// DS Table 7-8 (UM Table 8-6 is unreadable): byte and word 4(1/0) for a
/// register and 8(1/1)+ for memory; long 6(1/0) and 12(1/2)+.
///
/// The memory figures add the effective address calculation, which includes
/// the read of the operand: CLR reads its operand before it clears it.
#[must_use]
pub const fn unary(_op: UnaryOp, size: Size, dst: Mode) -> u32 {
    match (dst.is_register(), size) {
        (true, Size::Long) => idle(6, 1, 0),
        (true, _) => idle(4, 1, 0),
        (false, Size::Long) => idle(12, 1, 2),
        (false, _) => idle(8, 1, 1),
    }
}

/// NBCD. DS Table 7-8: 6(1/0) for a register, 8(1/1)+ for memory.
#[must_use]
pub const fn nbcd(dst: Mode) -> u32 {
    if dst.is_register() {
        idle(6, 1, 0)
    } else {
        idle(8, 1, 1)
    }
}

/// Scc. DS Table 7-8: for a register 4(1/0) when the condition is false and
/// 6(1/0) when it is true; for memory 8(1/1)+ either way.
#[must_use]
pub const fn scc(dst: Mode, condition_true: bool) -> u32 {
    match (dst.is_register(), condition_true) {
        (true, true) => idle(6, 1, 0),
        (true, false) => idle(4, 1, 0),
        (false, _) => idle(8, 1, 1),
    }
}

/// TAS. DS Table 7-8: 4(1/0) for a register, 10(1/1)+ for memory.
#[must_use]
pub const fn tas(dst: Mode) -> u32 {
    if dst.is_register() {
        idle(4, 1, 0)
    } else {
        idle(10, 1, 1)
    }
}

/// TST. DS Table 7-8: 4(1/0) for a register and 4(1/0)+ for memory, all
/// sizes.
#[must_use]
pub const fn tst() -> u32 {
    idle(4, 1, 0)
}

/// A shift or rotate of a register by `count` bits.
///
/// DS Table 7-9 (UM Table 8-7 is unreadable): for ASR/ASL, LSR/LSL, ROR/ROL
/// and ROXR/ROXL alike, byte and word 6+2n(1/0) and long 8+2n(1/0), "n is
/// the shift or rotate count".
#[must_use]
pub const fn shift_register(size: Size, count: u32) -> u32 {
    match size {
        Size::Byte | Size::Word => idle(6 + 2 * count, 1, 0),
        Size::Long => idle(8 + 2 * count, 1, 0),
    }
}

/// A shift or rotate of a word in memory. DS Table 7-9: 8(1/1)+.
#[must_use]
pub const fn shift_memory() -> u32 {
    idle(8, 1, 1)
}

/// BTST, BCHG, BCLR, BSET, on top of the effective address calculation.
///
/// DS Table 7-10 (UM Table 8-8 is unreadable). Dynamic is the bit number in
/// a register, static the bit number in the instruction:
///
/// | instruction | dynamic, register | dynamic, memory | static, register | static, memory |
/// |-------------|-------------------|-----------------|------------------|----------------|
/// | BCHG        | 8(1/0)*           | 8(1/1)+         | 12(2/0)*         | 12(2/1)+       |
/// | BCLR        | 10(1/0)*          | 8(1/1)+         | 14(2/0)*         | 12(2/1)+       |
/// | BSET        | 8(1/0)*           | 8(1/1)+         | 12(2/0)*         | 12(2/1)+       |
/// | BTST        | 6(1/0)            | 4(1/0)+         | 10(2/0)          | 8(2/0)+        |
///
/// "* indicates maximum value". The manuals do not say what the time of
/// BCHG, BCLR and BSET on a register depends on, so the maximum is used
/// always.
#[must_use]
pub const fn bit(op: BitOp, is_static: bool, dst: Mode) -> u32 {
    if !dst.is_register() {
        return match (op, is_static) {
            (BitOp::Btst, false) => idle(4, 1, 0),
            (BitOp::Btst, true) => idle(8, 2, 0),
            (_, false) => idle(8, 1, 1),
            (_, true) => idle(12, 2, 1),
        };
    }
    match (op, is_static) {
        (BitOp::Btst, false) => idle(6, 1, 0),
        (BitOp::Btst, true) => idle(10, 2, 0),
        (BitOp::Bclr, false) => idle(10, 1, 0),
        (BitOp::Bclr, true) => idle(14, 2, 0),
        (BitOp::Bchg | BitOp::Bset, false) => idle(8, 1, 0),
        (BitOp::Bchg | BitOp::Bset, true) => idle(12, 2, 0),
    }
}

/// Bcc, BRA, BSR and DBcc. DS Table 7-11 (UM Table 8-9 is unreadable):
///
/// | instruction | displacement | branch taken | branch not taken |
/// |-------------|--------------|--------------|------------------|
/// | Bcc         | byte         | 10(2/0)      | 8(1/0)           |
/// |             | word         | 10(2/0)      | 12(2/0)          |
/// | BRA         | byte, word   | 10(2/0)      | -                |
/// | BSR         | byte, word   | 18(2/2)      | -                |
/// | DBcc        | cc true      | -            | 12(2/0)          |
/// |             | cc false     | 10(2/0)      | 14(3/0)          |
pub mod branch {
    use super::idle;

    /// Bcc and BRA, branch taken.
    pub const TAKEN: u32 = idle(10, 2, 0);
    /// Bcc with a byte displacement, branch not taken.
    pub const NOT_TAKEN_BYTE: u32 = idle(8, 1, 0);
    /// Bcc with a word displacement, branch not taken.
    pub const NOT_TAKEN_WORD: u32 = idle(12, 2, 0);
    /// BSR.
    pub const BSR: u32 = idle(18, 2, 2);
    /// DBcc, condition true.
    pub const DBCC_CONDITION_TRUE: u32 = idle(12, 2, 0);
    /// DBcc, condition false, counter not yet -1: branch taken.
    pub const DBCC_TAKEN: u32 = idle(10, 2, 0);
    /// DBcc, condition false, counter now -1: branch not taken.
    pub const DBCC_EXPIRED: u32 = idle(14, 3, 0);
}

/// JMP. DS Table 7-12 (the row is unreadable in UM Table 8-10):
/// (An) 8(2/0), (d16,An) 10(2/0), (d8,An,Xn) 14(3/0), (xxx).W 10(2/0),
/// (xxx).L 12(3/0), (d16,PC) 10(2/0), (d8,PC,Xn) 14(3/0).
#[must_use]
pub const fn jmp(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(10, 2, 0),
        Mode::Index(_) | Mode::PcIndex => idle(14, 3, 0),
        Mode::AbsLong => idle(12, 3, 0),
        _ => idle(8, 2, 0),
    }
}

/// JSR. DS Table 7-12: (An) 16(2/2), (d16,An) 18(2/2), (d8,An,Xn) 22(2/2),
/// (xxx).W 18(2/2), (xxx).L 20(3/2), (d16,PC) 18(2/2), (d8,PC,Xn) 22(2/2).
#[must_use]
pub const fn jsr(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(18, 2, 2),
        Mode::Index(_) | Mode::PcIndex => idle(22, 2, 2),
        Mode::AbsLong => idle(20, 3, 2),
        _ => idle(16, 2, 2),
    }
}

/// LEA. DS Table 7-12: (An) 4(1/0), (d16,An) 8(2/0), (d8,An,Xn) 12(2/0),
/// (xxx).W 8(2/0), (xxx).L 12(3/0), (d16,PC) 8(2/0), (d8,PC,Xn) 12(2/0).
#[must_use]
pub const fn lea(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(8, 2, 0),
        Mode::Index(_) | Mode::PcIndex => idle(12, 2, 0),
        Mode::AbsLong => idle(12, 3, 0),
        _ => idle(4, 1, 0),
    }
}

/// PEA. DS Table 7-12: (An) 12(1/2), (d16,An) 16(2/2), (d8,An,Xn) 20(2/2),
/// (xxx).W 16(2/2), (xxx).L 20(3/2), (d16,PC) 16(2/2), (d8,PC,Xn) 20(2/2).
#[must_use]
pub const fn pea(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(16, 2, 2),
        Mode::Index(_) | Mode::PcIndex => idle(20, 2, 2),
        Mode::AbsLong => idle(20, 3, 2),
        _ => idle(12, 1, 2),
    }
}

/// MOVEM, for any number of registers `n`.
///
/// DS Table 7-12, readable in both texts (UM Table 8-10 with OCR slips).
/// Memory to registers, word: (An) and (An)+ 12+4n (3+n/0), (d16,An) 16+4n
/// (4+n/0), (d8,An,Xn) 18+4n (4+n/0), (xxx).W 16+4n (4+n/0), (xxx).L 20+4n
/// (5+n/0), (d16,PC) 16+4n (4+n/0), (d8,PC,Xn) 18+4n (4+n/0); long has 8n
/// and 2n in place of 4n and n. Registers to memory, word: (An) and -(An)
/// 8+4n (2/n), (d16,An) 12+4n (3/n), (d8,An,Xn) 14+4n (3/n), (xxx).W 12+4n
/// (3/n), (xxx).L 16+4n (4/n); long has 8n and 2n.
///
/// In every entry the idle time is nothing but the two clock periods of the
/// index. The memory to register figures have one read more than the
/// instruction words, the operands and the next fetch account for: see
/// `execute.rs`.
#[must_use]
pub const fn movem(mode: Mode) -> u32 {
    match mode {
        Mode::Index(_) | Mode::PcIndex => idle(18, 4, 0),
        _ => 0,
    }
}

/// ADDX and SUBX. DS Table 7-13 (UM Table 8-11 is unreadable but for the
/// entry "Byte, Word 4(1/0) 18(3/1)", which agrees): byte and word 4(1/0)
/// between registers and 18(3/1) between memory operands; long 8(1/0) and
/// 30(5/2).
#[must_use]
pub const fn extended(size: Size, memory: bool) -> u32 {
    match (memory, size) {
        (false, Size::Long) => idle(8, 1, 0),
        (false, _) => idle(4, 1, 0),
        (true, Size::Long) => idle(30, 5, 2),
        (true, _) => idle(18, 3, 1),
    }
}

/// ABCD and SBCD. DS Table 7-13: 6(1/0) between registers, 18(3/1) between
/// memory operands.
#[must_use]
pub const fn bcd(memory: bool) -> u32 {
    if memory {
        idle(18, 3, 1)
    } else {
        idle(6, 1, 0)
    }
}

/// CMPM. DS Table 7-13: byte and word 12(3/0), long 20(5/0).
#[must_use]
pub const fn cmpm(size: Size) -> u32 {
    match size {
        Size::Long => idle(20, 5, 0),
        _ => idle(12, 3, 0),
    }
}

/// The instructions of DS Table 7-14, "Miscellaneous Instruction Execution
/// Times". UM Table 8-12 is unreadable but for a column of figures without
/// their rows.
pub mod misc {
    use super::idle;

    /// ANDI, EORI, ORI to CCR and to SR: 20(3/0).
    pub const LOGIC_TO_STATUS: u32 = idle(20, 3, 0);
    /// CHK, no trap: 10(1/0)+.
    pub const CHK: u32 = idle(10, 1, 0);
    /// MOVE from SR to a register: 6(1/0).
    pub const MOVE_FROM_SR_REGISTER: u32 = idle(6, 1, 0);
    /// MOVE from SR to memory: 8(1/1)+.
    pub const MOVE_FROM_SR_MEMORY: u32 = idle(8, 1, 1);
    /// MOVE to CCR and MOVE to SR: 12(2/0), plus the effective address.
    pub const MOVE_TO_STATUS: u32 = idle(12, 2, 0);
    /// EXG: 6(1/0).
    pub const EXG: u32 = idle(6, 1, 0);
    /// EXT, word and long: 4(1/0).
    pub const EXT: u32 = idle(4, 1, 0);
    /// LINK: 16(2/2).
    pub const LINK: u32 = idle(16, 2, 2);
    /// MOVE from USP and MOVE to USP: 4(1/0).
    pub const MOVE_USP: u32 = idle(4, 1, 0);
    /// NOP: 4(1/0).
    pub const NOP: u32 = idle(4, 1, 0);
    /// RESET: 132(1/0). The reset line is asserted for 124 of these clock
    /// periods (UM 5.5; PRM "RESET").
    pub const RESET: u32 = idle(132, 1, 0);
    /// RTE: 20(5/0).
    pub const RTE: u32 = idle(20, 5, 0);
    /// RTR: 20(5/0).
    pub const RTR: u32 = idle(20, 5, 0);
    /// RTS: 16(4/0).
    pub const RTS: u32 = idle(16, 4, 0);
    /// STOP: 4(0/0).
    pub const STOP: u32 = idle(4, 0, 0);
    /// SWAP: 4(1/0).
    pub const SWAP: u32 = idle(4, 1, 0);
    /// TRAPV, no trap: 4(1/0).
    pub const TRAPV: u32 = idle(4, 1, 0);
    /// UNLK: 12(3/0).
    pub const UNLK: u32 = idle(12, 3, 0);
    /// MOVEP (DS Table 7-15, UM Table 8-13): word 16(2/2) to memory and
    /// 16(4/0) to the register, long 24(2/4) and 24(6/0). No idle time.
    pub const MOVEP: u32 = idle(16, 2, 2);
    /// MOVEQ (DS Table 7-7): 4(1/0).
    pub const MOVEQ: u32 = idle(4, 1, 0);
}

/// Exception processing. DS Table 7-16; UM Table 8-14 is unreadable.
///
/// | exception           | periods    |
/// |---------------------|------------|
/// | Address Error       | 50(4/7)    |
/// | Bus Error           | 50(4/7)    |
/// | CHK Instruction     | 44(5/4)+   |
/// | Divide by Zero      | 42(5/4)    |
/// | Illegal Instruction | 34(4/3)    |
/// | Interrupt           | 44(5/3)*   |
/// | Privilege Violation | 34(4/3)    |
/// | RESET               | 40(6/0)    |
/// | Trace               | 34(4/3)    |
/// | TRAP Instruction    | 38(4/4)    |
/// | TRAPV Instruction   | 34(4/3)    |
///
/// "* The interrupt acknowledge cycle is assumed to take four clock periods".
///
/// **Figures not followed.** The stack frame of TRAP, CHK and zero divide is
/// three words (UM Figure 6-5: status register and program counter), which
/// is three write cycles, and after it come two reads for the vector and two
/// for the first instruction words: (4/3), as the table itself has for
/// illegal instruction, privilege violation, trace and TRAPV. The table's
/// "(5/4)" for CHK and zero divide and "(4/4)" for TRAP name a fourth write
/// that has nowhere to go, and cannot be checked against the UM text. The
/// total clock periods of these three rows are used as printed, with the
/// bus cycles the frame needs; the difference is idle time. These three
/// values need checking against a clean copy of UM Table 8-14.
///
/// The table has no row for the line 1010 and line 1111 emulator
/// exceptions; they are processed like an illegal instruction (UM 6.3.6) and
/// take its figure.
pub mod exception {
    use super::idle;

    /// Bus error and address error: 50(4/7).
    pub const GROUP_0: u32 = idle(50, 4, 7);
    /// Reset: 40(6/0).
    pub const RESET: u32 = idle(40, 6, 0);
    /// Illegal instruction, line 1010, line 1111, privilege violation,
    /// trace, TRAPV: 34(4/3).
    pub const SHORT: u32 = idle(34, 4, 3);
    /// Interrupt: 44(5/3), the acknowledge cycle being one of the reads.
    pub const INTERRUPT: u32 = idle(44, 5, 3);
    /// TRAP: 38 clock periods with the bus cycles of a three-word frame.
    pub const TRAP: u32 = idle(38, 4, 3);
    /// CHK when it traps: 44 clock periods, plus the effective address.
    pub const CHK: u32 = idle(44, 4, 3);
    /// Zero divide: 42 clock periods, plus the effective address.
    pub const ZERO_DIVIDE: u32 = idle(42, 4, 3);
}
