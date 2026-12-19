//! The instructions that the MC68EC020 has and the MC68000 has not: what
//! they do to registers, memory and condition codes. The expected values are
//! worked out here from the descriptions in the Programmer's Reference
//! Manual (PRM), not from the processor.

mod common;

use common::asm::{cmpi, nop, tst};
use common::ec020::asm20::*;
use common::ec020::*;
use common::*;
use ramona_core::bus::FunctionCode;

/// The ways to say in memory where [`OPERAND`] is, for control modes.
fn control_modes() -> Vec<Ea> {
    vec![
        Ea::Ind(2),
        Ea::Disp(2, -0x20),
        Ea::Idx(2, Xn::Dl(3), 0x10),
        Ea::AbsW(OPERAND as u16),
        Ea::AbsL(OPERAND),
    ]
}

fn start(program: &[Vec<u16>]) -> Machine20 {
    Machine20::new(&program.concat())
}

/// Sets up the registers so that each of the [`control_modes`] is
/// [`OPERAND`].
fn aim(m: &mut Machine20, ea: Ea) {
    m.cpu.set_d(3, 0x40);
    match ea {
        Ea::Ind(_) | Ea::Inc(_) => m.cpu.set_a(2, OPERAND),
        Ea::Disp(_, d) => m.cpu.set_a(2, OPERAND.wrapping_sub(d as u32)),
        Ea::Idx(..) => m.cpu.set_a(2, OPERAND - 0x50),
        _ => {}
    }
}

fn set_x(m: &mut Machine20, x: bool) {
    // All others set, to see them cleared.
    m.cpu.set_ccr(if x { 0x1F } else { 0x0F });
}

// ----- bit fields ------------------------------------------------------------------

/// A bit field the slow way: as a row of bits, the first being the most
/// significant.
struct Bits(Vec<bool>);

impl Bits {
    fn value(&self) -> u32 {
        self.0.iter().fold(0, |v, &bit| v << 1 | u32::from(bit))
    }
    fn signed(&self) -> u32 {
        let fill = if self.0[0] { u32::MAX } else { 0 };
        self.0.iter().fold(fill, |v, &bit| v << 1 | u32::from(bit))
    }
    fn first_one(&self) -> u32 {
        self.0.iter().position(|&bit| bit).unwrap_or(self.0.len()) as u32
    }
    /// What the instruction makes of the field.
    fn changed(&self, kind: u16, insert: u32) -> Vec<bool> {
        let width = self.0.len();
        (0..width)
            .map(|n| match kind {
                BFCHG => !self.0[n],
                BFCLR => false,
                BFSET => true,
                BFINS => insert >> (width - 1 - n) & 1 != 0,
                _ => self.0[n],
            })
            .collect()
    }
}

fn check_field_results(
    m: &Machine20,
    kind: u16,
    field: &Bits,
    offset: u32,
    insert: u32,
    what: &str,
) {
    let expected = match kind {
        BFEXTU => field.value(),
        BFEXTS => field.signed(),
        BFFFO => offset.wrapping_add(field.first_one()),
        _ => insert,
    };
    assert_eq!(m.cpu.d(1), expected, "{what}: the register");
    let tested = if kind == BFINS {
        Bits(field.changed(BFINS, insert))
    } else {
        Bits(field.0.clone())
    };
    let mut codes = X;
    if tested.0[0] {
        codes |= N;
    }
    if tested.value() == 0 {
        codes |= Z;
    }
    assert_eq!(m.cpu.ccr(), codes, "{what}: the condition codes");
}

#[test]
fn bit_fields_in_memory() {
    let mut rng = Rng::new(0xB17F);
    for kind in 0..8 {
        for round in 0..600 {
            let width = if round < 64 {
                round / 2 + 1
            } else {
                rng.next() % 32 + 1
            };
            // Offsets from the instruction are 0 to 31; those from a register
            // go both ways from the base.
            let dynamic = round % 3 != 0;
            let offset = if dynamic {
                (rng.next() % 4096) as i32 - 2048
            } else {
                (rng.next() % 32) as i32
            };
            let offset_part = if dynamic {
                Part::In(4)
            } else {
                Part::Is(offset as u16)
            };
            let width_part = if round % 2 == 0 {
                Part::In(5)
            } else {
                Part::Is(width as u16)
            };
            let ea = control_modes()[(round % 5) as usize];
            let mut m = start(&[bit_field(kind, ea, offset_part, width_part, 1), nop()]);
            aim(&mut m, ea);
            set_x(&mut m, true);
            for at in OPERAND - 0x200..OPERAND + 0x200 {
                let byte = match round % 4 {
                    0 => 0,
                    _ => rng.next() as u8,
                };
                m.bus.set_byte(at, byte);
            }
            let insert = rng.operand();
            m.cpu.set_d(1, insert);
            m.cpu.set_d(4, offset as u32);
            // Only the low five bits of a width in a register count.
            m.cpu.set_d(5, (rng.next() & !31) | (width & 31));

            let bit_at = |m: &Machine20, n: i32| {
                let bit = OPERAND as i32 * 8 + offset + n;
                m.bus.byte((bit >> 3) as u32) >> (7 - (bit & 7)) & 1 != 0
            };
            let field = Bits((0..width as i32).map(|n| bit_at(&m, n)).collect());
            let mut memory = m.bus.ram.clone();
            for (n, bit) in field.changed(kind, insert).into_iter().enumerate() {
                let at = OPERAND as i32 * 8 + offset + n as i32;
                let mask = 0x80u8 >> (at & 7);
                let byte = &mut memory[(at >> 3) as usize];
                *byte = if bit { *byte | mask } else { *byte & !mask };
            }
            let what = format!("kind {kind} {ea:?} offset {offset} width {width}");
            m.step();
            check_field_results(&m, kind, &field, offset as u32, insert, &what);
            assert!(m.bus.ram == memory, "{what}: memory");
            // No byte outside the field is touched.
            let first = (OPERAND as i32 * 8 + offset) >> 3;
            let last = (OPERAND as i32 * 8 + offset + width as i32 - 1) >> 3;
            for event in m.bus.operand_cycles() {
                let (at, bytes) = match event {
                    Event::Read(at, bytes, _) | Event::Write(at, bytes, _, _) => (at, bytes),
                    _ => unreachable!(),
                };
                assert!(
                    at as i32 >= first && (at + bytes) as i32 - 1 <= last,
                    "{what}: {event:X?} is outside {first:X} to {last:X}"
                );
            }
        }
    }
}

