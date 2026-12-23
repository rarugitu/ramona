//! What the user does: joystick, mouse, keyboard, seen by programs through
//! the registers the manual names for them.

mod common;
mod machine_common;

use ramona_core::machine::{Joystick, Machine};

use common::asm::{addq, andi, lea, move_, move_to_sr, ori, rte, subq};
use common::{Ea, Sz};
use machine_common::{Asm, CIAA, CODE, CUSTOM, SLOW, a500, a500_with, cc, reg, rom_image, run_to};

/// A machine whose program reads JOY0DAT, JOY1DAT, port A of CIA-A and
/// POTGOR into D0 to D3 over and over, after making the four pot pins
/// outputs that are high (POTGO = $FF00).
fn reader() -> Machine {
    let mut asm = Asm::new();
    asm.custom(reg::POTGO, 0xFF00);
    let top = asm.here();
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::JOY0DAT)),
        Ea::D(0),
    ));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::JOY1DAT)),
        Ea::D(1),
    ));
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(2)));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::POTGOR)),
        Ea::D(3),
    ));
    asm.branch(cc::T, top);
    let mut machine = a500_with(&asm);
    machine.run_clocks(2_000);
    machine
}

/// Lets the program read everything once more and returns D0 to D3.
fn read(machine: &mut Machine) -> [u16; 4] {
    machine.run_clocks(1_000);
    let cpu = machine.cpu();
    [
        cpu.d(0) as u16,
        cpu.d(1) as u16,
        cpu.d(2) as u16 & 0xFF,
        cpu.d(3) as u16,
    ]
}

/// The four switches as the manual's table decodes JOYxDAT (HRM chapter
/// 8, "Reading Digital Joystick Controllers"): right is bit 1, left bit 9,
/// back bit 1 xor bit 0, forward bit 9 xor bit 8.
fn decode(joydat: u16) -> Joystick {
    let bit = |n: u16| joydat >> n & 1 != 0;
    Joystick {
        up: bit(9) ^ bit(8),
        down: bit(1) ^ bit(0),
        left: bit(9),
        right: bit(1),
    }
}

#[test]
fn a_joystick_in_port_1_reads_through_joy1dat() {
    let mut machine = reader();
    assert_eq!(decode(read(&mut machine)[1]), Joystick::default());
    let directions = [
        Joystick {
            up: true,
            ..Joystick::default()
        },
        Joystick {
            down: true,
            ..Joystick::default()
        },
        Joystick {
            left: true,
            ..Joystick::default()
        },
        Joystick {
            right: true,
            ..Joystick::default()
        },
        Joystick {
            up: true,
            left: true,
            ..Joystick::default()
        },
        Joystick {
            up: true,
            right: true,
            ..Joystick::default()
        },
        Joystick {
            down: true,
            left: true,
            ..Joystick::default()
        },
        Joystick {
            down: true,
            right: true,
            ..Joystick::default()
        },
        Joystick::default(),
    ];
    for direction in directions {
        machine.set_joystick(1, direction, false);
        let [joy0, joy1, ..] = read(&mut machine);
        assert_eq!(decode(joy1), direction);
        assert_eq!(decode(joy0), Joystick::default(), "port 0 is not touched");
    }
    // The other port.
    machine.set_joystick(0, directions[3], false);
    let [joy0, joy1, ..] = read(&mut machine);
    assert_eq!(decode(joy0), directions[3]);
    assert_eq!(decode(joy1), Joystick::default());
}

#[test]
fn the_fire_buttons_are_bits_6_and_7_of_cia_a_port_a() {
    let mut machine = reader();
    // "A 0 ... is read if the button is pressed" (HRM chapter 8).
    assert_eq!(read(&mut machine)[2] & 0xC0, 0xC0);
    machine.set_joystick(1, Joystick::default(), true);
    assert_eq!(read(&mut machine)[2] & 0xC0, 0x40);
    machine.set_joystick(0, Joystick::default(), true);
    assert_eq!(read(&mut machine)[2] & 0xC0, 0x00);
    machine.set_joystick(1, Joystick::default(), false);
    assert_eq!(read(&mut machine)[2] & 0xC0, 0x80);
    machine.set_joystick(0, Joystick::default(), false);
    assert_eq!(read(&mut machine)[2] & 0xC0, 0xC0);
}

