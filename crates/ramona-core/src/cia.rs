//! The 8520 Complex Interface Adapter (CIA).
//!
//! An Amiga has two of these chips. Each has two 8-bit ports, two 16-bit
//! interval timers, a 24-bit event counter with an alarm, a serial shift
//! register, an edge-sensitive FLAG input, a PC handshake output and one
//! interrupt request output. [`Cia`] models one chip and knows nothing about
//! what is connected to it: the two chips of the machine differ only in their
//! wiring, which the machine supplies. The wiring that the manual gives for
//! each chip is collected in [`wiring`] as constants.
//!
//! # Sources
//!
//! - **HRM**: Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd edition,
//!   Appendix F, "8520 Complex Interface Adapters". This is the primary
//!   source, and the section headings quoted in the comments below are the
//!   headings of that appendix. The text was read from an OCR copy in which
//!   several tables are damaged: each place where that matters says so and
//!   says how the content was recovered.
//! - **6526 DS**: MOS Technology, "1982 MOS Technology Data Catalog", data
//!   sheet "6526 Complex Interface Adapter (CIA)", pages 2-84 to 2-91. The
//!   6526 is the chip the 8520 was derived from, and most of Appendix F
//!   repeats this data sheet word for word. It is used here only to
//!   cross-check damaged tables and for one detail the HRM leaves out (the
//!   length of the PC pulse); every such use is marked.
//!
//! Where the 8520 differs from the 6526, as far as these two documents show:
//!
//! - The time-of-day clock of the 6526 (four BCD registers: tenths, seconds,
//!   minutes, hours with AM/PM) is a plain 24-bit binary counter of positive
//!   edges on the TOD pin in the 8520 (HRM, "Time of Day Clock"). Register 11,
//!   the hours register of the 6526, is "not used" in the 8520.
//! - Bit 7 of control register A selects 50 Hz or 60 Hz on the TOD pin in the
//!   6526. In the 8520 it is unused (HRM, "Control Registers").
//! - The HRM adds a sentence the 6526 data sheet does not have: in one-shot
//!   mode a write to the high byte of a timer loads the counter and starts
//!   the timer regardless of the start bit (HRM, "One-shot/continuous").
//!
//! # Time
//!
//! The chip is clocked by its 02 input, which the Amiga connects to the E
//! clock of the processor: one tenth of the processor clock (HRM, "Clock
//! Input"). [`Cia::tick`] is one cycle of that clock. Register accesses and
//! changes on the input pins happen between ticks and take effect at once.
//! The state seen after the k-th call of `tick` is the state of the chip
//! during cycle k.
//!
//! [`Cia::advance`] runs many cycles at once with exactly the result of the
//! same number of ticks, and [`Cia::cycles_until_event`] tells the machine how
//! far it may skip ahead.
//!
//! # What the manual does not determine
//!
//! The HRM describes what the chip does, but rarely on which clock cycle.
//! Every choice made here without support in the text is marked with an
//! `UNDOCUMENTED:` comment at the place where it is implemented. Each one is
//! the simplest behaviour consistent with the text, and each is meant to be
//! settled later by a test program on a real machine.
//!
//! # Pins
//!
//! Levels are `bool` or bits of a `u8`, with `true` and 1 for a high level.
//! The interrupt output is the exception: [`Cia::irq`] returns `true` while
//! the chip requests an interrupt, which on the real pin is a low level.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

pub mod wiring;

/// Register numbers: the value on the four register select lines RS3-RS0.
///
/// HRM, "Chip Register Map". The names are the manual's.
pub mod reg {
    /// Peripheral data register A.
    pub const PRA: u8 = 0x0;
    /// Peripheral data register B.
    pub const PRB: u8 = 0x1;
    /// Data direction register A.
    pub const DDRA: u8 = 0x2;
    /// Data direction register B.
    pub const DDRB: u8 = 0x3;
    /// Timer A low byte.
    pub const TALO: u8 = 0x4;
    /// Timer A high byte.
    pub const TAHI: u8 = 0x5;
    /// Timer B low byte.
    pub const TBLO: u8 = 0x6;
    /// Timer B high byte.
    pub const TBHI: u8 = 0x7;
    /// Event counter bits 7-0 ("LSB event").
    pub const TODLO: u8 = 0x8;
    /// Event counter bits 15-8.
    pub const TODMID: u8 = 0x9;
    /// Event counter bits 23-16 ("MSB event").
    pub const TODHI: u8 = 0xA;
    /// Not used ("No connect" in the register map).
    pub const UNUSED: u8 = 0xB;
    /// Serial data register.
    pub const SDR: u8 = 0xC;
    /// Interrupt control register.
    pub const ICR: u8 = 0xD;
    /// Control register A.
    pub const CRA: u8 = 0xE;
    /// Control register B.
    pub const CRB: u8 = 0xF;
}

/// Bits of the interrupt control register.
///
/// HRM, "Interrupt Control Register (ICR)", tables "READ INTERRUPT CONTROL
/// REGISTER" and "WRITE INTERRUPT CONTROL MASK". In the OCR text the column
/// for D0 (TA) has slipped below both tables; the order of the five sources
/// is confirmed by the list at the head of the section and by the manual's
/// own example, which enables "the Timer A interrupt" with the value
/// `%10000001`.
pub mod icr {
    /// Underflow of timer A.
    pub const TA: u8 = 0x01;
    /// Underflow of timer B.
    pub const TB: u8 = 0x02;
    /// The event counter has reached the alarm value.
    pub const ALRM: u8 = 0x04;
    /// Serial port: a byte has been received, or the byte has been sent.
    pub const SP: u8 = 0x08;
    /// A negative edge on the FLAG pin.
    pub const FLG: u8 = 0x10;
    /// On read: the IR bit, set while the chip requests an interrupt.
    pub const IR: u8 = 0x80;
    /// On write: the set/clear bit. 1 sets the mask bits written as 1, 0
    /// clears them.
    pub const SET_CLEAR: u8 = 0x80;
    /// The five interrupt sources together.
    pub const SOURCES: u8 = 0x1F;
}

