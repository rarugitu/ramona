//! What a system ROM relies on when it starts the machine, probed by small
//! programs of our own.
//!
//! No system ROM is used, described or imitated here. The list below is
//! made from the prose of the allowed sources: it says what the hardware
//! answers to the kinds of questions that start-up software asks, and each
//! test is a program written for this file that asks one of them. Where a
//! source describes what the system software does (the boot from a disk,
//! the keyboard handler), only that description is used.
//!
//! Short names of the sources:
//!
//! - **HRM**: Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd
//!   edition.
//! - **UM** / **PRM**: Motorola, "M68000 8-/16-/32-Bit Microprocessors
//!   User's Manual" and "M68000 Family Programmer's Reference Manual".
//! - **RKM-D**: Commodore-Amiga, "Amiga ROM Kernel Reference Manual:
//!   Devices", 3rd edition.
//! - **Intern**: "Amiga Intern" (Abacus, 1992), hardware chapters, prose
//!   only.
//! - **Drives**: "Amiga Disk Drives Inside and Out" (Abacus, 1988), prose
//!   only.
//!
//! # The behaviours, and the test of each
//!
//! ## Reset and memory
//!
//! 1. **The ROM answers at address 0 after power-on, and the processor
//!    starts from its first eight bytes.** "An additional copy of the
//!    system ROM responds starting at memory location $00000000 ... The
//!    Amiga System ROM contains an ID code as the first word ... The second
//!    word of the ROM contains a JMP instruction ($4ef9). The next two
//!    words are used as the initial program counter" (HRM chapter 7, "Reset
//!    and Early Startup Operation"). So the initial stack pointer is the ID
//!    word and the JMP operation word, an odd number: the program must give
//!    itself a stack before it uses one, and the machine must not mind.
//!    Test: `the_rom_starts_with_an_id_word_a_jmp_and_the_start_address`.
//! 2. **The OVL bit of CIA-A takes the copy away.** "The system RAM that
//!    would normally be located at this address is not available ...
//!    Software must assume that memory is not available. The OVL bit in one
//!    of the 8520 Chips disables the overlay" (same section); the bit is
//!    PA0 of CIA-A, and the port is an input with a pull-up after a reset
//!    (HRM Appendix F, "CIAA Address Map", "RES - reset input").
//!    Test: `the_overlay_goes_with_the_ovl_bit_and_comes_back_with_it`.
//! 3. **The RESET instruction brings the copy back under a running
//!    program.** "All memory and AUTOCONFIG cards disappear, and the ROM
//!    image appears at location $00000000. The difference is that the CPU
//!    continues execution with the next instruction"; the manual's reboot
//!    routine relies on the instruction after RESET having been fetched
//!    before ("CPU Prefetch executes this") (same section).
//!    Test: `reset_in_chip_memory_is_followed_by_the_prefetched_instruction`.
//! 4. **Chip memory is where the memory map has it and nowhere else.**
//!    512 KB at address 0 (256 KB or 1 MB on other configurations), and
//!    nothing behind it (HRM Appendix D; chapter 1, "Amiga Memory System").
//!    A sizing loop that writes a pattern at rising addresses, reads it
//!    back and looks whether address 0 changed with it finds the size
//!    fitted. UNDOCUMENTED: the manual says nothing of repetitions of Chip
//!    memory in the address space; the machine has none.
//!    Test: `a_sizing_loop_finds_the_chip_memory_that_is_fitted`.
//! 5. **Slow memory is at $C00000 and is not the custom chips.** "an
//!    additional 512K of internal slow memory ... located at ($00C0 0000)"
//!    (HRM chapter 1); the chip registers are the block $DFF000-$DFFFFF
//!    (Appendix D). A write to `$C0009A` is a write to memory, or to
//!    nothing if no memory is fitted, and never reaches INTENA.
//!    Test: `a_sizing_loop_finds_slow_memory_and_does_not_reach_the_chips`.
//! 6. **An address that nothing answers ends its bus cycle like any
//!    other.** On the expansion bus, "If a Zorro II slave does nothing,
//!    this /DTACK will be driven by the bus controller with no wait states,
//!    making the bus essentially a 4-cycle synchronous bus" (HRM Appendix
//!    K, "Data Transfer Acknowledge"). The manual does not say what such a
//!    read returns. For the configuration area `$E80000` the documented
//!    register meanings (Appendix K, "Register Bit Assignments") are these:
//!    register 00 is not inverted and its bits 7-6 are the board type,
//!    `11` Zorro II, `10` Zorro III, `00` and `01` "Reserved"; all other
//!    read registers are "physically complemented", and the reserved ones
//!    "must be 0". UNDOCUMENTED: how software tells that no board is there.
//!    The machine reads 0 from an address without a device, which by those
//!    tables is a reserved board type and reserved registers that are not
//!    0: nothing that could be taken for a board.
//!    Test: `the_configuration_area_without_a_board_reads_as_no_board`.
//! 7. **The ROM can be read like memory, by long words, through its whole
//!    area.** The documented check of loaded code is a "longword checksum
//!    (with carry wraparound)" (RKM-D, "Amiga BootStrap", for boot blocks).
//!    UNDOCUMENTED here: that the system ROM checks itself in this way, and
//!    with which result. The test only runs such a loop over the ROM area.
//!    Test: `a_checksum_loop_over_the_rom_area_gives_the_sum_of_the_image`.
//!
//! ## The processor
//!
//! 8. **Illegal and unimplemented instructions, privilege violations,
//!    address errors, traps and a division by zero reach their vectors and
//!    can be returned from** (UM 6.3.5 to 6.3.10; vector numbers in UM
//!    Table 6-2). An instruction of a later processor, like MOVEC, is an
//!    illegal instruction on the MC68000 (PRM, MOVEC: "MC68010, MC68020
//!    ..."), which is how software can tell the processors apart.
//!    Test: `exceptions_reach_their_vectors_and_return`.
//! 9. **A double fault halts the processor**: "If a bus error occurs
//!    during the exception processing for a bus error, an address error, or
//!    a reset, the processor halts" (UM 6.3.9.1), and the same for an
//!    address error (UM 6.3.10). With the odd stack pointer of item 1 any
//!    exception does that. The machine goes on producing fields.
//!    Test: `an_exception_with_an_odd_stack_pointer_halts_the_processor`.
//! 10. **STOP waits for an interrupt** (PRM, STOP), the idle state of a
//!     system that has nothing to do.
//!     Test: `stop_sleeps_until_the_vertical_blank`.
//!
//! ## The custom chips
//!
//! 11. **VPOSR tells the chip and the television standard.** Bits 14-8:
//!     "10 for NTSC Agnus, 00 for PAL Agnus" (HRM Appendix C, "Determining
//!     Chip Revisions"); a PAL field has 312 lines, an NTSC field 262 (HRM
//!     chapter 2, "Vertical Beam Position"), which software can see in
//!     VPOSR/VHPOSR.
//!     Test: `vposr_tells_pal_from_ntsc_and_the_beam_counts_the_lines`.
//! 12. **DMACON, INTENA, INTREQ and ADKCON are set and cleared through
//!     bit 15**, and read back at DMACONR, INTENAR, INTREQR, ADKCONR (HRM
//!     chapter 7, "Setting and Clearing Bits"; Appendix A). Writing `$7FFF`
//!     clears a register, which is how a program brings the chips to a
//!     known state.
//!     Test: `the_control_registers_are_cleared_and_set_through_bit_15`.
//! 13. **The serial port is idle with an empty transmitter**: TBE and TSRE
//!     read 1, RBF and OVRUN 0 (HRM Appendix A, SERDATR).
//!     Test: `the_serial_port_is_idle_after_a_reset`.
//! 14. **A character written to SERDAT is sent at the rate of SERPER, and
//!     TBE asks for the next one at level 1.** "If the SERPER divisor is
//!     set to the number N, then N+1 color clocks occur ... between
//!     transmissions of output bits"; the transmit buffer "is moved into a
//!     serial shift register for output transmission whenever it is empty.
//!     This sets the interrupt request TBE"; the word is sent "until all 1
//!     bits have been shifted out" (HRM chapter 8, "Serial Interface";
//!     Appendix A, SERDAT). System software can send its messages that way
//!     with nothing connected.
//!     Test: `a_character_leaves_the_serial_port_and_tbe_interrupts`.
//! 15. **The Copper is started by loading COP1LC and strobing COPJMP1,
//!     which a read does as well as a write** (HRM chapter 2, "Starting the
//!     Copper After Reset": the manual's own sequence reads COPJMP1), and
//!     **a low-resolution display of two bit-planes** shows the colours of
//!     COLOR00 to COLOR03 inside the display window (HRM chapter 3).
//!     Test: `a_two_plane_picture_with_a_copper_list_is_on_the_screen`.
//! 16. **The blitter fills and copies while the processor goes on;
//!     BBUSY tells when it is done, and BLIT interrupts at level 3.**
//!     "When the BLTSIZE register is written the blit is started ... A
//!     blitter done flag, also called the blitter busy flag, is provided
//!     as DMAF_BLTDONE in DMACONR. This flag is set when a blit is in
//!     progress"; "The blitter also has an interrupt flag that is set
//!     whenever a blit finishes" (HRM chapter 6, "Blitter Done Flag",
//!     "Interrupt Flag"). A system draws its first screen with it.
//!     Test: `the_blitter_draws_and_says_when_it_is_done`.
//!
//! ## The 8520s
//!
//! 17. **After a reset the ports are inputs and read high, the control
//!     registers are 0 and the timer latches all ones** (HRM Appendix F,
//!     "RES - reset input"). Port A of CIA-A then reads `$FF`: overlay on,
//!     light dim, no drive answering, no button pressed.
//!     Test: `the_8520s_are_in_their_reset_state`.
//! 18. **A timer counts E clocks, one tenth of the processor clock**:
//!     ".715909 Mhz for NTSC or .709379 Mhz for PAL" (HRM Appendix F,
//!     "Clock Input"); in one-shot mode it stops at the underflow, sets its
//!     bit in the ICR, and "a write to timer-high ... will transfer the
//!     timer latch to the counter and initiate counting regardless of the
//!     start bit" (Appendix F, "One-shot/continuous"). The manual sends
//!     software to these timers for its delays ("Loops that decrement a
//!     counter to provide delay are not acceptable", chapter 8, Table 8-5).
//!     Timed against the beam: a raster line is 227 colour clocks, 45.4 E
//!     clocks.
//!     Test: `a_one_shot_timer_takes_its_count_of_e_clocks_on_the_beam`.
//! 19. **CIA-A interrupts at level 2 and CIA-B at level 6**, through PORTS
//!     and EXTER of INTREQ (HRM chapter 7, "Interrupts"; Appendix F), with
//!     the autovectors 26 and 30 (UM 5.1.4). Reading the ICR takes the
//!     request back.
//!     Test: `timers_of_both_8520s_interrupt_at_levels_2_and_6`.
//! 20. **The event counters**: CIA-A counts fields ("50/60 Hz event
//!     counter"), CIA-B counts lines ("Horizontal sync event counter")
//!     (HRM Appendix F, "Port Signal Assignments"); a read of the high byte
//!     latches all three until the low byte is read (Appendix F, "Time of
//!     Day Clock"). Software can find the field rate from the two.
//!     Test: `the_event_counters_count_fields_and_lines_and_latch`.
//! 21. **The power light**: PA1 of CIA-A, "led light (0=bright)" (HRM
//!     Appendix F). The reset sets the port registers to zero, so the
//!     light comes on, and the overlay goes, as soon as the two pins are
//!     made outputs. Test: `the_power_light_is_bit_1_of_cia_a_port_a`.
//!
//! ## The keyboard
//!
//! 22. **A key code arrives in the serial register of CIA-A with a level
//!     2 interrupt, and the keyboard waits for the handshake.** The system
//!     reads the serial data register, inverts and rotates the byte,
//!     outputs the handshake pulse and processes the code (Intern, "Data
//!     transfer from the keyboard"); the handshake is the SP line low for
//!     at least 85 microseconds (HRM Appendix G). After power-on the
//!     keyboard first finds its synchronisation "by slowly clocking out 1
//!     bits ... until it receives a handshake pulse", which gives the
//!     computer "a garbage character" that looks like a key release; then
//!     it sends `$FD` and `$FE` around the keys that are held (HRM
//!     Appendix G, "Power-Up Sequence"). The handler here makes the pulse
//!     with the serial port in output mode and times it with a one-shot
//!     timer of CIA-B, as item 18 asks.
//!     Test: `a_handler_takes_key_codes_and_acknowledges_them`.
//!
//! ## The controller ports
//!
//! 23. **The buttons**: left button and fire on PA6 and PA7 of CIA-A, 0
//!     when pressed; the right button on pin 9, a pot pin, read in POTGOR
//!     after POTGO has made the pin an output at 1 (HRM chapter 8, "Mouse
//!     Buttons", "Digital Input/Output on the Controller Port").
//!     Test: `the_buttons_read_low_when_pressed`.
//!
//! ## The disk drive
//!
//! 24. **Drive identification.** With its motor off, a drive answers each
//!     selection with one bit of a 32-bit word on RDY, most significant bit
//!     first, low for 1: "The transition from motor on to motor off
//!     reinitializes the serial shift register ... SELxB* is driven
//!     active, read serial input data on RDY* (pin 1), and drive SELxB*
//!     inactive. Repeat this loop a total of 32 times"; "$0000 0000 - no
//!     drive present. $FFFF FFFF - Amiga standard 3.25 diskette" (HRM
//!     Appendix E, "External Disk Connector Identification Mode"; Intern,
//!     in its section on the disk drive connection, describes the same).
//!     UNDOCUMENTED: what the internal drive answers; the machine lets it
//!     answer like an external standard drive.
//!     Test: `the_drives_identify_themselves_on_the_ready_line`.
//! 25. **The status lines of a drive, all active low** (HRM chapter 8,
//!     Table 8-5): CHNG "goes low whenever a disk is removed. It remains
//!     low until a disk is inserted AND a step pulse is received"; TK0 is
//!     low over cylinder 0; WPRO is low for a write-protected disk; RDY
//!     goes low when the motor has its speed, for which software waits "one
//!     half second (500ms), or for the DSKRDY* line to go low". The motor
//!     line is taken over when the drive is selected.
//!     Test: `the_status_lines_follow_the_disk_the_head_and_the_motor`.
//! 26. **Reading the boot blocks.** The documented way to read: disk DMA
//!     on in DMACON, DSKLEN `$4000`, the length with DMAEN written twice,
//!     DSKSYNC `$4489` with WORDSYNC so that "DMA will start with the
//!     following word", the DSKBLK interrupt at level 1 when the length
//!     has counted down (HRM chapter 8, "Disk DMA Channel Control", "Disk
//!     Interrupts"). The boot blocks are the
//!     first two sectors: they "start with the three characters 'DOS' and
//!     pass the longword checksum (with carry wraparound)" (RKM-D, "Amiga
//!     BootStrap"; Drives 6.2: identification, checksum, pointer to the
//!     root block, then the program). The MFM is decoded by the test, from
//!     Chip memory.
//!     Test: `the_boot_blocks_of_a_disk_are_read_by_dma`.
//!
//! # Not in the sources
//!
//! The sources at hand do not describe the start-up of the system ROM
//! itself: not the order of its checks, not how it sizes memory, not the
//! screen colours it shows while it checks, and not how its "insert disk"
//! picture is drawn. Nothing about those is asserted here.