#[test]
fn the_mouse_moves_the_counters_of_joy0dat() {
    let mut machine = reader();
    let [start, other, ..] = read(&mut machine);
    // Right and towards the user count up; the vertical counter is the
    // high byte (HRM chapter 8, "Reading Mouse/Trackball Controllers").
    machine.move_mouse(0, 5, 0);
    let [now, ..] = read(&mut machine);
    assert_eq!(now & 0xFF, (start & 0xFF) + 5);
    assert_eq!(now >> 8, start >> 8);
    machine.move_mouse(0, 0, 7);
    let [now, ..] = read(&mut machine);
    assert_eq!(now >> 8, (start >> 8) + 7);
    machine.move_mouse(0, -9, -10);
    let [now, joy1, ..] = read(&mut machine);
    assert_eq!(now & 0xFF, (start.wrapping_sub(4)) & 0xFF);
    assert_eq!(now >> 8, (start >> 8).wrapping_sub(3) & 0xFF);
    assert_eq!(joy1, other, "port 1 is not touched");
    // The counters wrap at eight bits.
    for _ in 0..4 {
        machine.move_mouse(0, 100, -100);
    }
    let [wrapped, ..] = read(&mut machine);
    assert_eq!(wrapped & 0xFF, (now + 400) & 0xFF);
    assert_eq!(wrapped >> 8, (now >> 8).wrapping_sub(400) & 0xFF);
    // A mouse in port 1 moves JOY1DAT.
    machine.move_mouse(1, 3, 2);
    let [_, joy1, ..] = read(&mut machine);
    assert_eq!(joy1, other.wrapping_add(0x0203));
}

#[test]
fn the_mouse_buttons_are_on_cia_a_and_on_the_pot_pins() {
    let mut machine = reader();
    // POTGOR: bit 10 is pin 9 of port 0 (right button), bit 8 its pin 5
    // (middle button); bits 14 and 12 the same pins of port 1. They read
    // 1 while the pin is an output that is high and no button grounds it.
    let [_, _, cia, pot] = read(&mut machine);
    assert_eq!(cia & 0xC0, 0xC0);
    assert_eq!(pot & 0x5500, 0x5500);
    machine.set_mouse_buttons(0, true, false, false);
    let [_, _, cia, pot] = read(&mut machine);
    assert_eq!(cia & 0xC0, 0x80, "left button: the fire line of port 0");
    assert_eq!(pot & 0x5500, 0x5500);
    machine.set_mouse_buttons(0, false, true, false);
    let [_, _, cia, pot] = read(&mut machine);
    assert_eq!(cia & 0xC0, 0xC0);
    assert_eq!(pot & 0x5500, 0x5100, "right button: pin 9 of port 0");
    machine.set_mouse_buttons(0, false, false, true);
    assert_eq!(
        read(&mut machine)[3] & 0x5500,
        0x5400,
        "middle button: pin 5"
    );
    machine.set_mouse_buttons(0, false, false, false);
    machine.set_mouse_buttons(1, true, true, true);
    let [_, _, cia, pot] = read(&mut machine);
    assert_eq!(cia & 0xC0, 0x40);
    assert_eq!(pot & 0x5500, 0x0500);
    machine.set_mouse_buttons(1, false, false, false);
    let [_, _, cia, pot] = read(&mut machine);
    assert_eq!(cia & 0xC0, 0xC0);
    assert_eq!(pot & 0x5500, 0x5500);
}

/// Where the keyboard program counts its starts and logs what it receives.
const BOOTS: u32 = SLOW + 0x300;
const LOG: u32 = SLOW + 0x400;

/// A machine with a keyboard handler in its ROM: every byte that arrives
/// in the serial port of CIA-A (level 2, PORTS) is logged as it is read
/// from the SDR and acknowledged with the handshake, the SP line low for
/// more than 85 microseconds (HRM Appendix G).
fn keyboard_machine() -> Machine {
    let cra = CIAA + 0xE00;
    let icr = CIAA + 0xD00;
    let sdr = CIAA + 0xC00;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(addq(Sz::L, 1, Ea::AbsL(BOOTS)));
    asm.put(lea(Ea::AbsL(LOG), 5));
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.write_b(0x7F, icr);
    asm.write_b(0x88, icr); // the serial port interrupt
    asm.custom(reg::INTENA, 0xC008);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    asm.halt();
    let handler = asm.here();
    asm.put(move_(Sz::B, Ea::AbsL(icr), Ea::D(7)));
    asm.put(move_(Sz::B, Ea::AbsL(sdr), Ea::Inc(5)));
    // Serial port to output: the SP line goes low. 120 times DBRA is 1200
    // clocks, 169 microseconds. Back to input: the line is released.
    asm.put(ori(Sz::B, 0x40, Ea::AbsL(cra)));
    asm.put(move_(Sz::W, Ea::Imm(120), Ea::D(6)));
    let top = asm.here();
    asm.put(subq(Sz::W, 1, Ea::D(6)));
    asm.branch(cc::NE, top);
    asm.put(andi(Sz::B, 0xBF, Ea::AbsL(cra)));
    asm.custom(reg::INTREQ, 0x0008);
    asm.put(rte());
    a500(rom_image(CODE, &[(24 + 2, handler)], &[&asm]))
}