/// Bits of the two control registers.
///
/// HRM, "Control Registers". In the OCR text the bit table of control
/// register A has lost its column of bit numbers and the leading "1 =" of
/// several rows, and the row for bit 7 of control register B is garbled. The
/// assignment used here is the one that all the readable parts agree on: the
/// table "BITMAP OF REGISTER CRA" (columns, from bit 7 down: unused, SPMODE,
/// INMODE, LOAD, RUNMODE, OUTMODE, PBON, START), the intact bit table of
/// control register B, the table "BITMAP OF REGISTER CRB" (ALARM in the top
/// column, "0=TOD, 1=Alarm"), and the same tables in the 6526 DS.
pub mod cr {
    /// Both registers, bit 0: 1 starts the timer, 0 stops it.
    pub const START: u8 = 0x01;
    /// Both registers, bit 1: 1 puts the timer output on PB6 (timer A) or
    /// PB7 (timer B).
    pub const PBON: u8 = 0x02;
    /// Both registers, bit 2: the timer output is 1 = toggle, 0 = pulse.
    pub const OUTMODE: u8 = 0x04;
    /// Both registers, bit 3: 1 = one-shot, 0 = continuous.
    pub const RUNMODE: u8 = 0x08;
    /// Both registers, bit 4: writing 1 loads the latch into the counter.
    /// A strobe: nothing is stored and the bit always reads 0.
    pub const LOAD: u8 = 0x10;
    /// Control register A, bit 5: timer A counts 1 = positive CNT
    /// transitions, 0 = 02 pulses.
    pub const CRA_INMODE: u8 = 0x20;
    /// Control register A, bit 6: serial port is 1 = output, 0 = input.
    pub const CRA_SPMODE: u8 = 0x40;
    /// Control register B, bits 6 and 5: what timer B counts.
    pub const CRB_INMODE_MASK: u8 = 0x60;
    /// Timer B counts 02 pulses.
    pub const CRB_INMODE_CLOCK: u8 = 0x00;
    /// Timer B counts positive CNT transitions.
    pub const CRB_INMODE_CNT: u8 = 0x20;
    /// Timer B counts timer A underflows.
    pub const CRB_INMODE_TA: u8 = 0x40;
    /// Timer B counts timer A underflows while CNT is high.
    pub const CRB_INMODE_TA_CNT: u8 = 0x60;
    /// Control register B, bit 7: writes to the event counter registers set
    /// 1 = the alarm, 0 = the counter.
    pub const CRB_ALARM: u8 = 0x80;
}

/// The bits of control register A that are stored. Bit 7 is unused: "All
/// unused register bits are unaffected by a write and forced to 0 on a read"
/// (HRM, below "BITMAP OF REGISTER CRA"). Bit 4 is the LOAD strobe.
const CRA_STORED: u8 = 0x6F;
/// The bits of control register B that are stored: all but the LOAD strobe.
const CRB_STORED: u8 = 0xEF;

/// PB6 carries the output of timer A, PB7 that of timer B (HRM, "PB
/// on/off").
const PB6: u8 = 0x40;
const PB7: u8 = 0x80;

/// The event counter is 24 bits wide (HRM, "Time of Day Clock").
const TOD_MASK: u32 = 0x00FF_FFFF;

/// Value of the PC countdown right after an access to port B. See
/// [`Cia::pc_output`].
const PC_START: u8 = 4;
/// Value of the PC countdown during the cycle in which PC is low.
const PC_LOW: u8 = 1;

/// What the chip puts on the eight pins of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortOutput {
    /// The level of each pin as far as the chip determines it. A pin that
    /// the chip does not drive is given as 1, the level its pull-up gives it
    /// when nothing outside drives it either (HRM, "I/O Ports": "Ports A and
    /// B have passive pull-up devices").
    pub levels: u8,
    /// 1 for each pin the chip drives: the pins set as outputs in the data
    /// direction register, and for port B also PB6 and PB7 while they carry
    /// a timer output.
    pub driven: u8,
}

/// One interval timer.
///
/// HRM, "Interval Timers": "a 16-bit read-only timer counter and a 16-bit
/// write-only timer latch".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timer {
    counter: u16,
    latch: u16,
    /// The toggle output: flips on every underflow.
    toggle: bool,
    /// The pulse output: high for one cycle after an underflow.
    pulse: bool,
}

impl Timer {
    /// One count pulse. Returns `true` if the timer underflowed.
    ///
    /// HRM, "Interrupt Control Register": "Underflow from Timer A (timer
    /// counts down past 0)", and "One-shot/continuous": the timer counts
    /// "from the latched value to zero", generates an interrupt and reloads
    /// the latched value.
    ///
    /// UNDOCUMENTED: the two sentences leave open whether the underflow
    /// belongs to the count pulse that brings the counter to zero or to the
    /// next one. "Counts down past 0" is taken literally: the pulse that
    /// finds the counter at zero is the underflow, and it reloads the
    /// counter in place of decrementing it. A timer with the latch value N
    /// therefore underflows every N + 1 count pulses, and with the latch
    /// value 0 on every pulse.
    fn count(&mut self) -> bool {
        if self.counter == 0 {
            self.counter = self.latch;
            // UNDOCUMENTED: the toggle output flips on every underflow,
            // whether or not it is selected (OUTMODE) or visible (PBON). The
            // HRM describes the outputs only as seen on the pin.
            self.toggle = !self.toggle;
            self.pulse = true;
            true
        } else {
            self.counter -= 1;
            false
        }
    }

    /// The level of the timer output for the given control register.
    fn output(&self, control: u8) -> bool {
        if control & cr::OUTMODE != 0 {
            self.toggle
        } else {
            self.pulse
        }
    }

    /// Starts the timer if it is stopped.
    ///
    /// HRM, "Toggle/pulse": "The toggle output is set high whenever the
    /// timer is started".
    ///
    /// UNDOCUMENTED: "started" is taken as the start bit going from 0 to 1.
    /// Writing 1 to a start bit that is already 1 leaves the toggle output
    /// alone.
    fn start(&mut self, control: &mut u8) {
        if *control & cr::START == 0 {
            *control |= cr::START;
            self.toggle = true;
        }
    }

    /// A write to the high byte of the timer.
    fn write_high(&mut self, control: &mut u8, value: u8) {
        self.latch = (self.latch & 0x00FF) | (u16::from(value) << 8);
        if *control & cr::RUNMODE != 0 {
            // HRM, "One-shot/continuous": "In one-shot mode, a write to
            // timer-high (register 5 for timer A, register 7 for Timer B)
            // will transfer the timer latch to the counter and initiate
            // counting regardless of the start bit."
            //
            // UNDOCUMENTED: "initiate counting" is modelled as setting the
            // start bit, so that the bit reads back as 1 until the
            // underflow clears it, and the toggle output goes high as for
            // any other start.
            self.counter = self.latch;
            self.start(control);
        } else if *control & cr::START == 0 {
            // HRM, "Input Modes": "The timer latch is loaded into the timer
            // ... following a write to the high byte of the prescalar while
            // the timer is stopped. If the timer is running, a write to the
            // high byte will load the timer latch but not the counter."
            self.counter = self.latch;
        }
    }

