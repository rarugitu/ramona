//! The machine's memory map, reset and overlay, the access to the 8520s and
//! to the custom chip registers, seen from programs in a test ROM.

mod common;
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::{Machine, MachineConfig, MachineError, Model};

use common::asm::{move_, reset};
use common::{Ea, Sz};
use machine_common::{
    Asm, CIAA, CIAB, CODE, CUSTOM, ROM, SLOW, STACK, TRAP, a500_with, reg, rom_of, run_to,
};

/// MOVE.W address,Dn.
fn load_w(asm: &mut Asm, address: u32, dn: u16) {
    asm.put(move_(Sz::W, Ea::AbsL(address), Ea::D(dn)));
}

/// MOVE.B address,Dn.
fn load_b(asm: &mut Asm, address: u32, dn: u16) {
    asm.put(move_(Sz::B, Ea::AbsL(address), Ea::D(dn)));
}

/// Runs the program to its end, where a halt is appended.
fn run(mut asm: Asm) -> Machine {
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 100_000);
    machine
}

#[test]
fn rom_must_be_256k_or_512k() {
    for size in [0, 1, 0x3_FFFF, 0x4_0001, 0x10_0000] {
        assert_eq!(
            Machine::new(MachineConfig::a500(), vec![0; size]).err(),
            Some(MachineError::RomSize(size))
        );
    }
    assert!(Machine::new(MachineConfig::a500(), vec![0; 0x4_0000]).is_ok());
    assert!(Machine::new(MachineConfig::a500(), vec![0; 0x8_0000]).is_ok());
}

#[test]
fn impossible_configurations_are_refused() {
    let rom = || vec![0; 0x8_0000];
    let mut config = MachineConfig::a500();
    config.chip_memory = 0x10_0000;
    assert_eq!(
        Machine::new(config, rom()).err(),
        Some(MachineError::ChipMemorySize(0x10_0000))
    );
    config = MachineConfig::a500();
    config.chip_memory = 0x6_0000;
    assert!(Machine::new(config, rom()).is_err());
    config = MachineConfig::a500();
    config.slow_memory = 0x1C_0000;
    assert_eq!(
        Machine::new(config, rom()).err(),
        Some(MachineError::SlowMemorySize(0x1C_0000))
    );
    config = MachineConfig::a500();
    config.drives = 5;
    assert_eq!(
        Machine::new(config, rom()).err(),
        Some(MachineError::DriveCount(5))
    );
    config = MachineConfig::a500();
    config.audio_rate = 0;
    assert_eq!(
        Machine::new(config, rom()).err(),
        Some(MachineError::AudioRate(0))
    );
    assert!(Machine::new(MachineConfig::a500_plus(), rom()).is_ok());
    assert_eq!(MachineConfig::default(), MachineConfig::a500());
    assert_eq!(MachineConfig::a500_plus().model, Model::A500Plus);
}

#[test]
fn power_on_loads_the_vectors_through_the_overlay() {
    let mut asm = Asm::new();
    asm.halt();
    let machine = a500_with(&asm);
    assert!(machine.overlay());
    assert_eq!(machine.cpu().pc(), CODE);
    assert_eq!(machine.cpu().ssp(), STACK);
    assert_eq!(machine.cpu().interrupt_mask(), 7);
    assert_eq!(machine.instructions(), 0);
    // The ROM is what the processor sees at address 0 and at the top.
    assert_eq!(machine.peek_word(0), Some((STACK >> 16) as u16));
    assert_eq!(machine.peek_word(ROM), Some((STACK >> 16) as u16));
    assert_eq!(machine.peek_word(6), Some(CODE as u16));
    // The power light is dim and the keyboard does not hold the reset.
    assert!(!machine.power_led());
    assert!(!machine.in_reset());
}

