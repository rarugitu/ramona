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
//!   "16-Bit Instruction Execution Times", Tables 8-1 to 8-14, printed pages
//!   8-2 to 8-11.
//! - **DS**: the 1983 MC68000 data sheet, section 7.2, Tables 7-3 to 7-16,
//!   printed pages 7-5 to 7-11/7-12, which carry the same data.
//!
//! Every figure below was read from page images of both tables, and each
//! function names the tables and pages its figures come from. The two
//! manuals agree in all but thirteen cells:
//!
//! | instruction                   | UM                   | DS                    | followed |
//! |-------------------------------|----------------------|-----------------------|----------|
//! | ADDQ byte, word `#,An`        | 4(1/0)* (8-5)        | 8(1/0)* (7-7)         | DS       |
//! | ANDI long `#,Dn`              | 14(3/0) (8-5)        | 16(3/0) (7-7)         | DS       |
//! | ANDI long `#,M`               | 20(3/2)+ (8-5)       | 20(3/1)+ (7-7)        | UM       |
//! | TAS, memory                   | 14(2/1)+ (8-6)       | 10(1/1)+ (7-8)        | DS       |
//! | MOVEM.L (An)+ to registers    | 12+8n (3+n/0) (8-10) | 12+8n (3+2n/0) (7-12) | DS       |
//! | MOVEM.W (d16,PC) to registers | 16+4n (4n/0) (8-10)  | 16+4n (4+n/0) (7-12)  | DS       |
//! | MOVE to CCR, register         | 12(1/0) (8-12)       | 12(2/0) (7-14)        | DS       |
//! | MOVE to CCR, memory           | 12(1/0)+ (8-12)      | 12(2/0)+ (7-14)       | DS       |
//! | RTR                           | 20(2/0) (8-12)       | 20(5/0) (7-14)        | DS       |
//! | CHK exception                 | 40(4/3)+ (8-14)      | 44(5/4)+ (7-16)       | UM       |
//! | zero divide exception         | 38(4/3)+ (8-14)      | 42(5/4) (7-16)        | UM       |
//! | TRAP exception                | 34(4/3) (8-14)       | 38(4/4) (7-16)        | UM       |
//! | TRAPV exception               | 34(5/3) (8-14)       | 34(4/3) (7-16)        | UM       |
//!
//! (The table number is in brackets.) The reason for each choice is given
//! at the figure. One more cell is printed alike in both manuals and still not
//! followed: MOVE.L (d16,PC),(xxx).L, see [`move_destination`].
//!
//! Where the two disagree, a third table of the manufacturer was used to
//! tell which cell is the misprint: section 7 of the UM, "8-Bit Instruction
//! Execution Times", Tables 7-1 to 7-15 (pages 7-2 to 7-11), for the
//! MC68008. That is the same processor on an 8-bit data bus: a word cycle
//! of the MC68000 is two byte cycles there, so that an entry of those
//! tables shows how many words an instruction reads and writes and how much
//! time it spends off the bus. No figure here is taken from those tables;
//! they only decide between the two printed MC68000 figures.
//!
//! # What is a maximum
//!
//! Three kinds of entries are printed as maxima, without the rule for the
//! shorter times, and are used as they stand for every operand: DIVU and
//! DIVS ([`divide`]), and BCHG, BCLR and BSET on a register ([`bit`]). The
//! entries of MULU and MULS are maxima too, but the note under the table
//! gives their exact time ([`multiply`]).
//!
//! # What the tables do not say
//!
//! These points are open after both manuals have been read in full; each is
//! marked again where it is used:
//!
//! - The tables give totals. They do not say where inside an instruction
//!   the idle periods fall, so the point at which the processor reports
//!   them (in `execute.rs`) is a reasoned choice, not documented behaviour.
//! - The exact times of DIVU, DIVS and of BCHG, BCLR and BSET on a
//!   register (see above).
//! - Three figures count a read that the instruction's words, operands and
//!   next fetch do not account for: MOVEM from memory to registers, DBcc
//!   when the counter has run out (14(3/0)), and the TRAPV exception
//!   (34(5/3)). The number is the tables'; the address read is a reasoned
//!   choice in `execute.rs`.
//! - The line 1010 and line 1111 exceptions have no row in the exception
//!   table and take the figure of the illegal instruction.
//! - How much of an instruction's time has passed when a bus error or an
//!   address error stops it. The exception itself is 50(4/7).

