//! Paula: interrupt controller, audio, serial port and pot inputs.
//!
//! The disk controller, Paula's fifth function, is not in this module.
//!
//! Source for everything here: the Commodore "Amiga Hardware Reference
//! Manual", 3rd edition (AHRM): chapter 5 "Audio Hardware", chapter 7
//! "System Control Hardware", chapter 8 "Interface Hardware" and appendices
//! A, B and E. Each submodule names the sections it follows. Behaviour the
//! manual does not determine is marked `UNDOCUMENTED:` where it is chosen.
//!
//! # Time base
//!
//! Paula is clocked by the colour clock (CCK), the manual's "clock
//! constant": 3,546,895 ticks per second on a PAL machine, 3,579,545 on an
//! NTSC machine. [`Paula::tick`] advances it by one tick.
//! [`Paula::advance`] advances it by many ticks with the same result, in
//! fewer steps.
//!
//! # What the machine around Paula does
//!
//! * **Register access.** [`Paula::write_register`] and
//!   [`Paula::read_register`] take the custom chip register offset (the
//!   address minus $DFF000). The offsets are in [`reg`].
//! * **DMACON** belongs to Agnus. Whenever its audio bits or its master
//!   enable change, the scheduler calls [`Paula::set_audio_dma`].
//! * **Audio DMA.** The audio location registers AUDxLCH/AUDxLCL and the
//!   pointers belong to Agnus too: they are in [`AudioPointers`], which the
//!   scheduler owns. Once per raster line and channel, at the point where
//!   Agnus samples the channel's request, the scheduler runs
//!
//!   ```text
//!   if let Some(request) = paula.audio_dma_request(channel) {
//!       let address = pointers.serve(channel, request);
//!       let word = read_chip_word(address);
//!       // ...at the tick at which the data reaches Paula:
//!       paula.audio_dma_data(channel, word);
//!   }
//!   ```
//!
//!   The protocol is described cycle by cycle in [`audio`].
//! * **Interrupts.** Other parts of the machine call
//!   [`Paula::request_interrupt`] for their events, and
//!   [`Paula::set_ports_line`] and [`Paula::set_exter_line`] for the two
//!   level inputs driven by the CIAs. The processor's interrupt level is
//!   [`Paula::ipl`].
//! * **Serial line.** [`Paula::serial_txd`] is the level of the transmit pin
//!   after each tick; [`Paula::set_serial_rxd`] sets the receive pin.
//! * **Pots.** The scheduler calls [`Paula::pot_line`] once per raster line.
//!   Controllers are attached with [`Paula::set_pot_input`].
//!
//! # Order within one tick
//!
//! A register write or a delivered DMA word takes effect at once, between
//! ticks. [`Paula::tick`] then clocks the four audio channels, channel 0
//! first, and after them the serial port.
//!
//! # Reset state
//!
//! [`Paula::new`] is the power-on state and [`Paula::reset`] returns to it:
//! INTENA, INTREQ and ADKCON zero; all audio channels idle and silent, audio
//! DMA off; the serial port idle with TXD at 1, SERPER zero, TBE and TSRE
//! reading 1; POTGO zero and the pot counters zero and held. The manual
//! gives no reset values for these registers; zero is chosen throughout.
//! Levels driven from outside the chip (the two interrupt lines, RXD, what
//! is connected to the pot pins) are inputs and survive [`Paula::reset`].

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

pub mod audio;
pub mod interrupts;
pub mod pots;
pub mod serial;

pub use audio::{
    AUDIO_CHANNELS, AUDIO_MAX_VOLUME, Audio, AudioDmaRequest, AudioPointers, AudioState, AudioSum,
};
pub use interrupts::{INTF_INTEN, INTF_SETCLR, Interrupts, IrqSource};
pub use pots::{POT_RESET_LINES_NTSC, POT_RESET_LINES_PAL, POTGO_START, PotInput, PotPin, Pots};
pub use serial::{
    SERDATR_OVRUN, SERDATR_RBF, SERDATR_RXD, SERDATR_TBE, SERDATR_TSRE, SERPER_LONG, Serial,
};

