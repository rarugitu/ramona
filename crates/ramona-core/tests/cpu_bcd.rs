//! Binary-coded decimal: ABCD, SBCD, NBCD.
//!
//! Expected results are worked in ordinary decimal arithmetic on the two
//! digits of each byte. The manual defines these instructions for "packed
//! binary-coded decimal numbers", so the tests use valid digits only, and
//! check only the codes the manual defines: X and C from the decimal carry,
//! Z cleared for a nonzero result and unchanged otherwise. N and V are
//! undefined.

mod common;

use common::*;

fn to_bcd(value: u32) -> u8 {
    (((value / 10) << 4) | (value % 10)) as u8
}

/// All four combinations of X and Z before the instruction.
const BEFORE: [u8; 4] = [0, X, Z, X | Z];

/// The codes the manual defines, from the ones before.
fn defined(before: u8, result: u8, carry: bool) -> u8 {
    let mut ccr = if carry { X | C } else { 0 };
    if result == 0 && before & Z != 0 {
        ccr |= Z;
    }
    ccr
}

const DEFINED: u8 = X | Z | C;

/// ABCD Dy,Dx for every pair of two-digit numbers, with and without X.
#[test]
fn abcd_adds_decimal_numbers() {
    for a in 0..100u32 {
        for b in 0..100u32 {
            for before in BEFORE {
                let x = u32::from(before & X != 0);
                let sum = a + b + x;
                let (result, carry) = (to_bcd(sum % 100), sum >= 100);
                let mut m = Machine::new(&asm::abcd(false, 1, 2));
                m.cpu.set_d(1, 0xFFFF_FF00 | u32::from(to_bcd(a)));
                m.cpu.set_d(2, 0x1234_5600 | u32::from(to_bcd(b)));
                m.cpu.set_ccr(before);
                m.step();
                assert_eq!(
                    m.cpu.d(2),
                    0x1234_5600 | u32::from(result),
                    "{a} + {b} + {x}"
                );
                assert_eq!(
                    m.cpu.ccr() & DEFINED,
                    defined(before, result, carry),
                    "{a}+{b}+{x}"
                );
            }
        }
    }
}

/// SBCD Dy,Dx: destination - source - X.
#[test]
fn sbcd_subtracts_decimal_numbers() {
    for a in 0..100u32 {
        for b in 0..100u32 {
            for before in BEFORE {
                let x = u32::from(before & X != 0);
                // destination a, source b
                let borrow = a < b + x;
                let difference = (100 + a - b - x) % 100;
                let result = to_bcd(difference);
                let mut m = Machine::new(&asm::sbcd(false, 1, 2));
                m.cpu.set_d(1, u32::from(to_bcd(b)));
                m.cpu.set_d(2, 0xABCD_EF00 | u32::from(to_bcd(a)));
                m.cpu.set_ccr(before);
                m.step();
                assert_eq!(
                    m.cpu.d(2),
                    0xABCD_EF00 | u32::from(result),
                    "{a} - {b} - {x}"
                );
                assert_eq!(
                    m.cpu.ccr() & DEFINED,
                    defined(before, result, borrow),
                    "{a}-{b}-{x}"
                );
            }
        }
    }
}

/// NBCD: "This instruction produces the tens complement of the destination
/// if the extend bit is zero or the nines complement if the extend bit is
/// one."
#[test]
fn nbcd_negates_a_decimal_number() {
    for a in 0..100u32 {
        for before in BEFORE {
            let x = u32::from(before & X != 0);
            let result = to_bcd((200 - a - x) % 100);
            let borrow = a + x > 0;
            for ea in data_alterable_modes() {
                let mut m = Machine::new(&asm::nbcd(ea));
                let address = prepare(&mut m, ea, Sz::B, u32::from(to_bcd(a)), PROGRAM + 2);
                m.cpu.set_ccr(before);
                m.step();
                let stored = operand_value(&m, ea, Sz::B, address) as u8;
                assert_eq!(stored, result, "NBCD {ea:?} of {a} with X {x}");
                assert_eq!(m.cpu.ccr() & DEFINED, defined(before, result, borrow));
            }
        }
    }
}