use super::decode::{AddressOp, BinaryOp, BitOp, ImmOp, Mode, Size, UnaryOp};

/// The idle part of a table entry `clocks(reads/writes)`.
#[must_use]
pub const fn idle(clocks: u32, reads: u32, writes: u32) -> u32 {
    clocks - 4 * (reads + writes)
}

/// Effective address calculation, where the tables say "add effective address
/// calculation time".
///
/// UM Table 8-1 (p. 8-2) and DS Table 7-3 (p. 7-5), which agree in every
/// cell. Byte and word, then long:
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
/// UM Tables 8-2 (p. 8-2) and 8-3 (p. 8-3), DS Tables 7-4 and 7-5 (p. 7-5).
/// The two manuals agree in every cell, and every cell but one is the sum
/// of 4(1/0) for the instruction, the effective address calculation of the
/// source, and for the destination (byte and word, then long):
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
/// Both tables are tested cell by cell in `tests/cpu_timing.rs`.
///
/// **One cell is not followed.** Both manuals print 32(5/2) for MOVE.L
/// (d16,PC),(xxx).L. That instruction has four words and reads a long
/// operand: six read cycles, as the same tables have it for the sources
/// (d16,An) and (xxx).W with the same total, and as the MC68008 table has
/// it for this very cell (UM Table 7-4, p. 7-3: 64(12/4), twelve byte
/// reads). 32(6/2) is what happens here; the total is the printed one.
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
/// UM Table 8-4 (p. 8-4) and DS Table 7-6 (p. 7-6), which agree in every
/// cell:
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
/// UM Table 8-4 (p. 8-4), DS Table 7-6 (p. 7-6): `op Dn,<M>` is 8(1/1)+ for
/// byte and word and 12(1/2)+ for long. EOR to a data register ("*** Only
/// available effective address mode is data register direct") is 4(1/0)
/// for byte and word and 8(1/0) for long.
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
/// UM Table 8-4 (p. 8-4), DS Table 7-6 (p. 7-6), column `op <ea>,An`: ADD
/// and SUB 8(1/0)+ for word and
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
/// UM Table 8-4 (p. 8-4) and DS Table 7-6 (p. 7-6) give the maximum,
/// 70(1/0)+*, and the note under the table gives the exact time, which is
/// what is used: "The multiply algorithm requires 38+2n clocks where n is
/// defined as: MULU: n = the number of ones in the \<ea>. MULS: n =
/// concatenate the \<ea> with a zero as the LSB; n is the resultant number
/// of 10 or 01 patterns in the 17-bit source; i.e., worst case happens when
/// the source is $5555." (The wording is the UM's. The DS prints "MULU"
/// before both definitions.)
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
/// UM Table 8-4 (p. 8-4) and DS Table 7-6 (p. 7-6): DIVU 140(1/0)+* and
/// DIVS 158(1/0)+*, "* indicates maximum value" (DS; UM: "Indicates maximum
/// basic value added to word effective address time").
///
/// **Maximum only.** Neither manual gives a formula, only "The divide
/// algorithm used by the MC68000 provides less than 10% difference between
/// the best- and worst-case timings". The maximum is used for every
/// division, including one that overflows; a real processor is up to a
/// tenth faster, by an amount the manuals leave open.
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
/// UM Table 8-5 (p. 8-5) and DS Table 7-7 (p. 7-7):
///
/// | instruction            | size       | op #,Dn  | op #,M     |
/// |------------------------|-----------|----------|------------|
/// | ADDI, SUBI, ANDI, ORI, EORI | byte, word | 8(2/0) | 12(2/1)+ |
/// |                        | long       | 16(3/0)  | 20(3/2)+   |
/// | CMPI                   | byte, word | 8(2/0)   | 8(2/0)+    |
/// |                        | long       | 14(3/0)  | 12(3/0)+   |
///
/// The manuals disagree in the long row of ANDI, each in one cell:
///
/// - `#,Dn`: DS 16(3/0), UM 14(3/0). The DS is followed. ADDI, SUBI, ORI
///   and EORI have 16(3/0) in both manuals, and the MC68008 table has
///   28(6/0) for ANDI as for those four and 26(6/0) for CMPI (UM Table 7-6,
///   p. 7-5): ANDI goes with them, not with CMPI, whose 14(3/0) is the next
///   row of the UM table.
/// - `#,M`: UM 20(3/2)+, DS 20(3/1)+. The UM is followed: a long word is
///   written in two bus cycles, as the four sister instructions have it in
///   both manuals. The total is the same.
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
/// UM Table 8-5 (p. 8-5) and DS Table 7-7 (p. 7-7): byte and word 4(1/0) to
/// Dn, 8(1/0)* to An ("* word only", DS), 8(1/1)+ to memory; long 8(1/0) to
/// Dn, 8(1/0) to An, 12(1/2)+ to memory.
///
/// The manuals disagree in one cell: ADDQ word to An is 8(1/0)* in the DS
/// and 4(1/0)* in the UM, where SUBQ word to An is 8(1/0)* in both. The DS
/// is followed: the MC68008 table has the same figure for ADDQ and SUBQ in
/// that cell, 12(2/0), and the same again for long (UM Table 7-6, p. 7-5),
/// as the DS has 8(1/0) four times.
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
/// UM Table 8-6 (p. 8-6), DS Table 7-8 (p. 7-7): byte and word 4(1/0) for a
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

