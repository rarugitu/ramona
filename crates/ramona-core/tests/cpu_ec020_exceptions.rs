//! Exception processing of the MC68EC020 (UM20 section 6): stack frames, the
//! vector base register, the three stacks, trace, interrupts, bus errors and
//! how a program goes on after them.

mod common;

use common::asm::*;
use common::ec020::asm20::*;
use common::ec020::*;
use common::*;
use ramona_core::bus::{FunctionCode, InterruptAck};
use ramona_core::cpu::State;

const T1: u16 = 0x8000;
const T0: u16 = 0x4000;
const S: u16 = 0x2000;
const M: u16 = 0x1000;

/// Checks the part that all frames have, and that execution is at the
/// vector's handler in supervisor state with tracing off.
#[track_caller]
fn assert_frame(m: &Machine20, sp: u32, format: u16, vector: u32, status: u16, pc: u32) {
    assert_eq!(m.cpu.ssp(), sp, "the stack pointer");
    assert_eq!(m.bus.word(sp), status, "the stacked status register");
    assert_eq!(m.bus.long(sp + 2), pc, "the stacked program counter");
    assert_eq!(
        m.bus.word(sp + 6),
        (format << 12) | (vector as u16 * 4),
        "format and vector offset"
    );
    assert_eq!(m.cpu.sr() & (T1 | T0 | S), S);
    assert_eq!(m.cpu.pc(), handler(vector));
}

// ----- frames, vectors, stacks ---------------------------------------------------------

#[test]
fn frames_of_instructions() {
    for (words, vector, next) in [
        (trap(5), 37, 2),
        (illegal(), 4, 0),
        (vec![0xA123], 10, 0),
        (vec![0xF000 | 0x40], 11, 0),
        (vec![0xF27F], 11, 0),
    ] {
        for status in [0x001F, S | 0x0700, S | M | 0x0315] {
            let mut m = Machine20::new(&words);
            m.cpu.set_sr(status);
            let sp = m.cpu.ssp();
            m.step();
            assert_frame(&m, sp - 8, 0, vector, status, PROGRAM + next);
            assert_eq!(m.cpu.sr() & M, status & M, "M stays");
        }
    }
    for (words, vector, next) in [
        (trapv(), 7, 2),
        (chk(Ea::Imm(1), 0), 6, 4),
        (divu(Ea::Imm(0), 0), 5, 4),
        (divs(Ea::Imm(0), 0), 5, 4),
        (div_l(true, true, Ea::D(1), 2, 3), 5, 4),
    ] {
        let mut m = Machine20::new(&words);
        m.cpu.set_sr(0x0012);
        m.cpu.set_d(0, 0x7000);
        m.step();
        let status = m.bus.word(SSP - 12);
        assert_eq!(status & 0xFFF0, 0x0010);
        assert_frame(&m, SSP - 12, 2, vector, status, PROGRAM + next);
        assert_eq!(m.bus.long(SSP - 4), PROGRAM, "the instruction");
    }
}

#[test]
fn the_vector_base_register_moves_the_table() {
    let mut m = Machine20::new(&trap(1));
    m.cpu.set_vbr(0x5000);
    m.bus.set_long(0x5000 + 33 * 4, 0x2222);
    m.step();
    assert_eq!(m.cpu.pc(), 0x2222);
    // A reset puts it back, and leaves the other registers.
    m.cpu.set_d(3, 77);
    m.cpu.reset(&mut m.bus);
    assert_eq!((m.cpu.vbr(), m.cpu.d(3)), (0, 77));
    assert_eq!((m.cpu.pc(), m.cpu.a(7), m.cpu.sr()), (PROGRAM, SSP, 0x2700));
}

#[test]
fn the_three_stack_pointers() {
    let mut m =
        Machine20::new(&[move_to_sr(Ea::Imm(0x3000)), move_to_sr(Ea::Imm(0x1000))].concat());
    assert_eq!(m.cpu.a(7), SSP);
    m.step();
    assert_eq!(m.cpu.a(7), MSP, "M chooses the master stack");
    assert_eq!((m.cpu.isp(), m.cpu.usp()), (SSP, USP));
    m.step();
    assert_eq!(m.cpu.a(7), USP, "without S it is the user stack");
    assert_eq!((m.cpu.isp(), m.cpu.msp()), (SSP, MSP));
}