    /// A write to the control register of the timer: the parts that both
    /// timers share. `old` is the stored register before the write.
    fn write_control(&mut self, old: u8, value: u8) {
        if value & cr::LOAD != 0 {
            // HRM, "Force load": "A strobe bit allows the timer latch to be
            // loaded into the timer counter at any time, whether the timer
            // is running or not."
            self.counter = self.latch;
        }
        if old & cr::START == 0 && value & cr::START != 0 {
            // See `start` for the source and the open point.
            self.toggle = true;
        }
    }
}

/// One 8520.
///
/// The state is plain data: no allocation, no pointers, nothing outside the
/// struct. Two chips that compare equal behave identically from then on.
///
/// The fields include the levels last given for the input pins, so that the
/// chip can detect edges and answer reads of its ports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cia {
    /// Peripheral data registers: what the chip drives on output pins.
    pra: u8,
    prb: u8,
    /// Data direction registers: 1 = output.
    ddra: u8,
    ddrb: u8,
    /// Levels the outside world puts on the port pins.
    pa_in: u8,
    pb_in: u8,

    timer_a: Timer,
    timer_b: Timer,
    /// Control registers, stored bits only.
    cra: u8,
    crb: u8,

    /// The event counter, 24 bits.
    tod: u32,
    /// The alarm value, 24 bits.
    alarm: u32,
    /// The value captured for reading while `tod_latched`.
    tod_latch: u32,
    tod_latched: bool,
    /// The counter is stopped between a write of its high byte and a write
    /// of its low byte.
    tod_stopped: bool,

    /// Serial data register.
    sdr: u8,
    /// Serial shift register.
    shift: u8,
    /// Bits shifted in or out of the current byte so far, 0 to 7.
    shift_count: u8,
    /// Output mode: a byte is in the shift register and being sent.
    sending: bool,
    /// Output mode: the serial data register holds a byte that has not been
    /// moved to the shift register yet.
    sdr_pending: bool,
    /// Output mode: the level of the last data bit put on SP.
    sp_out: bool,
    /// The level the chip puts on CNT. High whenever the chip does not pull
    /// the pin low.
    cnt_out: bool,
    /// Levels the outside world puts on CNT and SP.
    cnt_in: bool,
    sp_in: bool,

    /// Interrupt data register: bits 4-0 are the sources, bit 7 is IR.
    icr_data: u8,
    /// Interrupt mask register, bits 4-0.
    icr_mask: u8,

    /// Countdown for the PC pulse: 0 when idle.
    pc_timer: u8,
}

impl Default for Cia {
    fn default() -> Self {
        Self::new()
    }
}

impl Cia {
    /// A chip at power-on: the reset state, with every input pin high.
    ///
    /// The reset state is the one the HRM gives under "RES - reset input":
    /// "A low on the RES pin resets all internal registers. The port pins
    /// are set as inputs and port registers to zero (although a read of the
    /// ports will return all highs because of passive pull-ups). The timer
    /// control registers are set to zero and the timer latches to all ones.
    /// All other registers are reset to zero." In detail:
    ///
    /// - both data direction registers 0 (all pins inputs), both peripheral
    ///   data registers 0;
    /// - both control registers 0: timers stopped, continuous mode, counting
    ///   02 pulses, no timer output on port B, serial port in input mode,
    ///   writes to the event counter registers set the counter;
    /// - both timer latches `$FFFF`; the toggle outputs low ("set low by
    ///   RES", HRM, "Toggle/pulse");
    /// - event counter 0 and alarm 0, serial data register 0, interrupt
    ///   mask 0, no interrupt pending, IRQ inactive, PC high.
    ///
    /// UNDOCUMENTED: the timer counters are taken to be among the "other
    /// registers" and are reset to 0, not to the latch value. A timer
    /// started without a write to its registers therefore underflows on its
    /// first count pulse and continues with `$FFFF`.
    ///
    /// UNDOCUMENTED: after a reset the event counter runs (it is not in the
    /// stopped state that a write of its high byte causes) and is not
    /// latched for reading. The serial port is idle with no bit received,
    /// and the SP output level for output mode is low, as "reset to zero"
    /// suggests.
    ///
    /// The input pins start high because that is the level of an unconnected
    /// pin: the ports have pull-ups (see above), "the TOD pin has a passive
    /// pull-up on it" (HRM, "Time of Day Clock"), and CNT and SP are
    /// open-drain lines that need a pull-up to work at all (HRM,
    /// "Bidirectional Feature").
    #[must_use]
    pub const fn new() -> Self {
        let timer = Timer {
            counter: 0,
            latch: 0xFFFF,
            toggle: false,
            pulse: false,
        };
        Self {
            pra: 0,
            prb: 0,
            ddra: 0,
            ddrb: 0,
            pa_in: 0xFF,
            pb_in: 0xFF,
            timer_a: timer,
            timer_b: timer,
            cra: 0,
            crb: 0,
            tod: 0,
            alarm: 0,
            tod_latch: 0,
            tod_latched: false,
            tod_stopped: false,
            sdr: 0,
            shift: 0,
            shift_count: 0,
            sending: false,
            sdr_pending: false,
            sp_out: false,
            cnt_out: true,
            cnt_in: true,
            sp_in: true,
            icr_data: 0,
            icr_mask: 0,
            pc_timer: 0,
        }
    }

    /// A low level on the RES pin: puts the chip into the reset state
    /// described at [`Cia::new`].
    ///
    /// The levels on the input pins belong to the outside world and are
    /// kept. No edge is seen on any input by the reset itself.
    pub fn reset(&mut self) {
        *self = Self {
            pa_in: self.pa_in,
            pb_in: self.pb_in,
            cnt_in: self.cnt_in,
            sp_in: self.sp_in,
            ..Self::new()
        };
    }

    // ------------------------------------------------------------------
    // Register access
    // ------------------------------------------------------------------

    /// Reads a register, with the side effects a read has on the chip.
    ///
    /// Only the low four bits of `reg` are used: the chip has four register
    /// select lines. Side effects:
    ///
    /// - reading the interrupt control register clears it and releases the
    ///   interrupt request;
    /// - reading the high byte of the event counter latches the counter for
    ///   reading, and reading the low byte releases the latch;
    /// - reading port B starts the PC pulse.
    ///
    /// Everything else is as [`Cia::peek`] describes.
    pub fn read(&mut self, reg: u8) -> u8 {
        let value = self.peek(reg);
        match reg & 0x0F {
            reg::PRB => self.port_b_accessed(),
            reg::TODHI => {
                // HRM, "Time of Day Clock": "All TOD registers latch on a
                // read of MSB event and remain latched until after a read of
                // LSB event. The TOD clock continues to count when the
                // output registers are latched."
                //
                // UNDOCUMENTED: a second read of the high byte while the
                // registers are already latched does not capture a new
                // value: they "remain latched".
                if !self.tod_latched {
                    self.tod_latch = self.tod;
                    self.tod_latched = true;
                }
            }
            reg::TODLO => self.tod_latched = false,
            reg::ICR => {
                // HRM, "Interrupt Control Register": "When you read the DATA
                // register, its contents are cleared (set to 0), and the IRQ
                // line returns to a high state."
                self.icr_data = 0;
            }
            _ => {}
        }
        value
    }