/// NBCD. UM Table 8-6 (p. 8-6), DS Table 7-8 (p. 7-7): 6(1/0) for a
/// register, 8(1/1)+ for memory.
#[must_use]
pub const fn nbcd(dst: Mode) -> u32 {
    if dst.is_register() {
        idle(6, 1, 0)
    } else {
        idle(8, 1, 1)
    }
}

/// Scc. UM Table 8-6 (p. 8-6), DS Table 7-8 (p. 7-7): for a register 4(1/0)
/// when the condition is false and 6(1/0) when it is true; for memory
/// 8(1/1)+ either way.
#[must_use]
pub const fn scc(dst: Mode, condition_true: bool) -> u32 {
    match (dst.is_register(), condition_true) {
        (true, true) => idle(6, 1, 0),
        (true, false) => idle(4, 1, 0),
        (false, _) => idle(8, 1, 1),
    }
}

/// TAS. DS Table 7-8 (p. 7-7): 4(1/0) for a register, 10(1/1)+ for memory.
///
/// The manuals disagree on the memory cell: UM Table 8-6 (p. 8-6) prints
/// 14(2/1)+. The DS is followed. The UM figure is, digit for digit, the
/// entry of TAS in the MC68008 table of the same manual (UM Table 7-7,
/// p. 7-6: 14(2/1)+), where the two reads are the two bytes of the next
/// operation word; on a 16-bit bus that fetch is one read, which with the
/// one write and the same two idle clock periods is the DS figure,
/// 10(1/1)+. Every other memory row of UM Table 8-6 has one read, too.
#[must_use]
pub const fn tas(dst: Mode) -> u32 {
    if dst.is_register() {
        idle(4, 1, 0)
    } else {
        idle(10, 1, 1)
    }
}

/// TST. UM Table 8-6 (p. 8-6), DS Table 7-8 (p. 7-7): 4(1/0) for a register
/// and 4(1/0)+ for memory, all sizes.
#[must_use]
pub const fn tst() -> u32 {
    idle(4, 1, 0)
}

/// A shift or rotate of a register by `count` bits.
///
/// UM Table 8-7 (p. 8-6), DS Table 7-9 (p. 7-8): for ASR/ASL, LSR/LSL,
/// ROR/ROL and ROXR/ROXL alike, byte and word 6+2n(1/0) and long
/// 8+2n(1/0), "n is the shift or rotate count" (DS; UM: "n is the shift
/// count"). The formula is exact, not a maximum.
#[must_use]
pub const fn shift_register(size: Size, count: u32) -> u32 {
    match size {
        Size::Byte | Size::Word => idle(6 + 2 * count, 1, 0),
        Size::Long => idle(8 + 2 * count, 1, 0),
    }
}