#[test]
fn bit_fields_in_a_register_wrap_around() {
    let mut rng = Rng::new(0x9E9);
    for kind in 0..8 {
        for offset in 0..32u32 {
            for width in 1..=32u32 {
                let dynamic = (offset + width) % 2 == 0;
                // In a register only the low five bits of the offset choose
                // the field.
                let full = if dynamic {
                    (rng.next() & !31) | offset
                } else {
                    offset
                };
                let offset_part = if dynamic {
                    Part::In(4)
                } else {
                    Part::Is(offset as u16)
                };
                let program = bit_field(kind, Ea::D(2), offset_part, Part::Is(width as u16), 1);
                let mut m = start(&[program, nop()]);
                let data = if width % 5 == 0 { 0 } else { rng.next() };
                let insert = rng.next();
                m.cpu.set_d(1, insert);
                m.cpu.set_d(2, data);
                m.cpu.set_d(4, full);
                m.cpu.set_ccr(0x1F);
                let place = |n: u32| 31 - (offset + n) % 32;
                let field = Bits((0..width).map(|n| data >> place(n) & 1 != 0).collect());
                let mut result = data;
                for (n, bit) in field.changed(kind, insert).into_iter().enumerate() {
                    let mask = 1 << place(n as u32);
                    result = if bit { result | mask } else { result & !mask };
                }
                m.step();
                let what = format!("kind {kind} offset {full:#X} width {width}");
                assert_eq!(m.cpu.d(2), result, "{what}: D2");
                check_field_results(&m, kind, &field, full, insert, &what);
            }
        }
    }
}

#[test]
fn a_bit_field_that_can_be_worked_out_by_hand() {
    // Bits 4 to 15 of $12345678: $234; as a signed number, bit 12 being
    // clear, the same. Bits 24 to 39 of the bytes 12 34 56 78 9A: $789A.
    let mut m = start(&[
        bit_field(BFEXTU, Ea::Ind(2), Part::Is(4), Part::Is(12), 1),
        bit_field(BFEXTU, Ea::Ind(2), Part::Is(24), Part::Is(16), 3),
        bit_field(BFEXTS, Ea::Ind(2), Part::Is(0), Part::Is(32), 4),
    ]);
    m.cpu.set_a(2, OPERAND);
    m.bus.set_bytes(OPERAND, &[0x12, 0x34, 0x56, 0x78, 0x9A]);
    m.step();
    assert_eq!(m.cpu.d(1), 0x234);
    m.step();
    assert_eq!(m.cpu.d(3), 0x789A);
    // All 32 bits, with a width written as 0.
    m.step();
    assert_eq!(m.cpu.d(4), 0x1234_5678);
}

#[test]
fn bit_fields_read_program_space_through_the_program_counter() {
    for kind in [BFTST, BFEXTU, BFEXTS, BFFFO] {
        let mut m = start(&[
            bit_field(kind, Ea::PcDisp(0x40), Part::Is(0), Part::Is(8), 1),
            nop(),
        ]);
        // The displacement counts from its own word, at PROGRAM + 4.
        m.bus.set_byte(PROGRAM + 0x44, 0x81);
        m.step();
        assert!(m.bus.log.contains(&Event::Read(
            PROGRAM + 0x44,
            1,
            FunctionCode::SupervisorProgram
        )));
        assert_eq!(m.cpu.ccr(), N);
    }
}

// ----- multiplication and division ------------------------------------------------------

/// Data modes for a long operand.
fn long_sources(value: u32) -> Vec<Ea> {
    let mut modes = control_modes();
    modes.extend([Ea::D(6), Ea::Inc(2), Ea::Imm(value)]);
    modes
}

fn put_long(m: &mut Machine20, ea: Ea, value: u32) {
    aim(m, ea);
    if ea == Ea::D(6) {
        m.cpu.set_d(6, value);
    } else {
        m.bus.set_long(OPERAND, value);
    }
}

#[test]
fn long_multiplication() {
    let mut rng = Rng::new(0x3131);
    for round in 0..4000 {
        let (a, b) = (rng.operand(), rng.operand());
        let signed = round % 2 == 0;
        let wide = round % 4 < 2;
        let modes = long_sources(a);
        let ea = modes[round % modes.len()];
        let mut m = start(&[mul_l(signed, ea, 0, wide.then_some(1)), nop()]);
        put_long(&mut m, ea, a);
        m.cpu.set_d(0, b);
        m.cpu.set_d(1, 0x5555_5555);
        m.cpu.set_ccr(0x1F);
        m.step();
        let product: i128 = if signed {
            i128::from(a as i32) * i128::from(b as i32)
        } else {
            i128::from(a) * i128::from(b)
        };
        let what = format!("{a:X} * {b:X} signed {signed} wide {wide} {ea:?}");
        assert_eq!(m.cpu.d(0), product as u32, "{what}");
        let (negative, zero, overflow);
        if wide {
            assert_eq!(m.cpu.d(1), (product >> 32) as u32, "{what}");
            negative = product as u64 >> 63 != 0;
            zero = product == 0;
            overflow = false;
        } else {
            assert_eq!(m.cpu.d(1), 0x5555_5555, "{what}");
            negative = product as u32 >> 31 != 0;
            zero = product as u32 == 0;
            overflow = if signed {
                product != i128::from(product as i32)
            } else {
                product != i128::from(product as u32)
            };
        }
        let mut codes = X;
        codes |= if negative { N } else { 0 };
        codes |= if zero { Z } else { 0 };
        codes |= if overflow { V } else { 0 };
        assert_eq!(m.cpu.ccr(), codes, "{what}");
    }
}