mod common;
mod machine_common;

use ramona_core::agnus::VideoStandard;
use ramona_core::cpu::State;
use ramona_core::floppy::Disk;
use ramona_core::machine::{Machine, MachineConfig};
use ramona_disk::amigados::BootBlock;
use ramona_disk::mfm::{MfmTrack, decode_track};

use common::asm::{
    BTST, add, adda, addq, andi, bit_static, cmp, cmpa, cmpi, divu, illegal, jmp, lea, move_,
    move_to_sr, move_to_usp, moveq, nop, ori, reset, rte, stop, subq, trap,
};
use common::{Ea, Sz};
use machine_common::{
    Asm, CIAA, CIAB, CODE, CUSTOM, ROM, SLOW, STACK, a500, a500_with, cc, pixel, poke_words, reg,
    rgb, rom_image, run_to,
};

// ----- Helpers -----

/// Where the programs leave their results: long words in slow memory.
const RESULT: u32 = SLOW + 0x2000;

/// The address of result number `n`.
const fn result(n: u32) -> u32 {
    RESULT + 4 * n
}

/// Result number `n`, read by the host.
fn result_of(machine: &Machine, n: u32) -> u32 {
    let at = (result(n) - SLOW) as usize;
    u32::from_be_bytes(machine.slow_memory()[at..at + 4].try_into().unwrap())
}

/// A register of CIA-A or CIA-B.
const fn cia(base: u32, register: u32) -> u32 {
    base + 0x100 * register
}

/// The address of a custom chip register.
const fn custom(offset: u16) -> u32 {
    CUSTOM + offset as u32
}

/// Runs fields until the program is at `end`, a loop it stays in; at most
/// `frames` fields.
fn run_until(machine: &mut Machine, end: u32, frames: u32) {
    for _ in 0..frames {
        if machine.cpu().pc() == end {
            return;
        }
        machine.run_frame();
    }
    assert_eq!(machine.cpu().pc(), end, "the program has not finished");
}

/// MOVE.L #value,Dn.
fn load(asm: &mut Asm, value: u32, dn: u16) {
    asm.put(move_(Sz::L, Ea::Imm(value), Ea::D(dn)));
}

/// Appends a delay of `e_clocks` cycles of the E clock, made with timer B
/// of CIA-B in one-shot mode as HRM Appendix F describes it: the latch is
/// written, the high byte last, which starts the timer; the program then
/// reads the ICR until the timer B bit shows. Uses D7.
fn timer_delay(asm: &mut Asm, e_clocks: u16) {
    asm.write_b(0x08, cia(CIAB, 0xF)); // one-shot, stopped
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0xD)), Ea::D(7))); // clear the ICR
    asm.write_b(e_clocks as u8, cia(CIAB, 6));
    asm.write_b((e_clocks >> 8) as u8, cia(CIAB, 7));
    let wait = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0xD)), Ea::D(7)));
    asm.put(bit_static(BTST, 1, Ea::D(7)));
    asm.branch(cc::EQ, wait);
}

/// E clocks in a millisecond on a PAL machine, rounded up (HRM Appendix F:
/// .709379 MHz).
const E_PER_MS: u16 = 710;

// ----- 1 to 7: reset and memory -----

#[test]
fn the_rom_starts_with_an_id_word_a_jmp_and_the_start_address() {
    // A 256 KB image laid out as the manual describes the system ROM: an
    // ID word (a number of our own), the operation word of JMP, and the
    // address the JMP goes to, which is also the initial program counter.
    const BASE: u32 = 0xFC_0000;
    const ENTRY: u32 = BASE + 0x100;
    const ID: u16 = 0x1234;
    let counter = result(0);
    let mut asm = Asm::at(ENTRY);
    // No stack yet: the stack pointer is $12344EF9.
    asm.put(lea(Ea::AbsL(STACK), 7));
    asm.put(addq(Sz::L, 1, Ea::AbsL(counter)));
    asm.put(cmpi(Sz::L, 2, Ea::AbsL(counter)));
    let done = asm.branch_forward(cc::EQ);
    // The second word of the ROM is an instruction: jumping to it starts
    // the program again.
    asm.put(jmp(Ea::AbsL(BASE + 2)));
    asm.land(done);
    // The stack works.
    asm.put(move_(Sz::L, Ea::Imm(0xCAFE_F00D), Ea::Dec(7)));
    asm.put(move_(Sz::L, Ea::Inc(7), Ea::AbsL(result(1))));
    let end = asm.here();
    asm.halt();

    let mut image = vec![0u8; 0x4_0000];
    image[0..2].copy_from_slice(&ID.to_be_bytes());
    image[2..4].copy_from_slice(&0x4EF9u16.to_be_bytes());
    image[4..8].copy_from_slice(&ENTRY.to_be_bytes());
    for (index, word) in asm.words().iter().enumerate() {
        let at = (ENTRY - BASE) as usize + 2 * index;
        image[at..at + 2].copy_from_slice(&word.to_be_bytes());
    }
    let mut machine = a500(image);
    assert_eq!(machine.cpu().state(), State::Running);
    assert_eq!(machine.cpu().ssp(), 0x1234_4EF9, "the ID word and the JMP");
    assert_eq!(machine.cpu().pc(), ENTRY);
    assert!(machine.overlay());
    // The same eight bytes are at address 0 and at the top of memory.
    assert_eq!(machine.peek_word(0), Some(ID));
    assert_eq!(machine.peek_word(2), Some(0x4EF9));
    assert_eq!(machine.peek_word(BASE + 2), Some(0x4EF9));
    assert_eq!(machine.peek_word(0xF8_0002), Some(0x4EF9));
    run_to(&mut machine, end, 100);
    assert_eq!(result_of(&machine, 0), 2);
    assert_eq!(result_of(&machine, 1), 0xCAFE_F00D);
    assert_eq!(machine.cpu().state(), State::Running);
}

