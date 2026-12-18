//! Integer arithmetic: ADD, ADDA, ADDI, ADDQ, ADDX, SUB, SUBA, SUBI, SUBQ,
//! SUBX, CMP, CMPA, CMPI, CMPM, NEG, NEGX, MULU, MULS, DIVU, DIVS.
//!
//! Expected condition codes are computed here from the formulas of PRM Table
//! 3-18 ("Integer Unit Condition Code Computations"), which work on the most
//! significant bits of source (Sm), destination (Dm) and result (Rm). The
//! processor computes them another way, with wider arithmetic. The overbars
//! of the table are lost in the OCR text; they are restored from the
//! definitions of carry and overflow.

mod common;

use common::*;

fn top(size: Sz, value: u32) -> bool {
    value & size.msb() != 0
}

/// N and Z of a result.
fn nz(size: Sz, result: u32) -> u8 {
    let mut ccr = 0;
    if top(size, result) {
        ccr |= N;
    }
    if result & size.mask() == 0 {
        ccr |= Z;
    }
    ccr
}

/// PRM Table 3-18, ADD: V = Sm·Dm·/Rm + /Sm·/Dm·Rm, C = Sm·Dm + /Rm·Dm +
/// Sm·/Rm.
fn add_vc(size: Sz, s: u32, d: u32, r: u32) -> u8 {
    let (sm, dm, rm) = (top(size, s), top(size, d), top(size, r));
    let v = (sm && dm && !rm) || (!sm && !dm && rm);
    let c = (sm && dm) || (!rm && dm) || (sm && !rm);
    (u8::from(v) * V) | (u8::from(c) * C)
}

/// PRM Table 3-18, SUB and CMP: V = /Sm·Dm·/Rm + Sm·/Dm·Rm, C = Sm·/Dm +
/// Rm·/Dm + Sm·Rm.
fn sub_vc(size: Sz, s: u32, d: u32, r: u32) -> u8 {
    let (sm, dm, rm) = (top(size, s), top(size, d), top(size, r));
    let v = (!sm && dm && !rm) || (sm && !dm && rm);
    let c = (sm && !dm) || (rm && !dm) || (sm && rm);
    (u8::from(v) * V) | (u8::from(c) * C)
}

/// X set the same as C.
fn with_x(ccr: u8) -> u8 {
    if ccr & C != 0 { ccr | X } else { ccr }
}

/// Runs one instruction after `setup`.
fn run(words: Vec<u16>, setup: impl FnOnce(&mut Machine)) -> Machine {
    let mut m = Machine::new(&words);
    setup(&mut m);
    m.step();
    m
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Add,
    Sub,
    Cmp,
}

/// The result and condition codes the manual gives for `d op s`, starting
/// from the codes `before`.
fn expect(op: Op, size: Sz, s: u32, d: u32, before: u8) -> (u32, u8) {
    let mask = size.mask();
    let (s, d) = (s & mask, d & mask);
    match op {
        Op::Add => {
            let r = d.wrapping_add(s) & mask;
            (r, with_x(nz(size, r) | add_vc(size, s, d, r)))
        }
        Op::Sub => {
            let r = d.wrapping_sub(s) & mask;
            (r, with_x(nz(size, r) | sub_vc(size, s, d, r)))
        }
        // CMP: X not affected, destination not changed.
        Op::Cmp => {
            let r = d.wrapping_sub(s) & mask;
            (d, nz(size, r) | sub_vc(size, s, d, r) | (before & X))
        }
    }
}