#[test]
fn long_division() {
    let mut rng = Rng::new(0xD1D1);
    let mut overflows = 0;
    for round in 0..6000 {
        let (mut high, low, divisor) = (rng.operand(), rng.operand(), rng.operand());
        let signed = round % 2 == 0;
        let wide = round % 4 < 2;
        if round % 8 < 4 {
            // So that the quotient often fits.
            high = if rng.next().is_multiple_of(2) {
                0
            } else {
                u32::MAX
            };
        }
        if divisor == 0 {
            continue;
        }
        let modes = long_sources(divisor);
        let ea = modes[round % modes.len()];
        let mut m = start(&[div_l(signed, wide, ea, 1, 0), nop()]);
        put_long(&mut m, ea, divisor);
        m.cpu.set_d(0, low);
        m.cpu.set_d(1, high);
        m.cpu.set_ccr(0x1F);
        m.step();
        let (dividend, divisor): (i128, i128) = match (signed, wide) {
            (true, true) => (
                i128::from((u64::from(high) << 32 | u64::from(low)) as i64),
                i128::from(divisor as i32),
            ),
            (true, false) => (i128::from(low as i32), i128::from(divisor as i32)),
            (false, true) => (
                i128::from(u64::from(high) << 32 | u64::from(low)),
                i128::from(divisor),
            ),
            (false, false) => (i128::from(low), i128::from(divisor)),
        };
        // Rounded towards zero; the remainder has the sign of the dividend.
        let quotient = dividend / divisor;
        let remainder = dividend - quotient * divisor;
        let what = format!("{dividend:X} / {divisor:X} signed {signed} wide {wide}");
        let range = if signed {
            -(1i128 << 31)..1 << 31
        } else {
            0..1 << 32
        };
        if range.contains(&quotient) {
            assert_eq!(m.cpu.d(0), quotient as u32, "{what}");
            assert_eq!(m.cpu.d(1), remainder as u32, "{what}");
            let mut codes = X;
            codes |= if quotient as u32 >> 31 != 0 { N } else { 0 };
            codes |= if quotient == 0 { Z } else { 0 };
            assert_eq!(m.cpu.ccr(), codes, "{what}");
        } else {
            overflows += 1;
            assert_eq!((m.cpu.d(0), m.cpu.d(1)), (low, high), "{what}");
            // N and Z are undefined.
            assert_eq!(m.cpu.ccr() & (X | V | C), X | V, "{what}");
        }
    }
    assert!(overflows > 100, "{overflows}");
}

#[test]
fn division_into_one_register_keeps_the_quotient() {
    // DIVU.L D2,D0: 100 / 7 = 14, remainder 2.
    let mut m = start(&[div_l(false, false, Ea::D(2), 0, 0), nop()]);
    m.cpu.set_d(0, 100);
    m.cpu.set_d(2, 7);
    m.step();
    assert_eq!(m.cpu.d(0), 14);
}

#[test]
fn the_smallest_number_by_minus_one_overflows() {
    for (wide, high, low) in [
        (false, 0, 0x8000_0000),
        (true, 0x8000_0000, 0),
        (true, 0, 0x8000_0000),
    ] {
        let mut m = start(&[div_l(true, wide, Ea::D(2), 1, 0), nop()]);
        m.cpu.set_d(0, low);
        m.cpu.set_d(1, high);
        m.cpu.set_d(2, u32::MAX);
        m.step();
        assert_eq!((m.cpu.d(1), m.cpu.d(0)), (high, low));
        // -2^31 by -1 is 2^31, one too many; in 64 bits $80000000 is
        // positive, and by -1 it is -2^31, which fits.
        let fits = wide && high == 0;
        assert_eq!(m.cpu.ccr() & V != 0, !fits);
    }
}

// ----- compare and swap ---------------------------------------------------------------------

fn compare(size: Sz, destination: u32, source: u32) -> u8 {
    let (d, s) = (destination & size.mask(), source & size.mask());
    let result = d.wrapping_sub(s) & size.mask();
    let msb = size.msb();
    let mut codes = 0;
    codes |= if result & msb != 0 { N } else { 0 };
    codes |= if result == 0 { Z } else { 0 };
    // Overflow: operands of different sign, and the result has not the
    // sign of the destination. Carry: a borrow.
    codes |= if (d ^ s) & (d ^ result) & msb != 0 {
        V
    } else {
        0
    };
    codes |= if s > d { C } else { 0 };
    codes
}