#[test]
fn return_from_exception() {
    let back = PROGRAM + 0x100;
    for (format, length) in [(0, 8), (2, 12)] {
        for status in [0x0004, S | M, S | 0x0700] {
            let mut m = Machine20::new(&rte());
            let sp = SSP - 0x40;
            m.cpu.set_a(7, sp);
            m.bus.set_word(sp, status);
            m.bus.set_long(sp + 2, back);
            m.bus.set_word(sp + 6, format << 12 | 0x80);
            m.step();
            assert_eq!((m.cpu.pc(), m.cpu.sr()), (back, status));
            assert_eq!(m.cpu.isp(), sp + length);
            assert_eq!((m.cpu.usp(), m.cpu.msp()), (USP, MSP));
        }
    }
}

#[test]
fn formats_that_do_not_exist() {
    for format in [3, 4, 5, 6, 7, 8, 12, 13, 14, 15] {
        let mut m = Machine20::new(&rte());
        let sp = SSP - 0x80;
        m.cpu.set_a(7, sp);
        m.bus.set_word(sp + 6, format << 12);
        m.step();
        assert_frame(&m, sp - 8, 0, 14, 0x2700, PROGRAM);
    }
    // A long bus fault frame of another version of the processor.
    let mut m = Machine20::new(&rte());
    m.cpu.set_a(7, SSP - 0x80);
    m.bus.set_word(SSP - 0x80 + 6, 0xB008);
    m.bus.set_word(SSP - 0x80 + 0x36, 0xF000);
    m.step();
    assert_eq!(m.cpu.pc(), handler(14));
}

// ----- interrupts -----------------------------------------------------------------------------

#[test]
fn an_interrupt_on_the_interrupt_stack() {
    let mut m = Machine20::user(&nop());
    m.bus.level = 3;
    m.bus.ack = InterruptAck::Vector(0x50);
    m.step();
    assert_frame(&m, SSP - 8, 0, 0x50, 0, PROGRAM);
    assert_eq!(m.cpu.interrupt_mask(), 3);
    assert!(m.bus.log.contains(&Event::Acknowledge(3)));
}

#[test]
fn an_interrupt_in_master_state_uses_both_stacks() {
    for status in [M, S | M | 0x0100] {
        let mut m = Machine20::new(&nop());
        m.cpu.set_sr(status);
        m.bus.level = 4;
        m.step();
        // The frame on the master stack, and the throwaway frame on the
        // interrupt stack with S set in its status register.
        assert_frame(&m, SSP - 8, 1, 28, status | S, PROGRAM);
        assert_eq!(m.cpu.sr() & M, 0);
        assert_eq!(m.cpu.msp(), MSP - 8);
        assert_eq!(m.bus.word(MSP - 8), status);
        assert_eq!(m.bus.long(MSP - 6), PROGRAM);
        assert_eq!(m.bus.word(MSP - 2), 28 * 4);
        // RTE takes both away.
        m.bus.set_words(m.cpu.pc(), &rte());
        let mut back = Machine20::new(&rte());
        back.bus.ram.copy_from_slice(&m.bus.ram);
        back.bus.set_words(PROGRAM, &rte());
        back.cpu.set_a(7, SSP - 8);
        back.cpu.set_msp(MSP - 8);
        back.cpu.set_sr(0x2400);
        back.step();
        assert_eq!((back.cpu.pc(), back.cpu.sr()), (PROGRAM, status));
        assert_eq!((back.cpu.isp(), back.cpu.msp()), (SSP, MSP));
    }
}

#[test]
fn level_7_is_seen_as_a_change() {
    let mut m = Machine20::new(&[nop(), nop(), nop()].concat());
    m.bus.level = 7;
    m.step();
    assert_eq!(m.cpu.pc(), handler(31), "the mask does not hold it");
    m.step();
    assert_eq!(m.cpu.pc(), handler(31) + 2, "only once");
    m.bus.level = 3;
    m.step();
    m.bus.level = 7;
    m.step();
    assert_eq!(m.cpu.pc(), handler(31));
}

