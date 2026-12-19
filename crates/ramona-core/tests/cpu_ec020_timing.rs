//! The instruction cache, the bus and the time of the MC68EC020 (UM20
//! sections 4, 5 and 8).

mod common;

use common::asm::*;
use common::ec020::asm20::*;
use common::ec020::*;
use common::*;
use ramona_core::bus::{FunctionCode, Port};
use ramona_core::cpu::{Cpu, Model};

const ENABLE: u32 = 1;
const FREEZE: u32 = 2;
const CLEAR_ENTRY: u32 = 4;
const CLEAR: u32 = 8;

/// A machine whose program begins with MOVEC D0,CACR, followed by `words`;
/// that instruction has been run.
fn with_cache(control: u32, words: &[u16]) -> Machine20 {
    let mut m = Machine20::new(&[movec_to(0, CR_CACR), words.to_vec()].concat());
    m.cpu.set_d(0, control);
    m.step();
    m
}

// ----- the cache -------------------------------------------------------------------

#[test]
fn a_loop_runs_from_the_cache() {
    // At PROGRAM + 4: ADDQ.L #1,D1; BRA.B back.
    let words = [addq(Sz::L, 1, Ea::D(1)), bcc_b(0, -4)].concat();
    let mut m = with_cache(ENABLE, &words);
    m.steps(4);
    for _ in 0..10 {
        m.step();
        assert_eq!(
            m.bus
                .log
                .iter()
                .filter(|e| matches!(e, Event::Read(..)))
                .count(),
            0
        );
    }
    assert_eq!(m.cpu.d(1), 7);
    // Disabled, every round goes to the bus.
    let mut m = with_cache(0, &words);
    m.steps(4);
    m.steps(2);
    assert!(!m.bus.program_cycles().is_empty());
    assert!((0..64).all(|entry| m.cpu.cache_entry(entry).is_none()));
}

#[test]
fn the_cache_keeps_what_memory_no_longer_has() {
    let words = [moveq(1, 1), bcc_b(0, -4)].concat();
    let mut m = with_cache(ENABLE, &words);
    m.steps(2);
    m.bus.set_words(PROGRAM + 4, &moveq(2, 1));
    m.steps(2);
    assert_eq!(m.cpu.d(1), 1, "the old instruction is in the cache");
    let (address, supervisor, long) = m.cpu.cache_entry((PROGRAM as usize + 4) / 4 % 64).unwrap();
    assert_eq!((address, supervisor), (PROGRAM + 4, true));
    assert_eq!(long >> 16, u32::from(moveq(1, 1)[0]));
}

#[test]
fn entries_are_chosen_by_address_bits_7_to_2() {
    // JMP to an address 256 bytes away uses the same entry.
    let near = PROGRAM + 0x80;
    let far = near + 0x100;
    let mut m = with_cache(ENABLE, &jmp(Ea::AbsL(near)));
    m.bus.set_words(near, &jmp(Ea::AbsL(far)));
    m.bus.set_words(far, &jmp(Ea::AbsL(near)));
    m.step();
    let entry = near as usize / 4 % 64;
    assert_eq!(m.cpu.cache_entry(entry).unwrap().0, near);
    m.step();
    assert_eq!(m.cpu.cache_entry(entry).unwrap().0, far);
}