#[test]
fn compare_and_swap() {
    let mut rng = Rng::new(0xCA5);
    for round in 0..3000 {
        let size = SIZES[round % 3];
        let modes = [
            Ea::Ind(2),
            Ea::Inc(2),
            Ea::Dec(2),
            Ea::Disp(2, -0x20),
            Ea::AbsL(OPERAND),
        ];
        let ea = modes[round % 5];
        let memory = rng.operand() & size.mask();
        let dc = if round % 2 == 0 {
            // Equal in the operand size, different above it.
            (rng.next() & !size.mask()) | memory
        } else {
            rng.operand()
        };
        let du = rng.next();
        let mut m = start(&[cas(size, 0, 1, ea), nop()]);
        aim(&mut m, ea);
        if let Ea::Dec(_) = ea {
            m.cpu.set_a(2, OPERAND + size.bytes());
        }
        m.bus.set_long(OPERAND, 0xA5A5_A5A5);
        m.bus.set_sized(OPERAND, size, memory);
        let behind = m.bus.long(OPERAND + size.bytes());
        m.cpu.set_d(0, dc);
        m.cpu.set_d(1, du);
        m.cpu.set_ccr(0x1F);
        m.step();
        let equal = (dc ^ memory) & size.mask() == 0;
        let what = format!("{size:?} {ea:?} {memory:X} {dc:X} {du:X}");
        let stored = m.bus.sized(OPERAND, size);
        assert_eq!(
            stored,
            if equal { du & size.mask() } else { memory },
            "{what}"
        );
        assert_eq!(m.bus.long(OPERAND + size.bytes()), behind, "{what}");
        let expected = if equal {
            dc
        } else {
            (dc & !size.mask()) | memory
        };
        assert_eq!(m.cpu.d(0), expected, "{what}");
        assert_eq!(m.cpu.d(1), du, "{what}");
        assert_eq!(m.cpu.ccr(), X | compare(size, memory, dc), "{what}");
        match ea {
            Ea::Inc(_) => assert_eq!(m.cpu.a(2), OPERAND + size.bytes()),
            Ea::Dec(_) => assert_eq!(m.cpu.a(2), OPERAND),
            _ => {}
        }
        let writes = m
            .bus
            .operand_cycles()
            .iter()
            .filter(|event| matches!(event, Event::Write(..)))
            .count();
        assert_eq!(writes, usize::from(equal), "{what}");
    }
}

#[test]
fn compare_and_swap_two() {
    for size in [Sz::W, Sz::L] {
        for (first, second) in [(true, true), (true, false), (false, true), (false, false)] {
            let (one, two) = (0x1234_5678 & size.mask(), 0x8765_4321 & size.mask());
            let mut m = start(&[cas2(size, [0, 1], [2, 3], [8 + 2, 4]), nop()]);
            let at = OPERAND + 0x20;
            m.cpu.set_a(2, OPERAND);
            m.cpu.set_d(4, at);
            let upper = 0xDEAD_0000 & !size.mask();
            m.cpu.set_d(0, upper | if first { one } else { 1 });
            m.cpu.set_d(1, upper | if second { two } else { 2 });
            m.cpu.set_d(2, 0xAAAA_BBBB);
            m.cpu.set_d(3, 0xCCCC_DDDD);
            let top = 32 - size.bits();
            m.bus.set_long(OPERAND, one << top);
            m.bus.set_long(at, two << top);
            m.cpu.set_ccr(0x1F);
            m.step();
            let what = format!("{size:?} {first} {second}");
            let memory = (m.bus.long(OPERAND) >> top, m.bus.long(at) >> top);
            if first && second {
                assert_eq!(
                    memory,
                    (0xAAAA_BBBB & size.mask(), 0xCCCC_DDDD & size.mask()),
                    "{what}"
                );
                assert_eq!(m.cpu.ccr(), X | Z, "{what}");
            } else {
                assert_eq!(memory, (one, two), "{what}");
                // Both compare operands are loaded.
                assert_eq!(m.cpu.d(0), upper | one, "{what}");
                assert_eq!(m.cpu.d(1), upper | two, "{what}");
                let codes = if first {
                    compare(size, two, 2)
                } else {
                    compare(size, one, 1)
                };
                assert_eq!(m.cpu.ccr(), X | codes, "{what}");
            }
        }
    }
}

#[test]
fn a_failed_double_compare_into_one_register_leaves_the_first_operand() {
    let mut m = start(&[cas2(Sz::L, [0, 0], [2, 3], [10, 11]), nop()]);
    m.cpu.set_a(2, OPERAND);
    m.cpu.set_a(3, OPERAND + 4);
    m.bus.set_long(OPERAND, 111);
    m.bus.set_long(OPERAND + 4, 222);
    m.step();
    assert_eq!(m.cpu.d(0), 111);
}

// ----- bounds ------------------------------------------------------------------------------------