#[test]
fn a_256k_rom_appears_twice_at_the_top_and_runs_at_fc0000() {
    // MOVEQ #$5A,D0; BRA.S *, at $FC0400.
    let mut image = vec![0u8; 0x4_0000];
    image[0..4].copy_from_slice(&STACK.to_be_bytes());
    image[4..8].copy_from_slice(&0x00FC_0400u32.to_be_bytes());
    image[0x400..0x404].copy_from_slice(&[0x70, 0x5A, 0x60, 0xFE]);
    image[0x3_FFFE] = 0xAB;
    image[0x3_FFFF] = 0xCD;
    let mut machine = Machine::new(MachineConfig::a500(), image).unwrap();
    assert_eq!(machine.cpu().pc(), 0x00FC_0400);
    machine.step_instruction();
    assert_eq!(machine.cpu().d(0) & 0xFF, 0x5A);
    assert_eq!(machine.cpu().pc(), 0x00FC_0402);
    assert_eq!(machine.peek_word(0xF8_0400), Some(0x705A));
    assert_eq!(machine.peek_word(0xFC_0400), Some(0x705A));
    assert_eq!(machine.peek_word(0xFB_FFFE), Some(0xABCD));
    assert_eq!(machine.peek_word(0xFF_FFFE), Some(0xABCD));
    // Through the overlay as well.
    assert_eq!(machine.peek_word(0x00_0400), Some(0x705A));
    assert_eq!(machine.peek_word(0x04_0400), Some(0x705A));
}

#[test]
fn the_overlay_hides_chip_memory_until_ovl_is_low() {
    let mut asm = Asm::new();
    load_w(&mut asm, 0x000100, 0); // ROM: vector 64, high word
    asm.write_w(0x1234, 0x000100); // lost
    asm.write_b(0x03, CIAA + 0x200); // DDRA: OVL and LED are outputs
    asm.write_b(0x02, CIAA); // OVL low
    load_w(&mut asm, 0x000100, 1); // RAM, untouched
    asm.write_w(0x5678, 0x000100);
    load_w(&mut asm, 0x000100, 2);
    asm.write_b(0x03, CIAA); // OVL high again
    load_w(&mut asm, 0x000100, 3); // ROM
    asm.write_b(0x02, CIAA);
    load_w(&mut asm, 0x000100, 4); // RAM as it was left
    let machine = run(asm);
    let cpu = machine.cpu();
    assert_eq!(cpu.d(0) & 0xFFFF, TRAP >> 16);
    assert_eq!(cpu.d(1) & 0xFFFF, 0);
    assert_eq!(cpu.d(2) & 0xFFFF, 0x5678);
    assert_eq!(cpu.d(3) & 0xFFFF, TRAP >> 16);
    assert_eq!(cpu.d(4) & 0xFFFF, 0x5678);
    assert!(!machine.overlay());
    assert_eq!(&machine.chip_memory()[0x100..0x102], &[0x56, 0x78]);
}

#[test]
fn chip_and_slow_memory_end_where_they_end() {
    let mut asm = Asm::new();
    asm.write_b(0x03, CIAA + 0x200);
    asm.write_b(0x02, CIAA);
    asm.write_w(0x1111, 0x000000);
    asm.write_w(0x2222, 0x07FFFE); // the last word of 512 KB
    asm.write_w(0x3333, 0x080000); // nothing there
    asm.write_w(0x4444, 0x100000); // nothing there
    load_w(&mut asm, 0x000000, 0);
    load_w(&mut asm, 0x07FFFE, 1);
    load_w(&mut asm, 0x080000, 2);
    load_w(&mut asm, 0x100000, 3);
    asm.write_w(0x5555, SLOW);
    asm.write_w(0x6666, SLOW + 0x7_FFFE);
    asm.write_w(0x7777, SLOW + 0x8_0000); // nothing there
    load_w(&mut asm, SLOW, 4);
    load_w(&mut asm, SLOW + 0x7_FFFE, 5);
    load_w(&mut asm, SLOW + 0x8_0000, 6);
    asm.write_b(0x99, SLOW + 3);
    load_w(&mut asm, SLOW + 2, 7);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n) & 0xFFFF;
    assert_eq!(
        [d(0), d(1), d(2), d(3), d(4), d(5), d(6), d(7)],
        [0x1111, 0x2222, 0, 0, 0x5555, 0x6666, 0, 0x0099]
    );
    assert_eq!(machine.chip_memory().len(), 0x8_0000);
    assert_eq!(machine.slow_memory().len(), 0x8_0000);
    assert_eq!(&machine.slow_memory()[0..4], &[0x55, 0x55, 0x00, 0x99]);
}

