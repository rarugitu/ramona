//! The 8520 used the way the "Amiga Hardware Reference Manual", 3rd
//! edition, shows it being used: several features of the chip together.

mod cia_common;

use cia_common::{set_timer_a, ticks};
use ramona_core::cia::wiring::{cia_a, cia_b};
use ramona_core::cia::{Cia, cr, icr, reg};

/// The manual's own program, Appendix F, "A complete 8520 timing example.
/// This blinks the power light at (exactly) 3 milisecond intervals."
///
/// ```text
///         move.b  ciacra(a4),d0
///         and.b   #%11000000,d0
///         or.b    #%00001000,d0
///         move.b  d0,ciacra(a4)
///         move.b  #%01111111,ciaicr(a4)
///         move.b  #(TIME&$FF),ciatalo(a4)
///         move.b  #(TIME>>8),ciatahi(a4)
/// busy_wait:
///         btst.b  #0,ciaicr(a4)
///         beq.s   busy_wait
///         bchg.b  #CIAB_LED,ciapra(a4)
///         bset.b  #0,ciacra(a4)
///         bra.s   busy_wait
/// ```
#[test]
fn the_manuals_timing_example_blinks_the_light_every_time_plus_one_cycles() {
    const TIME: u16 = 2148;
    let mut cia = Cia::new();
    // What the system has done before: LED and OVL are outputs.
    cia.write(reg::DDRA, cia_a::DDRA_SYSTEM);

    let control = cia.read(reg::CRA);
    cia.write(reg::CRA, (control & 0b1100_0000) | 0b0000_1000);
    cia.write(reg::ICR, 0b0111_1111);
    cia.write(reg::TALO, TIME.to_le_bytes()[0]);
    cia.write(reg::TAHI, TIME.to_le_bytes()[1]);

    let mut cycle = 0u32;
    let mut blinks = Vec::new();
    while blinks.len() < 5 {
        // One pass of the busy wait per cycle of the chip. The read clears
        // the register, so each underflow is seen exactly once.
        cia.tick();
        cycle += 1;
        assert!(!cia.irq(), "all interrupts were disabled");
        if cia.read(reg::ICR) & icr::TA == 0 {
            continue;
        }
        let port = cia.read(reg::PRA);
        cia.write(reg::PRA, port ^ cia_a::PA_LED);
        blinks.push((cycle, cia.port_a_output().levels & cia_a::PA_LED != 0));
        // The one-shot has stopped by itself; start it again.
        let control = cia.read(reg::CRA);
        assert_eq!(control & cr::START, 0);
        cia.write(reg::CRA, control | cr::START);
    }
    // The write to the high byte started the first shot. Each shot takes
    // TIME + 1 cycles in this model: 2149 cycles of 1.3968 microseconds,
    // which is 3.0018 milliseconds.
    let period = u32::from(TIME) + 1;
    let expected: Vec<(u32, bool)> = (1..=5).map(|n| (n * period, n % 2 == 1)).collect();
    assert_eq!(blinks, expected);
}

/// Sends one key code from the keyboard into the chip, as Appendix G,
/// "Keyboard Communications", describes the wire: "The keyboard starts the
/// transmission by putting out the first data bit (on KDAT), followed by a
/// pulse on KCLK (low then high)", "The transmitted order is therefore
/// 6-5-4-3-2-1-0-7", "The KDAT line is active low; that is, a high level
/// (+5V) is interpreted as 0, and a low level (0V) is interpreted as 1."
/// The bit time is "about 60 microseconds", which is some 43 cycles of the
/// E clock.
fn keyboard_sends(cia: &mut Cia, key_code: u8) {
    let rotated = key_code.rotate_left(1);
    for bit in (0..8).rev() {
        let one = rotated & (1 << bit) != 0;
        cia.set_sp(!one);
        cia.advance(14);
        cia.set_cnt(false);
        cia.advance(14);
        cia.set_cnt(true);
        cia.advance(14);
    }
    // "After the end of the last KCLK pulse, the keyboard pulls KDAT high
    // again."
    cia.set_sp(true);
}

