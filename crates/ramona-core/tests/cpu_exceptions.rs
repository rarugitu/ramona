//! Exception processing (UM section 6): the stack frames, the vectors, the
//! status register changes, privilege, trace, interrupts, STOP, bus and
//! address errors, and halting on a double fault.

mod common;

use common::*;
use ramona_core::bus::InterruptAck;
use ramona_core::cpu::State;

/// Checks the three-word frame of UM Figure 6-5 (status register at the
/// stack pointer, program counter above it), that the processor is in
/// supervisor state with tracing off, and that it continues at the vector's
/// handler.
#[track_caller]
fn assert_short_frame(m: &Machine, sp_before: u32, vector: u32, status: u16, pc: u32) {
    let sp = sp_before - 6;
    assert_eq!(
        m.cpu.ssp(),
        sp,
        "six bytes are stacked on the supervisor stack"
    );
    assert_eq!(m.bus.word(sp), status, "stacked status register");
    assert_eq!(m.bus.long(sp + 2), pc, "stacked program counter");
    assert!(m.cpu.is_supervisor(), "S is set");
    assert_eq!(m.cpu.sr() & 0x8000, 0, "T is cleared");
    assert_eq!(
        m.cpu.pc(),
        handler(vector),
        "execution continues at the vector"
    );
    assert_eq!(m.cpu.state(), State::Running);
}

// ----- illegal and unimplemented instructions -----------------------------------

/// UM 6.3.6: illegal instructions use vector 4, "word patterns with bits
/// 15-12 equaling 1010 or 1111" vectors 10 and 11. The stacked program
/// counter is the address of the instruction (see the notes in the code:
/// UM 6.2.3 and 6.2.5).
#[test]
fn illegal_and_unimplemented_instructions() {
    for (word, vector) in [
        (0x4AFC, 4),
        (0xA000, 10),
        (0xAFFF, 10),
        (0xF000, 11),
        (0xFFFF, 11),
        (0x4E7B, 4),
    ] {
        for user in [false, true] {
            let words = [0x4E71, word];
            let mut m = if user {
                Machine::user(&words)
            } else {
                Machine::new(&words)
            };
            m.cpu.set_ccr(0x15);
            let status = m.cpu.sr();
            m.step();
            m.step();
            assert_short_frame(&m, SSP, vector, status, PROGRAM + 2);
            assert_eq!(m.cpu.usp(), USP, "the user stack is not used");
            assert_eq!(
                m.cpu.sr() & 0x071F,
                status & 0x071F,
                "mask and codes are kept"
            );
        }
    }
}

// ----- privilege ---------------------------------------------------------------------

/// The privileged instructions of the MC68000 (PRM section 6): ANDI, EORI
/// and ORI to SR, MOVE to SR, MOVE USP, RESET, RTE, STOP. UM 6.3.7: vector
/// 8, and the stacked program counter is "the address of the first word of
/// the instruction causing the privilege violation".
#[test]
fn privileged_instructions_trap_in_user_mode() {
    let cases: Vec<Vec<u16>> = vec![
        asm::andi_sr(0x0000),
        asm::eori_sr(0x2000),
        asm::ori_sr(0x2700),
        asm::move_to_sr(Ea::Imm(0x2700)),
        asm::move_to_sr(Ea::D(0)),
        asm::move_to_sr(Ea::Inc(1)),
        asm::move_to_usp(1),
        asm::move_from_usp(1),
        asm::reset(),
        asm::rte(),
        asm::stop(0x2700),
    ];
    for words in cases {
        let mut m = Machine::user(&words);
        m.cpu.set_ccr(0x1A);
        m.cpu.set_d(0, 0x2700);
        m.cpu.set_a(1, OPERAND);
        m.step_logged();
        assert_short_frame(&m, SSP, 8, 0x001A, PROGRAM);
        assert_eq!(
            m.cpu.a(1),
            OPERAND,
            "{words:04X?}: the instruction did nothing"
        );
        assert_eq!(m.cpu.usp(), USP);
        assert!(!m.bus.log.contains(&Access::Reset));
        assert_eq!(
            m.cpu.interrupt_mask(),
            0,
            "{words:04X?}: the mask is unchanged"
        );
    }
}

/// The same instructions work in supervisor mode.
#[test]
fn privileged_instructions_run_in_supervisor_mode() {
    let mut m = Machine::new(&program(&[
        asm::andi_sr(0xF8FF),
        asm::ori_sr(0x0503),
        asm::eori_sr(0x0101),
    ]));
    m.cpu.set_ccr(0x1C);
    m.step();
    assert_eq!(m.cpu.sr(), 0x201C);
    m.step();
    assert_eq!(m.cpu.sr(), 0x251F);
    m.step();
    assert_eq!(m.cpu.sr(), 0x241E);
    assert_eq!(m.cpu.pc(), PROGRAM + 12);

    // EORI to SR can leave supervisor mode.
    let mut m = Machine::new(&asm::eori_sr(0x2000));
    m.step();
    assert!(!m.cpu.is_supervisor());
    assert_eq!(m.cpu.a(7), USP);
}

