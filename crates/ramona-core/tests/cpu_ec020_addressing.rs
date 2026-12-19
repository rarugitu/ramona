//! The addressing modes of the MC68EC020: scaled indexes, base displacements,
//! memory indirection with every size of displacement, suppressed registers,
//! and operands at any address. Where an operand is, is worked out here from
//! the definitions in PRM 2.2.

mod common;

use common::asm::nop;
use common::ec020::asm20::*;
use common::ec020::*;
use common::*;
use ramona_core::bus::{FunctionCode, Port};

const DISPLACEMENTS: [Disp; 3] = [Disp::Null, Disp::Word(-0x124), Disp::Long(0xFFFF_FE00)];

/// A register for the index, with what it should contribute before scaling.
const INDEXES: [(Xn, u32, u32); 4] = [
    (Xn::Dw(3), 0x1234_FFFA, 0xFFFF_FFFA),
    (Xn::Dl(3), 0x0000_0042, 0x42),
    (Xn::Aw(4), 0x7777_0008, 8),
    (Xn::Al(4), 0xFFFF_FFD0, 0xFFFF_FFD0),
];

/// Every combination of base, index, displacements and indirection.
fn all_full_modes() -> Vec<Ea20> {
    let mut modes = Vec::new();
    for base in [Base::An(2), Base::Pc, Base::NoAn, Base::NoPc] {
        let mut indexes = vec![None];
        for (xn, ..) in INDEXES {
            indexes.extend([1, 2, 4, 8].map(|scale| Some((xn, scale))));
        }
        for index in indexes {
            for bd in DISPLACEMENTS {
                let mut kinds = vec![Indirect::No];
                for od in [Disp::Null, Disp::Word(0x7A), Disp::Long(0xFFFF_FF80)] {
                    kinds.push(Indirect::Pre(od));
                    // Without an index there is no "post": the encodings are
                    // reserved.
                    if index.is_some() {
                        kinds.push(Indirect::Post(od));
                    }
                }
                for indirect in kinds {
                    modes.push(Ea20::Full {
                        base,
                        index,
                        bd,
                        indirect,
                    });
                }
            }
        }
    }
    modes
}

/// Sets up `m` so that `ea` can be evaluated, and returns where it leads and
/// the address of the long word it goes through, if any. The extension word
/// is at `extension_at`.
fn evaluate(m: &mut Machine20, ea: Ea20, extension_at: u32) -> (u32, Option<u32>) {
    let Ea20::Full {
        base,
        index,
        bd,
        indirect,
    } = ea
    else {
        panic!("not a full mode");
    };
    let index = match index {
        None => 0,
        Some((xn, scale)) => {
            let (_, register, value) = INDEXES
                .into_iter()
                .find(|&(known, ..)| known == xn)
                .unwrap();
            match xn {
                Xn::Dw(r) | Xn::Dl(r) => m.cpu.set_d(r as usize, register),
                Xn::Aw(r) | Xn::Al(r) => m.cpu.set_a(r as usize, register),
            }
            value.wrapping_mul(u32::from(scale))
        }
    };
    // A suppressed base does not count, whatever the register holds.
    m.cpu.set_a(2, OPERAND + 0x400);
    let base = match base {
        Base::An(_) => OPERAND + 0x400,
        Base::Pc => extension_at,
        Base::NoAn | Base::NoPc => 0,
    };
    let with_displacement = base.wrapping_add(bd.value());
    match indirect {
        Indirect::No => (with_displacement.wrapping_add(index), None),
        Indirect::Pre(od) => {
            let pointer = with_displacement.wrapping_add(index);
            (od.value().wrapping_add(OPERAND + 1), Some(pointer))
        }
        Indirect::Post(od) => (
            (OPERAND + 1).wrapping_add(index).wrapping_add(od.value()),
            Some(with_displacement),
        ),
    }
}

/// Whether the 64 KiB at the bottom or the top of the address space has this
/// address. (The upper address byte does not leave the processor.)
fn in_memory(address: u32) -> bool {
    let address = address & 0x00FF_FFFF;
    !(0x1_0000..0x00FF_0000).contains(&address)
}