/// Colour clocks per second on a PAL machine (AHRM chapter 5, "Clock
/// Values").
pub const CCK_HZ_PAL: u32 = 3_546_895;
/// Colour clocks per second on an NTSC machine (AHRM chapter 5, "Clock
/// Values").
pub const CCK_HZ_NTSC: u32 = 3_579_545;

/// Bit 15 of a written ADKCON word: set (1) or clear (0) the selected bits.
pub const ADKF_SETCLR: u16 = 0x8000;
/// Bit 11 of ADKCON: UARTBRK, "forces a UART break (clears TXD) if true".
pub const ADKF_UARTBRK: u16 = 0x0800;

/// Custom chip register offsets of the registers this module handles
/// (AHRM appendix B). The 680x0 address is the offset plus $DFF000.
pub mod reg {
    /// ADKCONR: audio, disk and UART control, read.
    pub const ADKCONR: u16 = 0x010;
    /// POT0DAT: pot counters of controller port 1, read.
    pub const POT0DAT: u16 = 0x012;
    /// POT1DAT: pot counters of controller port 2, read.
    pub const POT1DAT: u16 = 0x014;
    /// POTGOR (formerly POTINP): pot pin data, read.
    pub const POTGOR: u16 = 0x016;
    /// SERDATR: serial port data and status, read.
    pub const SERDATR: u16 = 0x018;
    /// INTENAR: interrupt enable bits, read.
    pub const INTENAR: u16 = 0x01C;
    /// INTREQR: interrupt request bits, read.
    pub const INTREQR: u16 = 0x01E;
    /// SERDAT: serial port data and stop bits, write.
    pub const SERDAT: u16 = 0x030;
    /// SERPER: serial port period and control, write.
    pub const SERPER: u16 = 0x032;
    /// POTGO: pot pin data and start, write.
    pub const POTGO: u16 = 0x034;
    /// INTENA: interrupt enable bits, write.
    pub const INTENA: u16 = 0x09A;
    /// INTREQ: interrupt request bits, write.
    pub const INTREQ: u16 = 0x09C;
    /// ADKCON: audio, disk and UART control, write.
    pub const ADKCON: u16 = 0x09E;
    /// AUD0LCH: audio channel 0 location, high bits, write. Handled by
    /// [`AudioPointers`](super::AudioPointers), not by
    /// [`Paula`](super::Paula).
    pub const AUD0LCH: u16 = 0x0A0;
    /// AUD0LCL: audio channel 0 location, low bits, write. Handled by
    /// [`AudioPointers`](super::AudioPointers), not by
    /// [`Paula`](super::Paula).
    pub const AUD0LCL: u16 = 0x0A2;
    /// AUD0LEN: audio channel 0 length, write.
    pub const AUD0LEN: u16 = 0x0A4;
    /// AUD0PER: audio channel 0 period, write.
    pub const AUD0PER: u16 = 0x0A6;
    /// AUD0VOL: audio channel 0 volume, write.
    pub const AUD0VOL: u16 = 0x0A8;
    /// AUD0DAT: audio channel 0 data, write.
    pub const AUD0DAT: u16 = 0x0AA;
    /// Distance between the register blocks of two consecutive audio
    /// channels: AUD1LCH is `AUD0LCH + AUD_STRIDE`, and so on.
    pub const AUD_STRIDE: u16 = 0x010;
}

/// Paula without the disk controller. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Paula {
    interrupts: Interrupts,
    audio: Audio,
    serial: Serial,
    pots: Pots,
    /// ADKCON, bits 14-0. Bits 14-12 and 10-8 belong to the disk controller
    /// and are only stored here.
    adkcon: u16,
}

impl Default for Paula {
    fn default() -> Self {
        Self::new()
    }
}