/// The instructions on the condition code register are not privileged.
#[test]
fn ccr_instructions_are_not_privileged() {
    let mut m = Machine::user(&program(&[
        asm::ori_ccr(0x1F),
        asm::andi_ccr(0x15),
        asm::eori_ccr(0x05),
        asm::move_to_ccr(Ea::Imm(0x08)),
        asm::move_from_sr(Ea::D(0)),
    ]));
    m.steps(5);
    assert_eq!(m.cpu.pc(), PROGRAM + 18);
    assert_eq!(m.cpu.sr(), 0x0008);
    assert_eq!(m.cpu.d(0) & 0xFFFF, 0x0008);
}

// ----- traps ---------------------------------------------------------------------------

/// UM 6.3.5 and PRM "TRAP": vector 32 + n; "the saved value of the program
/// counter is the address of the instruction following the instruction
/// that generated the trap".
#[test]
fn trap_uses_vectors_32_to_47() {
    for number in 0..16u16 {
        for user in [false, true] {
            let words = asm::trap(number);
            let mut m = if user {
                Machine::user(&words)
            } else {
                Machine::new(&words)
            };
            m.cpu.set_ccr(0x04);
            let status = m.cpu.sr();
            m.step();
            assert_short_frame(&m, SSP, 32 + u32::from(number), status, PROGRAM + 2);
        }
    }
}

#[test]
fn trapv_with_overflow_uses_vector_7() {
    let mut m = Machine::user(&asm::trapv());
    m.cpu.set_ccr(V | X);
    m.step();
    assert_short_frame(&m, SSP, 7, 0x0012, PROGRAM + 2);
}

/// PRM "CHK": "If the register value is less than zero or greater than the
/// upper bound, a CHK instruction exception (vector number 6) occurs."
/// "N — Set if Dn < 0; cleared if Dn > effective address operand".
#[test]
fn chk_outside_the_bounds_uses_vector_6() {
    // (register, bound, N in the frame that the handler sees)
    let cases = [
        (0x0000_FFFFu32, 0x0010u32, true), // -1
        (0x1234_8000, 0x7FFF, true),       // -32768, upper half ignored
        (0x0000_0011, 0x0010, false),      // one above
        (0x0000_7FFF, 0x0000, false),
        (0x0000_0001, 0xFFFF, false), // the bound is -1: 1 > -1
    ];
    for (value, bound, negative) in cases {
        for ea in data_modes(bound) {
            let words = asm::chk(ea, 5);
            let mut m = Machine::user(&words);
            prepare(&mut m, ea, Sz::W, bound, PROGRAM + 2);
            m.cpu.set_d(5, value);
            m.cpu.set_ccr(if negative { X } else { X | N });
            m.step();
            let next = PROGRAM + 2 * words.len() as u32;
            assert_eq!(
                m.cpu.pc(),
                handler(6),
                "CHK {ea:?},D5 with {value:#X} > {bound:#X}"
            );
            assert_eq!(m.bus.long(SSP - 4), next, "the next instruction is stacked");
            // The exception is taken after the codes are set, so the frame
            // shows them. Z, V and C are undefined; N and X are checked.
            let stacked = m.bus.word(SSP - 6);
            assert_eq!(stacked & 0xFF00, 0, "the user's system byte");
            assert_eq!(stacked & u16::from(X), u16::from(X), "X is not affected");
            assert_eq!(stacked & u16::from(N) != 0, negative, "N for {value:#X}");
            assert_eq!(m.cpu.ssp(), SSP - 6);
            assert_eq!(m.cpu.d(5), value);
        }
    }
}

/// UM 6.3.5 and PRM "DIVS", "DIVU": division by zero traps through vector 5;
/// the destination is not changed.
#[test]
fn division_by_zero_uses_vector_5() {
    for signed in [false, true] {
        for ea in data_modes(0) {
            let words = if signed {
                asm::divs(ea, 5)
            } else {
                asm::divu(ea, 5)
            };
            let mut m = Machine::user(&words);
            prepare(&mut m, ea, Sz::W, 0, PROGRAM + 2);
            m.cpu.set_d(5, 0x1234_5678);
            m.cpu.set_ccr(X);
            m.step();
            let next = PROGRAM + 2 * words.len() as u32;
            assert_eq!(m.cpu.pc(), handler(5), "{ea:?}");
            assert_eq!(m.bus.long(SSP - 4), next, "{ea:?}");
            assert_eq!(m.bus.word(SSP - 6) & 0xFF10, 0x0010, "user mode, X kept");
            assert_eq!(m.cpu.d(5), 0x1234_5678);
            assert_address_register(&m, ea, Sz::W);
        }
    }
    // Only the low word of the source is the divisor.
    let mut m = Machine::new(&asm::divu(Ea::D(0), 1));
    m.cpu.set_d(0, 0xFFFF_0000);
    m.cpu.set_d(1, 1);
    m.step();
    assert_eq!(m.cpu.pc(), handler(5));
}