#[test]
fn a_key_code_arrives_from_the_keyboard_and_is_acknowledged() {
    // Chapter 8, "The Keyboard": "The keyboard data line is connected to
    // the SP pin, the keyboard clock is connected to the CNT pin." "After a
    // data byte has been received from the keyboard, an interrupt from the
    // 8520 is issued to the processor." "This handshake is issued by the
    // processor pulsing the SP line low then high. ... the pulse must be at
    // least 85 microseconds".
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::SP);

    // Appendix G: the B key, key code $35, pushed down and then released
    // ($B5): "due to the rotation of the byte, the bits transmitted are
    // 01101010", and for the release "01101011".
    for (key_code, on_the_wire) in [(0x35u8, 0b0110_1010u8), (0xB5, 0b0110_1011)] {
        assert_eq!(key_code.rotate_left(1), on_the_wire);
        assert!(!cia.irq());
        keyboard_sends(&mut cia, key_code);
        assert!(cia.irq());
        assert_eq!(cia.read(reg::ICR), icr::IR | icr::SP);
        assert!(!cia.irq());

        // The register holds the levels of the line: the inverted bits.
        let raw = cia.read(reg::SDR);
        assert_eq!(raw, !on_the_wire);
        assert_eq!((!raw).rotate_right(1), key_code);

        // The handshake: output mode pulls KDAT low, input mode lets go.
        assert!(cia.sp_output());
        let control = cia.read(reg::CRA);
        cia.write(reg::CRA, control | cr::CRA_SPMODE);
        assert!(!cia.sp_output());
        // 85 microseconds at 1.3968 microseconds per cycle: 61 cycles.
        cia.advance(61);
        assert!(!cia.sp_output());
        cia.write(reg::CRA, control & !cr::CRA_SPMODE);
        assert!(cia.sp_output());
        assert!(!cia.irq(), "the handshake itself is not an interrupt");
    }
}

#[test]
fn the_pc_output_of_one_chip_can_drive_the_flag_input_of_another() {
    // "FLAG is a negative edge-sensitive input that can be used for
    // receiving the PC output from another 8520".
    let mut sender = Cia::new();
    let mut receiver = Cia::new();
    receiver.write(reg::ICR, icr::SET_CLEAR | icr::FLG);
    sender.write(reg::DDRB, 0xFF);

    let mut pc = sender.pc_output();
    for byte in [0x11u8, 0x22, 0x33] {
        // "data ready" at port B.
        sender.write(reg::PRB, byte);
        receiver.set_port_b_inputs(sender.port_b_output().levels);
        let mut cycles_to_flag = None;
        for cycle in 1..=10 {
            sender.tick();
            receiver.tick();
            let level = sender.pc_output();
            if pc && !level {
                receiver.pulse_flag();
            }
            pc = level;
            if receiver.irq() && cycles_to_flag.is_none() {
                cycles_to_flag = Some(cycle);
                assert_eq!(receiver.read(reg::ICR), icr::IR | icr::FLG);
                // A peek, so that the receiver does not answer with a PC
                // pulse of its own in this test.
                assert_eq!(receiver.peek(reg::PRB), byte);
            }
        }
        assert_eq!(cycles_to_flag, Some(3));
    }
}

#[test]
fn the_disk_index_pulse_is_a_level_6_interrupt_source_through_flag() {
    // Chapter 8, "Disk Interrupts": "INDEX (level 6, 8520 Flag pin) - index
    // sensor triggered." Table 8-5: "Disk index pulse ($BFDD00, bit 4). Can
    // be used to create a level 6 interrupt."
    let mut cia_b_chip = Cia::new();
    assert_eq!(cia_b::INTERRUPT_LEVEL, 6);
    cia_b_chip.write(reg::ICR, icr::SET_CLEAR | (1 << 4));
    assert!(!cia_b_chip.irq());
    cia_b_chip.pulse_flag();
    assert!(cia_b_chip.irq());
    assert_eq!(cia_b_chip.read(reg::ICR) & (1 << 4), 1 << 4);
}