/// The memory form: -(Ay),-(Ax), a byte each, source read first.
#[test]
fn abcd_and_sbcd_in_memory() {
    for (a, b, x) in [
        (19u32, 28u32, 0u32),
        (99, 1, 0),
        (50, 49, 1),
        (0, 0, 0),
        (7, 93, 0),
    ] {
        let before = if x == 1 { X | Z } else { Z };
        // ABCD -(A1),-(A2)
        let mut m = Machine::new(&asm::abcd(true, 1, 2));
        m.cpu.set_a(1, OPERAND + 1);
        m.cpu.set_a(2, OPERAND + 0x11);
        m.bus.set_byte(OPERAND, to_bcd(a));
        m.bus.set_byte(OPERAND + 0x10, to_bcd(b));
        m.cpu.set_ccr(before);
        m.step();
        let sum = a + b + x;
        assert_eq!(
            m.bus.byte(OPERAND + 0x10),
            to_bcd(sum % 100),
            "{a} + {b} + {x}"
        );
        assert_eq!(m.bus.byte(OPERAND), to_bcd(a), "the source is not written");
        assert_eq!((m.cpu.a(1), m.cpu.a(2)), (OPERAND, OPERAND + 0x10));
        assert_eq!(
            m.cpu.ccr() & DEFINED,
            defined(before, to_bcd(sum % 100), sum >= 100)
        );

        // SBCD -(A1),-(A2): destination b, source a
        let mut m = Machine::new(&asm::sbcd(true, 1, 2));
        m.cpu.set_a(1, OPERAND + 1);
        m.cpu.set_a(2, OPERAND + 0x11);
        m.bus.set_byte(OPERAND, to_bcd(a));
        m.bus.set_byte(OPERAND + 0x10, to_bcd(b));
        m.cpu.set_ccr(before);
        m.step();
        let result = to_bcd((100 + b - a - x) % 100);
        assert_eq!(m.bus.byte(OPERAND + 0x10), result, "{b} - {a} - {x}");
        assert_eq!(m.cpu.ccr() & DEFINED, defined(before, result, b < a + x));
    }
}

/// With the stack pointer the predecrement of a byte is two (PRM 2.2.5).
#[test]
fn abcd_through_the_stack_pointer_keeps_it_even() {
    let mut m = Machine::new(&asm::abcd(true, 7, 7));
    m.cpu.set_a(7, OPERAND + 4);
    m.bus.set_byte(OPERAND + 2, 0x15);
    m.bus.set_byte(OPERAND, 0x27);
    m.cpu.set_ccr(0);
    m.step();
    assert_eq!(m.cpu.a(7), OPERAND);
    assert_eq!(m.bus.byte(OPERAND), 0x42);
}

/// A multi-digit sum, low byte first, as the manual's note on Z intends:
/// 0999 + 0001 = 1000.
#[test]
fn abcd_chain_carries_and_keeps_z() {
    let words = program(&[
        asm::move_to_ccr(Ea::Imm(u32::from(Z))),
        asm::abcd(true, 1, 2),
        asm::abcd(true, 1, 2),
    ]);
    let mut m = Machine::new(&words);
    m.bus.set_word(OPERAND, 0x0001);
    m.bus.set_word(OPERAND + 0x10, 0x0999);
    m.cpu.set_a(1, OPERAND + 2);
    m.cpu.set_a(2, OPERAND + 0x12);
    m.steps(3);
    assert_eq!(m.bus.word(OPERAND + 0x10), 0x1000);
    assert_eq!(
        m.cpu.ccr() & DEFINED,
        0,
        "not zero, no carry out of the top"
    );

    // 0099 + 9901 = (1)0000: zero in every byte and a carry out.
    let mut m = Machine::new(&words);
    m.bus.set_word(OPERAND, 0x0099);
    m.bus.set_word(OPERAND + 0x10, 0x9901);
    m.cpu.set_a(1, OPERAND + 2);
    m.cpu.set_a(2, OPERAND + 0x12);
    m.steps(3);
    assert_eq!(m.bus.word(OPERAND + 0x10), 0x0000);
    assert_eq!(m.cpu.ccr() & DEFINED, X | Z | C);
}