// ----- trace ------------------------------------------------------------------------------

/// UM 6.3.8: "If the T bit is set (on) at the beginning of the execution of
/// an instruction, a trace exception is generated after the instruction is
/// completed." Vector 9; the frame holds the next instruction and the
/// status register with T still set.
#[test]
fn trace_after_each_instruction() {
    let mut m = Machine::new(&program(&[asm::moveq(1, 0), asm::moveq(2, 1)]));
    m.cpu.set_sr(0xA700 | u16::from(Z));
    m.step();
    assert_eq!(m.cpu.d(0), 1, "the instruction is completed first");
    // MOVEQ #1 cleared Z before the status register was stacked.
    assert_short_frame(&m, SSP, 9, 0xA700, PROGRAM + 2);
    assert_eq!(m.cpu.sr(), 0x2700);
    // The handler runs untraced.
    m.step();
    assert_eq!(m.cpu.pc(), handler(9) + 2);
    assert_eq!(m.cpu.ssp(), SSP - 6);
}

/// In user mode the trace frame goes to the supervisor stack, and RTE
/// brings back T, so the next instruction is traced as well.
#[test]
fn trace_in_user_mode_and_return() {
    let mut m = Machine::new(&program(&[asm::moveq(1, 0), asm::moveq(2, 1)]));
    m.bus.set_words(handler(9), &asm::rte());
    m.cpu.set_sr(0x8000);
    m.step();
    assert_short_frame(&m, SSP, 9, 0x8000, PROGRAM + 2);
    m.step(); // RTE
    assert_eq!(m.cpu.sr(), 0x8000);
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    m.step(); // MOVEQ #2,D1 and its trace
    assert_eq!(m.cpu.d(1), 2);
    assert_short_frame(&m, SSP, 9, 0x8000, PROGRAM + 4);
}

/// "If the instruction is not executed because an interrupt is taken or
/// because the instruction is illegal or privileged, the trace exception
/// does not occur."
#[test]
fn no_trace_for_illegal_or_privileged_instructions() {
    let mut m = Machine::new(&asm::illegal());
    m.cpu.set_sr(0xA700);
    m.step();
    assert_short_frame(&m, SSP, 4, 0xA700, PROGRAM);

    let mut m = Machine::new(&asm::stop(0x2000));
    m.cpu.set_sr(0x8000);
    m.step();
    assert_short_frame(&m, SSP, 8, 0x8000, PROGRAM);
}

/// "If an exception is forced by that instruction, the exception processing
/// for the instruction exception occurs before that of the trace
/// exception": two frames, the trap's below the trace's.
#[test]
fn trap_then_trace() {
    let mut m = Machine::new(&asm::trap(0));
    m.cpu.set_sr(0x8000);
    m.step();
    // First the trap: the user's status and the next instruction.
    assert_eq!(m.bus.word(SSP - 6), 0x8000);
    assert_eq!(m.bus.long(SSP - 4), PROGRAM + 2);
    // Then the trace exception, taken with the trap handler about to run.
    assert_eq!(m.bus.word(SSP - 12), 0x2000);
    assert_eq!(m.bus.long(SSP - 10), handler(32));
    assert_eq!(m.cpu.ssp(), SSP - 12);
    assert_eq!(m.cpu.pc(), handler(9));
}

/// A traced instruction that changes the status register: the new register
/// is stacked. (MOVE to SR that clears T is still traced, as T was set when
/// it began.)
#[test]
fn trace_of_an_instruction_that_clears_t() {
    let mut m = Machine::new(&asm::move_to_sr(Ea::Imm(0x2000)));
    m.cpu.set_sr(0xA700);
    m.step();
    assert_short_frame(&m, SSP, 9, 0x2000, PROGRAM + 4);
}

/// A traced branch: the frame holds the branch target.
#[test]
fn trace_of_a_branch_stacks_the_target() {
    let mut m = Machine::new(&asm::bcc_b(0, 0x20));
    m.cpu.set_sr(0xA700);
    m.step();
    assert_short_frame(&m, SSP, 9, 0xA700, PROGRAM + 2 + 0x20);
}

// ----- interrupts ---------------------------------------------------------------------------