#[test]
fn every_full_extension_word() {
    let mut indirect_modes = 0;
    for ea in all_full_modes() {
        for port in [Port::Long, Port::Word] {
            let program = lea20(ea, 5);
            let next = PROGRAM + 2 * program.len() as u32;
            let mut m = Machine20::on(port, &[program, nop()].concat());
            let (address, pointer) = evaluate(&mut m, ea, PROGRAM + 2);
            if let Some(pointer) = pointer {
                assert!(in_memory(pointer), "{ea:?}: {pointer:X}");
                m.bus.set_long(pointer & 0xFFFF, OPERAND + 1);
                indirect_modes += 1;
            }
            m.step();
            assert_eq!(m.cpu.a(5), address, "{ea:?}");
            assert_eq!(m.cpu.pc(), next, "{ea:?}");
            // The pointer is read from program space through the program
            // counter, from data space otherwise, and nothing else is read.
            let program_space = matches!(
                ea,
                Ea20::Full {
                    base: Base::Pc | Base::NoPc,
                    ..
                }
            );
            let fc = if program_space {
                FunctionCode::SupervisorProgram
            } else {
                FunctionCode::SupervisorData
            };
            if let Some(pointer) = pointer {
                let first = m.bus.log.iter().any(
                    |event| matches!(event, Event::Read(at, 4, space) if *at == pointer & 0x00FF_FFFF && *space == fc),
                );
                assert!(first, "{ea:?}: {:X?}", m.bus.log);
            }
            if pointer.is_none() || program_space {
                assert_eq!(m.bus.operand_cycles(), [], "{ea:?}");
            }
        }
    }
    assert!(indirect_modes > 1000, "{indirect_modes}");
}

#[test]
fn operands_through_every_full_extension_word() {
    for (round, ea) in all_full_modes().into_iter().enumerate() {
        let size = SIZES[round % 3];
        let program = [move20(size, ea, 6), nop()].concat();
        let mut m = Machine20::new(&program);
        let (address, pointer) = evaluate(&mut m, ea, PROGRAM + 2);
        if let Some(pointer) = pointer {
            m.bus.set_long(pointer & 0xFFFF, OPERAND + 1);
        }
        if !in_memory(address) || !in_memory(address.wrapping_add(3)) {
            continue;
        }
        // Not over the program or the pointer.
        let at = address & 0xFFFF;
        let collides = |start: u32, end: u32| at + 4 > start && at < end;
        if collides(PROGRAM, PROGRAM + 0x20)
            || pointer.is_some_and(|p| collides(p & 0xFFFF, (p & 0xFFFF) + 4))
        {
            continue;
        }
        m.bus.set_long(at, 0x8123_4567);
        let expected = 0x8123_4567 >> (32 - size.bits());
        m.cpu.set_d(6, 0xAAAA_AAAA);
        m.step();
        assert_eq!(
            m.cpu.d(6),
            (0xAAAA_AAAA & !size.mask()) | expected,
            "{ea:?} {size:?}"
        );
    }
}

#[test]
fn the_brief_extension_word_has_a_scale() {
    for base in [Base::An(2), Base::Pc] {
        for (xn, register, value) in INDEXES {
            for scale in [1, 2, 4, 8] {
                for d in [0, 0x7F, -0x80] {
                    let mut m = Machine20::new(&lea20(Ea20::Scaled(base, xn, scale, d), 5));
                    m.cpu.set_a(2, OPERAND);
                    match xn {
                        Xn::Dw(r) | Xn::Dl(r) => m.cpu.set_d(r as usize, register),
                        Xn::Aw(r) | Xn::Al(r) => m.cpu.set_a(r as usize, register),
                    }
                    m.step();
                    let base = if base == Base::Pc {
                        PROGRAM + 2
                    } else {
                        OPERAND
                    };
                    assert_eq!(
                        m.cpu.a(5),
                        base.wrapping_add(d as u32)
                            .wrapping_add(value.wrapping_mul(u32::from(scale))),
                    );
                }
            }
        }
    }
}

#[test]
fn destinations_behind_memory() {
    // MOVE.L D1,([4,A2],D3.L*4,-2)
    let ea = Ea20::Full {
        base: Base::An(2),
        index: Some((Xn::Dl(3), 4)),
        bd: Disp::Word(4),
        indirect: Indirect::Post(Disp::Word(-2)),
    };
    let mut m = Machine20::new(&[move20_to(Sz::L, 1, ea), nop()].concat());
    m.cpu.set_a(2, OPERAND);
    m.cpu.set_d(1, 0xCAFE_F00D);
    m.cpu.set_d(3, 3);
    m.bus.set_long(OPERAND + 4, OPERAND + 0x100);
    m.step();
    assert_eq!(m.bus.long(OPERAND + 0x100 + 12 - 2), 0xCAFE_F00D);
}