#[test]
fn stop_waits_for_an_interrupt() {
    let mut m = Machine20::new(&stop(0x2200));
    m.step();
    assert_eq!(m.cpu.state(), State::Stopped);
    m.bus.level = 2;
    m.step();
    assert_eq!(m.cpu.state(), State::Stopped);
    m.bus.level = 3;
    m.step();
    assert_frame(&m, SSP - 8, 0, 27, 0x2200, PROGRAM + 4);
}

// ----- trace ------------------------------------------------------------------------------------

#[test]
fn trace_of_every_instruction_and_of_changes_of_flow() {
    // The instruction, whether it changes the flow (UM20 6.1.7: branches,
    // jumps, returns, traps, changes of SR), and where it goes on.
    let cases = [
        (nop(), false, PROGRAM + 2),
        (moveq(1, 0), false, PROGRAM + 2),
        (bcc_b(7, 0x10), false, PROGRAM + 2),
        (dbcc(1, 1, 0x10), true, PROGRAM + 0x12),
        (bcc_b(0, 0x10), true, PROGRAM + 0x12),
        (bcc_l(6, 0x10), true, PROGRAM + 0x12),
        (jmp(Ea::AbsW(0x2000)), true, 0x2000),
        (jsr(Ea::AbsW(0x2000)), true, 0x2000),
        (bcc_b(1, 0x10), true, PROGRAM + 0x12),
    ];
    for (words, flow, next) in cases {
        for mode in [T1, T0, 0] {
            let mut m = Machine20::new(&words);
            m.cpu.set_d(1, 5);
            let status = S | 0x0700 | mode;
            m.cpu.set_sr(status);
            m.step();
            if mode == T1 || (mode == T0 && flow) {
                assert_eq!(m.cpu.pc(), handler(9), "{words:04X?} {mode:X}");
                let sp = m.cpu.ssp();
                assert_eq!(m.bus.word(sp), status);
                assert_eq!(m.bus.long(sp + 2), next);
                assert_eq!(m.bus.word(sp + 6), 0x2024);
                assert_eq!(m.bus.long(sp + 8), PROGRAM);
            } else {
                assert_eq!(m.cpu.pc(), next, "{words:04X?} {mode:X}");
            }
        }
    }
}

#[test]
fn trace_and_the_status_register() {
    // "The state of these bits when an instruction begins execution
    // determines whether [it] generates a trace exception".
    let mut m = Machine20::new(&move_to_sr(Ea::Imm(0x2700)));
    m.cpu.set_sr(T1 | S | 0x0700);
    m.step();
    assert_frame(&m, SSP - 12, 2, 9, 0x2700, PROGRAM + 4);
    let mut m = Machine20::new(&[move_to_sr(Ea::Imm(0xA700)), nop()].concat());
    m.step();
    assert_eq!(m.cpu.pc(), PROGRAM + 4);
    m.step();
    assert_eq!(m.cpu.pc(), handler(9));
}

#[test]
fn an_instruction_that_is_not_executed_is_not_traced() {
    for words in [illegal(), vec![0xA000], movec_to(0, 0x123)] {
        let mut m = Machine20::new(&words);
        m.cpu.set_sr(T1 | S);
        m.step();
        assert_ne!(m.cpu.pc(), handler(9));
    }
    // A trap is: first its own frame, then the trace frame.
    let mut m = Machine20::new(&trap(0));
    m.cpu.set_sr(T1 | S);
    m.step();
    assert_frame(&m, SSP - 8 - 12, 2, 9, S, handler(32));
    assert_eq!(m.bus.word(SSP - 8), T1 | S);
}

#[test]
fn a_traced_stop_does_not_stop() {
    let mut m = Machine20::new(&stop(0x2300));
    m.cpu.set_sr(T1 | S);
    m.step();
    assert_eq!(m.cpu.state(), State::Running);
    assert_frame(&m, SSP - 12, 2, 9, 0x2300, PROGRAM + 4);
}

// ----- breakpoints and coprocessors -----------------------------------------------------------------

