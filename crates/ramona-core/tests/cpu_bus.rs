//! The bus as the processor uses it: one call for each bus cycle, long
//! words as two word cycles, function codes, the 24-bit address bus, the
//! prefetch, and the order of the cycles of some instructions.
//!
//! The manuals fix which cycles an instruction makes (the (r/w) figures of
//! the timing tables, checked in `cpu_timing.rs`) and, for the prefetch,
//! the rules of DS 7.1.2. They do not give the order of the cycles inside
//! most instructions. Where a test here checks such an order, it pins down
//! this implementation's documented choice and says so.

mod common;

use common::*;
use ramona_core::bus::{Bus, FunctionCode};
use ramona_core::cpu::Cpu;

fn run(words: &[u16], user: bool, setup: impl FnOnce(&mut Machine)) -> Machine {
    let mut m = if user {
        Machine::user(words)
    } else {
        Machine::new(words)
    };
    setup(&mut m);
    m.step_logged();
    m
}

/// The cycles as (kind, address, function code, byte?).
fn accesses(m: &Machine) -> Vec<(char, u32, FunctionCode, bool)> {
    m.bus
        .log
        .iter()
        .filter_map(|a| match *a {
            Access::Read {
                address, fc, byte, ..
            } => Some(('r', address, fc, byte)),
            Access::Write {
                address, fc, byte, ..
            } => Some(('w', address, fc, byte)),
            _ => None,
        })
        .collect()
}

use FunctionCode::{SupervisorData, SupervisorProgram, UserData, UserProgram};

/// UM Table 6-1 (the table is garbled in the OCR text; the values follow
/// from its readable rows and from the text of UM 6.1 on the FC2 line
/// showing the supervisor state): FC2-FC0 = 001 user data, 010 user
/// program, 101 supervisor data, 110 supervisor program, 111 CPU space
/// (interrupt acknowledge).
#[test]
fn function_code_values() {
    assert_eq!(UserData.bits(), 0b001);
    assert_eq!(UserProgram.bits(), 0b010);
    assert_eq!(SupervisorData.bits(), 0b101);
    assert_eq!(SupervisorProgram.bits(), 0b110);
    assert_eq!(FunctionCode::CpuSpace.bits(), 0b111);
    assert!(SupervisorData.is_supervisor() && !UserData.is_supervisor());
    assert!(UserProgram.is_program() && !UserData.is_program());
}

/// Instruction words come from the program space and operands from the
/// data space of the current privilege state. A long word is two word
/// cycles, the high-order word first (PRM 1.7.2 for where the words are; the
/// order of the two cycles is this implementation's choice).
#[test]
fn operand_and_instruction_cycles_carry_their_function_codes() {
    let words = asm::move_(Sz::L, Ea::Ind(0), Ea::Ind(1));
    for (user, data, code) in [
        (false, SupervisorData, SupervisorProgram),
        (true, UserData, UserProgram),
    ] {
        let m = run(&words, user, |m| {
            m.cpu.set_a(0, OPERAND);
            m.cpu.set_a(1, OPERAND + 0x20);
        });
        assert_eq!(
            accesses(&m),
            vec![
                ('r', OPERAND, data, false),
                ('r', OPERAND + 2, data, false),
                ('w', OPERAND + 0x20, data, false),
                ('w', OPERAND + 0x22, data, false),
                ('r', PROGRAM + 4, code, false),
            ]
        );
    }
}

/// A byte operand is one byte cycle at its own address.
#[test]
fn byte_operands_use_byte_cycles() {
    let m = run(&asm::move_(Sz::B, Ea::Ind(0), Ea::Ind(1)), true, |m| {
        m.cpu.set_a(0, OPERAND + 1);
        m.cpu.set_a(1, OPERAND + 0x21);
    });
    assert_eq!(
        accesses(&m),
        vec![
            ('r', OPERAND + 1, UserData, true),
            ('w', OPERAND + 0x21, UserData, true),
            ('r', PROGRAM + 4, UserProgram, false),
        ]
    );
}