    /// The value a read of a register would return, without any side effect.
    ///
    /// Meant for debuggers and tests. Only the low four bits of `reg` are
    /// used.
    ///
    /// - `PRA`, `PRB`: the levels on the port pins, see
    ///   [`Cia::port_a_pins`].
    /// - `DDRA`, `DDRB`: the register as written.
    /// - `TALO` to `TBHI`: the timer counters, not the latches (HRM,
    ///   "Interval Timers": "data read from the timer is the present
    ///   contents of the timer counter").
    /// - `TODLO` to `TODHI`: the event counter, or its latched copy during a
    ///   read sequence; never the alarm (HRM, "Time of Day Clock": "The
    ///   alarm is write-only; any read of a TOD address will read time
    ///   regardless of the state of the ALARM access bit").
    /// - `SDR`: the serial data register.
    /// - `ICR`: the interrupt data register, bits 6 and 5 always 0.
    /// - `CRA`, `CRB`: the control register; the LOAD bit and the unused
    ///   bit 7 of `CRA` read 0.
    #[must_use]
    pub fn peek(&self, reg: u8) -> u8 {
        let tod = if self.tod_latched {
            self.tod_latch
        } else {
            self.tod
        };
        match reg & 0x0F {
            reg::PRA => self.port_a_pins(),
            reg::PRB => self.port_b_pins(),
            reg::DDRA => self.ddra,
            reg::DDRB => self.ddrb,
            reg::TALO => self.timer_a.counter.to_le_bytes()[0],
            reg::TAHI => self.timer_a.counter.to_le_bytes()[1],
            reg::TBLO => self.timer_b.counter.to_le_bytes()[0],
            reg::TBHI => self.timer_b.counter.to_le_bytes()[1],
            reg::TODLO => tod.to_le_bytes()[0],
            reg::TODMID => tod.to_le_bytes()[1],
            reg::TODHI => tod.to_le_bytes()[2],
            // UNDOCUMENTED: register 11 is "not used" (HRM, address maps)
            // and "No connect" (HRM, "Chip Register Map"); what a read
            // returns is not stated. It reads 0 here, as unused bits of the
            // control registers are "forced to 0 on a read".
            reg::UNUSED => 0,
            reg::SDR => self.sdr,
            reg::ICR => self.icr_data,
            reg::CRA => self.cra,
            _ => self.crb,
        }
    }

    /// Writes a register.
    ///
    /// Only the low four bits of `reg` are used. See the register constants
    /// in [`reg`], [`icr`] and [`cr`], and the comments in this function for
    /// what each write does.
    pub fn write(&mut self, reg: u8, value: u8) {
        match reg & 0x0F {
            reg::PRA => self.pra = value,
            reg::PRB => {
                self.prb = value;
                self.port_b_accessed();
            }
            reg::DDRA => self.ddra = value,
            reg::DDRB => self.ddrb = value,
            // HRM, "Interval Timers": "Data written to the timer is latched
            // into the timer latch". Only a write to the high byte can also
            // load the counter.
            reg::TALO => self.timer_a.latch = (self.timer_a.latch & 0xFF00) | u16::from(value),
            reg::TAHI => self.timer_a.write_high(&mut self.cra, value),
            reg::TBLO => self.timer_b.latch = (self.timer_b.latch & 0xFF00) | u16::from(value),
            reg::TBHI => self.timer_b.write_high(&mut self.crb, value),
            reg::TODLO => self.write_tod(0, value),
            reg::TODMID => self.write_tod(1, value),
            reg::TODHI => self.write_tod(2, value),
            // UNDOCUMENTED: a write to the unused register 11 does nothing.
            reg::UNUSED => {}
            reg::SDR => {
                self.sdr = value;
                // HRM, "Output Mode": "Transmission will start following a
                // write to the serial data register."
                //
                // UNDOCUMENTED: in input mode a write only stores the value,
                // which the next received byte replaces. It is not kept as a
                // byte to send when the port is switched to output mode
                // later.
                if self.cra & cr::CRA_SPMODE != 0 {
                    self.sdr_pending = true;
                }
            }
            reg::ICR => self.write_icr_mask(value),
            reg::CRA => self.write_cra(value),
            _ => self.write_crb(value),
        }
    }

    /// A write to one byte of the event counter or of the alarm.
    fn write_tod(&mut self, byte: u32, value: u8) {
        let shift = byte * 8;
        let merge = |old: u32| (old & !(0xFF << shift)) | (u32::from(value) << shift);
        if self.crb & cr::CRB_ALARM != 0 {
            // HRM, "Control Register B", bit 7: 1 = "writing to TOD
            // registers sets Alarm". (The row is garbled in the OCR text;
            // see the note at `cr`.)
            //
            // UNDOCUMENTED: a write to the alarm does not stop or restart
            // the counter. The reason the HRM gives for stopping ("This
            // assures that TOD will always start at the desired time")
            // concerns setting the counter only.
            self.alarm = merge(self.alarm);
            return;
        }
        self.tod = merge(self.tod);
        // HRM, "Time of Day Clock": "TOD is automatically stopped whenever a
        // write to the register occurs. The clock will not start again until
        // after a write to the LSB event register."
        //
        // UNDOCUMENTED: "the register" does not say which one. The 6526 DS
        // has the same sentence with "the Hours register", the most
        // significant one, and the HRM's own sentence on reading names "MSB
        // event" at the matching place. So a write of the high byte stops
        // the counter, a write of the low byte starts it, and a write of the
        // middle byte does neither.
        match byte {
            2 => self.tod_stopped = true,
            0 => self.tod_stopped = false,
            _ => {}
        }
        // UNDOCUMENTED: writing the counter or the alarm so that the two
        // become equal does not raise the alarm interrupt. See `pulse_tod`.
    }