#[test]
fn a_breakpoint_asks_for_its_instruction() {
    for number in 0..8 {
        let mut m = Machine20::new(&[bkpt(number), nop()].concat());
        let address = u32::from(number) * 4;
        m.bus
            .cpu_space
            .push((address, u32::from(moveq(42, 3)[0]) << 16));
        m.step();
        assert!(
            m.bus
                .log
                .contains(&Event::Read(address, 2, FunctionCode::CpuSpace))
        );
        assert_eq!((m.cpu.d(3), m.cpu.pc()), (42, PROGRAM + 2));
        let mut m = Machine20::new(&bkpt(number));
        m.step();
        assert_frame(&m, SSP - 8, 0, 4, 0x2700, PROGRAM);
    }
}

#[test]
fn an_absent_coprocessor_is_asked_once() {
    // cpGEN for coprocessor 1: its command register is at $2 2000 + $0A.
    let mut m = Machine20::new(&[0xF200, 0x1234]);
    m.step();
    let fc = FunctionCode::CpuSpace;
    let asked: Vec<Event> = m
        .bus
        .log
        .iter()
        .copied()
        .filter(|event| matches!(event, Event::Read(_, _, space) | Event::Write(_, _, space, _) if *space == fc))
        .collect();
    assert_eq!(asked, [Event::Write(0x2_200A, 2, fc, 0x1234)]);
    assert_frame(&m, SSP - 8, 0, 11, 0x2700, PROGRAM);
    // Number 0 is not asked at all.
    let mut m = Machine20::new(&[0xF000, 0x1234]);
    m.step();
    assert_frame(&m, SSP - 8, 0, 11, 0x2700, PROGRAM);
    assert!(!m.bus.log.iter().any(
        |event| matches!(event, Event::Read(_, _, space) | Event::Write(_, _, space, _) if *space == fc)
    ));
}

// ----- bus errors ----------------------------------------------------------------------------------------

/// The handler of the bus error vector is RTE in these machines.
fn forgiving(program: &[u16]) -> Machine20 {
    let mut m = Machine20::new(program);
    m.bus.set_words(handler(2), &rte());
    m
}

#[test]
fn the_long_bus_fault_frame() {
    let mut m = Machine20::new(&[0x2280]); // MOVE.L D0,(A1)
    m.cpu.set_sr(0);
    m.cpu.set_a(1, 0x0012_3458);
    m.cpu.set_d(0, 0xCAFE_F00D);
    m.step();
    let sp = SSP - 92;
    assert_frame(&m, sp, 0xB, 2, 0, PROGRAM);
    // SSW: DF, a write (RW clear), a long word (SIZ 00), function code 1.
    assert_eq!(m.bus.word(sp + 0x0A), 0x0101);
    assert_eq!(m.bus.long(sp + 0x10), 0x0012_3458);
    assert_eq!(m.bus.long(sp + 0x18), 0xCAFE_F00D);

    // MOVE.W (A1)+,D0
    let mut m = Machine20::new(&[0x3019]);
    m.cpu.set_a(1, 0x0012_3458);
    m.step();
    // DF, RW, a word (SIZ 10), function code 5.
    assert_eq!(m.bus.word(sp + 0x0A), 0x0165);
    assert_eq!(m.bus.long(sp + 0x10), 0x0012_3458);
    assert_eq!(m.cpu.a(1), 0x0012_3458);

    // TAS (A1): RM is set too, and the size is a byte (01).
    let mut m = Machine20::new(&tas(Ea::Ind(1)));
    m.cpu.set_a(1, 0x0012_3458);
    m.step();
    assert_eq!(m.bus.word(sp + 0x0A), 0x01D5);
}

