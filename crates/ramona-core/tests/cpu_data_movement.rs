//! Data movement: MOVE, MOVEA, MOVEM, MOVEP, LEA, PEA, LINK, UNLK, MOVE USP,
//! MOVE from SR, MOVE to CCR, and the byte operations through the stack
//! pointer.

mod common;

use common::*;

/// The second operand area, for destinations.
const TARGET: u32 = DATA + 0x400;

/// PRM "MOVE": N and Z from the data moved, V and C cleared, X not
/// affected.
fn move_ccr(size: Sz, value: u32, before: u8) -> u8 {
    let mut ccr = before & X;
    if value & size.msb() != 0 {
        ccr |= N;
    }
    if value & size.mask() == 0 {
        ccr |= Z;
    }
    ccr
}

/// Destinations with their own registers (A5 as base, D6 and A6 as index),
/// so that any source mode can be combined with any of them.
fn destinations() -> Vec<Ea> {
    let mut modes = vec![Ea::D(7)];
    modes.extend(memory_alterable_modes_with(5, 6, 6, TARGET));
    // An index register of each kind needs its own register: D6 serves the
    // data register indexes, A6 the address register ones.
    modes
}

/// Every source mode with every destination mode, in the three sizes.
#[test]
fn move_from_every_mode_to_every_mode() {
    for size in SIZES {
        for value in [0x8001_80FF_u32, 0x0000_0000, 0x7F3C_4A01] {
            let value = value & size.mask();
            let mut sources = data_modes(value);
            if size != Sz::B {
                sources.push(Ea::A(1));
            }
            for src in sources {
                for dst in destinations() {
                    let words = asm::move_(size, src, dst);
                    let source_words = src.extension(size).len() as u32;
                    let mut m = Machine::new(&words);
                    prepare(&mut m, src, size, value, PROGRAM + 2);
                    let address = prepare_at(
                        &mut m,
                        dst,
                        size,
                        !value,
                        PROGRAM + 2 + 2 * source_words,
                        TARGET,
                    );
                    // Guards on both sides of the destination.
                    m.bus.set_long(TARGET - 4, 0x1111_1111);
                    m.bus.set_long(TARGET + size.bytes(), 0x2222_2222);
                    m.cpu.set_ccr(0x1F);
                    m.step();
                    let context = format!("MOVE.{size:?} {src:?},{dst:?} {value:#X}");
                    let stored = operand_value(&m, dst, size, address);
                    if let Ea::D(_) = dst {
                        assert_eq!(stored, (0xA5A5_A5A5 & !size.mask()) | value, "{context}");
                    } else {
                        assert_eq!(stored, value, "{context}");
                        assert_eq!(m.bus.long(TARGET - 4), 0x1111_1111, "{context}");
                        assert_eq!(m.bus.long(TARGET + size.bytes()), 0x2222_2222, "{context}");
                    }
                    assert_eq!(m.cpu.ccr(), move_ccr(size, value, X), "{context}");
                    assert_eq!(m.cpu.pc(), PROGRAM + 2 * words.len() as u32, "{context}");
                    assert_address_register(&m, src, size);
                    assert_address_register_at(&m, dst, size, TARGET);
                }
            }
        }
    }
}

/// With the same address register on both sides, the destination sees the
/// register as the source left it. The PRM page of MOVE does not say so in
/// words; it follows from the source operand being fetched before the
/// destination is addressed, which is this implementation's order of bus
/// cycles and the only reading under which `MOVE (A0)+,(A0)+` copies a word
/// to the next one.
#[test]
fn move_with_the_same_address_register_on_both_sides() {
    // MOVE.W (A0)+,(A0)+ copies a word to the next one.
    let mut m = Machine::new(&asm::move_(Sz::W, Ea::Inc(0), Ea::Inc(0)));
    m.cpu.set_a(0, OPERAND);
    m.bus.set_words(OPERAND, &[0x1234, 0x5678]);
    m.step();
    assert_eq!(m.bus.word(OPERAND + 2), 0x1234);
    assert_eq!(m.cpu.a(0), OPERAND + 4);

    // MOVE.L -(A0),-(A0) copies a long to the one below.
    let mut m = Machine::new(&asm::move_(Sz::L, Ea::Dec(0), Ea::Dec(0)));
    m.cpu.set_a(0, OPERAND + 8);
    m.bus.set_long(OPERAND + 4, 0xCAFE_F00D);
    m.step();
    assert_eq!(m.bus.long(OPERAND), 0xCAFE_F00D);
    assert_eq!(m.cpu.a(0), OPERAND);

    // MOVE.L A0,(A0)+ and MOVE.L A0,-(A0): the source value is the register
    // before the destination changes it.
    let mut m = Machine::new(&asm::move_(Sz::L, Ea::A(0), Ea::Inc(0)));
    m.cpu.set_a(0, OPERAND);
    m.step();
    assert_eq!(m.bus.long(OPERAND), OPERAND);
    let mut m = Machine::new(&asm::move_(Sz::L, Ea::A(0), Ea::Dec(0)));
    m.cpu.set_a(0, OPERAND + 4);
    m.step();
    assert_eq!(m.bus.long(OPERAND), OPERAND + 4);
}