/// UM 6.3.2: "interrupt requests arriving at the processor do not force
/// immediate exception processing ... Pending interrupts are detected
/// between instruction executions", and one is taken only if its level is
/// "greater than the current processor priority". The frame holds the next
/// instruction; "the processor priority level is set to the level of the
/// interrupt being acknowledged"; with an autovector answer the vector is
/// 24 + level (UM 5.1.4 and Table 6-2: vectors 25-31).
#[test]
fn interrupts_above_the_mask_are_taken_with_autovectors() {
    for mask in 0..=7u16 {
        for level in 0..=6u8 {
            let mut m = Machine::new(&program(&[asm::nop(), asm::nop()]));
            m.cpu.set_sr(0x2000 | mask << 8 | 0x15);
            m.step();
            m.bus.level = level;
            m.step_logged();
            if u16::from(level) > mask {
                let vector = 24 + u32::from(level);
                assert_short_frame(&m, SSP, vector, 0x2000 | mask << 8 | 0x15, PROGRAM + 2);
                assert_eq!(m.cpu.interrupt_mask(), level);
                assert!(m.bus.log.contains(&Access::Acknowledge(level)));
                assert_eq!(m.cpu.ccr(), 0x15);
            } else {
                assert_eq!(m.cpu.pc(), PROGRAM + 4, "level {level} is masked by {mask}");
                assert_eq!(m.cpu.ssp(), SSP);
                assert!(
                    !m.bus
                        .log
                        .iter()
                        .any(|a| matches!(a, Access::Acknowledge(_)))
                );
            }
        }
    }
}

/// From user mode the frame goes to the supervisor stack.
#[test]
fn an_interrupt_in_user_mode_uses_the_supervisor_stack() {
    let mut m = Machine::user(&program(&[asm::nop(), asm::nop()]));
    m.bus.level = 3;
    m.step();
    assert_short_frame(&m, SSP, 27, 0x0000, PROGRAM);
    assert_eq!(m.cpu.usp(), USP);
    assert_eq!(m.cpu.sr(), 0x2300);
}

/// UM 6.3.2: "Priority level 7 is a special case. Level 7 interrupts cannot be
/// inhibited by the interrupt priority mask ... An interrupt is generated
/// each time the interrupt request level changes from some lower level to
/// level 7."
#[test]
fn level_7_cannot_be_masked_and_is_edge_triggered() {
    let mut m = Machine::new(&[0x4E71; 16]);
    assert_eq!(m.cpu.interrupt_mask(), 7);
    m.step();
    m.bus.level = 7;
    m.step();
    assert_short_frame(&m, SSP, 31, 0x2700, PROGRAM + 2);
    // Held at 7: no second interrupt.
    m.steps(3);
    assert_eq!(m.cpu.ssp(), SSP - 6);
    assert_eq!(m.cpu.pc(), handler(31) + 6);
    // Down to 6 (masked by 7) and up again: another one.
    m.bus.level = 6;
    m.step();
    assert_eq!(m.cpu.ssp(), SSP - 6);
    m.bus.level = 7;
    m.step();
    assert_eq!(m.cpu.ssp(), SSP - 12);
    assert_eq!(m.cpu.pc(), handler(31));
    assert_eq!(m.bus.long(SSP - 10), handler(31) + 8);
}

/// A device that answers the acknowledge cycle with a vector number (UM
/// 5.1.4, 6.3.2: "The processor fetches the vector number from the
/// interrupting device by executing an interrupt acknowledge cycle").
#[test]
fn vectored_interrupts_use_the_number_from_the_device() {
    for number in [0x40u8, 0xFF, 0x02] {
        let mut m = Machine::user(&asm::nop());
        m.bus.level = 5;
        m.bus.ack = InterruptAck::Vector(number);
        m.step();
        assert_short_frame(&m, SSP, u32::from(number), 0x0000, PROGRAM);
        assert_eq!(m.cpu.interrupt_mask(), 5);
    }
}

/// UM 6.3.3: a bus error in the acknowledge cycle means a spurious
/// interrupt, vector 24.
#[test]
fn a_spurious_interrupt_uses_vector_24() {
    let mut m = Machine::user(&asm::nop());
    m.bus.level = 2;
    m.bus.ack = InterruptAck::Spurious;
    m.step();
    assert_short_frame(&m, SSP, 24, 0x0000, PROGRAM);
    assert_eq!(m.cpu.interrupt_mask(), 2);
}

/// An interrupt handler and RTE: the interrupted program goes on, and the
/// same level interrupts again if it is still requested.
#[test]
fn an_interrupt_returns_with_rte() {
    let mut m = Machine::user(&program(&[asm::moveq(1, 0), asm::moveq(2, 1)]));
    m.bus.set_words(handler(26), &asm::rte());
    m.step();
    m.bus.level = 2;
    m.step();
    assert_eq!(m.cpu.pc(), handler(26));
    m.bus.level = 0;
    m.step(); // RTE
    assert_eq!(m.cpu.sr() & 0xFF00, 0x0000);
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    m.step();
    assert_eq!(m.cpu.d(1), 2);
}