    /// A write to the interrupt mask.
    ///
    /// HRM, "Interrupt Control Register": "If bit 7 is a 1, then any bit 6-0
    /// in your own mask byte which is set to a 1 sets the corresponding bit
    /// in the MASK register. ... If bit 7 is a 0, then any bit 6-0 in your
    /// own mask byte which is set to a 1 clears the corresponding bit in the
    /// MASK register." Bits 6 and 5 have no source behind them ("x" in the
    /// table "WRITE INTERRUPT CONTROL MASK") and are not stored.
    fn write_icr_mask(&mut self, value: u8) {
        let bits = value & icr::SOURCES;
        if value & icr::SET_CLEAR != 0 {
            self.icr_mask |= bits;
        } else {
            self.icr_mask &= !bits;
        }
        // UNDOCUMENTED: the HRM says that "any interrupt that is enabled by
        // a 1-bit in that position in the MASK will set the IR bit", which
        // covers a source that fires while enabled. It does not say what
        // happens when a source has fired while disabled and its mask bit is
        // set afterwards, before the data register is read. Here that sets
        // the IR bit too: the 6526 DS words the condition as a state ("In
        // order for an interrupt flag to set IR and generate an Interrupt
        // Request, the corresponding MASK bit must be set"). Clearing a mask
        // bit never clears IR: only a read of the data register does.
        self.update_ir();
    }

    fn write_cra(&mut self, value: u8) {
        let old = self.cra;
        self.cra = value & CRA_STORED;
        self.timer_a.write_control(old, value);
        if (old ^ value) & cr::CRA_SPMODE != 0 {
            // UNDOCUMENTED: the HRM does not say what a change of the serial
            // port mode does to a byte that is partly shifted. Here the
            // change abandons it: the bit count starts again at 0, a byte
            // waiting to be sent is dropped, and the chip releases CNT. The
            // level of the last data bit sent is kept and appears on SP
            // again when the port returns to output mode.
            //
            // The bit count is cleared on both sides of releasing CNT: if
            // that release is a positive transition of the pin, the input
            // shifter must neither complete an old byte with it nor count
            // it towards a new one.
            self.sending = false;
            self.sdr_pending = false;
            self.shift_count = 0;
            self.set_cnt_out(true);
            self.shift_count = 0;
        }
    }

    fn write_crb(&mut self, value: u8) {
        let old = self.crb;
        self.crb = value & CRB_STORED;
        self.timer_b.write_control(old, value);
    }

    // ------------------------------------------------------------------
    // Ports
    // ------------------------------------------------------------------

    /// Sets the levels that the outside world puts on PA7-PA0.
    ///
    /// Give 1 for a pin that nothing outside drives: the pull-up holds it
    /// high. Bits for pins the chip drives are remembered but have no effect
    /// while the chip drives them.
    pub fn set_port_a_inputs(&mut self, levels: u8) {
        self.pa_in = levels;
    }

    /// Sets the levels that the outside world puts on PB7-PB0. See
    /// [`Cia::set_port_a_inputs`].
    pub fn set_port_b_inputs(&mut self, levels: u8) {
        self.pb_in = levels;
    }

    /// For a chip from a saved state: says which pins nothing outside drives.
    /// The pull-ups hold them high: the pins of port A and port B whose bits
    /// are set in `port_a` and `port_b`, and CNT and SP if `serial` is set.
    pub(crate) fn release_inputs(&mut self, port_a: u8, port_b: u8, serial: bool) {
        self.pa_in |= port_a;
        self.pb_in |= port_b;
        if serial {
            self.sp_in = true;
            self.cnt_in = true;
        }
    }

    /// What the chip puts on PA7-PA0.
    ///
    /// HRM, "I/O Ports": "If a bit in the DDR is set to a 1, the
    /// corresponding bit position in the PR becomes an output."
    #[must_use]
    pub fn port_a_output(&self) -> PortOutput {
        PortOutput {
            levels: self.pra | !self.ddra,
            driven: self.ddra,
        }
    }

    /// What the chip puts on PB7-PB0.
    ///
    /// As port A, and in addition HRM, "PB on/off": "A control bit allows
    /// the timer output to appear on a port B output line (PB6 for timer A
    /// and PB7 for timer B). This function overrides the DDRB control bit
    /// and forces the appropriate PB line to become an output."
    #[must_use]
    pub fn port_b_output(&self) -> PortOutput {
        let mut levels = self.prb;
        let mut driven = self.ddrb;
        if self.cra & cr::PBON != 0 {
            driven |= PB6;
            levels &= !PB6;
            if self.timer_a.output(self.cra) {
                levels |= PB6;
            }
        }
        if self.crb & cr::PBON != 0 {
            driven |= PB7;
            levels &= !PB7;
            if self.timer_b.output(self.crb) {
                levels |= PB7;
            }
        }
        PortOutput {
            levels: levels | !driven,
            driven,
        }
    }

    /// The levels on the pins PA7-PA0: what a read of `PRA` returns.
    ///
    /// HRM, "I/O Ports": "When you READ a PR register, you read the actual
    /// current state of the I/O pins (PA0-PA7, PB0-PB7), regardless of
    /// whether you have set them to be inputs or outputs."
    ///
    /// A pin the chip drives has the level the chip gives it; any other pin
    /// has the level given with [`Cia::set_port_a_inputs`]. An outside
    /// device that overpowers an output of the chip is not modelled.
    #[must_use]
    pub fn port_a_pins(&self) -> u8 {
        let out = self.port_a_output();
        (out.levels & out.driven) | (self.pa_in & !out.driven)
    }

    /// The levels on the pins PB7-PB0: what a read of `PRB` returns. See
    /// [`Cia::port_a_pins`]. While a timer output is switched onto PB6 or
    /// PB7, that pin shows the timer output.
    #[must_use]
    pub fn port_b_pins(&self) -> u8 {
        let out = self.port_b_output();
        (out.levels & out.driven) | (self.pb_in & !out.driven)
    }

    /// A read or a write of port B: starts the PC pulse.
    fn port_b_accessed(&mut self) {
        // UNDOCUMENTED: an access while an earlier pulse is still pending or
        // active starts the countdown again from the new access.
        self.pc_timer = PC_START;
    }

    /// The level of the PC output: `false` while the handshake pulse is
    /// active (low).
    ///
    /// HRM, "Handshaking": "PC will go low on the third cycle after a port B
    /// access." The HRM does not say for how long. The 6526 DS says "PC will
    /// go low for one cycle following a read or write of PORT B", and the
    /// one cycle is taken from there.
    ///
    /// UNDOCUMENTED: counted in calls of [`Cia::tick`] after the access, PC
    /// is high after the first and second, low after the third, and high
    /// again after the fourth. Whether the real chip counts the cycle of the
    /// access itself is not determined by the text.
    #[must_use]
    pub fn pc_output(&self) -> bool {
        self.pc_timer != PC_LOW
    }

    // ------------------------------------------------------------------
    // Interrupts
    // ------------------------------------------------------------------

    /// The interrupt request output: `true` while the chip requests an
    /// interrupt (the IRQ pin is then low).
    ///
    /// This is a level. It follows the IR bit of the interrupt data
    /// register: set when an enabled source fires, cleared by a read of the
    /// register (HRM, "Interrupt Control Register").
    #[must_use]
    pub fn irq(&self) -> bool {
        self.icr_data & icr::IR != 0
    }