#[test]
fn both_operands_of_a_move_with_full_extension_words() {
    // MOVE.W ([D3.W*2]),($100,A2): the extension words of the source come
    // first.
    let src = Ea20::Full {
        base: Base::NoAn,
        index: Some((Xn::Dw(3), 2)),
        bd: Disp::Null,
        indirect: Indirect::Pre(Disp::Null),
    };
    let dst = Ea20::Full {
        base: Base::An(2),
        index: None,
        bd: Disp::Long(0x100),
        indirect: Indirect::No,
    };
    let mut program = vec![0x3000 | 2 << 9 | 6 << 6 | src.field()];
    program.extend(src.extension(Sz::W));
    program.extend(dst.extension(Sz::W));
    program.extend(nop());
    let mut m = Machine20::new(&program);
    m.cpu.set_a(2, OPERAND);
    m.cpu.set_d(3, (OPERAND + 0x40) / 2);
    m.bus.set_long(OPERAND + 0x40, OPERAND + 0x51);
    m.bus.set_word(OPERAND + 0x51, 0xBEEF);
    m.step();
    assert_eq!(m.bus.word(OPERAND + 0x100), 0xBEEF);
    assert_eq!(m.cpu.pc(), PROGRAM + 2 * (program.len() as u32 - 1));
}

#[test]
fn operands_at_any_address_on_any_port() {
    for port in [Port::Long, Port::Word, Port::Byte] {
        for size in SIZES {
            for offset in 0..8 {
                let program = [
                    move20(size, Ea::Ind(2), 1),
                    move20_to(size, 3, Ea::Ind(2)),
                    nop(),
                ]
                .concat();
                let mut m = Machine20::on(port, &program);
                let at = OPERAND + offset;
                m.cpu.set_a(2, at);
                m.cpu.set_d(3, 0x1122_3344);
                for n in 0..16 {
                    m.bus.set_byte(OPERAND - 4 + n, 0xF0 + n as u8);
                }
                let before = m.bus.ram.clone();
                let expected = m.bus.sized(at, size);
                m.step();
                assert_eq!(m.cpu.d(1), expected, "{port:?} {size:?} {offset}");
                // UM20 Table 5-6: the number of cycles.
                let cycles = |address: u32| {
                    let first = address / port.bytes();
                    let last = (address + size.bytes() - 1) / port.bytes();
                    (last - first + 1) as usize
                };
                assert_eq!(m.bus.operand_cycles().len(), cycles(at));
                m.step();
                assert_eq!(m.bus.operand_cycles().len(), cycles(at));
                assert_eq!(m.bus.sized(at, size), 0x1122_3344 & size.mask());
                m.bus.set_sized(at, size, expected);
                assert!(m.bus.ram == before, "{port:?} {size:?} {offset}");
            }
        }
    }
}

#[test]
fn an_operand_across_ports_of_different_width() {
    // A long word of which the first byte is behind a 32-bit port, the next
    // two behind an 8-bit one, the last behind a 16-bit one.
    let program = [
        move20(Sz::L, Ea::Ind(2), 1),
        move20_to(Sz::L, 1, Ea::Ind(3)),
    ]
    .concat();
    let mut m = Machine20::new(&program);
    let at = OPERAND + 3;
    m.bus.ports = vec![
        (OPERAND + 4, OPERAND + 6, Port::Byte),
        (OPERAND + 6, OPERAND + 8, Port::Word),
    ];
    m.cpu.set_a(2, at);
    m.cpu.set_a(3, at);
    m.bus.set_long(at, 0x0102_0304);
    m.step();
    assert_eq!(m.cpu.d(1), 0x0102_0304);
    let fc = FunctionCode::SupervisorData;
    assert_eq!(
        m.bus.operand_cycles(),
        [
            Event::Read(at, 4, fc),
            Event::Read(at + 1, 3, fc),
            Event::Read(at + 2, 2, fc),
            Event::Read(at + 3, 1, fc),
        ]
    );
    m.bus.set_long(at, 0);
    m.step();
    assert_eq!(m.bus.long(at), 0x0102_0304);
}

#[test]
fn reserved_full_extension_words_do_something_harmless() {
    // UNDOCUMENTED encodings: no panic, and the program goes on.
    for extension in 0..=0xFFFFu16 {
        if extension & 0x0100 == 0 || extension & 0xF600 != 0 {
            continue;
        }
        let mut m = Machine20::new(&[0x4BF2, extension, 0, 0x0020, 0, 0x0040]);
        m.cpu.set_a(2, OPERAND);
        m.step();
        assert!(
            (PROGRAM + 4..=PROGRAM + 12).contains(&m.cpu.pc()),
            "{extension:X}"
        );
    }
}