impl Paula {
    /// The power-on state. See "Reset state" in the
    /// [module documentation](self).
    pub const fn new() -> Self {
        Self {
            interrupts: Interrupts::new(),
            audio: Audio::new(),
            serial: Serial::new(),
            pots: Pots::new(),
            adkcon: 0,
        }
    }

    /// Resets the chip. Levels driven from outside are kept: the two
    /// interrupt lines, RXD and what is connected to the pot pins. Audio DMA
    /// is turned off; the scheduler sets it again from DMACON.
    pub fn reset(&mut self) {
        self.interrupts.reset();
        self.audio.reset();
        self.serial.reset();
        self.pots.reset();
        self.adkcon = 0;
    }

    // ----- Register access -------------------------------------------------

    /// Writes a custom chip register by its offset (see [`reg`]). Returns
    /// whether the register is one this module handles.
    ///
    /// Handled: INTENA, INTREQ, ADKCON, SERDAT, SERPER, POTGO, and AUDxLEN,
    /// AUDxPER, AUDxVOL, AUDxDAT of the four channels. AUDxLCH and AUDxLCL
    /// are handled by [`AudioPointers::write_register`].
    pub fn write_register(&mut self, offset: u16, value: u16) -> bool {
        match offset {
            reg::INTENA => self.interrupts.write_intena(value),
            reg::INTREQ => {
                self.interrupts.write_intreq(value);
                // OVRUN is "reset by resetting bit 11 of INTREQ".
                if value & INTF_SETCLR == 0 && value & IrqSource::Rbf.mask() != 0 {
                    self.serial.clear_overrun();
                }
            }
            reg::ADKCON => {
                let selected = value & 0x7FFF;
                if value & ADKF_SETCLR != 0 {
                    self.adkcon |= selected;
                } else {
                    self.adkcon &= !selected;
                }
            }
            reg::SERDAT => self.serial.write_serdat(value),
            reg::SERPER => self.serial.write_serper(value),
            reg::POTGO => self.pots.write_potgo(value),
            0x0A0..0x0E0 => {
                let channel = usize::from((offset - reg::AUD0LCH) >> 4);
                match reg::AUD0LCH + (offset & 0x00F) {
                    reg::AUD0LEN => self.audio.write_len(channel, value),
                    reg::AUD0PER => self.audio.write_per(channel, value),
                    reg::AUD0VOL => self.audio.write_vol(channel, value),
                    reg::AUD0DAT => {
                        self.audio
                            .load_data(channel, value, self.adkcon, &mut self.interrupts);
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }

    /// Reads a custom chip register by its offset (see [`reg`]). Returns
    /// `None` if the register is not one this module handles.
    ///
    /// Handled: ADKCONR, POT0DAT, POT1DAT, POTGOR, SERDATR, INTENAR and
    /// INTREQR. None of these reads changes any state.
    pub fn read_register(&self, offset: u16) -> Option<u16> {
        match offset {
            reg::ADKCONR => Some(self.adkcon),
            reg::POT0DAT => Some(self.pots.read_potdat(0)),
            reg::POT1DAT => Some(self.pots.read_potdat(1)),
            reg::POTGOR => Some(self.pots.read_potgor()),
            reg::SERDATR => Some(self.serial.read_serdatr(&self.interrupts)),
            reg::INTENAR => Some(self.interrupts.intena()),
            reg::INTREQR => Some(self.interrupts.intreq()),
            _ => None,
        }
    }

    /// ADKCON, bits 14-0, for the parts of the machine that use its other
    /// bits (the disk controller).
    pub const fn adkcon(&self) -> u16 {
        self.adkcon
    }

    // ----- Time ------------------------------------------------------------

    /// Advances Paula by one colour clock.
    pub fn tick(&mut self) {
        self.audio.tick(self.adkcon, &mut self.interrupts);
        self.serial.tick(&mut self.interrupts);
    }

    /// Advances Paula by `ccks` colour clocks. The result is the same as
    /// that of `ccks` calls of [`tick`](Self::tick); stretches in which only
    /// counters run are done in one step.
    ///
    /// Nothing from outside can happen inside the call: a scheduler that has
    /// to deliver a DMA word, change a line or read a register at a certain
    /// tick advances up to that tick first.
    pub fn advance(&mut self, mut ccks: u32) {
        while ccks > 0 {
            // The event tick itself, or the last tick asked for, is done by
            // `tick`; the ticks before it only count.
            let quiet = (self.ticks_until_event().min(ccks)) - 1;
            if quiet > 0 {
                self.audio.skip(quiet, self.adkcon);
                self.serial.skip(quiet);
            }
            self.tick();
            ccks -= quiet + 1;
        }
    }

    /// How many ticks from now the next tick is on which something other
    /// than a counter can change: 1 means the very next tick, `u32::MAX`
    /// that nothing will happen until an input changes. A scheduler can use
    /// this to choose how far to [`advance`](Self::advance) before it looks
    /// at [`ipl`](Self::ipl) or the audio DMA requests again.
    pub fn ticks_until_event(&self) -> u32 {
        self.audio
            .ticks_until_event()
            .min(self.serial.ticks_until_event())
    }

    // ----- Interrupts ------------------------------------------------------

    /// The interrupt level presented to the processor, 0 to 6: the highest
    /// level among the requested and enabled sources, 0 if there is none or
    /// the master enable is clear.
    pub fn ipl(&self) -> u8 {
        self.interrupts.ipl()
    }

    /// Sets the request bit of `source` in INTREQ. For the sources outside
    /// this module: vertical blank, Copper, blitter, disk block, disk sync.
    /// For the two CIAs use the level inputs
    /// [`set_ports_line`](Self::set_ports_line) and
    /// [`set_exter_line`](Self::set_exter_line).
    pub fn request_interrupt(&mut self, source: IrqSource) {
        self.interrupts.request(source);
    }

    /// Sets the level of the line INT2* (CIA-A, expansion): `true` while an
    /// interrupt is requested. See [`Interrupts::set_ports_line`].
    pub fn set_ports_line(&mut self, asserted: bool) {
        self.interrupts.set_ports_line(asserted);
    }

    /// Sets the level of the line INT6* (CIA-B, expansion): `true` while an
    /// interrupt is requested. See [`Interrupts::set_exter_line`].
    pub fn set_exter_line(&mut self, asserted: bool) {
        self.interrupts.set_exter_line(asserted);
    }

    /// For a saved state: sets the levels of INT2* and INT6* at once, see
    /// [`Interrupts::restore_lines`].
    pub(crate) fn restore_interrupt_lines(&mut self, ports: bool, exter: bool) {
        self.interrupts.restore_lines(ports, exter);
    }

    /// The interrupt controller, for inspection.
    pub const fn interrupts(&self) -> &Interrupts {
        &self.interrupts
    }

    // ----- Audio -----------------------------------------------------------

    /// Passes the audio DMA enables from DMACON: bit x of `enables` is 1 if
    /// both AUDxEN and the master enable DMAEN are set. Bits 7-4 are
    /// ignored. The channels see the new value on the next tick.
    pub fn set_audio_dma(&mut self, enables: u8) {
        self.audio.set_dma(enables);
    }

    /// Takes the pending DMA request of `channel` (0 to 3), if any. See
    /// [`Audio::take_dma_request`] and "The DMA protocol" in [`audio`].
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub fn audio_dma_request(&mut self, channel: usize) -> Option<AudioDmaRequest> {
        self.audio.take_dma_request(channel)
    }

    /// Delivers the word read for a DMA request of `channel` (0 to 3). It
    /// has the same effect as a processor write to AUDxDAT. See
    /// [`Audio::load_data`].
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub fn audio_dma_data(&mut self, channel: usize, word: u16) {
        self.audio
            .load_data(channel, word, self.adkcon, &mut self.interrupts);
    }

    /// The sample `channel` (0 to 3) presents to its digital-to-analog
    /// converter. 0 for a channel attached as a modulator.
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub const fn audio_sample(&self, channel: usize) -> i8 {
        self.audio.sample(channel, self.adkcon)
    }

    /// The volume of `channel` (0 to 3), 0 to 64.
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub const fn audio_volume(&self, channel: usize) -> u8 {
        self.audio.volume(channel)
    }

    /// The state of the state machine of `channel` (0 to 3).
    ///
    /// # Panics
    ///
    /// Panics if `channel` is greater than 3.
    pub const fn audio_state(&self, channel: usize) -> AudioState {
        self.audio.state(channel)
    }

    /// The stereo output right now as (left, right), unfiltered: channels 1
    /// and 2 left, channels 0 and 3 right, each side the sum of sample times
    /// volume, -16384 to 16256. See [`Audio::output`].
    pub const fn audio_output(&self) -> (i16, i16) {
        self.audio.output(self.adkcon)
    }

    /// Takes the stereo output integrated over all ticks since the last
    /// call. See [`Audio::take_sum`] and [`AudioSum::average`].
    pub fn take_audio_sum(&mut self) -> AudioSum {
        self.audio.take_sum()
    }

    // ----- Serial port -----------------------------------------------------

    /// The logic level of the TXD pin: `true` is 1 (idle, stop bit, 1 data
    /// bit), `false` is 0 (start bit, 0 data bit). 0 while UARTBRK is set in
    /// ADKCON.
    pub const fn serial_txd(&self) -> bool {
        self.serial.txd() && self.adkcon & ADKF_UARTBRK == 0
    }

    /// Sets the logic level of the RXD pin. The receiver looks at it on each
    /// tick.
    pub fn set_serial_rxd(&mut self, level: bool) {
        self.serial.set_rxd(level);
    }

    /// For a host that only wants whole characters: the last word whose
    /// transmission completed, as written to SERDAT. See
    /// [`Serial::take_transmitted`].
    pub fn serial_take_transmitted(&mut self) -> Option<u16> {
        self.serial.take_transmitted()
    }

    /// For a host that only wants whole characters: delivers `data` to the
    /// receive buffer at once. See [`Serial::receive_word`].
    pub fn serial_receive_word(&mut self, data: u16) {
        self.serial.receive_word(data, &mut self.interrupts);
    }

    // ----- Pots ------------------------------------------------------------

    /// Advances the pot circuitry by one raster line. See [`Pots::line`].
    pub fn pot_line(&mut self) {
        self.pots.line();
    }

    /// Connects `input` to the pot pin `pin`.
    pub fn set_pot_input(&mut self, pin: PotPin, input: PotInput) {
        self.pots.set_input(pin, input);
    }

    /// What is connected to the pot pin `pin`.
    pub const fn pot_input(&self, pin: PotPin) -> PotInput {
        self.pots.input(pin)
    }

    /// Sets the length of the reset interval after POTGO START, in raster
    /// lines: [`POT_RESET_LINES_PAL`] (the default) or
    /// [`POT_RESET_LINES_NTSC`].
    pub fn set_pot_reset_lines(&mut self, lines: u8) {
        self.pots.set_reset_lines(lines);
    }
}

// ----- A saved state -----

impl Paula {
    /// Writes Paula into a saved state.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            interrupts,
            audio,
            serial,
            pots,
            adkcon,
        } = self;
        interrupts.save_state(w);
        audio.save_state(w);
        serial.save_state(w);
        pots.save_state(w);
        w.u16(*adkcon);
    }

    /// Reads Paula from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            interrupts,
            audio,
            serial,
            pots,
            adkcon,
        } = self;
        interrupts.load_state(r)?;
        audio.load_state(r)?;
        serial.load_state(r)?;
        pots.load_state(r)?;
        *adkcon = r.u16()?;
        ensure(*adkcon & 0x8000 == 0, "ADKCON has a bit it does not keep")?;
        Ok(())
    }
}