#[test]
fn compare_with_two_bounds() {
    let mut rng = Rng::new(0xB0B0);
    let extend = |size: Sz, value: u32| match size {
        Sz::B => value as u8 as i8 as i32,
        Sz::W => value as u16 as i16 as i32,
        Sz::L => value as i32,
    };
    for round in 0..4000 {
        let size = SIZES[round % 3];
        let signed = round % 2 == 0;
        let address_register = signed && round % 4 == 0;
        let (a, b) = (rng.operand() & size.mask(), rng.operand() & size.mask());
        // The lower bound first, in the sense that is compared.
        let swap = if signed {
            extend(size, a) > extend(size, b)
        } else {
            a > b
        };
        let (lower, upper) = if swap { (b, a) } else { (a, b) };
        let value = match round % 7 {
            0 => lower,
            1 => upper,
            _ => rng.operand(),
        };
        let value = if address_register && round % 7 < 2 {
            extend(size, value) as u32
        } else {
            value
        };
        let modes = control_modes();
        let ea = modes[round % modes.len()];
        let register = if address_register { 8 + 5 } else { 1 };
        let trapping = round % 5 == 0;
        let instruction = if trapping {
            chk2(size, ea, register)
        } else {
            cmp2(size, ea, register)
        };
        let next = PROGRAM + 2 * instruction.len() as u32;
        let mut m = start(&[instruction, nop()]);
        aim(&mut m, ea);
        m.cpu.set_d(1, value);
        m.cpu.set_a(5, value);
        for (at, bound) in [(OPERAND, lower), (OPERAND + size.bytes(), upper)] {
            m.bus.set_sized(at, size, bound);
        }
        m.cpu.set_ccr(0x1F);
        m.step();
        let (value, lower, upper) = if signed {
            let value = if address_register {
                value as i32
            } else {
                extend(size, value)
            };
            (
                i64::from(value),
                i64::from(extend(size, lower)),
                i64::from(extend(size, upper)),
            )
        } else {
            (
                i64::from(value & size.mask()),
                i64::from(lower),
                i64::from(upper),
            )
        };
        let out = value < lower || value > upper;
        let equal = value == lower || value == upper;
        let what = format!("{value:X} in {lower:X}..={upper:X} {size:?} signed {signed}");
        let codes = if trapping && out {
            assert_eq!(m.cpu.pc(), handler(6), "{what}");
            let sp = m.cpu.a(7);
            assert_eq!(m.bus.long(sp + 2), next, "{what}");
            assert_eq!(m.bus.word(sp + 6), 0x2018, "{what}");
            assert_eq!(m.bus.long(sp + 8), PROGRAM, "{what}");
            m.bus.word(sp) as u8
        } else {
            assert_eq!(m.cpu.pc(), next, "{what}");
            m.cpu.ccr()
        };
        assert_eq!(codes & C != 0, out, "{what}");
        assert_eq!(codes & Z != 0, equal, "{what}");
        assert_eq!(codes & X, X, "{what}");
    }
}

#[test]
fn check_with_a_long_operand() {
    for (value, bound, traps) in [
        (0, 0, None),
        (5, 5, None),
        (0x7FFF_FFFF, 0x7FFF_FFFF, None),
        (6, 5, Some(false)),
        (0x1_0000, 0xFFFF, Some(false)),
        (0xFFFF_FFFF, 5, Some(true)),
        (0x8000_0000, 0x7FFF_FFFF, Some(true)),
        (0, 0xFFFF_FFFF, Some(false)),
    ] {
        let mut m = start(&[chk_l(Ea::D(2), 1), nop()]);
        m.cpu.set_d(1, value);
        m.cpu.set_d(2, bound);
        m.step();
        match traps {
            None => assert_eq!(m.cpu.pc(), PROGRAM + 2),
            Some(negative) => {
                assert_eq!(m.cpu.pc(), handler(6));
                let sp = m.cpu.a(7);
                assert_eq!(m.bus.word(sp) as u8 & N != 0, negative);
                assert_eq!(m.bus.word(sp + 6), 0x2018);
            }
        }
    }
}

// ----- decimal -------------------------------------------------------------------------------------

#[test]
fn pack_and_unpack() {
    // ASCII digits: $34 $37 are "47".
    let mut m = start(&[
        pack(false, 0, 1, 0x0000),
        unpk(false, 1, 2, 0x3030),
        pack(true, 2, 3, 0x0000),
        unpk(true, 4, 5, 0x3030),
        pack(true, 7, 7, 0),
    ]);
    m.cpu.set_d(0, 0xFFFF_3437);
    m.cpu.set_d(1, 0x1111_1111);
    m.cpu.set_d(2, 0x2222_2222);
    m.cpu.set_ccr(0x1F);
    m.step();
    assert_eq!(m.cpu.d(1), 0x1111_1147);
    m.step();
    assert_eq!(m.cpu.d(2), 0x2222_3437);

    // In memory, with operands at odd addresses.
    m.cpu.set_a(2, OPERAND + 3);
    m.bus.set_word(OPERAND + 1, 0x0509);
    m.cpu.set_a(3, OPERAND + 0x10);
    m.step();
    assert_eq!(m.bus.byte(OPERAND + 0xF), 0x59);
    assert_eq!((m.cpu.a(2), m.cpu.a(3)), (OPERAND + 1, OPERAND + 0xF));

    m.cpu.set_a(4, OPERAND + 0x10);
    m.cpu.set_a(5, OPERAND + 0x21);
    m.step();
    assert_eq!(m.bus.word(OPERAND + 0x1F), 0x3539);
    assert_eq!((m.cpu.a(4), m.cpu.a(5)), (OPERAND + 0xF, OPERAND + 0x1F));

    // The stack pointer moves by two for a byte.
    let sp = m.cpu.a(7);
    m.bus.set_word(sp - 2, 0x0102);
    m.step();
    assert_eq!(m.cpu.a(7), sp - 4);
    assert_eq!(m.bus.byte(sp - 4), 0x12);
    assert_eq!(m.cpu.ccr(), 0x1F, "the condition codes are not affected");
}

#[test]
fn the_pack_adjustment_is_added_to_the_word() {
    let mut rng = Rng::new(0x9AC);
    for _ in 0..500 {
        let (word, adjustment) = (rng.next() as u16, rng.next() as u16);
        let mut m = start(&[pack(false, 0, 1, adjustment), unpk(false, 2, 3, adjustment)]);
        m.cpu.set_d(0, u32::from(word));
        m.cpu.set_d(2, u32::from(word));
        m.steps(2);
        let sum = word.wrapping_add(adjustment);
        assert_eq!(
            m.cpu.d(1),
            u32::from((sum >> 8 & 15) << 4 | sum & 15),
            "{word:X} {adjustment:X}"
        );
        let digits = (word >> 4 & 15) << 8 | word & 15;
        assert_eq!(m.cpu.d(3), u32::from(digits.wrapping_add(adjustment)));
    }
}