/// A long is stored most significant byte first (PRM 1.7.2 and Figure 1-20:
/// memory organisation): the high-order word at the lower address.
#[test]
fn memory_is_big_endian() {
    let mut m = Machine::new(&asm::move_(
        Sz::L,
        Ea::Imm(0x1122_3344),
        Ea::AbsW(OPERAND as u16),
    ));
    m.step();
    let bytes: Vec<u8> = (0..4).map(|i| m.bus.byte(OPERAND + i)).collect();
    assert_eq!(bytes, [0x11, 0x22, 0x33, 0x44]);
}

/// An absolute short address is sign-extended (PRM 2.2.16): $8000 and up
/// mean the top of the address space.
#[test]
fn absolute_short_addresses_are_sign_extended() {
    let mut m = Machine::new(&asm::move_(Sz::W, Ea::AbsW(0xF000), Ea::D(0)));
    // The test bus shows its RAM again at $FF0000.
    m.bus.set_word(0xF000, 0xBEEF);
    m.step_logged();
    assert_eq!(m.cpu.d(0) & 0xFFFF, 0xBEEF);
    assert!(
        m.bus.cycles().contains(&('r', 0x00FF_F000, 0xBEEF)),
        "{:?}",
        m.bus.cycles()
    );
}

/// PRM "MOVEA": "Word-size source operands are sign-extended to 32-bit
/// quantities"; the condition codes are not affected.
#[test]
fn movea_from_every_mode() {
    for size in [Sz::W, Sz::L] {
        for value in [0x0000_7FFF_u32, 0x1234_8000, 0xFFFF_FFFF, 0] {
            let value = value & size.mask();
            let mut sources = data_modes(value);
            sources.push(Ea::A(1));
            for src in sources {
                let mut m = Machine::new(&asm::movea(size, src, 5));
                prepare(&mut m, src, size, value, PROGRAM + 2);
                m.cpu.set_a(5, 0x5555_5555);
                m.cpu.set_ccr(0x1F);
                m.step();
                let expected = if size == Sz::W {
                    value as u16 as i16 as u32
                } else {
                    value
                };
                assert_eq!(m.cpu.a(5), expected, "MOVEA.{size:?} {src:?}");
                assert_eq!(m.cpu.ccr(), 0x1F);
                assert_address_register(&m, src, size);
            }
        }
    }
}

/// PRM 2.2.4 and 2.2.5: "If the address register is the stack pointer and
/// the operand size is byte, the address is incremented by two to keep the
/// stack pointer aligned to a word boundary", and decremented likewise.
#[test]
fn byte_operations_through_the_stack_pointer_move_it_by_two() {
    let mut m = Machine::new(&program(&[
        asm::move_(Sz::B, Ea::D(0), Ea::Dec(7)),
        asm::move_(Sz::B, Ea::Inc(7), Ea::D(1)),
        asm::clr(Sz::B, Ea::Dec(7)),
        asm::tst(Sz::B, Ea::Inc(7)),
        asm::addq(Sz::B, 1, Ea::Dec(7)),
        asm::cmpm(Sz::B, 7, 7),
    ]));
    m.cpu.set_d(0, 0x0000_00C7);
    m.bus.set_word(SSP - 2, 0xFFFF);
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 2);
    // The byte is at the address the stack pointer now holds.
    assert_eq!(m.bus.word(SSP - 2), 0xC7FF);
    m.step();
    assert_eq!(m.cpu.a(7), SSP);
    assert_eq!(m.cpu.d(1) & 0xFF, 0xC7);
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 2);
    assert_eq!(m.bus.word(SSP - 2), 0x00FF);
    m.step();
    assert_eq!(m.cpu.a(7), SSP);
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 2);
    assert_eq!(m.bus.word(SSP - 2), 0x01FF);
    m.step();
    assert_eq!(m.cpu.a(7), SSP + 2, "CMPM.B (A7)+,(A7)+ adds two twice");
    // The user stack pointer behaves the same.
    let mut m = Machine::user(&asm::move_(Sz::B, Ea::D(0), Ea::Dec(7)));
    m.step();
    assert_eq!(m.cpu.a(7), USP - 2);
    // Other address registers move by one.
    let mut m = Machine::new(&asm::move_(Sz::B, Ea::D(0), Ea::Dec(6)));
    m.cpu.set_a(6, OPERAND);
    m.step();
    assert_eq!(m.cpu.a(6), OPERAND - 1);
}