#[test]
fn unmapped_areas_read_zero_and_swallow_writes() {
    let mut asm = Asm::new();
    let addresses = [
        0x20_0000u32,
        0x9F_FFFE,
        0xD8_0000,
        0xDC_0000,
        0xDF_EFFE,
        0xE0_0000,
        0xE8_0000,
        0xF0_0000,
        0xF7_FFFE,
    ];
    asm.put(common::asm::moveq(0, 7));
    for address in addresses {
        asm.write_w(0xFFFF, address);
        asm.put(move_(Sz::W, Ea::Imm(0xFFFF), Ea::D(0)));
        load_w(&mut asm, address, 0);
        asm.put(common::asm::or(Sz::W, Ea::D(0), 7));
    }
    let machine = run(asm);
    assert_eq!(machine.cpu().d(7) & 0xFFFF, 0);
    for address in addresses {
        assert_eq!(machine.peek_word(address), Some(0), "{address:#X}");
    }
}

#[test]
fn the_rom_cannot_be_written() {
    let mut asm = Asm::new();
    asm.write_w(0xDEAD, ROM + 0x1000);
    asm.write_w(0xDEAD, 0xFC_1000);
    asm.write_b(0xEE, ROM + 3);
    load_w(&mut asm, ROM + 0x1000, 0);
    load_w(&mut asm, ROM + 2, 1);
    let machine = run(asm);
    assert_eq!(machine.cpu().d(0) & 0xFFFF, 0);
    assert_eq!(machine.cpu().d(1) & 0xFFFF, STACK & 0xFFFF);
    assert_eq!(machine.rom()[0x1000], 0);
    assert_eq!(machine.rom().len(), 0x8_0000);
}

#[test]
fn cia_registers_by_byte_at_their_documented_addresses() {
    let mut asm = Asm::new();
    // CIA-A: port B all outputs, then a value, and back.
    asm.write_b(0xFF, CIAA + 0x300);
    asm.write_b(0xA5, CIAA + 0x100);
    load_b(&mut asm, CIAA + 0x100, 0);
    // CIA-B: port A all outputs, a value, and back.
    asm.write_b(0xFF, CIAB + 0x200);
    asm.write_b(0x5A, CIAB);
    load_b(&mut asm, CIAB, 1);
    // Timer A latch of CIA-A: registers 4 and 5.
    asm.write_b(0x34, CIAA + 0x400);
    asm.write_b(0x12, CIAA + 0x500);
    load_b(&mut asm, CIAA + 0x400, 2);
    load_b(&mut asm, CIAA + 0x500, 3);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n) & 0xFF;
    assert_eq!([d(0), d(1), d(2), d(3)], [0xA5, 0x5A, 0x34, 0x12]);
    assert_eq!(machine.cia_a().port_b_pins(), 0xA5);
    assert_eq!(machine.cia_b().port_a_pins(), 0x5A);
}

#[test]
fn cia_addresses_repeat_and_only_a13_a12_select() {
    let mut asm = Asm::new();
    asm.write_b(0xFF, CIAA + 0x300);
    asm.write_b(0xA5, CIAA + 0x100);
    asm.write_b(0xFF, CIAB + 0x200);
    asm.write_b(0x5A, CIAB);
    // Other addresses with A23-A21 = 101, A13 = 1, A12 = 0, register 1.
    load_b(&mut asm, 0xA0_2101, 0);
    load_b(&mut asm, 0xBF_ED01, 1); // A11-A8 = $D: register 13, not 1
    load_b(&mut asm, 0xB4_A1FF, 2);
    // CIA-B elsewhere: A13 = 0, A12 = 1, register 0.
    load_b(&mut asm, 0xA0_1000, 3);
    load_b(&mut asm, 0xBF_D0FE, 4);
    // Neither chip: A13 = A12.
    load_b(&mut asm, 0xBF_C001, 5);
    load_b(&mut asm, 0xBF_F001, 6);
    load_b(&mut asm, 0xBF_F000, 7);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n) & 0xFF;
    assert_eq!(d(0), 0xA5);
    assert_eq!(
        d(1),
        0x00,
        "the interrupt control register, nothing pending"
    );
    assert_eq!(d(2), 0xA5);
    assert_eq!(d(3), 0x5A);
    assert_eq!(d(4), 0x5A);
    assert_eq!([d(5), d(6), d(7)], [0, 0, 0]);
}