/// UM 6.2.3: trace is processed before a pending interrupt; the interrupt
/// then finds the trace handler as the next instruction.
#[test]
fn trace_then_interrupt() {
    let mut m = Machine::new(&asm::nop());
    m.cpu.set_sr(0x8000);
    m.bus.level = 0;
    m.step_logged(); // NOP, then the trace exception
    assert_eq!(m.cpu.pc(), handler(9));
    m.bus.level = 4;
    m.step();
    assert_eq!(m.bus.word(SSP - 12), 0x2000);
    assert_eq!(m.bus.long(SSP - 10), handler(9));
    assert_eq!(m.cpu.pc(), handler(28));
    assert_eq!(m.cpu.sr(), 0x2400);
}

// ----- STOP -----------------------------------------------------------------------------------

/// PRM "STOP": "Moves the immediate operand into the status register
/// (both user and supervisor portions), advances the program counter to
/// point to the next instruction, and stops the fetching and executing of
/// instructions. A trace, interrupt, or reset exception causes the
/// processor to resume instruction execution."
#[test]
fn stop_waits_for_an_interrupt_above_the_new_mask() {
    let mut m = Machine::new(&program(&[asm::stop(0x2315), asm::moveq(1, 0)]));
    m.step();
    assert_eq!(m.cpu.state(), State::Stopped);
    assert_eq!(m.cpu.sr(), 0x2315);
    assert_eq!(m.cpu.pc(), PROGRAM + 4);
    // Nothing happens while stopped, and no bus cycle is made.
    m.bus.log.clear();
    for _ in 0..5 {
        assert!(m.step() > 0, "time passes while stopped");
    }
    assert_eq!(m.cpu.state(), State::Stopped);
    assert!(m.bus.cycles().is_empty());
    // A level at or below the mask does not wake it.
    m.bus.level = 3;
    m.steps(3);
    assert_eq!(m.cpu.state(), State::Stopped);
    // A higher one does; the frame points to the instruction after STOP.
    m.bus.level = 4;
    m.step();
    assert_short_frame(&m, SSP, 28, 0x2315, PROGRAM + 4);
    assert_eq!(m.cpu.sr(), 0x2415);
}

/// STOP can load a user-mode status register; the processor then waits in
/// user state.
#[test]
fn stop_can_enter_user_state() {
    let mut m = Machine::new(&asm::stop(0x0000));
    m.step();
    assert_eq!(m.cpu.state(), State::Stopped);
    assert!(!m.cpu.is_supervisor());
    m.bus.level = 1;
    m.step();
    assert_short_frame(&m, SSP, 25, 0x0000, PROGRAM + 4);
}

/// PRM "STOP": "A trace exception occurs if instruction tracing is enabled
/// ... when the STOP instruction begins execution", so the processor does
/// not stay stopped. The status register stacked is the one STOP loaded.
#[test]
fn stop_with_trace_on_does_not_stop() {
    let mut m = Machine::new(&asm::stop(0x2700));
    m.cpu.set_sr(0xA700);
    m.step();
    assert_short_frame(&m, SSP, 9, 0x2700, PROGRAM + 4);
}

/// Reset wakes a stopped processor.
#[test]
fn reset_wakes_a_stopped_processor() {
    let mut m = Machine::new(&asm::stop(0x2000));
    m.step();
    assert_eq!(m.cpu.state(), State::Stopped);
    m.cpu.reset(&mut m.bus);
    assert_eq!(m.cpu.state(), State::Running);
    assert_eq!(m.cpu.pc(), PROGRAM);
    assert_eq!(m.cpu.sr() & 0xA700, 0x2700);
}

// ----- address and bus errors ---------------------------------------------------------------------

/// The fields of the seven-word frame of a bus or address error (UM 6.3.9.1
/// and Figure 6-7; PRM Figure B-2).
struct LongFrame {
    /// R/W: "write = 0, read = 1".
    read: bool,
    /// I/N: "instruction = 0, not = 1".
    not_instruction: bool,
    function_code: u16,
    address: u32,
    instruction: u16,
    status: u16,
    pc: u32,
}

fn long_frame(m: &Machine, sp: u32) -> LongFrame {
    let info = m.bus.word(sp);
    LongFrame {
        read: info & 0x10 != 0,
        not_instruction: info & 0x08 != 0,
        function_code: info & 0x07,
        address: m.bus.long(sp + 2),
        instruction: m.bus.word(sp + 6),
        status: m.bus.word(sp + 8),
        pc: m.bus.long(sp + 10),
    }
}

/// The stacked program counter of a group 0 exception "is advanced 2-10
/// bytes beyond the address of the first word of the instruction" (UM
/// 6.3.9.1); the manual does not say more.
#[track_caller]
fn assert_pc_near(pc: u32, instruction: u32) {
    assert!(
        (instruction + 2..=instruction + 10).contains(&pc),
        "stacked pc {pc:#X} for the instruction at {instruction:#X}"
    );
}

