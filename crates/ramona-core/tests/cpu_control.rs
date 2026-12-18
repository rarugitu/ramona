//! Program control: Bcc, BRA, BSR, DBcc, JMP, JSR, RTS, RTR, RTE, NOP, CHK
//! and TRAPV when they do not trap, RESET.

mod common;

use common::*;

/// PRM Table 3-19, "Conditional Tests", by encoding. The overbars of the
/// table are lost in the OCR text and are restored from the names of the
/// conditions (for example GE, "greater or equal": N·V + /N·/V).
fn condition(code: u16, ccr: u8) -> bool {
    let (n, z, v, c) = (ccr & N != 0, ccr & Z != 0, ccr & V != 0, ccr & C != 0);
    match code {
        0x0 => true,
        0x1 => false,
        0x2 => !c && !z,
        0x3 => c || z,
        0x4 => !c,
        0x5 => c,
        0x6 => !z,
        0x7 => z,
        0x8 => !v,
        0x9 => v,
        0xA => !n,
        0xB => n,
        0xC => (n && v) || (!n && !v),
        0xD => (n && !v) || (!n && v),
        0xE => (n && v && !z) || (!n && !v && !z),
        _ => z || (n && !v) || (!n && v),
    }
}

/// The program is loaded in the middle of memory so that branches can go
/// both ways. Returns a machine about to run the instruction at `at`.
fn machine_at(at: u32, words: &[u16]) -> Machine {
    let mut m = Machine::new(&asm::jmp(Ea::AbsL(at)));
    m.bus.set_words(at, words);
    m.step();
    assert_eq!(m.cpu.pc(), at);
    m
}

const HERE: u32 = 0x2000;

/// PRM "Bcc": "The program counter contains the address of the instruction
/// word for the Bcc instruction plus two", to which the displacement is
/// added.
#[test]
fn bcc_with_every_condition_and_every_combination_of_codes() {
    for code in 2..16u16 {
        for ccr in 0..0x20u8 {
            for (words, target) in [
                (asm::bcc_b(code, 0x40), HERE + 2 + 0x40),
                (asm::bcc_b(code, -0x80), HERE + 2 - 0x80),
                (asm::bcc_w(code, 0x1000), HERE + 2 + 0x1000),
                (asm::bcc_w(code, -0x1000), HERE + 2 - 0x1000),
            ] {
                let mut m = machine_at(HERE, &words);
                m.cpu.set_ccr(ccr);
                m.step();
                let next = HERE + 2 * words.len() as u32;
                let expected = if condition(code, ccr) { target } else { next };
                assert_eq!(m.cpu.pc(), expected, "B{code:X} with ccr {ccr:#X}");
                assert_eq!(m.cpu.ccr(), ccr, "condition codes are not affected");
                assert_eq!(m.cpu.a(7), SSP);
            }
        }
    }
}

#[test]
fn bra_always_branches() {
    for ccr in [0u8, 0x1F] {
        let mut m = machine_at(HERE, &asm::bcc_b(0, 0x7E));
        m.cpu.set_ccr(ccr);
        m.step();
        assert_eq!(m.cpu.pc(), HERE + 2 + 0x7E);
        let mut m = machine_at(HERE, &asm::bcc_w(0, -0x7FFE));
        m.cpu.set_ccr(ccr);
        m.step();
        // The program counter is a 32-bit register (PRM 1.1); only 24 bits
        // of it reach the address bus.
        assert_eq!(m.cpu.pc(), (HERE + 2).wrapping_sub(0x7FFE));
    }
    // BRA to itself.
    let mut m = machine_at(HERE, &asm::bcc_b(0, -2));
    m.steps(3);
    assert_eq!(m.cpu.pc(), HERE);
}

/// After a branch the prefetch holds the two words at the target.
#[test]
fn a_taken_branch_refills_the_prefetch_at_the_target() {
    let mut m = machine_at(HERE, &asm::bcc_b(0, 0x10));
    m.bus.set_words(HERE + 0x12, &[0x7001, 0x7002]);
    m.step();
    assert_eq!(m.cpu.prefetch(), [0x7001, 0x7002]);
    m.steps(2);
    assert_eq!(m.cpu.d(0), 2);
}

