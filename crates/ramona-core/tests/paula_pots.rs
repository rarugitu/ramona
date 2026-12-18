//! Pot input tests, derived from the Amiga Hardware Reference Manual, 3rd
//! edition, chapter 8 "Reading Proportional Controllers" and "Digital I/O on
//! the Controller Port", and appendices A and E.

use ramona_core::paula::{
    POT_RESET_LINES_NTSC, POT_RESET_LINES_PAL, POTGO_START, Paula, PotInput, PotPin, reg,
};

fn potdat(paula: &Paula) -> (u16, u16) {
    (
        paula.read_register(reg::POT0DAT).unwrap(),
        paula.read_register(reg::POT1DAT).unwrap(),
    )
}

fn potgor(paula: &Paula) -> u16 {
    paula.read_register(reg::POTGOR).unwrap()
}

fn lines(paula: &mut Paula, count: usize) {
    for _ in 0..count {
        paula.pot_line();
    }
}

#[test]
fn register_offsets_and_bits_match_the_appendix() {
    assert_eq!(reg::POT0DAT, 0x012);
    assert_eq!(reg::POT1DAT, 0x014);
    assert_eq!(reg::POTGOR, 0x016);
    assert_eq!(reg::POTGO, 0x034);
    // Appendix A, POTGO: OUTRY 15, DATRY 14, OUTRX 13, DATRX 12, OUTLY 11,
    // DATLY 10, OUTLX 9, DATLX 8, START 0.
    assert_eq!(PotPin::RightY.output_mask(), 1 << 15);
    assert_eq!(PotPin::RightY.data_mask(), 1 << 14);
    assert_eq!(PotPin::RightX.output_mask(), 1 << 13);
    assert_eq!(PotPin::RightX.data_mask(), 1 << 12);
    assert_eq!(PotPin::LeftY.output_mask(), 1 << 11);
    assert_eq!(PotPin::LeftY.data_mask(), 1 << 10);
    assert_eq!(PotPin::LeftX.output_mask(), 1 << 9);
    assert_eq!(PotPin::LeftX.data_mask(), 1 << 8);
    assert_eq!(POTGO_START, 1);
    // Appendix E: "the first 7 (NTSC) or 8 (PAL) horizontal display lines".
    assert_eq!(POT_RESET_LINES_NTSC, 7);
    assert_eq!(POT_RESET_LINES_PAL, 8);
}

/// "Writing to this register starts the operation of some special hardware
/// that reads the potentiometer values and sets the values contained in the
/// POT registers ... to zero. The read circuitry stays in a reset state for
/// the first seven or eight horizontal video scan lines. ... For each
/// horizontal scan line thereafter, the circuit compares the charge on the
/// timing capacitor to a preset value. If the charge is below the preset,
/// the POT counter is incremented. If the charge is above the preset, the
/// counter value will be held until the next POTGO is issued."
///
/// A potentiometer at position p needs p lines to charge, so its counter
/// stops at p. POTxDAT has the Y counter in bits 15-8 and the X counter in
/// bits 7-0; POT0DAT is port 1, POT1DAT port 2.
#[test]
fn counters_count_lines_until_the_capacitor_is_charged() {
    let positions = [0u8, 100, 255, 37];
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::LeftX, PotInput::Position(positions[0]));
    paula.set_pot_input(PotPin::LeftY, PotInput::Position(positions[1]));
    paula.set_pot_input(PotPin::RightX, PotInput::Position(positions[2]));
    paula.set_pot_input(PotPin::RightY, PotInput::Position(positions[3]));

    paula.write_register(reg::POTGO, POTGO_START);
    assert_eq!(potdat(&paula), (0, 0));
    // The reset interval: eight lines (PAL) during which nothing counts.
    for _ in 0..8 {
        paula.pot_line();
        assert_eq!(potdat(&paula), (0, 0));
    }
    // From then on each counter follows the line count up to its position.
    for line in 1..=320u32 {
        paula.pot_line();
        let count = |position: u8| u16::from(position).min(line as u16);
        let expected = (
            count(positions[1]) << 8 | count(positions[0]),
            count(positions[3]) << 8 | count(positions[2]),
        );
        assert_eq!(potdat(&paula), expected, "line {line}");
    }
    assert_eq!(potdat(&paula), (100 << 8, 37 << 8 | 255));
}