#[test]
fn add_sub_cmp_between_registers_follow_table_3_18() {
    let mut rng = Rng::new(0x68000);
    for round in 0..3000 {
        let size = SIZES[round % 3];
        let op = [Op::Add, Op::Sub, Op::Cmp][(round / 3) % 3];
        let (s, d, before) = (rng.operand(), rng.operand(), (rng.next() & 0x1F) as u8);
        let words = match op {
            Op::Add => asm::add(size, Ea::D(0), 1),
            Op::Sub => asm::sub(size, Ea::D(0), 1),
            Op::Cmp => asm::cmp(size, Ea::D(0), 1),
        };
        let m = run(words, |m| {
            m.cpu.set_d(0, s);
            m.cpu.set_d(1, d);
            m.cpu.set_ccr(before);
        });
        let (result, ccr) = expect(op, size, s, d, before);
        let context = format!("{op:?}.{size:?} {s:#X},{d:#X}");
        // Only the low part of the destination register changes.
        assert_eq!(m.cpu.d(1), (d & !size.mask()) | result, "{context}");
        assert_eq!(m.cpu.d(0), s, "{context}");
        assert_eq!(m.cpu.ccr(), ccr, "{context}");
        assert_eq!(m.cpu.pc(), PROGRAM + 2);
    }
}

/// Hand-worked cases, one for each code.
#[test]
fn add_hand_worked_cases() {
    // (size, source, destination, result, codes)
    let cases: [(Sz, u32, u32, u32, &str); 8] = [
        (Sz::B, 0x01, 0x7F, 0x80, "NV"),   // 127 + 1 overflows
        (Sz::B, 0x01, 0xFF, 0x00, "XZC"),  // carry out, zero
        (Sz::B, 0x80, 0x80, 0x00, "XZVC"), // -128 + -128
        (Sz::W, 0x0001, 0x7FFF, 0x8000, "NV"),
        (Sz::W, 0xFFFF, 0x0002, 0x0001, "XC"),
        (Sz::L, 0x7FFF_FFFF, 0x0000_0001, 0x8000_0000, "NV"),
        (Sz::L, 0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFE, "XNC"),
        (Sz::L, 0, 0, 0, "Z"),
    ];
    for (size, s, d, result, flags) in cases {
        let m = run(asm::add(size, Ea::D(0), 1), |m| {
            m.cpu.set_d(0, s);
            m.cpu.set_d(1, d);
            m.cpu.set_ccr(0);
        });
        assert_eq!(m.cpu.d(1) & size.mask(), result, "{size:?} {s:#X}+{d:#X}");
        assert_eq!(m.flags(), flags, "{size:?} {s:#X}+{d:#X}");
    }
}

#[test]
fn sub_and_cmp_hand_worked_cases() {
    // destination - source
    let cases: [(Sz, u32, u32, u32, &str); 7] = [
        (Sz::B, 0x01, 0x00, 0xFF, "XNC"),  // borrow
        (Sz::B, 0x01, 0x80, 0x7F, "V"),    // -128 - 1 overflows
        (Sz::B, 0x80, 0x7F, 0xFF, "XNVC"), // 127 - -128
        (Sz::W, 0x1234, 0x1234, 0x0000, "Z"),
        (Sz::W, 0x0001, 0x8000, 0x7FFF, "V"),
        (Sz::L, 0x0000_0001, 0x0000_0000, 0xFFFF_FFFF, "XNC"),
        (Sz::L, 0x8000_0000, 0x7FFF_FFFF, 0xFFFF_FFFF, "XNVC"),
    ];
    for (size, s, d, result, flags) in cases {
        let m = run(asm::sub(size, Ea::D(0), 1), |m| {
            m.cpu.set_d(0, s);
            m.cpu.set_d(1, d);
            m.cpu.set_ccr(0);
        });
        assert_eq!(m.cpu.d(1) & size.mask(), result, "{size:?} {d:#X}-{s:#X}");
        assert_eq!(m.flags(), flags, "{size:?} {d:#X}-{s:#X}");

        // CMP: the same codes without X, and X keeps its old value.
        let m = run(asm::cmp(size, Ea::D(0), 1), |m| {
            m.cpu.set_d(0, s);
            m.cpu.set_d(1, d);
            m.cpu.set_ccr(X);
        });
        assert_eq!(m.cpu.d(1), d, "CMP leaves the destination");
        assert_eq!(m.flags(), format!("X{}", flags.trim_start_matches('X')));
    }
}