#[test]
fn software_can_complete_the_cycle() {
    // ADD.L (A1)+,D0 from where there is no memory: the handler puts the
    // value into the data input buffer and clears DF.
    let mut m = forgiving(&[0xD099, 0x4E71]);
    m.cpu.set_a(1, 0x0012_3458);
    m.cpu.set_d(0, 5);
    m.step();
    let sp = SSP - 92;
    m.bus.set_long(sp + 0x2C, 1000);
    m.bus.set_word(sp + 0x0A, 0x0045);
    m.step();
    assert_eq!((m.cpu.pc(), m.cpu.a(7)), (PROGRAM, SSP));
    m.step();
    assert_eq!((m.cpu.d(0), m.cpu.a(1)), (1005, 0x0012_345C));
    assert_eq!(m.cpu.pc(), PROGRAM + 2);

    // MOVE.L D0,(A1)+: the write has been made up for.
    let mut m = forgiving(&[0x22C0, 0x4E71]);
    m.cpu.set_a(1, 0x0012_3458);
    m.step();
    m.bus.set_word(sp + 0x0A, 0x0005);
    m.steps(2);
    assert_eq!((m.cpu.pc(), m.cpu.a(1)), (PROGRAM + 2, 0x0012_345C));

    // TAS (A1): the handler has done all of the instruction.
    let mut m = forgiving(&[tas(Ea::Ind(1)), nop()].concat());
    m.cpu.set_a(1, 0x0012_3458);
    m.step();
    m.bus.set_word(sp + 0x0A, 0x00D5);
    m.step();
    assert_eq!((m.cpu.pc(), m.cpu.a(7)), (PROGRAM + 2, SSP));

    // CAS.L D4,D5,-(A1): the address register has its new value after it.
    let mut m = forgiving(&[cas(Sz::L, 4, 5, Ea::Dec(1)), nop()].concat());
    m.cpu.set_a(1, 0x0012_3458);
    m.step();
    m.bus.set_word(sp + 0x0A, 0x00C5);
    m.step();
    assert_eq!((m.cpu.pc(), m.cpu.a(1)), (PROGRAM + 4, 0x0012_3454));

    // Half of a long word came from memory, the rest from the handler.
    let mut m = forgiving(&[0x2011, 0x4E71]); // MOVE.L (A1),D0
    m.cpu.set_a(1, OPERAND + 2);
    m.bus.set_long(OPERAND, 0x1111_ABCD);
    m.bus.faulty.push((OPERAND + 4, OPERAND + 8));
    m.step();
    assert_eq!(m.bus.long(sp + 0x10), OPERAND + 4);
    m.bus.set_long(sp + 0x2C, 0x0000_9876);
    m.bus.set_word(sp + 0x0A, 0x0065);
    m.steps(2);
    assert_eq!(m.cpu.d(0), 0xABCD_9876);
}

#[test]
fn a_missing_instruction_word() {
    // The second word of MOVE.W #$55AA,D0 is in the next page. The first is
    // the last word before it, so that it is an aligned long word's second
    // half.
    let edge = PROGRAM + 4;
    let mut m = forgiving(&[0x4E71, 0x303C, 0x55AA, 0x4E71]);
    m.bus.faulty.push((edge, edge + 0x100));
    // The pipe was filled before; go there again.
    m.cpu.reset(&mut m.bus);
    m.step();
    assert_eq!(
        m.cpu.pc(),
        PROGRAM + 2,
        "the failed prefetch does not count yet"
    );
    m.step();
    let sp = SSP - 92;
    assert_frame(&m, sp, 0xB, 2, 0x2700, PROGRAM + 2);
    // FC and RC: stage C was to be used.
    let status = m.bus.word(sp + 0x0A);
    assert_eq!(status & 0xA100, 0xA000);
    assert_eq!(m.bus.long(sp + 0x24), edge + 2, "the address of stage B");
    let before = m.bus.ram.clone();

    // The page is brought in and RTE reads again.
    m.bus.faulty.clear();
    m.steps(2);
    assert_eq!((m.cpu.d(0), m.cpu.pc()), (0x55AA, edge + 2));

    // Or the handler supplies the two stages.
    let mut m = forgiving(&[0x4E71, 0x303C, 0x55AA, 0x4E71]);
    m.bus.faulty.push((edge, edge + 0x100));
    m.cpu.reset(&mut m.bus);
    m.steps(2);
    assert!(m.bus.ram == before);
    m.bus.set_word(sp + 0x0C, 0x55AA);
    m.bus.set_word(sp + 0x0E, 0x4E71);
    m.bus.set_word(sp + 0x0A, status & !0x3000);
    m.steps(2);
    assert_eq!((m.cpu.d(0), m.cpu.pc()), (0x55AA, edge + 2));
}