/// The key codes received so far: the bytes of the log, decoded. The
/// keyboard sends a code rotated left by one bit and inverted (HRM
/// Appendix G: the order of transmission is 6-5-4-3-2-1-0-7, and the line
/// is active low).
fn received(machine: &Machine) -> Vec<u8> {
    let count = (machine.cpu().a(5) - LOG) as usize;
    let at = (LOG - SLOW) as usize;
    machine.slow_memory()[at..at + count]
        .iter()
        .map(|&raw| (!raw).rotate_right(1))
        .collect()
}

/// Runs fields until `count` codes have been received, at most `frames`.
fn wait_for(machine: &mut Machine, count: usize, frames: u32) -> Vec<u8> {
    for _ in 0..frames {
        if received(machine).len() >= count {
            break;
        }
        machine.run_frame();
    }
    let codes = received(machine);
    assert!(codes.len() >= count, "received only {codes:02X?}");
    codes
}

/// Runs until the keyboard has finished its power-up stream, which ends
/// with the code $FE, and returns the number of codes received by then.
fn powered_up(machine: &mut Machine) -> usize {
    for _ in 0..300 {
        machine.run_frame();
        let codes = received(machine);
        if codes.last() == Some(&0xFE) {
            // "Initiate power-up key stream" $FD comes before it.
            assert_eq!(codes[codes.len() - 2], 0xFD, "{codes:02X?}");
            machine.run_frame();
            return received(machine).len();
        }
    }
    panic!("no power-up stream: {:02X?}", received(machine));
}

#[test]
fn a_key_press_arrives_in_the_sdr_of_cia_a_with_an_interrupt() {
    let mut machine = keyboard_machine();
    let start = powered_up(&mut machine);
    // Escape is $45; a key going up has bit 7 set.
    assert!(machine.key_down(0x45));
    let codes = wait_for(&mut machine, start + 1, 10);
    assert_eq!(codes[start..], [0x45]);
    assert!(machine.key_up(0x45));
    let codes = wait_for(&mut machine, start + 2, 10);
    assert_eq!(codes[start..], [0x45, 0xC5]);
    // Several keys, pressed faster than they can be sent, come in order.
    for code in [0x20, 0x21, 0x22] {
        machine.key_down(code);
    }
    for code in [0x20, 0x21, 0x22] {
        machine.key_up(code);
    }
    let codes = wait_for(&mut machine, start + 8, 20);
    assert_eq!(codes[start + 2..], [0x20, 0x21, 0x22, 0xA0, 0xA1, 0xA2]);
    // Nothing more comes by itself.
    for _ in 0..10 {
        machine.run_frame();
    }
    assert_eq!(received(&machine).len(), start + 8);
    assert_eq!(machine.cpu().interrupt_mask(), 0);
}

#[test]
fn caps_lock_has_its_light_and_unknown_codes_are_refused() {
    let mut machine = keyboard_machine();
    let start = powered_up(&mut machine);
    assert!(!machine.caps_lock_led());
    machine.key_down(0x62);
    machine.key_up(0x62);
    let codes = wait_for(&mut machine, start + 1, 10);
    assert_eq!(codes[start..], [0x62]);
    assert!(machine.caps_lock_led());
    machine.key_down(0x62);
    machine.key_up(0x62);
    let codes = wait_for(&mut machine, start + 2, 10);
    assert_eq!(codes[start..], [0x62, 0xE2]);
    assert!(!machine.caps_lock_led());
    // There is no key $70.
    assert!(!machine.key_down(0x70));
    assert!(!machine.key_up(0x70));
    assert!(!machine.key_down(0xFF));
}