#[test]
fn the_overlay_goes_with_the_ovl_bit_and_comes_back_with_it() {
    let mut asm = Asm::new();
    // Under the overlay address 0 is the ROM, and a write is lost.
    asm.write_l(0x1111_2222, 0);
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(0))));
    // PA0 and PA1 outputs, OVL low.
    asm.write_b(0x03, cia(CIAA, 2));
    asm.write_b(0x02, cia(CIAA, 0));
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(1))));
    asm.write_l(0x3333_4444, 0);
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(2))));
    // OVL high again: the ROM is back, and the memory keeps its content
    // underneath.
    asm.write_b(0x03, cia(CIAA, 0));
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(3))));
    asm.write_b(0x02, cia(CIAA, 0));
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(4))));
    // The port as an input again: the pull-up takes the line high.
    asm.write_b(0x00, cia(CIAA, 2));
    asm.put(move_(Sz::L, Ea::AbsL(0), Ea::AbsL(result(5))));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 100);
    let r = |n| result_of(&machine, n);
    assert_eq!(r(0), STACK, "the first long word of the ROM");
    assert_eq!(r(1), 0, "Chip memory, never written");
    assert_eq!(r(2), 0x3333_4444);
    assert_eq!(r(3), STACK);
    assert_eq!(r(4), 0x3333_4444);
    assert_eq!(r(5), STACK);
    assert!(machine.overlay());
}

#[test]
fn reset_in_chip_memory_is_followed_by_the_prefetched_instruction() {
    // RESET and JMP (A0) in one long word of Chip memory, as the manual's
    // reboot routine has them. The RESET puts the ROM over the routine;
    // the JMP has been fetched before and is executed.
    const ROUTINE: u32 = 0x1000;
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0xC008);
    asm.write_w(reset()[0], ROUTINE);
    asm.write_w(jmp(Ea::Ind(0))[0], ROUTINE + 2);
    let target = asm.here() + 6 + 6; // after the LEA and the JMP below
    asm.put(lea(Ea::AbsL(target), 0));
    asm.put(jmp(Ea::AbsL(ROUTINE)));
    assert_eq!(asm.here(), target);
    asm.put(move_(Sz::L, Ea::AbsL(ROUTINE), Ea::AbsL(result(0))));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(custom(reg::INTENAR)),
        Ea::AbsL(result(1) + 2),
    ));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, ROUTINE, 2000);
    assert!(!machine.overlay());
    machine.step_instruction();
    assert!(machine.overlay(), "RESET brings the ROM image back");
    assert_eq!(machine.cpu().pc(), ROUTINE + 2);
    machine.step_instruction();
    assert_eq!(machine.cpu().pc(), target, "the JMP was executed");
    run_to(&mut machine, end, 100);
    // What is at the routine's address now is the ROM, not the routine.
    let rom_there = u32::from_be_bytes(
        machine.rom()[ROUTINE as usize..ROUTINE as usize + 4]
            .try_into()
            .unwrap(),
    );
    assert_eq!(result_of(&machine, 0), rom_there);
    assert_eq!(result_of(&machine, 1), 0, "the chips were reset");
    // The routine is still in Chip memory, under the ROM.
    assert_eq!(machine_common::peek_chip(&machine, ROUTINE), 0x4E70);
}

/// Appends a sizing loop: from `first` on, in steps of `step`, up to but
/// not including `last`, it writes a pattern to the address, reads it
/// back, and checks that the long word at `anchor` has kept its own value
/// (so that the address is not a second view of the memory at `anchor`).
/// The first address that fails is left in A0.
fn sizing_loop(asm: &mut Asm, anchor: u32, first: u32, step: u32, last: u32) {
    const PATTERN: u32 = 0xF2D4_B698;
    asm.write_l(0x0F1E_2D3C, anchor);
    asm.put(lea(Ea::AbsL(first), 0));
    let top = asm.here();
    asm.put(cmpa(Sz::L, Ea::Imm(last), 0));
    let out_1 = asm.branch_forward(cc::CC);
    asm.put(move_(Sz::L, Ea::Imm(PATTERN), Ea::Ind(0)));
    asm.put(cmpi(Sz::L, PATTERN, Ea::Ind(0)));
    let out_2 = asm.branch_forward(cc::NE);
    asm.put(cmpi(Sz::L, 0x0F1E_2D3C, Ea::AbsL(anchor)));
    let out_3 = asm.branch_forward(cc::NE);
    // The complement as well: a bus that keeps the last value would have
    // answered with the pattern.
    asm.put(move_(Sz::L, Ea::Imm(!PATTERN), Ea::Ind(0)));
    asm.put(cmpi(Sz::L, !PATTERN, Ea::Ind(0)));
    let out_4 = asm.branch_forward(cc::NE);
    asm.put(adda(Sz::L, Ea::Imm(step), 0));
    asm.branch(cc::T, top);
    for fixup in [out_1, out_2, out_3, out_4] {
        asm.land(fixup);
    }
}

#[test]
fn a_sizing_loop_finds_the_chip_memory_that_is_fitted() {
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    for (config, size) in [
        (MachineConfig::a500(), 0x8_0000u32),
        (small, 0x4_0000),
        (MachineConfig::a500_plus(), 0x10_0000),
    ] {
        let mut asm = Asm::new();
        // The stack of the test ROMs is in slow memory, which the A500
        // Plus preset does not have: this program uses none.
        asm.write_b(0x03, cia(CIAA, 2));
        asm.write_b(0x02, cia(CIAA, 0));
        sizing_loop(&mut asm, 0, 0x4_0000, 0x4_0000, 0x20_0000);
        let end = asm.here();
        asm.halt();
        let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
        run_to(&mut machine, end, 1000);
        assert_eq!(machine.cpu().a(0), size, "{config:?}");
        assert_eq!(machine.chip_memory().len(), size as usize);
    }
}

#[test]
fn a_sizing_loop_finds_slow_memory_and_does_not_reach_the_chips() {
    let mut none = MachineConfig::a500();
    none.slow_memory = 0;
    let mut large = MachineConfig::a500();
    large.slow_memory = 0x18_0000;
    for (config, size) in [
        (MachineConfig::a500(), 0x8_0000u32),
        (none, 0),
        (large, 0x18_0000),
    ] {
        let mut asm = Asm::new();
        asm.write_b(0x03, cia(CIAA, 2));
        asm.write_b(0x02, cia(CIAA, 0));
        asm.custom(reg::INTENA, 0x7FFF);
        // Where INTENA and DMACON would be if the chips answered here.
        asm.write_w(0xFFFF, SLOW + 0x09A);
        asm.write_w(0xFFFF, SLOW + 0x096);
        asm.put(move_(Sz::W, Ea::AbsL(custom(reg::INTENAR)), Ea::D(0)));
        asm.put(move_(Sz::W, Ea::AbsL(custom(reg::DMACONR)), Ea::D(1)));
        // Chip memory holds the anchor: it is there in every
        // configuration.
        sizing_loop(&mut asm, 0x100, SLOW, 0x4_0000, 0xDC_0000);
        let end = asm.here();
        asm.halt();
        let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
        run_to(&mut machine, end, 1000);
        assert_eq!(machine.cpu().a(0), SLOW + size, "{config:?}");
        assert_eq!(machine.cpu().d(0) & 0xFFFF, 0, "INTENAR");
        assert_eq!(machine.cpu().d(1) & 0x07FF, 0, "DMACONR");
    }
}

#[test]
fn the_configuration_area_without_a_board_reads_as_no_board() {
    let mut asm = Asm::new();
    // Register 00 (type) and its second nybble at 02; register 04
    // (product), complemented; registers 10 and 14 (manufacturer).
    for (n, offset) in [0x00u32, 0x02, 0x04, 0x06, 0x10, 0x14]
        .into_iter()
        .enumerate()
    {
        asm.put(moveq(-1, 0));
        asm.put(move_(Sz::B, Ea::AbsL(0xE8_0000 + offset), Ea::D(0)));
        asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n as u32))));
    }
    // A write to the base address register (48) changes nothing.
    asm.write_b(0x20, 0xE8_0048);
    asm.put(moveq(-1, 0));
    asm.put(move_(Sz::W, Ea::AbsL(0xE8_0000), Ea::D(0)));
    asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(6))));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    let before = machine.clock();
    run_to(&mut machine, end, 100);
    for n in 0..6 {
        let byte = result_of(&machine, n) & 0xFF;
        assert_eq!(result_of(&machine, n) >> 8, 0xFF_FFFF, "a byte was read");
        assert_eq!(byte, 0, "nothing drives the bus");
    }
    // Appendix K: bits 7-6 of register 00 are 11 for a Zorro II board and
    // 10 for a Zorro III board. What is read is neither.
    let kind = result_of(&machine, 0) >> 6 & 3;
    assert!(kind != 0b11 && kind != 0b10);
    assert_eq!(result_of(&machine, 6) & 0xFFFF, 0);
    // No cycle was stretched: nothing but ROM, slow memory and unanswered
    // addresses was touched, so the time is a whole number of clock pairs
    // and the machine never waited for an answer that does not come.
    assert!(machine.clock() - before < 2_000);
    assert_eq!(machine.cpu().state(), State::Running);
}