#[test]
fn a_step_pulse_delay_can_be_timed_with_a_one_shot() {
    // Chapter 8, Table 8-5, DSKSTEP*: "The drives used for the Amiga are
    // guaranteed to get to the next track within 3 milliseconds. ... Loops
    // that decrement a counter to provide delay are not acceptable. See
    // Appendix F for a better solution." The better solution: step, start
    // a one-shot of 3 milliseconds, wait for its interrupt bit.
    let mut cia = Cia::new();
    cia.write(reg::DDRB, cia_b::DDRB_SYSTEM);
    cia.write(reg::PRB, 0xFF);
    cia.write(reg::CRA, cr::RUNMODE);

    for _ in 0..3 {
        let port = cia.read(reg::PRB);
        cia.write(reg::PRB, port & !cia_b::PB_STEP);
        assert_eq!(cia.port_b_output().levels & cia_b::PB_STEP, 0);
        cia.write(reg::PRB, port | cia_b::PB_STEP);
        set_timer_a(&mut cia, 2148);
        let mut waited = 0;
        while cia.read(reg::ICR) & icr::TA == 0 {
            cia.tick();
            waited += 1;
        }
        // At least 3 milliseconds: 3000 / 1.3968255 is 2147.8 cycles.
        assert_eq!(waited, 2149);
    }
}

#[test]
fn a_long_delay_uses_both_timers_linked() {
    // "Various timer operating modes allow generation of long time delays":
    // timer B in one-shot mode counting the underflows of timer A gives up
    // to 2^32 cycles. Here: one second on an NTSC machine, 715909 cycles,
    // as 1000 periods of timer A of 716 cycles each (716000 cycles).
    let mut cia = Cia::new();
    cia.write(reg::ICR, icr::SET_CLEAR | icr::TB);
    set_timer_a(&mut cia, 715);
    cia.write(reg::CRB, cr::CRB_INMODE_TA | cr::RUNMODE);
    cia_common::set_timer_b(&mut cia, 999);
    cia.write(reg::CRA, cr::START);

    // Skipping ahead with the look-ahead, as the machine would.
    let mut cycles = 0u32;
    while !cia.irq() {
        let step = cia.cycles_until_event().expect("timer A is running");
        cia.advance(step);
        cycles += step;
        assert!(cycles <= 716_000);
    }
    assert_eq!(cycles, 716_000);
    assert_eq!(cia.read(reg::ICR), icr::IR | icr::TB | icr::TA);
    // Timer B has stopped, timer A runs on.
    assert_eq!(cia.read(reg::CRB) & cr::START, 0);
    ticks(&mut cia, 716);
    assert_eq!(cia.read(reg::ICR), icr::TA);
}

#[test]
fn the_overlay_bit_reads_high_after_a_reset_and_low_once_the_system_clears_it() {
    // Chapter 7, "Reset and Early Startup Operation", and the reset state
    // of the chip: all pins inputs, pulled high.
    let mut cia = Cia::new();
    assert_eq!(cia.port_a_pins() & cia_a::PA_OVL, cia_a::PA_OVL);
    assert_eq!(cia.port_a_output().driven & cia_a::PA_OVL, 0);
    // "Direction for port A (BFE001); 1=output (set to 0x03)". The data
    // register is 0 after the reset, so both outputs go low at once: the
    // overlay is off and the light is bright.
    cia.write(reg::DDRA, cia_a::DDRA_SYSTEM);
    assert_eq!(cia.port_a_pins() & (cia_a::PA_OVL | cia_a::PA_LED), 0);
    assert_eq!(cia.port_a_output().driven, 0x03);
    // The disk and fire button inputs are still inputs.
    cia.set_port_a_inputs(!cia_a::PA_FIR0);
    assert_eq!(cia.read(reg::PRA), 0xFC & !cia_a::PA_FIR0);
}