/// UM 6.3.10: "An address error exception occurs when the processor
/// attempts to access a word or long-word operand or an instruction at an
/// odd address." Vector 3, fourteen bytes stacked.
#[test]
fn address_error_on_an_odd_data_read() {
    for (user, function_code) in [(false, 5), (true, 1)] {
        let words = asm::move_(Sz::W, Ea::Ind(0), Ea::D(1));
        let mut m = if user {
            Machine::user(&words)
        } else {
            Machine::new(&words)
        };
        m.cpu.set_a(0, OPERAND + 1);
        m.cpu.set_d(1, 0x1111_1111);
        m.cpu.set_ccr(0x1F);
        let status = m.cpu.sr();
        m.step_logged();
        assert_eq!(m.cpu.ssp(), SSP - 14);
        assert_eq!(m.cpu.pc(), handler(3));
        assert!(m.cpu.is_supervisor());
        let frame = long_frame(&m, SSP - 14);
        assert!(frame.read);
        assert!(!frame.not_instruction);
        assert_eq!(frame.function_code, function_code, "data space");
        assert_eq!(frame.address, OPERAND + 1);
        assert_eq!(frame.instruction, words[0]);
        assert_eq!(frame.status, status);
        assert_pc_near(frame.pc, PROGRAM);
        assert_eq!(m.cpu.d(1), 0x1111_1111, "the instruction is aborted");
        // No bus cycle is made at the odd address.
        assert!(m.bus.cycles().iter().all(|c| c.1 & 1 == 0));
    }
}

#[test]
fn address_error_on_an_odd_data_write() {
    for size in [Sz::W, Sz::L] {
        let words = asm::move_(size, Ea::D(1), Ea::Ind(0));
        let mut m = Machine::user(&words);
        m.cpu.set_a(0, OPERAND + 3);
        m.bus.set_long(OPERAND, 0x5555_5555);
        m.bus.set_long(OPERAND + 4, 0x5555_5555);
        m.step();
        let frame = long_frame(&m, SSP - 14);
        assert!(!frame.read, "a write");
        assert!(!frame.not_instruction);
        assert_eq!(frame.function_code, 1);
        assert_eq!(frame.address, OPERAND + 3);
        assert_eq!(frame.instruction, words[0]);
        assert_eq!(m.cpu.pc(), handler(3));
        assert_eq!(m.bus.long(OPERAND), 0x5555_5555, "nothing is written");
        assert_eq!(m.bus.long(OPERAND + 4), 0x5555_5555);
    }
}

/// Bytes may be anywhere.
#[test]
fn no_address_error_for_bytes_at_odd_addresses() {
    let mut m = Machine::new(&program(&[
        asm::move_(Sz::B, Ea::Ind(0), Ea::D(1)),
        asm::move_(Sz::B, Ea::D(1), Ea::Disp(0, 2)),
    ]));
    m.cpu.set_a(0, OPERAND + 1);
    m.bus.set_byte(OPERAND + 1, 0x77);
    m.steps(2);
    assert_eq!(m.bus.byte(OPERAND + 3), 0x77);
    assert_eq!(m.cpu.pc(), PROGRAM + 6);
    assert_eq!(m.cpu.ssp(), SSP);
}

/// An odd program counter: the fetch of the instruction there is the
/// faulting access, in the program space.
#[test]
fn address_error_on_an_odd_program_counter() {
    type Case = (Vec<u16>, Box<dyn Fn(&mut Machine)>);
    let cases: Vec<Case> = vec![
        (asm::jmp(Ea::AbsL(0x2001)), Box::new(|_| {})),
        (asm::jsr(Ea::AbsW(0x2001)), Box::new(|_| {})),
        (asm::bcc_b(0, 0x11), Box::new(|_| {})),
        (asm::bcc_b(0, -1), Box::new(|_| {})),
        (
            asm::rts(),
            Box::new(|m| {
                m.cpu.set_a(7, SSP - 4);
                m.bus.set_long(SSP - 4, 0x2001);
            }),
        ),
        (asm::dbcc(1, 0, 0x101), Box::new(|m| m.cpu.set_d(0, 5))),
    ];
    for (words, setup) in cases {
        let mut m = Machine::new(&words);
        setup(&mut m);
        let sp = m.cpu.a(7);
        m.step_logged();
        assert_eq!(m.cpu.pc(), handler(3), "{words:04X?}");
        assert_eq!(m.cpu.state(), State::Running);
        // JSR has pushed its return address before the fetch; the frame is
        // below whatever the instruction left.
        let frame = long_frame(&m, m.cpu.ssp());
        assert!(frame.read, "{words:04X?}");
        assert!(!frame.not_instruction);
        assert_eq!(frame.function_code, 6, "supervisor program space");
        assert_eq!(frame.address & 1, 1, "{words:04X?}: {:#X}", frame.address);
        assert_eq!(frame.instruction, words[0]);
        assert_eq!(frame.status, 0x2700);
        assert!(m.cpu.ssp() == sp - 14 || m.cpu.ssp() == sp - 18 || m.cpu.ssp() == sp + 4 - 14);
        assert!(
            m.bus.cycles().iter().all(|c| c.1 & 1 == 0),
            "no cycle at an odd address"
        );
    }
}