// ----- small ones -----------------------------------------------------------------------------------

#[test]
fn extend_byte_to_long() {
    for (value, result, codes) in [
        (0x1234_5680, 0xFFFF_FF80, X | N),
        (0xFFFF_FF7F, 0x7F, X),
        (0xFFFF_FF00, 0, X | Z),
    ] {
        let mut m = start(&[extb(3), nop()]);
        m.cpu.set_d(3, value);
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!((m.cpu.d(3), m.cpu.ccr()), (result, codes));
    }
}

#[test]
fn link_with_a_long_displacement() {
    let mut m = start(&[link_l(6, -0x1_0004), nop()]);
    m.cpu.set_a(6, 0x1234_5678);
    m.step();
    assert_eq!(m.bus.long(SSP - 4), 0x1234_5678);
    assert_eq!(m.cpu.a(6), SSP - 4);
    assert_eq!(m.cpu.a(7), (SSP - 4).wrapping_sub(0x1_0004));
}

#[test]
fn return_and_deallocate() {
    for displacement in [0, 12, -8] {
        let mut m = start(&[rtd(displacement)]);
        let sp = m.cpu.a(7) - 0x20;
        m.cpu.set_a(7, sp);
        m.bus.set_long(sp, handler(50));
        m.step();
        assert_eq!(m.cpu.pc(), handler(50));
        assert_eq!(m.cpu.a(7), (sp + 4).wrapping_add(displacement as u32));
    }
}

#[test]
fn move_from_the_condition_code_register() {
    for (n, ea) in memory_alterable_modes().into_iter().enumerate() {
        // The same modes as the common tests; the registers as they want.
        let mut old = Machine::new(&[]);
        let address = prepare(&mut old, ea, Sz::W, 0, 0).unwrap();
        let mut m = Machine20::new(&move_from_ccr(ea));
        for r in 0..7 {
            m.cpu.set_a(r, old.cpu.a(r));
            m.cpu.set_d(r, old.cpu.d(r));
        }
        let codes = (n as u8 * 7 + 1) & 0x1F;
        m.cpu.set_ccr(codes);
        m.bus.set_word(address, 0xFFFF);
        m.step();
        assert_eq!(m.bus.word(address), u16::from(codes), "{ea:?}");
        assert_eq!(m.cpu.ccr(), codes);
    }
    let mut m = Machine20::user(&move_from_ccr(Ea::D(1)));
    m.cpu.set_d(1, 0xFFFF_FFFF);
    m.cpu.set_ccr(0x15);
    m.step();
    assert_eq!(m.cpu.d(1), 0xFFFF_0015, "allowed in user state");
}

#[test]
fn trap_on_condition() {
    for condition in 0..16 {
        for operand in [&[][..], &[0x1234], &[0x1234, 0x5678]] {
            for codes in 0..16 {
                let mut m = Machine20::user(&trapcc(condition, operand));
                m.cpu.set_ccr(codes);
                let [c, v, z, n] = [0, 1, 2, 3].map(|bit| codes >> bit & 1 != 0);
                // PRM Table 3-19.
                let test = match condition {
                    0 => true,
                    1 => false,
                    2 => !c && !z,
                    3 => c || z,
                    4 => !c,
                    5 => c,
                    6 => !z,
                    7 => z,
                    8 => !v,
                    9 => v,
                    10 => !n,
                    11 => n,
                    12 => n == v,
                    13 => n != v,
                    14 => !z && n == v,
                    _ => z || n != v,
                };
                m.step();
                let next = PROGRAM + 2 + 2 * operand.len() as u32;
                if test {
                    assert_eq!(m.cpu.pc(), handler(7), "{condition} {codes:X}");
                    let sp = m.cpu.a(7);
                    assert_eq!(sp, SSP - 12);
                    assert_eq!(m.bus.word(sp), u16::from(codes));
                    assert_eq!(m.bus.long(sp + 2), next);
                    assert_eq!(m.bus.word(sp + 6), 0x201C);
                    assert_eq!(m.bus.long(sp + 8), PROGRAM);
                } else {
                    assert_eq!(m.cpu.pc(), next, "{condition} {codes:X}");
                }
            }
        }
    }
}

#[test]
fn branches_with_a_long_displacement() {
    const FAR: i32 = -0x900;
    let target = PROGRAM.wrapping_add(2).wrapping_add(FAR as u32);
    let mut m = start(&[bcc_l(0, FAR)]);
    m.step();
    assert_eq!(m.cpu.pc(), target);
    let mut m = start(&[bcc_l(1, FAR)]);
    m.step();
    assert_eq!(m.cpu.pc(), target);
    assert_eq!(m.bus.long(SSP - 4), PROGRAM + 6);
    for (codes, pc) in [(Z, target), (0, PROGRAM + 6)] {
        let mut m = start(&[bcc_l(7, FAR)]);
        m.cpu.set_ccr(codes);
        m.step();
        assert_eq!(m.cpu.pc(), pc);
    }
}