#[test]
fn cia_word_access_uses_the_half_of_the_bus_each_chip_is_on() {
    let mut asm = Asm::new();
    asm.write_b(0xFF, CIAA + 0x300); // CIA-A DDRB
    asm.write_b(0xFF, CIAB + 0x200); // CIA-B DDRA
    // A word to CIA-B's address: the high byte is CIA-B's.
    asm.write_w(0xC377, CIAB);
    // A word to CIA-A's address (even form): the low byte is CIA-A's.
    asm.write_w(0x66E1, CIAA + 0x100 - 1);
    load_w(&mut asm, CIAB, 0);
    load_w(&mut asm, CIAA + 0x100 - 1, 1);
    // A byte at the "wrong" address of each chip: the chip is selected by
    // A13 and A12 alone and takes the byte, which the processor puts on
    // both halves of the bus; a read gives the half nobody drives.
    asm.write_b(0x3C, CIAB + 1);
    load_b(&mut asm, CIAB + 1, 2);
    load_b(&mut asm, CIAB, 3);
    asm.write_b(0x81, CIAA + 0x100 - 1);
    load_b(&mut asm, CIAA + 0x100 - 1, 4);
    load_b(&mut asm, CIAA + 0x100, 5);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n) & 0xFFFF;
    assert_eq!(d(0), 0xC300);
    assert_eq!(d(1), 0x00E1);
    assert_eq!(d(2) & 0xFF, 0x00);
    assert_eq!(d(3) & 0xFF, 0x3C);
    assert_eq!(d(4) & 0xFF, 0x00);
    assert_eq!(d(5) & 0xFF, 0x81);
}

#[test]
fn custom_registers_round_trip_by_word_and_repeat_every_512_bytes() {
    let mut asm = Asm::new();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTENA, 0xC123);
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENAR), 0);
    // The same registers 512 bytes and 7 * 512 bytes up.
    asm.write_w(0x8008, CUSTOM + 0x200 + u32::from(reg::INTENA));
    load_w(&mut asm, CUSTOM + 0xE00 + u32::from(reg::INTENAR), 1);
    // DMACON reads back through DMACONR, ADKCON through ADKCONR.
    asm.custom(reg::DMACON, 0x7FFF);
    asm.custom(reg::DMACON, 0x8203);
    load_w(&mut asm, CUSTOM + u32::from(reg::DMACONR), 2);
    asm.custom(reg::ADKCON, 0x7FFF);
    asm.custom(reg::ADKCON, 0x9500);
    load_w(&mut asm, CUSTOM + u32::from(reg::ADKCONR), 3);
    // INTREQ: set and clear. The audio channels go off first: they request
    // interrupts of their own when a line begins.
    asm.custom(reg::DMACON, 0x0003);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTREQ, 0x8044);
    load_w(&mut asm, CUSTOM + u32::from(reg::INTREQR), 4);
    asm.custom(reg::INTREQ, 0x0004);
    load_w(&mut asm, CUSTOM + u32::from(reg::INTREQR), 5);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n) & 0xFFFF;
    assert_eq!(d(0), 0x4123);
    assert_eq!(d(1), 0x412B);
    assert_eq!(d(2), 0x0203);
    assert_eq!(d(3), 0x1500);
    assert_eq!(d(4), 0x0044);
    assert_eq!(d(5), 0x0040);
    assert_eq!(machine.agnus().dmacon(), 0x0200);
    assert_eq!(machine.paula().adkcon(), 0x1500);
}

