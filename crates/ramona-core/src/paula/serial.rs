//! Serial port (UART): SERPER, SERDAT and SERDATR.
//!
//! Source: Amiga Hardware Reference Manual, 3rd edition (AHRM), chapter 8
//! "Interface Hardware", section "Serial Interface" (Table 8-9, Figures 8-11
//! and 8-12), and the SERDAT, SERDATR and SERPER entries of appendix A.
//!
//! # Time base
//!
//! "If the SERPER divisor is set to the number N, then N+1 color clocks occur
//! between samples of the state of the input pin (for receive) or between
//! transmissions of output bits (for transmit)." One call of [`Serial::tick`]
//! is one colour clock, so one bit lasts `N + 1` ticks, where `N` is bits
//! 14-0 of SERPER.
//!
//! Line levels are logic levels as seen at the Paula pins: `true` is 1, the
//! idle (mark) state; `false` is 0, the state of a start bit. The level
//! shifters between Paula and the connector are not part of this model.
//!
//! # Transmitter
//!
//! SERDAT is a transmit buffer in front of a shift register. "Data from this
//! buffer is moved into a serial shift register for output transmission
//! whenever it is empty. This sets the interrupt request TBE."
//!
//! * A word written to SERDAT while the shift register is idle is moved to
//!   the shift register on the next tick. That tick sets the TBE request and
//!   puts the start bit (0) on TXD.
//! * After `N + 1` ticks the start bit ends and bit 0 of the word follows,
//!   then bit 1 and so on, each for `N + 1` ticks ("starting with the least
//!   significant bit"). "The shifting continues until all 1 bits have been
//!   shifted out": the word ends with its highest 1 bit, which is the stop
//!   bit the program put above the data.
//! * When the last 1 bit has been on the line for `N + 1` ticks, the next
//!   word is taken from the buffer on that same tick if there is one (its
//!   start bit follows the stop bit without a gap), otherwise the transmitter
//!   goes idle with TXD at 1.
//!
//! So a word with `n` significant bits occupies the line for `(1 + n) *
//! (N + 1)` ticks: the start bit, the data bits and the stop bits.
//!
//! # Receiver
//!
//! "The receive circuitry expects to see one start bit, eight or nine data
//! bits, and at least one stop bit." The receiver waits for RXD to be 0,
//! then samples RXD once per bit time, least significant data bit first, and
//! last the stop bit. With the stop bit sampled, the word is moved to the
//! receive buffer read at SERDATR, the RBF request is set, and the receiver
//! waits for the next start bit.
//!
//! # Reset state
//!
//! SERPER zero, transmit buffer and shift register empty (TBE and TSRE read
//! as 1), TXD at 1, receive buffer zero, no overrun. The level of RXD is an
//! input and is kept.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

use super::interrupts::{Interrupts, IrqSource};

/// Bit 15 of SERPER: LONG, receive nine data bits instead of eight.
pub const SERPER_LONG: u16 = 0x8000;
/// Bit 15 of SERDATR: OVRUN, receiver overrun.
pub const SERDATR_OVRUN: u16 = 0x8000;
/// Bit 14 of SERDATR: RBF, receive buffer full (mirror of INTREQ bit 11).
pub const SERDATR_RBF: u16 = 0x4000;
/// Bit 13 of SERDATR: TBE, transmit buffer empty.
pub const SERDATR_TBE: u16 = 0x2000;
/// Bit 12 of SERDATR: TSRE, transmit shift register empty.
pub const SERDATR_TSRE: u16 = 0x1000;
/// Bit 11 of SERDATR: RXD, the level of the receive pin.
pub const SERDATR_RXD: u16 = 0x0800;