/// "All counts are reset to zero when POTGO is written with bit zero high."
/// Without that bit the counters are left alone.
#[test]
fn start_resets_the_counters_and_measures_again() {
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::LeftX, PotInput::Position(50));
    paula.set_pot_input(PotPin::LeftY, PotInput::Position(60));
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 300);
    assert_eq!(potdat(&paula).0, 60 << 8 | 50);

    // A write without START changes nothing.
    paula.write_register(reg::POTGO, 0x0000);
    assert_eq!(potdat(&paula).0, 60 << 8 | 50);
    lines(&mut paula, 10);
    assert_eq!(potdat(&paula).0, 60 << 8 | 50);

    // The paddle is turned; the old count is held until the next START.
    paula.set_pot_input(PotPin::LeftX, PotInput::Position(20));
    lines(&mut paula, 100);
    assert_eq!(potdat(&paula).0, 60 << 8 | 50);
    paula.write_register(reg::POTGO, POTGO_START);
    assert_eq!(potdat(&paula).0, 0);
    lines(&mut paula, 300);
    assert_eq!(potdat(&paula).0, 60 << 8 | 20);
}

/// The reset interval is 7 lines on NTSC (appendix E).
#[test]
fn reset_interval_can_be_set_for_ntsc() {
    let mut paula = Paula::new();
    paula.set_pot_reset_lines(POT_RESET_LINES_NTSC);
    paula.set_pot_input(PotPin::RightX, PotInput::Position(200));
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 7);
    assert_eq!(potdat(&paula).1 & 0x00FF, 0);
    lines(&mut paula, 1);
    assert_eq!(potdat(&paula).1 & 0x00FF, 1);
    lines(&mut paula, 9);
    assert_eq!(potdat(&paula).1 & 0x00FF, 10);
}

/// "Nothing in the system prevents the counters from overflowing (wrapping
/// past a count of 255)." A pin that never charges, such as one shorted to
/// ground, counts on.
#[test]
fn a_pin_that_never_charges_counts_and_wraps() {
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::RightY, PotInput::Level(false));
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 8);
    for line in 1..=600u32 {
        paula.pot_line();
        assert_eq!(potdat(&paula).1 >> 8, (line % 256) as u16, "line {line}");
        assert_eq!(
            potdat(&paula).1 & 0x00FF,
            potdat(&paula).1 >> 8,
            "open pin too"
        );
    }
}

/// A pin held high from outside is above the threshold at once: its counter
/// stays at 0.
#[test]
fn a_pin_held_high_does_not_count() {
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::LeftY, PotInput::Level(true));
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 100);
    assert_eq!(potdat(&paula).0 >> 8, 0);
}

/// "To use the entire register as an input, sensing the current state of
/// the pot pins, write all 0s to POTGO. Thereafter you can read the current
/// state by using read-only address POTINP."
#[test]
fn potgor_reads_the_pin_levels() {
    let pins = [
        (PotPin::LeftX, 0x0100u16),
        (PotPin::LeftY, 0x0400),
        (PotPin::RightX, 0x1000),
        (PotPin::RightY, 0x4000),
    ];
    let mut paula = Paula::new();
    paula.write_register(reg::POTGO, 0x0000);
    for (pin, _) in pins {
        paula.set_pot_input(pin, PotInput::Level(false));
    }
    assert_eq!(potgor(&paula), 0);
    for (pin, mask) in pins {
        paula.set_pot_input(pin, PotInput::Level(true));
        assert_eq!(potgor(&paula), mask, "{pin:?}");
        paula.set_pot_input(pin, PotInput::Level(false));
    }
    for (pin, _) in pins {
        paula.set_pot_input(pin, PotInput::Level(true));
    }
    assert_eq!(potgor(&paula), 0x5500);
}