#[test]
fn a_checksum_loop_over_the_rom_area_gives_the_sum_of_the_image() {
    // Sum of all long words of the ROM area with the carry added back in.
    let mut asm = Asm::new();
    asm.put(lea(Ea::AbsL(ROM), 0));
    asm.put(moveq(0, 0));
    asm.put(moveq(0, 2));
    load(&mut asm, 0x2_0000, 1);
    let top = asm.here();
    asm.put(add(Sz::L, Ea::Inc(0), 0));
    let no_carry = asm.branch_forward(cc::CC);
    asm.put(addq(Sz::L, 1, Ea::D(0)));
    asm.land(no_carry);
    asm.put(subq(Sz::L, 1, Ea::D(1)));
    asm.branch(cc::NE, top);
    let end = asm.here();
    asm.halt();
    let mut image = rom_image(CODE, &[], &[&asm]);
    // Something in the rest of the image, so that carries happen.
    for (index, byte) in image.iter_mut().enumerate().skip(0x1_0000) {
        *byte = (index as u32).wrapping_mul(2_654_435_761).to_be_bytes()[0];
    }
    let mut expected = 0u32;
    for long in image.as_chunks::<4>().0 {
        let (sum, carry) = expected.overflowing_add(u32::from_be_bytes(*long));
        expected = sum.wrapping_add(u32::from(carry));
    }
    let mut machine = a500(image);
    run_until(&mut machine, end, 100);
    assert_eq!(machine.cpu().d(0), expected);
    assert_eq!(machine.cpu().a(0), 0x100_0000, "the end of the ROM area");
}

// ----- 8 to 10: the processor -----

#[test]
fn exceptions_reach_their_vectors_and_return() {
    // One counter per vector number, and a common shape of the handlers.
    let counter = |vector: u32| result(vector);
    let mut asm = Asm::new();
    asm.boot();
    // Illegal instruction, two words long with the NOP behind it.
    asm.put(illegal());
    asm.put(nop());
    // MOVEC D0,VBR, an instruction of the MC68010: two words.
    asm.put(vec![0x4E7B, 0x0801]);
    // Unimplemented instructions: lines 1010 and 1111.
    asm.put(vec![0xA000]);
    asm.put(nop());
    asm.put(vec![0xF000]);
    asm.put(nop());
    // TRAP #5 and a division by zero: the handler returns behind them.
    asm.put(trap(5));
    asm.put(moveq(0, 1));
    asm.put(moveq(100, 0));
    asm.put(divu(Ea::D(1), 0));
    // An address error: a word read at an odd address.
    asm.put(move_(Sz::W, Ea::AbsL(SLOW + 0x101), Ea::D(0)));
    let after_address_error = asm.here();
    // A privilege violation: user mode, then MOVE to SR.
    asm.put(lea(Ea::AbsL(SLOW + 0x8000), 0));
    asm.put(move_to_usp(0));
    asm.put(move_to_sr(Ea::Imm(0x0000)));
    asm.put(move_to_sr(Ea::Imm(0x2700)));
    asm.put(common::asm::move_from_sr(Ea::AbsL(result(100) + 2)));
    let end = asm.here();
    asm.halt();

    // Group 1 handlers for instructions that are not executed: the stacked
    // program counter is that of the instruction; the handler steps over
    // its two words.
    let mut vectors = Vec::new();
    for vector in [4u32, 10, 11] {
        vectors.push((vector as usize, asm.here()));
        asm.put(addq(Sz::L, 1, Ea::AbsL(counter(vector))));
        asm.put(addq(Sz::L, 4, Ea::Disp(7, 2)));
        asm.put(rte());
    }
    // Traps: the stacked program counter is the next instruction.
    for vector in [5u32, 32 + 5] {
        vectors.push((vector as usize, asm.here()));
        asm.put(addq(Sz::L, 1, Ea::AbsL(counter(vector))));
        asm.put(rte());
    }
    // Address error: the frame has four more words in front (UM Figure
    // 6-7). The handler notes the access address, drops them and returns
    // behind the instruction.
    vectors.push((3, asm.here()));
    asm.put(addq(Sz::L, 1, Ea::AbsL(counter(3))));
    asm.put(move_(Sz::L, Ea::Disp(7, 2), Ea::AbsL(result(101))));
    asm.put(addq(Sz::L, 8, Ea::A(7)));
    asm.put(move_(Sz::L, Ea::Imm(after_address_error), Ea::Disp(7, 2)));
    asm.put(rte());
    // Privilege violation: the stacked program counter is the instruction;
    // the handler gives the program the supervisor state and lets it try
    // again.
    vectors.push((8, asm.here()));
    asm.put(addq(Sz::L, 1, Ea::AbsL(counter(8))));
    asm.put(move_(Sz::W, Ea::Ind(7), Ea::AbsL(result(102) + 2)));
    asm.put(ori(Sz::W, 0x2000, Ea::Ind(7)));
    asm.put(rte());

    let mut machine = a500(rom_image(CODE, &vectors, &[&asm]));
    run_to(&mut machine, end, 5000);
    let r = |n| result_of(&machine, n);
    assert_eq!(r(4), 2, "ILLEGAL and MOVEC");
    assert_eq!(r(10), 1, "line 1010");
    assert_eq!(r(11), 1, "line 1111");
    assert_eq!(r(32 + 5), 1, "TRAP #5");
    assert_eq!(r(5), 1, "zero divide");
    assert_eq!(r(3), 1, "address error");
    assert_eq!(r(101), SLOW + 0x101, "the access address in the frame");
    assert_eq!(r(8), 1, "privilege violation");
    assert_eq!(r(102) & 0x2000, 0, "it happened in the user state");
    assert_eq!(r(100) & 0xFFFF, 0x2700, "the MOVE to SR was done at last");
    assert_eq!(machine.cpu().ssp(), STACK, "every frame was taken off");
    assert_eq!(machine.cpu().state(), State::Running);
}

#[test]
fn an_exception_with_an_odd_stack_pointer_halts_the_processor() {
    let mut asm = Asm::new();
    asm.put(lea(Ea::AbsL(STACK + 1), 7));
    asm.put(illegal());
    let mut machine = a500_with(&asm);
    for _ in 0..10 {
        machine.step_instruction();
    }
    assert_eq!(machine.cpu().state(), State::Halted);
    // Time goes on and fields are made.
    let frames = machine.frames();
    for _ in 0..3 {
        assert!(machine.run_frame());
    }
    assert_eq!(machine.frames(), frames + 3);
    // Only a reset starts the processor again.
    machine.reset();
    assert_eq!(machine.cpu().state(), State::Running);
    assert_eq!(machine.cpu().pc(), CODE);
}

#[test]
fn stop_sleeps_until_the_vertical_blank() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC020);
    let top = asm.here();
    asm.put(stop(0x2000));
    asm.put(addq(Sz::L, 1, Ea::AbsL(result(1))));
    asm.branch(cc::T, top);
    let handler = asm.here();
    asm.put(addq(Sz::L, 1, Ea::AbsL(result(0))));
    asm.custom(reg::INTREQ, 0x0020);
    asm.put(rte());
    let mut machine = a500(rom_image(CODE, &[(24 + 3, handler)], &[&asm]));
    for _ in 0..20 {
        machine.run_frame();
    }
    machine.run_clocks(2000);
    // One interrupt and one turn of the main loop per field, and in
    // between the processor is stopped.
    assert_eq!(result_of(&machine, 0), 20);
    assert_eq!(result_of(&machine, 1), 20);
    assert_eq!(machine.cpu().state(), State::Stopped);
    // About 30 instructions per field, not thousands.
    assert!(machine.instructions() < 20 * 100_000);
}

// ----- 11 to 16: the custom chips -----

#[test]
fn the_processor_starts_in_the_middle_of_a_line() {
    // After power-on and after a reset, and never near a change of line,
    // where the two halves of a long word read from VPOSR and VHPOSR can
    // belong to two lines.
    let mut asm = Asm::new();
    asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(0)));
    let end = asm.here();
    asm.halt();
    let mut machine = Machine::new(MachineConfig::a500(), machine_common::rom_of(&asm)).unwrap();
    for start in ["power-on", "reset", "power switch"] {
        run_until(&mut machine, end, 1);
        let beam = machine.cpu().d(0);
        assert_eq!(beam >> 8, 0, "{start}: line");
        assert!((100..170).contains(&(beam & 0xFF)), "{start}: {beam:X}");
        machine.run_frame();
        match start {
            "power-on" => machine.reset(),
            _ => machine.power_on(),
        }
    }
}

#[test]
fn a_long_word_read_of_the_beam_can_straddle_two_lines() {
    // "The address pairs VPOSR,VHPOSR ... can be read from and written to as
    // long words" (HRM chapter 7), and the MC68000 reads a long word as two
    // words (UM section 5). So V8 can be of line 255 and the rest of line
    // 256. The program puts the beam into line 255, in each round a little
    // nearer to the end of the line, and reads the position once.
    let (mut before, mut mixed, mut after) = (0, 0, 0);
    for h in 0x80..0xE0u16 {
        let mut asm = Asm::new();
        asm.custom(reg::VHPOSW, 0xFF00 | h);
        asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(0)));
        let end = asm.here();
        asm.halt();
        let mut machine =
            Machine::new(MachineConfig::a500(), machine_common::rom_of(&asm)).unwrap();
        run_until(&mut machine, end, 1);
        match machine.cpu().d(0) >> 8 & 0x1FF {
            255 => before += 1,
            0 => mixed += 1,
            256 => after += 1,
            line => panic!("line {line} from {h:X}"),
        }
    }
    // It takes a read in just the wrong colour clocks.
    assert!((1..=4).contains(&mixed), "{before} {mixed} {after}");
    assert!(before > 0 && after > 0, "{before} {mixed} {after}");
}

