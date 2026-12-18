//! How the Amiga connects its two 8520s.
//!
//! The chip model in the parent module has no knowledge of this: these are
//! the constants the machine needs to connect the pins of each chip to the
//! rest of the hardware. Nothing here is behaviour.
//!
//! Sources, all in the "Amiga Hardware Reference Manual", 3rd edition (HRM):
//!
//! - Appendix F, "CIAA Address Map" and "CIAB Address Map": the bit names of
//!   the two ports of each chip.
//! - Appendix F, "Port Signal Assignments", and its other copy in Appendix
//!   E, "Part 4 - Port Signal Assignments for 8520 CIAs": every pin of each
//!   chip with a description.
//! - Appendix F, "Hardware Connection Details": addresses and clock.
//! - Chapter 8, Table 8-5, "Disk Subsystem": the disk signals in detail.
//! - Chapter 7, "External Interrupts": the interrupt lines.
//!
//! OCR damage: in the copy of the signal assignment table in Appendix F the
//! descriptions have come loose from the pin names, the word "line" of "com
//! line" reads "1", and the descriptions of PA7 and PA6 of CIA-A are cut.
//! The copy in Appendix E is better preserved, and the address maps at the
//! head of Appendix F give the same signals in a third form. The constants
//! below are the ones on which the three agree.
//!
//! A `*` after a name in the manual (and a `/` before it in the address
//! maps) marks a signal that is active low. The doc comment of each constant
//! says so in words.

/// The frequency of the E clock on an NTSC machine, in hertz.
///
/// HRM, Appendix F, "Clock Input": "The 'E' clock runs at 1/10 of the CPU
/// clock. This works out to .715909 Mhz for NTSC or .709379 Mhz for PAL."
pub const E_CLOCK_HZ_NTSC: u32 = 715_909;

/// The frequency of the E clock on a PAL machine, in hertz. See
/// [`E_CLOCK_HZ_NTSC`].
pub const E_CLOCK_HZ_PAL: u32 = 709_379;

/// The register that an address selects in either chip.
///
/// HRM, Appendix F, "Hardware Connection Details": "Address bits A11, A10,
/// A9, and A8 are used to specify which of the 16 internal registers you
/// want to access."
///
/// Which chip an address selects is for the machine to decide. The manual
/// says: "The system hardware selects the CIAs when the upper three address
/// bits are 101. Furthermore, CIAA is selected when A12 is low, A13 high;
/// CIAB is selected when A12 is high, A13 low. CIAA communicates on data
/// bits 7-0, CIAB communicates on data bits 15-8." The two binary address
/// patterns that follow that passage in the manual contradict it, as far as
/// the OCR text can be read (they give A13 and A12 as 01 for CIAA and an
/// even address); the prose, the addresses `$BFEr01` and `$BFDr00` and the
/// address maps agree with each other and are followed here.
#[must_use]
pub const fn register_select(address: u32) -> u8 {
    ((address >> 8) & 0x0F) as u8
}

/// CIA-A, at `$BFEr01`.
pub mod cia_a {
    /// The address of register 0. Register r is at `$BFEr01`: odd
    /// addresses, data bits 7-0.
    pub const ADDRESS: u32 = 0x00BF_E001;

    /// The level of the processor interrupt the chip can request, through
    /// the line INT2*.
    ///
    /// HRM, Appendix F, "CIAA Address Map": "CIAA can generate interrupt
    /// INT2."
    pub const INTERRUPT_LEVEL: u8 = 2;

    /// The bit of the interrupt request register of Paula that the line
    /// INT2* sets (PORTS).
    ///
    /// HRM, chapter 7, "External Interrupts": "Bit 3, PORTS, becomes a 1
    /// when the system line called INT2* becomes a logic 0."
    pub const INTREQ_BIT: u8 = 3;

    /// PA0, OVL: the memory overlay bit ("ROM/RAM overlay bit" in
    /// Appendix E).
    ///
    /// HRM, chapter 7, "Reset and Early Startup Operation": after a reset
    /// "an additional copy of the system ROM responds starting at memory
    /// location $00000000" and "the OVL bit in one of the 8520 Chips
    /// disables the overlay". The manual does not spell out the polarity.
    /// After a reset the pin is an input and its pull-up holds it high, and
    /// that is the state in which the overlay is in effect; so a high level
    /// is taken to mean that the ROM appears at address 0.
    pub const PA_OVL: u8 = 0x01;
    /// PA1, LED*: the power light, 0 = bright. On the A500 and A2000 the
    /// same bit also controls the audio filter.
    pub const PA_LED: u8 = 0x02;
    /// PA2, CHNG*: disk change, active low. An input from the disk drive.
    pub const PA_CHNG: u8 = 0x04;
    /// PA3, WPRO*: disk write protect, active low. An input.
    pub const PA_WPRO: u8 = 0x08;
    /// PA4, TK0*: disk track 00, active low. An input.
    pub const PA_TK0: u8 = 0x10;
    /// PA5, RDY*: disk ready, active low. An input.
    pub const PA_RDY: u8 = 0x20;
    /// PA6, FIR0*: fire button of game port 0 (pin 6 of the connector),
    /// active low: 0 = pressed.
    pub const PA_FIR0: u8 = 0x40;
    /// PA7, FIR1*: fire button of game port 1 (pin 6 of the connector),
    /// active low: 0 = pressed.
    pub const PA_FIR1: u8 = 0x80;