/// On the MC68000 the displacement $FF of a branch is the 8-bit value -1
/// (the 32-bit displacement belongs to later processors): an odd target.
#[test]
fn branch_with_displacement_ff_is_an_odd_target() {
    let mut m = Machine::new(&asm::bcc_b(0, -1));
    m.step();
    let frame = long_frame(&m, SSP - 14);
    assert_eq!(frame.address, PROGRAM + 1);
    assert_eq!(m.cpu.pc(), handler(3));
}

/// UM 6.3.9: a bus error uses vector 2 and the same frame.
#[test]
fn bus_error_on_data_reads_and_writes() {
    // Nothing answers at $20000 on the test bus.
    for (words, read) in [
        (asm::move_(Sz::W, Ea::Ind(0), Ea::D(1)), true),
        (asm::move_(Sz::B, Ea::Ind(0), Ea::D(1)), true),
        (asm::move_(Sz::L, Ea::Ind(0), Ea::D(1)), true),
        (asm::tst(Sz::W, Ea::Ind(0)), true),
        (asm::move_(Sz::W, Ea::D(1), Ea::Ind(0)), false),
        (asm::move_(Sz::B, Ea::D(1), Ea::Ind(0)), false),
        (asm::move_(Sz::L, Ea::D(1), Ea::Ind(0)), false),
    ] {
        for (user, function_code) in [(false, 5), (true, 1)] {
            let mut m = if user {
                Machine::user(&words)
            } else {
                Machine::new(&words)
            };
            m.cpu.set_a(0, 0x0002_0000);
            m.cpu.set_ccr(0x0A);
            let status = m.cpu.sr();
            m.step();
            assert_eq!(m.cpu.pc(), handler(2), "{words:04X?}");
            assert_eq!(m.cpu.ssp(), SSP - 14);
            let frame = long_frame(&m, SSP - 14);
            assert_eq!(frame.read, read, "{words:04X?}");
            assert!(!frame.not_instruction);
            assert_eq!(frame.function_code, function_code);
            assert_eq!(frame.address, 0x0002_0000);
            assert_eq!(frame.instruction, words[0]);
            // A move to memory may have set the codes already; the system
            // byte must be the old one.
            assert_eq!(frame.status & 0xFF00, status & 0xFF00);
            assert_pc_near(frame.pc, PROGRAM);
            assert_eq!(m.cpu.sr() & 0xA000, 0x2000);
        }
    }
}

/// A bus error on the second word of a long: the frame names that word.
#[test]
fn bus_error_on_the_second_half_of_a_long() {
    let mut m = Machine::new(&asm::move_(Sz::L, Ea::Ind(0), Ea::D(1)));
    m.bus.faulty.push((OPERAND + 2, OPERAND + 4));
    m.cpu.set_a(0, OPERAND);
    m.step();
    let frame = long_frame(&m, SSP - 14);
    assert_eq!(frame.address, OPERAND + 2);
    assert_eq!(m.cpu.pc(), handler(2));
}

/// A bus error on an instruction fetch: program space.
#[test]
fn bus_error_on_an_instruction_fetch() {
    let mut m = Machine::user(&asm::jmp(Ea::AbsL(0x0003_0000)));
    m.step();
    let frame = long_frame(&m, SSP - 14);
    assert!(frame.read);
    assert_eq!(frame.function_code, 2, "user program space");
    assert_eq!(frame.address, 0x0003_0000);
    assert_eq!(frame.instruction, 0x4EF9);
    assert_eq!(m.cpu.pc(), handler(2));
}

/// The handler can look at the frame and return to other code with RTE
/// after dropping the four extra words.
#[test]
fn a_bus_error_handler_can_recover() {
    let mut m = Machine::new(&program(&[
        asm::tst(Sz::W, Ea::AbsL(0x0002_0000)),
        asm::nop(),
    ]));
    // ADDQ.L #8,A7 ; RTE
    m.bus.set_words(
        handler(2),
        &program(&[asm::addq(Sz::L, 8, Ea::A(7)), asm::rte()]),
    );
    m.step();
    assert_eq!(m.cpu.ssp(), SSP - 14);
    m.steps(2);
    assert_eq!(m.cpu.ssp(), SSP);
    assert_eq!(m.cpu.sr() & 0xFF00, 0x2700);
    assert_eq!(m.cpu.state(), State::Running);
}