    /// An interrupt source fires.
    ///
    /// HRM, "Interrupt Control Register": "Any interrupt will set the
    /// corresponding bit in the DATA register. Any interrupt that is enabled
    /// by a 1-bit in that position in the MASK will set the IR bit (MSB) of
    /// the DATA register and bring the IRQ pin low."
    ///
    /// UNDOCUMENTED: there is no delay between the event and the IRQ pin:
    /// the bit, IR and the pin change in the same cycle as the underflow,
    /// edge or shift that causes them.
    fn raise(&mut self, source: u8) {
        self.icr_data |= source;
        self.update_ir();
    }

    fn update_ir(&mut self) {
        if self.icr_data & self.icr_mask != 0 {
            self.icr_data |= icr::IR;
        }
    }

    /// A negative edge on the FLAG pin.
    ///
    /// HRM, "Handshaking": "Any negative transition on FLAG will set the
    /// FLAG interrupt bit." The pin has no other function, so the chip only
    /// needs to be told about the edges.
    pub fn pulse_flag(&mut self) {
        self.raise(icr::FLG);
    }

    // ------------------------------------------------------------------
    // Event counter (TOD)
    // ------------------------------------------------------------------

    /// A positive edge on the TOD pin.
    ///
    /// HRM, "Time of Day Clock": "TOD consists of a 24-bit binary counter.
    /// Positive edge transitions on this pin cause the binary counter to
    /// increment." The counter wraps from `$FFFFFF` to 0. Edges are ignored
    /// while the counter is stopped by a write (see [`Cia::write`]).
    ///
    /// "A programmable alarm is provided for generating an interrupt at a
    /// desired time."
    ///
    /// UNDOCUMENTED: the HRM does not say when counter and alarm are
    /// compared. Here they are compared once after each increment, and the
    /// alarm interrupt is raised when the new count equals the alarm value.
    /// Nothing else raises it: not a write that makes the two equal, and not
    /// the reset state, in which both are 0.
    pub fn pulse_tod(&mut self) {
        if self.tod_stopped {
            return;
        }
        self.tod = (self.tod + 1) & TOD_MASK;
        if self.tod == self.alarm {
            self.raise(icr::ALRM);
        }
    }

    // ------------------------------------------------------------------
    // Serial port, CNT and SP
    // ------------------------------------------------------------------

    /// Sets the level that the outside world puts on the CNT pin.
    ///
    /// CNT is an open-drain line (HRM, "Bidirectional Feature": "Both CNT
    /// and SP outputs are open drain"): the pin is high only if neither the
    /// outside world nor the chip pulls it low. A change of this input from
    /// low to high is a positive transition of the pin unless the chip
    /// itself holds the pin low (serial port in output mode, clock low).
    ///
    /// A positive transition of the pin
    ///
    /// - shifts one bit from SP into the shift register when the serial port
    ///   is in input mode (HRM, "Input Mode"),
    /// - is one count pulse for timer A or timer B when the timer is started
    ///   and set to count CNT (HRM, "Input Modes").
    ///
    /// UNDOCUMENTED: the transition acts at once, at the moment of this
    /// call, not at the next clock cycle. The real chip must synchronise CNT
    /// to its clock somehow; the HRM gives no figures.
    pub fn set_cnt(&mut self, level: bool) {
        let before = self.cnt_pin();
        self.cnt_in = level;
        self.cnt_pin_changed(before);
    }

    /// Sets the level that the outside world puts on the SP pin.
    ///
    /// The level is sampled at each positive transition of CNT while the
    /// serial port is in input mode. SP is open drain like CNT.
    pub fn set_sp(&mut self, level: bool) {
        self.sp_in = level;
    }

    /// The level the chip puts on the open-drain SP pin: `false` when the
    /// chip pulls the pin low, `true` when it leaves the pin alone.
    ///
    /// In input mode the chip never pulls SP low. In output mode SP carries
    /// the data bits, most significant bit first, and "will remain at the
    /// level of the last data bit transmitted" (HRM, "Output Mode").
    ///
    /// UNDOCUMENTED: before the first bit has been sent after a reset, the
    /// level in output mode is low (see [`Cia::new`]). The HRM's keyboard
    /// chapter has the processor acknowledge a key "by pulsing the SP line
    /// low then high" without saying how; switching the port to output mode
    /// and back does that under this choice.
    #[must_use]
    pub fn sp_output(&self) -> bool {
        self.cra & cr::CRA_SPMODE == 0 || self.sp_out
    }

    /// The level the chip puts on the open-drain CNT pin: `false` when the
    /// chip pulls the pin low, `true` when it leaves the pin alone.
    ///
    /// The chip pulls CNT low only as the shift clock in output mode. "If no
    /// further data is to be transmitted after the eighth CNT pulse, CNT
    /// will return high" (HRM, "Output Mode").
    #[must_use]
    pub fn cnt_output(&self) -> bool {
        self.cnt_out
    }

    /// The level on the CNT pin: the wired AND of the outside and the chip.
    fn cnt_pin(&self) -> bool {
        self.cnt_in && self.cnt_out
    }

    /// The level on the SP pin.
    fn sp_pin(&self) -> bool {
        self.sp_in && self.sp_output()
    }

    fn set_cnt_out(&mut self, level: bool) {
        let before = self.cnt_pin();
        self.cnt_out = level;
        self.cnt_pin_changed(before);
    }

    /// Acts on a positive transition of the CNT pin, if there was one.
    ///
    /// UNDOCUMENTED: the timers and the input shifter look at the pin, so
    /// they also see the shift clock that the chip itself puts on CNT in
    /// output mode. The HRM speaks of "positive CNT transitions" and of
    /// "the CNT pin" without separating the two cases.
    ///
    /// This function can re-enter itself through a timer A underflow that
    /// clocks the serial output. That ends after one step: a positive
    /// transition means the chip was not pulling CNT low, so the only change
    /// the serial output can make next is to pull it low, which is not a
    /// positive transition.
    fn cnt_pin_changed(&mut self, before: bool) {
        if before || !self.cnt_pin() {
            return;
        }
        if self.cra & cr::CRA_SPMODE == 0 {
            self.shift_in();
        }
        if self.cra & (cr::START | cr::CRA_INMODE) == (cr::START | cr::CRA_INMODE) {
            self.count_a();
        }
        if self.crb & (cr::START | cr::CRB_INMODE_MASK) == (cr::START | cr::CRB_INMODE_CNT) {
            self.count_b();
        }
    }