/// A shift or rotate of a word in memory. UM Table 8-7 (p. 8-6), DS Table
/// 7-9 (p. 7-8): 8(1/1)+.
#[must_use]
pub const fn shift_memory() -> u32 {
    idle(8, 1, 1)
}

/// BTST, BCHG, BCLR, BSET, on top of the effective address calculation.
///
/// UM Table 8-8 (p. 8-7) and DS Table 7-10 (p. 7-8), which agree in every
/// cell. Dynamic is the bit number in a register, static the bit number in
/// the instruction:
///
/// | instruction | dynamic, register | dynamic, memory | static, register | static, memory |
/// |-------------|-------------------|-----------------|------------------|----------------|
/// | BCHG        | 8(1/0)*           | 8(1/1)+         | 12(2/0)*         | 12(2/1)+       |
/// | BCLR        | 10(1/0)*          | 8(1/1)+         | 14(2/0)*         | 12(2/1)+       |
/// | BSET        | 8(1/0)*           | 8(1/1)+         | 12(2/0)*         | 12(2/1)+       |
/// | BTST        | 6(1/0)            | 4(1/0)+         | 10(2/0)          | 8(2/0)+        |
///
/// **Maximum only** for BCHG, BCLR and BSET on a register: "* indicates
/// maximum value" (DS; UM: "Indicates maximum value; data addressing mode
/// only"). Neither manual says what the time depends on or what the
/// shorter time is, so the maximum is used for every bit number. BTST and
/// all the memory forms are exact.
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

/// Bcc, BRA, BSR and DBcc. UM Table 8-9 (p. 8-7) and DS Table 7-11 (p. 7-9),
/// which agree in every cell; the figures are exact:
///
/// | instruction | displacement | branch taken | branch not taken |
/// |-------------|--------------|--------------|------------------|
/// | Bcc         | byte         | 10(2/0)      | 8(1/0)           |
/// |             | word         | 10(2/0)      | 12(2/0)          |
/// | BRA         | byte, word   | 10(2/0)      | -                |
/// | BSR         | byte, word   | 18(2/2)      | -                |
/// | DBcc        | cc true      | -            | 12(2/0)          |
/// |             | cc false     | 10(2/0)      | 14(3/0)          |
///
/// The UM names the two cells of the last row: "cc false, Count Not
/// Expired" 10(2/0) and "cc false, Counter Expired" 14(3/0).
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

/// JMP. UM Table 8-10 (p. 8-8), DS Table 7-12 (p. 7-9): (An) 8(2/0), (d16,An)
/// 10(2/0), (d8,An,Xn) 14(3/0), (xxx).W 10(2/0), (xxx).L 12(3/0), (d16,PC)
/// 10(2/0), (d8,PC,Xn) 14(3/0).
#[must_use]
pub const fn jmp(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(10, 2, 0),
        Mode::Index(_) | Mode::PcIndex => idle(14, 3, 0),
        Mode::AbsLong => idle(12, 3, 0),
        _ => idle(8, 2, 0),
    }
}

/// JSR. UM Table 8-10 (p. 8-8), DS Table 7-12 (p. 7-9): (An) 16(2/2), (d16,An)
/// 18(2/2), (d8,An,Xn) 22(2/2), (xxx).W 18(2/2), (xxx).L 20(3/2), (d16,PC)
/// 18(2/2), (d8,PC,Xn) 22(2/2).
#[must_use]
pub const fn jsr(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(18, 2, 2),
        Mode::Index(_) | Mode::PcIndex => idle(22, 2, 2),
        Mode::AbsLong => idle(20, 3, 2),
        _ => idle(16, 2, 2),
    }
}

/// LEA. UM Table 8-10 (p. 8-8), DS Table 7-12 (p. 7-9): (An) 4(1/0), (d16,An)
/// 8(2/0), (d8,An,Xn) 12(2/0), (xxx).W 8(2/0), (xxx).L 12(3/0), (d16,PC)
/// 8(2/0), (d8,PC,Xn) 12(2/0).
#[must_use]
pub const fn lea(mode: Mode) -> u32 {
    match mode {
        Mode::Disp(_) | Mode::AbsShort | Mode::PcDisp => idle(8, 2, 0),
        Mode::Index(_) | Mode::PcIndex => idle(12, 2, 0),
        Mode::AbsLong => idle(12, 3, 0),
        _ => idle(4, 1, 0),
    }
}