/// UM 6.3.9.1: "If a bus error occurs during the last step of exception
/// processing, while either reading the exception vector or fetching the
/// instruction, the value of the program counter is the address of the
/// exception vector." For a group 1 exception the frame's I/N bit is set
/// ("instruction = 0, not = 1").
#[test]
fn bus_error_while_reading_a_vector() {
    let mut m = Machine::user(&asm::trap(0));
    m.bus.faulty.push((0x80, 0x84)); // vector 32
    m.step();
    assert_eq!(m.cpu.pc(), handler(2));
    // The trap's own frame, then the bus error's.
    assert_eq!(m.bus.long(SSP - 4), PROGRAM + 2);
    let frame = long_frame(&m, SSP - 6 - 14);
    assert!(frame.read);
    assert_eq!(frame.address, 0x80);
    assert_eq!(frame.function_code, 5, "vectors are supervisor data");
    assert_eq!(frame.pc, 0x80);
    assert_eq!(frame.status, 0x2000, "the trap had set S already");

    // The same for an interrupt, which is a group 1 exception: I/N is set.
    let mut m = Machine::user(&asm::nop());
    m.bus.faulty.push((0x6C, 0x70)); // vector 27
    m.bus.level = 3;
    m.step();
    let frame = long_frame(&m, SSP - 6 - 14);
    assert!(frame.not_instruction);
    assert_eq!(frame.address, 0x6C);
    assert_eq!(frame.pc, 0x6C);
    assert_eq!(m.cpu.pc(), handler(2));
}

/// An odd address in a vector: address error on the handler's fetch.
#[test]
fn address_error_on_an_odd_vector() {
    let mut m = Machine::new(&asm::illegal());
    m.bus.set_long(4 * 4, 0x0000_3001);
    m.step();
    assert_eq!(m.cpu.pc(), handler(3));
    let frame = long_frame(&m, SSP - 6 - 14);
    assert_eq!(frame.address, 0x3001);
    assert!(
        frame.not_instruction,
        "illegal instruction is a group 1 exception"
    );
    assert_eq!(frame.function_code, 6);
}

/// UM 6.3.9.1: "If a bus error occurs during the exception processing for a
/// bus error, an address error, or a reset, the processor halts and all
/// processing ceases. ... Only an external reset operation can restart a
/// halted processor."
#[test]
fn a_double_fault_halts_the_processor() {
    // The stack is where nothing answers, so stacking the frame fails.
    let mut m = Machine::new(&program(&[
        asm::tst(Sz::W, Ea::AbsL(0x0002_0000)),
        asm::nop(),
    ]));
    m.cpu.set_a(7, 0x0004_0000);
    m.step();
    assert_eq!(m.cpu.state(), State::Halted);
    let pc = m.cpu.pc();
    m.bus.log.clear();
    for _ in 0..4 {
        assert!(m.step() > 0);
    }
    assert_eq!(m.cpu.pc(), pc);
    assert!(
        m.bus.cycles().is_empty(),
        "a halted processor makes no bus cycle"
    );
    // An interrupt does not restart it.
    m.bus.level = 7;
    m.step();
    assert_eq!(m.cpu.state(), State::Halted);
    m.bus.level = 0;
    // Reset does.
    m.cpu.reset(&mut m.bus);
    assert_eq!(m.cpu.state(), State::Running);
    assert_eq!(m.cpu.pc(), PROGRAM);
    assert_eq!(m.cpu.ssp(), SSP);
}

/// An odd supervisor stack pointer: the address error's own frame cannot
/// be written either.
#[test]
fn an_address_error_with_an_odd_stack_halts() {
    let mut m = Machine::new(&asm::trap(0));
    m.cpu.set_a(7, SSP + 1);
    m.step();
    assert_eq!(m.cpu.state(), State::Halted);

    // An odd bus error vector, then the address error on top: halted.
    let mut m = Machine::new(&asm::tst(Sz::W, Ea::AbsL(0x0002_0000)));
    m.bus.set_long(2 * 4, 0x0000_3001);
    m.step();
    assert_eq!(m.cpu.state(), State::Halted);
}

/// UM 5.4.4 and 6.3.1: a fault while reading the reset vector or fetching
/// the first instruction halts the processor.
#[test]
fn a_fault_during_reset_halts() {
    let mut bus = TestBus::new();
    bus.set_long(0, SSP);
    bus.set_long(4, 0x0000_1001);
    let mut cpu = ramona_core::cpu::Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.state(), State::Halted);

    let mut bus = TestBus::new();
    bus.set_long(0, SSP);
    bus.set_long(4, 0x0005_0000);
    let mut cpu = ramona_core::cpu::Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.state(), State::Halted);

    let mut bus = TestBus::new();
    bus.faulty.push((0, 8));
    let mut cpu = ramona_core::cpu::Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.state(), State::Halted);
}

/// The exception of an instruction with an odd stack pointer in user mode:
/// user stack accesses fault as data accesses of the instruction.
#[test]
fn address_error_on_an_odd_user_stack() {
    let mut m = Machine::user(&asm::jsr(Ea::AbsL(0x2000)));
    m.cpu.set_a(7, USP + 1);
    m.step();
    assert_eq!(m.cpu.pc(), handler(3));
    let frame = long_frame(&m, SSP - 14);
    assert!(!frame.read);
    assert_eq!(frame.function_code, 1);
    assert_eq!(frame.address & 1, 1);
}