/// "A button is a normally open switch that shorts to ground. The Amiga
/// must provide a pull-up resistance on the sense pin. To do this, set the
/// proper pin to output, and drive the line high (set both OUT... and
/// DAT... to 1). Reading POTINP will produce a 0 if the button is pressed,
/// a 1 if it is not."
///
/// This is how the right mouse button (port 1, pin 9: DATLY) is read.
#[test]
fn button_on_an_output_pin_driven_high() {
    for (pin, out, dat) in [
        (PotPin::LeftX, 0x0200u16, 0x0100u16),
        (PotPin::LeftY, 0x0800, 0x0400),
        (PotPin::RightX, 0x2000, 0x1000),
        (PotPin::RightY, 0x8000, 0x4000),
    ] {
        let mut paula = Paula::new();
        paula.write_register(reg::POTGO, out | dat);
        // Released: an open switch.
        assert_eq!(potgor(&paula) & dat, dat, "{pin:?} released");
        paula.set_pot_input(pin, PotInput::Level(false));
        assert_eq!(potgor(&paula) & dat, 0, "{pin:?} pressed");
        paula.set_pot_input(pin, PotInput::Open);
        assert_eq!(potgor(&paula) & dat, dat, "{pin:?} released again");
        // The other three pins are not affected.
        assert_eq!(potgor(&paula) & !dat, 0);
    }
}

/// "The state of the data bit controls the logic level on the output pin."
#[test]
fn output_pins_show_their_data_bit() {
    let mut paula = Paula::new();
    // All four as outputs, data 1, 0, 1, 0 from RY down to LX.
    paula.write_register(reg::POTGO, 0xAA00 | 0x4000 | 0x0400);
    assert_eq!(potgor(&paula), 0x4400);
    paula.write_register(reg::POTGO, 0xAA00 | 0x1000 | 0x0100);
    assert_eq!(potgor(&paula), 0x1100);
    paula.write_register(reg::POTGO, 0xFF00);
    assert_eq!(potgor(&paula), 0x5500);
    paula.write_register(reg::POTGO, 0xAA00);
    assert_eq!(potgor(&paula), 0x0000);
}

/// Model choices, marked UNDOCUMENTED in the code.
#[test]
fn model_choices() {
    // Before the first START the counters are held at zero.
    let mut paula = Paula::new();
    lines(&mut paula, 500);
    assert_eq!(potdat(&paula), (0, 0));

    // A pin configured as an output does not count.
    let mut paula = Paula::new();
    paula.write_register(reg::POTGO, 0x0200 | POTGO_START);
    lines(&mut paula, 50);
    assert_eq!(potdat(&paula).0 & 0x00FF, 0, "LX is an output");
    assert_eq!(potdat(&paula).0 >> 8, 42, "LY is an open input");

    // An open pin keeps the charge an output put on it: driven high, then
    // switched to input, it still reads 1; a START dumps it.
    let mut paula = Paula::new();
    paula.write_register(reg::POTGO, 0x0C00);
    paula.write_register(reg::POTGO, 0x0000);
    assert_eq!(potgor(&paula), 0x0400);
    paula.write_register(reg::POTGO, POTGO_START);
    assert_eq!(potgor(&paula), 0x0000);

    // A potentiometer pin reads 0 while it charges and 1 once charged.
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::RightX, PotInput::Position(3));
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 8 + 3);
    assert_eq!(potgor(&paula), 0x0000);
    lines(&mut paula, 1);
    assert_eq!(potgor(&paula), 0x1000);

    // The output-enable bits and START do not read back.
    let mut paula = Paula::new();
    paula.write_register(reg::POTGO, 0xAA01);
    assert_eq!(potgor(&paula), 0x0000);
}

#[test]
fn reset_keeps_what_is_connected() {
    let mut paula = Paula::new();
    paula.set_pot_input(PotPin::LeftY, PotInput::Level(true));
    paula.set_pot_input(PotPin::RightX, PotInput::Position(9));
    paula.write_register(reg::POTGO, 0xF000 | POTGO_START);
    lines(&mut paula, 100);
    paula.reset();
    assert_eq!(potdat(&paula), (0, 0));
    // POTGO is zero again: all inputs. The level on LY is still there.
    assert_eq!(potgor(&paula), 0x0400);
    paula.write_register(reg::POTGO, POTGO_START);
    lines(&mut paula, 100);
    assert_eq!(potdat(&paula).1 & 0x00FF, 9);
}