#[test]
fn test_and_compare_immediate_have_more_modes() {
    // TST with an address register, immediate data and the program counter.
    for (instruction, codes) in [
        (tst(Sz::W, Ea::A(2)), N),
        (tst(Sz::L, Ea::A(2)), 0),
        (tst(Sz::B, Ea::Imm(0x80)), N),
        (tst(Sz::W, Ea::Imm(0)), Z),
        (tst(Sz::L, Ea::Imm(0x8000_0000)), N),
        (tst(Sz::L, Ea::PcDisp(0x40)), 0),
        (tst(Sz::B, Ea::PcIdx(Xn::Dl(0), 0x41)), N),
    ] {
        let next = PROGRAM + 2 * instruction.len() as u32;
        let mut m = start(&[instruction.clone(), nop()]);
        m.cpu.set_a(2, 0x1234_8000);
        m.bus.set_long(PROGRAM + 2 + 0x40, 0x12FF_0000);
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.ccr(), X | codes, "{instruction:04X?}");
        assert_eq!(m.cpu.pc(), next);
    }
    // CMPI #data,(d16,PC): the displacement is after the data.
    for size in SIZES {
        let program = cmpi(size, 5, Ea::PcDisp(0x40));
        let base = PROGRAM + 2 * (program.len() as u32 - 1);
        let mut m = start(&[program, nop()]);
        let value = 5 << (32 - size.bits());
        m.bus.set_long(base + 0x40, value);
        m.step();
        assert_eq!(m.cpu.ccr(), Z, "{size:?}");
    }
}

// ----- control registers and address spaces ------------------------------------------------------------

#[test]
fn control_registers() {
    let cases = [
        (CR_SFC, 0xFFFF_FFFD, 5),
        (CR_DFC, 0xFFFF_FFFA, 2),
        (CR_CACR, 0xFFFF_FFFF, 3),
        (CR_USP, 0x1234_5679, 0x1234_5679),
        (CR_VBR, 0x00FF_0000, 0x00FF_0000),
        (CR_CAAR, 0xA5A5_A5A5, 0xA5A5_A5A5),
        (CR_ISP, 0x4444_4444, 0x4444_4444),
        (CR_MSP, 0x5555_5555, 0x5555_5555),
    ];
    for (code, value, back) in cases {
        for rn in [3, 8 + 3] {
            let mut m = start(&[
                movec_to(rn, code),
                movec_from(code, 8 + 4),
                movec_from(code, 4),
            ]);
            m.cpu.set_ccr(0x1F);
            m.cpu.set_d(3, value);
            m.cpu.set_a(3, value);
            m.steps(3);
            assert_eq!(m.cpu.a(4), back, "{code:X}");
            assert_eq!(m.cpu.d(4), back, "{code:X}");
            assert_eq!(m.cpu.ccr(), 0x1F);
            match code {
                CR_VBR => assert_eq!(m.cpu.vbr(), back),
                CR_CAAR => assert_eq!(m.cpu.caar(), back),
                CR_USP => assert_eq!(m.cpu.usp(), back),
                CR_ISP => assert_eq!((m.cpu.isp(), m.cpu.a(7)), (back, back)),
                CR_MSP => assert_eq!(m.cpu.msp(), back),
                _ => {}
            }
        }
    }
    // Every other code is an illegal instruction, both ways, and changes
    // nothing.
    for code in 0..0x1000 {
        if cases.iter().any(|&(known, ..)| known == code) {
            continue;
        }
        for program in [movec_to(3, code), movec_from(code, 3)] {
            let mut m = start(&[program]);
            m.cpu.set_d(3, 0x77);
            m.step();
            assert_eq!(m.cpu.pc(), handler(4), "{code:X}");
            assert_eq!(m.bus.long(SSP - 6), PROGRAM);
            assert_eq!(m.bus.word(SSP - 2), 0x0010);
            assert_eq!(m.cpu.d(3), 0x77);
        }
    }
}

#[test]
fn moves_uses_the_alternate_function_codes() {
    for space in 0..7u8 {
        let mut m = start(&[
            movec_to(0, CR_SFC),
            movec_to(1, CR_DFC),
            moves_from(Sz::W, Ea::Ind(2), 4),
            moves_from(Sz::W, Ea::Ind(2), 8 + 4),
            moves_to(Sz::L, 5, Ea::Disp(2, 8)),
        ]);
        m.cpu.set_d(0, u32::from(space));
        m.cpu.set_d(1, u32::from(6 - space));
        m.cpu.set_a(2, OPERAND);
        m.bus.set_word(OPERAND, 0x8001);
        m.cpu.set_d(4, 0x7777_7777);
        m.cpu.set_d(5, 0xCAFE_BABE);
        m.cpu.set_ccr(0x1F);
        m.steps(3);
        let read = Event::Read(OPERAND, 2, FunctionCode::from_bits(space));
        assert!(m.bus.log.contains(&read), "{space}");
        // A data register keeps its upper half, an address register gets the
        // sign.
        assert_eq!(m.cpu.d(4), 0x7777_8001);
        m.step();
        assert_eq!(m.cpu.a(4), 0xFFFF_8001);
        m.step();
        let fc = FunctionCode::from_bits(6 - space);
        assert!(
            m.bus
                .log
                .contains(&Event::Write(OPERAND + 8, 4, fc, 0xCAFE_BABE)),
            "{space}"
        );
        assert_eq!(m.cpu.ccr(), 0x1F);
    }
}

#[test]
fn moves_of_the_register_it_addresses_with_stores_the_new_value() {
    let mut m = start(&[
        moves_to(Sz::L, 8 + 2, Ea::Inc(2)),
        moves_to(Sz::L, 8 + 2, Ea::Dec(2)),
    ]);
    m.cpu.set_a(2, OPERAND);
    m.step();
    assert_eq!(m.bus.long(OPERAND), OPERAND + 4);
    m.step();
    assert_eq!(m.bus.long(OPERAND), OPERAND);
}