/// `op <ea>,Dn` with the source in every addressing mode.
#[test]
fn add_sub_cmp_take_their_source_from_every_mode() {
    for size in SIZES {
        for op in [Op::Add, Op::Sub, Op::Cmp] {
            let (s, d) = (0x89AB_CDEF_u32 & size.mask(), 0x7654_3210_u32);
            let mut modes = data_modes(s);
            if size != Sz::B {
                modes.push(Ea::A(1)); // "word and long only"
            }
            for ea in modes {
                // Register 5 so that no sample mode uses it.
                let words = match op {
                    Op::Add => asm::add(size, ea, 5),
                    Op::Sub => asm::sub(size, ea, 5),
                    Op::Cmp => asm::cmp(size, ea, 5),
                };
                let length = words.len() as u32;
                let mut m = Machine::new(&words);
                prepare(&mut m, ea, size, s, PROGRAM + 2);
                m.cpu.set_d(5, d);
                m.cpu.set_ccr(0);
                m.step();
                let (result, ccr) = expect(op, size, s, d, 0);
                let context = format!("{op:?}.{size:?} {ea:?}");
                assert_eq!(m.cpu.d(5), (d & !size.mask()) | result, "{context}");
                assert_eq!(m.cpu.ccr(), ccr, "{context}");
                assert_eq!(m.cpu.pc(), PROGRAM + 2 * length, "{context}");
                assert_address_register(&m, ea, size);
            }
        }
    }
}

/// `op Dn,<ea>` with the destination in every memory alterable mode.
#[test]
fn add_and_sub_to_memory_in_every_mode() {
    for size in SIZES {
        for op in [Op::Add, Op::Sub] {
            let (s, d) = (0x1122_3399_u32, 0xFFEE_DD77_u32 & size.mask());
            for ea in memory_alterable_modes() {
                let words = match op {
                    Op::Add => asm::add_to(size, 5, ea),
                    _ => asm::sub_to(size, 5, ea),
                };
                let mut m = Machine::new(&words);
                let address = prepare(&mut m, ea, size, d, PROGRAM + 2);
                m.cpu.set_d(5, s);
                m.cpu.set_ccr(0);
                m.step();
                let (result, ccr) = expect(op, size, s, d, 0);
                let context = format!("{op:?}.{size:?} D5,{ea:?}");
                assert_eq!(operand_value(&m, ea, size, address), result, "{context}");
                assert_eq!(m.cpu.d(5), s, "{context}");
                assert_eq!(m.cpu.ccr(), ccr, "{context}");
                assert_address_register(&m, ea, size);
            }
        }
    }
}

#[test]
fn addi_subi_cmpi_in_every_mode() {
    for size in SIZES {
        for op in [Op::Add, Op::Sub, Op::Cmp] {
            let (s, d) = (0x8000_7F81_u32 & size.mask(), 0x8123_80FF_u32 & size.mask());
            for ea in data_alterable_modes() {
                let words = match op {
                    Op::Add => asm::addi(size, s, ea),
                    Op::Sub => asm::subi(size, s, ea),
                    Op::Cmp => asm::cmpi(size, s, ea),
                };
                // The immediate data comes before the extension words.
                let extension_at = PROGRAM + 2 + if size == Sz::L { 4 } else { 2 };
                let mut m = Machine::new(&words);
                let address = prepare(&mut m, ea, size, d, extension_at);
                m.cpu.set_ccr(X);
                m.step();
                let (result, ccr) = expect(op, size, s, d, X);
                let context = format!("{op:?}I.{size:?} #{s:#X},{ea:?}");
                assert_eq!(
                    operand_value(&m, ea, size, address) & size.mask(),
                    result,
                    "{context}"
                );
                assert_eq!(m.cpu.ccr(), ccr, "{context}");
                assert_eq!(m.cpu.pc(), PROGRAM + 2 * words.len() as u32, "{context}");
            }
        }
    }
}