/// Operands addressed relative to the program counter are read from the
/// program space (UM 6.1: the function codes "classify" references as
/// program or data; a PC-relative operand is in the program), and so are
/// immediate operands, which are instruction words.
#[test]
fn program_counter_relative_operands_are_program_references() {
    let m = run(&asm::move_(Sz::W, Ea::PcDisp(0x10), Ea::D(0)), true, |_| {});
    assert_eq!(
        accesses(&m),
        vec![
            ('r', PROGRAM + 4, UserProgram, false),
            ('r', PROGRAM + 2 + 0x10, UserProgram, false),
            ('r', PROGRAM + 6, UserProgram, false),
        ]
    );
    let m = run(
        &asm::move_(Sz::B, Ea::PcIdx(Xn::Dw(1), 4), Ea::D(0)),
        false,
        |m| {
            m.cpu.set_d(1, 1);
        },
    );
    assert_eq!(
        accesses(&m)[1],
        ('r', PROGRAM + 2 + 4 + 1, SupervisorProgram, true)
    );
}

/// DS 7.1.2: the processor is always one word ahead. "When execution of an
/// instruction begins, the operation word and the word following have
/// already been fetched"; each extension word used is replaced by a fetch,
/// and the last fetch of an instruction is the word after the next
/// operation word.
#[test]
fn prefetch_is_two_words_ahead() {
    // MOVE.W #$1234,$6100.W ; NOP ; NOP: three words, three fetches, at
    // PROGRAM + 4, + 6, + 8; the words at PROGRAM and PROGRAM + 2 were
    // fetched before.
    let words = program(&[
        asm::move_(Sz::W, Ea::Imm(0x1234), Ea::AbsW(OPERAND as u16)),
        asm::nop(),
        asm::moveq(1, 0),
    ]);
    let mut m = Machine::new(&words);
    assert_eq!(m.cpu.prefetch(), [words[0], words[1]]);
    m.step_logged();
    let fetches: Vec<u32> = accesses(&m)
        .iter()
        .filter(|a| a.2.is_program())
        .map(|a| a.1)
        .collect();
    assert_eq!(fetches, vec![PROGRAM + 4, PROGRAM + 6, PROGRAM + 8]);
    assert_eq!(m.cpu.prefetch(), [0x4E71, 0x7001]);
    assert_eq!(m.cpu.pc(), PROGRAM + 6);
}

/// The consequence that programs can see: an instruction that overwrites
/// the word after itself is too late, the old word runs. (DS 7.1.2: "as
/// each additional word of the instruction is used internally, a fetch is
/// made to the instruction stream to replace it", so the word after a
/// two-word instruction is fetched when its immediate word is used, before
/// the operand is written.)
#[test]
fn self_modifying_code_sees_the_prefetch() {
    // MOVE.W #$7007,(A0) with A0 at the next instruction: MOVEQ #1,D0
    // still runs.
    let words = program(&[
        asm::move_(Sz::W, Ea::Imm(0x7007), Ea::Ind(0)),
        asm::moveq(1, 0),
        asm::moveq(2, 1),
    ]);
    let mut m = Machine::new(&words);
    m.cpu.set_a(0, PROGRAM + 4);
    m.steps(2);
    assert_eq!(m.cpu.d(0), 1, "the word already fetched is used");
    assert_eq!(m.bus.word(PROGRAM + 4), 0x7007);

    // With A0 one instruction further on, the new word is the one fetched:
    // in this implementation the last fetch of an instruction comes after
    // its operand cycles. The manuals do not give that order; the test pins
    // the choice down.
    let mut m = Machine::new(&words);
    m.cpu.set_a(0, PROGRAM + 6);
    m.steps(3);
    assert_eq!(m.cpu.d(0), 7, "MOVEQ #7,D0 was stored in time");
    assert_eq!(m.cpu.d(1), 0, "MOVEQ #2,D1 was replaced");
}

/// Only 24 address lines exist: the top byte of an address never reaches
/// the bus. (The test bus refuses wider addresses.)
#[test]
fn the_address_bus_is_24_bits_wide() {
    let mut m = Machine::new(&asm::move_(Sz::W, Ea::Ind(0), Ea::D(0)));
    m.bus.set_word(OPERAND, 0xBEEF);
    m.cpu.set_a(0, 0x1200_0000 | OPERAND);
    m.step_logged();
    assert_eq!(m.cpu.d(0) & 0xFFFF, 0xBEEF);
    assert_eq!(accesses(&m)[0], ('r', OPERAND, SupervisorData, false));
    assert_eq!(
        m.cpu.a(0),
        0x1200_0000 | OPERAND,
        "the register keeps all 32 bits"
    );

    // The program counter too.
    let mut m = Machine::new(&asm::jmp(Ea::AbsL(0xFF00_2000)));
    m.bus.set_words(0x2000, &asm::moveq(9, 0));
    m.steps(2);
    assert_eq!(m.cpu.d(0), 9);
    assert_eq!(m.cpu.pc(), 0xFF00_2002);
}