#[test]
fn vposr_tells_pal_from_ntsc_and_the_beam_counts_the_lines() {
    for (standard, id, lines) in [
        (VideoStandard::Pal, 0x00u32, 312u32),
        (VideoStandard::Ntsc, 0x10, 262),
    ] {
        let mut asm = Asm::new();
        asm.put(move_(Sz::W, Ea::AbsL(custom(reg::VPOSR)), Ea::D(0)));
        // The highest line number seen in some fields: VPOSR and VHPOSR
        // read as one long word, bits 16 to 8 the line.
        asm.put(moveq(0, 2));
        load(&mut asm, 40_000, 3);
        let top = asm.here();
        asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(1)));
        asm.put(andi(Sz::L, 0x0001_FF00, Ea::D(1)));
        asm.put(cmp(Sz::L, Ea::D(2), 1));
        let lower = asm.branch_forward(cc::LS);
        asm.put(move_(Sz::L, Ea::D(1), Ea::D(2)));
        asm.land(lower);
        asm.put(subq(Sz::L, 1, Ea::D(3)));
        asm.branch(cc::NE, top);
        let end = asm.here();
        asm.halt();
        let mut config = MachineConfig::a500();
        config.video = standard;
        let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
        run_until(&mut machine, end, 100);
        let vposr = machine.cpu().d(0) & 0xFFFF;
        assert_eq!(vposr >> 8 & 0x7F, id, "{standard:?}");
        assert_eq!(machine.cpu().d(2) >> 8, lines - 1, "{standard:?}");
        assert!(machine.frames() >= 3);
    }
}

#[test]
fn the_control_registers_are_cleared_and_set_through_bit_15() {
    // (write register, read register, bits that exist)
    let registers = [
        (reg::DMACON, reg::DMACONR, 0x07FFu32),
        (reg::INTENA, reg::INTENAR, 0x7FFF),
        (reg::ADKCON, reg::ADKCONR, 0x7FFF),
    ];
    let mut asm = Asm::new();
    let mut n = 0;
    let mut note = |asm: &mut Asm, read: u16| {
        asm.put(moveq(0, 0));
        asm.put(move_(Sz::W, Ea::AbsL(custom(read)), Ea::D(0)));
        asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n))));
        n += 1;
    };
    for (write, read, _) in registers {
        asm.custom(write, 0x7FFF);
        note(&mut asm, read);
        asm.custom(write, 0x8000 | 0x0505);
        note(&mut asm, read);
        asm.custom(write, 0x8000 | 0x0222);
        note(&mut asm, read);
        asm.custom(write, 0x0101);
        note(&mut asm, read);
        asm.custom(write, 0x7FFF);
        note(&mut asm, read);
    }
    // INTREQ: a request can be made and taken back by the program.
    asm.custom(reg::INTREQ, 0x7FFF);
    note(&mut asm, reg::INTREQR);
    asm.custom(reg::INTREQ, 0x8004);
    note(&mut asm, reg::INTREQR);
    asm.custom(reg::INTREQ, 0x0004);
    note(&mut asm, reg::INTREQR);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 1000);
    for (index, (_, _, mask)) in registers.into_iter().enumerate() {
        let r = |n: u32| result_of(&machine, 5 * index as u32 + n) & mask;
        assert_eq!(r(0), 0, "register {index}");
        assert_eq!(r(1), 0x0505 & mask);
        assert_eq!(r(2), 0x0727 & mask);
        assert_eq!(r(3), 0x0626 & mask);
        assert_eq!(r(4), 0);
    }
    // The vertical blank may have been requested meanwhile: bit 5.
    assert_eq!(result_of(&machine, 15) & !0x0020, 0);
    assert_eq!(result_of(&machine, 16) & !0x0020, 0x0004);
    assert_eq!(result_of(&machine, 17) & !0x0020, 0);
}

#[test]
fn the_serial_port_is_idle_after_a_reset() {
    let mut asm = Asm::new();
    asm.put(move_(Sz::W, Ea::AbsL(custom(0x018)), Ea::D(0)));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 10);
    let serdatr = machine.cpu().d(0) & 0xFFFF;
    assert_eq!(serdatr & 0x8000, 0, "OVRUN");
    assert_eq!(serdatr & 0x4000, 0, "RBF");
    assert_ne!(serdatr & 0x2000, 0, "TBE");
    assert_ne!(serdatr & 0x1000, 0, "TSRE");
    // And no interrupt is requested for it.
    assert_eq!(machine.paula().interrupts().intreq() & 0x0801, 0);
}

#[test]
fn a_character_leaves_the_serial_port_and_tbe_interrupts() {
    // SERPER 39: forty colour clocks to a bit. The word $0141 is the
    // character $41 with one stop bit above it: with the start bit, ten
    // bits on the line.
    const BIT_CCKS: u32 = 40;
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(0x032, (BIT_CCKS - 1) as u16); // SERPER
    asm.custom(reg::INTENA, 0xC001); // TBE
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(1)));
    asm.custom(0x030, 0x0141); // SERDAT
    asm.put(move_(Sz::W, Ea::AbsL(custom(0x018)), Ea::D(3)));
    // Wait until the shift register is empty again: TSRE, bit 12.
    let wait = asm.here();
    asm.put(move_(Sz::W, Ea::AbsL(custom(0x018)), Ea::D(0)));
    asm.put(bit_static(BTST, 12, Ea::D(0)));
    asm.branch(cc::EQ, wait);
    asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(2)));
    let end = asm.here();
    asm.halt();
    let handler = asm.here();
    asm.put(addq(Sz::L, 1, Ea::AbsL(result(0))));
    asm.put(common::asm::move_from_sr(Ea::AbsL(result(1) + 2)));
    asm.custom(reg::INTREQ, 0x0001);
    asm.put(rte());
    let mut machine = a500(rom_image(CODE, &[(24 + 1, handler)], &[&asm]));
    run_to(&mut machine, end, 5000);
    assert_eq!(result_of(&machine, 0), 1, "one TBE interrupt");
    assert_eq!(result_of(&machine, 1) & 0x0700, 0x0100, "at level 1");
    // Right after the write the word is in the shift register: the buffer
    // is empty again, the shift register is not.
    let after_write = machine.cpu().d(3);
    assert_ne!(after_write & 0x2000, 0, "TBE");
    assert_eq!(after_write & 0x1000, 0, "TSRE");
    // Ten bits of forty colour clocks; the two position reads, the
    // interrupt and the polling loop come on top.
    let position = |value: u32| (value >> 8 & 0x1FF) * 227 + (value & 0xFF);
    let elapsed = position(machine.cpu().d(2)) - position(machine.cpu().d(1));
    assert!(
        (10 * BIT_CCKS..10 * BIT_CCKS + 60).contains(&elapsed),
        "{elapsed} colour clocks"
    );
}

#[test]
fn a_two_plane_picture_with_a_copper_list_is_on_the_screen() {
    const LIST: u32 = 0x1000;
    const PLANE_1: u32 = 0x1_0000;
    const PLANE_2: u32 = 0x1_4000;
    const COLOURS: [u16; 4] = [0x005A, 0x0FFF, 0x0002, 0x0F80];
    const LOWER_BACKGROUND: u16 = 0x0333;
    // The Copper list: bit-plane pointers, the four colours, and from line
    // $AC (row 128 of the picture) another background.
    let mut list = Vec::new();
    for (plane, address) in [PLANE_1, PLANE_2].into_iter().enumerate() {
        list.extend([
            reg::BPL1PTH + 4 * plane as u16,
            (address >> 16) as u16,
            reg::BPL1PTL + 4 * plane as u16,
            address as u16,
        ]);
    }
    for (n, colour) in COLOURS.into_iter().enumerate() {
        list.extend([reg::COLOR00 + 2 * n as u16, colour]);
    }
    list.extend([0xAC01, 0xFFFE, reg::COLOR00, LOWER_BACKGROUND]);
    list.extend([0xFFFF, 0xFFFE]);

    let mut asm = Asm::new();
    asm.boot();
    // The picture, drawn by the program: plane 1 has vertical stripes 16
    // pixels wide, plane 2 is set in the right half.
    asm.put(lea(Ea::AbsL(PLANE_1), 0));
    asm.put(lea(Ea::AbsL(PLANE_2), 1));
    asm.put(move_(Sz::W, Ea::Imm(255), Ea::D(0)));
    let row = asm.here();
    for _ in 0..5 {
        asm.put(move_(Sz::L, Ea::Imm(0xFFFF_0000), Ea::Inc(0)));
        asm.put(move_(Sz::L, Ea::Imm(0), Ea::Inc(1)));
    }
    for _ in 0..5 {
        asm.put(move_(Sz::L, Ea::Imm(0xFFFF_0000), Ea::Inc(0)));
        asm.put(move_(Sz::L, Ea::Imm(0xFFFF_FFFF), Ea::Inc(1)));
    }
    asm.dbra(0, row);
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(reg::DDFSTRT, 0x0038);
    asm.custom(reg::DDFSTOP, 0x00D0);
    asm.custom(reg::BPLCON0, 0x2200);
    asm.custom(reg::BPLCON1, 0);
    asm.custom(reg::BPLCON2, 0);
    asm.custom(reg::BPL1MOD, 0);
    asm.custom(reg::BPL2MOD, 0);
    asm.custom_l(reg::COP1LCH, LIST);
    // The strobe, by a read as in the manual's sequence.
    asm.put(move_(Sz::W, Ea::AbsL(custom(reg::COPJMP1)), Ea::D(0)));
    asm.custom(reg::DMACON, 0x8380);
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    poke_words(&mut machine, LIST, &list);
    run_until(&mut machine, end, 50);
    machine.run_frame();
    machine.run_frame();

    // Column 48 is position $81, row 15 is line $2C (see `machine::video`);
    // a low-resolution pixel is two columns.
    let at = |x: usize, y: usize| pixel(&machine, 48 + 2 * x, 15 + y);
    for y in [0usize, 1, 100, 127, 128, 200, 255] {
        let background = if y >= 128 {
            LOWER_BACKGROUND
        } else {
            COLOURS[0]
        };
        for x in 0..320usize {
            let stripe = x / 16 % 2 == 0;
            let right = x >= 160;
            let expected = match (right, stripe) {
                (false, false) => background,
                (false, true) => COLOURS[1],
                (true, false) => COLOURS[2],
                (true, true) => COLOURS[3],
            };
            assert_eq!(at(x, y), rgb(expected), "pixel ({x}, {y})");
        }
        // The border left and right of the window has the background.
        assert_eq!(pixel(&machine, 0, 15 + y), rgb(background));
        assert_eq!(pixel(&machine, 695, 15 + y), rgb(background));
    }
    // Above and below the window: border.
    assert_eq!(pixel(&machine, 300, 14), rgb(COLOURS[0]));
    assert_eq!(pixel(&machine, 300, 271), rgb(LOWER_BACKGROUND));
}