/// PRM "ADDQ": the data field 0 means 8.
#[test]
fn addq_and_subq_to_data_and_memory() {
    for size in SIZES {
        for data in 1..=8u32 {
            for subtract in [false, true] {
                for ea in data_alterable_modes() {
                    let d = 0xFFFF_FFFC_u32 & size.mask();
                    let words = if subtract {
                        asm::subq(size, data as u16, ea)
                    } else {
                        asm::addq(size, data as u16, ea)
                    };
                    let mut m = Machine::new(&words);
                    let address = prepare(&mut m, ea, size, d, PROGRAM + 2);
                    m.cpu.set_ccr(0);
                    m.step();
                    let op = if subtract { Op::Sub } else { Op::Add };
                    let (result, ccr) = expect(op, size, data, d, 0);
                    let context = format!("{op:?}Q.{size:?} #{data},{ea:?}");
                    assert_eq!(
                        operand_value(&m, ea, size, address) & size.mask(),
                        result,
                        "{context}"
                    );
                    assert_eq!(m.cpu.ccr(), ccr, "{context}");
                }
            }
        }
    }
}

/// "When adding to address registers, the condition codes are not altered,
/// and the entire destination address register is used regardless of the
/// operation size."
#[test]
fn addq_and_subq_to_an_address_register_use_all_of_it() {
    for size in [Sz::W, Sz::L] {
        let m = run(asm::addq(size, 8, Ea::A(3)), |m| {
            m.cpu.set_a(3, 0x0000_FFFC);
            m.cpu.set_ccr(0x1F);
        });
        assert_eq!(m.cpu.a(3), 0x0001_0004);
        assert_eq!(m.cpu.ccr(), 0x1F);
        let m = run(asm::subq(size, 5, Ea::A(3)), |m| {
            m.cpu.set_a(3, 0x0001_0002);
            m.cpu.set_ccr(0);
        });
        assert_eq!(m.cpu.a(3), 0x0000_FFFD);
        assert_eq!(m.cpu.ccr(), 0);
    }
}

/// ADDA, SUBA: "Word-size source operands are sign-extended to 32-bit
/// quantities"; condition codes not affected. CMPA: the same extension, and
/// the codes of a 32-bit subtraction without X.
#[test]
fn adda_suba_cmpa() {
    let cases: [(Sz, u32, u32); 6] = [
        (Sz::W, 0x8000, 0x0001_0000),
        (Sz::W, 0x7FFF, 0xFFFF_FFFF),
        (Sz::W, 0xFFFF, 0x0000_0000),
        (Sz::L, 0x8000_0000, 0x7FFF_FFFF),
        (Sz::L, 0x0001_0000, 0x0000_FFFF),
        (Sz::L, 0x1234_5678, 0x1234_5678),
    ];
    for (size, s, d) in cases {
        let extended = if size == Sz::W {
            s as u16 as i16 as u32
        } else {
            s
        };
        let mut sources = data_modes(s);
        sources.push(Ea::A(1));
        for ea in sources {
            let run_one = |words: Vec<u16>, ccr: u8| {
                let mut m = Machine::new(&words);
                prepare(&mut m, ea, size, s, PROGRAM + 2);
                m.cpu.set_a(5, d);
                m.cpu.set_ccr(ccr);
                m.step();
                m
            };
            let m = run_one(asm::adda(size, ea, 5), 0x15);
            assert_eq!(m.cpu.a(5), d.wrapping_add(extended), "ADDA.{size:?} {ea:?}");
            assert_eq!(m.cpu.ccr(), 0x15);
            let m = run_one(asm::suba(size, ea, 5), 0x0A);
            assert_eq!(m.cpu.a(5), d.wrapping_sub(extended), "SUBA.{size:?} {ea:?}");
            assert_eq!(m.cpu.ccr(), 0x0A);
            let m = run_one(asm::cmpa(size, ea, 5), X);
            let (_, ccr) = expect(Op::Cmp, Sz::L, extended, d, X);
            assert_eq!(m.cpu.a(5), d, "CMPA.{size:?} {ea:?}");
            assert_eq!(m.cpu.ccr(), ccr, "CMPA.{size:?} {ea:?} {s:#X},{d:#X}");
        }
    }
}