/// The UART. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Serial {
    /// SERPER: LONG in bit 15, the baud rate divider in bits 14-0.
    serper: u16,

    /// The transmit buffer written through SERDAT.
    tx_buffer: u16,
    /// Whether the transmit buffer holds a word not yet moved to the shift
    /// register.
    tx_buffer_full: bool,
    /// The bits of the current word that have not been put on the line yet.
    tx_shift: u16,
    /// Whether a word is on the line.
    tx_active: bool,
    /// Ticks left for the bit that is on the line, while `tx_active`.
    tx_count: u16,
    /// The level the transmitter puts on TXD.
    tx_line: bool,
    /// The word that is on the line, as it was written to SERDAT.
    tx_word: u16,
    /// The last word whose transmission completed and that the host has not
    /// taken yet.
    tx_done: Option<u16>,

    /// The level of the RXD pin.
    rxd: bool,
    /// Whether a word is being received.
    rx_active: bool,
    /// Ticks left until the next sample of RXD, while `rx_active`.
    rx_count: u32,
    /// The bits sampled so far.
    rx_shift: u16,
    /// How many bits have been sampled so far.
    rx_bits: u8,
    /// The receive buffer: bits 9-0 of SERDATR.
    rx_buffer: u16,
    /// The OVRUN flag.
    overrun: bool,
}

impl Default for Serial {
    fn default() -> Self {
        Self::new()
    }
}

impl Serial {
    /// The power-on state, with RXD idle (1).
    pub const fn new() -> Self {
        Self {
            serper: 0,
            tx_buffer: 0,
            tx_buffer_full: false,
            tx_shift: 0,
            tx_active: false,
            tx_count: 0,
            tx_line: true,
            tx_word: 0,
            tx_done: None,
            rxd: true,
            rx_active: false,
            rx_count: 0,
            rx_shift: 0,
            rx_bits: 0,
            rx_buffer: 0,
            overrun: false,
        }
    }

    /// Resets the chip side. The level of the RXD pin is kept.
    ///
    // UNDOCUMENTED: the manual gives no reset state for the UART. Chosen:
    // everything zero and idle.
    pub fn reset(&mut self) {
        let rxd = self.rxd;
        *self = Self::new();
        self.rxd = rxd;
    }

    /// The length of one bit in ticks: `N + 1`, 1 to 32768.
    const fn bit_ticks(&self) -> u32 {
        (self.serper & 0x7FFF) as u32 + 1
    }

    /// Whether nine data bits are received (LONG, SERPER bit 15).
    const fn long(&self) -> bool {
        self.serper & SERPER_LONG != 0
    }

    /// Writes SERPER. The new bit length applies from the next bit boundary
    /// of the transmitter and the next sample of the receiver.
    pub fn write_serper(&mut self, value: u16) {
        self.serper = value;
    }

    /// Writes SERDAT: puts a word in the transmit buffer.
    ///
    /// The word is the data with "1 bits ... added as stop bits" above it;
    /// "the length of the data word is set by the position of the stop bit"
    /// (appendix A, SERDAT). The start bit is generated by the hardware.
    /// TBE and TSRE read as 0 from this write on.
    ///
    // UNDOCUMENTED: writing SERDAT while the buffer still holds a word that
    // has not been moved to the shift register. Chosen: the new word
    // replaces the old one.
    pub fn write_serdat(&mut self, value: u16) {
        self.tx_buffer = value;
        self.tx_buffer_full = true;
    }