#[test]
fn the_blitter_draws_and_says_when_it_is_done() {
    const FIRST: u32 = 0x1_0000;
    const SECOND: u32 = 0x1_1000;
    const WORDS: u16 = 4;
    const ROWS: u16 = 16;
    // Appends the wait the manual shows: the busy bit is bit 14 of
    // DMACONR, bit 6 of its upper byte.
    let wait_blitter = |asm: &mut Asm| {
        let busy = asm.here();
        asm.put(bit_static(BTST, 6, Ea::AbsL(custom(reg::DMACONR))));
        asm.branch(cc::NE, busy);
    };
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC040); // BLIT
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.custom(reg::DMACON, 0x8240); // DMAEN, BLTEN
    // Fill: destination only, every minterm set.
    asm.custom(reg::BLTCON0, 0x01FF);
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTDPTH, FIRST);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(reg::BLTSIZE, ROWS << 6 | WORDS);
    // The processor goes on at once, and the blitter is busy.
    asm.put(move_(
        Sz::W,
        Ea::AbsL(custom(reg::DMACONR)),
        Ea::AbsL(result(2) + 2),
    ));
    wait_blitter(&mut asm);
    // Something to see in the copy: a hole in the second row.
    asm.write_w(0x0FF0, FIRST + 2 * u32::from(WORDS));
    // Copy: A to D, minterm $F0.
    asm.custom(reg::BLTCON0, 0x09F0);
    asm.custom_l(reg::BLTAPTH, FIRST);
    asm.custom_l(reg::BLTDPTH, SECOND);
    asm.custom(reg::BLTAMOD, 0);
    asm.custom(reg::BLTSIZE, ROWS << 6 | WORDS);
    wait_blitter(&mut asm);
    asm.put(move_(
        Sz::W,
        Ea::AbsL(custom(reg::DMACONR)),
        Ea::AbsL(result(3) + 2),
    ));
    let end = asm.here();
    asm.halt();
    let handler = asm.here();
    asm.put(addq(Sz::L, 1, Ea::AbsL(result(0))));
    asm.put(common::asm::move_from_sr(Ea::AbsL(result(1) + 2)));
    asm.custom(reg::INTREQ, 0x0040);
    asm.put(rte());
    let mut machine = a500(rom_image(CODE, &[(24 + 3, handler)], &[&asm]));
    run_to(&mut machine, end, 5000);
    machine.run_clocks(1000);
    let words = u32::from(WORDS * ROWS);
    for n in 0..words {
        let expected = if n == u32::from(WORDS) {
            0x0FF0
        } else {
            0xFFFF
        };
        assert_eq!(machine_common::peek_chip(&machine, FIRST + 2 * n), expected);
        assert_eq!(
            machine_common::peek_chip(&machine, SECOND + 2 * n),
            expected
        );
    }
    // Nothing before and nothing behind.
    assert_eq!(machine_common::peek_chip(&machine, FIRST - 2), 0);
    assert_eq!(machine_common::peek_chip(&machine, FIRST + 2 * words), 0);
    assert_eq!(machine_common::peek_chip(&machine, SECOND + 2 * words), 0);
    assert_eq!(result_of(&machine, 0), 2, "an interrupt for each blit");
    assert_eq!(result_of(&machine, 1) & 0x0700, 0x0300, "at level 3");
    assert_ne!(result_of(&machine, 2) & 0x4000, 0, "busy after BLTSIZE");
    assert_eq!(result_of(&machine, 3) & 0x4000, 0, "done");
    // The copy was not all zero: BZERO, bit 13, is clear.
    assert_eq!(result_of(&machine, 3) & 0x2000, 0, "BZERO");
}

// ----- 17 to 21: the 8520s -----

#[test]
fn the_8520s_are_in_their_reset_state() {
    let mut asm = Asm::new();
    let mut n = 0;
    for base in [CIAA, CIAB] {
        // Ports, directions, the control registers, the interrupt data.
        for register in [0u32, 1, 2, 3, 0xD, 0xE, 0xF] {
            asm.put(moveq(0, 0));
            asm.put(move_(Sz::B, Ea::AbsL(cia(base, register)), Ea::D(0)));
            asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n))));
            n += 1;
        }
    }
    // A timer started in one-shot mode by a write of its high byte alone:
    // the low byte comes from the latch, which is all ones.
    asm.write_b(0x08, cia(CIAB, 0xE));
    asm.write_b(0x12, cia(CIAB, 5));
    asm.put(moveq(0, 0));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 5)), Ea::D(0)));
    asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n))));
    asm.put(moveq(0, 0));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 4)), Ea::D(0)));
    asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n + 1))));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_to(&mut machine, end, 1000);
    for chip in 0..2 {
        let r = |k: u32| result_of(&machine, 7 * chip + k);
        assert_eq!(r(0), 0xFF, "port A of chip {chip}");
        assert_eq!(r(1), 0xFF, "port B");
        assert_eq!(r(2), 0, "DDRA");
        assert_eq!(r(3), 0, "DDRB");
        assert_eq!(r(4), 0, "ICR");
        assert_eq!(r(5), 0, "CRA");
        assert_eq!(r(6), 0, "CRB");
    }
    assert_eq!(result_of(&machine, 14), 0x12, "timer high as written");
    // Some E clocks have passed since the start: the low byte has counted
    // down from $FF.
    let low = result_of(&machine, 15);
    assert!((0xF0..=0xFF).contains(&low), "{low:#X}");
}

#[test]
fn a_one_shot_timer_takes_its_count_of_e_clocks_on_the_beam() {
    for base in [CIAA, CIAB] {
        for count in [454u16, 4540, 9080] {
            let mut asm = Asm::new();
            asm.write_b(0x08, cia(base, 0xE)); // one-shot, not started
            asm.write_b(count as u8, cia(base, 4));
            // Wait for the start of a line near the top of the field.
            let wait = asm.here();
            asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(0)));
            asm.put(andi(Sz::L, 0x0001_FF00, Ea::D(0)));
            asm.put(cmpi(Sz::L, 20 << 8, Ea::D(0)));
            asm.branch(cc::NE, wait);
            asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(1)));
            // The write of the high byte starts the timer.
            asm.write_b((count >> 8) as u8, cia(base, 5));
            let poll = asm.here();
            asm.put(move_(Sz::B, Ea::AbsL(cia(base, 0xD)), Ea::D(0)));
            asm.put(bit_static(BTST, 0, Ea::D(0)));
            asm.branch(cc::EQ, poll);
            asm.put(move_(Sz::L, Ea::AbsL(custom(reg::VPOSR)), Ea::D(2)));
            asm.put(moveq(0, 3));
            asm.put(move_(Sz::B, Ea::AbsL(cia(base, 0xE)), Ea::D(3)));
            asm.put(moveq(0, 4));
            asm.put(move_(Sz::B, Ea::AbsL(cia(base, 0xD)), Ea::D(4)));
            let end = asm.here();
            asm.halt();
            let mut machine = a500_with(&asm);
            run_until(&mut machine, end, 10);
            // Positions in colour clocks from the start of the field.
            let position = |value: u32| (value >> 8 & 0x1FF) * 227 + (value & 0xFF);
            let elapsed = position(machine.cpu().d(2)) - position(machine.cpu().d(1));
            // An E clock is five colour clocks. On top come the two reads
            // of the position and the polling loop.
            let expected = u32::from(count) * 5;
            assert!(
                (expected..expected + 60).contains(&elapsed),
                "{count} E clocks took {elapsed} colour clocks"
            );
            assert_eq!(machine.cpu().d(3) & 0x01, 0, "the timer has stopped");
            assert_eq!(machine.cpu().d(4) & 0xFF, 0, "the read cleared the ICR");
        }
    }
}

#[test]
fn timers_of_both_8520s_interrupt_at_levels_2_and_6() {
    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    for base in [CIAA, CIAB] {
        asm.write_b(0x7F, cia(base, 0xD));
        asm.write_b(0x81, cia(base, 0xD)); // timer A may interrupt
        asm.write_b(0x08, cia(base, 0xE));
    }
    asm.custom(reg::INTENA, 0xE008); // master, EXTER, PORTS
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    // CIA-A after 2000 E clocks, CIA-B after 1000: the higher level comes
    // first here, and both are served.
    asm.write_b(0xD0, cia(CIAA, 4));
    asm.write_b(0x07, cia(CIAA, 5));
    asm.write_b(0xE8, cia(CIAB, 4));
    asm.write_b(0x03, cia(CIAB, 5));
    let end = asm.here();
    asm.halt();
    let mut vectors = Vec::new();
    for (n, base, level, bit) in [(0u32, CIAA, 2usize, 0x0008u16), (1, CIAB, 6, 0x2000)] {
        vectors.push((24 + level, asm.here()));
        // What INTREQR and the ICR say in the handler, and the status
        // register for the level.
        asm.put(move_(
            Sz::W,
            Ea::AbsL(custom(reg::INTREQR)),
            Ea::AbsL(result(10 * n + 1) + 2),
        ));
        asm.put(move_(
            Sz::B,
            Ea::AbsL(cia(base, 0xD)),
            Ea::AbsL(result(10 * n + 2) + 3),
        ));
        asm.put(common::asm::move_from_sr(Ea::AbsL(result(10 * n + 3) + 2)));
        asm.custom(reg::INTREQ, bit);
        asm.put(move_(
            Sz::W,
            Ea::AbsL(custom(reg::INTREQR)),
            Ea::AbsL(result(10 * n + 4) + 2),
        ));
        asm.put(addq(Sz::L, 1, Ea::AbsL(result(10 * n))));
        asm.put(rte());
    }
    let mut machine = a500(rom_image(CODE, &vectors, &[&asm]));
    run_to(&mut machine, end, 5000);
    machine.run_clocks(40_000);
    for (n, bit, level) in [(0u32, 0x0008u32, 2u32), (1, 0x2000, 6)] {
        let r = |k: u32| result_of(&machine, 10 * n + k);
        assert_eq!(r(0), 1, "one interrupt of chip {n}");
        assert_ne!(r(1) & bit, 0, "its bit in INTREQR");
        assert_eq!(r(2), 0x81, "the ICR: timer A, and IR");
        assert_eq!(r(3) & 0x0700, level << 8, "the level");
        assert_eq!(r(4) & bit, 0, "the request was taken back");
    }
    assert_eq!(machine.cpu().pc(), end);
    assert_eq!(machine.paula().ipl(), 0);
}

