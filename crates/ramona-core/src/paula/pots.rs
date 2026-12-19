//! Potentiometer inputs and the four-bit I/O port that shares their pins:
//! POTGO, POTGOR (formerly POTINP), POT0DAT and POT1DAT.
//!
//! Source: Amiga Hardware Reference Manual, 3rd edition (AHRM), chapter 8
//! "Interface Hardware", sections "Reading Proportional Controllers" and
//! "Digital I/O on the Controller Port" (Table 8-4), appendix A (POTGO,
//! POTGOR, POT0DAT, POT1DAT) and appendix E ("Game Port Interface to
//! Proportional Controllers").
//!
//! # The four pins
//!
//! | [`PotPin`] | Signal | Connector       | POTGO out / data | Counter            |
//! |------------|--------|-----------------|------------------|--------------------|
//! | `LeftX`    | POT0X  | port 1, pin 5   | bit 9 / bit 8    | POT0DAT bits 7-0   |
//! | `LeftY`    | POT0Y  | port 1, pin 9   | bit 11 / bit 10  | POT0DAT bits 15-8  |
//! | `RightX`   | POT1X  | port 2, pin 5   | bit 13 / bit 12  | POT1DAT bits 7-0   |
//! | `RightY`   | POT1Y  | port 2, pin 9   | bit 15 / bit 14  | POT1DAT bits 15-8  |
//!
//! On a mouse, pin 9 is the right button and pin 5 the middle button
//! (Table 8-4).
//!
//! # The model
//!
//! Each pin has a timing capacitor, modelled as one flag: charged above the
//! comparator threshold or not. The level read at POTGOR is that flag.
//!
//! * Writing POTGO with START (bit 0) set dumps the capacitors, sets the four
//!   counters to zero and starts a reset interval of
//!   [`reset_lines`](Pots::set_reset_lines) raster lines. ("The read
//!   circuitry stays in a reset state for the first seven or eight horizontal
//!   video scan lines", chapter 8; "7 (NTSC) or 8 (PAL)", appendix E.)
//! * After the reset interval, on every raster line ([`Pots::line`]) each
//!   capacitor charges through whatever is connected to the pin, and each
//!   counter whose capacitor is still below the threshold is incremented.
//!   ("If the charge is below the preset, the POT counter is incremented. If
//!   the charge is above the preset, the counter value will be held until the
//!   next POTGO is issued.")
//! * The counters are eight bits wide and wrap ("Nothing in the system
//!   prevents the counters from overflowing").
//! * A pin whose output enable is 1 is driven by Paula with its data bit, and
//!   "the Amiga disconnects the potentiometer control circuitry from the
//!   port".
//!
//! The external side of a pin is a [`PotInput`], set by the machine with
//! [`Pots::set_input`].
//!
//! # Reset state
//!
//! POTGO zero (all four pins inputs), counters zero and held (they start
//! with the first START), capacitors discharged. The external inputs and the
//! length of the reset interval belong to the machine and are kept.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// Bit 0 of POTGO: start the pot counters.
pub const POTGO_START: u16 = 0x0001;

/// The reset interval after START on a PAL machine, in raster lines
/// (AHRM appendix E).
pub const POT_RESET_LINES_PAL: u8 = 8;
/// The reset interval after START on an NTSC machine, in raster lines
/// (AHRM appendix E).
pub const POT_RESET_LINES_NTSC: u8 = 7;

/// One of the four pot pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PotPin {
    /// POT0X: controller port 1, pin 5 (middle mouse button).
    LeftX,
    /// POT0Y: controller port 1, pin 9 (right mouse button).
    LeftY,
    /// POT1X: controller port 2, pin 5.
    RightX,
    /// POT1Y: controller port 2, pin 9.
    RightY,
}

impl PotPin {
    /// All four pins, in the order of their POTGO bit pairs.
    pub const ALL: [PotPin; 4] = [PotPin::LeftX, PotPin::LeftY, PotPin::RightX, PotPin::RightY];

    /// Index 0 to 3 in the order of [`PotPin::ALL`].
    const fn index(self) -> usize {
        match self {
            PotPin::LeftX => 0,
            PotPin::LeftY => 1,
            PotPin::RightX => 2,
            PotPin::RightY => 3,
        }
    }

    /// The mask of the data bit of this pin in POTGO and POTGOR.
    pub const fn data_mask(self) -> u16 {
        0x0100 << (2 * self.index())
    }

    /// The mask of the output-enable bit of this pin in POTGO.
    pub const fn output_mask(self) -> u16 {
        0x0200 << (2 * self.index())
    }
}