#[test]
fn an_odd_target_is_an_address_error() {
    for words in [
        jmp(Ea::AbsW(0x2001)),
        bcc_w(0, 0x11),
        jsr(Ea::AbsW(0x2001)),
        rts(),
    ] {
        let mut m = Machine20::new(&words);
        m.cpu.set_a(7, SSP - 4);
        m.bus.set_long(SSP - 4, 0x2001);
        m.step();
        // JSR has already stacked its return address.
        let pushed = if words[0] == 0x4EB8 { 4 } else { 0 };
        assert_frame(&m, SSP - 4 - pushed - 92, 0xB, 3, 0x2700, PROGRAM);
        // "the fault bits ... are not set"; DF neither.
        assert_eq!(m.bus.word(m.cpu.ssp() + 0x0A) & 0xC100, 0);
    }
}

#[test]
fn a_fault_while_an_interrupt_is_stacked() {
    let mut m = forgiving(&[moveq(7, 0), nop()].concat());
    m.cpu.set_sr(0x2000);
    m.bus.level = 5;
    m.bus.fail_in = Some(1);
    m.step();
    assert_eq!(m.cpu.pc(), handler(2));
    let sp = m.cpu.ssp();
    assert_eq!(m.bus.word(sp + 6), 0xA008, "the short frame");
    assert_eq!(m.bus.long(sp + 2), PROGRAM);
    // The interrupt waits (its mask is not set yet) until RTE is done.
    m.bus.level = 0;
    m.step();
    assert_eq!((m.cpu.pc(), m.cpu.ssp()), (PROGRAM, SSP));
    m.bus.level = 5;
    m.step();
    assert_frame(&m, SSP - 8, 0, 29, 0x2000, PROGRAM);
}

#[test]
fn a_double_bus_fault_halts() {
    let mut m = Machine20::new(&[0x2280]);
    m.cpu.set_a(1, 0x0012_3458);
    m.cpu.set_a(7, 0x0040_0000);
    m.step();
    assert_eq!(m.cpu.state(), State::Halted);
    let before = m.cpu.clone();
    m.step();
    assert_eq!(m.cpu.d(0), before.d(0));
    m.cpu.reset(&mut m.bus);
    assert_eq!(m.cpu.state(), State::Running);
    // A reset without its vector halts too.
    m.bus.faulty.push((0, 4));
    m.cpu.reset(&mut m.bus);
    assert_eq!(m.cpu.state(), State::Halted);
}