// ----- MOVEM -------------------------------------------------------------------

/// Distinct values for the sixteen registers. Bit 15 of every low word is
/// set in the odd ones, so that sign extension shows.
fn register_pattern(index: u32) -> u32 {
    0x0101_0101u32.wrapping_mul(index + 1) ^ if index % 2 == 1 { 0x8000_8000 } else { 0 }
}

fn fill_registers(m: &mut Machine) {
    for index in 0..8 {
        m.cpu.set_d(index, register_pattern(index as u32));
        m.cpu.set_a(index, register_pattern(8 + index as u32));
    }
}

fn register(m: &Machine, index: u32) -> u32 {
    if index < 8 {
        m.cpu.d(index as usize)
    } else {
        m.cpu.a(index as usize - 8)
    }
}

const MASKS: [u16; 8] = [
    0x0001, 0x8000, 0x0101, 0x00FF, 0xFF00, 0xFFFF, 0x5A5A, 0x0000,
];

/// PRM "MOVEM", registers to memory with a control mode: "the registers are
/// transferred starting at the specified address ... The order of the
/// registers is from D0 to D7, then from A0 to A7"; mask bit 0 is D0 and
/// bit 15 is A7.
#[test]
fn movem_registers_to_memory_with_control_modes() {
    let modes = [
        Ea::Ind(2),
        Ea::Disp(2, 0x40),
        Ea::Idx(2, Xn::Dl(3), 0x10),
        Ea::AbsW(OPERAND as u16),
        Ea::AbsL(OPERAND),
    ];
    for size in [Sz::W, Sz::L] {
        for mask in MASKS {
            for ea in modes {
                let mut m = Machine::new(&asm::movem_to_memory(size, mask, ea));
                fill_registers(&mut m);
                let address = prepare(&mut m, ea, size, 0, PROGRAM + 4).unwrap();
                let before = m.cpu.clone();
                m.cpu.set_ccr(0x1F);
                m.step();
                let mut at = address;
                for index in (0..16).filter(|index| mask & (1 << index) != 0) {
                    let expected = if index < 8 {
                        before.d(index as usize)
                    } else {
                        before.a(index as usize - 8)
                    };
                    let stored = operand_value(&m, ea, size, Some(at));
                    assert_eq!(
                        stored,
                        expected & size.mask(),
                        "{size:?} {mask:#X} {ea:?} r{index}"
                    );
                    at += size.bytes();
                }
                assert_eq!(m.cpu.ccr(), 0x1F, "condition codes are not affected");
                assert_eq!(m.cpu.a(2), before.a(2), "the address register is unchanged");
                let length = asm::movem_to_memory(size, mask, ea).len() as u32;
                assert_eq!(m.cpu.pc(), PROGRAM + 2 * length);
            }
        }
    }
}