#[test]
fn clearing_and_freezing() {
    // Three long words: MOVEC D1,CAAR; MOVEC D2,CACR; NOPs.
    let words = [
        movec_to(1, CR_CAAR),
        movec_to(2, CR_CACR),
        nop(),
        nop(),
        nop(),
        nop(),
    ]
    .concat();
    let run = |control: u32| {
        let mut m = with_cache(ENABLE, &words);
        m.cpu.set_d(1, PROGRAM + 4);
        m.cpu.set_d(2, control);
        m.step();
        let filled = (0..64).filter(|&n| m.cpu.cache_entry(n).is_some()).count();
        m.step();
        (m, filled)
    };
    let entry = (PROGRAM as usize + 4) / 4 % 64;
    let (m, filled) = run(ENABLE | CLEAR_ENTRY);
    assert!(filled >= 2);
    assert!(m.cpu.cache_entry(entry).is_none());
    assert!(m.cpu.cache_entry(entry + 1).is_some());
    assert_eq!(m.cpu.cacr(), ENABLE, "the clear bits read as zero");

    let (mut m, filled) = run(ENABLE | FREEZE);
    m.step();
    let valid = (0..64).filter(|&n| m.cpu.cache_entry(n).is_some()).count();
    assert_eq!(valid, filled, "a frozen cache takes nothing new");
    assert_eq!(m.cpu.cacr(), 3);

    let (m, _) = run(CLEAR);
    assert!((0..64).all(|n| m.cpu.cache_entry(n).is_none()));
    let (m, filled) = run(0);
    let valid = (0..64).filter(|&n| m.cpu.cache_entry(n).is_some()).count();
    assert_eq!(valid, filled, "disabling does not clear");
}

#[test]
fn user_and_supervisor_instructions_are_different_entries() {
    let words = [move_to_sr(Ea::Imm(0)), nop(), nop()].concat();
    let mut m = with_cache(ENABLE, &words);
    m.step();
    let user = m
        .bus
        .log
        .iter()
        .any(|event| matches!(event, Event::Read(_, _, FunctionCode::UserProgram)));
    assert!(user, "the pipe is filled again from user program space");
    let entry = (PROGRAM as usize + 8) / 4 % 64;
    assert!(!m.cpu.cache_entry(entry).unwrap().1);
}

#[test]
fn data_does_not_go_through_the_cache() {
    let words = [move20(Sz::L, Ea::AbsL(PROGRAM), 3), nop()].concat();
    let mut m = with_cache(ENABLE, &words);
    m.step();
    assert_eq!(m.bus.operand_cycles().len(), 1);
}

// ----- the bus ------------------------------------------------------------------------

#[test]
fn instructions_are_read_as_aligned_long_words() {
    for (port, per_long) in [(Port::Long, 1), (Port::Word, 2), (Port::Byte, 4)] {
        let mut m = Machine20::on(port, &[0x4E71; 12]);
        let mut cycles = Vec::new();
        for _ in 0..8 {
            m.step();
            cycles.extend(m.bus.program_cycles());
        }
        // Eight words on are four long words on.
        assert_eq!(cycles.len(), 4 * per_long, "{port:?}");
        assert!(cycles.is_sorted());
        assert_eq!(cycles[0] % 4, 0);
    }
}

/// A board that has only the methods of the MC68000's bus works as one with a
/// 16-bit port, with nothing in CPU space.
#[test]
fn a_bus_with_the_old_methods_only() {
    let program = [
        movec_to(0, CR_CACR),
        move20(Sz::L, Ea::AbsL(OPERAND + 1), 1),
        move20_to(Sz::L, 1, Ea::AbsL(OPERAND + 0x11)),
        bkpt(1),
    ]
    .concat();
    let mut old = Machine::new(&program);
    for n in 0..4 {
        old.bus.set_byte(OPERAND + 1 + n, n as u8 + 1);
    }
    let mut cpu = Cpu::with_model(Model::Mc68ec020);
    cpu.reset(&mut old.bus);
    for _ in 0..4 {
        cpu.step(&mut old.bus);
    }
    assert_eq!(cpu.d(1), 0x0102_0304);
    assert_eq!(old.bus.byte(OPERAND + 0x11), 1);
    assert_eq!(old.bus.byte(OPERAND + 0x14), 4);
    assert_eq!(cpu.pc(), handler(4), "nobody answers the breakpoint");
}

// ----- time ------------------------------------------------------------------------------