/// CMPM (Ay)+,(Ax)+.
#[test]
fn cmpm_compares_and_postincrements_both() {
    let mut rng = Rng::new(77);
    for round in 0..300 {
        let size = SIZES[round % 3];
        let (s, d) = (rng.operand() & size.mask(), rng.operand() & size.mask());
        let mut m = Machine::new(&asm::cmpm(size, 1, 2));
        prepare(&mut m, Ea::Ind(1), size, s, 0);
        m.cpu.set_a(2, OPERAND + 0x40);
        match size {
            Sz::B => m.bus.set_byte(OPERAND + 0x40, d as u8),
            Sz::W => m.bus.set_word(OPERAND + 0x40, d as u16),
            Sz::L => m.bus.set_long(OPERAND + 0x40, d),
        }
        m.cpu.set_ccr(X);
        m.step();
        let (_, ccr) = expect(Op::Cmp, size, s, d, X);
        assert_eq!(m.cpu.ccr(), ccr, "CMPM.{size:?} {s:#X},{d:#X}");
        assert_eq!(m.cpu.a(1), OPERAND + size.bytes());
        assert_eq!(m.cpu.a(2), OPERAND + 0x40 + size.bytes());
    }
}

/// PRM Table 3-18, NEG: V = Dm·Rm, C = Dm + Rm; X as C. NEGX: the same with
/// X subtracted too, and Z only ever cleared.
#[test]
fn neg_and_negx() {
    let mut rng = Rng::new(0xBEEF);
    for round in 0..1500 {
        let size = SIZES[round % 3];
        let d = rng.operand() & size.mask();
        let before = (rng.next() & 0x1F) as u8;
        let extended = round % 2 == 1;
        let x_in = u32::from(extended && before & X != 0);
        let r = 0u32.wrapping_sub(d).wrapping_sub(x_in) & size.mask();
        let (dm, rm) = (top(size, d), top(size, r));
        let mut ccr = (u8::from(dm && rm) * V) | (u8::from(dm || rm) * C);
        if rm {
            ccr |= N;
        }
        let z = if extended {
            r == 0 && before & Z != 0
        } else {
            r == 0
        };
        ccr |= u8::from(z) * Z;
        let ccr = with_x(ccr);
        for ea in [Ea::D(1), Ea::Ind(2), Ea::Dec(2)] {
            let words = if extended {
                asm::negx(size, ea)
            } else {
                asm::neg(size, ea)
            };
            let mut m = Machine::new(&words);
            let address = prepare(&mut m, ea, size, d, PROGRAM + 2);
            m.cpu.set_ccr(before);
            m.step();
            let name = if extended { "NEGX" } else { "NEG" };
            let context = format!("{name}.{size:?} {ea:?} {d:#X} ccr {before:#X}");
            assert_eq!(
                operand_value(&m, ea, size, address) & size.mask(),
                r,
                "{context}"
            );
            assert_eq!(m.cpu.ccr(), ccr, "{context}");
        }
    }
}

/// PRM "NEG": "C — Cleared if the result is zero; set otherwise."
#[test]
fn neg_hand_worked_cases() {
    let cases: [(Sz, u32, u32, &str); 5] = [
        (Sz::B, 0x00, 0x00, "Z"),
        (Sz::B, 0x01, 0xFF, "XNC"),
        (Sz::B, 0x80, 0x80, "XNVC"), // -(-128) does not fit
        (Sz::W, 0x8000, 0x8000, "XNVC"),
        (Sz::L, 0xFFFF_FFFF, 0x0000_0001, "XC"),
    ];
    for (size, d, result, flags) in cases {
        let m = run(asm::neg(size, Ea::D(0)), |m| {
            m.cpu.set_d(0, d);
            m.cpu.set_ccr(0);
        });
        assert_eq!(m.cpu.d(0) & size.mask(), result);
        assert_eq!(m.flags(), flags, "NEG.{size:?} {d:#X}");
    }
}