#[test]
fn moves_reaches_cpu_space() {
    let mut m = start(&[
        movec_to(0, CR_SFC),
        moves_from(Sz::W, Ea::AbsL(0x2_2000), 1),
        nop(),
    ]);
    m.cpu.set_d(0, 7);
    m.bus.cpu_space.push((0x2_2000, 0x0802_0000));
    m.steps(2);
    assert_eq!(m.cpu.d(1), 0x0802);
}

// ----- modules ------------------------------------------------------------------------------------------------

const DESCRIPTOR: u32 = OPERAND;
const MODULE: u32 = 0x3000;

/// A caller at PROGRAM: CALLM #8,(A2), NOP; and the module RTM D5.
fn module(option: u32, kind: u32, entry: u16) -> Machine20 {
    let mut m = Machine20::new(&[callm(8, Ea::Ind(2)), nop()].concat());
    m.bus
        .set_long(DESCRIPTOR, option << 29 | kind << 24 | 0x42 << 16);
    m.bus.set_long(DESCRIPTOR + 4, MODULE);
    m.bus.set_long(DESCRIPTOR + 8, 0xDA7A_0000);
    m.bus.set_long(DESCRIPTOR + 12, 0x5000);
    m.bus.set_word(MODULE, entry);
    m.bus.set_words(MODULE + 2, &rtm(5));
    m.cpu.set_a(2, DESCRIPTOR);
    m.cpu.set_d(5, 0x5555_5555);
    m.cpu.set_a(7, SSP - 8);
    m.bus.set_long(SSP - 8, 0x0101_0101);
    m.bus.set_long(SSP - 4, 0x0202_0202);
    m.cpu.set_ccr(0x15);
    m
}

#[test]
fn a_module_call_and_return() {
    for option in [0, 4] {
        let mut m = module(option, 0, 5 << 12);
        m.step();
        assert_eq!(m.cpu.pc(), MODULE + 2);
        assert_eq!(m.cpu.d(5), 0xDA7A_0000);
        let sp = m.cpu.a(7);
        assert_eq!(sp, SSP - 8 - 24);
        assert_eq!(m.bus.word(sp), (option << 13) as u16);
        assert_eq!(m.bus.word(sp + 2), 0x15);
        assert_eq!(m.bus.word(sp + 4), 8);
        assert_eq!(m.bus.long(sp + 8), DESCRIPTOR);
        assert_eq!(m.bus.long(sp + 12), PROGRAM + 4);
        assert_eq!(m.bus.long(sp + 16), 0x5555_5555);
        m.cpu.set_ccr(0);
        m.step();
        assert_eq!(m.cpu.pc(), PROGRAM + 4);
        assert_eq!(m.cpu.d(5), 0x5555_5555);
        assert_eq!(m.cpu.ccr(), 0x15);
        assert_eq!(m.cpu.a(7), SSP, "the arguments are gone too");
    }
}

#[test]
fn a_module_that_wants_no_data_area() {
    let mut m = module(0, 0, 0xF000);
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 8 - 24);
    assert_eq!(m.cpu.d(5), 0x5555_5555);
}

#[test]
fn a_module_with_other_access_rights() {
    for (status, sp) in [(1, SSP - 8 - 24), (3, SSP - 8 - 24), (5, 0x5000 - 8 - 24)] {
        let mut m = module(0, 1, 5 << 12);
        m.bus.cpu_space = vec![
            (0x1_0000, 0x3300_0000),
            (0x1_0004, status << 24),
            (0x1_0008, 0),
            (0x1_000C, 0),
            // Function code 5, supervisor data.
            (0x1_0054, 0),
            (0x1_0056, 0),
        ];
        m.step();
        assert_eq!(m.cpu.pc(), MODULE + 2, "status {status}");
        assert_eq!(m.cpu.a(7), sp, "status {status}");
        let cpu_space: Vec<Event> = m
            .bus
            .log
            .iter()
            .copied()
            .filter(|event| matches!(event, Event::Write(_, _, FunctionCode::CpuSpace, _)))
            .collect();
        let fc = FunctionCode::CpuSpace;
        assert_eq!(
            cpu_space,
            [
                Event::Write(0x1_0054, 4, fc, DESCRIPTOR >> 16),
                Event::Write(0x1_0056, 2, fc, DESCRIPTOR & 0xFFFF),
                Event::Write(0x1_0008, 1, fc, 0x42),
            ]
        );
        // The old level is in the frame; with a new stack the arguments are
        // above it.
        assert_eq!(m.bus.word(sp), 0x0133);
        assert_eq!(m.bus.long(sp + 24), 0x0101_0101);
        assert_eq!(m.bus.long(sp + 28), 0x0202_0202);
        m.step();
        assert_eq!(m.cpu.pc(), PROGRAM + 4);
        assert_eq!(m.cpu.a(7), SSP);
        assert!(m.bus.log.contains(&Event::Write(0x1_000C, 1, fc, 0x33)));
    }
}

#[test]
fn a_module_descriptor_with_an_error() {
    for (option, kind) in [(1, 0), (5, 0), (0, 2), (0, 0x10), (0, 1)] {
        // The last one is valid, but there is no access level hardware.
        let mut m = module(option, kind, 5 << 12);
        m.step();
        assert_eq!(m.cpu.pc(), handler(14), "{option} {kind}");
        let sp = m.cpu.a(7);
        assert_eq!(sp, SSP - 8 - 8);
        assert_eq!(m.bus.long(sp + 2), PROGRAM);
        assert_eq!(m.bus.word(sp + 6), 14 * 4);
        assert_eq!(m.cpu.d(5), 0x5555_5555);
    }
    let mut m = Machine20::new(&rtm(5));
    m.bus.set_word(SSP, 0x0200);
    m.step();
    assert_eq!(m.cpu.pc(), handler(14));
}