    /// The value read at SERDATR.
    ///
    /// * Bit 15, OVRUN: see [`clear_overrun`](Self::clear_overrun).
    /// * Bit 14, RBF: mirror of the RBF request bit in INTREQ.
    /// * Bit 13, TBE: the transmit buffer is empty, "SERDAT is ready to
    ///   accept another output word".
    /// * Bit 12, TSRE: the shift register is idle and the buffer is empty:
    ///   "all data has been transmitted". "Reset by loading into buffer"
    ///   (appendix A).
    /// * Bit 11, RXD: the level of the receive pin.
    /// * Bit 10: not used, 0.
    /// * Bits 9-0: the receive buffer. With eight data bits (LONG = 0) the
    ///   data is in bits 7-0 and the sampled stop bit in bit 8. With nine
    ///   data bits (LONG = 1) the data is in bits 8-0 and the sampled stop
    ///   bit in bit 9.
    ///
    /// OCR and consistency notes. Chapter 8 (Table 8-9) says of TBE "Not a
    /// mirror—interrupt occurs when the buffer becomes empty", while
    /// appendix A calls it "(mirror)". The chapter is followed: this bit is
    /// the state of the buffer, not a copy of the INTREQ bit. Appendix A
    /// describes bit 8 as "Stop bit if LONG, data bit if not", which is the
    /// reverse of chapter 8 ("Stop bit if 8 data bits are specified for
    /// receive. 9th data bit if 9 bits are specified") and cannot be right,
    /// since nine data bits need bit 8 for data. The chapter is followed.
    /// Table 8-9 calls OVRUN a "mirror" of INTREQ, but INTREQ has no such
    /// bit; it is a flag of its own here.
    ///
    // UNDOCUMENTED: bit 9 with eight data bits. Chosen: 0.
    pub fn read_serdatr(&self, interrupts: &Interrupts) -> u16 {
        let mut value = self.rx_buffer & 0x03FF;
        if self.overrun {
            value |= SERDATR_OVRUN;
        }
        if interrupts.is_pending(IrqSource::Rbf) {
            value |= SERDATR_RBF;
        }
        if !self.tx_buffer_full {
            value |= SERDATR_TBE;
        }
        if !self.tx_buffer_full && !self.tx_active {
            value |= SERDATR_TSRE;
        }
        if self.rxd {
            value |= SERDATR_RXD;
        }
        value
    }

    /// Clears OVRUN. Called when the processor clears the RBF bit of INTREQ:
    /// OVRUN is "reset by resetting bit 11 of INTREQ" (appendix A, SERDATR).
    pub fn clear_overrun(&mut self) {
        self.overrun = false;
    }

    /// The level the transmitter puts on TXD: `false` during a start bit and
    /// 0 data bits, `true` during 1 bits and while idle. The UARTBRK bit of
    /// ADKCON, which forces the pin to 0, is applied by the caller.
    pub const fn txd(&self) -> bool {
        self.tx_line
    }

    /// Sets the level of the RXD pin. The receiver looks at it on each tick.
    pub fn set_rxd(&mut self, level: bool) {
        self.rxd = level;
    }

    /// The level of the RXD pin.
    pub const fn rxd(&self) -> bool {
        self.rxd
    }

    /// Advances the UART by one colour clock.
    pub fn tick(&mut self, interrupts: &mut Interrupts) {
        self.tick_transmitter(interrupts);
        self.tick_receiver(interrupts);
    }

    /// The transmitter half of [`tick`](Self::tick).
    ///
    // UNDOCUMENTED: the exact tick at which TSRE becomes 1. Figure 8-12 says
    // the register "stops shifting and signals shift register empty (TSRE)
    // when there is a 1 bit present in the bit-shifted-out position and the
    // rest of the contents of the shift register are 0s", which is the
    // moment the last stop bit goes on the line. If the next word were
    // loaded at that moment, the stop bit would have no duration. So here
    // the transmitter stays busy for the full bit time of the last 1 bit,
    // and TSRE becomes 1 at its end, when "all data has been transmitted".
    //
    // UNDOCUMENTED: whether the bit clock runs freely or restarts with a
    // word. Chosen: it restarts. "Immediately after you write the data into
    // this register, the system will begin the transmission."
    fn tick_transmitter(&mut self, interrupts: &mut Interrupts) {
        if self.tx_active {
            self.tx_count -= 1;
            if self.tx_count > 0 {
                return;
            }
            if self.tx_shift != 0 {
                self.tx_line = self.tx_shift & 1 != 0;
                self.tx_shift >>= 1;
                self.tx_count = self.bit_count();
                return;
            }
            // The last 1 bit has had its full time. The line stays at 1.
            self.tx_active = false;
            self.tx_done = Some(self.tx_word);
        }
        if self.tx_buffer_full {
            // "When the transfer to the serial shift register has been
            // completed, SERDAT can accept new data; the TBE interrupt
            // signals this fact."
            self.tx_buffer_full = false;
            interrupts.request(IrqSource::Tbe);
            // "If this register is written with all zeros, no data
            // transmission is initiated."
            // UNDOCUMENTED: whether a word of all zeros still empties the
            // buffer and sets TBE. Chosen: it does; only the start bit and
            // the shifting are left out.
            if self.tx_buffer != 0 {
                self.tx_shift = self.tx_buffer;
                self.tx_word = self.tx_buffer;
                self.tx_active = true;
                self.tx_line = false;
                self.tx_count = self.bit_count();
            }
        }
    }