/// Stack use goes through the data space of the current state; exception
/// stacking and vectors through the supervisor data space whatever the
/// state was (UM 6.2.1: "All exception vectors reside in the supervisor
/// data space, except for the reset vector, which is in the supervisor
/// program space").
#[test]
fn stack_and_vector_cycles() {
    let m = run(&asm::pea(Ea::AbsW(0x1234)), true, |_| {});
    let writes: Vec<_> = accesses(&m).into_iter().filter(|a| a.0 == 'w').collect();
    assert_eq!(
        writes,
        vec![
            ('w', USP - 4, UserData, false),
            ('w', USP - 2, UserData, false)
        ]
    );

    // TRAP #0 from user state. The order of the three frame writes is this
    // implementation's choice (program counter, then status register).
    let m = run(&asm::trap(0), true, |_| {});
    assert_eq!(
        accesses(&m),
        vec![
            ('w', SSP - 4, SupervisorData, false),
            ('w', SSP - 2, SupervisorData, false),
            ('w', SSP - 6, SupervisorData, false),
            ('r', 0x80, SupervisorData, false),
            ('r', 0x82, SupervisorData, false),
            ('r', handler(32), SupervisorProgram, false),
            ('r', handler(32) + 2, SupervisorProgram, false),
        ]
    );
}

/// The reset vector is read from the supervisor program space.
#[test]
fn the_reset_vector_is_a_program_reference() {
    let mut m = Machine::new(&asm::nop());
    m.bus.log.clear();
    m.cpu.reset(&mut m.bus);
    assert!(accesses(&m).iter().all(|a| a.2 == SupervisorProgram));
    assert_eq!(
        accesses(&m).iter().map(|a| a.1).collect::<Vec<_>>(),
        [0, 2, 4, 6, PROGRAM, PROGRAM + 2]
    );
}

/// Instructions that read, change and write an operand make the read
/// cycle first; CLR and Scc read too (the tables give them a read cycle:
/// CLR memory is "8(1/1)+" like NEG). TAS is a read and a write of the same
/// byte with nothing between them. (On the real bus TAS is one indivisible
/// read-modify-write cycle, UM 5.1.3; here it is the two calls.)
#[test]
fn read_modify_write_instructions() {
    for words in [
        asm::clr(Sz::W, Ea::Ind(0)),
        asm::neg(Sz::W, Ea::Ind(0)),
        asm::addq(Sz::W, 1, Ea::Ind(0)),
        asm::shift_mem(asm::LS, true, Ea::Ind(0)),
        asm::add_to(Sz::W, 1, Ea::Ind(0)),
    ] {
        let m = run(&words, false, |m| m.cpu.set_a(0, OPERAND));
        assert_eq!(
            accesses(&m),
            vec![
                ('r', OPERAND, SupervisorData, false),
                ('w', OPERAND, SupervisorData, false),
                ('r', PROGRAM + 4, SupervisorProgram, false),
            ],
            "{words:04X?}"
        );
    }
    for words in [
        asm::tas(Ea::Ind(0)),
        asm::scc(0, Ea::Ind(0)),
        asm::bit_dynamic(asm::BSET, 1, Ea::Ind(0)),
    ] {
        let m = run(&words, false, |m| m.cpu.set_a(0, OPERAND + 1));
        assert_eq!(
            accesses(&m)[..2],
            [
                ('r', OPERAND + 1, SupervisorData, true),
                ('w', OPERAND + 1, SupervisorData, true)
            ],
            "{words:04X?}"
        );
    }
}

/// Instructions that only test their operand write nothing.
#[test]
fn compare_and_test_instructions_do_not_write() {
    for words in [
        asm::tst(Sz::L, Ea::Ind(0)),
        asm::cmpi(Sz::L, 5, Ea::Ind(0)),
        asm::cmp(Sz::L, Ea::Ind(0), 1),
        asm::cmpa(Sz::L, Ea::Ind(0), 1),
        asm::bit_dynamic(asm::BTST, 1, Ea::Ind(0)),
        asm::bit_static(asm::BTST, 1, Ea::Ind(0)),
        asm::chk(Ea::Ind(0), 1),
        asm::cmpm(Sz::L, 0, 2),
    ] {
        let m = run(&words, false, |m| {
            m.cpu.set_a(0, OPERAND);
            m.cpu.set_a(2, OPERAND + 0x20);
            m.cpu.set_d(1, 0);
        });
        assert_eq!(m.bus.writes(), 0, "{words:04X?}");
    }
}