/// PEA. UM Table 8-10 (p. 8-8), DS Table 7-12 (p. 7-9): (An) 12(1/2), (d16,An)
/// 16(2/2), (d8,An,Xn) 20(2/2), (xxx).W 16(2/2), (xxx).L 20(3/2), (d16,PC)
/// 16(2/2), (d8,PC,Xn) 20(2/2).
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
/// UM Table 8-10 (p. 8-8) and DS Table 7-12 (p. 7-9). Memory to registers,
/// word: (An) and (An)+ 12+4n (3+n/0), (d16,An) 16+4n (4+n/0), (d8,An,Xn)
/// 18+4n (4+n/0), (xxx).W 16+4n (4+n/0), (xxx).L 20+4n (5+n/0), (d16,PC) 16+4n
/// (4+n/0), (d8,PC,Xn) 18+4n (4+n/0); long has 8n and 2n in place of 4n and n.
/// Registers to memory, word: (An) and -(An) 8+4n (2/n), (d16,An) 12+4n (3/n),
/// (d8,An,Xn) 14+4n (3/n), (xxx).W 12+4n (3/n), (xxx).L 16+4n (4/n); long has
/// 8n and 2n.
///
/// The UM prints (3+n/0) for (An)+ long and (4n/0) for (d16,PC) word; the
/// DS figures above are followed, which are those of the neighbouring cells
/// in both manuals.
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

/// ADDX and SUBX. UM Table 8-11 (p. 8-9), DS Table 7-13 (p. 7-10), which agree
/// in every cell: byte and word 4(1/0) between registers and 18(3/1) between
/// memory operands; long 8(1/0) and 30(5/2).
#[must_use]
pub const fn extended(size: Size, memory: bool) -> u32 {
    match (memory, size) {
        (false, Size::Long) => idle(8, 1, 0),
        (false, _) => idle(4, 1, 0),
        (true, Size::Long) => idle(30, 5, 2),
        (true, _) => idle(18, 3, 1),
    }
}

/// ABCD and SBCD. UM Table 8-11 (p. 8-9), DS Table 7-13 (p. 7-10): 6(1/0)
/// between registers, 18(3/1) between memory operands.
#[must_use]
pub const fn bcd(memory: bool) -> u32 {
    if memory {
        idle(18, 3, 1)
    } else {
        idle(6, 1, 0)
    }
}

/// CMPM. UM Table 8-11 (p. 8-9), DS Table 7-13 (p. 7-10): byte and word
/// 12(3/0), long 20(5/0).
#[must_use]
pub const fn cmpm(size: Size) -> u32 {
    match size {
        Size::Long => idle(20, 5, 0),
        _ => idle(12, 3, 0),
    }
}

/// The instructions of UM Table 8-12 (p. 8-10) and DS Table 7-14 (p. 7-10),
/// "Miscellaneous Instruction Execution Times". The two agree in every cell
/// but those of MOVE to CCR and RTR, where the DS is followed.
pub mod misc {
    use super::idle;

    /// ANDI, EORI, ORI to CCR and to SR: 20(3/0).
    pub const LOGIC_TO_STATUS: u32 = idle(20, 3, 0);
    /// CHK, no trap: 10(1/0)+ ("CHK (No Trap)" in the UM).
    pub const CHK: u32 = idle(10, 1, 0);
    /// MOVE from SR to a register: 6(1/0).
    pub const MOVE_FROM_SR_REGISTER: u32 = idle(6, 1, 0);
    /// MOVE from SR to memory: 8(1/1)+.
    pub const MOVE_FROM_SR_MEMORY: u32 = idle(8, 1, 1);
    /// MOVE to CCR and MOVE to SR: 12(2/0), plus the effective address.
    ///
    /// The UM prints 12(1/0) and 12(1/0)+ for MOVE to CCR, next to 12(2/0)
    /// and 12(2/0)+ for MOVE to SR; the DS prints (2/0) for both. The DS is
    /// followed: the MC68008 table has the two instructions alike, 18(4/0)
    /// (UM Table 7-13, p. 7-10), four byte reads, which are two words. The
    /// total is the same in all of them.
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
    /// RTR: 20(5/0), as the DS has it. The UM prints 20(2/0), which cannot
    /// be: three words come off the stack and two are fetched at the
    /// return address, as for RTE (20(5/0) in both manuals), and the
    /// MC68008 table has 40(10/0) for both (UM Table 7-13, p. 7-10).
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
    /// MOVEP (UM Table 8-13, p. 8-10; DS Table 7-15, p. 7-10): word 16(2/2) to
    /// memory and 16(4/0) to the register, long 24(2/4) and 24(6/0). No idle
    /// time.
    pub const MOVEP: u32 = idle(16, 2, 2);
    /// MOVEQ (UM Table 8-5, p. 8-5; DS Table 7-7, p. 7-7): 4(1/0).
    pub const MOVEQ: u32 = idle(4, 1, 0);
}