/// With predecrement: "The order of storing is from A7 to A0, then from D7
/// to D0", downwards, so that memory reads D0 first from the bottom; the
/// mask is reversed, bit 0 being A7 and bit 15 D0; the address register ends
/// at the address of the last word stored.
#[test]
fn movem_registers_to_memory_with_predecrement() {
    for size in [Sz::W, Sz::L] {
        for mask in MASKS {
            // A6 is the address register; its own bit in the reversed mask
            // is bit 1.
            let mut m = Machine::new(&asm::movem_to_memory(size, mask, Ea::Dec(6)));
            fill_registers(&mut m);
            let top = OPERAND + 0x80;
            m.cpu.set_a(6, top);
            let before = m.cpu.clone();
            m.step();
            let count = mask.count_ones();
            let bottom = top - count * size.bytes();
            assert_eq!(m.cpu.a(6), bottom, "{size:?} {mask:#X}");
            // From the bottom up: D0 first, so reversed-mask bit 15 first.
            let mut at = bottom;
            for index in (0..16u32).filter(|index| mask & (0x8000 >> index) != 0) {
                // "the MC68000 and MC68010 write the initial register value
                // (not decremented)" when the address register is in the
                // list.
                let expected = if index < 8 {
                    before.d(index as usize)
                } else {
                    before.a(index as usize - 8)
                };
                let stored = operand_value(&m, Ea::Ind(6), size, Some(at));
                assert_eq!(
                    stored,
                    expected & size.mask(),
                    "{size:?} {mask:#X} r{index}"
                );
                at += size.bytes();
            }
        }
    }
}

/// Memory to registers, control and program counter relative modes: "In
/// the case of a word transfer to either address or data registers, each
/// word is sign-extended to 32 bits, and the resulting long word is loaded
/// into the associated register."
#[test]
fn movem_memory_to_registers_with_control_modes() {
    let modes = [
        Ea::Ind(2),
        Ea::Disp(2, -0x40),
        Ea::Idx(2, Xn::Aw(4), 0x10),
        Ea::AbsW(OPERAND as u16),
        Ea::AbsL(OPERAND),
        Ea::PcDisp(0x100),
        Ea::PcIdx(Xn::Dw(3), 0x70),
    ];
    for size in [Sz::W, Sz::L] {
        for mask in MASKS {
            for ea in modes {
                let mut m = Machine::new(&asm::movem_to_registers(size, ea, mask));
                fill_registers(&mut m);
                let address = prepare(&mut m, ea, size, 0, PROGRAM + 4).unwrap();
                for slot in 0..16u32 {
                    let value = 0x9000_7000 ^ register_pattern(slot).rotate_left(5);
                    match size {
                        Sz::W => m.bus.set_word(address + 2 * slot, value as u16),
                        _ => m.bus.set_long(address + 4 * slot, value),
                    }
                }
                let before = m.cpu.clone();
                let memory = m.bus.ram.clone();
                m.cpu.set_ccr(0x1F);
                m.step();
                let mut slot = 0;
                for index in 0..16u32 {
                    let old = if index < 8 {
                        before.d(index as usize)
                    } else {
                        before.a(index as usize - 8)
                    };
                    let expected = if mask & (1 << index) != 0 {
                        let stored =
                            operand_value(&m, ea, size, Some(address + slot * size.bytes()));
                        slot += 1;
                        if size == Sz::W {
                            stored as u16 as i16 as u32
                        } else {
                            stored
                        }
                    } else {
                        old
                    };
                    let context = format!("{size:?} {mask:#X} {ea:?} r{index}");
                    assert_eq!(register(&m, index), expected, "{context}");
                }
                assert_eq!(m.cpu.ccr(), 0x1F);
                assert_eq!(m.bus.ram, memory, "nothing is written");
            }
        }
    }
}

/// With postincrement: "the incremented address register contains the
/// address of the last operand loaded plus the operand length. If the
/// addressing register is also loaded from memory, the memory value is
/// ignored and the register is written with the postincremented effective
/// address."
#[test]
fn movem_memory_to_registers_with_postincrement() {
    for size in [Sz::W, Sz::L] {
        for mask in MASKS {
            let mut m = Machine::new(&asm::movem_to_registers(size, Ea::Inc(6), mask));
            fill_registers(&mut m);
            m.cpu.set_a(6, OPERAND);
            for slot in 0..16u32 {
                match size {
                    Sz::W => m.bus.set_word(OPERAND + 2 * slot, 0x8100 + slot as u16),
                    _ => m.bus.set_long(OPERAND + 4 * slot, 0x8100_0000 + slot),
                }
            }
            let before = m.cpu.clone();
            m.step();
            let mut slot = 0;
            for index in 0..16u32 {
                let selected = mask & (1 << index) != 0;
                let expected = if index == 14 {
                    OPERAND + mask.count_ones() * size.bytes()
                } else if selected {
                    match size {
                        Sz::W => 0xFFFF_8100 + slot,
                        _ => 0x8100_0000 + slot,
                    }
                } else if index < 8 {
                    before.d(index as usize)
                } else {
                    before.a(index as usize - 8)
                };
                if selected {
                    slot += 1;
                }
                assert_eq!(register(&m, index), expected, "{size:?} {mask:#X} r{index}");
            }
        }
    }
}