#[test]
fn ctrl_amiga_amiga_resets_the_machine() {
    let mut machine = keyboard_machine();
    powered_up(&mut machine);
    let boots = |machine: &Machine| {
        let at = (BOOTS - SLOW) as usize;
        u32::from_be_bytes(machine.slow_memory()[at..at + 4].try_into().unwrap())
    };
    assert_eq!(boots(&machine), 1);
    assert!(!machine.overlay());
    // Ctrl, left Amiga, right Amiga.
    machine.key_down(0x63);
    machine.key_down(0x66);
    machine.key_down(0x67);
    machine.run_frame();
    assert!(machine.in_reset());
    assert!(machine.overlay(), "the reset line turns the overlay on");
    let instructions = machine.instructions();
    for _ in 0..5 {
        machine.run_frame();
    }
    assert!(machine.in_reset(), "held for as long as the keys are");
    assert_eq!(
        machine.instructions(),
        instructions,
        "the processor stands still"
    );
    machine.key_up(0x63);
    machine.key_up(0x66);
    machine.key_up(0x67);
    // The keyboard holds the line for half a second, then the program
    // starts again; memory has kept the count.
    for _ in 0..40 {
        machine.run_frame();
    }
    assert!(!machine.in_reset());
    assert_eq!(boots(&machine), 2);
    assert!(!machine.overlay());
    // The keyboard starts again as well and the new program hears it.
    let start = powered_up(&mut machine);
    machine.key_down(0x45);
    let codes = wait_for(&mut machine, start + 1, 10);
    assert_eq!(codes[start..], [0x45]);
}

#[test]
fn input_while_the_program_does_not_listen_does_no_harm() {
    // A program that never reads anything: keys, mouse and joystick are
    // accepted all the same.
    let mut asm = Asm::new();
    asm.halt();
    let mut machine = a500_with(&asm);
    for frame in 0..120u32 {
        machine.key_down((frame % 0x60) as u8);
        machine.move_mouse(0, 3, -3);
        machine.set_joystick(
            1,
            Joystick {
                up: frame.is_multiple_of(2),
                ..Joystick::default()
            },
            true,
        );
        machine.run_frame();
        machine.key_up((frame % 0x60) as u8);
    }
    run_to(&mut machine, CODE, 10);
}

#[test]
fn a_program_reads_the_second_fire_button_as_the_manual_says() {
    // HRM chapter 8: "This button may be read in the same manner as the
    // right mouse button", and for that: "set the proper pin to output, and
    // drive the line high (set both OUT... and DAT... to 1). Reading POTINP
    // will produce a 0 if the button is pressed, a 1 if it is not." The
    // line can take "up to 300 microseconds" to change: the program waits
    // that long. Pin 9 is bits 11 and 10 for port 0, 15 and 14 for port 1.
    let mut asm = Asm::new();
    asm.custom(reg::POTGO, 0xCC00);
    asm.put(move_(Sz::W, Ea::Imm(220), Ea::D(7)));
    let wait = asm.here();
    asm.dbra(7, wait);
    let top = asm.here();
    for (bit, register) in [(10, 0), (14, 1)] {
        // D0 and D1: 1 if the button of the port is pressed.
        asm.put(common::asm::moveq(0, register));
        asm.put(move_(
            Sz::W,
            Ea::AbsL(CUSTOM + u32::from(reg::POTGOR)),
            Ea::D(6),
        ));
        asm.put(andi(Sz::W, 1 << bit, Ea::D(6)));
        let open = asm.branch_forward(cc::NE);
        asm.put(common::asm::moveq(1, register));
        asm.land(open);
    }
    asm.branch(cc::T, top);
    let mut machine = a500_with(&asm);
    machine.run_clocks(10_000);
    let pressed = |machine: &mut Machine| {
        // Once round the loop, and to its start, where both are settled.
        machine.run_clocks(1_000);
        run_to(machine, top, 100);
        (machine.cpu().d(0) == 1, machine.cpu().d(1) == 1)
    };
    assert_eq!(pressed(&mut machine), (false, false));
    machine.set_second_fire(1, true);
    assert_eq!(pressed(&mut machine), (false, true));
    machine.set_second_fire(0, true);
    assert_eq!(pressed(&mut machine), (true, true));
    machine.set_second_fire(1, false);
    assert_eq!(pressed(&mut machine), (true, false));
    machine.set_second_fire(0, false);
    assert_eq!(pressed(&mut machine), (false, false));
}