/// ADDX and SUBX (PRM Table 3-18): the formulas of ADD and SUB with X added
/// in, and "Z — Cleared if the result is nonzero; unchanged otherwise".
#[test]
fn addx_and_subx_between_registers_and_in_memory() {
    let mut rng = Rng::new(0xADD);
    for round in 0..2400 {
        let size = SIZES[round % 3];
        let subtract = (round / 3) % 2 == 1;
        let memory = (round / 6) % 2 == 1;
        let (s, d) = (rng.operand() & size.mask(), rng.operand() & size.mask());
        let before = (rng.next() & 0x1F) as u8;
        let x = u32::from(before & X != 0);
        let (r, vc) = if subtract {
            let r = d.wrapping_sub(s).wrapping_sub(x) & size.mask();
            (r, sub_vc(size, s, d, r))
        } else {
            let r = d.wrapping_add(s).wrapping_add(x) & size.mask();
            (r, add_vc(size, s, d, r))
        };
        let mut ccr = with_x(vc);
        if top(size, r) {
            ccr |= N;
        }
        if r == 0 && before & Z != 0 {
            ccr |= Z;
        }
        let words = if subtract {
            asm::subx(size, memory, 1, 2)
        } else {
            asm::addx(size, memory, 1, 2)
        };
        let mut m = Machine::new(&words);
        let context = format!("subtract {subtract} memory {memory} {size:?} {s:#X},{d:#X} X{x}");
        if memory {
            // -(A1),-(A2): the operands are just below the two registers.
            let (source_at, destination_at) = (OPERAND, OPERAND + 0x40);
            m.cpu.set_a(1, source_at + size.bytes());
            m.cpu.set_a(2, destination_at + size.bytes());
            match size {
                Sz::B => {
                    m.bus.set_byte(source_at, s as u8);
                    m.bus.set_byte(destination_at, d as u8);
                }
                Sz::W => {
                    m.bus.set_word(source_at, s as u16);
                    m.bus.set_word(destination_at, d as u16);
                }
                Sz::L => {
                    m.bus.set_long(source_at, s);
                    m.bus.set_long(destination_at, d);
                }
            }
            m.cpu.set_ccr(before);
            m.step();
            assert_eq!(m.cpu.a(1), source_at, "{context}");
            assert_eq!(m.cpu.a(2), destination_at, "{context}");
            let stored = operand_value(&m, Ea::Ind(2), size, Some(destination_at));
            assert_eq!(stored, r, "{context}");
        } else {
            m.cpu.set_d(1, s);
            m.cpu.set_d(2, d | !size.mask());
            m.cpu.set_ccr(before);
            m.step();
            assert_eq!(m.cpu.d(2), r | !size.mask(), "{context}");
        }
        assert_eq!(m.cpu.ccr(), ccr, "{context}");
    }
}

/// The use the manual's note describes: Z set beforehand, a multi-precision
/// operation, Z still set only if every part was zero.
#[test]
fn addx_keeps_z_across_a_multiprecision_add() {
    // $0000_0001_FFFF_FFFF + $0000_0000_0000_0001 = $0000_0002_0000_0000,
    // low halves in D1/D3, high halves in D0/D2.
    let words = program(&[
        asm::move_to_ccr(Ea::Imm(u32::from(Z))),
        asm::add(Sz::L, Ea::D(1), 3),
        asm::addx(Sz::L, false, 0, 2),
    ]);
    let mut m = Machine::new(&words);
    m.cpu.set_d(0, 0);
    m.cpu.set_d(1, 1);
    m.cpu.set_d(2, 1);
    m.cpu.set_d(3, 0xFFFF_FFFF);
    m.steps(3);
    assert_eq!((m.cpu.d(2), m.cpu.d(3)), (2, 0));
    assert_eq!(m.flags(), "", "the high part is not zero: Z cleared");

    // With a high part of zero, Z survives from the ADD.
    let mut m = Machine::new(&words);
    m.cpu.set_d(0, 0xFFFF_FFFF);
    m.cpu.set_d(1, 1);
    m.cpu.set_d(2, 0);
    m.cpu.set_d(3, 0xFFFF_FFFF);
    m.steps(3);
    assert_eq!((m.cpu.d(2), m.cpu.d(3)), (0, 0));
    assert_eq!(m.flags(), "XZC");
}