/// PRM "BSR": "Pushes the long-word address of the instruction immediately
/// following the BSR instruction onto the system stack."
#[test]
fn bsr_pushes_the_address_of_the_next_instruction() {
    let mut m = machine_at(HERE, &asm::bcc_b(1, 0x20));
    m.cpu.set_ccr(0x1F);
    m.step();
    assert_eq!(m.cpu.pc(), HERE + 2 + 0x20);
    assert_eq!(m.cpu.a(7), SSP - 4);
    assert_eq!(m.bus.long(SSP - 4), HERE + 2);
    assert_eq!(m.cpu.ccr(), 0x1F);

    let mut m = machine_at(HERE, &asm::bcc_w(1, -0x200));
    m.step();
    assert_eq!(m.cpu.pc(), HERE + 2 - 0x200);
    assert_eq!(m.bus.long(SSP - 4), HERE + 4);
}

/// BSR and RTS as a pair, in user mode on the user stack.
#[test]
fn bsr_and_rts_return_to_the_caller() {
    let mut m = Machine::user(&program(&[asm::bcc_b(1, 4), asm::moveq(1, 0), asm::nop()]));
    // The subroutine at PROGRAM + 6.
    m.bus
        .set_words(PROGRAM + 6, &program(&[asm::moveq(7, 1), asm::rts()]));
    m.steps(2);
    assert_eq!(m.cpu.d(1), 7);
    assert_eq!(m.cpu.a(7), USP - 4);
    m.step();
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    assert_eq!(m.cpu.a(7), USP);
    m.step();
    assert_eq!(m.cpu.d(0), 1);
}

/// PRM "DBcc": "The instruction first tests the condition for termination;
/// if it is true, no operation is performed. If the termination condition
/// is not true, the low-order 16 bits of the counter data register
/// decrement by one. If the result is -1, execution continues with the
/// next instruction. If the result is not equal to -1, execution continues
/// at the location indicated by the current value of the program counter
/// plus the sign-extended 16-bit displacement. The value in the program
/// counter is the address of the instruction word of the DBcc instruction
/// plus two."
#[test]
fn dbcc_with_every_condition() {
    for code in 0..16u16 {
        for ccr in 0..0x20u8 {
            for counter in [0u32, 1, 2, 0xFFFF, 0x8000] {
                for displacement in [-0x100i16, 0x100] {
                    let mut m = machine_at(HERE, &asm::dbcc(code, 3, displacement));
                    m.cpu.set_d(3, 0xABCD_0000 | counter);
                    m.cpu.set_ccr(ccr);
                    m.step();
                    let context = format!("DB{code:X} ccr {ccr:#X} counter {counter:#X}");
                    let next = HERE + 4;
                    if condition(code, ccr) {
                        assert_eq!(m.cpu.pc(), next, "{context}");
                        assert_eq!(m.cpu.d(3), 0xABCD_0000 | counter, "{context}");
                    } else {
                        let decremented = counter.wrapping_sub(1) & 0xFFFF;
                        assert_eq!(m.cpu.d(3), 0xABCD_0000 | decremented, "{context}");
                        let target = (HERE + 2).wrapping_add(displacement as u32);
                        let expected = if decremented == 0xFFFF { next } else { target };
                        assert_eq!(m.cpu.pc(), expected, "{context}");
                    }
                    assert_eq!(m.cpu.ccr(), ccr);
                }
            }
        }
    }
}

/// A DBF loop with the counter at n runs its body n + 1 times.
#[test]
fn a_dbf_loop_runs_count_plus_one_times() {
    // loop: ADDQ.L #1,D1 ; DBF D0,loop
    let words = program(&[
        asm::addq(Sz::L, 1, Ea::D(1)),
        asm::dbcc(1, 0, -4),
        asm::nop(),
    ]);
    let mut m = Machine::new(&words);
    m.cpu.set_d(0, 9);
    m.cpu.set_d(1, 0);
    let mut steps = 0;
    while m.cpu.pc() != PROGRAM + 6 {
        m.step();
        steps += 1;
        assert!(steps < 100);
    }
    assert_eq!(m.cpu.d(1), 10);
    assert_eq!(m.cpu.d(0) & 0xFFFF, 0xFFFF);
}