/// What is connected to a pot pin from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PotInput {
    /// Nothing is connected. The capacitor keeps whatever charge it has: it
    /// is charged only when Paula drives the pin high as an output.
    #[default]
    Open,
    /// The pin is forced to a logic level. `Level(false)` is a closed switch
    /// to ground, for example a pressed mouse button ("A button is a normally
    /// open switch that shorts to ground", chapter 8). A released button is
    /// [`PotInput::Open`].
    Level(bool),
    /// A potentiometer to +5 V. The value is the count the pot counter
    /// reaches: the number of raster lines the capacitor needs to charge to
    /// the threshold. 0 is the lowest resistance, 255 the highest.
    Position(u8),
}

/// The pot counters and the pot I/O port. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Pots {
    /// Bits 15-8 of POTGO: output enables and output data.
    potgo: u16,
    /// What is connected to each pin.
    inputs: [PotInput; 4],
    /// Whether each capacitor is charged above the threshold.
    charged: [bool; 4],
    /// Raster lines each capacitor has been charging through a
    /// potentiometer since it was last dumped.
    charge_lines: [u8; 4],
    /// The four counters.
    counters: [u8; 4],
    /// Lines left in the reset interval after START.
    reset_left: u8,
    /// Whether START has been written since reset.
    started: bool,
    /// The length of the reset interval after START, in lines.
    reset_lines: u8,
}

impl Default for Pots {
    fn default() -> Self {
        Self::new()
    }
}

impl Pots {
    /// The power-on state, with nothing connected to the pins and the PAL
    /// reset interval.
    pub const fn new() -> Self {
        Self {
            potgo: 0,
            inputs: [PotInput::Open; 4],
            charged: [false; 4],
            charge_lines: [0; 4],
            counters: [0; 4],
            reset_left: 0,
            started: false,
            reset_lines: POT_RESET_LINES_PAL,
        }
    }

    /// Resets the chip side. The external inputs and the configured length
    /// of the reset interval are kept.
    ///
    // UNDOCUMENTED: the manual gives no reset state for the pot circuitry.
    // Chosen: POTGO zero, counters zero and not counting until the first
    // START, capacitors discharged.
    pub fn reset(&mut self) {
        self.potgo = 0;
        self.charged = [false; 4];
        self.charge_lines = [0; 4];
        self.counters = [0; 4];
        self.reset_left = 0;
        self.started = false;
        self.settle();
    }

    /// Sets the length of the reset interval that follows START, in raster
    /// lines: [`POT_RESET_LINES_PAL`] or [`POT_RESET_LINES_NTSC`].
    pub fn set_reset_lines(&mut self, lines: u8) {
        self.reset_lines = lines;
    }

    /// Connects `input` to `pin`.
    pub fn set_input(&mut self, pin: PotPin, input: PotInput) {
        self.inputs[pin.index()] = input;
        self.settle();
    }

    /// What is connected to `pin`.
    pub const fn input(&self, pin: PotPin) -> PotInput {
        self.inputs[pin.index()]
    }

    /// Writes POTGO.
    ///
    /// Bits 15-8 are the four pairs of output enable and output data. Bit 0,
    /// START, dumps the capacitors and sets all four counters to zero ("All
    /// counts are reset to zero when POTGO is written with bit zero high").
    /// Bits 7-1 are reserved.
    pub fn write_potgo(&mut self, value: u16) {
        self.potgo = value & 0xFF00;
        if value & POTGO_START != 0 {
            self.counters = [0; 4];
            self.charged = [false; 4];
            self.charge_lines = [0; 4];
            self.reset_left = self.reset_lines;
            self.started = true;
        }
        self.settle();
    }

    /// The value read at POTGOR (formerly POTINP).
    ///
    /// Bits 14, 12, 10 and 8 are the current levels of the four pins. With a
    /// pin driven high as an output and a button connected, this reads "a 0
    /// if the button is pressed, a 1 if it is not" (chapter 8).
    ///
    // UNDOCUMENTED: the manual does not say what the output-enable bits
    // (15, 13, 11, 9) and START (bit 0) read as. They read as 0 here. Bits
    // 7-1 are "reserved for chip ID code (presently 0)" and read as 0.
    pub fn read_potgor(&self) -> u16 {
        PotPin::ALL
            .iter()
            .filter(|pin| self.pin_level(**pin))
            .fold(0, |value, pin| value | pin.data_mask())
    }

    /// The value read at POT0DAT (`port` 0) or POT1DAT (`port` 1): the Y
    /// counter in bits 15-8, the X counter in bits 7-0.
    ///
    /// # Panics
    ///
    /// Panics if `port` is greater than 1.
    pub fn read_potdat(&self, port: usize) -> u16 {
        assert!(port < 2, "pot port out of range");
        let x = self.counters[2 * port];
        let y = self.counters[2 * port + 1];
        u16::from(y) << 8 | u16::from(x)
    }