/// PRM "MULU", "MULS": word operands, 32-bit result, N and Z from it, V and
/// C cleared, X not affected.
#[test]
fn mulu_and_muls() {
    let mut rng = Rng::new(0x3355);
    for round in 0..2000 {
        let signed = round % 2 == 1;
        let (s, d) = (rng.operand(), rng.operand());
        let product = if signed {
            (i32::from(s as u16 as i16)).wrapping_mul(i32::from(d as u16 as i16)) as u32
        } else {
            (s & 0xFFFF).wrapping_mul(d & 0xFFFF)
        };
        let before = (rng.next() & 0x1F) as u8;
        let words = if signed {
            asm::muls(Ea::D(0), 1)
        } else {
            asm::mulu(Ea::D(0), 1)
        };
        let m = run(words, |m| {
            m.cpu.set_d(0, s);
            m.cpu.set_d(1, d);
            m.cpu.set_ccr(before);
        });
        assert_eq!(m.cpu.d(1), product, "signed {signed} {s:#X}*{d:#X}");
        assert_eq!(m.cpu.ccr(), nz(Sz::L, product) | (before & X));
    }
}

#[test]
fn multiply_hand_worked_cases() {
    let m = run(asm::mulu(Ea::Imm(0xFFFF), 1), |m| {
        m.cpu.set_d(1, 0x1234_FFFF)
    });
    assert_eq!(
        m.cpu.d(1),
        0xFFFE_0001,
        "65535 * 65535, upper word of Dn ignored"
    );
    let m = run(asm::muls(Ea::Imm(0xFFFF), 1), |m| {
        m.cpu.set_d(1, 0x0000_FFFF)
    });
    assert_eq!(m.cpu.d(1), 1, "-1 * -1");
    let m = run(asm::muls(Ea::Imm(0x8000), 1), |m| {
        m.cpu.set_d(1, 0x0000_0002)
    });
    assert_eq!(m.cpu.d(1), 0xFFFF_0000, "-32768 * 2");
    assert_eq!(m.cpu.ccr() & 0x0F, N);
}

#[test]
fn multiply_takes_its_source_from_every_data_mode() {
    for ea in data_modes(0x00FE) {
        let mut m = Machine::new(&asm::mulu(ea, 5));
        prepare(&mut m, ea, Sz::W, 0x00FE, PROGRAM + 2);
        m.cpu.set_d(5, 0x0000_0101);
        m.step();
        assert_eq!(m.cpu.d(5), 0xFE * 0x101, "{ea:?}");
    }
}

/// PRM "DIVU": 32 / 16 gives a 16-bit quotient in the low word and the
/// remainder in the high word; on overflow V is set "and the operands are
/// unaffected"; C always cleared; X not affected.
#[test]
fn divu() {
    let mut rng = Rng::new(0xD1);
    for _ in 0..3000 {
        let dividend = rng.operand();
        let divisor = (rng.operand() & 0xFFFF).max(1);
        let before = (rng.next() & 0x1F) as u8;
        let m = run(asm::divu(Ea::D(0), 1), |m| {
            m.cpu.set_d(0, 0xFFFF_0000 | divisor);
            m.cpu.set_d(1, dividend);
            m.cpu.set_ccr(before);
        });
        let quotient = dividend / divisor;
        let context = format!("{dividend:#X} / {divisor:#X}");
        if quotient > 0xFFFF {
            assert_eq!(m.cpu.d(1), dividend, "{context}: operand unaffected");
            // V set, C cleared, X unaffected; N and Z are undefined.
            assert_eq!(m.cpu.ccr() & (X | V | C), (before & X) | V, "{context}");
        } else {
            let remainder = dividend % divisor;
            assert_eq!(m.cpu.d(1), remainder << 16 | quotient, "{context}");
            assert_eq!(m.cpu.ccr(), nz(Sz::W, quotient) | (before & X), "{context}");
        }
        assert_eq!(m.cpu.pc(), PROGRAM + 2);
    }
}