/// The usual pair: save on the stack, change everything, restore.
#[test]
fn movem_push_and_pop_restore_the_registers() {
    // MOVEM.L D0-D7/A0-A6,-(A7) has the reversed mask $FFFE;
    // MOVEM.L (A7)+,D0-D7/A0-A6 the mask $7FFF.
    let mut words = asm::movem_to_memory(Sz::L, 0xFFFE, Ea::Dec(7));
    for register in 0..7 {
        words.extend(asm::moveq(0, register));
        words.extend(asm::movea(Sz::L, Ea::D(0), register));
    }
    words.extend(asm::movem_to_registers(Sz::L, Ea::Inc(7), 0x7FFF));
    let mut m = Machine::new(&words);
    fill_registers(&mut m);
    m.cpu.set_a(7, SSP);
    let before = m.cpu.clone();
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 60);
    assert_eq!(
        m.bus.long(SSP - 60),
        before.d(0),
        "D0 is at the lowest address"
    );
    assert_eq!(m.bus.long(SSP - 4), before.a(6), "A6 is at the highest");
    m.steps(14);
    assert_eq!(m.cpu.a(3), 0);
    m.step();
    for index in 0..8 {
        assert_eq!(m.cpu.d(index), before.d(index));
        assert_eq!(m.cpu.a(index), before.a(index));
    }
}

// ----- MOVEP ---------------------------------------------------------------------

/// PRM "MOVEP": "Moves data between a data register and alternate bytes
/// within the address space starting at the location specified and
/// incrementing by two. The high-order byte of the data register is
/// transferred first, and the low-order byte is transferred last. The
/// memory address is specified in the address register indirect plus
/// 16-bit displacement addressing mode." Condition codes not affected.
#[test]
fn movep_moves_bytes_to_and_from_alternate_addresses() {
    // Even and odd start addresses: the two halves of the data bus.
    for (displacement, base) in [(0x10i16, OPERAND), (-0x0F, OPERAND + 0x40), (0x21, OPERAND)] {
        let start = base.wrapping_add(displacement as u32);
        for size in [Sz::W, Sz::L] {
            let count = size.bytes();
            // To memory.
            let mut m = Machine::new(&asm::movep(size, true, 3, 4, displacement));
            m.cpu.set_d(3, 0x1234_5678);
            m.cpu.set_a(4, base);
            for offset in 0..8 {
                m.bus.set_byte(start + offset, 0xEE);
            }
            m.cpu.set_ccr(0x1F);
            m.step();
            let value: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
            let bytes = &value[4 - count as usize..];
            for (index, &byte) in bytes.iter().enumerate() {
                assert_eq!(
                    m.bus.byte(start + 2 * index as u32),
                    byte,
                    "{size:?} byte {index}"
                );
                assert_eq!(
                    m.bus.byte(start + 2 * index as u32 + 1),
                    0xEE,
                    "the bytes between"
                );
            }
            assert_eq!(m.cpu.ccr(), 0x1F);
            assert_eq!(m.cpu.a(4), base);
            assert_eq!(m.cpu.pc(), PROGRAM + 4);

            // To the register.
            let mut m = Machine::new(&asm::movep(size, false, 3, 4, displacement));
            m.cpu.set_d(3, 0xAAAA_AAAA);
            m.cpu.set_a(4, base);
            for offset in 0..8 {
                m.bus.set_byte(start + offset, 0xC0 + offset as u8);
            }
            m.cpu.set_ccr(0);
            m.step();
            let expected = match size {
                Sz::W => 0xAAAA_C0C2,
                _ => 0xC0C2_C4C6,
            };
            assert_eq!(m.cpu.d(3), expected, "{size:?} from {start:#X}");
            assert_eq!(m.cpu.ccr(), 0);
        }
    }
}