#[test]
fn custom_register_byte_access() {
    let mut asm = Asm::new();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTENA, 0xC123);
    // Byte reads give the two halves of the word.
    load_b(&mut asm, CUSTOM + u32::from(reg::INTENAR), 0);
    load_b(&mut asm, CUSTOM + u32::from(reg::INTENAR) + 1, 1);
    // A byte write loads the register with the byte in both halves: $8181
    // sets bits 8, 7 and 0.
    asm.write_b(0x81, CUSTOM + u32::from(reg::INTENA));
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENAR), 2);
    // To the odd address the same: after bit 10 is set, $0101 clears bits
    // 8 and 0.
    asm.custom(reg::INTENA, 0x8400);
    asm.write_b(0x01, CUSTOM + u32::from(reg::INTENA) + 1);
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENAR), 3);
    let machine = run(asm);
    let d = |n| machine.cpu().d(n);
    assert_eq!(d(0) & 0xFF, 0x41);
    assert_eq!(d(1) & 0xFF, 0x23);
    assert_eq!(d(2) & 0xFFFF, 0x41A3);
    assert_eq!(d(3) & 0xFFFF, 0x44A2);
}

#[test]
fn reading_a_write_only_register_loads_it_with_the_bus_value() {
    let mut asm = Asm::new();
    asm.custom(reg::INTENA, 0x7FFF);
    // Leave $8005 on the data bus of the chips: a write to COLOR00.
    asm.custom(reg::COLOR00, 0x8005);
    // Read INTENA, which is write-only.
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENA), 0);
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENAR), 1);
    // A register that does not exist reads the bus as well: INTENAR's value
    // is the last word on it.
    load_w(&mut asm, CUSTOM + 0x1FE, 2);
    let machine = run(asm);
    assert_eq!(machine.cpu().d(0) & 0xFFFF, 0x8005);
    assert_eq!(machine.cpu().d(1) & 0xFFFF, 0x0005);
    assert_eq!(machine.cpu().d(2) & 0xFFFF, 0x0005);
}

#[test]
fn the_reset_instruction_resets_the_chips_and_goes_on() {
    let mut asm = Asm::new();
    asm.write_b(0x03, CIAA + 0x200);
    asm.write_b(0x00, CIAA); // overlay off, light bright
    asm.write_w(0xBEEF, SLOW);
    asm.custom(reg::INTENA, 0xC008);
    asm.custom(reg::DMACON, 0x8200);
    asm.write_b(0x55, CIAB + 0x400); // timer A latch of CIA-B
    let before = asm.here();
    asm.put(reset());
    let after = asm.here();
    load_w(&mut asm, CUSTOM + u32::from(reg::INTENAR), 0);
    load_w(&mut asm, CUSTOM + u32::from(reg::DMACONR), 1);
    load_b(&mut asm, CIAA + 0x200, 2);
    load_w(&mut asm, SLOW, 3);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, before, 1000);
    assert!(!machine.overlay());
    assert!(machine.power_led());
    assert_eq!(machine.paula().interrupts().intena(), 0x4008);
    let clocks = machine.step_instruction();
    assert_eq!(clocks, 132, "RESET takes 132 clock periods in ROM");
    assert_eq!(machine.cpu().pc(), after);
    assert!(machine.overlay(), "the reset turns the overlay on");
    assert!(!machine.power_led());
    run_to(&mut machine, end, 1000);
    let d = |n| machine.cpu().d(n) & 0xFFFF;
    assert_eq!(d(0), 0);
    assert_eq!(d(1), 0);
    assert_eq!(d(2) & 0xFF, 0);
    assert_eq!(d(3), 0xBEEF, "memory is not reset");
}