    /// Input mode: one positive transition of CNT.
    ///
    /// HRM, "Input Mode": "data on the SP pin is shifted into the shift
    /// register on the rising edge of the signal applied to the CNT pin.
    /// After eight CNT pulses, the data in the shift register is dumped into
    /// the serial data register and an interrupt is generated." The first
    /// bit received becomes bit 7: "SDR data is shifted out MSB first.
    /// Serial input data should appear in this same format."
    fn shift_in(&mut self) {
        self.shift = (self.shift << 1) | u8::from(self.sp_pin());
        self.shift_count += 1;
        if self.shift_count == 8 {
            self.shift_count = 0;
            self.sdr = self.shift;
            self.raise(icr::SP);
        }
    }

    /// Output mode: one underflow of timer A.
    ///
    /// HRM, "Output Mode": "Timer A is used as the baud rate generator. Data
    /// is shifted out on the SP pin at 1/2 the underflow rate of Timer A."
    /// "The clock signal derived from Timer A appears as an output on the
    /// CNT pin. The data in the serial data register will be loaded into the
    /// shift register, then shifted out to the SP pin when a CNT pulse
    /// occurs. Data shifted out becomes valid on the next falling edge of
    /// CNT and remains valid until the next falling edge. After eight CNT
    /// pulses, an interrupt is generated to indicate that more data can be
    /// sent. If the serial data register was reloaded with new information
    /// prior to this interrupt, the new data will automatically be loaded
    /// into the shift register and transmission will continue. If no further
    /// data is to be transmitted after the eighth CNT pulse, CNT will return
    /// high and SP will remain at the level of the last data bit
    /// transmitted."
    ///
    /// So each underflow is half a clock period: one underflow pulls CNT low
    /// and puts the next data bit on SP, the following one lets CNT go high
    /// again (the edge on which a receiving chip samples SP), and a byte
    /// takes sixteen underflows.
    ///
    /// UNDOCUMENTED: the exact cycles are not in the text. Here the first
    /// underflow after the write to the serial data register already gives
    /// the falling edge of the first bit; the interrupt comes with the
    /// eighth rising edge; and a byte that was written in the meantime
    /// starts with the very next underflow, with no gap. Every underflow of
    /// timer A clocks the port, in continuous mode as the HRM prescribes and
    /// in one-shot mode as well. A byte written while timer A is stopped
    /// waits until the timer runs.
    ///
    /// UNDOCUMENTED: the HRM also says "The maximum baud rate possible is 02
    /// divided by 4", which fits a timer A that underflows every second
    /// cycle at most. In this model a latch value of 0 gives an underflow on
    /// every cycle (see `Timer::count`), and so a bit rate of 02 divided by
    /// 2. Nothing is done here to prevent that; which of the two the real
    /// chip does with a latch value of 0 is open.
    fn shift_out_clock(&mut self) {
        if !self.sending {
            if !self.sdr_pending {
                return;
            }
            self.load_shift_register();
        }
        if self.cnt_out {
            self.sp_out = self.shift & 0x80 != 0;
            self.shift <<= 1;
            self.set_cnt_out(false);
        } else {
            self.shift_count += 1;
            if self.shift_count == 8 {
                self.shift_count = 0;
                // If another byte is waiting in the serial data register,
                // the next underflow loads it and sends its first bit.
                self.sending = false;
                self.raise(icr::SP);
            }
            // Last, because the rising edge can count timer A and so come
            // back into this function.
            self.set_cnt_out(true);
        }
    }

    fn load_shift_register(&mut self) {
        self.shift = self.sdr;
        self.sdr_pending = false;
        self.sending = true;
    }

    // ------------------------------------------------------------------
    // Timers and time
    // ------------------------------------------------------------------

    /// Timer A is started and counts 02 pulses.
    fn a_counts_clock(&self) -> bool {
        self.cra & (cr::START | cr::CRA_INMODE) == cr::START
    }

    /// Timer B is started and counts 02 pulses.
    fn b_counts_clock(&self) -> bool {
        self.crb & (cr::START | cr::CRB_INMODE_MASK) == (cr::START | cr::CRB_INMODE_CLOCK)
    }

    /// One count pulse for timer A.
    fn count_a(&mut self) {
        if !self.timer_a.count() {
            return;
        }
        if self.cra & cr::RUNMODE != 0 {
            // HRM, "Control Register A", bit 0: "This bit is automatically
            // reset (= 0) when underflow occurs during one-shot mode."
            self.cra &= !cr::START;
        }
        self.raise(icr::TA);

        // HRM, "Input Modes": "Timer B can count 02 pulses, external CNT
        // pulses, timer A underflow pulses, or timer A underflow pulses
        // while the CNT pin is held high."
        //
        // UNDOCUMENTED: timer B counts the underflow of timer A in the same
        // cycle, without delay, and for the last mode CNT is sampled before
        // the same underflow moves the serial shift clock.
        if self.crb & cr::START != 0 {
            let counts = match self.crb & cr::CRB_INMODE_MASK {
                cr::CRB_INMODE_TA => true,
                cr::CRB_INMODE_TA_CNT => self.cnt_pin(),
                _ => false,
            };
            if counts {
                self.count_b();
            }
        }

        if self.cra & cr::CRA_SPMODE != 0 {
            self.shift_out_clock();
        }
    }

    /// One count pulse for timer B.
    fn count_b(&mut self) {
        if !self.timer_b.count() {
            return;
        }
        if self.crb & cr::RUNMODE != 0 {
            self.crb &= !cr::START;
        }
        self.raise(icr::TB);
    }

    /// One cycle of the 02 clock, which is the E clock of the processor in
    /// the Amiga.
    ///
    /// In this order:
    ///
    /// 1. A timer output pulse from the previous cycle ends (HRM,
    ///    "Toggle/pulse": "a single positive pulse of one cycle duration").
    /// 2. The PC pulse moves on, see [`Cia::pc_output`].
    /// 3. Timer A counts if it is started and counts 02 pulses. An underflow
    ///    sets its interrupt bit, reloads the counter from the latch, flips
    ///    the toggle output and begins a pulse, stops the timer in one-shot
    ///    mode, counts timer B if that is set to count timer A, and clocks
    ///    the serial port in output mode.
    /// 4. Timer B counts if it is started and counts 02 pulses.
    ///
    /// UNDOCUMENTED: a write to a timer or control register takes effect
    /// with the next tick: a timer that is started counts on the very next
    /// cycle, and a stopped one does not count again. With the counter
    /// loaded to N and the timer started, the underflow is on tick N + 1.
    ///
    /// UNDOCUMENTED: a pulse that begins with an underflow from a CNT
    /// transition, between two ticks, also ends at the next tick, so it is
    /// shorter than a cycle.
    pub fn tick(&mut self) {
        self.timer_a.pulse = false;
        self.timer_b.pulse = false;
        if self.pc_timer != 0 {
            self.pc_timer -= 1;
        }
        if self.a_counts_clock() {
            self.count_a();
        }
        if self.b_counts_clock() {
            self.count_b();
        }
    }