/// The heart of the matter: wherever a bus error hits an instruction, and
/// the handler does nothing but return, the result is the same as without
/// the bus error.
#[test]
fn a_bus_error_at_any_operand_cycle_leaves_no_trace() {
    let indirect = Ea20::Full {
        base: Base::An(2),
        index: None,
        bd: Disp::Word(0x20),
        indirect: Indirect::Pre(Disp::Null),
    };
    let programs = [
        move_(Sz::L, Ea::Inc(2), Ea::Dec(3)),
        move20(Sz::L, indirect, 1),
        move20_to(Sz::L, 1, indirect),
        addi(Sz::L, 0x1234_5678, Ea::Inc(2)),
        not(Sz::L, Ea::Ind(2)),
        neg(Sz::W, Ea::Dec(2)),
        addq(Sz::L, 8, Ea::Disp(2, 1)),
        add_to(Sz::L, 1, Ea::Ind(2)),
        op(0xD180 | 1 << 9, &[], indirect, Sz::L),
        addx(Sz::L, true, 2, 3),
        abcd(true, 2, 3),
        cmpm(Sz::L, 2, 3),
        pack(true, 2, 3, 0),
        unpk(true, 2, 3, 0x3030),
        tas(Ea::Ind(2)),
        shift_mem(LS, true, Ea::Ind(2)),
        bit_static(BCHG, 3, Ea::Ind(2)),
        movem_to_memory(Sz::L, 0xFFFF, Ea::Dec(3)),
        movem_to_memory(Sz::L, 0xFFFF, Ea::Dec(7)),
        movem_to_registers(Sz::L, Ea::Inc(2), 0x3F07),
        move_(Sz::L, Ea::Ind(2), Ea::Dec(7)),
        movep(Sz::L, true, 1, 2, 3),
        movep(Sz::L, false, 1, 2, 3),
        bit_field(BFCHG, Ea::Ind(2), Part::Is(5), Part::Is(32), 1),
        bit_field(BFINS, Ea::Ind(2), Part::Is(5), Part::Is(32), 1),
        bit_field(BFEXTS, Ea::Ind(2), Part::Is(7), Part::Is(30), 1),
        cas(Sz::B, 4, 5, Ea::Ind(2)),
        cas2(Sz::L, [4, 5], [6, 7], [10, 11]),
        cmp2(Sz::L, Ea::Ind(2), 1),
        link(2, -8),
        unlk(3),
        pea(Ea::Ind(2)),
        jsr(Ea::AbsW(0x2000)),
        bcc_b(1, 0x10),
        trap(3),
        trapcc(0, &[]),
        callm(0, Ea::AbsL(OPERAND + 0x40)),
        clr(Sz::L, Ea::Ind(2)),
        rts(),
        rtr(),
        rtd(8),
        rte(),
    ];
    for (number, words) in programs.iter().enumerate() {
        for offset in 0..4u32 {
            let make = || {
                let mut m = forgiving(&[words.clone(), nop()].concat());
                let mut rng = Rng::new(number as u64 * 4 + u64::from(offset));
                for n in 0..0x200 {
                    m.bus.set_byte(DATA + n, rng.next() as u8);
                }
                m.bus.set_long(OPERAND + offset + 0x20, OPERAND + 0x81);
                // A module descriptor, and the module.
                m.bus.set_bytes(OPERAND + 0x40, &[0; 8]);
                m.bus.set_long(OPERAND + 0x44, 0x2000);
                m.bus.set_word(0x2000, 0x1000);
                for r in 0..8 {
                    m.cpu.set_d(r, rng.next());
                }
                m.cpu.set_a(2, OPERAND + offset);
                m.cpu.set_a(3, OPERAND + 0x60 + offset);
                // A frame to return with: SR, PC, format 0; for RTS and RTD
                // a long word; for RTR a word and a long word.
                m.cpu.set_a(7, SSP - 0x100);
                let sp = m.cpu.a(7);
                match words[0] {
                    0x4E75 | 0x4E74 => m.bus.set_long(sp, 0x2000),
                    0x4E73 | 0x4E77 => {
                        m.bus.set_word(sp, 0x2704);
                        m.bus.set_long(sp + 2, 0x2000);
                        m.bus.set_word(sp + 6, 0);
                    }
                    _ => {}
                }
                m.bus.set_words(0x2002, &nop());
                m
            };
            let mut clean = make();
            clean.step();
            let cycles = clean.bus.operand_cycles().len() as u32;
            assert!(cycles > 0, "{words:04X?}");
            for fail in 0..cycles {
                let mut m = make();
                m.bus.fail_in = Some(fail);
                m.step();
                let what = format!("{words:04X?} offset {offset} cycle {fail}");
                assert_eq!(m.cpu.pc(), handler(2), "{what}");
                m.step();
                m.step();
                for r in 0..8 {
                    assert_eq!(m.cpu.d(r), clean.cpu.d(r), "{what}: D{r}");
                    assert_eq!(m.cpu.a(r), clean.cpu.a(r), "{what}: A{r}");
                }
                assert_eq!(m.cpu.pc(), clean.cpu.pc(), "{what}");
                assert_eq!(m.cpu.sr(), clean.cpu.sr(), "{what}");
                // All memory but what the fault frame was in: below what the
                // instruction itself has on the stack.
                let start = SSP - 0x100;
                let sp = match clean.cpu.a(7) {
                    sp if (start - 64..start).contains(&sp) => sp,
                    _ => start,
                } as usize;
                let hole = sp - 0x100..sp;
                for at in (0..0x1_0000).filter(|at| !hole.contains(at)) {
                    assert_eq!(m.bus.ram[at], clean.bus.ram[at], "{what}: {at:X}");
                }
            }
        }
    }
}