/// PRM "DIVS": as DIVU for signed operands; "The sign of the remainder is
/// the same as the sign of the dividend."
#[test]
fn divs() {
    let mut rng = Rng::new(0xD5);
    for _ in 0..3000 {
        let dividend = rng.operand() as i32;
        let mut divisor = rng.operand() as u16 as i16;
        if divisor == 0 {
            divisor = -7;
        }
        let before = (rng.next() & 0x1F) as u8;
        let m = run(asm::divs(Ea::D(0), 1), |m| {
            m.cpu.set_d(0, u32::from(divisor as u16));
            m.cpu.set_d(1, dividend as u32);
            m.cpu.set_ccr(before);
        });
        // Worked in 64 bits and by magnitudes, not with the language's
        // signed division.
        let negative = (dividend < 0) != (divisor < 0);
        let magnitude = i64::from(dividend).unsigned_abs() / i64::from(divisor).unsigned_abs();
        let rest = i64::from(dividend).unsigned_abs() % i64::from(divisor).unsigned_abs();
        let quotient = if negative {
            -(magnitude as i64)
        } else {
            magnitude as i64
        };
        let remainder = if dividend < 0 {
            -(rest as i64)
        } else {
            rest as i64
        };
        let context = format!("{dividend} / {divisor}");
        if !(-32768..=32767).contains(&quotient) {
            assert_eq!(m.cpu.d(1), dividend as u32, "{context}: operand unaffected");
            assert_eq!(m.cpu.ccr() & (X | V | C), (before & X) | V, "{context}");
        } else {
            let expected = (remainder as u32 & 0xFFFF) << 16 | (quotient as u32 & 0xFFFF);
            assert_eq!(m.cpu.d(1), expected, "{context}");
            assert_eq!(
                m.cpu.ccr(),
                nz(Sz::W, quotient as u32) | (before & X),
                "{context}"
            );
        }
    }
}

#[test]
fn divide_hand_worked_cases() {
    // 100 / 7 = 14 remainder 2.
    let m = run(asm::divu(Ea::Imm(7), 1), |m| m.cpu.set_d(1, 100));
    assert_eq!(m.cpu.d(1), 0x0002_000E);
    // -100 / 7 = -14 remainder -2.
    let m = run(asm::divs(Ea::Imm(7), 1), |m| {
        m.cpu.set_d(1, (-100i32) as u32)
    });
    assert_eq!(m.cpu.d(1), 0xFFFE_FFF2);
    assert_eq!(m.cpu.ccr() & 0x0F, N);
    // 100 / -7 = -14 remainder 2.
    let m = run(asm::divs(Ea::Imm(0xFFF9), 1), |m| m.cpu.set_d(1, 100));
    assert_eq!(m.cpu.d(1), 0x0002_FFF2);
    // $10000 / 1 does not fit 16 bits.
    let m = run(asm::divu(Ea::Imm(1), 1), |m| {
        m.cpu.set_d(1, 0x0001_0000);
        m.cpu.set_ccr(0);
    });
    assert_eq!(m.cpu.d(1), 0x0001_0000);
    assert_eq!(m.cpu.ccr() & (V | C), V);
    // The most negative dividend by -1: overflow, and no arithmetic fault.
    let m = run(asm::divs(Ea::Imm(0xFFFF), 1), |m| {
        m.cpu.set_d(1, 0x8000_0000)
    });
    assert_eq!(m.cpu.d(1), 0x8000_0000);
    assert_eq!(m.cpu.ccr() & (V | C), V);
    // -32768 fits, 32768 does not.
    let m = run(asm::divs(Ea::Imm(0xFFFF), 1), |m| {
        m.cpu.set_d(1, 0x0000_8000)
    });
    assert_eq!(m.cpu.d(1), 0x0000_8000);
    assert_eq!(m.cpu.ccr() & (N | Z | V | C), N);
    let m = run(asm::divs(Ea::Imm(1), 1), |m| m.cpu.set_d(1, 0x0000_8000));
    assert_eq!(m.cpu.ccr() & (V | C), V);
}

#[test]
fn divide_takes_its_source_from_every_data_mode() {
    for ea in data_modes(0x0010) {
        let mut m = Machine::new(&asm::divu(ea, 5));
        prepare(&mut m, ea, Sz::W, 0x0010, PROGRAM + 2);
        m.cpu.set_d(5, 0x0000_1235);
        m.step();
        assert_eq!(m.cpu.d(5), 0x0005_0123, "{ea:?}");
    }
}
