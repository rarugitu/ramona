//! First checks: reset, a few instructions, the prefetch.

mod common;

use common::*;
use ramona_core::bus::FunctionCode;
use ramona_core::cpu::{Cpu, State};

#[test]
fn a_new_processor_is_halted_until_reset() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    assert_eq!(cpu.state(), State::Halted);
    assert_eq!(cpu.step(&mut bus), 2);
    assert!(
        bus.cycles().is_empty(),
        "a halted processor makes no bus cycle"
    );
}

/// UM 6.3.1 and 5.5: SSP from vector 0, PC from vector 1, both read in the
/// supervisor program space; supervisor state, no trace, mask 7. DS Table
/// 7-16: 40(6/0).
#[test]
fn reset_loads_ssp_and_pc_and_fetches_two_words() {
    let mut bus = TestBus::new();
    bus.set_long(0, 0x0000_8000);
    bus.set_long(4, 0x0000_1000);
    bus.set_words(0x1000, &[0x4E71, 0x4E72]);
    let mut cpu = Cpu::new();
    cpu.set_d(3, 0x1234_5678);
    let clocks = cpu.reset(&mut bus);
    assert_eq!(clocks, 40);
    assert_eq!((bus.reads(), bus.writes()), (6, 0));
    assert_eq!(cpu.state(), State::Running);
    assert_eq!(cpu.ssp(), 0x8000);
    assert_eq!(cpu.a(7), 0x8000);
    assert_eq!(cpu.pc(), 0x1000);
    assert_eq!(cpu.sr() & 0xFF00, 0x2700);
    assert_eq!(cpu.prefetch(), [0x4E71, 0x4E72]);
    assert_eq!(cpu.d(3), 0x1234_5678, "no other register is affected");
    let expected: Vec<(char, u32, u16)> = vec![
        ('r', 0, 0x0000),
        ('r', 2, 0x8000),
        ('r', 4, 0x0000),
        ('r', 6, 0x1000),
        ('r', 0x1000, 0x4E71),
        ('r', 0x1002, 0x4E72),
    ];
    assert_eq!(bus.cycles(), expected);
    for access in &bus.log {
        if let Access::Read { fc, .. } = access {
            assert_eq!(*fc, FunctionCode::SupervisorProgram);
        }
    }
}

#[test]
fn nop_fetches_one_word_ahead() {
    let mut m = Machine::new(&program(&[asm::nop(), asm::nop(), asm::nop()]));
    assert_eq!(m.step(), 4);
    assert_eq!(m.cpu.pc(), PROGRAM + 2);
    // The word two beyond the new program counter is the one fetched.
    assert_eq!(m.bus.cycles(), vec![('r', PROGRAM + 4, 0x4E71)]);
}

#[test]
fn moveq_and_add() {
    let mut m = Machine::new(&program(&[
        asm::moveq(5, 0),
        asm::moveq(-3, 1),
        asm::add(Sz::L, Ea::D(0), 1),
    ]));
    m.steps(3);
    assert_eq!(m.cpu.d(0), 5);
    assert_eq!(m.cpu.d(1), 2);
    assert_eq!(m.flags(), "XC");
    assert_eq!(m.cpu.pc(), PROGRAM + 6);
}

/// The register accessors: A7 is the stack pointer of the current state,
/// and the other one stays reachable under its own name.
#[test]
fn stack_pointer_accessors_follow_the_supervisor_bit() {
    let mut m = Machine::new(&asm::nop());
    assert!(m.cpu.is_supervisor());
    assert_eq!((m.cpu.a(7), m.cpu.ssp(), m.cpu.usp()), (SSP, SSP, USP));
    m.cpu.set_usp(0x1234);
    assert_eq!((m.cpu.a(7), m.cpu.usp()), (SSP, 0x1234));
    m.cpu.set_ssp(0x5678);
    assert_eq!(m.cpu.a(7), 0x5678);

    m.cpu.set_sr(0x0000);
    assert!(!m.cpu.is_supervisor());
    assert_eq!(
        (m.cpu.a(7), m.cpu.ssp(), m.cpu.usp()),
        (0x1234, 0x5678, 0x1234)
    );
    m.cpu.set_a(7, 0x9ABC);
    assert_eq!((m.cpu.usp(), m.cpu.ssp()), (0x9ABC, 0x5678));
    m.cpu.set_ssp(0x4444);
    assert_eq!((m.cpu.a(7), m.cpu.ssp()), (0x9ABC, 0x4444));

    m.cpu.set_sr(0x2000);
    assert_eq!((m.cpu.a(7), m.cpu.usp()), (0x4444, 0x9ABC));
}

/// The status register has ten bits on the MC68000 (PRM Figure 1-8): T, S,
/// I2-I0 and X, N, Z, V, C. The others cannot be set.
#[test]
fn status_register_accessors_keep_to_the_implemented_bits() {
    let mut m = Machine::new(&asm::nop());
    m.cpu.set_sr(0xFFFF);
    assert_eq!(m.cpu.sr(), 0xA71F);
    assert_eq!(m.cpu.interrupt_mask(), 7);
    assert_eq!(m.cpu.ccr(), 0x1F);
    m.cpu.set_ccr(0xE5);
    assert_eq!(m.cpu.sr(), 0xA705, "set_ccr leaves the system byte alone");
    m.cpu.set_sr(0x2300);
    assert_eq!(m.cpu.interrupt_mask(), 3);
    assert_eq!(m.cpu.ccr(), 0);
}

/// Data and address registers hold what was put in them.
#[test]
fn register_accessors() {
    let mut m = Machine::new(&asm::nop());
    for index in 0..8 {
        m.cpu.set_d(index, 0xD000_0000 + index as u32);
    }
    for index in 0..7 {
        m.cpu.set_a(index, 0xA000_0000 + index as u32);
    }
    for index in 0..8 {
        assert_eq!(m.cpu.d(index), 0xD000_0000 + index as u32);
    }
    for index in 0..7 {
        assert_eq!(m.cpu.a(index), 0xA000_0000 + index as u32);
    }
}