/// The time of `words` when they are in the cache, its operands at `A2` and
/// `A3` being aligned long words behind a 32-bit port.
fn cached_time(words: &[u16]) -> u32 {
    let back = -(words.len() as i8 * 2) - 2;
    let mut m = with_cache(ENABLE, &[words.to_vec(), bcc_b(0, back), nop()].concat());
    let mut clocks = 0;
    for _ in 0..3 {
        for r in 0..8 {
            m.cpu.set_d(r, 4);
        }
        for r in 0..7 {
            m.cpu.set_a(r, OPERAND + 0x20 * r as u32);
        }
        m.cpu.set_a(7, SSP - 0x100);
        clocks = m.step();
        m.step();
    }
    clocks
}

/// The cache case column of the tables of UM20 8.2, with the effective
/// address time that the footnotes say to add.
#[test]
fn the_cache_case_of_the_tables() {
    let (src, dst) = (Ea::Ind(2), Ea::Ind(3));
    let cases = [
        // 8-20: MOVE.
        (move_(Sz::L, Ea::D(1), Ea::D(2)), 2),
        (move_(Sz::L, src, Ea::D(2)), 6),
        (move_(Sz::L, Ea::D(1), dst), 4),
        (move_(Sz::L, src, dst), 7),
        (move_(Sz::L, Ea::Disp(2, 4), Ea::D(1)), 7),
        (move_(Sz::L, Ea::Idx(2, Xn::Dl(3), 4), Ea::D(1)), 9),
        // 8-29: special moves.
        (exg_dd(1, 2), 2),
        (movec_from(CR_VBR, 1), 6),
        (movec_to(1, CR_CAAR), 12),
        (move_from_sr(Ea::D(1)), 4),
        (move_to_ccr(Ea::D(1)), 4),
        (swap(1), 4),
        (movep(Sz::L, true, 1, 2, 0), 17),
        (movep(Sz::W, true, 1, 2, 0), 11),
        (movep(Sz::W, false, 1, 2, 0), 12),
        (movep(Sz::L, false, 1, 2, 0), 18),
        // 8-30: arithmetic.
        (add(Sz::L, Ea::D(1), 2), 2),
        (add(Sz::L, src, 2), 6),
        (add_to(Sz::L, 1, dst), 8),
        (cmpa(Sz::L, Ea::D(1), 2), 4),
        (mulu(Ea::D(1), 2), 27),
        (divu(Ea::D(1), 2), 44),
        (divs(Ea::D(1), 2), 56),
        // 8-31: immediate and quick.
        (moveq(1, 1), 2),
        (addq(Sz::L, 1, Ea::D(1)), 2),
        (addq(Sz::L, 1, dst), 8),
        (addi(Sz::W, 1, Ea::D(1)), 4),
        (addi(Sz::L, 1, Ea::D(1)), 6),
        // 8-32: decimal and extended.
        (abcd(false, 1, 2), 4),
        (abcd(true, 2, 3), 16),
        (addx(Sz::L, false, 1, 2), 2),
        (addx(Sz::L, true, 2, 3), 12),
        (cmpm(Sz::L, 2, 3), 9),
        (pack(false, 1, 2, 0), 6),
        (pack(true, 2, 3, 0), 13),
        (unpk(false, 1, 2, 0), 8),
        // 8-33: single operand.
        (clr(Sz::L, Ea::D(1)), 2),
        (clr(Sz::L, dst), 6),
        (neg(Sz::L, dst), 8),
        (ext(Sz::W, 1), 4),
        (extb(1), 4),
        (nbcd(Ea::D(1)), 6),
        (scc(0, Ea::D(1)), 4),
        (scc(0, dst), 8),
        (tas(Ea::D(1)), 4),
        (tas(dst), 14),
        (tst(Sz::L, dst), 6),
        // 8-34: shifts.
        (shift_imm(LS, true, Sz::L, 1, 1), 4),
        (shift_reg(LS, true, Sz::L, 1, 2), 6),
        (shift_imm(AS, true, Sz::L, 1, 1), 8),
        (shift_imm(AS, false, Sz::L, 1, 1), 6),
        (shift_imm(RO, true, Sz::L, 1, 1), 8),
        (shift_imm(ROX, true, Sz::L, 1, 1), 12),
        (shift_mem(LS, true, dst), 9),
        // 8-35 and 8-36: bits.
        (bit_dynamic(BTST, 1, Ea::D(2)), 4),
        (bit_static(BSET, 1, Ea::D(2)), 4),
        (bit_dynamic(BSET, 1, dst), 8),
        (bit_field(BFTST, Ea::D(2), Part::Is(0), Part::Is(8), 0), 6),
        (bit_field(BFINS, Ea::D(2), Part::Is(0), Part::Is(8), 1), 10),
        (bit_field(BFFFO, Ea::D(2), Part::Is(0), Part::Is(8), 1), 18),
        // 8-37, 8-38: conditional branches not taken, control.
        (bcc_b(7, 2), 4),
        (bcc_w(7, 2), 6),
        (bcc_l(7, 2), 6),
        (nop(), 2),
        (lea(src, 4), 4),
        (pea(src), 7),
        (link(4, -4), 5),
        (chk(Ea::D(1), 2), 8),
    ];
    for (words, clocks) in cases {
        assert_eq!(cached_time(&words), clocks, "{words:04X?}");
    }
}