fn control_modes() -> Vec<Ea> {
    vec![
        Ea::Ind(2),
        Ea::Disp(2, -0x8000),
        Ea::Disp(2, 0x1234),
        Ea::Idx(2, Xn::Dw(3), -1 - 1),
        Ea::Idx(2, Xn::Al(4), 0x7E),
        Ea::AbsW(OPERAND as u16),
        Ea::AbsL(OPERAND),
        Ea::PcDisp(0x102),
        Ea::PcIdx(Xn::Dl(3), 0x7E),
    ]
}

/// JMP and JSR in every control mode. JSR "pushes the long-word address of
/// the instruction immediately following the JSR instruction onto the
/// system stack".
#[test]
fn jmp_and_jsr_in_every_control_mode() {
    for ea in control_modes() {
        let words = asm::jmp(ea);
        let mut m = Machine::new(&words);
        let target = prepare(&mut m, ea, Sz::W, 0x7005, PROGRAM + 2).unwrap();
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.pc(), target, "JMP {ea:?}");
        assert_eq!(m.cpu.a(7), SSP);
        assert_eq!(m.cpu.ccr(), 0x1F);
        m.step();
        assert_eq!(m.cpu.d(0), 5, "the instruction at the target runs");

        let words = asm::jsr(ea);
        let mut m = Machine::new(&words);
        let target = prepare(&mut m, ea, Sz::W, 0x7005, PROGRAM + 2).unwrap();
        m.cpu.set_ccr(0x1F);
        m.step();
        assert_eq!(m.cpu.pc(), target, "JSR {ea:?}");
        assert_eq!(m.cpu.a(7), SSP - 4);
        assert_eq!(
            m.bus.long(SSP - 4),
            PROGRAM + 2 * words.len() as u32,
            "JSR {ea:?}"
        );
        assert_eq!(m.cpu.ccr(), 0x1F);
    }
}

/// PRM "RTS": "(SP) -> PC; SP + 4 -> SP".
#[test]
fn rts_pulls_the_program_counter() {
    let mut m = Machine::new(&asm::rts());
    m.cpu.set_a(7, SSP - 4);
    m.bus.set_long(SSP - 4, HERE);
    m.cpu.set_ccr(0x1F);
    m.step();
    assert_eq!(m.cpu.pc(), HERE);
    assert_eq!(m.cpu.a(7), SSP);
    assert_eq!(m.cpu.ccr(), 0x1F);
}

/// PRM "RTR": "(SP) -> CCR; SP + 2 -> SP; (SP) -> PC; SP + 4 -> SP". "The
/// supervisor portion of the status register is unaffected."
#[test]
fn rtr_pulls_the_condition_codes_and_the_program_counter() {
    for supervisor in [false, true] {
        let mut m = if supervisor {
            Machine::new(&asm::rtr())
        } else {
            Machine::user(&asm::rtr())
        };
        let sp = m.cpu.a(7) - 6;
        m.cpu.set_a(7, sp);
        m.bus.set_word(sp, 0xFFF5);
        m.bus.set_long(sp + 2, HERE);
        let system_byte = m.cpu.sr() & 0xFF00;
        m.step();
        assert_eq!(m.cpu.pc(), HERE);
        assert_eq!(m.cpu.a(7), sp + 6);
        assert_eq!(m.cpu.sr(), system_byte | 0x15);
    }
}

/// PRM "RTE" (MC68000): "(SP) -> SR; SP + 2 -> SP; (SP) -> PC; SP + 4 ->
/// SP".
#[test]
fn rte_pulls_the_status_register_and_the_program_counter() {
    // Staying in supervisor mode.
    let mut m = Machine::new(&asm::rte());
    m.cpu.set_a(7, SSP - 6);
    m.bus.set_word(SSP - 6, 0x2315);
    m.bus.set_long(SSP - 4, HERE);
    m.step();
    assert_eq!(m.cpu.pc(), HERE);
    assert_eq!(m.cpu.sr(), 0x2315);
    assert_eq!(m.cpu.a(7), SSP);

    // Going back to user mode: the pulls come off the supervisor stack, and
    // A7 is the user stack pointer afterwards.
    let mut m = Machine::new(&asm::rte());
    m.cpu.set_a(7, SSP - 6);
    m.bus.set_word(SSP - 6, 0x001F);
    m.bus.set_long(SSP - 4, HERE);
    m.step();
    assert_eq!(m.cpu.pc(), HERE);
    assert_eq!(m.cpu.sr(), 0x001F);
    assert_eq!(m.cpu.a(7), USP);
    assert_eq!(m.cpu.ssp(), SSP);
}