    /// One bit time as the value of the transmit bit counter. A bit time of
    /// 32768 ticks is stored as 0x8000, which fits.
    const fn bit_count(&self) -> u16 {
        self.bit_ticks() as u16
    }

    /// The receiver half of [`tick`](Self::tick).
    ///
    // UNDOCUMENTED: where within a bit the receiver samples. The manual only
    // gives the distance between samples, N+1 colour clocks. Chosen: the
    // receiver starts on the first tick that sees RXD at 0, takes the first
    // data sample one and a half bit times later (the middle of data bit 0)
    // and one sample every bit time after that. The start bit is not
    // sampled a second time.
    //
    // UNDOCUMENTED: a stop bit sampled as 0. Chosen: the word is delivered
    // like any other, with the 0 in the stop bit position, and the receiver
    // then sees RXD at 0 and starts the next word. A line held at 0 (a
    // break) therefore delivers a stream of zero words.
    fn tick_receiver(&mut self, interrupts: &mut Interrupts) {
        if !self.rx_active {
            if !self.rxd {
                let bit = self.bit_ticks();
                self.rx_active = true;
                self.rx_shift = 0;
                self.rx_bits = 0;
                self.rx_count = bit + bit / 2;
            }
            return;
        }
        self.rx_count -= 1;
        if self.rx_count > 0 {
            return;
        }
        if self.rxd {
            self.rx_shift |= 1 << self.rx_bits;
        }
        self.rx_bits += 1;
        // Eight or nine data bits, then the stop bit.
        let total = if self.long() { 10 } else { 9 };
        if self.rx_bits < total {
            self.rx_count = self.bit_ticks();
        } else {
            self.rx_active = false;
            self.deliver(self.rx_shift, interrupts);
        }
    }

    /// Moves a received word to the receive buffer and signals it.
    ///
    /// "If the interrupt is not cleared in time, the OVERRUN bit is set":
    /// the overrun condition is the RBF request bit still being set when the
    /// next word arrives.
    ///
    // UNDOCUMENTED: whether the new word replaces the unread one on an
    // overrun. Chosen: it does. Appendix A says the buffer "is loaded from a
    // receiving shift register whenever it is full", without a condition.
    fn deliver(&mut self, word: u16, interrupts: &mut Interrupts) {
        if interrupts.is_pending(IrqSource::Rbf) {
            self.overrun = true;
        }
        self.rx_buffer = word & 0x03FF;
        interrupts.request(IrqSource::Rbf);
    }

    /// How many ticks from now the next tick that does more than count down
    /// is: 1 means the very next tick. `u32::MAX` means no tick will do
    /// anything until an input changes.
    pub fn ticks_until_event(&self) -> u32 {
        let tx = if self.tx_active {
            u32::from(self.tx_count)
        } else if self.tx_buffer_full {
            1
        } else {
            u32::MAX
        };
        let rx = if self.rx_active {
            self.rx_count
        } else if !self.rxd {
            1
        } else {
            u32::MAX
        };
        tx.min(rx)
    }

    /// Advances by `ticks` colour clocks in one step. `ticks` must be less
    /// than [`ticks_until_event`](Self::ticks_until_event), so that only
    /// counters change.
    pub fn skip(&mut self, ticks: u32) {
        debug_assert!(ticks < self.ticks_until_event());
        if self.tx_active {
            self.tx_count -= ticks as u16;
        }
        if self.rx_active {
            self.rx_count -= ticks;
        }
    }