    /// The number of coming ticks in which nothing happens but started
    /// timers counting 02 pulses down by one, or `None` if that is so for
    /// ever: then a tick changes nothing at all.
    fn quiet_cycles(&self) -> Option<u16> {
        if self.timer_a.pulse || self.timer_b.pulse || self.pc_timer != 0 {
            return Some(0);
        }
        match (self.a_counts_clock(), self.b_counts_clock()) {
            (false, false) => None,
            (true, false) => Some(self.timer_a.counter),
            (false, true) => Some(self.timer_b.counter),
            (true, true) => Some(self.timer_a.counter.min(self.timer_b.counter)),
        }
    }

    /// How many cycles from now the clock next makes something happen.
    ///
    /// `Some(n)`, with n at least 1, means: the next n - 1 ticks do nothing
    /// but decrement running timers, and tick number n is the first that can
    /// do more: a timer underflow (with the interrupt, the timer output, the
    /// cascade into timer B and the serial clock that may follow from it),
    /// the end of a timer output pulse, or a step of the PC pulse. Nothing
    /// that [`Cia::irq`] or the output getters return changes before that
    /// tick unless a register is written or an input changes.
    ///
    /// `None` means that the clock alone changes nothing at all: no timer is
    /// counting 02 pulses and no pulse is in progress. Only a register write
    /// or an input can end that.
    ///
    /// The answer is valid until the next register access or input change.
    #[must_use]
    pub fn cycles_until_event(&self) -> Option<u32> {
        self.quiet_cycles().map(|quiet| u32::from(quiet) + 1)
    }

    /// Runs `cycles` cycles of the clock.
    ///
    /// The result is exactly that of calling [`Cia::tick`] `cycles` times,
    /// but stretches in which timers only count down are done in one step.
    pub fn advance(&mut self, cycles: u32) {
        let mut left = cycles;
        while left > 0 {
            let Some(quiet) = self.quiet_cycles() else {
                // Nothing is clocked: the remaining ticks would do nothing.
                return;
            };
            let step = quiet.min(u16::try_from(left).unwrap_or(u16::MAX));
            if step == 0 {
                self.tick();
                left -= 1;
                continue;
            }
            // `step` is at most the counter of every timer that counts the
            // clock, so none of them reaches an underflow in this stretch.
            if self.a_counts_clock() {
                self.timer_a.counter -= step;
            }
            if self.b_counts_clock() {
                self.timer_b.counter -= step;
            }
            left -= u32::from(step);
        }
    }
}

// ----- A saved state -----

impl Timer {
    fn save_state(&self, w: &mut Writer) {
        let Self {
            counter,
            latch,
            toggle,
            pulse,
        } = self;
        w.u16(*counter);
        w.u16(*latch);
        w.bool(*toggle);
        w.bool(*pulse);
    }

    fn load_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        Ok(Self {
            counter: r.u16()?,
            latch: r.u16()?,
            toggle: r.bool()?,
            pulse: r.bool()?,
        })
    }
}

impl Cia {
    /// Writes the chip into a saved state: its registers, and the levels
    /// on its pins.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            pra,
            prb,
            ddra,
            ddrb,
            pa_in,
            pb_in,
            timer_a,
            timer_b,
            cra,
            crb,
            tod,
            alarm,
            tod_latch,
            tod_latched,
            tod_stopped,
            sdr,
            shift,
            shift_count,
            sending,
            sdr_pending,
            sp_out,
            cnt_out,
            cnt_in,
            sp_in,
            icr_data,
            icr_mask,
            pc_timer,
        } = self;
        w.u8s(&[*pra, *prb, *ddra, *ddrb, *pa_in, *pb_in]);
        timer_a.save_state(w);
        timer_b.save_state(w);
        w.u8(*cra);
        w.u8(*crb);
        w.u32s(&[*tod, *alarm, *tod_latch]);
        w.bool(*tod_latched);
        w.bool(*tod_stopped);
        w.u8s(&[*sdr, *shift, *shift_count]);
        w.bools(&[*sending, *sdr_pending, *sp_out, *cnt_out, *cnt_in, *sp_in]);
        w.u8s(&[*icr_data, *icr_mask, *pc_timer]);
    }

    /// Reads the chip from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            pra,
            prb,
            ddra,
            ddrb,
            pa_in,
            pb_in,
            timer_a,
            timer_b,
            cra,
            crb,
            tod,
            alarm,
            tod_latch,
            tod_latched,
            tod_stopped,
            sdr,
            shift,
            shift_count,
            sending,
            sdr_pending,
            sp_out,
            cnt_out,
            cnt_in,
            sp_in,
            icr_data,
            icr_mask,
            pc_timer,
        } = self;
        *pra = r.u8()?;
        *prb = r.u8()?;
        *ddra = r.u8()?;
        *ddrb = r.u8()?;
        *pa_in = r.u8()?;
        *pb_in = r.u8()?;
        *timer_a = Timer::load_state(r)?;
        *timer_b = Timer::load_state(r)?;
        *cra = r.u8()?;
        *crb = r.u8()?;
        ensure(
            *cra & !CRA_STORED == 0 && *crb & !CRB_STORED == 0,
            "a control register of an 8520 has bits it does not keep",
        )?;
        *tod = r.u32()?;
        *alarm = r.u32()?;
        *tod_latch = r.u32()?;
        ensure(
            (*tod | *alarm | *tod_latch) & !TOD_MASK == 0,
            "an event counter has more than 24 bits",
        )?;
        *tod_latched = r.bool()?;
        *tod_stopped = r.bool()?;
        *sdr = r.u8()?;
        *shift = r.u8()?;
        *shift_count = r.u8()?;
        // The eighth bit ends the byte and starts the count again.
        ensure(
            *shift_count < 8,
            "a serial port has shifted more than a byte",
        )?;
        *sending = r.bool()?;
        *sdr_pending = r.bool()?;
        *sp_out = r.bool()?;
        // The chip pulls CNT low only while it sends, and nothing else would
        // ever release it.
        *cnt_out = r.bool()? || !*sending || *cra & cr::CRA_SPMODE == 0;
        *cnt_in = r.bool()?;
        *sp_in = r.bool()?;
        *icr_data = r.u8()?;
        *icr_mask = r.u8()?;
        ensure(
            *icr_data & !(icr::IR | icr::SOURCES) == 0 && *icr_mask & !icr::SOURCES == 0,
            "an interrupt register of an 8520 has bits it does not have",
        )?;
        *pc_timer = r.u8()?;
        ensure(*pc_timer <= PC_START, "the PC pulse of an 8520 is too long")?;
        Ok(())
    }
}