/// An exception and RTE as a pair: TRAP from user mode and back.
#[test]
fn trap_and_rte_return_to_user_mode() {
    let mut m = Machine::user(&program(&[asm::trap(2), asm::moveq(9, 0)]));
    m.bus.set_words(handler(34), &asm::rte());
    m.cpu.set_ccr(0x0B);
    m.step();
    assert!(m.cpu.is_supervisor());
    m.step();
    assert!(!m.cpu.is_supervisor());
    assert_eq!(m.cpu.sr(), 0x000B);
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    assert_eq!(m.cpu.ssp(), SSP);
    m.step();
    assert_eq!(m.cpu.d(0), 9);
}

#[test]
fn nop_changes_nothing_but_the_program_counter() {
    let mut m = Machine::new(&asm::nop());
    m.cpu.set_ccr(0x1F);
    let before = m.cpu.clone();
    m.step();
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    assert_eq!(m.cpu.sr(), before.sr());
    for index in 0..8 {
        assert_eq!(m.cpu.d(index), before.d(index));
        assert_eq!(m.cpu.a(index), before.a(index));
    }
}

/// TRAPV with V clear: "If the overflow condition is not set, the processor
/// performs no operation and execution continues with the next
/// instruction".
#[test]
fn trapv_without_overflow_does_nothing() {
    let mut m = Machine::new(&asm::trapv());
    m.cpu.set_ccr(X | N | Z | C);
    m.step();
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    assert_eq!(m.cpu.a(7), SSP);
    assert_eq!(m.cpu.ccr(), X | N | Z | C);
}

/// CHK with the register inside 0..=bound: no exception. The comparison is
/// of signed words; the upper half of the register does not count.
#[test]
fn chk_inside_the_bounds_does_not_trap() {
    for (value, bound) in [
        (0u32, 0u32),
        (0, 0x7FFF),
        (5, 5),
        (0x7FFF, 0x7FFF),
        (0xFFFF_0010, 0x0011),
        (1, 2),
    ] {
        for ea in data_modes(bound) {
            let mut m = Machine::new(&asm::chk(ea, 5));
            prepare(&mut m, ea, Sz::W, bound, PROGRAM + 2);
            m.cpu.set_d(5, value);
            m.cpu.set_ccr(X);
            m.step();
            assert_eq!(
                m.cpu.pc(),
                PROGRAM + 2 * asm::chk(ea, 5).len() as u32,
                "{ea:?}"
            );
            assert_eq!(m.cpu.a(7), SSP, "nothing is stacked");
            assert_eq!(m.cpu.ccr() & X, X, "X is not affected");
            assert_eq!(m.cpu.d(5), value);
        }
    }
}

/// PRM "RESET": "Asserts the RSTO signal for 512 (124 for MC68000, MC68EC000,
/// MC68HC000, MC68HC001, MC68008, MC68010, and MC68302) clock periods,
/// resetting all external devices. The processor state, other than the
/// program counter, is unaffected".
#[test]
fn reset_instruction_resets_the_devices_only() {
    let mut m = Machine::new(&program(&[asm::reset(), asm::moveq(3, 0)]));
    m.cpu.set_ccr(0x1F);
    m.cpu.set_d(4, 0x4444_4444);
    let before = m.cpu.clone();
    m.step_logged();
    let resets = m
        .bus
        .log
        .iter()
        .filter(|a| matches!(a, Access::Reset))
        .count();
    assert_eq!(resets, 1);
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    assert_eq!(m.cpu.sr(), before.sr());
    assert_eq!(m.cpu.d(4), 0x4444_4444);
    assert_eq!(m.cpu.a(7), SSP);
    m.step();
    assert_eq!(m.cpu.d(0), 3);
}