#[test]
fn the_second_fire_button_disturbs_no_other_button() {
    for port in 0..2 {
        let mut machine = reader();
        let pin_9 = if port == 0 { 0x0400 } else { 0x4000 };
        let open = read(&mut machine);
        // Nothing but the bit of pin 9 changes.
        machine.set_second_fire(port, true);
        let held = read(&mut machine);
        assert_eq!(held, [open[0], open[1], open[2], open[3] & !pin_9]);
        // A host that goes on calling `set_joystick` and
        // `set_mouse_buttons` does not release it.
        machine.set_joystick(port, Joystick::default(), false);
        machine.set_mouse_buttons(port, false, false, false);
        assert_eq!(read(&mut machine), held);
        // The right mouse button is the same line: either grounds it.
        machine.set_mouse_buttons(port, false, true, false);
        machine.set_second_fire(port, false);
        assert_eq!(read(&mut machine), held);
        // Both are in a saved state, each for itself.
        machine.set_second_fire(port, true);
        let state = machine.save_state();
        let mut machine =
            Machine::from_state(&state, machine.rom().to_vec(), &[]).expect("a state");
        machine.set_mouse_buttons(port, false, false, false);
        assert_eq!(read(&mut machine), held);
        machine.set_second_fire(port, false);
        assert_eq!(read(&mut machine), open);
    }
}

/// Everything the user holds is still held when the power comes back: it is
/// outside the machine. Letting go works as ever.
#[test]
fn held_switches_survive_a_power_cycle() {
    let mut machine = reader();
    let open = read(&mut machine);
    let stick = Joystick {
        up: true,
        right: true,
        ..Joystick::default()
    };
    machine.set_joystick(1, stick, true);
    machine.set_second_fire(1, true);
    machine.set_mouse_buttons(0, true, true, true);
    let held = read(&mut machine);
    assert_eq!(decode(held[1]), stick);
    assert_eq!(open[2] ^ held[2], 0xC0, "both fire buttons");
    assert_eq!(open[3] ^ held[3], 0x4500, "three pot pins");
    machine.power_on();
    machine.run_clocks(2_000);
    assert_eq!(read(&mut machine), held);
    machine.set_joystick(1, Joystick::default(), false);
    // The two switches of pin 9 are kept apart as before.
    machine.set_mouse_buttons(1, false, false, false);
    assert_eq!(read(&mut machine)[3], held[3]);
    machine.set_second_fire(1, false);
    machine.set_mouse_buttons(0, false, false, false);
    assert_eq!(read(&mut machine), open);
    // With nothing held, a power cycle gives the machine as it was new.
    let mut new = a500(machine.rom().to_vec());
    machine.power_on();
    assert!(machine == new);
    // The pins of a mouse keep their levels, and the counters start with
    // what these show.
    machine.move_mouse(0, 6, -3);
    machine.power_on();
    machine.run_clocks(2_000);
    new.run_clocks(2_000);
    let [moved, still] = [read(&mut machine), read(&mut new)];
    assert_eq!(moved[0], 0x0102);
    assert_eq!(moved[1..], still[1..]);
}

/// HRM Appendix G, "Power-Up Sequence": the keyboard reports "any keys that
/// are currently down" between $FD and $FE, and what happens to them later as
/// usual.
#[test]
fn keys_held_over_a_power_cycle_are_in_the_power_up_key_stream() {
    let mut machine = keyboard_machine();
    powered_up(&mut machine);
    for code in [0x45, 0x20, 0x60] {
        machine.key_down(code);
    }
    machine.run_frame();
    machine.key_up(0x20);
    machine.power_on();
    machine.run_frame();
    let codes = |machine: &mut Machine| {
        for _ in 0..100 {
            machine.run_frame();
        }
        let codes = received(machine);
        // Before it is in step, the keyboard sends single bits.
        let start = codes.iter().position(|&code| code == 0xFD).expect("$FD");
        codes[start..].to_vec()
    };
    assert_eq!(codes(&mut machine), [0xFD, 0x45, 0x60, 0xFE]);
    // A key that is still down is not reported a second time.
    machine.key_down(0x45);
    machine.key_up(0x45);
    machine.key_up(0x60);
    assert_eq!(codes(&mut machine), [0xFD, 0x45, 0x60, 0xFE, 0xC5, 0xE0]);
}

/// The three reset keys, held while the power is switched, are keys like any
/// others: it takes a new press to reset the machine.
#[test]
fn reset_keys_held_over_a_power_cycle_do_not_reset() {
    let mut machine = keyboard_machine();
    powered_up(&mut machine);
    for code in [0x63, 0x66, 0x67] {
        machine.key_down(code);
    }
    machine.run_frame();
    assert!(machine.in_reset());
    machine.power_on();
    for _ in 0..60 {
        machine.run_frame();
        assert!(!machine.in_reset());
    }
    machine.key_up(0x63);
    machine.key_down(0x63);
    machine.run_frame();
    assert!(machine.in_reset());
}