/// MOVEP makes byte cycles at every other address, the high-order byte
/// first (PRM "MOVEP").
#[test]
fn movep_cycles() {
    let m = run(&asm::movep(Sz::L, true, 0, 1, 1), false, |m| {
        m.cpu.set_a(1, OPERAND);
        m.cpu.set_d(0, 0x1122_3344);
    });
    let writes: Vec<(char, u32, u16)> = m.bus.cycles().into_iter().filter(|c| c.0 == 'w').collect();
    assert_eq!(
        writes,
        vec![
            ('w', OPERAND + 1, 0x11),
            ('w', OPERAND + 3, 0x22),
            ('w', OPERAND + 5, 0x33),
            ('w', OPERAND + 7, 0x44),
        ]
    );
}

/// The interrupt acknowledge cycle is its own call, made once, with the
/// level being acknowledged, before the frame is written.
#[test]
fn interrupt_acknowledge_comes_before_the_frame() {
    let m = run(&asm::nop(), true, |m| m.bus.level = 6);
    assert_eq!(m.bus.log[0], Access::Acknowledge(6));
    let count = m
        .bus
        .log
        .iter()
        .filter(|a| matches!(a, Access::Acknowledge(_)))
        .count();
    assert_eq!(count, 1);
}

/// MOVEM from memory makes one read more than it has registers (the
/// tables: "(3+n/0)" for (An), of which one is the mask's replacement and
/// one the next fetch). The manuals do not say what is read; this
/// implementation reads the word after the last one moved, and nothing
/// depends on its value. The test pins that choice down.
#[test]
fn movem_from_memory_reads_one_word_more() {
    let m = run(
        &asm::movem_to_registers(Sz::W, Ea::Ind(0), 0x0003),
        false,
        |m| {
            m.cpu.set_a(0, OPERAND);
        },
    );
    let data: Vec<u32> = accesses(&m)
        .iter()
        .filter(|a| !a.2.is_program())
        .map(|a| a.1)
        .collect();
    assert_eq!(data, vec![OPERAND, OPERAND + 2, OPERAND + 4]);

    // The extra read cannot cause a bus error.
    let mut m = Machine::new(&asm::movem_to_registers(Sz::W, Ea::Ind(0), 0x0003));
    m.cpu.set_a(0, RAM_SIZE - 4);
    m.step();
    assert_eq!(m.cpu.pc(), PROGRAM + 4, "no exception");
    assert_eq!(m.cpu.ssp(), SSP);
}

/// The processor works through a `dyn Bus` as well as a concrete one, and
/// its state is plain data that can be copied and compared.
#[test]
fn the_processor_is_plain_data_and_takes_a_dyn_bus() {
    let mut m = Machine::new(&program(&[asm::moveq(1, 0), asm::moveq(2, 0)]));
    let snapshot: Cpu = m.cpu.clone();
    {
        let bus: &mut dyn Bus = &mut m.bus;
        m.cpu.step(bus);
    }
    assert_ne!(m.cpu, snapshot);
    // Running the copy on the same memory gives the same state.
    let mut copy = snapshot;
    copy.step(&mut m.bus);
    assert_eq!(copy, m.cpu);
}

/// Two processors on two buses with the same program stay identical: there
/// is no hidden shared state.
#[test]
fn two_processors_do_not_share_state() {
    let words = program(&[
        asm::moveq(100, 0),
        asm::addq(Sz::L, 1, Ea::D(1)),
        asm::dbcc(1, 0, -4),
        asm::trap(3),
    ]);
    let mut a = Machine::new(&words);
    let mut b = Machine::new(&words);
    let mut total = 0;
    for _ in 0..150 {
        total += a.step();
    }
    let mut other = 0;
    for _ in 0..150 {
        other += b.step();
    }
    assert_eq!(a.cpu, b.cpu);
    assert_eq!(total, other);
    assert_eq!(a.bus.ram, b.bus.ram);
}