#[test]
fn the_event_counters_count_fields_and_lines_and_latch() {
    let mut asm = Asm::new();
    // Both counters to 0: high byte first (which stops the counter), low
    // byte last (which starts it).
    for base in [CIAA, CIAB] {
        asm.write_b(0, cia(base, 0xF));
        asm.write_b(0, cia(base, 0xA));
        asm.write_b(0, cia(base, 0x9));
        asm.write_b(0, cia(base, 0x8));
    }
    // Wait until CIA-A has counted 25 fields.
    let wait = asm.here();
    asm.put(cmpi(Sz::B, 25, Ea::AbsL(cia(CIAA, 8))));
    asm.branch(cc::NE, wait);
    // The lines CIA-B has counted in that time: high, middle, low.
    asm.put(moveq(0, 0));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0xA)), Ea::D(0)));
    asm.put(common::asm::shift_imm(1, true, Sz::L, 8, 0));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0x9)), Ea::D(0)));
    asm.put(common::asm::shift_imm(1, true, Sz::L, 8, 0));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0x8)), Ea::D(0)));
    // The latch: after a read of the high byte the low byte stands still,
    // although lines go by, until it has been read.
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0xA)), Ea::D(1)));
    load(&mut asm, 2000, 3);
    let spin = asm.here();
    asm.put(subq(Sz::L, 1, Ea::D(3)));
    asm.branch(cc::NE, spin);
    asm.put(moveq(0, 1));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0x8)), Ea::D(1)));
    asm.put(moveq(0, 2));
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAB, 0x8)), Ea::D(2)));
    let end = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    run_until(&mut machine, end, 40);
    // 25 fields of 312 lines, give or take the parts of a field at both
    // ends.
    let lines = machine.cpu().d(0);
    assert!((24 * 312..=26 * 312).contains(&lines), "{lines}");
    let latched = machine.cpu().d(1);
    let free = machine.cpu().d(2);
    assert_eq!(
        latched,
        lines & 0xFF,
        "latched at the read of the high byte"
    );
    // The spin loop took 2000 * 18 clocks, 79 lines.
    let passed = (free + 256 - latched) % 256;
    assert!((75..=85).contains(&passed), "{passed}");
}

#[test]
fn the_power_light_is_bit_1_of_cia_a_port_a() {
    let mut asm = Asm::new();
    asm.write_b(0x03, cia(CIAA, 2));
    let outputs = asm.here();
    asm.write_b(0x02, cia(CIAA, 0));
    let dim = asm.here();
    asm.write_b(0x00, cia(CIAA, 0));
    let bright = asm.here();
    asm.halt();
    let mut machine = a500_with(&asm);
    assert!(!machine.power_led(), "dim after a reset: the pin is high");
    // The reset sets the "port registers to zero" (HRM Appendix F, "RES -
    // reset input"): the moment the two pins become outputs they are low.
    // The light is bright and the overlay is gone before the port
    // register is written.
    run_to(&mut machine, outputs, 10);
    assert!(machine.power_led());
    assert!(!machine.overlay());
    run_to(&mut machine, dim, 10);
    assert!(!machine.power_led());
    run_to(&mut machine, bright, 10);
    assert!(machine.power_led());
    machine.reset();
    assert!(!machine.power_led());
}

// ----- 22: the keyboard -----

#[test]
fn a_handler_takes_key_codes_and_acknowledges_them() {
    const LOG: u32 = SLOW + 0x3000;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(LOG), 5));
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.write_b(0x7F, cia(CIAA, 0xD));
    asm.write_b(0x88, cia(CIAA, 0xD)); // the serial port may interrupt
    asm.write_b(0x7F, cia(CIAB, 0xD)); // CIA-B: no interrupts, it is polled
    asm.custom(reg::INTENA, 0xC008);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.halt();
    let handler = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAA, 0xD)), Ea::D(6)));
    asm.put(bit_static(BTST, 3, Ea::D(6)));
    let not_serial = asm.branch_forward(cc::EQ);
    // The code as the keyboard sent it: inverted and rotated.
    asm.put(move_(Sz::B, Ea::AbsL(cia(CIAA, 0xC)), Ea::D(6)));
    asm.put(common::asm::not(Sz::B, Ea::D(6)));
    asm.put(common::asm::shift_imm(3, false, Sz::B, 1, 6)); // ROR.B #1
    asm.put(move_(Sz::B, Ea::D(6), Ea::Inc(5)));
    // The handshake: the serial port as an output pulls the data line
    // low; a one-shot timer of 100 microseconds (71 E clocks); the port
    // as an input again.
    asm.put(ori(Sz::B, 0x40, Ea::AbsL(cia(CIAA, 0xE))));
    timer_delay(&mut asm, 71);
    asm.put(andi(Sz::B, 0xBF, Ea::AbsL(cia(CIAA, 0xE))));
    asm.land(not_serial);
    asm.custom(reg::INTREQ, 0x0008);
    asm.put(rte());
    let mut machine = a500(rom_image(CODE, &[(24 + 2, handler)], &[&asm]));

    let received = |machine: &Machine| {
        let count = (machine.cpu().a(5) - LOG) as usize;
        let at = (LOG - SLOW) as usize;
        machine.slow_memory()[at..at + count].to_vec()
    };
    // A key is held while the machine is switched on: the keyboard sends
    // "initiate power-up key stream", the key, "terminate key stream".
    assert!(machine.key_down(0x45));
    for _ in 0..300 {
        machine.run_frame();
        if received(&machine).last() == Some(&0xFE) {
            break;
        }
    }
    // In front of them is the character of the synchronisation: the
    // keyboard clocks out 1 bits until it gets a handshake, and "the
    // garbage character thus transmitted will appear as a key release".
    assert_eq!(received(&machine), [0xFF, 0xFD, 0x45, 0xFE]);
    // Then keys as they come: press is the code, release the code with
    // bit 7 set.
    machine.key_up(0x45);
    machine.key_down(0x20);
    machine.key_up(0x20);
    for _ in 0..20 {
        machine.run_frame();
    }
    assert_eq!(received(&machine)[4..], [0xC5, 0x20, 0xA0]);
    // The keyboard never had to resynchronise: no "lost sync" code ($F9)
    // was among them, and the processor is back in its main loop.
    assert_eq!(machine.cpu().sr() & 0x0700, 0);
}

// ----- 23: the controller ports -----

#[test]
fn the_buttons_read_low_when_pressed() {
    // Both mouse buttons are held while the machine starts; the program
    // looks at them once.
    let mut asm = Asm::new();
    // The four pot pins outputs at 1, so that an open button reads 1.
    asm.custom(reg::POTGO, 0xFF00);
    load(&mut asm, 30_000, 3);
    let spin = asm.here();
    asm.put(subq(Sz::L, 1, Ea::D(3)));
    asm.branch(cc::NE, spin);
    asm.put(move_(Sz::W, Ea::AbsL(custom(reg::POTGOR)), Ea::D(0)));
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(1)));
    let end = asm.here();
    asm.halt();
    let cases = [
        // (left 0, right 0, left 1, right 1)
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (true, true, false, false),
        (false, false, true, true),
    ];
    for (left_0, right_0, left_1, right_1) in cases {
        let mut machine = a500_with(&asm);
        machine.set_mouse_buttons(0, left_0, right_0, false);
        machine.set_mouse_buttons(1, left_1, right_1, false);
        run_until(&mut machine, end, 20);
        let potgor = machine.cpu().d(0);
        let port_a = machine.cpu().d(1);
        assert_eq!(port_a & 0x40 == 0, left_0, "PA6");
        assert_eq!(port_a & 0x80 == 0, left_1, "PA7");
        assert_eq!(potgor & 0x0400 == 0, right_0, "pin 9 of port 0");
        assert_eq!(potgor & 0x4000 == 0, right_1, "pin 9 of port 1");
    }
}

// ----- 24 to 26: the disk drive -----

/// Port B of CIA-B: the drive control lines (HRM chapter 8, Table 8-5),
/// all active low but the direction and the side.
const PRB: u32 = cia(CIAB, 1);
const MOTOR: u8 = 0x80;
const SIDE_0: u8 = 0x04;
const OUTWARD: u8 = 0x02;
const STEP: u8 = 0x01;

/// The select line of drive `unit`.
const fn select(unit: u8) -> u8 {
    0x08 << unit
}