#[test]
fn a_changed_flow_in_the_cache() {
    // BRA.B to itself: 6(0/0/0).
    let mut m = with_cache(ENABLE, &bcc_b(0, -2));
    m.steps(3);
    assert_eq!(m.step(), 6);
    // Without the cache 9(0/2/0): the first long word is waited for.
    let mut m = with_cache(0, &bcc_b(0, -2));
    m.steps(3);
    assert_eq!(m.step(), 9);
    // DBcc, taken: 6.
    let mut m = with_cache(ENABLE, &dbcc(1, 1, -2));
    m.cpu.set_d(1, 100);
    m.steps(3);
    assert_eq!(m.step(), 6);
}

#[test]
fn misaligned_operands_and_narrow_ports_cost_cycles() {
    let time = |port: Port, offset: u32| {
        let words = [0x2212, 0x4E71, 0x4E71, 0x4E71]; // MOVE.L (A2),D1
        let mut m = with_cache(ENABLE, &words);
        m.bus.ports.push((OPERAND, OPERAND + 16, port));
        m.cpu.set_a(2, OPERAND + offset);
        m.step()
    };
    let base = time(Port::Long, 0);
    assert_eq!(time(Port::Long, 2), base + 3);
    assert_eq!(time(Port::Word, 0), base + 3);
    assert_eq!(time(Port::Word, 1), base + 6);
    assert_eq!(time(Port::Byte, 0), base + 9);
}

#[test]
fn the_time_of_exceptions() {
    // TRAP #n 20(1/0/4), and RTE 21(4/0/0); the handler's first long words
    // come from the bus, the first of which is waited for.
    let mut m = Machine20::new(&trap(0));
    assert_eq!(m.step(), 20 + 3);
    let mut m = Machine20::new(&trapcc(0, &[]));
    m.cpu.set_a(7, SSP);
    assert_eq!(m.step(), 25 + 3);
    let mut m = Machine20::new(&rte());
    m.cpu.set_a(7, SSP - 8);
    m.bus.set_word(SSP - 8, 0x2700);
    m.bus.set_long(SSP - 6, 0x2000);
    assert_eq!(m.step(), 21 + 3);
}

#[test]
fn two_machines_take_the_same_time() {
    let mut rng = Rng::new(0x7173);
    let words: Vec<u16> = (0..64).map(|_| rng.next() as u16).collect();
    let run = || {
        let mut m = Machine20::new(&words);
        let clocks: Vec<u32> = (0..200).map(|_| m.step()).collect();
        (clocks, m.bus.ram)
    };
    assert!(run() == run());
}