/// The address error handler runs, although the interrupt that led to it is
/// still requested, and can put the vector right.
#[test]
fn an_interrupt_with_an_odd_vector_is_an_address_error() {
    for status in [0x0000, 0x2000, 0x2300, S | M] {
        let mut m = Machine20::new(&[moveq(7, 0), nop()].concat());
        m.cpu.set_sr(status);
        let start = m.cpu.a(7);
        m.bus.set_long(29 * 4, 0x2001);
        m.bus.set_words(handler(3), &[nop(), nop(), rte()].concat());
        m.bus.level = 5;
        m.step();
        let sp = if status & S == 0 { SSP } else { start } - 92;
        assert_frame(&m, sp, 0xB, 3, status, PROGRAM);
        assert_eq!(m.cpu.interrupt_mask(), 5);
        assert_eq!(m.bus.long(sp + 0x24), 0x2001 + 2, "stage B");
        // The handler gets to work, and its stack stays where it is.
        m.steps(2);
        assert_eq!((m.cpu.pc(), m.cpu.ssp()), (handler(3) + 4, sp));
        // With the vector put right, the interrupt is taken after RTE.
        m.bus.set_long(29 * 4, handler(29));
        m.step();
        assert_eq!((m.cpu.pc(), m.cpu.sr()), (PROGRAM, status));
        assert_eq!(m.cpu.a(7), start);
        m.step();
        assert_eq!((m.cpu.pc(), m.cpu.interrupt_mask()), (handler(29), 5));
        assert_eq!(m.bus.long(m.cpu.ssp() + 2), PROGRAM);
    }
}

/// The same for a bus error: the handler of the failed write of the
/// interrupt's stack frame is not interrupted before it begins.
#[test]
fn an_interrupt_does_not_come_before_the_handler_of_its_own_bus_error() {
    let mut m = Machine20::new(&nop());
    m.cpu.set_sr(0x2000);
    m.bus.level = 5;
    m.bus.fail_in = Some(1);
    m.step();
    assert_eq!((m.cpu.pc(), m.cpu.interrupt_mask()), (handler(2), 5));
    assert_eq!(m.bus.word(m.cpu.ssp()), 0x2000);
    m.step();
    assert_eq!(m.cpu.pc(), handler(2) + 2);
}

/// An address error handler can send the program somewhere else. The
/// instruction there has nothing to do with the one that failed: it makes
/// all of its accesses, and reads what is in memory.
#[test]
fn an_address_error_handler_can_change_the_program_counter() {
    let elsewhere = PROGRAM + 0x100;
    // Each has made one operand access when it finds the odd address: a
    // write (JSR, TRAP) or a read (RTS).
    for words in [jsr(Ea::AbsW(0x2001)), trap(2), rts()] {
        for (next, writes) in [
            (move_(Sz::L, Ea::D(1), Ea::Ind(2)), true),
            (move_(Sz::L, Ea::Ind(2), Ea::D(1)), false),
        ] {
            let mut m = Machine20::new(&words);
            m.bus.set_words(handler(3), &rte());
            m.bus.set_words(elsewhere, &next);
            m.bus.set_long(34 * 4, 0x2001);
            m.bus.set_long(SSP - 4, 0x2001);
            m.bus.set_long(OPERAND, 0x1234_5678);
            m.cpu.set_a(7, SSP - 4);
            m.cpu.set_a(2, OPERAND);
            m.cpu.set_d(1, 0xCAFE_F00D);
            m.step();
            assert_eq!(m.cpu.pc(), handler(3));
            m.bus.set_long(m.cpu.ssp() + 2, elsewhere);
            m.steps(2);
            let what = format!("{words:04X?} {next:04X?}");
            assert_eq!(m.cpu.pc(), elsewhere + 2, "{what}");
            assert_eq!(m.cpu.a(7), SSP - 4, "{what}");
            let expected = if writes { 0xCAFE_F00D } else { 0x1234_5678 };
            assert_eq!(m.bus.long(OPERAND), expected, "{what}");
            assert_eq!(m.cpu.d(1), expected, "{what}");
        }
    }
}