    /// The value the system software gives DDRA: PA1 and PA0 are outputs.
    ///
    /// HRM, Appendix F, "CIAA Address Map": "Direction for port A
    /// (BFE001); 1=output (set to 0x03)".
    pub const DDRA_SYSTEM: u8 = 0x03;

    // Port B: PB7-PB0 are the eight data lines of the Centronics parallel
    // port, PBn being data bit n. Its direction is "can be in or out".
    //
    // SP: KDAT, keyboard data. CNT: KCLK, keyboard clock. (HRM, chapter 8,
    // "The Keyboard": "The keyboard data line is connected to the SP pin,
    // the keyboard clock is connected to the CNT pin.")
    //
    // PC: DRDY*, data ready, a control line of the parallel port.
    // FLAG: ACK*, acknowledge, a control line of the parallel port.
    //
    // TOD: "50/60 Hz event counter (VSync or line tick)".
}

/// CIA-B, at `$BFDr00`.
pub mod cia_b {
    /// The address of register 0. Register r is at `$BFDr00`: even
    /// addresses, data bits 15-8.
    pub const ADDRESS: u32 = 0x00BF_D000;

    /// The level of the processor interrupt the chip can request, through
    /// the line INT6*.
    ///
    /// HRM, Appendix F, "CIAB Address Map": "CIAB can generate INT6."
    pub const INTERRUPT_LEVEL: u8 = 6;

    /// The bit of the interrupt request register of Paula that the line
    /// INT6* sets (EXTER).
    ///
    /// HRM, chapter 7, "External Interrupts": "Bit 13, EXTER, becomes a 1
    /// when the system line called INT6* becomes a logic 0."
    pub const INTREQ_BIT: u8 = 13;

    /// PA0, BUSY: a control line of the parallel port. The same line is
    /// connected to the SP pin of this chip.
    pub const PA_BUSY: u8 = 0x01;
    /// PA1, POUT: paper out, a control line of the parallel port. The same
    /// line is connected to the CNT pin of this chip.
    pub const PA_POUT: u8 = 0x02;
    /// PA2, SEL: select, a control line of the parallel port.
    pub const PA_SEL: u8 = 0x04;
    /// PA3, DSR*: data set ready of the serial port, active low. An input.
    pub const PA_DSR: u8 = 0x08;
    /// PA4, CTS*: clear to send of the serial port, active low. An input.
    pub const PA_CTS: u8 = 0x10;
    /// PA5, CD*: carrier detect of the serial port, active low. An input.
    pub const PA_CD: u8 = 0x20;
    /// PA6, RTS*: request to send of the serial port, active low. A driven
    /// output.
    pub const PA_RTS: u8 = 0x40;
    /// PA7, DTR*: data terminal ready of the serial port, active low. A
    /// driven output.
    pub const PA_DTR: u8 = 0x80;

    /// PB0, STEP*: step the heads of the selected drives, active low. A
    /// pulse: high, momentarily low, then high.
    pub const PB_STEP: u8 = 0x01;
    /// PB1, DIR: direction of the step. 0 = towards the centre of the disk
    /// (HRM, Table 8-5: "Zero implies seek towards the center spindle").
    pub const PB_DIR: u8 = 0x02;
    /// PB2, SIDE*: which head to use. 0 = the upper head (HRM, Table 8-5).
    pub const PB_SIDE: u8 = 0x04;
    /// PB3, SEL0*: select the internal drive, active low.
    pub const PB_SEL0: u8 = 0x08;
    /// PB4, SEL1*: select the first external drive, active low.
    pub const PB_SEL1: u8 = 0x10;
    /// PB5, SEL2*: select the second external drive, active low.
    pub const PB_SEL2: u8 = 0x20;
    /// PB6, SEL3*: select the third external drive, active low.
    pub const PB_SEL3: u8 = 0x40;
    /// PB7, MTR*: drive motor, active low. A drive takes over the level of
    /// this line at the moment its select line goes active (HRM, Table
    /// 8-5).
    pub const PB_MTR: u8 = 0x80;

    /// The value the system software gives DDRB: all of port B drives the
    /// disk drives.
    ///
    /// HRM, Appendix F, "CIAB Address Map": "Direction for Port B (BFD100);
    /// 1 = output (set to 0xFF)".
    pub const DDRB_SYSTEM: u8 = 0xFF;

    // SP: connected to BUSY of the parallel port (see PA_BUSY).
    // CNT: connected to POUT of the parallel port (see PA_POUT).
    // PC: not used.
    // FLAG: INDEX*, the index pulse of the disk drives, once per
    // revolution (HRM, chapter 8, "Disk Interrupts": "INDEX (level 6, 8520
    // Flag pin)").
    //
    // TOD: "Horizontal sync event counter".
    //
    // The address map gives "set to 0xFF" for DDRA of this chip as well,
    // although the signal table has inputs on PA5-PA3. No constant is given
    // for it.
}