// ----- LEA, PEA, LINK, UNLK --------------------------------------------------------

/// The control addressing modes, each meaning [`OPERAND`] except the two
/// program counter relative ones.
fn control_modes() -> Vec<Ea> {
    vec![
        Ea::Ind(2),
        Ea::Disp(2, -0x8000),
        Ea::Disp(2, 0x1234),
        Ea::Idx(2, Xn::Dw(3), -1),
        Ea::Idx(2, Xn::Al(4), 0x7F),
        Ea::AbsW(OPERAND as u16),
        Ea::AbsL(OPERAND),
        Ea::PcDisp(-0x100),
        Ea::PcIdx(Xn::Dl(3), 0x7F),
    ]
}

#[test]
fn lea_and_pea_compute_the_address_in_every_control_mode() {
    for ea in control_modes() {
        let mut m = Machine::new(&asm::lea(ea, 5));
        let address = prepare(&mut m, ea, Sz::W, 0, PROGRAM + 2).unwrap();
        m.cpu.set_ccr(0x1F);
        m.step_logged();
        assert_eq!(m.cpu.a(5), address, "LEA {ea:?}");
        assert_eq!(m.cpu.ccr(), 0x1F);
        assert!(
            m.bus.cycles().iter().all(|c| c.1 != address),
            "LEA does not touch the operand"
        );

        let mut m = Machine::new(&asm::pea(ea));
        let address = prepare(&mut m, ea, Sz::W, 0, PROGRAM + 2).unwrap();
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.a(7), SSP - 4, "PEA {ea:?}");
        assert_eq!(m.bus.long(SSP - 4), address, "PEA {ea:?}");
        assert_eq!(m.cpu.ccr(), 0x1F);
        assert_eq!(m.cpu.pc(), PROGRAM + 2 * asm::pea(ea).len() as u32);
    }
}

/// LEA and PEA give all 32 bits: an absolute short address above $7FFF is
/// sign-extended.
#[test]
fn lea_of_a_high_short_address_is_sign_extended() {
    let mut m = Machine::new(&asm::lea(Ea::AbsW(0x8000), 0));
    m.step();
    assert_eq!(m.cpu.a(0), 0xFFFF_8000);
}

/// PRM "LINK": "SP - 4 -> SP; An -> (SP); SP -> An; SP + dn -> SP".
/// "UNLK": "An -> SP; (SP) -> An; SP + 4 -> SP".
#[test]
fn link_and_unlk() {
    let mut m = Machine::new(&program(&[asm::link(6, -0x20), asm::unlk(6)]));
    m.cpu.set_a(6, 0x00AB_CDEE);
    m.cpu.set_ccr(0x1F);
    m.step();
    assert_eq!(m.bus.long(SSP - 4), 0x00AB_CDEE);
    assert_eq!(m.cpu.a(6), SSP - 4);
    assert_eq!(m.cpu.a(7), SSP - 4 - 0x20);
    assert_eq!(m.cpu.pc(), PROGRAM + 4);
    m.step();
    assert_eq!(m.cpu.a(6), 0x00AB_CDEE);
    assert_eq!(m.cpu.a(7), SSP);
    assert_eq!(m.cpu.ccr(), 0x1F);

    // A positive displacement moves the stack pointer up.
    let mut m = Machine::new(&asm::link(0, 0x10));
    m.step();
    assert_eq!(m.cpu.a(7), SSP - 4 + 0x10);

    // UNLK takes the stack pointer from the register wherever it points.
    let mut m = Machine::new(&asm::unlk(3));
    m.cpu.set_a(3, OPERAND);
    m.bus.set_long(OPERAND, 0x0BAD_CAFE);
    m.step();
    assert_eq!(m.cpu.a(3), 0x0BAD_CAFE);
    assert_eq!(m.cpu.a(7), OPERAND + 4);
}

/// The literal reading of the operations with the stack pointer itself as
/// the register. LINK A7: the decremented stack pointer is what is pushed.
/// UNLK A7: the stack pointer is loaded from the stack and then advanced.
#[test]
fn link_and_unlk_with_the_stack_pointer_itself() {
    let mut m = Machine::new(&asm::link(7, 8));
    m.step();
    assert_eq!(m.bus.long(SSP - 4), SSP - 4);
    assert_eq!(m.cpu.a(7), SSP - 4 + 8);

    let mut m = Machine::new(&asm::unlk(7));
    m.bus.set_long(SSP, OPERAND);
    m.step();
    assert_eq!(m.cpu.a(7), OPERAND + 4);
}