    /// The current logic level of `pin`.
    ///
    /// For an output pin this is the data bit, unless a switch to ground
    /// holds the pin low. For an input pin it is the forced level, or else
    /// whether the capacitor is charged.
    ///
    // UNDOCUMENTED: the manual says the lines have large capacitors and "it
    // can take up to 300 microseconds for the line to change state". This
    // model changes the level at once.
    pub fn pin_level(&self, pin: PotPin) -> bool {
        self.charged[pin.index()]
    }

    /// Advances the pot circuitry by one raster line. The scheduler calls
    /// this once per line, at the same position in every line.
    ///
    /// During the reset interval after START nothing else happens. After it,
    /// each input pin with a potentiometer charges by one line, and each
    /// input pin whose capacitor is below the threshold has its counter
    /// incremented, provided START has been written since reset.
    ///
    /// A potentiometer at [`PotInput::Position`]`(p)` therefore stops its
    /// counter at `p`. A pin held low, or an open pin after a dump, never
    /// charges: its counter keeps counting and wraps past 255.
    ///
    // UNDOCUMENTED: a pin configured as an output is "disconnected from the
    // potentiometer control circuitry". The manual does not say what its
    // counter does. Here it holds its value.
    pub fn line(&mut self) {
        if self.reset_left > 0 {
            self.reset_left -= 1;
            return;
        }
        for pin in PotPin::ALL {
            let i = pin.index();
            if self.is_output(pin) {
                continue;
            }
            if let PotInput::Position(position) = self.inputs[i]
                && !self.charged[i]
            {
                if self.charge_lines[i] >= position {
                    self.charged[i] = true;
                } else {
                    self.charge_lines[i] += 1;
                }
            }
            if self.started && !self.charged[i] {
                self.counters[i] = self.counters[i].wrapping_add(1);
            }
        }
    }

    /// Whether `pin` is configured as an output.
    const fn is_output(&self, pin: PotPin) -> bool {
        self.potgo & pin.output_mask() != 0
    }

    /// Applies everything that sets a capacitor at once: Paula driving the
    /// pin as an output, and a level forced from outside.
    ///
    // UNDOCUMENTED: what wins when Paula and the outside drive a pin to
    // different levels, and whether a forced level overrides the dump during
    // the reset interval. Chosen: a switch to ground always wins (this is
    // the documented button case); otherwise an output pin has Paula's
    // level, and an input pin has the forced level.
    fn settle(&mut self) {
        for pin in PotPin::ALL {
            let i = pin.index();
            let grounded = self.inputs[i] == PotInput::Level(false);
            if self.is_output(pin) {
                self.charged[i] = self.potgo & pin.data_mask() != 0 && !grounded;
            } else if let PotInput::Level(level) = self.inputs[i] {
                self.charged[i] = level;
            }
        }
    }
}

// ----- A saved state -----

impl Pots {
    /// Writes the pot counters and the four pins into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            potgo,
            inputs,
            charged,
            charge_lines,
            counters,
            reset_left,
            started,
            // The board sets it from the television standard.
            reset_lines: _,
        } = self;
        w.u16(*potgo);
        for input in inputs {
            let (kind, value) = match *input {
                PotInput::Open => (0, 0),
                PotInput::Level(level) => (1, u8::from(level)),
                PotInput::Position(position) => (2, position),
            };
            w.u8(kind);
            w.u8(value);
        }
        w.bools(charged);
        w.u8s(charge_lines);
        w.u8s(counters);
        w.u8(*reset_left);
        w.bool(*started);
    }

    /// Reads the pot counters and the four pins from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            potgo,
            inputs,
            charged,
            charge_lines,
            counters,
            reset_left,
            started,
            reset_lines: _,
        } = self;
        *potgo = r.u16()?;
        ensure(*potgo & 0x00FF == 0, "POTGO has bits it does not keep")?;
        for input in inputs {
            *input = match (r.u8()?, r.u8()?) {
                (0, 0) => PotInput::Open,
                (1, 0) => PotInput::Level(false),
                (1, 1) => PotInput::Level(true),
                (2, position) => PotInput::Position(position),
                _ => return Err(StateError::Damaged("a pot pin holds what no pin can")),
            };
        }
        r.bools(charged)?;
        r.u8s(charge_lines)?;
        r.u8s(counters)?;
        *reset_left = r.u8()?;
        *started = r.bool()?;
        Ok(())
    }
}
