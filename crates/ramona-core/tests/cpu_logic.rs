//! Logical instructions, shifts and rotates, bit manipulation, and the small
//! register instructions: AND, ANDI, OR, ORI, EOR, EORI, NOT, CLR, TST, TAS,
//! ASL, ASR, LSL, LSR, ROL, ROR, ROXL, ROXR, BTST, BCHG, BCLR, BSET, Scc,
//! EXT, SWAP, EXG, MOVEQ.

mod common;

use common::*;

/// The codes of a logical result (PRM Table 3-18): N and Z from the result,
/// V and C cleared, X not affected.
fn logic_ccr(size: Sz, result: u32, before: u8) -> u8 {
    let mut ccr = before & X;
    if result & size.msb() != 0 {
        ccr |= N;
    }
    if result & size.mask() == 0 {
        ccr |= Z;
    }
    ccr
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Logic {
    And,
    Or,
    Eor,
}

fn apply(op: Logic, s: u32, d: u32) -> u32 {
    match op {
        Logic::And => d & s,
        Logic::Or => d | s,
        Logic::Eor => d ^ s,
    }
}

#[test]
fn and_or_to_a_register_from_every_data_mode() {
    for size in SIZES {
        for op in [Logic::And, Logic::Or] {
            let (s, d) = (0xF0F0_8181_u32 & size.mask(), 0x5AFF_00C3_u32);
            for ea in data_modes(s) {
                let words = match op {
                    Logic::And => asm::and(size, ea, 5),
                    _ => asm::or(size, ea, 5),
                };
                let mut m = Machine::new(&words);
                prepare(&mut m, ea, size, s, PROGRAM + 2);
                m.cpu.set_d(5, d);
                m.cpu.set_ccr(X | V | C);
                m.step();
                let result = apply(op, s, d & size.mask());
                assert_eq!(
                    m.cpu.d(5),
                    (d & !size.mask()) | result,
                    "{op:?}.{size:?} {ea:?}"
                );
                assert_eq!(
                    m.cpu.ccr(),
                    logic_ccr(size, result, X),
                    "{op:?}.{size:?} {ea:?}"
                );
                assert_address_register(&m, ea, size);
            }
        }
    }
}

#[test]
fn and_or_eor_to_memory_and_eor_to_a_register() {
    for size in SIZES {
        for op in [Logic::And, Logic::Or, Logic::Eor] {
            let (s, d) = (0x0FF0_FF7E_u32, 0xC3C3_81FF_u32 & size.mask());
            let mut modes = memory_alterable_modes();
            if op == Logic::Eor {
                modes.push(Ea::D(1)); // EOR alone has data alterable modes.
            }
            for ea in modes {
                let words = match op {
                    Logic::And => asm::and_to(size, 5, ea),
                    Logic::Or => asm::or_to(size, 5, ea),
                    Logic::Eor => asm::eor_to(size, 5, ea),
                };
                let mut m = Machine::new(&words);
                let address = prepare(&mut m, ea, size, d, PROGRAM + 2);
                m.cpu.set_d(5, s);
                m.cpu.set_ccr(V | C);
                m.step();
                let result = apply(op, s & size.mask(), d);
                let context = format!("{op:?}.{size:?} D5,{ea:?}");
                assert_eq!(
                    operand_value(&m, ea, size, address) & size.mask(),
                    result,
                    "{context}"
                );
                assert_eq!(m.cpu.ccr(), logic_ccr(size, result, 0), "{context}");
            }
        }
    }
}

#[test]
fn andi_ori_eori_in_every_mode() {
    for size in SIZES {
        for op in [Logic::And, Logic::Or, Logic::Eor] {
            let (s, d) = (0x80F0_0F01_u32 & size.mask(), 0xFF00_F0F1_u32 & size.mask());
            for ea in data_alterable_modes() {
                let words = match op {
                    Logic::And => asm::andi(size, s, ea),
                    Logic::Or => asm::ori(size, s, ea),
                    Logic::Eor => asm::eori(size, s, ea),
                };
                let extension_at = PROGRAM + 2 + if size == Sz::L { 4 } else { 2 };
                let mut m = Machine::new(&words);
                let address = prepare(&mut m, ea, size, d, extension_at);
                m.cpu.set_ccr(0x1F);
                m.step();
                let result = apply(op, s, d);
                let context = format!("{op:?}I.{size:?} {ea:?}");
                assert_eq!(
                    operand_value(&m, ea, size, address) & size.mask(),
                    result,
                    "{context}"
                );
                assert_eq!(m.cpu.ccr(), logic_ccr(size, result, X), "{context}");
                assert_eq!(m.cpu.pc(), PROGRAM + 2 * words.len() as u32);
            }
        }
    }
}

/// ANDI, ORI, EORI to CCR: the low byte of the immediate word; only the five
/// implemented bits exist.
#[test]
fn logic_to_ccr() {
    for before in 0..0x20u8 {
        for data in [0x00u8, 0x15, 0x0A, 0x1F, 0xFF, 0xE0] {
            let cases = [
                (asm::andi_ccr(data), before & data),
                (asm::ori_ccr(data), (before | data) & 0x1F),
                (asm::eori_ccr(data), (before ^ data) & 0x1F),
            ];
            for (words, expected) in cases {
                let mut m = Machine::new(&words);
                m.cpu.set_ccr(before);
                m.step();
                assert_eq!(m.cpu.ccr(), expected);
                assert_eq!(m.cpu.sr() & 0xFF00, 0x2700, "the system byte is untouched");
                assert_eq!(m.cpu.pc(), PROGRAM + 4);
            }
        }
    }
}

/// NOT, CLR, TST in every data alterable mode.
#[test]
fn not_clr_tst_in_every_mode() {
    for size in SIZES {
        for d in [0u32, 0x8040_2010, 0xFFFF_FFFF, 0x7FFF_7F7F] {
            let d = d & size.mask();
            for ea in data_alterable_modes() {
                let run = |words: Vec<u16>| {
                    let mut m = Machine::new(&words);
                    let address = prepare(&mut m, ea, size, d, PROGRAM + 2);
                    m.cpu.set_ccr(0x1F);
                    m.step();
                    let value = operand_value(&m, ea, size, address) & size.mask();
                    assert_address_register(&m, ea, size);
                    (value, m.cpu.ccr())
                };
                let (value, ccr) = run(asm::not(size, ea));
                assert_eq!(value, !d & size.mask(), "NOT.{size:?} {ea:?}");
                assert_eq!(ccr, logic_ccr(size, !d, X));
                // PRM "CLR": N cleared, Z set, V and C cleared, X unaffected.
                let (value, ccr) = run(asm::clr(size, ea));
                assert_eq!(value, 0, "CLR.{size:?} {ea:?}");
                assert_eq!(ccr, X | Z);
                let (value, ccr) = run(asm::tst(size, ea));
                assert_eq!(value, d, "TST.{size:?} {ea:?}");
                assert_eq!(ccr, logic_ccr(size, d, X));
            }
        }
    }
}

/// A byte or word result leaves the rest of a data register alone.
#[test]
fn clr_byte_and_word_keep_the_rest_of_the_register() {
    let mut m = Machine::new(&program(&[
        asm::clr(Sz::B, Ea::D(0)),
        asm::clr(Sz::W, Ea::D(1)),
    ]));
    m.cpu.set_d(0, 0x1234_5678);
    m.cpu.set_d(1, 0x1234_5678);
    m.steps(2);
    assert_eq!(m.cpu.d(0), 0x1234_5600);
    assert_eq!(m.cpu.d(1), 0x1234_0000);
}

/// PRM "TAS": N and Z from the operand before, V and C cleared, bit 7 set.
#[test]
fn tas_in_every_mode() {
    for d in [0x00u32, 0x01, 0x7F, 0x80, 0xFF] {
        for ea in data_alterable_modes() {
            let mut m = Machine::new(&asm::tas(ea));
            let address = prepare(&mut m, ea, Sz::B, d, PROGRAM + 2);
            m.cpu.set_ccr(0x1F);
            m.step();
            assert_eq!(
                operand_value(&m, ea, Sz::B, address) & 0xFF,
                d | 0x80,
                "TAS {ea:?}"
            );
            assert_eq!(m.cpu.ccr(), logic_ccr(Sz::B, d, X), "TAS {ea:?} {d:#X}");
        }
    }
}

// ----- shifts and rotates ----------------------------------------------------

/// A shift or rotate worked one bit at a time, as the PRM pages describe it.
/// Returns the result and the codes X, N, Z, V, C.
fn shift_by_steps(
    kind: u16,
    left: bool,
    size: Sz,
    value: u32,
    count: u32,
    before: u8,
) -> (u32, u8) {
    let mask = size.mask();
    let msb = size.msb();
    let mut v = value & mask;
    let mut x = before & X != 0;
    // "C — ... cleared for a shift count of zero"; for ROXL and ROXR, "when
    // the rotate count is zero, set to the value of the extend bit".
    let mut c = kind == asm::ROX && x;
    let mut overflow = false;
    for _ in 0..count {
        let out = if left { v & msb != 0 } else { v & 1 != 0 };
        let shifted = if left { (v << 1) & mask } else { v >> 1 };
        let fill = if left { 1 } else { msb };
        v = match kind {
            // ASL: "zeros are shifted into the low-order bit"; ASR: "the
            // sign bit (MSB) is shifted into the high-order bit".
            asm::AS if left => shifted,
            asm::AS => shifted | (v & msb),
            asm::LS => shifted,
            // ROL, ROR: the bit rotated out comes in at the other end.
            asm::RO => shifted | if out { fill } else { 0 },
            // ROXL, ROXR: "the previous value of the extend bit rotates
            // into" the other end.
            _ => shifted | if x { fill } else { 0 },
        };
        c = out;
        if kind != asm::RO {
            x = out; // ROL and ROR: "X — Not affected".
        }
        // ASL: "V — Set if the most significant bit is changed at any time
        // during the shift operation".
        if kind == asm::AS && left && (v & msb != 0) != out {
            overflow = true;
        }
    }
    let mut ccr = 0;
    if x {
        ccr |= X;
    }
    if v & msb != 0 {
        ccr |= N;
    }
    if v == 0 {
        ccr |= Z;
    }
    if overflow {
        ccr |= V;
    }
    if c {
        ccr |= C;
    }
    (v, ccr)
}

/// Every kind, direction and size, with every count from 0 to 63 in a
/// register: shifts by zero, by the operand size and by more than it.
#[test]
fn register_shifts_by_every_count() {
    let mut rng = Rng::new(0x5417);
    for kind in [asm::AS, asm::LS, asm::ROX, asm::RO] {
        for left in [false, true] {
            for size in SIZES {
                for count in 0..64u32 {
                    for _ in 0..6 {
                        let value = rng.operand();
                        let before = (rng.next() & 0x1F) as u8;
                        let mut m = Machine::new(&asm::shift_reg(kind, left, size, 2, 1));
                        // "modulo 64": the upper bits of the count register
                        // do not matter.
                        m.cpu.set_d(2, 0xFFFF_FF00 | 0x40 | count);
                        m.cpu.set_d(1, value);
                        m.cpu.set_ccr(before);
                        m.step();
                        let (result, ccr) = shift_by_steps(kind, left, size, value, count, before);
                        let context =
                            format!("kind {kind} left {left} {size:?} {value:#X} by {count}");
                        assert_eq!(m.cpu.d(1), (value & !size.mask()) | result, "{context}");
                        assert_eq!(m.cpu.ccr(), ccr, "{context} ccr before {before:#X}");
                    }
                }
            }
        }
    }
}

/// The count in the instruction: 1 to 7, and 0 for eight.
#[test]
fn register_shifts_by_an_immediate_count() {
    let mut rng = Rng::new(0x1717);
    for kind in [asm::AS, asm::LS, asm::ROX, asm::RO] {
        for left in [false, true] {
            for size in SIZES {
                for count in 1..=8u32 {
                    let value = rng.operand();
                    let before = (rng.next() & 0x1F) as u8;
                    let mut m = Machine::new(&asm::shift_imm(kind, left, size, count as u16, 1));
                    m.cpu.set_d(1, value);
                    m.cpu.set_ccr(before);
                    m.step();
                    let (result, ccr) = shift_by_steps(kind, left, size, value, count, before);
                    let context =
                        format!("kind {kind} left {left} {size:?} {value:#X} by #{count}");
                    assert_eq!(m.cpu.d(1), (value & !size.mask()) | result, "{context}");
                    assert_eq!(m.cpu.ccr(), ccr, "{context}");
                }
            }
        }
    }
}

/// "An operand in memory can be shifted one bit only, and the operand size
/// is restricted to a word."
#[test]
fn memory_shifts_by_one_in_every_mode() {
    let mut rng = Rng::new(0x3E3);
    for kind in [asm::AS, asm::LS, asm::ROX, asm::RO] {
        for left in [false, true] {
            for ea in memory_alterable_modes() {
                for _ in 0..8 {
                    let value = rng.operand() & 0xFFFF;
                    let before = (rng.next() & 0x1F) as u8;
                    let mut m = Machine::new(&asm::shift_mem(kind, left, ea));
                    let address = prepare(&mut m, ea, Sz::W, value, PROGRAM + 2);
                    m.cpu.set_ccr(before);
                    m.step();
                    let (result, ccr) = shift_by_steps(kind, left, Sz::W, value, 1, before);
                    let context = format!("kind {kind} left {left} {ea:?} {value:#X}");
                    assert_eq!(operand_value(&m, ea, Sz::W, address), result, "{context}");
                    assert_eq!(m.cpu.ccr(), ccr, "{context}");
                    assert_address_register(&m, ea, Sz::W);
                }
            }
        }
    }
}

/// Hand-worked cases from the wording of the PRM pages.
#[test]
fn shift_hand_worked_cases() {
    // (kind, left, size, value, count, X before, result, codes)
    type Case = (u16, bool, Sz, u32, u32, bool, u32, &'static str);
    let cases: [Case; 14] = [
        // ASL: the sign changes on the way, so V; last bit out is 1.
        (asm::AS, true, Sz::B, 0x40, 2, false, 0x00, "XZVC"),
        // ASL of 1 by 8: the bit leaves through the top as the last one.
        (asm::AS, true, Sz::B, 0x01, 8, false, 0x00, "XZVC"),
        // ASL by more than the size: only zeros come out at the end.
        (asm::AS, true, Sz::B, 0x01, 9, false, 0x00, "ZV"),
        // ASL of all ones by one: the sign stays, no overflow.
        (asm::AS, true, Sz::W, 0xFFFF, 1, false, 0xFFFE, "XNC"),
        // ASR keeps the sign; by the size and more, all sign bits.
        (asm::AS, false, Sz::B, 0x81, 1, false, 0xC0, "XNC"),
        (asm::AS, false, Sz::B, 0x80, 40, false, 0xFF, "XNC"),
        (asm::AS, false, Sz::W, 0x4000, 16, true, 0x0000, "Z"),
        // LSR by exactly the size: the old top bit is the last one out.
        (asm::LS, false, Sz::L, 0x8000_0000, 32, false, 0, "XZC"),
        (asm::LS, false, Sz::L, 0x8000_0000, 33, true, 0, "Z"),
        // A count of zero: C cleared, X unaffected.
        (asm::LS, true, Sz::W, 0x8001, 0, true, 0x8001, "XN"),
        // ROL: X is not touched; C is the bit that wrapped round.
        (asm::RO, true, Sz::B, 0x81, 1, false, 0x03, "C"),
        (asm::RO, false, Sz::B, 0x01, 8, true, 0x01, "X"),
        // ROXL: nine bits go round for a byte.
        (asm::ROX, true, Sz::B, 0x80, 1, false, 0x00, "XZC"),
        (asm::ROX, false, Sz::B, 0x00, 1, true, 0x80, "N"),
    ];
    for (kind, left, size, value, count, x, result, flags) in cases {
        let mut m = Machine::new(&asm::shift_reg(kind, left, size, 2, 1));
        m.cpu.set_d(1, value);
        m.cpu.set_d(2, count);
        m.cpu.set_ccr(if x { X } else { 0 });
        m.step();
        let context = format!("kind {kind} left {left} {size:?} {value:#X} by {count}");
        assert_eq!(m.cpu.d(1) & size.mask(), result, "{context}");
        assert_eq!(m.flags(), flags, "{context}");
    }
    // ROXL by zero: "C — ... set to the value of the extend bit".
    let mut m = Machine::new(&asm::shift_reg(asm::ROX, true, Sz::W, 2, 1));
    m.cpu.set_d(1, 0x1234);
    m.cpu.set_d(2, 0);
    m.cpu.set_ccr(X);
    m.step();
    assert_eq!(m.flags(), "XC");
}

// ----- bit manipulation --------------------------------------------------------

fn bit_result(kind: u16, value: u32, bit: u32) -> u32 {
    match kind {
        asm::BCHG => value ^ bit,
        asm::BCLR => value & !bit,
        asm::BSET => value | bit,
        _ => value,
    }
}

/// "When a data register is the destination, any of the 32 bits can be
/// specified by a modulo 32-bit number." Z is set if the bit tested is
/// zero; the other codes are not affected.
#[test]
fn bit_instructions_on_a_data_register() {
    for kind in [asm::BTST, asm::BCHG, asm::BCLR, asm::BSET] {
        for number in [0u32, 1, 7, 8, 15, 16, 31, 32, 33, 63, 0xFFFF_FF85] {
            for value in [0u32, 0xFFFF_FFFF, 0xA5A5_5A5A] {
                for is_static in [false, true] {
                    let words = if is_static {
                        asm::bit_static(kind, (number & 0xFF) as u16, Ea::D(1))
                    } else {
                        asm::bit_dynamic(kind, 2, Ea::D(1))
                    };
                    let mut m = Machine::new(&words);
                    m.cpu.set_d(1, value);
                    m.cpu.set_d(2, number);
                    m.cpu.set_ccr(X | N | V | C);
                    m.step();
                    let bit = 1 << (number % 32);
                    let context = format!("kind {kind} static {is_static} bit {number} {value:#X}");
                    assert_eq!(m.cpu.d(1), bit_result(kind, value, bit), "{context}");
                    let z = if value & bit == 0 { Z } else { 0 };
                    assert_eq!(m.cpu.ccr(), X | N | V | C | z, "{context}");
                }
            }
        }
    }
}

/// "When a memory location is the destination, the operation is a byte
/// operation, and the bit number is modulo 8."
#[test]
fn bit_instructions_on_memory() {
    for kind in [asm::BTST, asm::BCHG, asm::BCLR, asm::BSET] {
        for number in [0u32, 3, 7, 8, 13, 0x47] {
            for value in [0x00u32, 0xFF, 0x5A] {
                for is_static in [false, true] {
                    for ea in memory_alterable_modes() {
                        let words = if is_static {
                            asm::bit_static(kind, number as u16, ea)
                        } else {
                            asm::bit_dynamic(kind, 6, ea)
                        };
                        let extension_at = PROGRAM + if is_static { 4 } else { 2 };
                        let mut m = Machine::new(&words);
                        let address = prepare(&mut m, ea, Sz::B, value, extension_at);
                        m.bus.set_byte(OPERAND + 1, 0x99);
                        m.cpu.set_d(6, 0xFFFF_FF00 | number);
                        m.cpu.set_ccr(0);
                        m.step();
                        let bit = 1 << (number % 8);
                        let context = format!("kind {kind} static {is_static} {ea:?} bit {number}");
                        let stored = operand_value(&m, ea, Sz::B, address);
                        assert_eq!(stored, bit_result(kind, value, bit), "{context}");
                        assert_eq!(m.bus.byte(OPERAND + 1), 0x99, "only one byte is written");
                        assert_eq!(
                            m.cpu.ccr(),
                            if value & bit == 0 { Z } else { 0 },
                            "{context}"
                        );
                        assert_address_register(&m, ea, Sz::B);
                    }
                }
            }
        }
    }
}

/// BTST alone accepts the program counter relative modes, and with the bit
/// number in a register also immediate data (PRM "BTST", the two tables).
#[test]
fn btst_on_program_relative_and_immediate_operands() {
    for (number, value) in [(0u32, 0x01u32), (0, 0xFE), (7, 0x80), (15, 0x7F)] {
        let z = if value & (1 << (number % 8)) == 0 {
            Z
        } else {
            0
        };
        for ea in [Ea::PcDisp(0x7E), Ea::PcIdx(Xn::Dw(3), 0x30), Ea::Imm(value)] {
            let mut m = Machine::new(&asm::bit_dynamic(asm::BTST, 6, ea));
            prepare(&mut m, ea, Sz::B, value, PROGRAM + 2);
            m.cpu.set_d(6, number);
            m.cpu.set_ccr(0);
            m.step();
            assert_eq!(m.cpu.ccr(), z, "BTST D6,{ea:?}");
        }
        for ea in [Ea::PcDisp(0x7E), Ea::PcIdx(Xn::Dw(3), 0x30)] {
            let mut m = Machine::new(&asm::bit_static(asm::BTST, number as u16, ea));
            prepare(&mut m, ea, Sz::B, value, PROGRAM + 4);
            m.cpu.set_ccr(0);
            m.step();
            assert_eq!(m.cpu.ccr(), z, "BTST #{number},{ea:?}");
            assert_eq!(m.cpu.pc(), PROGRAM + 6);
        }
    }
}

// ----- conditions ----------------------------------------------------------------

/// PRM Table 3-19, "Conditional Tests", written out for each encoding. The
/// table's overbars are lost in the OCR text and are restored here from the
/// condition names.
pub fn condition(code: u16, ccr: u8) -> bool {
    let (n, z, v, c) = (ccr & N != 0, ccr & Z != 0, ccr & V != 0, ccr & C != 0);
    match code {
        0x0 => true,                               // T
        0x1 => false,                              // F
        0x2 => !c && !z,                           // HI
        0x3 => c || z,                             // LS
        0x4 => !c,                                 // CC
        0x5 => c,                                  // CS
        0x6 => !z,                                 // NE
        0x7 => z,                                  // EQ
        0x8 => !v,                                 // VC
        0x9 => v,                                  // VS
        0xA => !n,                                 // PL
        0xB => n,                                  // MI
        0xC => (n && v) || (!n && !v),             // GE
        0xD => (n && !v) || (!n && v),             // LT
        0xE => (n && v && !z) || (!n && !v && !z), // GT
        _ => z || (n && !v) || (!n && v),          // LE
    }
}

/// Scc with every condition and every combination of the codes.
#[test]
fn scc_sets_a_byte_to_all_ones_or_all_zeros() {
    for code in 0..16u16 {
        for ccr in 0..0x20u8 {
            for ea in [Ea::D(1), Ea::Ind(2), Ea::Dec(7), Ea::AbsW(OPERAND as u16)] {
                let mut m = Machine::new(&asm::scc(code, ea));
                let address = prepare(&mut m, ea, Sz::B, 0x55, PROGRAM + 2);
                m.cpu.set_ccr(ccr);
                m.step();
                let expected = if condition(code, ccr) { 0xFF } else { 0x00 };
                let context = format!("S{code:X} {ea:?} ccr {ccr:#X}");
                assert_eq!(
                    operand_value(&m, ea, Sz::B, address) & 0xFF,
                    expected,
                    "{context}"
                );
                assert_eq!(m.cpu.ccr(), ccr, "condition codes are not affected");
                if ea == Ea::D(1) {
                    assert_eq!(m.cpu.d(1) >> 8, 0xA5_A5A5, "only the low byte changes");
                }
            }
        }
    }
}

// ----- EXT, SWAP, EXG, MOVEQ -------------------------------------------------------

#[test]
fn ext_word_and_long() {
    for value in [
        0x1234_5600u32,
        0x1234_567F,
        0x1234_5680,
        0x1234_56FF,
        0xFFFF_8000,
        0x0000_7FFF,
    ] {
        let mut m = Machine::new(&asm::ext(Sz::W, 1));
        m.cpu.set_d(1, value);
        m.cpu.set_ccr(0x1F);
        m.step();
        let word = u32::from(value as u8 as i8 as u16);
        assert_eq!(m.cpu.d(1), (value & 0xFFFF_0000) | word, "EXT.W {value:#X}");
        assert_eq!(m.cpu.ccr(), logic_ccr(Sz::W, word, X));

        let mut m = Machine::new(&asm::ext(Sz::L, 1));
        m.cpu.set_d(1, value);
        m.cpu.set_ccr(0x1F);
        m.step();
        let long = value as u16 as i16 as u32;
        assert_eq!(m.cpu.d(1), long, "EXT.L {value:#X}");
        assert_eq!(m.cpu.ccr(), logic_ccr(Sz::L, long, X));
    }
}

#[test]
fn swap_exchanges_the_halves() {
    for (value, result) in [
        (0x1234_8765u32, 0x8765_1234u32),
        (0, 0),
        (0x0000_8000, 0x8000_0000),
        (0xFFFF_0000, 0xFFFF),
    ] {
        let mut m = Machine::new(&asm::swap(4));
        m.cpu.set_d(4, value);
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.d(4), result);
        assert_eq!(m.cpu.ccr(), logic_ccr(Sz::L, result, X));
    }
}

#[test]
fn exg_in_its_three_forms() {
    let mut m = Machine::new(&program(&[
        asm::exg_dd(1, 2),
        asm::exg_aa(3, 4),
        asm::exg_da(5, 6),
        asm::exg_da(0, 7),
    ]));
    m.cpu.set_d(1, 0x1111_1111);
    m.cpu.set_d(2, 0x2222_2222);
    m.cpu.set_a(3, 0x3333_3333);
    m.cpu.set_a(4, 0x4444_4444);
    m.cpu.set_d(5, 0x5555_5555);
    m.cpu.set_a(6, 0x6666_6666);
    m.cpu.set_d(0, 0x0000_7F00);
    m.cpu.set_ccr(0x1F);
    m.steps(4);
    assert_eq!((m.cpu.d(1), m.cpu.d(2)), (0x2222_2222, 0x1111_1111));
    assert_eq!((m.cpu.a(3), m.cpu.a(4)), (0x4444_4444, 0x3333_3333));
    assert_eq!((m.cpu.d(5), m.cpu.a(6)), (0x6666_6666, 0x5555_5555));
    assert_eq!((m.cpu.d(0), m.cpu.a(7)), (SSP, 0x0000_7F00));
    assert_eq!(m.cpu.ccr(), 0x1F, "condition codes are not affected");
    assert_eq!(m.cpu.pc(), PROGRAM + 8);
}

#[test]
fn moveq_sign_extends_to_the_whole_register() {
    for data in [0i8, 1, 127, -1, -128] {
        let mut m = Machine::new(&asm::moveq(data, 6));
        m.cpu.set_d(6, 0xDEAD_BEEF);
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.d(6), data as i32 as u32);
        assert_eq!(m.cpu.ccr(), logic_ccr(Sz::L, data as i32 as u32, X));
    }
}