// ----- status register and user stack pointer ---------------------------------------

/// MOVE from SR is not privileged on the MC68000 (PRM "MOVE from SR",
/// MC68000 version); it stores the whole word.
#[test]
fn move_from_sr_in_every_mode_and_in_user_mode() {
    for ea in data_alterable_modes() {
        let mut m = Machine::new(&asm::move_from_sr(ea));
        let address = prepare(&mut m, ea, Sz::W, 0xFFFF, PROGRAM + 2);
        m.cpu.set_ccr(0x15);
        m.step();
        assert_eq!(
            operand_value(&m, ea, Sz::W, address) & 0xFFFF,
            0x2715,
            "{ea:?}"
        );
        assert_eq!(m.cpu.sr(), 0x2715, "the status register is not changed");
    }
    let mut m = Machine::user(&asm::move_from_sr(Ea::D(0)));
    m.cpu.set_ccr(0x0A);
    m.step();
    assert_eq!(m.cpu.d(0) & 0xFFFF, 0x000A);
    assert_eq!(m.cpu.pc(), PROGRAM + 2, "no exception");
}

/// PRM "MOVE to CCR": "Moves the low-order byte of the source operand to
/// the condition code register. The upper byte of the source operand is
/// ignored; the upper byte of the status register is not altered." User
/// mode may do it.
#[test]
fn move_to_ccr_from_every_data_mode() {
    for ea in data_modes(0xFFF5) {
        let mut m = Machine::user(&asm::move_to_ccr(ea));
        prepare(&mut m, ea, Sz::W, 0xFFF5, PROGRAM + 2);
        m.step();
        assert_eq!(m.cpu.sr(), 0x0015, "{ea:?}");
        assert_eq!(m.cpu.pc(), PROGRAM + 2 * asm::move_to_ccr(ea).len() as u32);
        assert_address_register(&m, ea, Sz::W);
    }
}

/// MOVE to SR in supervisor mode loads the whole register; bits that do not
/// exist stay zero (PRM Figure 1-8: status register layout: T, S, I2-I0, X,
/// N, Z, V, C).
#[test]
fn move_to_sr_from_every_data_mode() {
    for ea in data_modes(0xFFFF) {
        let mut m = Machine::new(&asm::move_to_sr(ea));
        prepare(&mut m, ea, Sz::W, 0xFFFF, PROGRAM + 2);
        m.step();
        // T is set only now: the instruction itself is not traced (UM
        // 6.3.8: the T bit "at the beginning of the execution of an
        // instruction" decides).
        assert_eq!(m.cpu.sr(), 0xA71F, "{ea:?}");
        assert_eq!(m.cpu.pc(), PROGRAM + 2 * asm::move_to_sr(ea).len() as u32);
    }
    let mut m = Machine::new(&asm::move_to_sr(Ea::Imm(0x2300)));
    m.step();
    assert_eq!(m.cpu.sr(), 0x2300);
}

/// Leaving supervisor mode switches A7 to the user stack pointer.
#[test]
fn move_to_sr_can_leave_supervisor_mode() {
    let mut m = Machine::new(&asm::move_to_sr(Ea::Imm(0x0004)));
    m.step();
    assert!(!m.cpu.is_supervisor());
    assert_eq!(m.cpu.a(7), USP);
    assert_eq!(m.cpu.ssp(), SSP);
    assert_eq!(m.cpu.usp(), USP);
    assert_eq!(m.cpu.sr(), 0x0004);
}

/// MOVE USP in both directions (supervisor mode).
#[test]
fn move_usp() {
    let mut m = Machine::new(&program(&[asm::move_from_usp(3), asm::move_to_usp(4)]));
    m.cpu.set_a(4, 0x0012_3456);
    m.cpu.set_ccr(0x1F);
    m.step();
    assert_eq!(m.cpu.a(3), USP);
    m.step();
    assert_eq!(m.cpu.usp(), 0x0012_3456);
    assert_eq!(
        m.cpu.a(7),
        SSP,
        "the supervisor stack pointer is another register"
    );
    assert_eq!(m.cpu.ccr(), 0x1F);
}