    /// For a host that only wants whole characters: takes the last word
    /// whose transmission has completed, exactly as it was written to
    /// SERDAT (data with the stop bits above it). Returns `None` if no word
    /// has completed since the last call.
    ///
    /// A word becomes available on the tick that ends its last stop bit. If
    /// the host does not take it before the next word completes, it is
    /// replaced.
    pub fn take_transmitted(&mut self) -> Option<u16> {
        self.tx_done.take()
    }

    /// For a host that only wants whole characters: delivers `data` to the
    /// receive buffer at once, as if it had just arrived on the line with a
    /// correct stop bit. Sets the RBF request, and OVRUN if the previous
    /// word was not acknowledged.
    ///
    /// `data` is masked to eight bits, or to nine if LONG is set. The host
    /// is responsible for pacing: a real sender needs ten or eleven bit
    /// times per word. Do not mix this with words driven bit by bit through
    /// [`set_rxd`](Self::set_rxd).
    pub fn receive_word(&mut self, data: u16, interrupts: &mut Interrupts) {
        let word = if self.long() {
            data & 0x01FF | 0x0200
        } else {
            data & 0x00FF | 0x0100
        };
        self.deliver(word, interrupts);
    }
}

// ----- A saved state -----

impl Serial {
    /// Writes the serial port into a saved state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            serper,
            tx_buffer,
            tx_buffer_full,
            tx_shift,
            tx_active,
            tx_count,
            tx_line,
            tx_word,
            tx_done,
            rxd,
            rx_active,
            rx_count,
            rx_shift,
            rx_bits,
            rx_buffer,
            overrun,
        } = self;
        w.u16(*serper);
        w.u16(*tx_buffer);
        w.bool(*tx_buffer_full);
        w.u16(*tx_shift);
        w.bool(*tx_active);
        w.u16(*tx_count);
        w.bool(*tx_line);
        w.u16(*tx_word);
        w.bool(tx_done.is_some());
        w.u16(tx_done.unwrap_or(0));
        w.bool(*rxd);
        w.bool(*rx_active);
        w.u32(*rx_count);
        w.u16(*rx_shift);
        w.u8(*rx_bits);
        w.u16(*rx_buffer);
        w.bool(*overrun);
    }

    /// Reads the serial port from a saved state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            serper,
            tx_buffer,
            tx_buffer_full,
            tx_shift,
            tx_active,
            tx_count,
            tx_line,
            tx_word,
            tx_done,
            rxd,
            rx_active,
            rx_count,
            rx_shift,
            rx_bits,
            rx_buffer,
            overrun,
        } = self;
        *serper = r.u16()?;
        *tx_buffer = r.u16()?;
        *tx_buffer_full = r.bool()?;
        *tx_shift = r.u16()?;
        *tx_active = r.bool()?;
        *tx_count = r.u16()?;
        // The transmitter counts a bit down to its end.
        ensure(
            !*tx_active || *tx_count > 0,
            "a serial bit is sent and has no time left",
        )?;
        *tx_line = r.bool()?;
        *tx_word = r.u16()?;
        let done = r.bool()?;
        let word = r.u16()?;
        ensure(done || word == 0, "a serial word was sent and was not")?;
        *tx_done = done.then_some(word);
        *rxd = r.bool()?;
        *rx_active = r.bool()?;
        *rx_count = r.u32()?;
        // A bit lasts at most 32,768 colour clocks, and the start bit one
        // and a half times that.
        ensure(
            *rx_count <= 3 * 0x8000 / 2 && (!*rx_active || *rx_count > 0),
            "a serial bit is received for an impossible time",
        )?;
        *rx_shift = r.u16()?;
        *rx_bits = r.u8()?;
        // Ten bits at most, and the tenth ends the word.
        ensure(
            *rx_bits <= 10 && (!*rx_active || *rx_bits <= 9),
            "more serial bits were received than a word has",
        )?;
        *rx_buffer = r.u16()?;
        *overrun = r.bool()?;
        Ok(())
    }
}