#[test]
fn machine_reset_restarts_the_processor_and_keeps_memory() {
    let mut asm = Asm::new();
    asm.boot();
    asm.write_w(0xCAFE, 0x1000);
    asm.write_w(0xF00D, SLOW + 0x100);
    asm.custom(reg::INTENA, 0xC008);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 10_000);
    assert!(!machine.overlay());
    let clock = machine.clock();
    machine.reset();
    assert!(machine.overlay());
    assert_eq!(machine.cpu().pc(), CODE);
    assert_eq!(machine.cpu().ssp(), STACK);
    assert_eq!(machine.paula().interrupts().intena(), 0);
    assert_eq!(&machine.chip_memory()[0x1000..0x1002], &[0xCA, 0xFE]);
    assert_eq!(&machine.slow_memory()[0x100..0x102], &[0xF0, 0x0D]);
    assert!(machine.clock() > clock, "time goes on");
    // The copied vector table is still in Chip memory.
    assert_eq!(&machine.chip_memory()[4..8], &CODE.to_be_bytes());
    run_to(&mut machine, end, 10_000);
}

#[test]
fn power_on_clears_memory_and_keeps_the_disks() {
    let mut asm = Asm::new();
    asm.boot();
    asm.write_w(0xCAFE, 0x1000);
    asm.write_w(0xF00D, SLOW + 0x100);
    let end = asm.here();
    asm.halt();
    let rom = rom_of(&asm);
    let mut machine = machine_common::a500(rom.clone());
    assert!(
        machine
            .insert_disk(0, Disk::unformatted())
            .unwrap()
            .is_none()
    );
    run_to(&mut machine, end, 10_000);
    machine.power_on();
    assert_eq!(
        machine.clock(),
        Machine::new(MachineConfig::a500(), rom.clone())
            .unwrap()
            .clock()
    );
    assert_eq!(&machine.chip_memory()[0x1000..0x1002], &[0, 0]);
    assert_eq!(&machine.slow_memory()[0x100..0x102], &[0, 0]);
    assert!(machine.disk(0).is_some());
    assert_eq!(machine.cpu().pc(), CODE);
    // Apart from the disk it is a new machine.
    let mut fresh = machine_common::a500(rom);
    fresh.insert_disk(0, Disk::unformatted()).unwrap();
    assert!(machine == fresh);
}

#[test]
fn an_a500_plus_has_a_megabyte_of_chip_memory_and_an_ecs_denise() {
    let mut asm = Asm::new();
    asm.write_b(0x03, CIAA + 0x200);
    asm.write_b(0x02, CIAA);
    asm.write_w(0x1357, 0x0F_FFFE);
    load_w(&mut asm, 0x0F_FFFE, 0);
    asm.write_w(0x2468, 0x10_0000);
    load_w(&mut asm, 0x10_0000, 1);
    // DENISEID, $07C: $FFFC on the enhanced chip (HRM Appendix C).
    load_w(&mut asm, CUSTOM + 0x07C, 2);
    // No slow memory.
    asm.write_w(0x9999, SLOW);
    load_w(&mut asm, SLOW, 3);
    let end = asm.here();
    asm.halt();
    // The stack is in slow memory in the common ROM; this program uses none.
    let mut machine = Machine::new(MachineConfig::a500_plus(), rom_of(&asm)).unwrap();
    run_to(&mut machine, end, 1000);
    let d = |n| machine.cpu().d(n) & 0xFFFF;
    assert_eq!(d(0), 0x1357);
    assert_eq!(d(1), 0);
    assert_eq!(d(2) & 0xFF, 0xFC);
    assert_eq!(d(3), 0);
    assert_eq!(machine.chip_memory().len(), 0x10_0000);
    assert!(machine.slow_memory().is_empty());
}

#[test]
fn a_program_that_keeps_resetting_cannot_hang_run_frame() {
    // RESET; BRA back. Every RESET puts the beam back to line 0, so no
    // field ever ends.
    let mut asm = Asm::new();
    let top = asm.here();
    asm.put(reset());
    asm.branch(machine_common::cc::T, top);
    let mut machine = a500_with(&asm);
    let start = machine.clock();
    assert!(!machine.run_frame());
    let limit = ramona_core::machine::RUN_FRAME_LIMIT_CLOCKS;
    let elapsed = machine.clock() - start;
    assert!(elapsed >= limit && elapsed < limit + 200, "{elapsed}");
    assert_eq!(machine.frames(), 0);
    assert_eq!(machine.beam().0, 0);
    // A normal program ends its fields.
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    assert!(machine.run_frame());
    assert_eq!(machine.frames(), 1);
}