/// Exception processing. UM Table 8-14 (p. 8-11):
///
/// | exception           | periods    |
/// |---------------------|------------|
/// | Address Error       | 50(4/7)    |
/// | Bus Error           | 50(4/7)    |
/// | CHK Instruction     | 40(4/3)+   |
/// | Divide by Zero      | 38(4/3)+   |
/// | Illegal Instruction | 34(4/3)    |
/// | Interrupt           | 44(5/3)*   |
/// | Privilege Violation | 34(4/3)    |
/// | RESET               | 40(6/0)    |
/// | Trace               | 34(4/3)    |
/// | TRAP Instruction    | 34(4/3)    |
/// | TRAPV Instruction   | 34(5/3)    |
///
/// "+ Add effective address calculation time. * The interrupt acknowledge
/// cycle is assumed to take four clock periods." The figures "include the
/// times for all stacking, the vector fetch, and the fetch of the first
/// instruction of the handler routine" (UM 8.12).
///
/// DS Table 7-16 (p. 7-11/7-12) has the same figures in seven rows and
/// others in four: CHK 44(5/4)+, Divide by Zero 42(5/4), TRAP 38(4/4),
/// TRAPV 34(4/3). **The UM is followed in all four**, for two reasons:
///
/// - The frame of these exceptions is three words (UM Figure 6-5: status
///   register and program counter), which is three write cycles, as both
///   manuals have it for the other exceptions with that frame. The DS
///   figures (5/4) and (4/4) name a fourth write that has nowhere to go.
/// - The MC68008 table of the UM (Table 7-15, p. 7-11), where each word
///   cycle is two byte cycles, has CHK 68(8/6)+, Divide by Zero 66(8/6)+,
///   TRAP 62(8/6) and TRAPV 66(10/6): the same words read and written and
///   the same idle time (12, 10, 6 and 2 clock periods) as the four UM
///   figures, and for TRAPV a different figure from TRAP there too.
///
/// The fifth read of TRAPV is not explained by either manual: see
/// `execute.rs`.
///
/// Neither table has a row for the line 1010 and line 1111 emulator
/// exceptions; they are processed like an illegal instruction (UM 6.3.6) and
/// take its figure. That is an assumption.
pub mod exception {
    use super::idle;

    /// Bus error and address error: 50(4/7).
    pub const GROUP_0: u32 = idle(50, 4, 7);
    /// Reset: 40(6/0).
    pub const RESET: u32 = idle(40, 6, 0);
    /// Illegal instruction, line 1010, line 1111, privilege violation,
    /// trace: 34(4/3).
    pub const SHORT: u32 = idle(34, 4, 3);
    /// Interrupt: 44(5/3), the acknowledge cycle being one of the reads.
    pub const INTERRUPT: u32 = idle(44, 5, 3);
    /// TRAP: 34(4/3).
    pub const TRAP: u32 = idle(34, 4, 3);
    /// TRAPV when it traps: 34(5/3).
    pub const TRAPV: u32 = idle(34, 5, 3);
    /// CHK when it traps: 40(4/3), plus the effective address.
    pub const CHK: u32 = idle(40, 4, 3);
    /// Zero divide: 38(4/3), plus the effective address.
    pub const ZERO_DIVIDE: u32 = idle(38, 4, 3);
}