/// Appends the identification of drive `unit` as HRM Appendix E gives it:
/// motor on, select, deselect; motor off, select, deselect; then 32 times
/// select, read RDY, deselect. The word, inverted as the manual says, is
/// left in D`dn`.
fn identify(asm: &mut Asm, unit: u8, dn: u16) {
    let sel = select(unit);
    asm.write_b(0xFF, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(!MOTOR & !sel, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(0xFF, PRB);
    asm.write_b(!sel, PRB);
    asm.write_b(0xFF, PRB);
    asm.put(moveq(0, dn));
    asm.put(moveq(31, 6));
    let top = asm.here();
    asm.write_b(!sel, PRB);
    asm.put(add(Sz::L, Ea::D(dn), dn)); // shift left
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    let high = asm.branch_forward(cc::NE);
    asm.put(addq(Sz::L, 1, Ea::D(dn))); // a low line is a 1
    asm.land(high);
    asm.write_b(0xFF, PRB);
    asm.dbra(6, top);
}

#[test]
fn the_drives_identify_themselves_on_the_ready_line() {
    let mut asm = Asm::new();
    asm.write_b(0xFF, cia(CIAB, 3));
    for unit in 0..4u8 {
        identify(&mut asm, unit, u16::from(unit));
    }
    let end = asm.here();
    asm.halt();
    for drives in [1usize, 2, 4] {
        let mut config = MachineConfig::a500();
        config.drives = drives;
        let mut machine = Machine::new(config, machine_common::rom_of(&asm)).unwrap();
        // A disk in the drive makes no difference to what it is.
        machine.insert_disk(0, Disk::unformatted()).unwrap();
        run_to(&mut machine, end, 5000);
        for unit in 0..4usize {
            let expected = if unit < drives { 0xFFFF_FFFF } else { 0 };
            assert_eq!(machine.cpu().d(unit), expected, "drive {unit} of {drives}");
        }
        // No motor was left on.
        assert!((0..drives).all(|unit| !machine.drive(unit).unwrap().motor_on()));
    }
}

#[test]
fn the_status_lines_follow_the_disk_the_head_and_the_motor() {
    // The program does one thing after the other and notes port A of
    // CIA-A each time; the host puts the disk in at a known place.
    let mut asm = Asm::new();
    asm.boot();
    let mut n = 0;
    let mut note = |asm: &mut Asm| {
        asm.put(moveq(0, 0));
        asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(0)));
        asm.put(move_(Sz::L, Ea::D(0), Ea::AbsL(result(n))));
        n += 1;
    };
    let idle = !select(0);
    let pulse = |asm: &mut Asm, lines: u8| {
        asm.write_b(lines & !STEP, PRB);
        asm.write_b(lines, PRB);
        // Three milliseconds between steps (HRM Table 8-5).
        timer_delay(asm, 3 * E_PER_MS);
    };
    asm.write_b(0xFF, cia(CIAB, 3));
    asm.write_b(0xFF, PRB);
    note(&mut asm); // 0: nothing selected
    asm.write_b(idle, PRB);
    note(&mut asm); // 1: selected, empty, motor off
    pulse(&mut asm, idle & !OUTWARD);
    note(&mut asm); // 2: stepped inward without a disk
    let insert = asm.here();
    asm.put(nop());
    note(&mut asm); // 3: a disk is in, no step yet
    pulse(&mut asm, idle & !OUTWARD);
    note(&mut asm); // 4: after a step
    pulse(&mut asm, idle);
    pulse(&mut asm, idle);
    note(&mut asm); // 5: two steps outward: cylinder 0 again
    pulse(&mut asm, idle);
    note(&mut asm); // 6: one more outward is refused
    // The motor: deselect, motor line low, select.
    asm.write_b(0xFF, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(!MOTOR & idle, PRB);
    note(&mut asm); // 7: the motor has just been switched on
    let started = asm.here();
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    let ready = asm.here();
    note(&mut asm); // 8: ready
    // The motor line alone changes nothing: the drive takes it when it
    // is selected.
    asm.write_b(idle, PRB);
    note(&mut asm); // 9
    asm.write_b(0xFF, PRB);
    asm.write_b(idle, PRB);
    note(&mut asm); // 10: selected again with the motor line high: off
    let eject = asm.here();
    asm.put(nop());
    note(&mut asm); // 11: the disk is out
    let end = asm.here();
    asm.halt();

    let mut machine = a500_with(&asm);
    const LIMIT: u32 = 2_000_000;
    run_to(&mut machine, insert, LIMIT);
    let mut disk = Disk::unformatted();
    disk.set_write_protected(true);
    machine.insert_disk(0, disk).unwrap();
    run_to(&mut machine, started, LIMIT);
    let from = machine.clock();
    run_to(&mut machine, ready, LIMIT);
    let spin_up = machine.clock() - from;
    run_to(&mut machine, eject, LIMIT);
    machine.eject_disk(0).unwrap();
    run_to(&mut machine, end, LIMIT);

    const CHNG: u32 = 0x04;
    const WPRO: u32 = 0x08;
    const TK0: u32 = 0x10;
    const RDY: u32 = 0x20;
    const ALL: u32 = CHNG | WPRO | TK0 | RDY;
    let lines = |n| result_of(&machine, n) & ALL;
    assert_eq!(lines(0), ALL, "no drive selected: all lines high");
    assert_eq!(lines(1), WPRO | RDY, "empty: changed, at track 0");
    assert_eq!(lines(2), WPRO | RDY | TK0, "cylinder 1, still changed");
    assert_eq!(lines(3), RDY | TK0, "protected disk in, still changed");
    assert_eq!(lines(4), CHNG | RDY | TK0, "a step took the change back");
    assert_eq!(lines(5), CHNG | RDY, "track 0");
    assert_eq!(lines(6), CHNG | RDY, "and it stays there");
    assert_eq!(lines(7), CHNG | RDY, "motor on, not yet at speed");
    assert_eq!(lines(8), CHNG, "ready");
    assert_eq!(lines(9), CHNG, "the motor line alone does nothing");
    assert_eq!(lines(10) & (CHNG | WPRO | TK0), CHNG, "motor off");
    assert_eq!(lines(11) & (CHNG | WPRO | TK0), WPRO, "disk out: changed");
    assert_eq!(machine.drive(0).unwrap().cylinder(), 0);
    assert!(!machine.drive(0).unwrap().motor_on());
    // "The motor will be up to speed in 500 ms": not later than that, and
    // not at once. 7,093,790 clocks are a second.
    assert!(
        (700_000..=3_600_000).contains(&spin_up),
        "ready after {spin_up} clocks"
    );
}

#[test]
fn the_boot_blocks_of_a_disk_are_read_by_dma() {
    const BUFFER: u32 = 0x2_0000;
    const WORDS: u16 = 0x1A00; // more than one turn of the disk
    // A disk image of our own: boot blocks with the documented header and
    // a filler where a program would be, the rest of the disk a pattern.
    let mut image: Vec<u8> = (0..901_120u32)
        .map(|n| (n.wrapping_mul(0x9E37_79B1) >> 24) as u8)
        .collect();
    image[..4].copy_from_slice(b"DOS\0");
    image[4..8].fill(0);
    image[8..12].copy_from_slice(&880u32.to_be_bytes());
    let mut sum = 0u32;
    for long in image[..1024].as_chunks::<4>().0 {
        let (next, carry) = sum.overflowing_add(u32::from_be_bytes(*long));
        sum = next.wrapping_add(u32::from(carry));
    }
    image[4..8].copy_from_slice(&(!sum).to_be_bytes());
    assert!(BootBlock::read(&image).unwrap().is_bootable());

    let mut asm = Asm::new();
    asm.boot();
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::DMACON, 0x7FFF);
    // Drive 0: motor on, wait for ready, to cylinder 0, upper side.
    let idle = !MOTOR & !select(0);
    asm.write_b(0xFF, cia(CIAB, 3));
    asm.write_b(0xFF, PRB);
    asm.write_b(!MOTOR, PRB);
    asm.write_b(idle, PRB);
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    let home = asm.here();
    asm.put(bit_static(BTST, 4, Ea::AbsL(CIAA)));
    let at_zero = asm.branch_forward(cc::EQ);
    asm.write_b(idle & !STEP, PRB);
    asm.write_b(idle, PRB);
    timer_delay(&mut asm, 3 * E_PER_MS);
    asm.branch(cc::T, home);
    asm.land(at_zero);
    asm.write_b(idle, PRB);
    assert_ne!(idle & SIDE_0, 0, "the side line high: side 0");
    timer_delay(&mut asm, 15 * E_PER_MS); // settle
    // The read.
    asm.custom(reg::DSKLEN, 0x4000);
    asm.custom(reg::DSKSYNC, 0x4489);
    asm.custom(reg::ADKCON, 0x7F00);
    asm.custom(reg::ADKCON, 0x9500); // MFM precomp, WORDSYNC, fast
    asm.custom_l(reg::DSKPTH, BUFFER);
    asm.custom(reg::INTREQ, 0x0002);
    // The end of the transfer is told by the DSKBLK interrupt, level 1.
    asm.custom(reg::INTENA, 0xC002);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.custom(reg::DMACON, 0x8210);
    asm.custom(reg::DSKLEN, 0x8000 | WORDS);
    asm.custom(reg::DSKLEN, 0x8000 | WORDS);
    let poll = asm.here();
    asm.put(common::asm::tst(Sz::L, Ea::AbsL(result(0))));
    asm.branch(cc::EQ, poll);
    asm.custom(reg::DSKLEN, 0x4000);
    // Motor off, as software does when it is done.
    asm.write_b(0xFF, PRB);
    asm.write_b(!select(0), PRB);
    asm.write_b(0xFF, PRB);
    let end = asm.here();
    asm.halt();
    let handler = asm.here();
    asm.put(addq(Sz::L, 1, Ea::AbsL(result(0))));
    asm.put(common::asm::move_from_sr(Ea::AbsL(result(1) + 2)));
    asm.custom(reg::INTREQ, 0x0002);
    asm.put(rte());

    let mut machine = a500(rom_image(CODE, &[(24 + 1, handler)], &[&asm]));
    machine
        .insert_disk(0, Disk::from_adf_bytes(&image).expect("an ADF image"))
        .unwrap();
    run_until(&mut machine, end, 100);
    assert_eq!(result_of(&machine, 0), 1, "one DSKBLK interrupt");
    assert_eq!(result_of(&machine, 1) & 0x0700, 0x0100, "at level 1");
    assert_eq!(
        machine.agnus().disk_pointer(),
        BUFFER + 2 * u32::from(WORDS)
    );
    assert!(!machine.drive(0).unwrap().motor_on());

    // The words in Chip memory, with the sync words in front that the
    // controller swallowed, decode to the first track of the image.
    let mut words: Vec<u16> = (0..u32::from(WORDS))
        .map(|n| machine_common::peek_chip(&machine, BUFFER + 2 * n))
        .collect();
    let syncs = words.iter().take_while(|&&word| word == 0x4489).count();
    words.drain(..syncs);
    let mut track = vec![0xAAAA, 0xAAAA, 0x4489, 0x4489];
    track.extend(words);
    let decoded = decode_track(&MfmTrack::from_words(&track)).unwrap();
    let data = decoded.track_data(0).expect("eleven good sectors");
    assert!(data[..] == image[..data.len()]);
    let boot = BootBlock::read(&data).unwrap();
    assert!(boot.is_bootable(), "DOS and a good checksum");
}
